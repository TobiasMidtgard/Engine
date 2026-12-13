//! Auto-exposure metering: a GPU luminance histogram of the HDR image, read back a frame or two
//! later without stalling, turned into a measured EV100.
//!
//! The histogram is center-weighted and averages the upper-middle of the distribution (it
//! ignores the darkest 55% and the brightest 3% of pixels), so a few lamps at night don't darken
//! the image, while black space or deep shadow don't wash out what is lit. Near-black pixels
//! (below `BLACK_LOG2`) are not metered at all: a sunlit planet or moon against space exposes
//! for the lit surface, and a view of almost nothing but black has no reading (the renderer
//! then exposes for the sun).

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use bytemuck::{Pod, Zeroable};

use crate::features::GpuShared;

/// Histogram bins over the luminance range below.
pub const BINS: usize = 128;
/// log2 of the darkest metered luminance (cd/m²): 2^-12 ≈ 0.0002, starlight.
pub const MIN_LOG2: f32 = -12.0;
/// Stops covered by the histogram (up to 2^22 ≈ 4 million cd/m²).
pub const RANGE_LOG2: f32 = 34.0;
/// Fractions of the weighted pixel population ignored at the dark and bright ends.
pub const LOW_PERCENT: f32 = 0.55;
pub const HIGH_PERCENT: f32 = 0.97;
/// Pixels darker than 2^this cd/m² (≈ 0.002) count as black and aren't metered.
pub const BLACK_LOG2: f32 = -9.0;
/// Below this fraction of metered (non-black) pixels there is no reading.
pub const MIN_COVERAGE: f64 = 0.02;
/// How much brighter than the meter reading auto exposure sets the image, in EV. The meter
/// averages the brighter part of the image, which outdoors is mostly sky; like a photographer
/// exposing for the land rather than the sky, the exposure opens up from there. Calibrated on
/// the showcase: a sunny day then lands near the photographic "sunny 16" (EV100 ≈ 15).
pub const METER_BIAS_EV: f32 = 1.5;
/// Pixels are sampled on a grid with this spacing (in pixels) to keep metering cheap.
const STRIDE: u32 = 4;
const WORKGROUP: u32 = 16;
const READBACKS: usize = 3;

const FREE: u8 = 0;
const IN_FLIGHT: u8 = 1;
const MAPPING: u8 = 2;
const MAPPED: u8 = 3;
const FAILED: u8 = 4;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct MeterParams {
    /// min log2, 1 / range log2, 1 / pre-exposure, stride
    a: [f32; 4],
    /// width, height, bins, unused
    b: [u32; 4],
}

struct Readback {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
    /// [`ExposureMeter::restart`] count when this readback was recorded.
    generation: u64,
    /// The pre-exposure of the image it measured.
    pre_exposure: f32,
    /// How many pixels it sampled.
    samples: u32,
}

/// Owns the histogram pass and its readbacks.
pub struct ExposureMeter {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    params: wgpu::Buffer,
    histogram: wgpu::Buffer,
    group: Option<wgpu::BindGroup>,
    readbacks: Vec<Readback>,
    /// Readback written by this frame's encoder, waiting for `after_submit`.
    pending: Option<usize>,
    /// Latest measurement (EV100 of the metered average, without compensation).
    pub measured_ev100: Option<f32>,
    /// The same reading's highlights: the EV100 of the brightest metered pixels
    /// (`highlights_ev100_from_histogram`).
    pub measured_highlights_ev100: Option<f32>,
    /// The ground the view sees, from the same reading: the mean radiance (cd/m²) of the
    /// pixels facing up, and their share of the picture (`GroundSeen`).
    pub measured_ground: Option<GroundSeen>,
    /// Bumped by [`ExposureMeter::restart`]; readings recorded before it are dropped.
    generation: u64,
}

/// The ground as the view sees it (`ExposureMeter::measured_ground`): what lights the walls
/// from below. The ground bounce came from `Atmosphere::ground_color`, a grass green by
/// default that no game set, so every wall in a swamp town, a desert or a snowfield was lit
/// green from below.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundSeen {
    /// Mean radiance of the pixels facing up, cd/m² (linear RGB).
    pub radiance: [f32; 3],
    /// Their share of the sampled pixels, 0..1.
    pub coverage: f32,
}

/// Entries after the histogram's bins: the ground's summed radiance (r, g, b) and its pixels
/// (`local_ground` in exposure.wgsl).
const GROUND_ENTRIES: usize = 4;
/// Steps per unit of pre-exposed radiance in those sums (`GROUND_SCALE` in exposure.wgsl).
const GROUND_SCALE: f32 = 256.0;

/// The ground seen, from a readback's entries after its bins (`[r, g, b, pixels]` sums), the
/// pixels it sampled and the image's pre-exposure.
pub fn ground_from_sums(sums: &[u32], samples: u32, pre_exposure: f32) -> Option<GroundSeen> {
    let [r, g, b, n] = <[u32; 4]>::try_from(sums).ok()?;
    if n == 0 || samples == 0 {
        return None;
    }
    let scale = 1.0 / (GROUND_SCALE * n as f32 * pre_exposure.max(1e-12));
    Some(GroundSeen {
        radiance: [r as f32 * scale, g as f32 * scale, b as f32 * scale],
        coverage: (n as f32 / samples as f32).min(1.0),
    })
}

impl ExposureMeter {
    pub fn new(shared: &GpuShared) -> Self {
        let device = &shared.device;
        let module = shared.shader(
            "exposure histogram",
            include_str!("shaders/exposure.wgsl"),
            false,
        );
        let layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("exposure meter"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = shared.pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("exposure meter"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = shared.compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("exposure histogram"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("cs_histogram"),
            compilation_options: Default::default(),
            cache: None,
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("exposure params"),
            size: std::mem::size_of::<MeterParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let size = ((BINS + GROUND_ENTRIES) * 4) as u64;
        let histogram = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("exposure histogram"),
            size,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let readbacks = (0..READBACKS)
            .map(|_| Readback {
                buffer: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("exposure readback"),
                    size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                state: Arc::new(AtomicU8::new(FREE)),
                generation: 0,
                pre_exposure: 1.0,
                samples: 0,
            })
            .collect();
        Self {
            pipeline,
            layout,
            params,
            histogram,
            group: None,
            readbacks,
            pending: None,
            measured_ev100: None,
            measured_highlights_ev100: None,
            measured_ground: None,
            generation: 0,
        }
    }

    /// Rebind after the HDR target (and the prepass normals beside it) change size.
    pub fn set_source(
        &mut self,
        device: &wgpu::Device,
        hdr: &wgpu::TextureView,
        normals: &wgpu::TextureView,
    ) {
        self.group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("exposure meter"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(hdr),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.histogram.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(normals),
                },
            ],
        }));
    }

    /// Record the histogram pass for this frame's HDR image (call after all scene drawing).
    pub fn encode(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        width: u32,
        height: u32,
        pre_exposure: f32,
    ) {
        let Some(group) = &self.group else { return };
        let Some(slot) = self
            .readbacks
            .iter()
            .position(|r| r.state.load(Ordering::Acquire) == FREE)
        else {
            return; // all readbacks still in flight: skip metering this frame
        };
        let params = MeterParams {
            a: [
                MIN_LOG2,
                1.0 / RANGE_LOG2,
                1.0 / pre_exposure.max(1e-12),
                STRIDE as f32,
            ],
            b: [width, height, BINS as u32, 0],
        };
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        encoder.clear_buffer(&self.histogram, 0, None);
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("exposure histogram"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, group, &[]);
            let gx = width.div_ceil(STRIDE).div_ceil(WORKGROUP);
            let gy = height.div_ceil(STRIDE).div_ceil(WORKGROUP);
            pass.dispatch_workgroups(gx, gy, 1);
        }
        let rb = &mut self.readbacks[slot];
        rb.generation = self.generation;
        rb.pre_exposure = pre_exposure;
        rb.samples = width.div_ceil(STRIDE) * height.div_ceil(STRIDE);
        encoder.copy_buffer_to_buffer(
            &self.histogram,
            0,
            &rb.buffer,
            0,
            ((BINS + GROUND_ENTRIES) * 4) as u64,
        );
        rb.state.store(IN_FLIGHT, Ordering::Release);
        self.pending = Some(slot);
    }

    /// Forget the measurement and ignore readings still in flight, after a camera cut: they
    /// measured the old view. `measured_ev100` stays `None` until this frame's reading arrives.
    pub fn restart(&mut self) {
        self.generation += 1;
        self.measured_ev100 = None;
        self.measured_highlights_ev100 = None;
        self.measured_ground = None;
    }

    /// Start mapping this frame's readback (call right after `queue.submit`).
    pub fn after_submit(&mut self) {
        let Some(slot) = self.pending.take() else {
            return;
        };
        let rb = &self.readbacks[slot];
        rb.state.store(MAPPING, Ordering::Release);
        let state = rb.state.clone();
        rb.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |r| {
                state.store(if r.is_ok() { MAPPED } else { FAILED }, Ordering::Release);
            });
    }

    /// Whether a reading of the current view (since the last `restart`) is on its way.
    pub fn in_flight(&self) -> bool {
        self.readbacks.iter().any(|r| {
            r.generation == self.generation
                && matches!(
                    r.state.load(Ordering::Acquire),
                    IN_FLIGHT | MAPPING | MAPPED
                )
        })
    }

    /// Collect finished readbacks (non-blocking) and update `measured_ev100`.
    /// (The device is polled once a frame by the thread that submits, after the present. Until
    /// 30 Nov 2026 it was polled here, at the main thread's frame setup, where it waited on
    /// the render thread's submit: 0.3 ms at the PC's plaza, 0.7 to 2 ms on streaming laps.)
    pub fn collect(&mut self) {
        for rb in &self.readbacks {
            match rb.state.load(Ordering::Acquire) {
                MAPPED => {
                    let bins: Vec<u32> = match rb.buffer.slice(..).get_mapped_range() {
                        Ok(view) => bytemuck::cast_slice(&view).to_vec(),
                        Err(_) => Vec::new(),
                    };
                    rb.buffer.unmap();
                    rb.state.store(FREE, Ordering::Release);
                    if rb.generation == self.generation && bins.len() >= BINS + GROUND_ENTRIES {
                        let (bins, ground) = bins.split_at(BINS);
                        if let Some(ev) = ev100_from_histogram(bins) {
                            self.measured_ev100 = Some(ev);
                            self.measured_highlights_ev100 = highlights_ev100_from_histogram(bins);
                        }
                        self.measured_ground =
                            ground_from_sums(ground, rb.samples, rb.pre_exposure);
                    }
                }
                FAILED => {
                    rb.buffer.unmap();
                    rb.state.store(FREE, Ordering::Release);
                }
                _ => {}
            }
        }
    }
}

/// Metered EV100 from histogram bins: the weighted average log-luminance between the
/// `LOW_PERCENT` and `HIGH_PERCENT` points of the distribution.
pub fn ev100_from_histogram(bins: &[u32]) -> Option<f32> {
    let n = bins.len() as f32;
    let first = (((BLACK_LOG2 - MIN_LOG2) / RANGE_LOG2) * n).ceil().max(0.0) as usize;
    let everything: f64 = bins.iter().map(|&b| b as f64).sum();
    let bins = &bins[first.min(bins.len())..];
    let total: f64 = bins.iter().map(|&b| b as f64).sum();
    if total <= 0.0 || total < everything * MIN_COVERAGE {
        return None;
    }
    let lo = total * LOW_PERCENT as f64;
    let hi = total * HIGH_PERCENT as f64;
    let (mut seen, mut sum, mut weight) = (0.0f64, 0.0f64, 0.0f64);
    for (i, &b) in bins.iter().enumerate() {
        let count = b as f64;
        // Part of this bin inside [lo, hi].
        let start = seen.max(lo);
        let end = (seen + count).min(hi);
        seen += count;
        if end > start {
            let log2_l = MIN_LOG2 + ((first + i) as f32 + 0.5) / n * RANGE_LOG2;
            sum += log2_l as f64 * (end - start);
            weight += end - start;
        }
    }
    if weight <= 0.0 {
        return None;
    }
    let avg_log2 = (sum / weight) as f32;
    // EV100 = log2(L * S / K) with S = 100, K = 12.5.
    Some(avg_log2 + (100.0f32 / 12.5).log2())
}

/// Where the brightest metered pixels start: the EV100 of the `HIGHLIGHT_PERCENT` point of the
/// metered (non-black, center-weighted) distribution. Auto exposure keeps them from blowing out
/// (`HIGHLIGHT_HEADROOM_EV`); the metered average ignores them.
pub fn highlights_ev100_from_histogram(bins: &[u32]) -> Option<f32> {
    let n = bins.len() as f32;
    let first = (((BLACK_LOG2 - MIN_LOG2) / RANGE_LOG2) * n).ceil().max(0.0) as usize;
    let bins = &bins[first.min(bins.len())..];
    let total: f64 = bins.iter().map(|&b| b as f64).sum();
    if total <= 0.0 {
        return None;
    }
    let at = total * HIGHLIGHT_PERCENT as f64;
    let mut seen = 0.0f64;
    for (i, &b) in bins.iter().enumerate() {
        let count = b as f64;
        if seen + count >= at && count > 0.0 {
            // Within the bin, as far as the point lies in it.
            let into = ((at - seen) / count) as f32;
            let log2_l = MIN_LOG2 + ((first + i) as f32 + into) / n * RANGE_LOG2;
            return Some(log2_l + (100.0f32 / 12.5).log2());
        }
        seen += count;
    }
    None
}

/// The share of the metered pixels below the highlights (`highlights_ev100_from_histogram`):
/// the brightest 5% are the highlights.
pub const HIGHLIGHT_PERCENT: f32 = 0.95;

/// How many EV the highlights may sit above the exposure (EV100 of the image's white): at 4.5
/// they show at about twice white before tonemapping, bright but not blown out. A white
/// marble wall in lamplight beside a dim courtyard would otherwise be exposed for the
/// courtyard and blow out; a sunny view (highlights a few EV above the exposure) is untouched.
pub const HIGHLIGHT_HEADROOM_EV: f32 = 4.5;

#[cfg(test)]
mod tests {
    use super::*;

    /// The ground's sums read back as mean radiance by the pre-exposure, and its share of the
    /// sampled pixels; nothing facing up reads as nothing.
    #[test]
    fn the_ground_seen_is_its_mean_radiance_unexposed() {
        let g = ground_from_sums(&[512 * 10, 256 * 10, 128 * 10, 10], 40, 0.5).unwrap();
        assert_eq!(g.radiance, [4.0, 2.0, 1.0]);
        assert_eq!(g.coverage, 0.25);
        assert_eq!(ground_from_sums(&[0, 0, 0, 0], 40, 0.5), None);
    }

    #[test]
    fn highlights_read_the_brightest_pixels() {
        // Most pixels at 2^0 cd/m², a tenth at 2^8.
        let mut bins = vec![0u32; BINS];
        let bin = |log2: f32| ((log2 - MIN_LOG2) / RANGE_LOG2 * BINS as f32) as usize;
        bins[bin(0.0)] = 900;
        bins[bin(8.0)] = 100;
        let avg = ev100_from_histogram(&bins).expect("a reading");
        let high = highlights_ev100_from_histogram(&bins).expect("highlights");
        assert!((high - (8.0 + 3.0)).abs() < 0.6, "highlights at {high}");
        assert!(high > avg + 3.0, "highlights {high} vs average {avg}");
        // Without bright pixels the highlights are where everything is.
        let mut flat = vec![0u32; BINS];
        flat[bin(0.0)] = 1000;
        let high = highlights_ev100_from_histogram(&flat).expect("highlights");
        assert!((high - 3.0).abs() < 0.6, "flat highlights at {high}");
    }

    fn bin_for(l: f32) -> usize {
        (((l.log2() - MIN_LOG2) / RANGE_LOG2) * BINS as f32) as usize
    }

    #[test]
    fn uniform_image_meters_its_luminance() {
        let mut bins = vec![0u32; BINS];
        bins[bin_for(1000.0)] = 5000;
        let ev = ev100_from_histogram(&bins).unwrap();
        let expected = (1000.0f32 * 8.0).log2();
        assert!((ev - expected).abs() < 0.3, "{ev} vs {expected}");
    }

    #[test]
    fn a_few_bright_lamps_do_not_dominate_a_dark_scene() {
        let mut bins = vec![0u32; BINS];
        bins[bin_for(0.05)] = 9700; // moonlit ground
        bins[bin_for(20_000.0)] = 300; // lamps (3%)
        let ev = ev100_from_histogram(&bins).unwrap();
        assert!(ev < 1.0, "night metered too bright: {ev}");
    }

    #[test]
    fn black_space_does_not_wash_out_a_lit_planet() {
        let mut bins = vec![0u32; BINS];
        bins[0] = 6000; // space
        bins[bin_for(5000.0)] = 4000; // sunlit planet
        let ev = ev100_from_histogram(&bins).unwrap();
        let expected = (5000.0f32 * 8.0).log2();
        assert!((ev - expected).abs() < 0.3, "{ev} vs {expected}");
    }

    #[test]
    fn almost_only_black_has_no_reading() {
        let mut bins = vec![0u32; BINS];
        bins[0] = 10_000;
        bins[bin_for(0.1)] = 50; // a few stars
        assert!(ev100_from_histogram(&bins).is_none());
    }

    #[test]
    fn empty_histogram_has_no_reading() {
        assert!(ev100_from_histogram(&vec![0; BINS]).is_none());
    }
}
