// `trial_cut_more::MESHES_SEEN_ONLY` (mesh_once.rs `SeenMarks`): after the meshes' depth step,
// mark each instance whose number it left in the motion target (mesh.wgsl `slot_mark`), so that
// the material step (`vs_once_seen`) works out the vertices of those alone. A pixel something
// else was drawn over since holds that thing's motion: two whole numbers below 2048 there only
// mark an instance more, which then is drawn as before. Standalone (not composed with
// lib_frame).

@group(0) @binding(0) var motion: texture_2d<f32>;
// The instances' marks by number plus one; the first word is the frame's switch.
@group(0) @binding(1) var<storage, read_write> seen: array<atomic<u32>>;

@compute @workgroup_size(8, 8)
fn mark(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x == 0u && id.y == 0u) {
        atomicStore(&seen[0], 1u);
    }
    let size = textureDimensions(motion);
    if (id.x >= size.x || id.y >= size.y) {
        return;
    }
    let m = textureLoad(motion, vec2<i32>(id.xy), 0).xy;
    // (A NaN fails the first test.)
    if (any(m != floor(m)) || any(m < vec2<f32>(0.0)) || any(m >= vec2<f32>(2048.0))) {
        return;
    }
    let slot = u32(m.y) * 2048u + u32(m.x);
    if (slot == 0u || slot >= arrayLength(&seen)) {
        return;
    }
    if (atomicLoad(&seen[slot]) == 0u) {
        atomicStore(&seen[slot], 1u);
    }
}
