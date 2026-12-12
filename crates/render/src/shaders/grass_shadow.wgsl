// Grass in the sun's shadow cascades (depth only). Requires lib_types + grass_common (not
// lib_frame). Draws the blades the cull pass (grass_cull.wgsl) kept for a cascade, as
// grass.wgsl draws the screen's.

struct ShadowView {
    view_proj: mat4x4<f32>,  // camera-relative -> light clip
    wind: vec4<f32>,         // wind velocity xyz
    time: vec4<f32>,         // world seconds
    camera_frac: vec4<f32>,  // camera position modulo 4096 (tiling coordinates)
};

@group(0) @binding(0) var<uniform> shadow_view: ShadowView;
@group(1) @binding(4) var<storage, read> grass_records: array<GrassRecord>;

@vertex
fn vs_shadow(@builtin(instance_index) instance: u32, @builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    var s = grass_unpack(grass_records[(vertex >> 4u) + instance]);
    // A compound leaf (or a shrub's twig) is drawn whole and its leaflets cut out of it on
    // screen only (a discard
    // would cost the cascades their early depth test): its shadow is a smaller whole leaf,
    // about as much shade as the leaflets give.
    let cut = grass_fields[s.field].kind.z;
    if ((cut < 0.0 || cut > 99.5) && s.flower < 0.5) {
        s.width *= 0.6;
    }
    let b = grass_vertex(s, vertex & 15u, shadow_view.time.x, s.tip);
    // In a low sun a blade casts as a shorter one (`grass_low_sun_cast`), so the tips over a
    // meadow catch the light.
    let up = grass_fields[s.field].axis_y.xyz;
    let rise = dot(b.rel - s.root, up);
    let rel = b.rel - up * (rise * (1.0 - grass_low_sun_cast(up)));
    return shadow_view.view_proj * vec4<f32>(rel, 1.0);
}

// How tall a blade casts into the cascades, as a share of its height, by the sun's height over
// the field (`up`). A meadow's top is open: a low sun's light runs between the tips and lights
// their upper parts, gold, and shines through them seen against it, while the sward below lies
// in their shade. The cascades see every blade as solid, and a grazing ray through a meter or
// two of solid tips is lost: the whole sward came out in its own shade at golden hour, a flat
// dark carpet. So a low sun's blades cast as if shorter, their upper part (two fifths of it at 6
// degrees, less as the sun climbs) never in another blade's shade; from 30 degrees up, as tall as they
// are. Trees, rocks and people cast as they did.
fn grass_low_sun_cast(up: vec3<f32>) -> f32 {
    // The light's depth axis: the clip z row (camera-relative position to depth).
    let m = shadow_view.view_proj;
    let toward = normalize(vec3<f32>(m[0].z, m[1].z, m[2].z));
    let height = abs(dot(toward, up));
    return mix(0.6, 1.0, smoothstep(0.1, 0.5, height));
}
