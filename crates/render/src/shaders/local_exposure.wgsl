// Local exposure (`RenderSettings::local_exposure_*`, local_exposure.rs): a bilateral grid of
// the pre-exposed image's log2 luminance, so the tonemap can pull a bright window toward the
// middle and lift a dark corner without blurring across the window's edge (Chen, Paris and
// Durand 2007, "Real-time edge-aware image processing with the bilateral grid"; Unreal's local
// exposure). Requires lib_types only.
//
// cs_build: one workgroup a cell of CELL x CELL pixels; each pixel's log luminance goes to the
// cell's bin for it, summed with its count. cs_blur: each grid texel averages its 3x3x3
// neighbors, weighted by their counts, into (mean log luminance x weight, weight), which the
// tonemap reads with a trilinear sample at a pixel's place and its own luminance.

struct GridParams {
    // x: lowest log2 luminance, y: bins per stop, z: the image's width, w: its height
    range: vec4<f32>,
    // xyz: the grid's size (cells across, down, bins), w: a cell's side in pixels
    size: vec4<u32>,
};

@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var<uniform> grid: GridParams;
@group(0) @binding(2) var raw: texture_storage_3d<rgba16float, write>;
@group(0) @binding(3) var raw_read: texture_3d<f32>;
@group(0) @binding(4) var blurred: texture_storage_3d<rgba16float, write>;

const MAX_BINS: u32 = 32u;
// Fixed point for the workgroup's sums of log luminance.
const FIXED: f32 = 256.0;

var<workgroup> sums: array<atomic<i32>, MAX_BINS>;
var<workgroup> counts: array<atomic<u32>, MAX_BINS>;

fn bin_of(log_l: f32) -> u32 {
    let b = (log_l - grid.range.x) * grid.range.y;
    return u32(clamp(b, 0.0, f32(grid.size.z) - 0.001));
}

@compute @workgroup_size(8, 8, 1)
fn cs_build(
    @builtin(workgroup_id) cell: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
    @builtin(local_invocation_index) li: u32,
) {
    let bins = min(grid.size.z, MAX_BINS);
    if (li < bins) {
        atomicStore(&sums[li], 0);
        atomicStore(&counts[li], 0u);
    }
    workgroupBarrier();
    // Every second pixel each way: a cell's 8x8 threads take 4x4 pixels each of a 64 px cell.
    let side = grid.size.w;
    let step = 2u;
    let per = side / (8u * step);
    let size = vec2<u32>(u32(grid.range.z), u32(grid.range.w));
    for (var j = 0u; j < per; j++) {
        for (var i = 0u; i < per; i++) {
            let px = cell.xy * side + (lid.xy * per + vec2<u32>(i, j)) * step;
            if (px.x >= size.x || px.y >= size.y) { continue; }
            let c = textureLoad(hdr, vec2<i32>(px), 0).rgb;
            let log_l = log2(max(luminance(max(c, vec3<f32>(0.0))), 1e-10));
            let b = bin_of(log_l);
            atomicAdd(&sums[b], i32(round(log_l * FIXED)));
            atomicAdd(&counts[b], 1u);
        }
    }
    workgroupBarrier();
    if (li < bins) {
        let n = atomicLoad(&counts[li]);
        let total = f32(per * per * 64u);
        var mean = 0.0;
        if (n > 0u) { mean = f32(atomicLoad(&sums[li])) / FIXED / f32(n); }
        let w = f32(n) / total;
        // Mean log luminance times weight, and the weight (the cell's share in this bin).
        textureStore(raw, vec3<i32>(vec3<u32>(cell.xy, li)), vec4<f32>(mean * w, w, 0.0, 0.0));
    }
}

@compute @workgroup_size(4, 4, 4)
fn cs_blur(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec3<i32>(grid.size.xyz);
    let p = vec3<i32>(id);
    if (any(p >= size)) { return; }
    var acc = vec2<f32>(0.0);
    // A tent over the 3x3x3 neighbors (1 2 1 each way).
    for (var z = -1; z <= 1; z++) {
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let q = p + vec3<i32>(x, y, z);
                if (any(q < vec3<i32>(0)) || any(q >= size)) { continue; }
                let k = f32((2 - abs(x)) * (2 - abs(y)) * (2 - abs(z)));
                acc += textureLoad(raw_read, q, 0).xy * k;
            }
        }
    }
    textureStore(blurred, p, vec4<f32>(acc / 64.0, 0.0, 0.0));
}
