//! The lattice Boltzmann step on the GPU (wgpu compute): the same scheme as the CPU step in
//! [`super::lbm`], for the fine grids a craft needs before its measurement is good enough to
//! fly on (128 cells and more along it: ten million cells and up, minutes on a desktop GPU
//! where the CPU takes hours).
//!
//! It opens its own device (a tool's run, off the game's frame), keeps both copies of the
//! populations on the card, sums the load there each step, and brings the populations back
//! only when asked (for streamlines and pressure pictures).

use wgpu::util::DeviceExt;

/// Uniforms, as `Params` in lbm_gpu.wgsl.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Params {
    pub nx: u32,
    pub ny: u32,
    pub nz: u32,
    pub n: u32,
    pub links: u32,
    pub average: u32,
    pub row: u32,
    pub pad: u32,
    /// Free stream xyz, tau0.
    pub u_inf: [f32; 4],
    /// Floor velocity x and z, Smagorinsky constant squared, TRT lambda.
    pub misc: [f32; 4],
    /// Moment centre (cells).
    pub about: [f32; 4],
}

/// The populations and tables on the GPU.
pub struct GpuLattice {
    device: wgpu::Device,
    queue: wgpu::Queue,
    params: Params,
    params_buf: wgpu::Buffer,
    far_src: wgpu::Buffer,
    sponge: wgpu::Buffer,
    f: [wgpu::Buffer; 2],
    acc: wgpu::Buffer,
    step_pipe: wgpu::ComputePipeline,
    force_pipe: wgpu::ComputePipeline,
    /// [from 0 to 1, from 1 to 0].
    step_groups: [wgpu::BindGroup; 2],
    /// Reading buffer [0], [1].
    force_groups: [wgpu::BindGroup; 2],
    groups: (u32, u32),
    /// Which buffer holds the current populations.
    cur: usize,
    /// Adapter name, for the log and the panel.
    pub adapter: String,
}

/// What the tables are, for [`GpuLattice::new`].
pub struct Tables<'a> {
    pub cells: &'a [u32],
    pub far_src: &'a [u32],
    pub sponge: &'a [f32],
    /// Packed (cell << 5) | q.
    pub links: &'a [u32],
    /// Populations, direction-major.
    pub f: &'a [f32],
}

fn storage(device: &wgpu::Device, label: &str, data: &[u8], write: bool) -> wgpu::Buffer {
    let mut usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
    if write {
        usage |= wgpu::BufferUsages::COPY_SRC;
    }
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: data,
        usage,
    })
}

impl GpuLattice {
    /// Bytes on the card for `cells` cells.
    pub fn bytes_for(cells: usize) -> u64 {
        cells as u64 * (2 * 19 * 4 + 12)
    }

    /// Open a device and upload the lattice. Fails without a GPU (or with one too small for
    /// the grid).
    pub fn new(params: Params, t: Tables) -> Result<Self, String> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::PRIMARY;
        let instance = wgpu::Instance::new(desc);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("no GPU: {e}"))?;
        let info = adapter.get_info();
        let limits = adapter.limits();
        let f_bytes = std::mem::size_of_val(t.f) as u64;
        if f_bytes > limits.max_storage_buffer_binding_size as u64
            || f_bytes > limits.max_buffer_size
        {
            return Err(format!(
                "{} cannot hold {:.1} GB of populations in one buffer",
                info.name,
                f_bytes as f64 / 1e9
            ));
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("wind tunnel"),
            required_features: wgpu::Features::empty(),
            required_limits: limits,
            ..Default::default()
        }))
        .map_err(|e| format!("could not open {}: {e}", info.name))?;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lbm"),
            source: wgpu::ShaderSource::Wgsl(include_str!("lbm_gpu.wgsl").into()),
        });
        let pipe = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let step_pipe = pipe("cs_step");
        let force_pipe = pipe("cs_force");
        let groups_total = params.n.div_ceil(64);
        let gx = groups_total.min(65_535);
        let gy = groups_total.div_ceil(gx);
        let mut params = params;
        params.row = gx * 64;
        let params_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("lbm params"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let cells = storage(&device, "lbm cells", bytemuck::cast_slice(t.cells), false);
        let far_src = storage(&device, "lbm far", bytemuck::cast_slice(t.far_src), false);
        let sponge = storage(&device, "lbm sponge", bytemuck::cast_slice(t.sponge), false);
        // An empty storage binding is not allowed: a craft with no links still gets one word.
        let links_data: &[u32] = if t.links.is_empty() { &[0] } else { t.links };
        let links = storage(
            &device,
            "lbm links",
            bytemuck::cast_slice(links_data),
            false,
        );
        let f0 = storage(&device, "lbm f0", bytemuck::cast_slice(t.f), true);
        let f1 = storage(&device, "lbm f1", bytemuck::cast_slice(t.f), true);
        let acc = storage(
            &device,
            "lbm load",
            bytemuck::cast_slice(&[0.0f32; 16]),
            true,
        );
        let step_layout = step_pipe.get_bind_group_layout(0);
        let force_layout = force_pipe.get_bind_group_layout(0);
        let step_group = |a: &wgpu::Buffer, b: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("lbm step"),
                layout: &step_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: params_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: a.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: b.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: cells.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: far_src.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: sponge.as_entire_binding(),
                    },
                ],
            })
        };
        let force_group = |a: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("lbm force"),
                layout: &force_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: params_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: a.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: links.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: acc.as_entire_binding(),
                    },
                ],
            })
        };
        let step_groups = [step_group(&f0, &f1), step_group(&f1, &f0)];
        let force_groups = [force_group(&f0), force_group(&f1)];
        Ok(Self {
            device,
            queue,
            params,
            params_buf,
            far_src,
            sponge,
            f: [f0, f1],
            acc,
            step_pipe,
            force_pipe,
            step_groups,
            force_groups,
            groups: (gx, gy),
            cur: 0,
            adapter: info.name,
        })
    }

    /// New far-field tables and free stream (the flow turned).
    pub fn set_tables(&mut self, far_src: &[u32], sponge: &[f32], u_inf: [f32; 3]) {
        self.queue
            .write_buffer(&self.far_src, 0, bytemuck::cast_slice(far_src));
        self.queue
            .write_buffer(&self.sponge, 0, bytemuck::cast_slice(sponge));
        self.params.u_inf[..3].copy_from_slice(&u_inf);
        // The floor runs with the free stream's horizontal part.
        self.params.misc[0] = u_inf[0];
        self.params.misc[1] = u_inf[2];
        self.write_params();
    }

    fn write_params(&self) {
        self.queue
            .write_buffer(&self.params_buf, 0, bytemuck::bytes_of(&self.params));
    }

    /// Run `steps` steps; with `average`, each step's load joins the running sum.
    pub fn run(&mut self, steps: u32, average: bool) {
        let avg = average as u32;
        if self.params.average != avg {
            self.params.average = avg;
            self.write_params();
        }
        let mut left = steps;
        while left > 0 {
            let k = left.min(32);
            let mut enc = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("lbm") });
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("lbm steps"),
                    timestamp_writes: None,
                });
                for _ in 0..k {
                    pass.set_pipeline(&self.step_pipe);
                    pass.set_bind_group(0, &self.step_groups[self.cur], &[]);
                    pass.dispatch_workgroups(self.groups.0, self.groups.1, 1);
                    self.cur ^= 1;
                    if average {
                        pass.set_pipeline(&self.force_pipe);
                        pass.set_bind_group(0, &self.force_groups[self.cur], &[]);
                        pass.dispatch_workgroups(1, 1, 1);
                    }
                }
            }
            self.queue.submit([enc.finish()]);
            left -= k;
        }
        // Keep the queue short so progress reports mean something.
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }

    /// Zero the running sum.
    pub fn reset_sum(&mut self) {
        self.queue
            .write_buffer(&self.acc, 0, bytemuck::cast_slice(&[0.0f32; 16]));
    }

    fn read(&self, buffer: &wgpu::Buffer, bytes: u64) -> Result<Vec<u8>, String> {
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lbm readback"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("lbm read"),
            });
        enc.copy_buffer_to_buffer(buffer, 0, &staging, 0, bytes);
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("GPU poll failed: {e}"))?;
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("could not read the GPU's buffer: {e}"))?;
        let data = staging
            .slice(..)
            .get_mapped_range()
            .map_err(|e| format!("could not read the GPU's buffer: {e}"))?
            .to_vec();
        staging.unmap();
        Ok(data)
    }

    /// The running sum (force xyz, moment xyz) and the last step's.
    pub fn load(&self) -> ([f32; 6], [f32; 6]) {
        let mut sum = [0.0; 6];
        let mut last = [0.0; 6];
        if let Ok(bytes) = self.read(&self.acc, 64) {
            let v: &[f32] = bytemuck::cast_slice(&bytes);
            sum.copy_from_slice(&v[0..6]);
            last.copy_from_slice(&v[8..14]);
        }
        (sum, last)
    }

    /// The current populations, direction-major.
    pub fn populations(&self) -> Result<Vec<f32>, String> {
        let bytes = self.params.n as u64 * 19 * 4;
        let data = self.read(&self.f[self.cur], bytes)?;
        Ok(bytemuck::cast_slice(&data).to_vec())
    }
}
