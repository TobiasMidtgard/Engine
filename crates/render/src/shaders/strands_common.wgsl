// The strand renderer's shared types (strands.rs, characters week R2). Requires lib_types.
//
// Every drawn strand point has one slot in the frame's point buffers: instance `k`'s points
// start at `inst.out.x`, strand `s` point `j` at `out.x + s * points_per + j`. An instance
// keeps a few slots more than it draws, so the slots stay put while the number of strands it
// draws drifts with its size on screen, and last frame's positions (`strand_history`) are
// found where this frame's go.

struct StrandParams {
    size: vec4<u32>,   // tiles across, tiles down, segment reference capacity, instances
    misc: vec4<u32>,   // tile count, the instances (from the first) whose slots hold last frame's positions, frame index, voxels per side
    tiles: vec4<u32>,  // offsets in `strand_tiles`: starts, fill cursors, block sums, active list
    screen: vec4<f32>, // width, height (px), the fibre opacity of hair, of fur
};

struct StrandInst {
    rows: array<vec4<f32>, 3>, // model -> camera-relative (3x4, by rows)
    inv: array<vec4<f32>, 3>,  // camera-relative direction -> model direction (rows)
    grid: vec4<f32>,           // the density volume's corner (model space), w: its cell (m)
    tint: vec4<f32>,           // color multiplier, w: width multiplier (`strand_width`)
    first: vec4<u32>,          // groom's first rest point, first strand, points per strand, strands drawn
    out: vec4<u32>,            // first point slot, guide offsets (u32::MAX: none), the last drawn strand's share of its width (f32 bits), first voxel
    more: vec4<u32>,           // first drawn strand (over all instances), fibre (0 hair, 1 fur), strands that fill the density volume (those drawn or more), bit 0: a thin layer, bits 8..31: crimp (`strand_crimp`)
    sphere: vec4<f32>,         // camera-relative bounds: center, radius
};

// Per groom strand: root color (rgb) and random, tip color and cuticle roughness as f16 pairs;
// its guides (u32::MAX: none), then the first two weights in 12 bits each (the third is the
// rest) and in the top 8 bits where along the strand its crimp begins (`strand_weights`).
struct StrandInfo {
    color: vec4<u32>,
    follow: vec4<u32>,
};

// A shaded point, as the binning and the raster read it.
struct StrandLit {
    // Pixel position (top-left origin), depth (reverse-Z NDC), half width (px; below 0: not
    // drawn: behind the camera).
    pos: vec4<f32>,
    // rg, (b, opacity) as f16 pairs (pre-exposed, fogged), the motion since last frame (uv),
    // flags (STRAND_LAST: no segment starts here; STRAND_ROOT: the strand's first segment).
    shade: vec4<u32>,
};

// Crimped hair (`StrandGroom::crimp`; strand_feature.rs, `crimp_bits`): how far its fine waves
// tilt a fibre (rad), and how many of them a guide of the groom's mean length holds.
fn strand_crimp(inst: StrandInst) -> vec2<f32> {
    return vec2<f32>(f32((inst.more.w >> 8u) & 0xffffu) / 65535.0, f32(inst.more.w >> 24u) * 0.25);
}

// How much of each of its three guides' motion a strand takes, from the last word of its
// `follow`.
fn strand_weights(packed: u32) -> vec3<f32> {
    let w01 = vec2<f32>(vec2<u32>(packed, packed >> 12u) & vec2<u32>(4095u)) / 4095.0;
    return vec3<f32>(w01, max(1.0 - w01.x - w01.y, 0.0));
}

const STRAND_LAST: u32 = 1u;
const STRAND_ROOT: u32 = 2u;
// Density volumes hold the fibres' projected area (diameter times length, m^2) in units of
// 1e-10 m^2.
const STRAND_AREA_UNIT: f32 = 1e10;
// A posed point's width (m) is whole steps of this fraction of a meter where its strand follows
// guides; the part below a step carries how wet the hair is there (`strands_pose.wgsl`).
const STRAND_WET_STEPS: f32 = 1e7;
// Pixels per tile side.
const STRAND_TILE: u32 = 8u;

// How much wider than its fibre the instance's drawn strand `s` is. A groom far away draws
// fewer strands, each as much wider (the same cover); the last one drawn comes in by degrees
// as the number grows, so no strand appears at once.
fn strand_width(inst: StrandInst, s: u32) -> f32 {
    return inst.tint.w * select(1.0, bitcast<f32>(inst.out.z), s + 1u == inst.first.w);
}

fn strand_model_point(inst: StrandInst, m: vec3<f32>) -> vec3<f32> {
    let q = vec4<f32>(m, 1.0);
    return vec3<f32>(dot(inst.rows[0], q), dot(inst.rows[1], q), dot(inst.rows[2], q));
}

fn strand_model_dir(inst: StrandInst, d: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(inst.rows[0].xyz, d), dot(inst.rows[1].xyz, d), dot(inst.rows[2].xyz, d));
}

fn strand_to_model_dir(inst: StrandInst, d: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(inst.inv[0].xyz, d), dot(inst.inv[1].xyz, d), dot(inst.inv[2].xyz, d));
}

// How wet (0 dry .. 1 soaked) the instance's posed point of width `width` is.
fn strand_wet(inst: StrandInst, width: f32) -> f32 {
    if (inst.out.y == 0xffffffffu) {
        return 0.0;
    }
    return saturate((fract(abs(width) * STRAND_WET_STEPS) - 0.01) / 0.97);
}
