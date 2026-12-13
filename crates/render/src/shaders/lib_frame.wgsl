// ============================================================================
// Engine shader library: frame bindings (group 0) and lighting.
// Requires lib_types.wgsl. Group 0 is bound by the renderer before any feature draws.
// ============================================================================

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> point_lights: array<PointLight>;
@group(0) @binding(2) var shadow_map: texture_depth_2d_array;
@group(0) @binding(3) var shadow_sampler: sampler_comparison;
@group(0) @binding(4) var linear_clamp: sampler;
// Equirect sky radiance (cd/m^2, not pre-exposed) prefiltered for reflections: mip 0 is the sharp
// sky, the last mip what a fully rough surface reflects (`sample_env`, `sample_env_rough`).
@group(0) @binding(5) var env_map: texture_2d<f32>;
@group(0) @binding(6) var linear_repeat: sampler;
@group(0) @binding(7) var sky_occlusion_map: texture_depth_2d; // top-down depth of the highest surface (0 = top)
@group(0) @binding(8) var sky_occlusion_sampler: sampler;      // nearest, for textureGather on the map
@group(0) @binding(9) var<storage, read> sky_camera: array<vec4<f32>>; // [0].x: sky visibility at the camera
// Screen-space results of the depth prepass (see `RenderFeature::draw_prepass`). In the prepass
// itself and in passes that write them, these hold neutral 1x1 stand-ins.
@group(0) @binding(10) var ao_map: texture_2d<f32>;          // ambient occlusion (R, 1 = open)
@group(0) @binding(11) var prepass_normal: texture_2d<f32>;  // octahedral world normal xy, perceptual roughness, 1 where written (1..2: subsurface strength + 1, 3: a thin sheet, 0.75: the ground's own pass; 0.9 and 3.9: a swaying mesh under `CUT_RAY_SUN`, `prepass_sway_mark`)
@group(0) @binding(12) var prepass_depth: texture_depth_2d;  // depth after the prepass (reverse-Z, 0 = nothing)
// Atmosphere look-up tables (see lib_atmosphere.wgsl).
@group(0) @binding(13) var transmittance_lut: texture_2d<f32>; // sunlight transmittance to the top of the atmosphere
@group(0) @binding(14) var multiscatter_lut: texture_2d<f32>;  // light from all higher orders of scattering
@group(0) @binding(15) var sky_view_lut: texture_2d<f32>;      // the sky seen from the camera (this frame)
// Sky light for diffuse surfaces: cosine-weighted sky radiance around each normal (equirect).
@group(0) @binding(16) var env_irradiance: texture_2d<f32>;
@group(0) @binding(17) var env_sampler: sampler; // equirect maps: wraps around, clamps at the poles
// Screen-space reflections: reflected radiance (cd/m^2, not pre-exposed), coverage (see
// `screen_reflection`). A stand-in while it is being drawn.
@group(0) @binding(18) var ssr_map: texture_2d<f32>;
// Volumetric fog (volumetrics.rs): light scattered toward the camera (pre-exposed) and
// transmittance from the camera to the far edge of each depth slice of the froxel grid (see
// `volumetric_fog_at`). A clear stand-in while it is being computed and when it is off.
@group(0) @binding(19) var volumetric_fog: texture_3d<f32>;
// Screen-space global illumination: light bounced onto each pixel from nearby surfaces
// (cd/m^2, not pre-exposed; see `screen_gi`). A stand-in while it is being drawn.
@group(0) @binding(20) var gi_map: texture_2d<f32>;
// The ground's weather around the camera (`SurfaceLayers` on 1 m cells, Rgba8; read it with
// `surface_weather`). A 1x1 stand-in until the layers are uploaded.
@group(0) @binding(21) var surface_weather_map: texture_2d<f32>;
// Cloud shadows (cloud_shadows.rs): r = sunlight let through by the clouds to the cloud base,
// top-down around the camera (see `cloud_shadow`); g, b, a are free for the module that draws
// it. 1 where nobody draws it, and a white stand-in during `RenderFeature::compute`.
@group(0) @binding(22) var cloud_shadow_map: texture_2d<f32>;
// Probe GI (probe_gi/mod.rs): each probe's 8x8 octahedral tile, layer 0 its irradiance (mean
// radiance times PROBE_GI_SCALE), layer 1 the mean distance and squared distance to what it sees,
// whether it is active and the epoch it was written in. The 16th sampled texture in group 0.
@group(0) @binding(23) var gi_atlas: texture_2d_array<f32>;
// The aerial perspective table (aerial.rs, `aerial_at`): the haze and the atmosphere in front
// of distant surfaces, built once a frame (a clear stand-in in the passes that build it).
@group(0) @binding(24) var aerial_table: texture_3d<f32>;
// The sky occlusion map's cover pyramid (sky_cover.wgsl): level L's texel is the highest
// surface (smallest depth) over a 2^(L+1)-texel block of the map and the blocks around it.
@group(0) @binding(25) var sky_cover: texture_2d<f32>;
// The canopy map (canopy.rs, `canopy_visibility`): the leaves of the crowns around the camera
// from above, 1 m texels with mips: r the leaf area index, g and b its mean leaf height and mean
// squared leaf height times it (heights in CANOPY_HEIGHT_UNIT above `frame.canopy.z`). The 19th.
@group(0) @binding(26) var canopy_map: texture_2d<f32>;
// People's own sun shadow maps (shadows.rs `ShadowInset`, `frame.shadow_insets`), one layer each.
@group(0) @binding(27) var inset_shadow_map: texture_depth_2d_array;
// The screen light maps (screen_light.wgsl, `screen_light`): what the shadow maps, the sky maps
// and the probes give the surface the prepass drew at each pixel, worked out once per pixel.
// 1x1 stand-ins in the prepass, in the pass that writes them and in views without them.
// a: the sun through the shadow maps, its contact shadow, its far march, the sky the cover
//    overhead leaves.
// b: the sky people's capsules leave, the sky through the leaves, the sky a reflection sees,
//    the sun people's capsules leave (apart from the maps', `ScreenLight::maps`).
// gi: the probes' irradiance and how much they cover the point (`probe_gi`).
@group(0) @binding(28) var light_a: texture_2d<f32>;
@group(0) @binding(29) var light_b: texture_2d<f32>;
@group(0) @binding(30) var light_gi: texture_2d<f32>;
// The screen light pass's fog (`CUT_SCREEN_FOG`): the light the fog and haze in front of the
// pixel's surface scatter toward the camera (pre-exposed), and what they let through of the
// surface's own light, per color (`surface_fog`).
@group(0) @binding(32) var light_fog: texture_2d<f32>;
@group(0) @binding(33) var light_fog_through: texture_2d<f32>;
// The lamps that can reach each 16-pixel tile of the screen, a bit per lamp: lamps 0-127 in
// layer 0, 128-255 in layer 1 (lamp_tiles.wgsl). One texel when there are no tiles.
@group(0) @binding(31) var lamp_tiles: texture_2d_array<u32>;
// The lamps' cube shadow maps (lamp_shadows.rs): six layers a lamp (+x -x +y -y +z -z), each a
// 90° perspective from the lamp to its range, standard depth. A small stand-in until a frame has
// shadowed lamps (`frame.lamp_shadows.x`).
@group(0) @binding(34) var lamp_shadow_map: texture_depth_2d_array;
// The far lamps' small cube maps alike (lamp_shadows.rs `FAR_LAMP_SHADOWS`): slot 4 + i at
// layers i * 6 ...
@group(0) @binding(35) var lamp_far_shadow_map: texture_depth_2d_array;

// Multiply final radiance by this before writing to the HDR target.
fn pre_expose(c: vec3<f32>) -> vec3<f32> { return c * frame.exposure.x; }

// Signed distance of camera-relative `rel` from the view's clip plane (a mirror's view, see
// `planar_reflection.rs`): fragments below 0 are discarded (the mesh shaders' prepass and
// scene pass). 0 everywhere when there is none.
fn clip_plane_distance(rel: vec3<f32>) -> f32 {
    return dot(frame.clip_plane.xyz, rel) + frame.clip_plane.w;
}

// Approximate world position (f32). Use camera-relative positions for precision-sensitive work.
fn world_pos(rel: vec3<f32>) -> vec3<f32> { return rel + frame.camera_world.xyz; }

// Stable world-space coordinates for texturing/noise near the camera (wraps every 4096 m).
fn tiling_pos(rel: vec3<f32>) -> vec3<f32> { return rel + frame.camera_world_frac.xyz; }

// Distance along the camera's forward axis (positive in front).
fn view_depth(rel: vec3<f32>) -> f32 {
    return -(frame.view * vec4<f32>(rel, 1.0)).z;
}

// ---------------------------------------------------------------- screen space
// Pixel coordinates (top-left origin, centers at .5) of a camera-relative point in the current,
// jittered view: the pixel a fragment at `rel` was rasterized into.
fn pixel_of(rel: vec3<f32>) -> vec2<f32> {
    let clip = frame.view_proj * vec4<f32>(rel, 1.0);
    let ndc = clip.xy / clip.w;
    return (ndc * vec2<f32>(0.5, -0.5) + 0.5) * frame.viewport.xy;
}

// View-space position (camera at the origin looking down -Z) of the depth-buffer value `z` at
// screen `uv`.
fn view_position(uv: vec2<f32>, z: f32) -> vec3<f32> {
    let p = frame.inv_proj * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, z, 1.0);
    return p.xyz / p.w;
}

// Distance along the view axis of the depth-buffer value `z` at screen `uv` (meters).
fn scene_linear_depth(uv: vec2<f32>, z: f32) -> f32 {
    return -view_position(uv, z).z;
}

// Whether the prepass drew the surface at camera-relative `rel` (so its normal, ambient
// occlusion and motion are in the screen-space maps). Fragments of features without a prepass,
// transparent surfaces and anything in front of the prepass geometry get false.
//
// Ambient occlusion, reflections, bounce light and the two sun marches each ask this about the
// same point, so the last answer is kept: one pair of loads a pixel instead of up to five.
var<private> in_prepass_rel: vec3<f32>;
var<private> in_prepass_pixel: vec2<i32>;
var<private> in_prepass_answer: i32 = -1;

fn in_prepass(rel: vec3<f32>, pixel: vec2<i32>) -> bool {
    if (in_prepass_answer >= 0 && all(in_prepass_rel == rel) && all(in_prepass_pixel == pixel)) {
        return in_prepass_answer == 1;
    }
    let seen = in_prepass_read(rel, pixel);
    in_prepass_rel = rel;
    in_prepass_pixel = pixel;
    in_prepass_answer = select(0, 1, seen);
    return seen;
}

// A fragment whose depth test says it is the prepass's surface (its pipeline tests for a depth
// equal to the prepass's before the program runs, and its vertices are the prepass's) says so
// here first, with the `rel` it will ask its light with: `in_prepass` then answers yes without
// reading. Besides the two loads this spares the runs that are not a pixel of the picture: a
// triangle that touches a 2x2 block of pixels runs the program for all four, and for the ones
// it doesn't cover the read finds another surface there, so they would work out the whole
// fallback lighting (shadow maps, both sun marches, the sky's rings, probes) to throw it away.
fn in_prepass_known(rel: vec3<f32>) {
    in_prepass_rel = rel;
    in_prepass_pixel = vec2<i32>(floor(pixel_of(rel)));
    in_prepass_answer = 1;
}

// A fragment the prepass never draws (a blended one) says so here first: `in_prepass` then
// answers no without reading. Otherwise one drawn just over an opaque surface (within the
// read's tolerance, a hundredth of the distance) would take that surface's screen-space light
// as its own: its shadows, contact shadows, sky, probes and fog, and from far away its glint
// and its shadows' noise.
fn in_prepass_never(rel: vec3<f32>) {
    in_prepass_rel = rel;
    in_prepass_pixel = vec2<i32>(floor(pixel_of(rel)));
    in_prepass_answer = 0;
}

fn in_prepass_read(rel: vec3<f32>, pixel: vec2<i32>) -> bool {
    let size = vec2<i32>(textureDimensions(prepass_depth));
    if (any(pixel < vec2<i32>(0)) || any(pixel >= size)) { return false; }
    let z = textureLoad(prepass_depth, pixel, 0);
    if (z <= 0.0 || textureLoad(prepass_normal, pixel, 0).w < 0.5) { return false; }
    let uv = (vec2<f32>(pixel) + 0.5) * frame.viewport.zw;
    let d = view_depth(rel);
    return abs(scene_linear_depth(uv, z) - d) <= 0.01 * d + 0.01;
}

// Screen-space ambient occlusion for the surface at `rel` (1 = open sky and walls far away,
// toward 0 in creases and under objects). 1 when ambient occlusion is off or the surface wasn't
// in the prepass.
fn screen_ao(rel: vec3<f32>) -> f32 {
    let strength = frame.effects.x;
    if (strength <= 0.0) { return 1.0; }
    let pixel = vec2<i32>(floor(pixel_of(rel)));
    if (!in_prepass(rel, pixel)) { return 1.0; }
    let ao = textureLoad(ao_map, pixel, 0).r;
    return pow(saturate(ao), strength);
}

// Screen-space reflection for the surface at `rel`: reflected radiance (cd/m^2, not
// pre-exposed) and how much of the reflection it covers (0 = reflect the sky only). Zero when
// reflections are off or the surface wasn't in the prepass.
fn screen_reflection(rel: vec3<f32>) -> vec4<f32> {
    let r = screen_reflection_traced(rel);
    return vec4<f32>(r.rgb, abs(r.a));
}

// `screen_reflection` as ssr.wgsl wrote it: its coverage is negative where the world rays
// traced the reflection, so that what they missed within their reach is open sky (they hold
// what the sky cover map does around the camera; ssr.wgsl, `cs_reflect`).
fn screen_reflection_traced(rel: vec3<f32>) -> vec4<f32> {
    if (frame.reflections.x <= 0.0) { return vec4<f32>(0.0); }
    let pixel = vec2<i32>(floor(pixel_of(rel)));
    if (!in_prepass(rel, pixel)) { return vec4<f32>(0.0); }
    return textureLoad(ssr_map, pixel, 0);
}

// Diffuse light bounced onto the surface at `rel` from nearby surfaces on screen, as radiance
// (multiply by the diffuse color), or 0 where screen-space GI is off or `rel` isn't what the
// prepass drew.
fn screen_gi(rel: vec3<f32>) -> vec3<f32> {
    if (frame.reflections.w <= 0.0) { return vec3<f32>(0.0); }
    let pixel = vec2<i32>(floor(pixel_of(rel)));
    if (!in_prepass(rel, pixel)) { return vec3<f32>(0.0); }
    return textureLoad(gi_map, pixel, 0).rgb * frame.reflections.w;
}

// Ambient occlusion with interreflections (Jimenez et al. 2016, "Practical Real-Time Strategies
// for Accurate Indirect Occlusion"): bright surfaces bounce light into their own creases.
fn ao_multibounce(visibility: f32, albedo: vec3<f32>) -> vec3<f32> {
    let a = 2.0404 * albedo - 0.3324;
    let b = -4.7951 * albedo + 0.6417;
    let c = 2.7552 * albedo + 0.6903;
    return max(vec3<f32>(visibility), ((visibility * a + b) * visibility + c) * visibility);
}

// Occlusion of reflected environment light from ambient occlusion (Lagarde & de Rousiers 2014).
// `roughness` is the squared (alpha) roughness.
fn specular_occlusion(n_dot_v: f32, visibility: f32, roughness: f32) -> f32 {
    return saturate(pow(n_dot_v + visibility, exp2(-16.0 * roughness - 1.0)) - 1.0 + visibility);
}

// The view-space direction through screen `uv` at view depth 1 (z = -1), through the
// unjittered projection: off-axis ones too (a portal's view, portal.rs).
fn view_ray_at_uv(uv: vec2<f32>) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    // The jitter moves the projection's center by `-jitter` (frame.rs).
    let center = vec2<f32>(frame.proj[2][0], frame.proj[2][1]) + frame.jitter.xy;
    return vec3<f32>((ndc + center) / vec2<f32>(frame.proj[0][0], frame.proj[1][1]), -1.0);
}

// ---------------------------------------------------------------- prepass output
// What a feature's prepass fragment shader returns (`RenderFeature::draw_prepass`; targets from
// `GpuShared::prepass_targets`). Fill it with `prepass_output`.
struct PrepassOutput {
    @location(0) normal: vec4<f32>,  // octahedral world normal xy, perceptual roughness, 1
    @location(1) motion: vec2<f32>,  // screen motion since last frame (uv units, current - previous)
};

// Unjittered clip position of a camera-relative point, for motion vectors. Pass it from the
// vertex to the fragment shader as a vec4 and hand it to `prepass_output`.
fn motion_clip(rel: vec3<f32>) -> vec4<f32> {
    return frame.unjittered_view_proj * vec4<f32>(rel, 1.0);
}

// Clip position of where a point was last frame, from its position relative to LAST frame's
// camera (`prev_rel`). For geometry that doesn't move in the world use `static_prev_rel(rel)`.
fn prev_motion_clip(prev_rel: vec3<f32>) -> vec4<f32> {
    return frame.prev_view_proj * vec4<f32>(prev_rel, 1.0);
}

// Last frame's camera-relative position of a point that is fixed in the world.
fn static_prev_rel(rel: vec3<f32>) -> vec3<f32> {
    return rel + frame.camera_delta.xyz;
}

// Prepass output from the shaded normal (world space, unit), perceptual roughness and the two
// interpolated motion clip positions.
fn prepass_output(normal: vec3<f32>, roughness: f32, clip_now: vec4<f32>, clip_prev: vec4<f32>) -> PrepassOutput {
    var out: PrepassOutput;
    out.normal = vec4<f32>(oct_encode(normal), roughness, 1.0);
    var motion = vec2<f32>(0.0);
    if (clip_prev.w > 1e-6 && clip_now.w > 1e-6) {
        motion = (clip_now.xy / clip_now.w - clip_prev.xy / clip_prev.w) * vec2<f32>(0.5, -0.5);
    }
    out.motion = motion;
    return out;
}

// What `prepass_output_thin` writes to the normal's w: a sheet with nothing behind its face
// (a leaf, a petal, cloth, a card), so screen-space shadows take it as a plane, not a solid.
const PREPASS_THIN: f32 = 3.0;

// `prepass_output` for a thin sheet (double-sided or alpha-masked materials).
fn prepass_output_thin(normal: vec3<f32>, roughness: f32, clip_now: vec4<f32>, clip_prev: vec4<f32>) -> PrepassOutput {
    var out = prepass_output(normal, roughness, clip_now, clip_prev);
    out.normal.w = PREPASS_THIN;
    return out;
}

// The normal's w of a swaying mesh's pixel while the sun's rays trace (`CUT_RAY_SUN`): 0.9 in
// place of 1, 3.9 in place of `PREPASS_THIN`. Every other reader of w takes them as it takes
// 1 and 3 (written, not the ground's 0.75, not skin, thin or not), and the sun's rays leave
// the pixel to the shadow maps, which draw it swaying (`prepass_sways`).
const PREPASS_SWAY: f32 = 0.9;
const PREPASS_THIN_SWAY: f32 = 3.9;

// `w` (1 or `PREPASS_THIN`, as the prepass wrote it) marked as swaying where `sways` and the
// sun's rays trace.
fn prepass_sway_mark(w: f32, sways: bool) -> f32 {
    if (!sways || !trial_cut_more(CUT_RAY_SUN)) { return w; }
    return select(PREPASS_SWAY, PREPASS_THIN_SWAY, w > PREPASS_THIN - 0.5);
}

// Whether a prepass normal's w marks a swaying mesh (`prepass_sway_mark`).
fn prepass_sways(w: f32) -> bool {
    return abs(w - PREPASS_SWAY) < 0.05 || abs(w - PREPASS_THIN_SWAY) < 0.05;
}

// `prepass_output` for a surface whose diffuse light scatters under it (skin): the subsurface
// pass (subsurface.rs) blurs its diffuse light with the skin's profile, `strength` (0..1) of
// the profile's reach. Its scene pass must write its specular light (pre-exposed, in the same
// units as the color) to alpha, so highlights stay sharp; the pass sets alpha back to 1.
fn prepass_output_subsurface(
    normal: vec3<f32>,
    roughness: f32,
    clip_now: vec4<f32>,
    clip_prev: vec4<f32>,
    strength: f32,
) -> PrepassOutput {
    var out = prepass_output(normal, roughness, clip_now, clip_prev);
    out.normal.w = 1.0 + saturate(strength);
    return out;
}

// Wind displacement for a vertex: `sway` meters at the top (`height01` = 1), none at the root.
fn wind_offset(rel: vec3<f32>, height01: f32, sway: f32) -> vec3<f32> {
    return plant_sway(rel.xz + frame.gust_offset.xy, height01, sway, frame.plant_wind, frame.gusts, frame.time.x, false);
}

// `wind_offset` last frame, at `prev_rel`, last frame's camera-relative position of the
// unswayed vertex (motion vectors).
fn wind_offset_prev(prev_rel: vec3<f32>, height01: f32, sway: f32) -> vec3<f32> {
    return plant_sway(prev_rel.xz + frame.gust_offset.zw, height01, sway, frame.plant_wind_prev, frame.gusts_prev, frame.time.x - frame.time.z, false);
}

// How a swaying vertex at camera-relative `rel` gives way to the frame's benders
// (`frame.benders`, see `bender_push`).
fn bender_offset(rel: vec3<f32>, height01: f32, weight: f32) -> vec3<f32> {
    var o = vec3<f32>(0.0);
    let n = min(u32(frame.shading.y), 16u);
    for (var i = 0u; i < n; i++) {
        o += bender_push(rel, frame.benders[i], height01, weight);
    }
    return bender_limit(o);
}

// ---------------------------------------------------------------- shadows
const SHADOW_BLOCKER_TAPS: i32 = 8;
// The fewest blocker and filter taps a pixel takes (see `cascade_visibility`).
const SHADOW_MIN_TAPS: i32 = 4;
const GOLDEN_ANGLE: f32 = 2.39996323;

// Per-pixel noise in [0, 1) that changes every frame when temporal anti-aliasing is on (its
// history averages it out); fixed otherwise.
fn frame_noise(pixel: vec2<f32>) -> f32 {
    var offset = 0.0;
    if (any(frame.jitter.zw != vec2<f32>(0.0))) {
        offset = f32(u32(frame.time.w) % 64u) * 5.588238;
    }
    return interleaved_gradient_noise(pixel + offset);
}

// Whether a dithered instance (`DitherFade`, or a mesh cross-fading into its impostor) draws this
// pixel. `dither` 0 draws them all; a positive share hides the pixels whose `frame_noise` is
// below it, a negative one keeps only those below its negation, so `t` and `-t` split the pixels
// between them.
//
// A program that takes screen derivatives (dpdx, dpdy, fwidth, or textureSample's own) discards
// by this only after taking them and reading the textures they pick levels for: they come
// from the four pixels of a 2x2 block, and a pixel of the block discarded first stops, so the
// others read at whatever level the broken differences pick (on lavapipe the smallest: a
// fading mesh's textures came out speckled with their average color). Reads at a level of
// their own (impostor.wgsl) need no such care.
fn dither_keeps(dither: f32, pixel: vec2<f32>) -> bool {
    if (dither == 0.0) { return true; }
    let n = frame_noise(pixel);
    return select((n < -dither), (n >= dither), dither > 0.0);
}

// Point i of n on a Vogel (sunflower) disk of radius 1, turned by `angle`.
// Parts of the shading switched off to measure what they cost (`RenderSettings::debug_skip`,
// the bits of settings.rs `shade_skip`; none in a normal frame).
const SKIP_SUN_SHADOW_MAPS: u32 = 1u;
const SKIP_CAPSULES: u32 = 2u;
const SKIP_SKY_VOLUMES: u32 = 4u;
const SKIP_PROBE_LOOKUP: u32 = 8u;
const SKIP_SPECULAR_SKY: u32 = 16u;
const SKIP_POINT_LIGHTS: u32 = 32u;
const SKIP_SURFACE_FOG: u32 = 64u;
const SKIP_LIGHTING: u32 = 128u;
const SKIP_TERRAIN_TEXTURES: u32 = 256u;
const SKIP_TERRAIN_NOISE: u32 = 512u;
const SKIP_TERRAIN: u32 = 1024u;
const SKIP_MESH_SCENE: u32 = 2048u;
const SKIP_MESH_PREPASS_MATERIAL: u32 = 4096u;
const SKIP_SKY_MAP_TAPS: u32 = 8192u;
// The screen light pass writes no sun and no fog: with `CUT_SCREEN_LIGHT` on, the pixels whose
// shading takes its light from the maps lose their sunlight and the rest keep it; with
// `CUT_SCREEN_FOG`, they lose their fog and haze.
const SKIP_SCREEN_LIGHT_SUN: u32 = 16384u;
// With `CUT_GROUND_ONCE`: the ground's pixels colored once a pixel are drawn magenta, the rest of
// the ground green (32768 is the local triangle view's, engine-perf/triangle-view).
const SKIP_SHOW_GROUND_ONCE: u32 = 65536u;
// With `CUT_MESHES_ONCE`: the pixels lit from the stored material are drawn magenta.
const SKIP_SHOW_MESHES_ONCE: u32 = 131072u;
// (262144 to 2097152 are read on the CPU: settings.rs `shade_skip`. 262144, the counts, is
// also read by ray_sun.wgsl's `cs_sun_trace`, and by ray_reflect.wgsl and ray_mirror.wgsl
// (`COUNT_REFLECTIONS`).)
// Hair and fur points take a flat color instead of their light (strands_raster.wgsl): what
// lighting them costs, apart from placing, sorting and drawing them.
const SKIP_STRAND_LIGHT: u32 = 4194304u;
// Hair and fur as before 17 Nov 2026: strands hidden behind the scene are lit and sorted too,
// and every pixel of a tile works out its distance to every segment in it (and far grooms
// draw more strands, on the CPU). The highest bit the shaders are given.
const SKIP_STRANDS_OLD_WAY: u32 = 8388608u;

fn shade_skip(bit: u32) -> bool {
    return (u32(frame.shading.z) & bit) != 0u;
}

// Cheaper ways to draw the same picture that are being measured before they become the way it
// is drawn (`RenderSettings::trial_cuts`, the bits of settings.rs `trial_cut`; none by default).
const CUT_SKY_RING_TAPS: u32 = 1u;
const CUT_TERRAIN_ANISO_8: u32 = 2u;
const CUT_TERRAIN_ANISO_4: u32 = 4u;
const CUT_TERRAIN_COPY_ANISO: u32 = 8u;
const CUT_TERRAIN_FADE_ANISO: u32 = 16u;
const CUT_TERRAIN_COPY_SINGLE: u32 = 32u;
const CUT_SHADOW_UMBRA: u32 = 64u;
const CUT_SUN_MARCH_STEPS: u32 = 128u;
const CUT_SPECULAR_SKY_TAPS: u32 = 256u;
const CUT_SCREEN_LIGHT: u32 = 512u;
const CUT_TILED_LAMPS: u32 = 1024u;
const CUT_SCREEN_FOG: u32 = 2048u;
// (4096 and 8192: the ground's grid lines, CPU side.)
const CUT_GROUND_ONCE: u32 = 16384u;
// (32768: meshes work out their material once, mesh_feature.rs "once"; 65536: their scene
// program after the depth test; 131072: their depth first, in the shared prepass; 262144:
// alpha-tested ones in that depth step too; 524288: meshes in bands of distance, nearest
// first. CPU side.)
const CUT_TERRAIN_ROCK_SINGLE: u32 = 1048576u;
// With `CUT_SCREEN_LIGHT`: a thin sheet (leaf, petal, cloth) reads the sun's shadows itself,
// from its face's sunlit side as without the pass. The pass only has the shading normal,
// which foliage bends away from the face, so it reads them from another side.
const CUT_THIN_OWN_SUN: u32 = 2097152u;
// World reflections trace every other texel a frame; the rest take last frame's (probe_gi.wgsl
// `cs_reflect`).
const CUT_REFLECTIONS_ALTERNATE: u32 = 8388608u;

fn trial_cut(bit: u32) -> bool {
    return (u32(frame.shading.w) & bit) != 0u;
}

// `RenderSettings::trial_cuts_more` (the first set of 24 is full).
// The haze table's atmosphere carried on from slice to slice (aerial.wgsl).
const CUT_AERIAL_STEPWISE: u32 = 1u;
// `trial_cut_more::RAY_SUN`: the sun's rays from the prepass's pixels (ray_sun.wgsl), and the
// prepass's mark of what sways (`prepass_sway_mark`).
const CUT_RAY_SUN: u32 = 128u;

fn trial_cut_more(bit: u32) -> bool {
    return (u32(frame.sun_camera.w) & bit) != 0u;
}

fn vogel_disk(i: i32, n: i32, angle: f32) -> vec2<f32> {
    let r = sqrt((f32(i) + 0.5) / f32(n));
    let theta = f32(i) * GOLDEN_ANGLE + angle;
    return vec2<f32>(cos(theta), sin(theta)) * r;
}

// Sun visibility (0 = in shadow, 1 = lit) at camera-relative `rel` with normal `n`: the shadow
// cascades out to `RenderSettings::shadow_distance`, blending over their last tenth into the
// far shadow map (big casters only, out to `far_shadow_distance`; `far_shadow_visibility`).
fn shadow_factor(rel: vec3<f32>, n: vec3<f32>) -> f32 {
    if (frame.sun_color.w < 0.5 || shade_skip(SKIP_SUN_SHADOW_MAPS)) { return 1.0; }
    // Cascades are squares centred on the camera (they don't turn with it), so a cascade holds
    // every point nearer than its split: pick by distance, not view depth.
    let depth = length(rel);
    let noise = frame_noise(pixel_of(rel));
    let reach = frame.shadow_splits[3];
    let near = saturate((reach - depth) / (reach * 0.1));
    var s = 1.0;
    if (near > 0.0) { s = cascade_visibility(rel, n, depth, noise); }
    if (near < 1.0) { s = mix(far_shadow_visibility(rel, n, noise), s, near); }
    if (frame.distant_shadows.z > 0.5) { s = min(s, inset_visibility(rel, n, noise)); }
    return s;
}

// Sun visibility from the people's inset shadow maps (shadows.rs `ShadowInset`; 1 outside
// their bodies' spheres). Each map holds only its person, what they wear and what they hold, at
// a millimeter or two per texel, so a nose, a hat brim or an arm shades the face and body
// crisply where the cascades' texels are centimeters across (Unreal's per-object "inset"
// shadows). A short blocker search sizes the penumbra by the sun's disc, as the cascades do.
fn inset_visibility(rel: vec3<f32>, n: vec3<f32>, noise: f32) -> f32 {
    let count = min(u32(frame.distant_shadows.z), 4u);
    let size = max(frame.distant_shadows.w, 1.0);
    let l = frame.sun_dir.xyz;
    let n_dot_l = dot(n, l);
    let slope = min(sqrt(max(1.0 - n_dot_l * n_dot_l, 0.0)) / max(abs(n_dot_l), 0.2), 5.0);
    let tan_sun = tan(frame.sun_dir.w) * frame.effects.z;
    let angle = noise * TAU;
    var v = 1.0;
    for (var i = 0u; i < count; i++) {
        let sphere = frame.shadow_inset_spheres[i];
        let d = length(rel - sphere.xyz);
        if (d >= sphere.w) { continue; }
        let m = frame.shadow_insets[i];
        let texel_world = 2.0 * sphere.w / size;
        let z_per_meter = length(vec3<f32>(m[0].z, m[1].z, m[2].z));
        let p = rel + n * (2.0 * texel_world * (1.0 - 0.5 * saturate(n_dot_l)));
        let lp = m * vec4<f32>(p, 1.0);
        let uv = lp.xy * vec2<f32>(0.5, -0.5) + 0.5;
        if (any(uv < vec2(0.0)) || any(uv > vec2(1.0)) || lp.z > 1.0) { continue; }
        let texel = 1.0 / size;
        let z = lp.z - texel_world * (1.0 + slope) * z_per_meter;
        // Blockers within a 12-texel disc: how far they are sizes the penumbra.
        var blocker_sum = 0.0;
        var blockers = 0.0;
        for (var k = 0; k < 6; k++) {
            let o = vogel_disk(k, 6, angle) * 12.0 * texel;
            let b = textureSampleLevel(inset_shadow_map, sky_occlusion_sampler, uv + o, i, 0);
            if (b < z) {
                blocker_sum += b;
                blockers += 1.0;
            }
        }
        if (blockers < 0.5) { continue; }
        let distance = max(z - blocker_sum / blockers, 0.0) / max(z_per_meter, 1e-9);
        // At least 2.5 texels: hair (0.1-0.6 mm) lands in the map as one-texel ribbons (1-2 mm),
        // which a one-texel filter showed as hard dark dashes on a sweater under hair ends.
        let radius = clamp(distance * tan_sun / texel_world, 2.5, 10.0);
        let z_ref = z - radius * texel_world * slope * z_per_meter * 0.5;
        var sum = 0.0;
        for (var k = 0; k < 10; k++) {
            let o = vogel_disk(k, 10, angle) * radius * texel;
            sum += textureSampleCompareLevel(inset_shadow_map, shadow_sampler, uv + o, i, z_ref);
        }
        // Fade out over the sphere's outer sixth, into the cascades alone.
        let fade = saturate((sphere.w - d) / (0.17 * sphere.w));
        v = min(v, mix(1.0, sum * 0.1, fade));
    }
    return v;
}

// The lamp shadow faces' near plane, meters (lamp_shadows.rs `LAMP_SHADOW_NEAR_M`).
const LAMP_SHADOW_NEAR: f32 = 0.05;

// A lamp's shadow map slot plus one, 0 for none (frame.rs `lamp_radius_with_shadow`).
fn lamp_shadow_slot(light: PointLight) -> u32 {
    return (bitcast<u32>(light.color_radius.w) >> 5u) & 0x7fu;
}

// The near slots (lamp_shadows.rs `MAX_LAMP_SHADOWS`); far ones follow.
const NEAR_LAMP_SHADOWS: u32 = 4u;

// The face of a lamp's cube that sees direction `d` from the lamp: the major axis (+x 0, -x 1,
// +y 2, -y 3, +z 4, -z 5).
fn lamp_face(d: vec3<f32>) -> u32 {
    let a = abs(d);
    if (a.x >= a.y && a.x >= a.z) { return select(1u, 0u, d.x >= 0.0); }
    if (a.y >= a.z) { return select(3u, 2u, d.y >= 0.0); }
    return select(5u, 4u, d.z >= 0.0);
}

// A face's right, up and forward axes, as columns (lamp_shadows.rs `FACES`).
fn lamp_face_axes(face: u32) -> mat3x3<f32> {
    let x = vec3<f32>(1.0, 0.0, 0.0);
    let y = vec3<f32>(0.0, 1.0, 0.0);
    let z = vec3<f32>(0.0, 0.0, 1.0);
    switch face {
        case 0u: { return mat3x3<f32>(z, y, x); }
        case 1u: { return mat3x3<f32>(-z, y, -x); }
        case 2u: { return mat3x3<f32>(-x, -z, y); }
        case 3u: { return mat3x3<f32>(-x, z, -y); }
        case 4u: { return mat3x3<f32>(-x, y, z); }
        default: { return mat3x3<f32>(x, y, -z); }
    }
}

// Standard depth in a lamp's face of a point `ma` meters along the face's forward axis
// (lamp_shadows.rs `face_view_proj`), and back.
fn lamp_shadow_depth(ma: f32, far: f32) -> f32 {
    return far / (far - LAMP_SHADOW_NEAR) * (1.0 - LAMP_SHADOW_NEAR / max(ma, 1e-4));
}
fn lamp_shadow_distance(depth: f32, far: f32) -> f32 {
    return LAMP_SHADOW_NEAR / max(1.0 - depth * (far - LAMP_SHADOW_NEAR) / far, 1e-6);
}

// Where direction `d` from a lamp lands in its slot's maps: texture coordinates, layer, and
// the distance along that face's forward axis (z), so each tap of a filter that crosses a
// cube edge reads the face that sees it.
fn lamp_shadow_place(d: vec3<f32>, slot: u32) -> vec4<f32> {
    let face = lamp_face(d);
    let axes = lamp_face_axes(face);
    let ma = max(dot(d, axes[2]), 1e-4);
    let xy = vec2<f32>(dot(d, axes[0]), dot(d, axes[1])) / ma;
    return vec4<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5, ma, f32(slot * 6u + face));
}

// One compare of a shadowed lamp's map at camera-relative `rel`: for the fog, where the
// froxels and their history filter it.
fn lamp_shadow_point(light: PointLight, rel: vec3<f32>) -> f32 {
    let slot1 = lamp_shadow_slot(light);
    if (slot1 == 0u || frame.lamp_shadows.x < 0.5) { return 1.0; }
    if (slot1 > NEAR_LAMP_SHADOWS) {
        let far_slot = min(slot1 - 1u - NEAR_LAMP_SHADOWS, 122u);
        let drawn = frame.lamp_far_at[far_slot];
        let far = max(drawn.w, 2.0 * LAMP_SHADOW_NEAR);
        let q = lamp_shadow_place(rel - drawn.xyz, far_slot);
        let step = 2.0 * q.z / max(frame.lamp_shadows.z, 1.0);
        let z = lamp_shadow_depth(q.z - 2.0 * step, far);
        return textureSampleCompareLevel(lamp_far_shadow_map, shadow_sampler, q.xy, i32(q.w), z);
    }
    // From where its maps were drawn (within its slack of the lamp, `LAMP_SHADOW_SLACK`).
    let drawn = frame.lamp_shadow_at[min(slot1 - 1u, 3u)];
    let far = max(drawn.w, 2.0 * LAMP_SHADOW_NEAR);
    let q = lamp_shadow_place(rel - drawn.xyz, slot1 - 1u);
    let step = 2.0 * q.z / max(frame.lamp_shadows.y, 1.0);
    let z = lamp_shadow_depth(q.z - 2.0 * step, far);
    return textureSampleCompareLevel(lamp_shadow_map, shadow_sampler, q.xy, i32(q.w), z);
}

// A far lamp's shadow (`lamp_shadow` for slots past the near ones): its small map filtered
// with a fixed disc of taps a little wider than a texel or the lamp's own size makes its
// penumbra, with no blocker search. Seen from the far side of a street, a lantern's shadows
// need to keep its light off the walls it can't see, not draw a candle's crisp edges.
fn far_lamp_shadow(light: PointLight, rel: vec3<f32>, n: vec3<f32>, noise: f32, slot: u32) -> f32 {
    let size = max(frame.lamp_shadows.z, 1.0);
    let drawn = frame.lamp_far_at[slot];
    let at = drawn.xyz;
    let far = max(drawn.w, 2.0 * LAMP_SHADOW_NEAR);
    let to_light = at - rel;
    let dist = max(length(to_light), 1e-3);
    let n_dot_l = dot(n, to_light / dist);
    let slope = min(sqrt(max(1.0 - n_dot_l * n_dot_l, 0.0)) / max(abs(n_dot_l), 0.2), 5.0);
    let texel_world = 2.0 * dist / size;
    let d = rel + n * (1.5 * texel_world * (1.0 - 0.5 * saturate(n_dot_l))) - at;
    let face = lamp_face(d);
    let axes = lamp_face_axes(face);
    let ma = max(dot(d, axes[2]), 1e-4);
    let step = 2.0 * ma / size;
    let right = axes[0] * step;
    let up = axes[1] * step;
    let angle = noise * TAU;
    let lamp_radius = max(light.color_radius.w, 0.005);
    let radius = clamp(lamp_radius / step, 1.0, 3.0);
    let bias = step * (1.0 + slope) * (1.0 + 0.5 * radius);
    var sum = 0.0;
    for (var k = 0; k < 5; k++) {
        let o = vogel_disk(k, 5, angle) * radius;
        let q = lamp_shadow_place(d + right * o.x + up * o.y, slot);
        let z = lamp_shadow_depth(q.z - bias, far);
        sum += textureSampleCompareLevel(lamp_far_shadow_map, shadow_sampler, q.xy, i32(q.w), z);
    }
    return sum * 0.2;
}

// How much of a shadowed lamp (`lamp_shadow_slot`) reaches camera-relative `rel` with
// geometric normal `n` past what stands between them: 1 for lamps without a map. A short
// blocker search sizes the penumbra by the lamp's radius (a hearth's soft shadows, a candle's
// crisp ones), as the sun's maps do with its disc; taps step around the receiver across the
// face and onto the next one at a cube edge.
fn lamp_shadow(light: PointLight, rel: vec3<f32>, n: vec3<f32>, noise: f32) -> f32 {
    let slot1 = lamp_shadow_slot(light);
    if (slot1 == 0u || frame.lamp_shadows.x < 0.5) { return 1.0; }
    if (slot1 > NEAR_LAMP_SHADOWS) {
        return far_lamp_shadow(light, rel, n, noise, min(slot1 - 1u - NEAR_LAMP_SHADOWS, 122u));
    }
    let slot = slot1 - 1u;
    let size = max(frame.lamp_shadows.y, 1.0);
    // The maps are looked up from where they were drawn: a lamp that strayed less than its
    // slack (`LAMP_SHADOW_SLACK`) since keeps them, and looked up from where it is now, every
    // surface near a caster would compare against depths seen from elsewhere (dark blotches
    // round a wavering torch's shadows).
    let drawn = frame.lamp_shadow_at[min(slot, 3u)];
    let at = drawn.xyz;
    let far = max(drawn.w, 2.0 * LAMP_SHADOW_NEAR);
    let to_light = at - rel;
    let dist = max(length(to_light), 1e-3);
    let n_dot_l = dot(n, to_light / dist);
    let slope = min(sqrt(max(1.0 - n_dot_l * n_dot_l, 0.0)) / max(abs(n_dot_l), 0.2), 5.0);
    // A texel's width at the receiver (a face spans twice its distance).
    let texel_world = 2.0 * dist / size;
    let d = rel + n * (1.5 * texel_world * (1.0 - 0.5 * saturate(n_dot_l))) - at;
    let face = lamp_face(d);
    let axes = lamp_face_axes(face);
    let ma = max(dot(d, axes[2]), 1e-4);
    let step = 2.0 * ma / size;
    let right = axes[0] * step;
    let up = axes[1] * step;
    let angle = noise * TAU;
    let lamp_radius = max(light.color_radius.w, 0.005);
    // Blockers in reach of the lamp's disc: how far they are from the lamp sizes the penumbra.
    // A big light (a bonfire, a ruin's embers, a hearth) searches and filters wider, with more
    // taps: its penumbra runs to a meter where a candle's is a finger's width. Both were held
    // to a dozen texels, and a big light's shadows came out as hard and blocky as a candle's.
    let search = clamp(4.0 * lamp_radius / step, 2.0, LAMP_SEARCH_MAX);
    let search_taps = select(6, 12, search > 16.0);
    var near_sum = 0.0;
    var blockers = 0.0;
    for (var k = 0; k < search_taps; k++) {
        let o = vogel_disk(k, search_taps, angle) * search;
        let q = lamp_shadow_place(d + right * o.x + up * o.y, slot);
        let z = lamp_shadow_depth(q.z - step * (1.0 + slope), far);
        let b = textureSampleLevel(lamp_shadow_map, sky_occlusion_sampler, q.xy, i32(q.w), 0);
        if (b < z) {
            near_sum += saturate(lamp_shadow_distance(b, far) / q.z);
            blockers += 1.0;
        }
    }
    if (blockers < 0.5) { return 1.0; }
    let t = max(near_sum / blockers, 0.02);
    let radius = clamp(lamp_radius * (1.0 - t) / t / step, 1.0, LAMP_SEARCH_MAX);
    let bias = step * (0.75 + 0.75 * slope + 0.5 * min(radius, 12.0) * slope);
    let taps = select(10, 20, radius > 12.0);
    var sum = 0.0;
    for (var k = 0; k < taps; k++) {
        let o = vogel_disk(k, taps, angle) * radius;
        let q = lamp_shadow_place(d + right * o.x + up * o.y, slot);
        let z = lamp_shadow_depth(q.z - bias, far);
        sum += textureSampleCompareLevel(lamp_shadow_map, shadow_sampler, q.xy, i32(q.w), z);
    }
    return sum / f32(taps);
}

// The widest a lamp's blocker search and penumbra filter reach, texels of its map.
const LAMP_SEARCH_MAX: f32 = 96.0;

// Sun visibility from the shadow cascades at camera distance `depth` (within their reach).
//
// Percentage-closer soft shadows: a blocker search estimates how far the caster is from the
// receiver, and the filter grows with that distance times the sun's angular size
// (`RenderSettings::sun_penumbra_scale`): crisp where things touch the ground, soft at the end of
// a tree's shadow. Filter taps are rotated per pixel, and cascades blend with a dithered band.
fn cascade_visibility(rel: vec3<f32>, n: vec3<f32>, depth: f32, noise: f32) -> f32 {
    var cascade = 0u;
    for (var i = 0u; i < 3u; i++) {
        if (depth > frame.shadow_splits[i]) { cascade = i + 1u; }
    }
    // Dither into the next cascade over the last 10% of this one.
    if (cascade < 3u) {
        let split = frame.shadow_splits[cascade];
        let band = split * 0.1;
        if (depth > split - band && noise > (split - depth) / band) { cascade += 1u; }
    }
    let map_size = frame.shadow_params.w;
    // World size of one shadow texel in this cascade, and NDC depth per meter (orthographic).
    let m = frame.shadow_cascades[cascade];
    let texel_world = 2.0 / (map_size * length(vec3<f32>(m[0].x, m[1].x, m[2].x)));
    let z_per_meter = length(vec3<f32>(m[0].z, m[1].z, m[2].z));
    let l = frame.sun_dir.xyz;
    let n_dot_l = dot(n, l);
    let normal_bias = frame.shadow_params.y * texel_world * (1.0 - 0.5 * saturate(n_dot_l));
    let p = rel + n * normal_bias;
    let lp = m * vec4<f32>(p, 1.0);
    let uv = lp.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let z = lp.z - frame.shadow_params.x;
    if (any(uv < vec2(0.0)) || any(uv > vec2(1.0)) || z > 1.0) { return 1.0; }
    let texel = 1.0 / map_size;
    let angle = noise * TAU;
    let tan_sun = tan(frame.sun_dir.w) * frame.effects.z;
    let min_radius = max(frame.shadow_params.z, 0.5);

    // Shadow texels per screen pixel here. The taps below rotate per pixel and frame, so a disk
    // a pixel or two across needs only a few of them a frame: the anti-aliasing's history
    // averages the rest (the far cascades, where a texel is about a pixel; Unreal and Frostbite
    // likewise filter their far cascades with fewer samples than the near ones).
    let pixel_world = view_depth(rel) * 2.0 / max(abs(frame.proj[1][1]) * frame.viewport.y, 1e-6);
    let texel_px = texel_world / max(pixel_world, 1e-6);

    // Blocker search over the largest penumbra a caster up to 30 m away could make.
    let search = clamp(30.0 * tan_sun / texel_world, min_radius, 16.0);
    let search_px = search * texel_px;
    let blocker_taps = clamp(i32(ceil(2.0 * search_px * search_px)), SHADOW_MIN_TAPS, SHADOW_BLOCKER_TAPS);
    var blocker_sum = 0.0;
    var blockers = 0.0;
    for (var i = 0; i < blocker_taps; i++) {
        let o = vogel_disk(i, blocker_taps, angle) * search * texel;
        let d = textureSampleLevel(shadow_map, sky_occlusion_sampler, uv + o, cascade, 0);
        if (d < z) {
            blocker_sum += d;
            blockers += 1.0;
        }
    }
    if (blockers < 0.5) { return 1.0; }
    // Every search tap found a caster: taken as deep in shadow. Not quite what the filter
    // would find: where a soft shadow lets a little light in, the filter's finer and (for
    // casters far above) wider disc still catches some that the search missed, so the faint
    // outer rim of dappled light is trimmed (forest pair, 10 Nov: 1% of pixels darker).
    if (trial_cut(CUT_SHADOW_UMBRA) && blockers > f32(blocker_taps) - 0.5) { return 0.0; }
    let blocker_distance = max(z - blocker_sum / blockers, 0.0) / max(z_per_meter, 1e-9);
    let radius = clamp(blocker_distance * tan_sun / texel_world, min_radius, 24.0);
    // Wider filters reach further across sloped receivers: bias with the slope.
    let slope = sqrt(max(1.0 - n_dot_l * n_dot_l, 0.0)) / max(abs(n_dot_l), 0.2);
    let z_ref = z - radius * texel_world * min(slope, 5.0) * z_per_meter * 0.5;

    // Filter taps: `RenderSettings::shadow_filter_taps` (fewer in planar reflections), down to
    // about four per pixel the filter covers (at least `SHADOW_MIN_TAPS`).
    let filter_px = radius * texel_px;
    let max_taps = clamp(i32(frame.shading.x), 1, 64);
    let taps = clamp(i32(ceil(4.0 * filter_px * filter_px)), min(SHADOW_MIN_TAPS, max_taps), max_taps);
    var sum = 0.0;
    for (var i = 0; i < taps; i++) {
        let o = vogel_disk(i, taps, angle) * radius * texel;
        sum += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + o, cascade, z_ref);
    }
    return sum / f32(taps);
}

// Sun visibility from the far shadow map: one coarse map around the camera (texels of several
// meters) holding only big casters, so mountains shade the valley and ridges shade themselves
// kilometers away. 1 where it is off or doesn't reach; fades out over its outer tenth.
const FAR_SHADOW_TAPS: i32 = 12;

fn far_shadow_visibility(rel: vec3<f32>, n: vec3<f32>, noise: f32) -> f32 {
    let params = frame.far_shadow_params;
    let reach = params.x;
    if (reach <= 0.0) { return 1.0; }
    let dist = length(rel);
    let fade = saturate((reach - dist) / (reach * 0.1));
    if (fade <= 0.0) { return 1.0; }
    let texel_world = params.y;
    let z_per_meter = params.z;
    let layer = i32(params.w);
    let l = frame.sun_dir.xyz;
    let n_dot_l = dot(n, l);
    // Surfaces facing away from the sun are dark anyway; their own texels must not shade them.
    let normal_bias = frame.shadow_params.y * texel_world * (1.0 - 0.5 * saturate(n_dot_l));
    let lp = frame.far_shadow * vec4<f32>(rel + n * normal_bias, 1.0);
    let uv = lp.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if (any(uv < vec2(0.0)) || any(uv > vec2(1.0)) || lp.z > 1.0) { return 1.0; }
    // A fixed filter of a texel and a half: wider than the sun's penumbra of a ridge a few
    // kilometers away, so edges stay smooth at this resolution. Biased with the slope like the
    // cascades.
    let radius = 1.5;
    let slope = sqrt(max(1.0 - n_dot_l * n_dot_l, 0.0)) / max(abs(n_dot_l), 0.2);
    let z_ref = lp.z - frame.shadow_params.x - (0.5 + radius * min(slope, 5.0) * 0.5) * texel_world * z_per_meter;
    let texel = 1.0 / frame.shadow_params.w;
    let angle = noise * TAU;
    var sum = 0.0;
    for (var i = 0; i < FAR_SHADOW_TAPS; i++) {
        let o = vogel_disk(i, FAR_SHADOW_TAPS, angle) * radius * texel;
        sum += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + o, layer, z_ref);
    }
    return mix(1.0, sum / f32(FAR_SHADOW_TAPS), fade);
}

// Screen-space contact shadow toward the sun: marches `frame.effects.y` meters through the
// prepass depth and returns 0 where something closer to the camera blocks the ray. Catches the
// small shadows (pebbles, grass, a foot on the ground) the shadow map is too coarse for. Only
// for surfaces in the prepass, within 60 m.
//
// A solid caster is taken to fill a quarter meter (and more far off) behind its front face. A
// thin sheet (`PREPASS_THIN`: a leaf, a petal) fills nothing behind it: the ray is blocked only
// where it crosses the sheet, within half a step of a sample. Taken as solid, a leaf
// 1 mm thick shaded every ray passing up to 25 cm behind it, a dark streak hanging under each
// leaf on the ground below it on screen (Foliage's garden beds).
const CONTACT_STEPS: i32 = 10;
const CONTACT_STEPS_CUT: i32 = 6;

// How wide the solid surface at prepass pixel `px` (linear depth `depth`) is on screen, m: its
// narrower extent of across and down the screen, each found by stepping out 2, 5, 12 and 30
// pixels to both sides until the surface ends: the depth leaves it by more than a few
// centimeters (whatever stands behind), or the surface turns more than 70 degrees from it (the
// ground at a root's foot, about as far away as the root). Wider than 61 pixels either way, or
// running off the screen, counts as unbounded (a large value).
fn contact_caster_width(px: vec2<i32>, depth: f32, size: vec2<i32>) -> f32 {
    let tolerance = max(0.03, depth * 0.01);
    let facing = oct_decode(textureLoad(prepass_normal, px, 0).xy);
    let pixel_m = 2.0 * depth / (frame.proj[1][1] * frame.viewport.y);
    var narrowest = 1e6;
    for (var axis = 0; axis < 2; axis++) {
        let dir = select(vec2<i32>(0, 1), vec2<i32>(1, 0), axis == 0);
        var across = 1.0;
        var bounded = true;
        for (var side = -1; side <= 1; side += 2) {
            var kept = 0.0;
            var edge = false;
            for (var k = 0; k < 4; k++) {
                let reach = select(select(select(30, 12, k == 2), 5, k == 1), 2, k == 0);
                let q = px + dir * (reach * side);
                if (any(q < vec2<i32>(0)) || any(q >= size)) { break; }
                let z = textureLoad(prepass_depth, q, 0);
                let uv = (vec2<f32>(q) + 0.5) / frame.viewport.xy;
                let turned = dot(oct_decode(textureLoad(prepass_normal, q, 0).xy), facing) < 0.34;
                if (z <= 0.0 || abs(scene_linear_depth(uv, z) - depth) > tolerance || turned) {
                    // Off the surface between the last step on it and this one.
                    across += 0.5 * (kept + f32(reach));
                    edge = true;
                    break;
                }
                kept = f32(reach);
            }
            bounded = bounded && edge;
        }
        if (bounded) {
            narrowest = min(narrowest, across * pixel_m);
        }
    }
    return narrowest;
}

fn contact_shadow(rel: vec3<f32>, n: vec3<f32>) -> f32 {
    let len = frame.effects.y;
    if (len <= 0.0) { return 1.0; }
    let depth = view_depth(rel);
    if (depth > 60.0) { return 1.0; }
    let pixel = pixel_of(rel);
    if (!in_prepass(rel, vec2<i32>(floor(pixel)))) { return 1.0; }
    let l = frame.sun_dir.xyz;
    let noise = frame_noise(pixel.yx + 17.0);
    let start = rel + n * (0.005 + depth * 0.002);
    let size = vec2<i32>(textureDimensions(prepass_depth));
    var shadow = 1.0;
    let steps = select(CONTACT_STEPS, CONTACT_STEPS_CUT, trial_cut(CUT_SUN_MARCH_STEPS));
    // The width of the first solid caster the ray passes behind, m (< 0: not measured yet).
    var width = -1.0;
    for (var i = 0; i < steps; i++) {
        let t = (f32(i) + noise) / f32(steps);
        let q = start + l * (len * t);
        let clip = frame.view_proj * vec4<f32>(q, 1.0);
        if (clip.w <= 0.0) { break; }
        let uv = clip.xy / clip.w * vec2<f32>(0.5, -0.5) + 0.5;
        if (any(uv <= vec2(0.0)) || any(uv >= vec2(1.0))) { break; }
        let px = vec2<i32>(uv * frame.viewport.xy);
        let z = textureLoad(prepass_depth, clamp(px, vec2<i32>(0), size - 1), 0);
        if (z <= 0.0) { continue; }
        let scene = scene_linear_depth(uv, z);
        let ray = view_depth(q);
        let diff = ray - scene;
        // In front of the ray by more than the depth noise, but not so far it's a separate
        // object floating in front (thickness).
        let bias = 0.01 + ray * 0.003;
        // Close to the lens a thing is taken no thicker than a twentieth of its distance (a
        // mushroom half a meter away, 3 cm): taken as 25 cm thick, it shaded the ground for a
        // hand's width behind it, a soft block wherever a small plant was seen up close.
        var thickness = min(0.25 + ray * 0.02, max(0.03, ray * 0.06));
        let caster = textureLoad(prepass_normal, clamp(px, vec2<i32>(0), size - 1), 0);
        // A solid thing is about as deep as it is wide: a root or a twig a few centimeters
        // across, taken as thick as the rule above, shaded every bit of ground whose ray passed
        // behind it, a dithered strip beside each root's foot and under each low arch. Its
        // width on screen, measured once (the first thing the ray passes behind), bounds it.
        if (diff > bias && diff < thickness && caster.w <= PREPASS_THIN - 0.5) {
            if (width < 0.0) {
                width = contact_caster_width(clamp(px, vec2<i32>(0), size - 1), scene, size);
            }
            thickness = min(thickness, width * 1.25 + bias);
        }
        var hit = diff > bias && diff < thickness;
        if (caster.w > PREPASS_THIN - 0.5 && diff < thickness) {
            // Where the ray crosses the sheet's plane (through the sheet's point under the
            // sample: the sample scaled back to the sheet's depth). Blocked only if that is
            // within half a step of this sample, ahead of the start (a sheet's own lit side
            // never shades itself), and on the sheet as the camera sees it there (not off its
            // edge in front of the ground).
            let sheet = oct_decode(caster.xy);
            let on_sheet = q * (scene / max(ray, 1e-4));
            let rate = len * dot(l, sheet);
            hit = false;
            if (abs(rate) > 1e-5) {
                let tc = -dot(start - on_sheet, sheet) / rate;
                if (tc > 0.0 && abs(tc - t) <= 0.5 / f32(steps)) {
                    let x = start + l * (len * tc);
                    let cx = frame.view_proj * vec4<f32>(x, 1.0);
                    if (cx.w > 0.0) {
                        let uvx = cx.xy / cx.w * vec2<f32>(0.5, -0.5) + 0.5;
                        let pxx = clamp(vec2<i32>(uvx * frame.viewport.xy), vec2<i32>(0), size - 1);
                        let zx = textureLoad(prepass_depth, pxx, 0);
                        let dx = view_depth(x);
                        hit = zx > 0.0 && abs(scene_linear_depth(uvx, zx) - dx) <= 0.01 + dx * 0.003;
                    }
                }
            }
        }
        if (hit) {
            // Fade with distance along the ray and toward the 60 m limit.
            shadow = mix(1.0, t * 0.5, 1.0 - smoothstep(40.0, 60.0, depth));
            break;
        }
    }
    return shadow;
}

// Sun shadows past the cascades' reach, marched through the prepass depth toward the sun
// (Bend Studio's screen-space shadows from Days Gone: bendstudio.com/blog/inside-bend-screen-
// space-shadows). The far shadow map holds only big casters, so without this the trees, rocks and
// houses past `shadow_splits[3]` lose their shadow and get it back with a pop as the camera
// nears. Returns 0 where something nearer the camera blocks the ray; fades in over the
// cascades' last tenth, where `shadow_factor` hands over to the far map. The march is 6 % of
// the distance (12-60 m) times `RenderSettings::distant_shadows`; 1 when that is 0. Eight
// steps, offset per pixel and frame (the anti-aliasing's history fills in between): 16 cost
// about a tenth of the ground's pixel time at the overview for no visible change.
const DISTANT_SHADOW_STEPS: i32 = 8;
const DISTANT_SHADOW_STEPS_CUT: i32 = 5;

fn distant_shadow(rel: vec3<f32>, n: vec3<f32>) -> f32 {
    let scale = frame.distant_shadows.x;
    if (scale <= 0.0 || frame.sun_color.w < 0.5) { return 1.0; }
    let dist = length(rel);
    let reach = frame.shadow_splits[3];
    let fade = smoothstep(reach * 0.9, reach, dist);
    if (fade <= 0.0) { return 1.0; }
    let pixel = pixel_of(rel);
    if (!in_prepass(rel, vec2<i32>(floor(pixel)))) { return 1.0; }
    let l = frame.sun_dir.xyz;
    let march = clamp(dist * 0.06, 12.0, 60.0) * scale;
    let noise = frame_noise(pixel.yx + 31.0);
    let start = rel + n * (0.1 + dist * 0.002);
    let size = vec2<i32>(textureDimensions(prepass_depth));
    // Casters are assumed this thick behind their front face: a trunk seen from the side
    // shouldn't throw a shadow as long as the view ray behind it.
    let thickness = clamp(march * 0.3, 3.0, 18.0);
    var lit = 1.0;
    let steps = select(DISTANT_SHADOW_STEPS, DISTANT_SHADOW_STEPS_CUT, trial_cut(CUT_SUN_MARCH_STEPS));
    for (var i = 0; i < steps; i++) {
        // Steps bunch up near the receiver, where small casters (a rock, a bush) are.
        let t = (f32(i) + noise) / f32(steps);
        let q = start + l * (march * t * t);
        let clip = frame.view_proj * vec4<f32>(q, 1.0);
        if (clip.w <= 0.0) { break; }
        let uv = clip.xy / clip.w * vec2<f32>(0.5, -0.5) + 0.5;
        if (any(uv <= vec2(0.0)) || any(uv >= vec2(1.0))) { break; }
        let px = vec2<i32>(uv * frame.viewport.xy);
        let z = textureLoad(prepass_depth, clamp(px, vec2<i32>(0), size - 1), 0);
        if (z <= 0.0) { continue; }
        let ray = view_depth(q);
        let scene = scene_linear_depth(uv, z);
        let diff = ray - scene;
        let bias = 0.05 + ray * 0.0005;
        if (diff > bias && diff < thickness && diff < caster_depth(px, scene, size)) {
            lit = 0.0;
            break;
        }
    }
    return mix(1.0, lit, fade);
}

// How deep a caster seen at pixel `px` (view depth `d`) may be taken to be behind its front
// face, for `distant_shadow`: about as deep as it is wide, its narrower side on screen (a person
// is half a metre wide however tall), with room to spare. The search goes out to
// `CASTER_SEARCH_M` each way in doubling steps (in meters, so it is the same at any resolution);
// a caster wider than that on both sides of an axis (terrain, a house) keeps the march's own
// thickness. Without it every caster was metres deep, so a person past the cascades laid a long
// slab of shadow on the ground behind them on screen. Only reached where a step found a
// candidate.
const CASTER_SEARCH_STEPS: i32 = 6;
const CASTER_SEARCH_M: f32 = 2.0;

fn caster_depth(px: vec2<i32>, d: f32, size: vec2<i32>) -> f32 {
    // Meters per pixel at depth d.
    let per_px = 2.0 * d / (vec2<f32>(frame.proj[0][0], frame.proj[1][1]) * frame.viewport.xy);
    // Off the caster: nothing, or something well behind it.
    let gap = max(0.5, d * 0.05);
    var narrow = 1e9;
    for (var axis = 0; axis < 2; axis++) {
        var span = 0.0;
        for (var side = -1; side <= 1; side += 2) {
            var reach = -1.0;
            var last = 0.0;
            for (var k = 0; k < CASTER_SEARCH_STEPS; k++) {
                let meters = CASTER_SEARCH_M * exp2(f32(k - CASTER_SEARCH_STEPS + 1));
                let step = max(1, i32(round(meters / per_px[axis])));
                var o = vec2<i32>(0);
                o[axis] = side * step;
                let p = px + o;
                if (any(p < vec2<i32>(0)) || any(p >= size)) { break; }
                let zn = textureLoad(prepass_depth, p, 0);
                let uvn = (vec2<f32>(p) + 0.5) * frame.viewport.zw;
                if (zn <= 0.0 || scene_linear_depth(uvn, zn) > d + gap) {
                    // Left between the last step on it and this one.
                    reach = 0.5 * (last + f32(step));
                    break;
                }
                last = f32(step);
            }
            if (reach < 0.0) { span = -1.0; break; }
            span += reach;
        }
        if (span >= 0.0) { narrow = min(narrow, span * per_px[axis]); }
    }
    return max(1.5 * narrow, 0.3);
}

// ---------------------------------------------------------------- lamp tiles
// With `CUT_TILED_LAMPS`, the lamps that can reach each 16-pixel tile of the screen are sorted
// out once after the prepass (lamp_tiles.wgsl), a bit per lamp, and a pixel goes through those
// instead of every lamp in view. The picture stays the same: a lamp left out of a tile reaches
// no surface in it.
const LAMP_TILE_PX: i32 = 16;    // targets.rs LAMP_TILE
const LAMP_TILE_MAX: u32 = 256u; // two layers of 128 bits

struct LampMask {
    tiled: bool,
    lo: vec4<u32>,
    hi: vec4<u32>,
};

// The tile of the pixel camera-relative `rel` falls in, of `count` lamps in view. Not tiled
// (every lamp) without the cut, without tiles (a stand-in), off screen, or over 256 lamps.
fn lamp_mask(rel: vec3<f32>, count: u32) -> LampMask {
    var m: LampMask;
    m.tiled = false;
    if (count == 0u || count > LAMP_TILE_MAX || !trial_cut(CUT_TILED_LAMPS)) { return m; }
    let size = vec2<i32>(textureDimensions(lamp_tiles));
    if (size.x <= 1 && size.y <= 1) { return m; }
    let p = pixel_of(rel);
    let tile = vec2<i32>(floor(p)) / LAMP_TILE_PX;
    if (any(p < vec2<f32>(0.0)) || any(tile >= size)) { return m; }
    m.tiled = true;
    m.lo = textureLoad(lamp_tiles, tile, 0, 0);
    m.hi = textureLoad(lamp_tiles, tile, 1, 0);
    return m;
}

// Lamps 32w to 32w + 31 of `count` (w × 32 < count) that `m` lets through, a bit each.
fn lamp_word(m: LampMask, w: u32, count: u32) -> u32 {
    let left = count - w * 32u;
    var bits = select(0xffffffffu, (1u << left) - 1u, left < 32u);
    if (m.tiled) {
        bits &= select(m.hi[w & 3u], m.lo[w & 3u], w < 4u);
    }
    return bits;
}

// ---------------------------------------------------------------- capsule shadows
// People stood in for by capsules along their bones (capsules.rs): how much they hide of the sky
// and of the sun just above a point, so feet stand on the ground and an arm darkens the side it
// hangs against, where the shadow maps are too coarse (Unreal's capsule shadows; The Last of Us'
// ellipsoid occlusion). Returns the sun's visibility (x) and the sky's (y), 1 away from people.
// `n` is the surface's normal at camera-relative `rel`. A capsule the point lies on (within a
// sixth of its radius of its surface) is the point's own limb and is skipped.
const CAPSULE_REACH_M: f32 = 1.0;      // capsules.rs REACH_M
const CAPSULE_SUN_SOFTNESS: f32 = 0.08; // penumbra growth along the sun ray (about 4.5 degrees)

fn capsule_occlusion(rel: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    let people = min(u32(frame.distant_shadows.y), 32u);
    var sun = 1.0;
    var sky = 1.0;
    if (people == 0u || shade_skip(SKIP_CAPSULES)) { return vec2<f32>(sun, sky); }
    let base = frame.counts.x;
    let l = frame.sun_dir.xyz;
    let sun_on = frame.sun_color.w > 0.5 && dot(n, l) > 0.0;
    for (var p = 0u; p < people; p++) {
        let head = point_lights[base + p];
        let center = head.position_range.xyz;
        let reach = head.position_range.w;
        let d = rel - center;
        // Near enough for the sky, or the sun ray passes through the person's sphere.
        let along = -dot(d, l);
        let near_sky = dot(d, d) < reach * reach;
        let near_sun = sun_on && along > -reach && dot(d, d) - along * along < reach * reach;
        if (!near_sky && !near_sun) { continue; }
        let first = u32(head.color_radius.x);
        let count = min(u32(head.color_radius.y), 32u);
        for (var i = 0u; i < count; i++) {
            let c = point_lights[first + i];
            let a = c.position_range.xyz;
            let r = c.position_range.w;
            let ab = c.color_radius.xyz - a;
            let len2 = max(dot(ab, ab), 1e-8);
            // The capsule's point nearest `rel`.
            let q = a + ab * saturate(dot(rel - a, ab) / len2);
            let to = q - rel;
            let dist = length(to);
            if (dist < r * 1.15) { continue; }
            if (near_sky) {
                // A sphere's cosine-weighted share of the sky above the point (exact while it is
                // all above the horizon), faded out toward the reach.
                let fade = 1.0 - smoothstep(r + 0.5 * CAPSULE_REACH_M, r + CAPSULE_REACH_M, dist);
                let occ = saturate(dot(n, to) / dist) * r * r / (dist * dist);
                sky *= 1.0 - saturate(occ) * fade;
            }
            if (near_sun) {
                // The capsule's point nearest the sun ray from `rel`, and how far the ray passes
                // from it; soft with the distance along the ray.
                let w = rel - a;
                let ab_l = dot(ab, l);
                let denom = len2 - ab_l * ab_l;
                let s = select(0.0, saturate((dot(w, ab) - dot(w, l) * ab_l) / denom), denom > 1e-8);
                let qs = a + ab * s;
                let t = dot(qs - rel, l);
                if (t > 0.0 && t < CAPSULE_REACH_M + r) {
                    let miss = length(qs - (rel + l * t));
                    let pen = 0.01 + t * CAPSULE_SUN_SOFTNESS;
                    let vis = smoothstep(r - pen, r + pen, miss);
                    // Fades out toward the reach, where the cascades carry the shadow on.
                    sun = min(sun, mix(vis, 1.0, smoothstep(0.6 * CAPSULE_REACH_M, CAPSULE_REACH_M, t)));
                }
            }
        }
    }
    return vec2<f32>(sun, sky);
}

// ---------------------------------------------------------------- cloud shadows
// Share of the sunlight (0..1) the clouds let through to camera-relative `rel`: multiply
// sunlight by it, with the shadow maps and `sun_transmittance`. `shade_surface`,
// `shade_thin_surface`, the fog's sunlight and the grass already do; shaders that light with
// the sun themselves (terrain, water, foliage) call it. 1 when no module draws cloud shadows.
//
// The map lies on the cloud base, top-down and anchored to the world (cloud_shadows.rs): it is
// read where the sun ray through `rel` crosses the base, so shadows fall away from the sun and
// are right at any height below the clouds. Inside the cloud layer the shadow fades out toward
// its top; beyond the map's square the sunlight is the writer's `outside` value, which the map
// fades into over its outer tenth.
fn cloud_shadow(rel: vec3<f32>) -> f32 {
    let params = frame.cloud_shadow_params;
    if (params.x < 0.5) { return 1.0; }
    let c = frame.cloud_shadow * vec4<f32>(rel, 1.0);
    let edge = max(abs(c.x), abs(c.y));
    var t = params.w;
    if (edge < 1.0) {
        let uv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
        let map = textureSampleLevel(cloud_shadow_map, linear_clamp, uv, 0.0).r;
        t = mix(map, params.w, saturate((edge - 0.9) * 10.0));
    }
    let in_layer = saturate((rel.y - params.y) / max(params.z, 1.0));
    return mix(saturate(t), 1.0, in_layer);
}

// For modules that draw the cloud shadow map: the camera-relative point on the cloud base at
// map coordinates `uv` (u along world x, v along world z, as `fullscreen_vertex` gives them).
// The texel there holds the sunlight that reaches this point down the sun direction
// (`frame.sun_dir`).
fn cloud_shadow_plane_point(uv: vec2<f32>) -> vec3<f32> {
    let area = frame.cloud_shadow_area;
    return vec3<f32>(area.x + uv.x * area.z, frame.cloud_shadow_params.y, area.y + uv.y * area.z);
}

// ---------------------------------------------------------------- atmosphere
// The sky, sunlight through the air and aerial perspective live in lib_atmosphere.wgsl
// (`atmosphere`, `sun_transmittance`, `sky_view_radiance`, `planet_height`, `ray_shell`).

// ---------------------------------------------------------------- probe GI
// Dynamic diffuse GI (DDGI, Majercik et al. 2019): a grid of probes around the camera, each
// tracing rays into the scene (probe_gi.wgsl). Irradiance is read from the probes around a
// point, weighted so that probes behind it, or ones that can't see it, don't light it.

// A probe's maps are octahedral, PROBE_GI_TEXELS a side, each in a tile of PROBE_GI_TILE
// with a border of one texel: copies of the texels across the map's folds (`cs_update`), so
// that a bilinear read within half a texel of an edge blends the directions on both sides of
// it, as the sphere has them. Without one the read stopped at the edge's last texels: the four
// corners are one direction (-z), and a surface facing it read only the corner texel 13
// degrees off toward +x and +y, 8% darker than a brute-force reference of its light under a
// canopy (ray_probe_check.rs, 23 Nov).
const PROBE_GI_TEXELS: u32 = 8u;
const PROBE_GI_TILE: u32 = 10u;
const PROBE_GI_TILES_X: u32 = 128u;
// Stored radiance is scaled into half-float range: sunlit snow to moonlight.
const PROBE_GI_SCALE: f32 = 0.0625;

// Camera-relative position of the probe at grid coordinate `g`.
fn probe_gi_position(g: vec3<f32>) -> vec3<f32> {
    return frame.gi_volume.xyz + g * frame.gi_volume.w;
}

// The corner (in atlas texels) of the map of the probe in storage slot `slot`, inside its
// tile's border.
fn probe_gi_slot_map(slot: u32) -> vec2<u32> {
    return vec2<u32>(slot % PROBE_GI_TILES_X, slot / PROBE_GI_TILES_X) * PROBE_GI_TILE + 1u;
}

// The corner (in atlas texels) of the map of the probe stored at `c` (the grid scrolls through
// storage: the probe at grid `g` is stored at `(g + frame.gi_grid.xyz) % frame.gi_size.xyz`).
fn probe_gi_tile(c: vec3<u32>) -> vec2<f32> {
    let size = vec3<u32>(frame.gi_size.xyz);
    return vec2<f32>(probe_gi_slot_map(c.x + size.x * (c.y + size.y * c.z)));
}

// Texel coordinates of direction `dir` within a probe's map (0..PROBE_GI_TEXELS: a read within
// half a texel of an edge takes the border's texels too).
fn probe_gi_dir_texel(dir: vec3<f32>) -> vec2<f32> {
    let n = f32(PROBE_GI_TEXELS);
    return clamp((oct_encode(dir) * 0.5 + 0.5) * n, vec2<f32>(0.0), vec2<f32>(n));
}

// Irradiance (rgb, lux-like: diffuse light is albedo / PI times it) at camera-relative `rel`
// with normal `n`, seen along `v` (toward the viewer), and in alpha how much the probes cover
// the point: 0 outside the grid or with probe GI off, fading in over the outermost probes (up
// to 3 a side, an eighth of the grid), and less by the share of probes around it that wait for
// their first trace (they scrolled in, or every probe started over).
fn probe_gi(rel: vec3<f32>, n: vec3<f32>, v: vec3<f32>) -> vec4<f32> {
    if (frame.gi_grid.w < 0.5 || shade_skip(SKIP_PROBE_LOOKUP)) { return vec4<f32>(0.0); }
    let spacing = frame.gi_volume.w;
    let size = frame.gi_size.xyz;
    // Off the surface toward the viewer and along the normal, so the surface's own probes
    // don't shadow it.
    let p = rel + (n * 0.2 + v * 0.8) * (0.3 * spacing);
    let local = (p - frame.gi_volume.xyz) / spacing;
    let base = floor(local);
    if (any(base < vec3<f32>(0.0)) || any(base + 1.0 >= size)) { return vec4<f32>(0.0); }
    let fade = clamp(size / 8.0, vec3<f32>(1.0), vec3<f32>(3.0));
    let edge = min(local, size - 1.0 - local) / fade;
    var cover = saturate(min(edge.x, min(edge.y, edge.z)));
    var unlit = 0.0;
    let alpha = local - base;
    let atlas = vec2<f32>(textureDimensions(gi_atlas));
    // By an indoor volume, probes behind its closed faces see nothing of this side: a probe
    // over a cave's rock sees the open sky, one in the rock around a room the room's dark. A
    // corner probe is at most sqrt(3) spacings away, so only the volumes within 2 can wall it.
    let walls = near_sky_volumes(p, 2.0 * spacing);
    // Where the corners are stored: the first corner's slot, and along each axis the next one
    // (the grid wraps around in storage). The irradiance is read along the normal, the same
    // texel of every corner's tile.
    let sizes = vec3<u32>(size);
    let first = (vec3<u32>(base) + vec3<u32>(frame.gi_grid.xyz)) % sizes;
    let next = select(first + 1u, vec3<u32>(0u), first + 1u == sizes);
    let along_n = probe_gi_dir_texel(n);
    var sum = vec3<f32>(0.0);
    var weights = 0.0;
    // The corners' weights before the visibility test (`PROBE_GI_TRUSTED`).
    var reachable = 0.0;
    for (var i = 0u; i < 8u; i++) {
        let corner = vec3<bool>((i & 1u) != 0u, (i & 2u) != 0u, (i & 4u) != 0u);
        let offset = select(vec3<f32>(0.0), vec3<f32>(1.0), corner);
        let g = base + offset;
        let probe = probe_gi_position(g);
        let to_probe = probe - p;
        let dist = max(length(to_probe), 1e-4);
        let dir = to_probe / dist;
        // Both reads first: neither depends on the tests below, so they wait together.
        let tile = probe_gi_tile(select(first, next, corner));
        // Chebyshev: how likely the probe sees this point, from the distances it sees.
        let m = textureSampleLevel(gi_atlas, linear_clamp, (tile + probe_gi_dir_texel(-dir)) / atlas, 1, 0.0);
        let e = textureSampleLevel(gi_atlas, linear_clamp, (tile + along_n) / atlas, 0, 0.0).rgb;
        if (walls != 0u && sky_volume_wall_among(walls, p, dir, dist) < dist) { continue; }
        let tri = mix(1.0 - alpha, alpha, offset);
        var w = sq((dot(dir, n) + 1.0) * 0.5) + 0.2;
        // Not lit yet (written in another epoch, or cleared as it scrolled in).
        if (abs(m.w - frame.gi_grid.w) > 0.5) {
            unlit += tri.x * tri.y * tri.z;
            continue;
        }
        // Inactive: stuck in something.
        if (m.z < 0.5) { continue; }
        reachable += w * tri.x * tri.y * tri.z;
        if (dist > m.x) {
            let variance = abs(m.y - m.x * m.x);
            let d = dist - m.x;
            let chebyshev = variance / (variance + d * d);
            w *= max(chebyshev * chebyshev * chebyshev, 0.0);
        }
        w = max(w, 1e-6);
        // Crush tiny weights (light leaks) further.
        if (w < 0.2) { w *= w * w * 25.0; }
        w *= tri.x * tri.y * tri.z;
        sum += e * w;
        weights += w;
    }
    if (weights <= 1e-9) { return vec4<f32>(0.0); }
    cover *= saturate(1.0 - unlit);
    // Where every corner left is hidden from the point (its distance maps see something nearer
    // between), their weights all but vanish, and dividing by them gave back full light from
    // probes that can't see it: under a thin roof whose room stops at the eaves, the probes
    // inside are walled off and only those above the roof and out over the grass remained, and
    // the roof's underside glowed with its sunlit top's orange and the grass's green. Trust the
    // probes as far as the weight they keep: below PROBE_GI_TRUSTED of it the guess takes over.
    cover *= saturate(weights / (reachable * PROBE_GI_TRUSTED));
    return vec4<f32>(sum / weights * (PI / PROBE_GI_SCALE), cover);
}

// The share of the corners' weight (before the visibility test) the probes must keep for their
// light to stand alone; below it `probe_gi`'s cover fades toward the guess. A point any corner
// sees keeps a third or more; one hidden from all of them, a few hundredths.
const PROBE_GI_TRUSTED: f32 = 0.1;

// ---------------------------------------------------------------- environment lighting
// The sky (and, without a planet, the ground below the horizon) as seen from the camera,
// redrawn and filtered every `environment_interval` frames (environment.rs).
fn sample_env(dir: vec3<f32>) -> vec3<f32> {
    return textureSampleLevel(env_map, env_sampler, dir_to_equirect(dir), 0.0).rgb;
}

// The sky reflected toward `dir` by a surface of perceptual `roughness`: GGX-prefiltered, so
// rough surfaces reflect a blurred sky.
fn sample_env_rough(dir: vec3<f32>, roughness: f32) -> vec3<f32> {
    let lod = saturate(roughness) * f32(textureNumLevels(env_map) - 1u);
    return textureSampleLevel(env_map, env_sampler, dir_to_equirect(dir), lod).rgb;
}

// Light bounced off the ground below (cd/m^2): the ground the view sees facing up, as lit
// (`frame.ground_seen`, weighed by how much of it the view shows), else sky irradiance from
// above plus sun times the ground albedo. Fades out high above the planet (frame.ground.w).
fn ground_radiance() -> vec3<f32> {
    return mix(ground_guess(), frame.ground_seen.rgb, saturate(frame.ground_seen.w)) * frame.ground.w;
}

// The ground's light without the view's measure of it: sky irradiance from above plus sun,
// times the ground albedo (before the ground fade, `frame.ground.w`).
fn ground_guess() -> vec3<f32> {
    let sky = textureSampleLevel(env_irradiance, env_sampler, vec2<f32>(0.5, 0.0), 0.0).rgb;
    let sun = frame.sun_camera.rgb * saturate(frame.sun_dir.y) * INV_PI;
    return frame.ground.rgb * (sky + sun);
}

// What the ground the view sees (`frame.ground_seen`) adds to the environment's lower half over
// the guess (`ground_guess`): the part of the light from below that the view measured.
fn ground_seen_excess() -> vec3<f32> {
    return (frame.ground_seen.rgb - ground_guess()) * saturate(frame.ground_seen.w) * frame.ground.w;
}

// Cosine-weighted sky radiance (cd/m^2) around normal `n`, plus ambient fill: diffuse sky light
// is `sky_ambient(n) * albedo`.
fn sky_ambient(n: vec3<f32>) -> vec3<f32> {
    return textureSampleLevel(env_irradiance, env_sampler, dir_to_equirect(n), 0.0).rgb + frame.ambient.rgb;
}

// How much of the ambient fill (`frame.ambient`: starlight and airglow, a game's night fill)
// stays in a shut room: the fill is light from the sky, so indoors it comes in through the
// openings with the sky's own light (`sky_volume_factor`), and this much is left everywhere.
// Before, it lit a shut room at night evenly all through, a flat blue-gray brighter than the
// moonlit lane outside its window.
const INDOOR_FILL: f32 = 0.1;

// The ambient fill reaching camera-relative point `rel` (in the air in front of a surface).
fn ambient_fill(rel: vec3<f32>) -> vec3<f32> {
    return frame.ambient.rgb * mix(INDOOR_FILL, 1.0, sky_volume_factor(rel));
}

// `sky_ambient(n)` at a point that sees `sky_vis` of the open sky (`sky_visibility`; multiply
// by it as usual): as in the open where nothing covers it, and arriving more and more evenly
// from all around as cover closes in. Sky light reaching a covered point came in through
// openings and bounced off the walls on the way, so a ceiling indoors isn't lit by the sunlit
// ground outside, nor a cave's floor by the blue sky overhead.
fn sky_ambient_covered(n: vec3<f32>, sky_vis: f32) -> vec3<f32> {
    // In the open the light from all around has no weight: its six lookups are skipped.
    if (sky_vis >= 1.0) { return sky_ambient(n); }
    let around = (sky_ambient(vec3<f32>(0.0, 1.0, 0.0)) + sky_ambient(vec3<f32>(0.0, -1.0, 0.0))
        + sky_ambient(vec3<f32>(1.0, 0.0, 0.0)) + sky_ambient(vec3<f32>(-1.0, 0.0, 0.0))
        + sky_ambient(vec3<f32>(0.0, 0.0, 1.0)) + sky_ambient(vec3<f32>(0.0, 0.0, -1.0))) / 6.0;
    // Half of the light from all around came from below. Under cover that is the sky's light
    // come in and bounced, not the ground the view sees: indoors the view's ground is the floor
    // under the lamp, and a covered floor read as the ground lit itself, brighter every frame
    // (a lamp-lit room without the probes lit its ceiling by its own floor; a shaft's floor fed
    // its own measure and crept for seconds). The view's measure gives way to the guess there.
    let without_seen = max(around - 0.5 * ground_seen_excess(), vec3<f32>(0.0));
    return mix(without_seen, sky_ambient(n), saturate(sky_vis));
}

// Fraction of the open sky seen from camera-relative `rel` with normal `n`: 1 outdoors, toward 0
// in caves, rooms and under overhangs. Multiply sky/ambient light by it. Also the test for
// "is this spot exposed to rain and snow". Uses the top-down sky occlusion map around the
// camera (no cover where the map is off or doesn't reach) and the indoor volumes.
//
// It integrates the view factor of the cover above the point: the ground around the point is
// split into a center disc and rings that double in size out to 96 m, one tap per cell. A
// cell covered at height h above the point hides the part of the sky that looks through it,
// which for an annulus a..b is b²/(b²+h²) - a²/(a²+h²) of an upward-facing surface's sky. So a
// carport 3 m up hides most of the sky, a roof 30 m up only a few percent, and an aircraft
// 100 m up next to nothing. Each tap gathers 2x2 texels and blends them bilinearly, so cover
// fades in smoothly at roof edges. Tilted surfaces weigh each cell by their own cosine toward
// it: a wall ignores the building behind it and a hillside ignores the slope above it.
// The map sees cover from above only, so walls don't keep sky light out: caves, rooms and ship
// interiors add a `SkyLightVolume` (`sky_volume_factor`).
const SKY_CENTER_RADIUS: f32 = 1.5; // m
const SKY_RINGS: u32 = 6u;          // ring k spans 1.5 * 2^k .. 1.5 * 2^(k+1) m
const SKY_RING_TAPS: u32 = 8u;

// Share of an upward-facing surface's sky hidden by cover at height `h` over the annulus a..b.
fn sky_view_factor(a: f32, b: f32, h: f32) -> f32 {
    let h2 = h * h;
    return b * b / (b * b + h2) - a * a / (a * a + h2);
}

fn sky_visibility(rel: vec3<f32>, n: vec3<f32>) -> f32 {
    // The indoor volumes are read in the air in front of the surface (so walls just outside a
    // loosely fitted volume still count as inside), and a surface on or inside a volume's box
    // counts as inside even where that step along its normal crosses a face: a wall's edge
    // where bumps tilt its normal into the ceiling, the rounded foot of a chair leg on the
    // floor. (Those spots read the open sky through the volume's face otherwise.)
    var map = 1.0;
    if (trial_cut(CUT_SKY_RING_TAPS)) {
        // Half the taps a ring, the rings turned by a different part of a step each pixel and
        // frame: temporal anti-aliasing averages them into more directions than the eight.
        let leaves = canopy_visibility(rel + n * 0.2);
        canopy_last_visibility = leaves;
        map = leaves * sky_occluder_visibility_taps(rel, n, SKY_RING_TAPS / 2u, frame_noise(pixel_of(rel) + 17.0));
    } else {
        map = sky_map_visibility(rel, n);
    }
    return map * min(sky_volume_factor(rel + n * 0.2), sky_volume_factor_within(rel, 0.01));
}

// ---------------------------------------------------------------- light through leaves
// Share of the open sky that reaches camera-relative `rel` through the leaves of the crowns
// around it (canopy.rs): 1 in the open and above the crowns, about 0.07 under a closed canopy
// of leaf area index 4. Goudriaan's three-ring sky, as crop and forest radiation models use it:
// rings at 15°, 45° and 75° elevation weighted 0.178, 0.514 and 0.308, each seen through
// exp(-k L) of leaves, k = 0.5 / sin(elevation) for leaves at all angles (which includes the
// slant), L the leaf area index over the ground under the ring's part of the canopy and above
// the point. The ring at elevation b crosses the leaves' mean height h above the point at
// h / tan(b) meters out: one tap at the mip as wide as that disc. Leaves below the point don't
// count (the normal distribution of leaf height from the map's moments), so a crown's top sees
// the sky and its inside and underside less of it. The map fades out over its outer eighth.
const CANOPY_HEIGHT_UNIT: f32 = 64.0;
const CANOPY_RING_SIN: vec3<f32> = vec3<f32>(0.258819, 0.707107, 0.965926);
const CANOPY_RING_COT: vec3<f32> = vec3<f32>(3.732051, 1.0, 0.267949);
const CANOPY_RING_WEIGHT: vec3<f32> = vec3<f32>(0.178, 0.514, 0.308);

// `canopy_visibility` of the last `sky_visibility` this invocation ran (1 before any).
var<private> canopy_last_visibility: f32 = 1.0;

// What a green leaf scatters (reflects and lets through together) of red, green and blue light:
// about a tenth of red and blue and a quarter of green.
const CANOPY_LEAF_SCATTERING: vec3<f32> = vec3<f32>(0.12, 0.25, 0.07);

// Radiance of the leaf layer seen from inside or under it (cd/m², not pre-exposed), filling
// the share of the sky the leaves hide where `through` of it shows (`canopy_visibility`, or a
// ray's `canopy_ray_transmittance`). The light under a canopy, sky through its gaps and light
// the leaves scatter together, falls off as exp(-k sqrt(1 - s) L) where the sky alone falls
// off as exp(-k L) (Goudriaan 1977; de Pury and Farquhar 1997, "Simple scaling of
// photosynthesis from leaves to canopies", with s the leaf's scattering): `through` raised to
// sqrt(1 - s) per channel. The leaves bring what that adds to the gaps' share. Under a closed
// canopy (through 0.02) that is about 1.4 % of the light above in green and a quarter of that in
// blue: the leaves glow dim green, and the gaps' sky keeps the shade near neutral, as forest
// shade measures (Endler 1993, "The color of light in forests"), not the lime a quarter of the
// light above would give.
fn canopy_leaf_radiance(through: f32) -> vec3<f32> {
    let sun = frame.sun_color.rgb * saturate(frame.sun_dir.y);
    let sky = sky_ambient(vec3<f32>(0.0, 1.0, 0.0)) * PI;
    let v = clamp(through, 1e-4, 0.999);
    let reach = pow(vec3<f32>(v), sqrt(vec3<f32>(1.0) - CANOPY_LEAF_SCATTERING));
    return (sun + sky) * INV_PI * (reach - v) / (1.0 - v);
}

// Share of the sky a ray from camera-relative `origin` along `dir` (unit) sees past the leaves
// above it: exp(-G L / sin), G = 0.5 for leaves at all angles, L the leaf area index above the
// origin where the ray crosses the leaves' mean height. Rays down or level with the ground,
// and points off the map, pass. Probe GI's rays that find no mesh see the sky through it
// (leaf cards are not in their scene when the canopy is on).
fn canopy_ray_transmittance(origin: vec3<f32>, dir: vec3<f32>) -> f32 {
    let c = frame.canopy;
    if (c.w <= 0.0 || dir.y <= 0.0) { return 1.0; }
    let p = origin.xz - c.xy;
    let y = (origin.y - c.z) / CANOPY_HEIGHT_UNIT;
    let around = canopy_tap(p / (2.0 * c.w) + 0.5, 64.0);
    if (around.r < 1e-3) { return 1.0; }
    let sin_up = max(dir.y, 0.05);
    let h = clamp((around.g / around.r - y) * CANOPY_HEIGHT_UNIT, 0.5, 100.0);
    let cross = p + dir.xz / sin_up * h;
    if (max(abs(cross.x), abs(cross.y)) >= c.w) { return 1.0; }
    let t = canopy_tap(cross / (2.0 * c.w) + 0.5, max(2.0, h * 0.25));
    let above = t.r * canopy_share_above(t, y) * frame.canopy_params.x;
    return exp(-0.5 / sin_up * above);
}

// Share of rain falling straight down that gets past the leaves of the crowns above
// camera-relative `rel`: exp(-G L), G = 0.5 for leaves at all angles, L the leaf area index
// above it (the rest is caught by the leaves, and drips later). 1 in the open, off the map and
// with the canopy off. For precipitation's shelter test: the sky occlusion map has no leaf
// crowns in it.
fn canopy_rain_through(rel: vec3<f32>) -> f32 {
    let c = frame.canopy;
    if (c.w <= 0.0) { return 1.0; }
    let p = rel.xz - c.xy;
    if (max(abs(p.x), abs(p.y)) >= c.w) { return 1.0; }
    let t = canopy_tap(p / (2.0 * c.w) + 0.5, 1.0);
    if (t.r < 1e-3) { return 1.0; }
    let y = (rel.y - c.z) / CANOPY_HEIGHT_UNIT;
    return exp(-0.5 * t.r * canopy_share_above(t, y) * frame.canopy_params.x);
}

// The canopy map's leaf area index and leaf height moments averaged over a square `width`
// meters wide around map position `uv`.
fn canopy_tap(uv: vec2<f32>, width: f32) -> vec4<f32> {
    let level = clamp(log2(max(width / frame.canopy_params.z, 1.0)), 0.0, frame.canopy_params.y - 1.0);
    return textureSampleLevel(canopy_map, linear_clamp, uv, level);
}

// Share of tap `t`'s leaves above height `y` (height units): 1 - Phi((y - mean) / spread),
// Phi by its tanh approximation.
fn canopy_share_above(t: vec4<f32>, y: f32) -> f32 {
    let tau = max(t.r, 1e-6);
    let mean = t.g / tau;
    let spread = sqrt(max(t.b / tau - mean * mean, 0.0)) + 0.5 / CANOPY_HEIGHT_UNIT;
    let x = clamp((y - mean) / spread, -8.0, 8.0);
    return 0.5 - 0.5 * tanh(0.7978846 * x * (1.0 + 0.044715 * x * x));
}

fn canopy_visibility(rel: vec3<f32>) -> f32 {
    let c = frame.canopy;
    if (c.w <= 0.0) { return 1.0; }
    let p = rel.xz - c.xy;
    let edge = max(abs(p.x), abs(p.y)) / c.w;
    if (edge >= 1.0) { return 1.0; }
    let uv = p / (2.0 * c.w) + 0.5;
    let y = (rel.y - c.z) / CANOPY_HEIGHT_UNIT;
    // The leaves around: none within 64 m, open sky.
    let around = canopy_tap(uv, 64.0);
    if (around.r < 1e-3) { return 1.0; }
    let h = clamp((around.g / around.r - y) * CANOPY_HEIGHT_UNIT, 1.0, 100.0);
    var vis = 0.0;
    for (var i = 0; i < 3; i++) {
        let t = canopy_tap(uv, 2.0 * h * CANOPY_RING_COT[i]);
        let above = t.r * canopy_share_above(t, y) * frame.canopy_params.x;
        vis += CANOPY_RING_WEIGHT[i] * exp(-0.5 / CANOPY_RING_SIN[i] * above);
    }
    return mix(vis, 1.0, saturate((edge - 0.875) * 8.0));
}

// Sky light left at `rel` by the indoor volumes: `sky_light` deep inside, rising to 1 at open
// faces over `fade` meters; 1 outside every volume.
fn sky_volume_factor(rel: vec3<f32>) -> f32 {
    return sky_volume_factor_within(rel, 0.0);
}

// `sky_volume_factor` with every volume's box grown by `margin` meters on each side (a point
// on a face is inside).
fn sky_volume_factor_within(rel: vec3<f32>, margin: f32) -> f32 {
    var f = 1.0;
    if (shade_skip(SKIP_SKY_VOLUMES)) { return f; }
    let p = vec4<f32>(rel, 1.0);
    for (var i = 0u; i < min(frame.counts.w, 16u); i++) {
        let v = frame.sky_volumes[i];
        let half = v.half_fade.xyz;
        let local = vec3<f32>(dot(v.to_local[0], p), dot(v.to_local[1], p), dot(v.to_local[2], p));
        if (any(abs(local) >= half + margin)) { continue; }
        let q = clamp(local, -half, half);
        // The light coming in through the nearest opening to the outside (a door, a window, an
        // open face), fading over `fade` meters from it, by how far it is open and how much
        // its glass lets through. Openings onto other rooms let no sky in.
        var lit = 0.0;
        let range = sky_volume_openings(v);
        for (var k = range.x; k < range.y; k++) {
            let o = frame.sky_openings[k];
            let bits = u32(o.z);
            if ((bits & SKY_OPENING_INNER) != 0u) { continue; }
            let face = bits & 7u;
            let axis = face / 2u;
            let to_plane = half[axis] - select(q[axis], -q[axis], (face & 1u) == 1u);
            let uv = sky_volume_face_point(q, axis);
            let rect = sky_volume_opening_rect(o);
            let beside = max(rect.xy - uv, vec2<f32>(0.0)) + max(uv - rect.zw, vec2<f32>(0.0));
            let open = length(vec3<f32>(to_plane, beside));
            lit = max(lit, o.w * sky_opening_light(o) * (1.0 - smoothstep(0.0, 1.0, open / v.half_fade.w)));
        }
        f = min(f, mix(v.params.x, 1.0, lit));
    }
    return f;
}

// Sky light reaching the air at camera-relative `rel`, as a share of `fog_sky_light`, weighted
// by the phase function with anisotropy `g` for a camera looking along `view_dir`, or -1
// outside every indoor volume. Inside, the air sees the outside only through the openings
// (`sky_volume_air_light_in`); in volumes inside each other (a pool's shade in a cave), the
// least any of them lets in, as `sky_volume_factor` does for surfaces.
fn sky_volume_air_light(rel: vec3<f32>, view_dir: vec3<f32>, g: f32) -> f32 {
    var f = -1.0;
    if (shade_skip(SKIP_SKY_VOLUMES)) { return f; }
    let p = vec4<f32>(rel, 1.0);
    for (var i = 0u; i < min(frame.counts.w, 16u); i++) {
        let v = frame.sky_volumes[i];
        let local = vec3<f32>(dot(v.to_local[0], p), dot(v.to_local[1], p), dot(v.to_local[2], p));
        if (any(abs(local) >= v.half_fade.xyz)) { continue; }
        let light = sky_volume_air_light_in(i, rel, view_dir, g);
        f = select(min(f, light), light, f < 0.0);
    }
    return f;
}

// `sky_volume_air_light` for indoor volume `i` (0-based) alone: what the air sees of the outside
// through each opening (its solid angle, its glass, the phase toward it) plus the light left
// deep inside. Surfaces take `sky_volume_factor`'s fade from an opening, which stands for the
// sky a wall or a floor sees over its own half of the sphere; the air sees the whole sphere,
// and of the outside only the openings, so the dust in a room glows toward its windows and
// stays dark elsewhere, and the light through a window or past a lamp's casters stands out in
// it as shafts.
fn sky_volume_air_light_in(i: u32, rel: vec3<f32>, view_dir: vec3<f32>, g: f32) -> f32 {
    let v = frame.sky_volumes[i];
    let half = v.half_fade.xyz;
    let p = vec4<f32>(rel, 1.0);
    let q = clamp(vec3<f32>(dot(v.to_local[0], p), dot(v.to_local[1], p), dot(v.to_local[2], p)), -half, half);
    var light = v.params.x;
    let range = sky_volume_openings(v);
    for (var k = range.x; k < range.y; k++) {
        let o = frame.sky_openings[k];
        let bits = u32(o.z);
        if ((bits & SKY_OPENING_INNER) != 0u) { continue; }
        let glass = sky_opening_light(o);
        if (glass <= 0.0) { continue; }
        let face = bits & 7u;
        let axis = face / 2u;
        let s = select(1.0, -1.0, (face & 1u) == 1u);
        let z = max(half[axis] - s * q[axis], 1e-3);
        // The opening's rectangle seen from the foot of the point on its face's plane.
        let rect = sky_volume_opening_rect(o) - sky_volume_face_point(q, axis).xyxy;
        let omega = rect_solid_angle(rect, z);
        if (omega <= 0.0) { continue; }
        let mid = 0.5 * (rect.xy + rect.zw);
        var d = vec3<f32>(mid.x, mid.y, s * z);
        if (axis == 0u) { d = vec3<f32>(s * z, mid.y, mid.x); }
        if (axis == 1u) { d = vec3<f32>(mid.x, s * z, mid.y); }
        let dir = normalize(d.x * v.to_local[0].xyz + d.y * v.to_local[1].xyz + d.z * v.to_local[2].xyz);
        light += glass * omega * henyey_greenstein(dot(view_dir, dir), g);
    }
    return min(light, 8.0);
}

// Solid angle (sr) of the rectangle `r` (lowest corner xy, highest zw) in a plane `z` meters
// from the point, its coordinates measured from the point's foot on the plane.
fn rect_solid_angle(r: vec4<f32>, z: f32) -> f32 {
    return max(rect_corner_angle(r.z, r.w, z) - rect_corner_angle(r.x, r.w, z)
        - rect_corner_angle(r.z, r.y, z) + rect_corner_angle(r.x, r.y, z), 0.0);
}

// Solid angle of the rectangle from the foot to (x, y), signed by the quadrant.
fn rect_corner_angle(x: f32, y: f32, z: f32) -> f32 {
    return atan(x * y / (z * sqrt(x * x + y * y + z * z)));
}

// An opening's `z` (frame.rs `GpuSkyVolume::new`): its face in the low 3 bits (+x 0, -x 1, +y 2,
// -y 3, +z 4, -z 5), the light it lets through in the next 8 (glass, 255 for none), and
// SKY_OPENING_INNER when it opens onto another room rather than the outside.
const SKY_OPENING_INNER: u32 = 2048u;

// The share of light an opening lets through (1 open, a window's glass when shut).
fn sky_opening_light(o: vec4<f32>) -> f32 {
    return f32((u32(o.z) >> 3u) & 0xffu) / 255.0;
}

// The openings of indoor volume `v` in `frame.sky_openings`: the first and one past the last.
fn sky_volume_openings(v: SkyVolume) -> vec2<u32> {
    let bits = bitcast<u32>(v.params.z);
    let first = min(bits & 0xffffu, 64u);
    return vec2<u32>(first, min(first + (bits >> 16u), 64u));
}

// The rectangle of an opening (`SkyOpening`) that lets light through: its lowest corner in xy,
// its highest in zw, in its face's own axes (`sky_volume_face_point`), narrowed along the first
// axis toward its middle by how far it is open (a door ajar).
fn sky_volume_opening_rect(o: vec4<f32>) -> vec4<f32> {
    let lo = bitcast<u32>(o.x);
    let hi = bitcast<u32>(o.y);
    let r = vec4<f32>(f32(lo & 0xffffu), f32(lo >> 16u), f32(hi & 0xffffu), f32(hi >> 16u)) * 0.01 - 327.68;
    let mid = 0.5 * (r.x + r.z);
    let half_width = 0.5 * (r.z - r.x) * saturate(o.w);
    return vec4<f32>(mid - half_width, r.y, mid + half_width, r.w);
}

// Whether a ray crossing face `face` (+x 0, -x 1, +y 2, -y 3, +z 4, -z 5) of indoor volume `v`
// at face point `uv` goes through one of its openings.
fn sky_volume_passes(v: SkyVolume, face: u32, uv: vec2<f32>) -> bool {
    return sky_volume_lets_through(v, face, uv) > 0.0;
}

// The light a ray crossing face `face` of indoor volume `v` at face point `uv` keeps: the most
// any opening there lets through (`sky_opening_light`), 0 through a wall.
fn sky_volume_lets_through(v: SkyVolume, face: u32, uv: vec2<f32>) -> f32 {
    return sky_volume_lets_through_soft(v, face, uv, 0.0);
}

// `sky_volume_lets_through` for a light of some size: the edges of each opening blur across
// `penumbra` meters of the face, the width over which a lamp's sphere seen from the receiver
// slides from wholly beside the opening's edge to wholly within it. A doorway lit from inside
// so throws a patch on the street as soft as the light is large and the room is deep: a
// burning room's light spills out in a broad glow, a candle's in a crisp-edged shape.
fn sky_volume_lets_through_soft(v: SkyVolume, face: u32, uv: vec2<f32>, penumbra: f32) -> f32 {
    if ((u32(v.params.y) & (1u << face)) == 0u) { return 0.0; }
    var through = 0.0;
    let range = sky_volume_openings(v);
    let inv = 1.0 / max(penumbra, 1e-3);
    for (var k = range.x; k < range.y; k++) {
        let o = frame.sky_openings[k];
        if ((u32(o.z) & 7u) != face) { continue; }
        let rect = sky_volume_opening_rect(o);
        if (penumbra <= 1e-3) {
            if (all(uv >= rect.xy) && all(uv <= rect.zw)) { through = max(through, sky_opening_light(o)); }
            continue;
        }
        // The share of the sphere seen through the opening, along each of the face's axes:
        // how much of a penumbra-wide span round `uv` the opening covers (so its edges keep
        // their place, and one narrower than the span lets through its width's share).
        let half = 0.5 * penumbra;
        let covered = max(min(uv + half, rect.zw) - max(uv - half, rect.xy), vec2<f32>(0.0)) * inv;
        through = max(through, covered.x * covered.y * sky_opening_light(o));
    }
    return through;
}

// The room indoor volume `i` (0-based) belongs to: the boxes of one `engine_world` room share
// it (not 0); 0 for a volume of its own.
fn sky_volume_group(i: u32) -> u32 {
    return bitcast<u32>(frame.sky_volumes[i].params.w);
}

// The indoor volume camera-relative `rel` lies in: its index in `frame.sky_volumes` plus one,
// or 0 outside every volume (the first that holds it, nearest the camera first).
fn sky_volume_at(rel: vec3<f32>) -> u32 {
    if (shade_skip(SKIP_SKY_VOLUMES)) { return 0u; }
    let p = vec4<f32>(rel, 1.0);
    for (var i = 0u; i < min(frame.counts.w, 16u); i++) {
        let v = frame.sky_volumes[i];
        let local = vec3<f32>(dot(v.to_local[0], p), dot(v.to_local[1], p), dot(v.to_local[2], p));
        if (all(abs(local) < v.half_fade.xyz)) { return i + 1u; }
    }
    return 0u;
}

// A lamp's room (frame.rs `lamp_radius_with_room`): 0 outside every indoor volume, else its
// index in `frame.sky_volumes` plus one.
fn lamp_room(light: PointLight) -> u32 {
    return bitcast<u32>(light.color_radius.w) & 0x1fu;
}

// A lamp's radius, meters (its low bits hold its room and shadow slot, a few millionths).
fn lamp_radius(light: PointLight) -> f32 {
    return abs(light.color_radius.w);
}

// Whether any of a lamp in room `room` reaches `rel` in room `here` (`lamp_reach`).
fn lamp_reaches(room: u32, here: u32, at: vec3<f32>, rel: vec3<f32>, radius: f32) -> bool {
    return lamp_reach_sized(room, here, at, rel, radius) > 0.0;
}

// `lamp_reach_sized` for a point lamp: openings with hard edges (other modules' shaders call
// it so: its signature stays).
fn lamp_reach(room: u32, here: u32, at: vec3<f32>, rel: vec3<f32>) -> f32 {
    return lamp_reach_sized(room, here, at, rel, 0.0);
}

// How much of a lamp in room `room` (`lamp_room`) at camera-relative `at` reaches
// camera-relative `rel` in room `here` (`sky_volume_at`): all of it in the same room (or
// another box of the same `engine_world` room); else only where the line between them leaves
// the lamp's room and enters `rel`'s through openings (a doorway, a window), times what their
// glass lets through, so a lamp in a house lights neither the outside of its walls nor the
// next room through them, and its light spills out of the door. Walls are the indoor volumes'
// boxes; only lamps in another room than the pixel pay for the test.
//
// `radius` is the lamp's: the openings' edges blur by the penumbra its sphere casts through
// them (`sky_volume_lets_through_soft`).
fn lamp_reach_sized(room: u32, here: u32, at: vec3<f32>, rel: vec3<f32>, radius: f32) -> f32 {
    if (room == here) { return 1.0; }
    if (room != 0u && here != 0u) {
        let group = sky_volume_group(room - 1u);
        if (group != 0u && group == sky_volume_group(here - 1u)) { return 1.0; }
    }
    let d = rel - at;
    let dist = length(d);
    if (dist < 1e-4) { return 1.0; }
    let dir = d / dist;
    var reach = 1.0;
    if (room != 0u) { reach = sky_volume_through_soft(room - 1u, at, dir, dist, radius, true); }
    if (here != 0u && reach > 0.0) { reach *= sky_volume_through_soft(here - 1u, rel, -dir, dist, radius, false); }
    return reach;
}

// The light a ray keeps crossing the faces of indoor volume `i` within `t_max`: 1 if it
// crosses none, else the product of what each crossing's opening lets through
// (`sky_volume_lets_through`), 0 through a wall.
fn sky_volume_through(i: u32, origin: vec3<f32>, dir: vec3<f32>, t_max: f32) -> f32 {
    return sky_volume_through_soft(i, origin, dir, t_max, 0.0, true);
}

// The penumbra (meters, across a face crossed `t` meters along a ray of length `t_max`) that a
// light of radius `radius` casts through an opening there: its diameter times the receiver's
// distance past the opening over the light's distance before it. `from_light`: the ray starts
// at the light (else at the receiver).
fn opening_penumbra(radius: f32, t: f32, t_max: f32, from_light: bool) -> f32 {
    if (radius <= 0.0) { return 0.0; }
    let to_light = select(t_max - t, t, from_light);
    let to_receiver = t_max - to_light;
    return min(2.0 * radius * max(to_receiver, 0.0) / max(to_light, 0.05), 6.0);
}

// `sky_volume_through` from (or toward, `from_light` false) a light of radius `radius`: the
// openings' edges soften by its penumbra (`opening_penumbra`).
fn sky_volume_through_soft(i: u32, origin: vec3<f32>, dir: vec3<f32>, t_max: f32, radius: f32, from_light: bool) -> f32 {
    let v = frame.sky_volumes[i];
    let o = vec3<f32>(dot(v.to_local[0], vec4<f32>(origin, 1.0)), dot(v.to_local[1], vec4<f32>(origin, 1.0)), dot(v.to_local[2], vec4<f32>(origin, 1.0)));
    let d = vec3<f32>(dot(v.to_local[0].xyz, dir), dot(v.to_local[1].xyz, dir), dot(v.to_local[2].xyz, dir));
    let half = v.half_fade.xyz;
    let tiny = select(vec3<f32>(-1e-20), vec3<f32>(1e-20), d >= vec3<f32>(0.0));
    let inv = 1.0 / select(d, tiny, abs(d) < vec3<f32>(1e-20));
    let t0 = (-half - o) * inv;
    let t1 = (half - o) * inv;
    let near = min(t0, t1);
    let far = max(t0, t1);
    let t_in = max(max(near.x, near.y), near.z);
    let t_out = min(min(far.x, far.y), far.z);
    if (t_out < 0.0 || t_in > t_out || t_in > t_max) { return 1.0; }
    var through = 1.0;
    if (t_in > SKY_VOLUME_SKIN) {
        let axis = select(select(2u, 1u, near.y >= near.z), 0u, near.x >= near.y && near.x >= near.z);
        let face = 2u * axis + select(0u, 1u, d[axis] > 0.0);
        through *= sky_volume_lets_through_soft(v, face, sky_volume_face_point(o + d * t_in, axis), opening_penumbra(radius, t_in, t_max, from_light));
    }
    if (t_out <= t_max && through > 0.0) {
        let axis = select(select(2u, 1u, far.y <= far.z), 0u, far.x <= far.y && far.x <= far.z);
        let face = 2u * axis + select(1u, 0u, d[axis] > 0.0);
        through *= sky_volume_lets_through_soft(v, face, sky_volume_face_point(o + d * t_out, axis), opening_penumbra(radius, t_out, t_max, from_light));
    }
    return through;
}

// A box-local point in the axes of the faces across `axis`: (z, y) for x, (x, z) for y, (x, y)
// for z.
fn sky_volume_face_point(q: vec3<f32>, axis: u32) -> vec2<f32> {
    if (axis == 0u) { return q.zy; }
    if (axis == 1u) { return q.xz; }
    return q.xy;
}

const SKY_VOLUME_NO_WALL: f32 = 1e30;
// A ray that starts this close outside a volume (meters) starts inside it: a face it enters
// this soon doesn't stop it. Probes sit on a lattice that walls snapped to the grid meet, so a
// room's face often runs through a plane of probes; rounding put some of them a hair outside
// and some inside, and the ones outside saw a wall at no distance across the whole room. Their
// distance maps then hid the room's wall from them, probe by probe, and the wall beside the
// tavern's upstairs window showed rings of light and dark a meter across round them.
const SKY_VOLUME_SKIN: f32 = 0.01;

// The indoor volumes (bit i for `frame.sky_volumes[i]`) whose boxes camera-relative `rel` is
// within `margin` meters of, along each of the box's axes.
fn near_sky_volumes(rel: vec3<f32>, margin: f32) -> u32 {
    if (shade_skip(SKIP_SKY_VOLUMES)) { return 0u; }
    let p = vec4<f32>(rel, 1.0);
    var near = 0u;
    for (var i = 0u; i < min(frame.counts.w, 16u); i++) {
        let v = frame.sky_volumes[i];
        let local = vec3<f32>(dot(v.to_local[0], p), dot(v.to_local[1], p), dot(v.to_local[2], p));
        if (all(abs(local) < v.half_fade.xyz + margin)) { near |= 1u << i; }
    }
    return near;
}

// The first closed face of an indoor volume (`SkyLightVolume`) a ray crosses within `t_max`, or
// SKY_VOLUME_NO_WALL. The volumes stand for walls probe GI's rays may not see: rock, terrain
// and buildings drawn by other features (a cave's chamber, a house's shell), so without this a
// probe inside sees the sky and the ground below the horizon through them, and a probe outside
// lights what is inside. A ray leaves a volume it starts in through the face its path crosses,
// and enters one it meets the same way; only open faces (within their opening) let it through.
// Boxes are in camera-relative meters with no scale, so distances carry over.
fn sky_volume_wall(origin: vec3<f32>, dir: vec3<f32>, t_max: f32) -> f32 {
    var best = SKY_VOLUME_NO_WALL;
    for (var i = 0u; i < min(frame.counts.w, 16u); i++) {
        best = sky_volume_wall_of(i, origin, dir, t_max, best);
    }
    return best;
}

// `sky_volume_wall` among the volumes of bit mask `volumes` (bit i for `frame.sky_volumes[i]`):
// the same distance where no other volume can be met within `t_max`.
fn sky_volume_wall_among(volumes: u32, origin: vec3<f32>, dir: vec3<f32>, t_max: f32) -> f32 {
    var best = SKY_VOLUME_NO_WALL;
    var left = volumes;
    while (left != 0u) {
        let i = firstTrailingBit(left);
        left &= left - 1u;
        best = sky_volume_wall_of(i, origin, dir, t_max, best);
    }
    return best;
}

// `best`, or the first closed face of indoor volume `i` the ray crosses within `t_max` where
// that is nearer (`sky_volume_wall`, one volume).
fn sky_volume_wall_of(i: u32, origin: vec3<f32>, dir: vec3<f32>, t_max: f32, best: f32) -> f32 {
    let v = frame.sky_volumes[i];
    let o = vec3<f32>(dot(v.to_local[0], vec4<f32>(origin, 1.0)), dot(v.to_local[1], vec4<f32>(origin, 1.0)), dot(v.to_local[2], vec4<f32>(origin, 1.0)));
    let d = vec3<f32>(dot(v.to_local[0].xyz, dir), dot(v.to_local[1].xyz, dir), dot(v.to_local[2].xyz, dir));
    let half = v.half_fade.xyz;
    let tiny = select(vec3<f32>(-1e-20), vec3<f32>(1e-20), d >= vec3<f32>(0.0));
    let inv = 1.0 / select(d, tiny, abs(d) < vec3<f32>(1e-20));
    let t0 = (-half - o) * inv;
    let t1 = (half - o) * inv;
    let near = min(t0, t1);
    let far = max(t0, t1);
    let t_in = max(max(near.x, near.y), near.z);
    let t_out = min(min(far.x, far.y), far.z);
    if (t_out < 0.0 || t_in > t_out || t_in > min(t_max, best)) { return best; }
    // Faces: +x 0, -x 1, +y 2, -y 3, +z 4, -z 5. A ray going up an axis enters through the
    // face at its low end and leaves through the one at its high end; it passes a face only
    // through an opening (`sky_volume_passes`).
    if (t_in > SKY_VOLUME_SKIN) {
        let axis = select(select(2u, 1u, near.y >= near.z), 0u, near.x >= near.y && near.x >= near.z);
        let face = 2u * axis + select(0u, 1u, d[axis] > 0.0);
        if (!sky_volume_passes(v, face, sky_volume_face_point(o + d * t_in, axis))) {
            return t_in;
        }
    }
    if (t_out <= t_max) {
        let axis = select(select(2u, 1u, far.y <= far.z), 0u, far.x <= far.y && far.x <= far.z);
        let face = 2u * axis + select(1u, 0u, d[axis] > 0.0);
        if (!sky_volume_passes(v, face, sky_volume_face_point(o + d * t_out, axis))) {
            return min(best, t_out);
        }
    }
    return best;
}

// Whether anything in the sky occlusion map within `radius` texels of map position `at` (in
// texels) stands higher than depth `top`: one load from the cover pyramid's level whose
// blocks, with their neighbors, reach that far around any point inside them. False only when
// nothing there is higher, so the taps that would read there find no cover.
fn sky_cover_near(at: vec2<f32>, radius: f32, top: f32) -> bool {
    let levels = textureNumLevels(sky_cover);
    let level = min(u32(max(ceil(log2(max(radius, 1.0))) - 1.0, 0.0)), levels - 1u);
    let blocks = vec2<i32>(textureDimensions(sky_cover, level));
    let block = clamp(vec2<i32>(floor(at / f32(2u << level))), vec2<i32>(0), blocks - 1);
    return textureLoad(sky_cover, block, i32(level)).r < top;
}

// Sky visibility from the top-down maps: the occlusion map's solid cover times the leaves of
// the canopy map (leaf crowns are in the canopy map, not the occlusion map: their light comes
// through). `sky_visibility` adds the indoor volumes; shaders outside the renderer (wet ground,
// particles) and the fog read this.
fn sky_map_visibility(rel: vec3<f32>, n: vec3<f32>) -> f32 {
    let leaves = canopy_visibility(rel + n * 0.2);
    canopy_last_visibility = leaves;
    return leaves * sky_occluder_visibility(rel, n);
}

// Sky visibility from the top-down occlusion map alone (solid cover: roofs, rock, trunks).
fn sky_occluder_visibility(rel: vec3<f32>, n: vec3<f32>) -> f32 {
    return sky_occluder_visibility_taps(rel, n, SKY_RING_TAPS, 0.0);
}

// The same with `ring_taps` taps a ring, the rings turned by `turn` of a step between taps.
fn sky_occluder_visibility_taps(rel: vec3<f32>, n: vec3<f32>, ring_taps: u32, turn: f32) -> f32 {
    let params = frame.sky_occlusion_params;
    if (params.x < 0.5 || shade_skip(SKIP_SKY_MAP_TAPS)) { return 1.0; }
    let texel = params.z;
    let depth_range = params.w;
    // Start just off the surface; walls also step one texel and a half out of their own cover.
    let p = rel + n * 0.2 + vec3<f32>(n.x, 0.0, n.z) * (texel * 1.5);
    let c = frame.sky_occlusion * vec4<f32>(p, 1.0);
    let edge = max(abs(c.x), abs(c.y));
    if (edge >= 1.0 || c.z <= 0.0 || c.z >= 1.0) { return 1.0; }
    // Cover must be clearly above the point. Over a surface facing up, its own texel and the
    // bumps around it don't count. Walls have stepped out of their own texel above, and what is
    // over the underside of something is cover (the roof over a ceiling, the ceiling over the
    // top of a wall: with the full margin, the top of every wall under a roof less than
    // 0.3 m + a texel thick, and the ceiling itself, saw open sky).
    let bias = 0.05 + (0.25 + texel) * saturate(n.y);
    // Clip-space steps for one meter along world x and z (orientation-agnostic).
    let step_x = (frame.sky_occlusion * vec4<f32>(1.0, 0.0, 0.0, 0.0)).xy;
    let step_z = (frame.sky_occlusion * vec4<f32>(0.0, 0.0, 1.0, 0.0)).xy;
    let size = vec2<f32>(textureDimensions(sky_occlusion_map));
    // Cover is a texel higher than this (with a little to spare): rings with none skip their
    // taps, and open ground skips them all.
    let top = c.z - bias / depth_range * 0.99;
    let at = (c.xy * vec2<f32>(0.5, -0.5) + 0.5) * size;
    // Taps reach the outer ring's edge, and their 2x2 gathers two texels past it.
    let reach = SKY_CENTER_RADIUS * f32(2u << (SKY_RINGS - 1u)) / texel + 2.0;
    if (!sky_cover_near(at, reach, top)) { return 1.0; }
    var hidden = 0.0;
    for (var ring = -1; ring < i32(SKY_RINGS); ring++) {
        var a = 0.0;
        var b = SKY_CENTER_RADIUS;
        var taps = 1u;
        if (ring >= 0) {
            a = SKY_CENTER_RADIUS * f32(1u << u32(ring));
            b = a * 2.0;
            taps = ring_taps;
            if (!sky_cover_near(at, b / texel + 2.0, top)) { continue; }
        }
        let share = 1.0 / f32(taps);
        for (var k = 0u; k < taps; k++) {
            var o = vec2<f32>(0.0);
            if (ring >= 0) {
                // Odd rings are turned half a step so taps don't line up radially.
                let angle = (f32(k) + 0.5 * f32(u32(ring) & 1u) + turn) * (TAU / f32(ring_taps));
                o = vec2<f32>(cos(angle), sin(angle)) * sqrt((a * a + b * b) * 0.5);
            }
            let tc = c.xy + step_x * o.x + step_z * o.y;
            let uv = tc * vec2<f32>(0.5, -0.5) + 0.5;
            if (any(uv < vec2(0.0)) || any(uv >= vec2(1.0))) { continue; }
            // Gather order: (0,1), (1,1), (1,0), (0,0) texels of the bilinear footprint.
            let tops = textureGather(sky_occlusion_map, sky_occlusion_sampler, uv);
            var cover = vec4<f32>(0.0);
            for (var j = 0; j < 4; j++) {
                let h = (c.z - tops[j]) * depth_range;
                if (h > bias) {
                    let toward = dot(n, vec3<f32>(o.x, h, o.y)) / h;
                    cover[j] = sky_view_factor(a, b, h) * max(toward, 0.0);
                }
            }
            let f = fract(uv * size - 0.5);
            hidden += mix(mix(cover.w, cover.z, f.x), mix(cover.x, cover.y, f.x), f.y) * share;
        }
    }
    // Relative to the sky this surface could see at all (half of it for a wall).
    let vis = saturate(1.0 - hidden / max((1.0 + n.y) * 0.5, 0.05));
    // Fade out over the outer eighth of the map so its edge doesn't show.
    return mix(vis, 1.0, saturate((edge - 0.875) * 8.0));
}

// Share of the sky a reflection sees, from camera-relative `rel` toward `dir` (unit; the
// reflection's dominant direction) on a surface with smooth normal `n` and squared (alpha)
// roughness `roughness`: 1 in the open, toward 0 where cover in the top-down sky occlusion map
// rises above the reflection, such as the trees around a forest pond, the far side of a gully or
// the buildings around a square. It marches the map outward along the reflection's heading
// (SPECULAR_SKY_TAPS taps from about 1 m to 55 m, each a quarter farther than the last, the
// sequence shifted per pixel by `frame_noise` so that walls thinner than the gaps between far
// taps still count once temporal anti-aliasing averages it) and compares the steepest cover with
// the reflection's elevation, softened over the lobe's width. Straight-up reflections and points
// off the map see the sky. The map sees cover from above only, so combine this with
// `sky_visibility` (`shade_surface` takes the smaller of the two).
const SPECULAR_SKY_TAPS: u32 = 18u;

fn specular_sky_visibility(rel: vec3<f32>, dir: vec3<f32>, n: vec3<f32>, roughness: f32) -> f32 {
    let params = frame.sky_occlusion_params;
    let flat_len = length(dir.xz);
    if (params.x < 0.5 || flat_len < 1e-3 || shade_skip(SKIP_SPECULAR_SKY)) { return 1.0; }
    // Heading down past the lobe's width: no cover counts (see the end).
    if (dir.y <= -(0.04 + roughness)) { return 1.0; }
    let p = rel + n * 0.2;
    let c = frame.sky_occlusion * vec4<f32>(p, 1.0);
    let edge = max(abs(c.x), abs(c.y));
    if (edge >= 1.0 || c.z <= 0.0 || c.z >= 1.0) { return 1.0; }
    // Clip-space step for one meter along the heading (orientation-agnostic).
    let heading = dir.xz / flat_len;
    let step = (frame.sky_occlusion * vec4<f32>(heading.x, 0.0, heading.y, 0.0)).xy;
    // Cover must be clearly above the point, as for `sky_map_visibility`: the ground the surface
    // lies on and its bumps don't count (a reflection below the surface's own horizon is
    // `specular_horizon_fade`'s), so open water stays bright out to the horizon.
    let bias = 0.05 + (0.25 + params.z) * saturate(n.y);
    // Sine of the elevation of the highest cover seen so far.
    var steepest = -1.0;
    // Half the taps, each as far again as two of the others: the same reach, and the per-pixel
    // shift still moves every tap over the gap to the next.
    let halved = trial_cut(CUT_SPECULAR_SKY_TAPS);
    let grow = select(1.25, 1.5625, halved);
    var t = pow(grow, frame_noise(pixel_of(rel).yx + 41.0));
    // No cover anywhere along the march (taps reach 1.25^18 m, their gathers two texels
    // past): skip it.
    let size = vec2<f32>(textureDimensions(sky_occlusion_map));
    let at = (c.xy * vec2<f32>(0.5, -0.5) + 0.5) * size;
    let reach = pow(1.25, f32(SPECULAR_SKY_TAPS)) / params.z + 2.0;
    var taps = select(SPECULAR_SKY_TAPS, SPECULAR_SKY_TAPS / 2u, halved);
    if (!sky_cover_near(at, reach, c.z - bias / params.w * 0.99)) { taps = 0u; }
    for (var i = 0u; i < taps; i++) {
        let uv = (c.xy + step * t) * vec2<f32>(0.5, -0.5) + 0.5;
        if (any(uv < vec2(0.0)) || any(uv >= vec2(1.0))) { break; }
        // The highest of the 2x2 texels around the tap (smaller depth is higher).
        let tops = textureGather(sky_occlusion_map, sky_occlusion_sampler, uv);
        let h = (c.z - min(min(tops.x, tops.y), min(tops.z, tops.w))) * params.w;
        if (h > bias) {
            steepest = max(steepest, h * inverseSqrt(h * h + t * t));
        }
        t *= grow;
    }
    // Half the lobe is hidden when the cover is level with the reflection.
    let width = 0.04 + roughness;
    var vis = 1.0 - smoothstep(-width, width, steepest - dir.y);
    // A reflection heading down meets the ground, and the map can't tell cover that reaches it
    // (a wall across the square) from cover over the surface (the top of a ball over its own
    // underside, which a lake's mirror shows): the march took the ball's top for a wall in the
    // way of every reflection under it, black patches on bare metal. Cover counts for the part
    // of the lobe above the horizon only; `sky_visibility` still darkens what is under a roof.
    vis = mix(1.0, vis, saturate(1.0 + dir.y / width));
    return mix(vis, 1.0, saturate((edge - 0.875) * 8.0));
}

// Fade for reflected light whose mirror direction `r` points below the surface's own horizon
// (smooth normal `n`), as a strong normal map's bumps make it do at grazing angles: such a
// reflection would hit the surface itself (Russell 2015, "Horizon occlusion for normal mapped
// reflections"). 1 for a reflection above the horizon.
fn specular_horizon_fade(r: vec3<f32>, n: vec3<f32>) -> f32 {
    let h = saturate(1.0 + 1.3 * dot(r, n));
    return h * h;
}

// How much the haze along a view ray is lit by the sky. From the map: 1 when either end is
// outdoors (the ray then runs mostly through open air), low when looking around under cover;
// the camera's value is computed once per frame (`sky_camera`). Indoor volumes are sampled at
// four points along the ray, so haze deep in a cave stays dark even when the camera stands at
// its mouth, and haze outside stays lit when looking out of one.
fn fog_sky_visibility(rel: vec3<f32>) -> f32 {
    var map = 1.0;
    let at_camera = sky_camera[0].x;
    if (frame.sky_occlusion_params.x > 0.5 && at_camera < 0.99) {
        map = max(at_camera, sky_occluder_visibility(rel, vec3<f32>(0.0, 1.0, 0.0)));
    }
    // The leaves over either end (crowns aren't in the occlusion map).
    if (frame.canopy.w > 0.0) {
        map = min(map, max(canopy_visibility(vec3<f32>(0.0)), canopy_visibility(rel)));
    }
    var volumes = 1.0;
    if (frame.counts.w > 0u) {
        volumes = 0.0;
        for (var i = 0; i < 4; i++) {
            volumes += sky_volume_factor(rel * ((f32(i) + 0.5) * 0.25)) * 0.25;
        }
    }
    return map * volumes;
}

// ---------------------------------------------------------------- ground weather
// What 1.0 in `surface_weather`'s y and z stands for: standing water and snow depth (m).
const SURFACE_PUDDLE_SCALE_M: f32 = 0.04;
const SURFACE_SNOW_SCALE_M: f32 = 0.3;

// The water's height over camera-relative `rel` (camera-relative meters), from the waterline
// stains' grid (`frame.water_line`, `frame.water_levels`; waterline.rs): the nearest cell's, or
// WATER_NONE where no water stands or there is no grid.
const WATER_NONE: f32 = -1.0e20;
fn water_level_at(rel: vec3<f32>) -> f32 {
    let cell = frame.water_line.z;
    if (cell <= 0.0) { return WATER_NONE; }
    let c = vec2<i32>(floor((rel.xz - frame.water_line.xy) / cell));
    if (any(c < vec2<i32>(0)) || any(c >= vec2<i32>(32))) { return WATER_NONE; }
    let i = u32(c.y * 32 + c.x);
    let level = frame.water_levels[i >> 2u][i & 3u];
    if (level < -1.0e29) { return WATER_NONE; }
    return level - frame.water_line.w;
}

// The weather on the ground at camera-relative `rel`, from the `SurfaceLayers` grid the weather
// keeps around the player (1 m cells, filtered), in the weather module's own encoding:
// x wetness (0 dry .. 1 soaked), y standing water depth / SURFACE_PUDDLE_SCALE_M, z snow depth /
// SURFACE_SNOW_SCALE_M (both at most 1), w scorch (0 .. 1 charred). Beyond the grid (fading in
// over its outer tenth, as on the terrain) and without one it is the open ground's state along
// the grid's rim (`frame.surface_open`). Any stage.
//
// The grid describes the ground: under a roof it stays dry. A surface that has nothing above it
// (in the sky occlusion map) yet stands on ground much drier than the open ground is the cover
// itself (a roof, a vehicle's top, a canopy), so it gets the open ground's wetness and snow, and
// the puddles and scorch stay on the ground below. Walls: pass a point half a meter in front of
// them, so they read the ground there rather than the roof over their own footprint.
fn surface_weather(rel: vec3<f32>) -> vec4<f32> {
    let open = frame.surface_open;
    let size = frame.surface_map.zw;
    if (size.x <= 0.0 || size.y <= 0.0) { return open; }
    let uv = (rel.xz - frame.surface_map.xy) / size;
    let edge = min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y));
    if (edge <= 0.0) { return open; }
    var w = mix(open, textureSampleLevel(surface_weather_map, linear_clamp, uv, 0.0), smoothstep(0.0, 0.1, edge));
    // How much drier than the open ground: what a shelter leaves under it.
    let sheltered = saturate((open.x - w.x) / max(open.x, 0.05));
    let params = frame.sky_occlusion_params;
    if (sheltered <= 0.0 || params.x < 0.5) { return w; }
    let c = frame.sky_occlusion * vec4<f32>(rel, 1.0);
    let map_edge = max(abs(c.x), abs(c.y));
    if (map_edge >= 1.0 || c.z <= 0.0 || c.z >= 1.0) { return w; }
    // Cover at least half a meter above the point, blended over the 2x2 texels around it
    // (gather order: (0,1), (1,1), (1,0), (0,0)).
    let tuv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let tops = textureGather(sky_occlusion_map, sky_occlusion_sampler, tuv);
    let covered = step(vec4<f32>(0.5), (vec4<f32>(c.z) - tops) * params.w);
    let f = fract(tuv * vec2<f32>(textureDimensions(sky_occlusion_map)) - 0.5);
    let cover = mix(mix(covered.w, covered.z, f.x), mix(covered.x, covered.y, f.x), f.y);
    // Fade out over the outer eighth of the map, like `sky_visibility`.
    let k = sheltered * (1.0 - cover) * (1.0 - saturate((map_edge - 0.875) * 8.0));
    w.x = mix(w.x, open.x, k);
    w.z = mix(w.z, max(w.z, open.z), k);
    w.y *= 1.0 - k;
    w.w *= 1.0 - k;
    return w;
}

// ---------------------------------------------------------------- screen light maps
// What the screen light pass worked out for the surface at a pixel: the lighting terms that
// depend on where a surface is and which way it faces, not on what it is made of. A pixel's
// shader runs once for every triangle that touches its 2x2 block of pixels (two to three times
// a pixel where triangles are a few pixels across), and every run used to read the shadow maps,
// march the depth, tap the sky map's rings and blend eight probes again; the pass does it once
// a pixel and shading loads the answers. `on` is false where there are none: the cut is off
// (`CUT_SCREEN_LIGHT`), the view has no maps (stand-ins) or the prepass didn't draw this
// surface (transparent things, anything in front of the prepass geometry), and shading then
// works the terms out itself as before.
struct ScreenLight {
    on: bool,
    sun: f32,        // shadow maps and people's capsules (`shadow_factor`, `capsule_occlusion`.x)
    maps: f32,       // the shadow maps alone, from the sunlit side (`shadow_factor`)
    contact: f32,    // `contact_shadow`
    distant: f32,    // `distant_shadow`
    sky: f32,        // `sky_visibility`
    people_sky: f32, // `capsule_occlusion`.y
    canopy: f32,     // `canopy_visibility` as `sky_visibility` leaves it
    spec_sky: f32,   // `specular_sky_visibility`
    probes: vec4<f32>, // `probe_gi`
};

fn screen_light(rel: vec3<f32>) -> ScreenLight {
    var out: ScreenLight;
    out.on = false;
    if (!trial_cut(CUT_SCREEN_LIGHT) || textureDimensions(light_a).x <= 1u) { return out; }
    let pixel = vec2<i32>(floor(pixel_of(rel)));
    if (!in_prepass(rel, pixel)) { return out; }
    let a = textureLoad(light_a, pixel, 0);
    let b = textureLoad(light_b, pixel, 0);
    out.on = true;
    out.sun = min(a.r, b.a);
    out.maps = a.r;
    out.contact = a.g;
    out.distant = a.b;
    out.sky = a.a;
    out.people_sky = b.r;
    out.canopy = b.g;
    out.spec_sky = b.b;
    out.probes = textureLoad(light_gi, pixel, 0);
    return out;
}

// The side of a surface with normal `n` that the sun is on: what the shadow maps are read
// for (a thin sheet lit from behind is shadowed as seen from its far side).
fn sunlit_side(n: vec3<f32>) -> vec3<f32> {
    return select(-n, n, dot(n, frame.sun_dir.xyz) >= 0.0);
}

// The direction a surface with normal `n` and squared roughness `roughness`, seen along `v`
// (toward the viewer), reflects around: between the mirror direction and the normal (Lagarde
// and de Rousiers 2014).
fn dominant_reflection(n: vec3<f32>, v: vec3<f32>, roughness: f32) -> vec3<f32> {
    return normalize(mix(n, reflect(-v, n), (1.0 - roughness) * (sqrt(1.0 - roughness) + roughness)));
}

// ---------------------------------------------------------------- surface shading
// The specular part (pre-exposed) of the last `shade_surface`, `shade_surface_shadowed` or
// `shade_thin_surface` this invocation ran: what the surface reflects, sun, lamps and sky, as
// opposed to what it scatters (diffuse) or gives off. A blended surface keeps it whole while
// its diffuse light fades with its alpha (mesh.wgsl).
var<private> shade_specular: vec3<f32>;

// The shadow maps' answer for the surface the last of those shaded, from its sunlit side, where
// the screen light pass had worked it out (`ScreenLight::maps`); -1 where it had not. For a
// shader that adds sunlight of its own to the same point (light through a blade of grass) and
// would read the maps a second time for it.
var<private> shade_sun_maps: f32 = -1.0;
// `shade_sun_maps` with people's capsules (`ScreenLight::sun`): what the sun through a blade of
// grass takes.
var<private> shade_sun_people: f32 = -1.0;

// Returns pre-exposed radiance for a lit surface at camera-relative position `rel`.
fn shade_surface(s: Surface, rel: vec3<f32>) -> vec3<f32> {
    return shade_surface_shadowed(s, rel, 1.0);
}

// `shade_surface` with extra sun visibility (0..1) from relief too small for the shadow maps,
// such as parallax self-shadowing: deep mortar joints and the gaps between cobbles stay dark
// in low sun.
fn shade_surface_shadowed(s: Surface, rel: vec3<f32>, sun_visibility: f32) -> vec3<f32> {
    return shade_surface_sides(s, rel, sun_visibility, s.normal, false);
}

// Shading for a thin sheet seen from one side: a leaf, a petal, a curtain, a paper lantern
// (double-sided or alpha-masked cards). `face` is the geometric normal of the side the camera
// sees (unit, toward the camera: the triangle's own normal, not the shading normal), and
// `s.normal` the shading normal on that side.
//
// Diffuse light follows the shading normal, so cards with bent normals (a crown or a grass tuft
// shaded as one rounded volume) stay lit whichever way each card faces; a flat sheet's normal
// is on the side in view, so its far side stays dark. Highlights come only from light on the
// side in view. Light from the far side never makes a highlight: `s.subsurface` of it shines
// through instead, diffuse with a soft forward glow (looking toward the light through the
// sheet), wrapped around the terminator, tinted by the albedo (deeper, as light that crossed a
// leaf is) and shadowed by the shadow maps as seen from the lit side. Sky light shines through
// from behind the same way. With `subsurface` 0 nothing comes through. `sun_visibility` is as
// for `shade_surface_shadowed`.
fn shade_thin_surface(s: Surface, rel: vec3<f32>, sun_visibility: f32, face: vec3<f32>) -> vec3<f32> {
    return shade_surface_sides(s, rel, sun_visibility, face, true);
}

// The color light takes on crossing a thin sheet of diffuse color `c`: the same hue, deeper
// (half way to the color squared over its brightest channel, which keeps that channel).
fn thin_surface_tint(c: vec3<f32>) -> vec3<f32> {
    let peak = max(max(c.r, c.g), max(c.b, 1e-4));
    return mix(c, c * c / peak, 0.5);
}

// Light let through a thin sheet toward the camera (direction `v`) per unit of light arriving
// along `l` on its far side (1/sr): diffuse, wrapped past the terminator of the shading normal
// (`n_dot_l` < 0 is light from behind) and with a forward glow toward the light's direction of
// travel; normalized like a Lambertian lobe.
fn thin_surface_through(n_dot_l: f32, v: vec3<f32>, l: vec3<f32>) -> f32 {
    let wrap = 0.5;
    let reach = saturate((wrap - n_dot_l) / (1.0 + wrap));
    let forward = pow(saturate(dot(v, -l)), 4.0);
    return reach * (0.75 + 0.75 * forward) * INV_PI;
}

// How much of a light from direction `l` falls on the side of a thin sheet in view (x; `face`
// points toward the camera) and on its far side (y). Both are 0 edge-on, so the switch from
// reflected to transmitted light is smooth.
fn thin_surface_sides(face: vec3<f32>, l: vec3<f32>) -> vec2<f32> {
    let c = dot(face, l);
    return vec2<f32>(smoothstep(0.0, 0.08, c), smoothstep(0.0, 0.08, -c));
}

// Surface shading. With `thin`, `s` is the side in view of a thin sheet facing `face`
// (`shade_thin_surface`); otherwise `face` is unused.
fn shade_surface_sides(s: Surface, rel: vec3<f32>, sun_visibility: f32, face: vec3<f32>, thin: bool) -> vec3<f32> {
    if (shade_skip(SKIP_LIGHTING)) {
        shade_specular = vec3<f32>(0.0);
        shade_sun_maps = -1.0;
        shade_sun_people = -1.0;
        return pre_expose(s.albedo * 3000.0 + s.emissive);
    }
    let v = normalize(-rel);
    let n = s.normal;
    let roughness = s.roughness * s.roughness;
    let n_dot_v = max(dot(n, v), 1e-4);
    let f0 = mix(vec3(0.16 * s.reflectance * s.reflectance), s.albedo, s.metallic);
    let diffuse_color = s.albedo * (1.0 - s.metallic);
    // What a thin sheet lets through from its far side.
    let translucent = thin && s.subsurface > 0.0;
    let through_color = thin_surface_tint(diffuse_color) * select(0.0, saturate(s.subsurface), translucent);
    var color = vec3(0.0);
    // The reflected part of `color` (`shade_specular`).
    var specular = vec3(0.0);

    // Sun.
    let l = frame.sun_dir.xyz;
    let n_dot_l_raw = dot(n, l);
    let n_dot_l = saturate(n_dot_l_raw);
    let sun_above = frame.sun_color.rgb * sun_transmittance(rel) * cloud_shadow(rel);
    let in_fog = height_fog_sunlight(rel);
    // The terms the screen light pass has worked out for this pixel, if it has.
    let lit = screen_light(rel);
    shade_sun_maps = select(-1.0, lit.maps, lit.on);
    shade_sun_people = select(-1.0, lit.sun, lit.on);
    // People's capsules: their shadow just above the point and the sky they hide.
    var capsules = vec2<f32>(1.0, lit.people_sky);
    // (A thin sheet's sun from the pass, or read here: `CUT_THIN_OWN_SUN`.)
    let sun_from_pass = lit.on && !(thin && trial_cut(CUT_THIN_OWN_SUN));
    if (!sun_from_pass) { capsules = capsule_occlusion(rel, n); }
    let sun_light = sun_above * in_fog.x;
    let sides = thin_surface_sides(face, l);
    if (thin && dot(sun_light, sun_light) > 0.0 && (n_dot_l > 0.0 || (translucent && sides.y > 0.0))) {
        // Shadowed as seen from the sheet's sunlit side, so the sheet doesn't shadow itself.
        let lit_side = select(-face, face, sides.x > 0.0);
        var shadow = lit.sun * sun_visibility;
        if (sun_from_pass) {
            shadow *= lit.distant;
        } else {
            shadow = min(shadow_factor(rel, lit_side), capsules.x) * sun_visibility;
            if (shadow > 0.0) { shadow *= distant_shadow(rel, lit_side); }
        }
        if (shadow > 0.0 && n_dot_l > 0.0) {
            // Diffuse light follows the shading normal, whichever way the sheet faces: foliage
            // bends its normals so a crown or a tuft of cards shades as one rounded volume.
            // Highlights and contact shadows only come with the sun on the side in view.
            var reflected = diffuse_color * INV_PI;
            var highlight = vec3(0.0);
            var contact = 1.0;
            if (sides.x > 0.0) {
                let h = normalize(l + v);
                let spec = d_ggx(saturate(dot(n, h)), roughness) * v_smith_ggx_correlated(n_dot_v, n_dot_l, roughness)
                    * f_schlick(f0, saturate(dot(l, h)));
                highlight = spec * sides.x;
                reflected += highlight;
                if (sun_from_pass) {
                    contact = mix(1.0, lit.contact, sides.x);
                } else {
                    contact = mix(1.0, contact_shadow(rel, face), sides.x);
                }
            }
            color += reflected * (n_dot_l * contact * shadow) * sun_light;
            specular += highlight * (n_dot_l * contact * shadow) * sun_light;
        }
        if (shadow > 0.0 && sides.y > 0.0) {
            color += through_color * (thin_surface_through(n_dot_l_raw, v, l) * sides.y * shadow) * sun_light;
        }
    } else if (!thin && dot(sun_light, sun_light) > 0.0 && (n_dot_l_raw > 0.0 || s.subsurface > 0.0)) {
        // (A surface turned away from the sun that lets none through gets none of its light,
        // whatever the shadow maps say: they are not read for it.)
        var shadow = lit.sun * sun_visibility;
        if (lit.on) {
            if (n_dot_l_raw > 0.0) { shadow *= lit.contact * lit.distant; }
        } else {
            shadow = min(shadow_factor(rel, n), capsules.x) * sun_visibility;
            if (shadow > 0.0 && n_dot_l_raw > 0.0) {
                shadow *= contact_shadow(rel, n) * distant_shadow(rel, n);
            }
        }
        let h = normalize(l + v);
        let n_dot_h = saturate(dot(n, h));
        let l_dot_h = saturate(dot(l, h));
        let spec = d_ggx(n_dot_h, roughness) * v_smith_ggx_correlated(n_dot_v, n_dot_l, roughness)
            * f_schlick(f0, l_dot_h);
        let wrap = saturate((n_dot_l_raw + s.subsurface) / ((1.0 + s.subsurface) * (1.0 + s.subsurface)));
        let diffuse = diffuse_color * INV_PI * select(n_dot_l, wrap, s.subsurface > 0.0);
        color += (diffuse + spec * n_dot_l) * sun_light * shadow;
        specular += spec * n_dot_l * sun_light * shadow;
        // Back-lit translucency (leaves glowing against the sun).
        if (s.subsurface > 0.0) {
            let back = pow(saturate(dot(v, -l)), 4.0) * s.subsurface * 0.35;
            color += diffuse_color * back * sun_light * shadow * INV_PI;
        }
    }

    // Point lights: every lamp in view, or with `CUT_TILED_LAMPS` those that reach this
    // pixel's tile (`lamp_mask`), nearest first either way.
    let count = select(frame.counts.x, 0u, shade_skip(SKIP_POINT_LIGHTS));
    let lamps = lamp_mask(rel, count);
    // The room this surface is in, a little off it toward the side it faces: a wall's inside
    // is in the room, its outside is not.
    let smooth_normal = surface_smooth_normal(s);
    let here = select(0u, sky_volume_at(rel + smooth_normal * 0.05), count > 0u);
    let lamp_noise = select(0.0, frame_noise(pixel_of(rel)), count > 0u);
    for (var w = 0u; w * 32u < count; w++) {
        var bits = lamp_word(lamps, w, count);
        loop {
            if (bits == 0u) { break; }
            let i = w * 32u + firstTrailingBit(bits);
            bits &= bits - 1u;
            let light = point_lights[i];
            let to_light = light.position_range.xyz - rel;
            let dist2 = dot(to_light, to_light);
            let range = light.position_range.w;
            if (dist2 > range * range) { continue; }
            let dist = sqrt(dist2);
            let pl = to_light / max(dist, 1e-4);
            let nl = saturate(dot(n, pl));
            if (nl <= 0.0 && s.subsurface <= 0.0) { continue; }
            var reach = lamp_reach_sized(lamp_room(light), here, light.position_range.xyz, rel, lamp_radius(light));
            if (reach <= 0.0) { continue; }
            reach *= lamp_shadow(light, rel, smooth_normal, lamp_noise);
            if (reach <= 0.0) { continue; }
            let falloff = reach * sq(saturate(1.0 - sq(dist2 / (range * range)))) / max(dist2, sq(light.color_radius.w));
            // The highlight is the lamp's sphere's, not a point's (Karis 2013, "Real shading in
            // Unreal Engine 4"): it comes from the point of the sphere nearest the reflected ray,
            // and the lobe widens by the angle the sphere fills, its energy kept. A mirror (still
            // water, glass, polished metal) so shows a lamp as a bright spot of the lamp's size
            // where the lamp's reflection falls; as a point, its glint was a speck a lobe narrower
            // than a pixel's worth of surface, and the glossy surface round it outshone it.
            let r_dir = reflect(-v, n);
            let to_ray = dot(to_light, r_dir) * r_dir - to_light;
            let bulb = light.color_radius.w;
            let sl = normalize(to_light + to_ray * saturate(bulb / max(length(to_ray), 1e-6)));
            let nl_spec = saturate(dot(n, sl));
            let a = max(roughness, 0.02);
            let a_wide = saturate(a + bulb / (2.0 * max(dist, 1e-3)));
            let h = normalize(sl + v);
            let spec = d_ggx(saturate(dot(n, h)), a_wide) * sq(a / a_wide) *
                v_smith_ggx_correlated(n_dot_v, nl_spec, roughness) * f_schlick(f0, saturate(dot(sl, h))) * nl_spec;
            if (thin) {
                // Reflected (highlights only from the side in view), let through from the far side.
                let lit = thin_surface_sides(face, pl);
                let reflected = diffuse_color * INV_PI * nl + spec * lit.x;
                let through = through_color * (thin_surface_through(dot(n, pl), v, pl) * lit.y);
                color += (reflected + through) * light.color_radius.rgb * falloff;
                specular += spec * lit.x * light.color_radius.rgb * falloff;
                continue;
            }
            let wrap = saturate((dot(n, pl) + s.subsurface) / (1.0 + s.subsurface));
            color += (diffuse_color * INV_PI * max(nl, wrap * s.subsurface) + spec) * light.color_radius.rgb * falloff;
            specular += spec * light.color_radius.rgb * falloff;
        }
    }

    // Sky / ambient (occluded in caves and interiors; the constant fill stays), darkened in
    // creases by the material's and the screen-space ambient occlusion. How much sky the
    // surface sees comes from its smooth normal, so cover doesn't follow the normal map's
    // wrinkles; the shading normal still picks which part of the sky lights it.
    let smooth_n = surface_smooth_normal(s);
    var sky_vis = lit.sky;
    if (lit.on) {
        canopy_last_visibility = lit.canopy;
    } else {
        sky_vis = sky_visibility(rel, smooth_n);
    }
    let fill = ambient_fill(rel + smooth_n * 0.2);
    var sky_light = sky_ambient_covered(n, sky_vis);
    // Far below the camera (seen from orbit or a high aircraft) the environment map's sky is
    // the camera's, not the surface's: take the surface's own from the atmosphere.
    let own_sky = atmosphere_sky_ambient_weight(rel);
    if (own_sky > 0.0) {
        sky_light = mix(sky_light, atmosphere_sky_ambient(rel, n) * frame.sun_color.rgb + fill, own_sky);
    }
    // Sunlight the fog above scatters down, from the whole sky above.
    var fog_light = vec3<f32>(0.0);
    if (in_fog.y > 0.0) {
        fog_light = sun_above * (in_fog.y * INV_PI * (0.5 + 0.5 * dot(n, fog_up(rel))));
    }
    sky_light += fog_light;
    var irradiance = ((sky_light - fill) * sky_vis + fill) * PI;
    // Under leaves, the light they hold back comes from them instead (the probes' rays see the
    // same, `canopy_ray_transmittance`).
    irradiance += canopy_leaf_radiance(canopy_last_visibility) * (PI * (1.0 - canopy_last_visibility));
    // Where the probes cover, their light instead: the sky through whatever openings their rays
    // find, and light bounced off everything around, on screen or not.
    var probes = lit.probes;
    if (!lit.on) { probes = probe_gi(rel, smooth_n, v); }
    let probe_share = probes.a * frame.gi_size.w;
    // The reflected sky follows them too: dimmed as far as the probes find the point darker than
    // the guess (reflection normalization, Lagarde and Zanuttini 2012).
    var reflection_scale = 1.0;
    if (probe_share > 0.0) {
        let guess = irradiance;
        // The probes' rays see the environment map, without the fog's light: that stays the
        // guess's.
        let lit = probes.rgb + (fill + fog_light * sky_vis) * PI;
        irradiance = mix(guess, lit, probe_share);
        reflection_scale = mix(1.0, saturate(luminance(lit) / max(luminance(guess), 1e-4)), probe_share);
    }
    // Rough surfaces reflect around a direction between the mirror direction and the normal
    // (Lagarde and de Rousiers 2014).
    let r = reflect(-v, n);
    let dominant = dominant_reflection(n, v, roughness);
    // Reflected sky: what the cover overhead leaves, less the low sky that cover around hides
    // along the reflection (trees around a pond; rough surfaces, whose lobe is wide, rely on
    // the cover overhead alone), faded where bumps reflect from below the surface's horizon.
    var spec_sky = sky_vis;
    let lobe_wide = saturate(roughness * 2.0);
    if (lobe_wide < 1.0) {
        var around = lit.spec_sky;
        if (!lit.on) { around = specular_sky_visibility(rel, dominant, smooth_n, roughness); }
        spec_sky = min(spec_sky, mix(around, 1.0, lobe_wide));
    }
    let ssr_traced = screen_reflection_traced(rel);
    let ssr = vec4<f32>(ssr_traced.rgb, abs(ssr_traced.a));
    if (ssr_traced.a < 0.0) {
        // The world rays traced the reflection: the sky they missed is open but for the cover
        // overhead. (The cover map's march would dim it beside each thing they met, which the
        // map sees a little wider than it is: a rim of dark specks.)
        spec_sky = sky_vis;
    }
    spec_sky *= specular_horizon_fade(r, smooth_n) * reflection_scale;
    let spec_env = mix(sample_env_rough(dominant, s.roughness) * spec_sky + fill, ssr.rgb, ssr.a);
    let env_brdf = env_brdf_approx(f0, s.roughness, n_dot_v);
    let visibility = min(s.occlusion, screen_ao(rel)) * capsules.y;
    color += diffuse_color * irradiance * INV_PI * ao_multibounce(visibility, diffuse_color);
    // Sky light shining through a thin sheet from behind.
    if (translucent) {
        color += through_color * ((sky_ambient_covered(-n, sky_vis) - fill) * sky_vis + fill) * visibility;
    }
    // Light bounced from nearby surfaces (its rays already stop at whatever occludes them).
    // The probes carry the larger part of it where they cover: screen-space GI keeps the
    // contact detail they are too coarse for.
    color += diffuse_color * screen_gi(rel) * (1.0 - 0.5 * probe_share);
    let reflected_sky = spec_env * env_brdf * specular_occlusion(n_dot_v, visibility, roughness);
    color += reflected_sky;
    specular += reflected_sky;

    color += s.emissive;
    shade_specular = pre_expose(specular);
    return pre_expose(color);
}

// ---------------------------------------------------------------- fog / aerial perspective
// Height used by fog: altitude above the planet surface, or world y without a planet. Exact to
// millimeters near the camera (no r - R cancellation at planetary scale).
fn fog_height(rel: vec3<f32>) -> f32 {
    if (frame.planet.w > 0.0) {
        let r0 = frame.planet.w + frame.camera_world.w;
        let q = 2.0 * r0 * dot(rel, normalize(-frame.planet.xyz)) + dot(rel, rel); // r^2 - r0^2
        return frame.camera_world.w + q / (sqrt(max(r0 * r0 + q, 0.0)) + r0);
    }
    return frame.camera_world.y + rel.y;
}

// Extinction of the height fog (1/m) at camera-relative `rel` (`FogSettings`: density at the
// base height, falling off exponentially above it).
fn height_fog_density(rel: vec3<f32>) -> f32 {
    let h = fog_height(rel) - frame.fog.z;
    return frame.fog.x * exp(-max(frame.fog.y, 1e-5) * max(h, -100.0));
}

// Optical depth of the height fog along `dir` from `t0` to `t1` meters from the camera: the
// analytic integral of density * exp(-falloff * height) with height linear along the ray.
// Stable for any distance and altitude (orbit, the Moon): both exponents are clamped.
fn height_fog_optical_depth(dir: vec3<f32>, t0: f32, t1: f32) -> f32 {
    let falloff = max(frame.fog.y, 1e-5);
    let ha = fog_height(dir * t0) - frame.fog.z;
    let hb = fog_height(dir * t1) - frame.fog.z;
    let ea = exp(-falloff * max(ha, -100.0));
    let eb = exp(-falloff * max(hb, -100.0));
    let dh = hb - ha;
    let len = t1 - t0;
    if (abs(dh) > 0.01) {
        return frame.fog.x * len * (ea - eb) / (falloff * dh);
    }
    return frame.fog.x * len * ea;
}

// Local up at camera-relative `rel`: away from the planet's center, or +y without a planet.
fn fog_up(rel: vec3<f32>) -> vec3<f32> {
    if (frame.planet.w > 0.0) { return normalize(rel - frame.planet.xyz); }
    return vec3<f32>(0.0, 1.0, 0.0);
}

// Sunlight inside the height fog at camera-relative `rel`, as shares of the sunlight above the
// fog: x the direct beam the fog above lets through (dimmed along the sun's slanted path through
// the fog's column), y the light the fog scatters down from it, which arrives from the whole
// sky above (per unit of horizontal sunlight irradiance above the fog). Deep in a fog bank the
// sun's disc fades, shadows soften and the light comes from the fog around. Two-stream
// transmission of a conservative layer with the fog's anisotropy, times the fog's albedo.
fn height_fog_sunlight(rel: vec3<f32>) -> vec2<f32> {
    return height_fog_sunlight_between(rel, rel);
}

// `height_fog_sunlight` averaged over the fog between camera-relative `a` and `b`, weighted by
// its density, so a stretch of fog reaching into a thin ground layer (a far froxel) is lit as
// the layer's fog is, exactly for any length.
fn height_fog_sunlight_between(a: vec3<f32>, b: vec3<f32>) -> vec2<f32> {
    if (frame.fog.x <= 0.0) { return vec2<f32>(1.0, 0.0); }
    let falloff = max(frame.fog.y, 1e-5);
    // u: the density relative to the base height's; the fog's column above a point is
    // `column * u`.
    let ua = exp(-falloff * max(fog_height(a) - frame.fog.z, -100.0));
    let ub = exp(-falloff * max(fog_height(b) - frame.fog.z, -100.0));
    let u0 = min(ua, ub);
    let u1 = max(ua, ub);
    let column = frame.fog.x / falloff;
    if (column * u1 < 1e-4) { return vec2<f32>(1.0, 0.0); }
    let mu = dot(fog_up(0.5 * (a + b)), frame.sun_dir.xyz);
    // Optical depths per unit of u: the sun's slanted path, and the layer's diffuse thickness.
    let k = column / max(mu, 0.02);
    let d = 0.75 * (1.0 - frame.fog_color.w) * column;
    let du = u1 - u0;
    let um = 0.5 * (u0 + u1);
    var direct = exp(-k * um);
    if (k * du > 1e-3) { direct = (exp(-k * u0) - exp(-k * u1)) / (k * du); }
    if (mu <= 0.0) { return vec2<f32>(direct, 0.0); }
    var total = 1.0 / (1.0 + d * um);
    if (d * du > 1e-3) { total = log((1.0 + d * u1) / (1.0 + d * u0)) / (d * du); }
    return vec2<f32>(direct, max(total - direct, 0.0) * mu * luminance(frame.fog_color.rgb));
}

// Sky light reaching fog from every direction (cd/m^2, without the ambient fill): the sky's and
// the ground's radiance averaged over the whole sphere, which fog scatters about evenly. The
// ground's is the guess (`ground_guess`), not the ground the view sees: fog in front of the
// ground is part of what the view measures as the ground, so fog lit by that measure lit
// itself, brighter every frame (a still view's fog crept for seconds).
fn fog_sky_light() -> vec3<f32> {
    let up = textureSampleLevel(env_irradiance, env_sampler, vec2<f32>(0.5, 0.0), 0.0).rgb;
    let down = textureSampleLevel(env_irradiance, env_sampler, vec2<f32>(0.5, 1.0), 0.0).rgb;
    return max(0.5 * (up + down - ground_seen_excess()), vec3<f32>(0.0));
}

// Radiance (cd/m^2, not pre-exposed) of height fog thick enough to hide everything behind it,
// seen along `dir` with the fog at `at` (camera-relative; `height_fog_scatter_point`): sunlight
// through the air with the fog's phase function (`sun`: the share of the fog it reaches past
// mountains and clouds, `height_fog_sun_visibility`) and sky light, both scaled by `lit` (the
// open sky the fog sees), plus the ambient fill. This is the fog beyond the volumetric range
// (or all of it with volumetrics off). Sunlight and sky light are the fog's own: haze over
// the night side of a planet seen from orbit gets neither the sun nor the sunlit sky around
// the camera. Deep in a fog bank the fog above dims the sun and lights it from all around
// (`height_fog_sunlight`).
fn height_fog_radiance(dir: vec3<f32>, at: vec3<f32>, lit: f32, sun: f32) -> vec3<f32> {
    return height_fog_lit(dir, at, height_fog_sunlight(at), lit, sun);
}

// `height_fog_radiance` with the sunlight inside the fog given (`height_fog_sunlight_along`).
fn height_fog_lit(dir: vec3<f32>, at: vec3<f32>, in_fog: vec2<f32>, lit: f32, sun: f32) -> vec3<f32> {
    let sun_above = frame.sun_color.rgb * sun_transmittance(at);
    // The direct beam, and what the fog above scatters down from it, which arrives from the
    // upper half of the sphere; both shaded as the sun is (`sun`: under a cloud the fog above is
    // in its shadow too).
    let sunlight = sun_above * (in_fog.x * henyey_greenstein(dot(dir, frame.sun_dir.xyz), frame.fog_color.w)
        + in_fog.y * 0.5 * INV_PI);
    var sky = fog_sky_light();
    // Far below the camera the environment map's sky is the camera's (black space above the
    // planet from orbit): take the sky around the fog from the atmosphere, as surfaces do.
    let own = atmosphere_sky_ambient_weight(at);
    if (own > 0.0) {
        let up = normalize(at - frame.planet.xyz);
        let around = 0.5 * (atmosphere_sky_ambient(at, up) + atmosphere_sky_ambient(at, -up));
        sky = mix(sky, around * frame.sun_color.rgb, own);
    }
    return frame.fog_color.rgb * ((sunlight * sun + sky) * lit + frame.ambient.rgb);
}

// How far past `t0` along `dir` the height fog between `t0` and `t1` reaches optical depth
// `tau` (the inverse of `height_fog_optical_depth`, with height linear along the ray), clamped
// to the segment.
fn height_fog_depth_at(dir: vec3<f32>, t0: f32, t1: f32, tau: f32) -> f32 {
    let falloff = max(frame.fog.y, 1e-5);
    let density = max(frame.fog.x, 1e-12);
    let ha = max(fog_height(dir * t0) - frame.fog.z, -100.0);
    let hb = max(fog_height(dir * t1) - frame.fog.z, -100.0);
    let len = t1 - t0;
    let dh = hb - ha;
    let ea = exp(-falloff * ha);
    var t = tau / (density * ea);
    if (abs(dh) > 0.01) {
        let slope = dh / len;
        let e = max(ea - tau * falloff * slope / density, 1e-30);
        t = (-log(e) / falloff - ha) / slope;
    }
    return clamp(t, 0.0, len);
}

// Where the height fog between `t0` and `t1` along `dir` scatters most of its light from, for
// its lighting (`height_fog_radiance`): the point by which half of it is reached. Ground haze
// seen from orbit is lit where it lies, not at the top of the air.
fn height_fog_scatter_point(dir: vec3<f32>, t0: f32, t1: f32, tr: f32) -> vec3<f32> {
    let tau = -log(1.0 - 0.5 * (1.0 - tr));
    return dir * (t0 + height_fog_depth_at(dir, t0, t1, tau));
}

// `height_fog_sunlight` for the fog between `t0` and `t1` along `dir` (transmittance `tr`):
// averaged over where a quarter and three quarters of its light is scattered, as the dimming
// changes fast with height in a thin layer.
fn height_fog_sunlight_along(dir: vec3<f32>, t0: f32, t1: f32, tr: f32) -> vec2<f32> {
    let scattered = 1.0 - tr;
    let near = dir * (t0 + height_fog_depth_at(dir, t0, t1, -log(1.0 - 0.25 * scattered)));
    let far = dir * (t0 + height_fog_depth_at(dir, t0, t1, -log(1.0 - 0.75 * scattered)));
    return 0.5 * (height_fog_sunlight(near) + height_fog_sunlight(far));
}

// Whether sunlight reaches camera-relative point `rel` in the air past the far shadow map's
// casters (mountains, terrain, big buildings): one filtered tap, 1 outside the map.
fn far_shadow_sun(rel: vec3<f32>) -> f32 {
    let params = frame.far_shadow_params;
    let lp = frame.far_shadow * vec4<f32>(rel, 1.0);
    let uv = lp.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if (any(uv < vec2(0.0)) || any(uv > vec2(1.0)) || lp.z > 1.0) { return 1.0; }
    // Two texels toward the sun, so air just above the ground isn't shaded by the ground's own
    // texels.
    let z_ref = lp.z - 2.0 * params.y * params.z;
    return textureSampleCompareLevel(shadow_map, shadow_sampler, uv, i32(params.w), z_ref);
}

// The sunlit share of the light the height fog between `t0` and `t1` meters along `dir` scatters
// toward the camera, from the far shadow map and the cloud shadows: haze in the shadow of a
// mountain or a ridge doesn't glow, so a mountain with the sun behind it keeps its contrast
// instead of hiding behind sunlit haze, low sun casts mountain shadows into the valley's haze,
// and haze under a cloud is as dim as the ground there (its sun glow too). `tr` is the fog's
// transmittance over the segment. The samples sit at equal steps of what the fog scatters
// (1 - transmittance), so a thin layer of ground haze is sampled where the ray crosses it.
// 1 without either.
const HAZE_SHADOW_SAMPLES: i32 = 8;

fn height_fog_sun_visibility(dir: vec3<f32>, t0: f32, t1: f32, tr: f32, noise: f32) -> f32 {
    return height_fog_sun_visibility_n(dir, t0, t1, tr, noise, HAZE_SHADOW_SAMPLES);
}

// `height_fog_sun_visibility` with `samples` samples.
fn height_fog_sun_visibility_n(dir: vec3<f32>, t0: f32, t1: f32, tr: f32, noise: f32, samples: i32) -> f32 {
    let mountains = frame.far_shadow_params.x > 0.0 && frame.sun_color.w > 0.5;
    let clouds = frame.cloud_shadow_params.x > 0.5;
    if ((!mountains && !clouds) || tr >= 1.0) { return 1.0; }
    var sum = 0.0;
    for (var i = 0; i < samples; i++) {
        // Optical depth from t0 at which this share of the segment's scattering is reached,
        // then where along the ray the fog adds up to it.
        let tau = -log(1.0 - (f32(i) + noise) / f32(samples) * (1.0 - tr));
        let q = dir * (t0 + height_fog_depth_at(dir, t0, t1, tau));
        var lit = 1.0;
        if (mountains) { lit = far_shadow_sun(q); }
        if (clouds) { lit *= cloud_shadow(q); }
        sum += lit;
    }
    return sum / f32(samples);
}

// Volumetric fog between the camera and view depth `depth` (meters, up to the range) in the
// direction of camera-relative `rel`: light scattered toward the camera (pre-exposed) and
// transmittance. Depth slices are spaced exponentially (fine near the camera); texel z of the
// volume holds the integral to the far edge of slice z.
//
// The four froxel columns around the pixel are read and blended by hand:
// - Between the two edges of the slice the depth falls in, a column's fog is taken as uniform:
//   transmittance falls exponentially and the light builds up as it does in `cs_integrate`.
//   (Blending the edges linearly shows each slice as a band where fog is thick, such as a valley
//   of ground fog seen from above.)
// - The froxels hold the fog along their columns' center rays. Where the height fog changes fast
//   from one column to the next (a thin layer of ground fog seen at a glance, where the rows' rays
//   meet the layer meters apart), blending them misjudges how much fog this pixel's ray crosses,
//   in bands one row of froxels apart. So the height fog's share of the transmittance is set
//   right analytically: what the blended columns' rays cross is swapped for what this ray
//   crosses.
// - What is blended for the light is the fog's radiance (light per opacity), which changes
//   smoothly from column to column (the sun's glow), not the light itself, which is mostly the
//   foggiest column's.
fn volumetric_fog_at(rel: vec3<f32>, depth: f32) -> vec4<f32> {
    let v = frame.volumetrics;
    let clip = frame.unjittered_view_proj * vec4<f32>(rel, 1.0);
    let uv = clip.xy / max(clip.w, 1e-6) * vec2<f32>(0.5, -0.5) + 0.5;
    let d = clamp(depth, 0.0, v.x);
    let s = min(v.w * log2(1.0 + d * v.y) * v.z, v.w - 1e-3); // slice coordinate, 0..slices
    let k = floor(s);
    // How far into the slice `depth` is, in meters (the slices' depth mapping inverted).
    let d0 = (exp2(k / (v.w * v.z)) - 1.0) / v.y;
    let d1 = (exp2((k + 1.0) / (v.w * v.z)) - 1.0) / v.y;
    let f = saturate((d - d0) / max(d1 - d0, 1e-6));

    let grid = vec2<f32>(textureDimensions(volumetric_fog).xy);
    let g = uv * grid - 0.5;
    let i0 = floor(g);
    let w = g - i0;
    var t_froxels = 0.0; // the columns' transmittance, blended
    var t_columns = 0.0; // the height fog's share of it, analytically
    var light = vec3<f32>(0.0);
    var radiance = vec3<f32>(0.0);
    var radiance_weight = 0.0;
    for (var j = 0u; j < 4u; j++) {
        let o = vec2<f32>(f32(j & 1u), f32(j >> 1u));
        let cell = clamp(i0 + o, vec2<f32>(0.0), grid - 1.0);
        let weight = mix(1.0 - w.x, w.x, o.x) * mix(1.0 - w.y, w.y, o.y);
        let fog = froxel_column_fog(vec2<i32>(cell), i32(k), f);
        let height_fog = froxel_column_height_fog_t((cell + 0.5) / grid, d0, d1, f);
        t_froxels += weight * fog.a;
        t_columns += weight * height_fog;
        light += weight * fog.rgb;
        // Columns with next to no fog have no radiance to speak of (and an imprecise one).
        let opacity = 1.0 - fog.a;
        let r = weight * saturate(opacity * 50.0);
        radiance += r * fog.rgb / max(opacity, 1e-4);
        radiance_weight += r;
    }
    let dist = length(rel);
    let t_ray = exp(-height_fog_optical_depth(rel / max(dist, 1e-6), 0.0, dist * d / max(view_depth(rel), 1e-6)));
    let t = clamp(t_froxels * t_ray / max(t_columns, 1e-6), 0.0, 1.0);
    if (radiance_weight > 1e-3) {
        light = radiance / radiance_weight * (1.0 - t);
    }
    return vec4<f32>(light * froxel_fog_sun_dimming(rel / max(dist, 1e-6), dist * d / max(view_depth(rel), 1e-6)), t);
}

// The froxels light their height fog by the sunlight above it; deep in a fog bank the fog above
// dims the sun (`height_fog_sunlight`). This scales what they scatter toward the camera along
// `dir` up to `len` meters (where they end) by how much that dims the fog's light at the
// stretch's scatter point, as
// the fog beyond them is lit (`height_fog_radiance`): per pixel, so a thin ground layer seen at
// a glance shows no rows of froxels, whose rays cross it meters apart. The sun's share of the
// fog's light is taken shaded by the clouds only.
fn froxel_fog_sun_dimming(dir: vec3<f32>, len: f32) -> f32 {
    if (frame.fog.x <= 0.0) { return 1.0; }
    let tr = exp(-height_fog_optical_depth(dir, 0.0, len));
    if (tr > 0.9999) { return 1.0; }
    let in_fog = height_fog_sunlight_along(dir, 0.0, len, tr);
    if (in_fog.x > 0.9999) { return 1.0; }
    let at = height_fog_scatter_point(dir, 0.0, len, tr);
    let sun = luminance(frame.sun_color.rgb * sun_transmittance(at)) * cloud_shadow(at);
    let direct = sun * henyey_greenstein(dot(dir, frame.sun_dir.xyz), frame.fog_color.w);
    let sky = luminance(fog_sky_light() + frame.ambient.rgb);
    let lit = direct * in_fog.x + sky + sun * in_fog.y * 0.5 * INV_PI;
    return lit / max(direct + sky, 1e-12);
}

// Column `cell` of the volumetric fog up to fraction `f` of slice `k`: in-scattered light and
// transmittance, the fog taken as uniform within the slice.
fn froxel_column_fog(cell: vec2<i32>, k: i32, f: f32) -> vec4<f32> {
    // The integral to the near edge of the slice (clear air at the camera for k = 0) and to its
    // far edge.
    var near = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    if (k >= 1) { near = textureLoad(volumetric_fog, vec3<i32>(cell, k - 1), 0); }
    let far = textureLoad(volumetric_fog, vec3<i32>(cell, k), 0);
    // Transmittance across the whole slice, then up to the depth.
    let slice_t = clamp(far.a / max(near.a, 1e-6), 1e-6, 1.0);
    let t = pow(slice_t, f);
    var share = f; // of the slice's in-scattered light
    if (slice_t < 0.999) { share = (1.0 - t) / (1.0 - slice_t); }
    return vec4<f32>(near.rgb + (far.rgb - near.rgb) * share, near.a * t);
}

// The height fog's transmittance along the center ray of the froxel column at screen `uv`, to
// fraction `f` of the slice from view depth `d0` to `d1`, taken as `froxel_column_fog` takes it.
fn froxel_column_height_fog_t(uv: vec2<f32>, d0: f32, d1: f32, f: f32) -> f32 {
    // The column's ray, per meter of view depth.
    let view = view_ray_at_uv(uv);
    let ray = (frame.inv_view * vec4<f32>(view, 0.0)).xyz;
    let len = length(ray);
    let dir = ray / len;
    let near = exp(-height_fog_optical_depth(dir, 0.0, d0 * len));
    let slice = exp(-height_fog_optical_depth(dir, d0 * len, d1 * len));
    return near * pow(clamp(slice, 1e-6, 1.0), f);
}

// Keeps fog (in-scattered light, transmittance) from hiding more than
// `FogSettings::max_opacity` of what is behind it.
fn limit_fog_opacity(fog: vec4<f32>) -> vec4<f32> {
    let min_t = 1.0 - frame.fog.w;
    if (fog.a >= min_t) { return fog; }
    return vec4<f32>(fog.rgb * (frame.fog.w / max(1.0 - fog.a, 1e-4)), min_t);
}

// Distance (m) of the aerial perspective table's slice boundary `s` (aerial.rs
// `slice_distance`).
fn aerial_slice_distance(s: f32) -> f32 {
    let p = frame.aerial;
    return (exp2(s / (p.w * p.z)) - 1.0) / p.y;
}

// What the aerial perspective table holds between the camera and a point: the height fog
// beyond the volumetric range (light, pre-exposed, and transmittance) and the atmosphere
// (light, pre-exposed and sunlit, and transmittance per channel).
struct AerialPerspective {
    fog: vec4<f32>,
    air_light: vec3<f32>,
    air_t: vec3<f32>,
};

// True when the aerial perspective table covers camera-relative `rel`, `dist` meters away: it
// is on, built this frame (passes drawn before it, and compute passes in the prepass group,
// see the one-texel stand-in and march per pixel instead), the point is within its reach and
// on screen (points behind the camera or well off its edges, which reflections and shadow
// passes can ask about, march per pixel too).
fn aerial_reaches(rel: vec3<f32>, dist: f32) -> bool {
    if (frame.aerial.x <= 0.0 || dist >= frame.aerial.x || textureDimensions(aerial_table).z <= 1u) {
        return false;
    }
    let clip = frame.unjittered_view_proj * vec4<f32>(rel, 1.0);
    if (clip.w <= 0.0) { return false; }
    return all(abs(clip.xy / clip.w) < vec2<f32>(1.1));
}

// The aerial perspective table at camera-relative `rel`, `dist` meters away (within its
// reach): bilinear across the four columns around the pixel, and within the slice the light
// builds up as transmittance falls (as `froxel_column_fog` takes the volumetric fog's slices),
// so the slices don't show as bands.
fn aerial_at(rel: vec3<f32>, dist: f32) -> AerialPerspective {
    let p = frame.aerial;
    let clip = frame.unjittered_view_proj * vec4<f32>(rel, 1.0);
    let uv = clip.xy / max(clip.w, 1e-6) * vec2<f32>(0.5, -0.5) + 0.5;
    let size = vec3<f32>(textureDimensions(aerial_table));
    let columns = size.x / 3.0;
    let s = min(log2(1.0 + dist * p.y) * p.z * p.w, p.w - 1e-3);
    let k = floor(s);
    let d0 = aerial_slice_distance(k);
    let d1 = aerial_slice_distance(k + 1.0);
    let f = saturate((dist - d0) / max(d1 - d0, 1e-6));
    // Columns clamped to their part, so the parts never blend into each other.
    let x = clamp(uv.x * columns, 0.5, columns - 0.5);
    let y = clamp(uv.y, 0.5 / size.y, 1.0 - 0.5 / size.y);
    let z_far = (k + 0.5) / size.z;
    let z_near = (k - 0.5) / size.z;
    let far_fog = textureSampleLevel(aerial_table, linear_clamp, vec3<f32>(x / size.x, y, z_far), 0.0);
    let far_air = textureSampleLevel(aerial_table, linear_clamp, vec3<f32>((x + columns) / size.x, y, z_far), 0.0);
    let far_air_gb = textureSampleLevel(aerial_table, linear_clamp, vec3<f32>((x + 2.0 * columns) / size.x, y, z_far), 0.0);
    // At the camera: clear air.
    var near_fog = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    var near_air = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    var near_air_gb = vec4<f32>(1.0, 1.0, 0.0, 0.0);
    if (k >= 1.0) {
        near_fog = textureSampleLevel(aerial_table, linear_clamp, vec3<f32>(x / size.x, y, z_near), 0.0);
        near_air = textureSampleLevel(aerial_table, linear_clamp, vec3<f32>((x + columns) / size.x, y, z_near), 0.0);
        near_air_gb = textureSampleLevel(aerial_table, linear_clamp, vec3<f32>((x + 2.0 * columns) / size.x, y, z_near), 0.0);
    }
    var out: AerialPerspective;
    let slice_t = clamp(far_fog.a / max(near_fog.a, 1e-6), 1e-6, 1.0);
    let t = pow(slice_t, f);
    var share = f;
    if (slice_t < 0.999) { share = (1.0 - t) / (1.0 - slice_t); }
    out.fog = vec4<f32>(near_fog.rgb + (far_fog.rgb - near_fog.rgb) * share, near_fog.a * t);
    let near_t = max(vec3<f32>(near_air.a, near_air_gb.xy), vec3<f32>(1e-6));
    let far_t = vec3<f32>(far_air.a, far_air_gb.xy);
    out.air_t = near_t * pow(clamp(far_t / near_t, vec3<f32>(1e-6), vec3<f32>(1.0)), vec3<f32>(f));
    out.air_light = mix(near_air.rgb, far_air.rgb, f);
    return out;
}

// Fog and atmospheric haze between the camera and a surface at camera-relative `rel`, in two
// parts: the light they scatter toward the camera (pre-exposed) and the share of the surface's
// own light that gets through, per channel (the air dims blue more than red). What `apply_fog`
// applies; use it directly where the two parts are needed apart (particles and smoke blended
// over the scene: `color * transmittance` for what they let through, `inscatter` once).
struct SurfaceFog {
    inscatter: vec3<f32>,
    transmittance: vec3<f32>,
};

// Within `RenderSettings::volumetric_fog_range` the fog comes from the volumetric fog (height
// fog and fog volumes, with light shafts, sky occlusion and lamps); beyond it the height fog
// continues analytically from the end of the range, so nothing is counted twice, its sunlight
// shaded by the far shadow map's mountains (`height_fog_sun_visibility`). With
// volumetric fog off the analytic height fog starts at the camera. The atmosphere's aerial
// perspective comes on top.
fn surface_fog(rel: vec3<f32>) -> SurfaceFog {
    if (shade_skip(SKIP_SURFACE_FOG)) {
        var none: SurfaceFog;
        none.inscatter = vec3<f32>(0.0);
        none.transmittance = vec3<f32>(1.0);
        return none;
    }
    // Worked out for this pixel already (the screen light pass, where the prepass drew it).
    if (trial_cut(CUT_SCREEN_FOG) && textureDimensions(light_fog).x > 1u) {
        let pixel = vec2<i32>(floor(pixel_of(rel)));
        if (in_prepass(rel, pixel)) {
            var seen: SurfaceFog;
            seen.inscatter = textureLoad(light_fog, pixel, 0).rgb;
            seen.transmittance = textureLoad(light_fog_through, pixel, 0).rgb;
            return seen;
        }
    }
    let dist = length(rel);
    let dir = rel / max(dist, 1e-4);
    // In-scattered light (pre-exposed) and transmittance between the camera and the point.
    var fog = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    var start = 0.0;
    if (frame.volumetrics.x > 0.0) {
        let depth = view_depth(rel);
        let range = frame.volumetrics.x;
        fog = volumetric_fog_at(rel, min(depth, range));
        start = select(dist, dist * range / depth, depth > range);
    }
    if (aerial_reaches(rel, dist)) {
        // The table holds the height fog beyond the volumetric range and the atmosphere.
        let a = aerial_at(rel, dist);
        if (start < dist) {
            fog = vec4<f32>(fog.rgb + a.fog.rgb * fog.a, fog.a * a.fog.a);
        }
        fog = limit_fog_opacity(fog);
        var out: SurfaceFog;
        out.inscatter = fog.rgb;
        out.transmittance = vec3<f32>(fog.a);
        // (From the camera out: the table's air starts clear at the camera.)
        let overcast = smoothstep(0.55, 0.88, frame.weather.z);
        let deck_lit = (1.0 - a.air_t) * (fog_sky_light() + frame.ambient.rgb) * overcast;
        out.inscatter = out.inscatter * a.air_t + a.air_light + pre_expose(deck_lit);
        out.transmittance *= a.air_t;
        return out;
    }
    if (start < dist) {
        let tr = exp(-height_fog_optical_depth(dir, start, dist));
        if (tr < 0.9999) {
            // Haze inside caves and rooms is lit by neither the sky nor the sun (it still hides
            // what's behind it).
            let lit = fog_sky_visibility(rel);
            let sun = height_fog_sun_visibility(dir, start, dist, tr, frame_noise(pixel_of(rel)));
            let at = height_fog_scatter_point(dir, start, dist, tr);
            let in_fog = height_fog_sunlight_along(dir, start, dist, tr);
            let l = pre_expose(height_fog_lit(dir, at, in_fog, lit, sun)) * (1.0 - tr);
            fog = vec4<f32>(fog.rgb + l * fog.a, fog.a * tr);
        }
    }
    fog = limit_fog_opacity(fog);
    var out: SurfaceFog;
    out.inscatter = fog.rgb;
    out.transmittance = vec3<f32>(fog.a);
    // Aerial perspective: the atmosphere between the camera and the surface. Nearer than
    // `AIR_NEAR` it is that far's, thinned in proportion (the air that close is all alike):
    // one short march instead of a full one, and no edge where the full one starts. (Air was
    // left out nearer than 200 m once; in a small planet's thick air the ground within showed
    // as a disc of clearer, more saturated color.)
    if (dist > AIR_NEAR) {
        let a = atmosphere(vec3(0.0), dir, dist, 8);
        // Under an overcast sky the air is lit by the cloud deck's grey light and the ground
        // below it, not by the sun the clouds dim: it scatters that light back in as much as
        // it takes out, so distant hills fade toward grey instead of losing only their blue
        // and turning tan. Clear and broken skies keep the sunlit air alone (its look-up
        // tables already hold the sky's light).
        let overcast = smoothstep(0.55, 0.88, frame.weather.z);
        let deck_lit = (1.0 - a.transmittance) * (fog_sky_light() + frame.ambient.rgb) * overcast;
        out.inscatter = out.inscatter * a.transmittance + pre_expose(a.radiance * frame.sun_color.rgb + deck_lit);
        out.transmittance *= a.transmittance;
    } else if (dist > 0.0) {
        let a = atmosphere(vec3(0.0), dir, AIR_NEAR, 2);
        let k = dist / AIR_NEAR;
        let t = pow(max(a.transmittance, vec3<f32>(1e-6)), vec3<f32>(k));
        // The light builds up as the transmittance falls.
        let lost = max(vec3<f32>(1.0) - a.transmittance, vec3<f32>(1e-6));
        let share = select(vec3<f32>(k), (vec3<f32>(1.0) - t) / lost, lost > vec3<f32>(1e-4));
        let overcast = smoothstep(0.55, 0.88, frame.weather.z);
        let deck_lit = (1.0 - t) * (fog_sky_light() + frame.ambient.rgb) * overcast;
        out.inscatter = out.inscatter * t + pre_expose(a.radiance * share * frame.sun_color.rgb + deck_lit);
        out.transmittance *= t;
    }
    return out;
}

// Within this distance of the camera, meters, `surface_fog` takes the air's haze from one
// short march to this distance, thinned in proportion.
const AIR_NEAR: f32 = 200.0;

// Applies fog and atmospheric haze (`surface_fog`) to pre-exposed color seen at camera-relative
// `rel`.
fn apply_fog(color: vec3<f32>, rel: vec3<f32>) -> vec3<f32> {
    let f = surface_fog(rel);
    return color * f.transmittance + f.inscatter;
}

// Volumetric fog in front of the sky (up to the volumetric range) for pre-exposed sky color
// seen along `dir`: the near part of `apply_full_sky_fog`. Geometry uses `apply_fog`.
fn apply_sky_fog(color: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    if (frame.volumetrics.x <= 0.0) { return color; }
    let fog = limit_fog_opacity(volumetric_fog_at(dir, frame.volumetrics.x));
    return color * fog.a + fog.rgb;
}

// All the fog in front of the sky along `dir`, for pre-exposed sky color: the volumetric fog up
// to its range and the height fog beyond it out to the planet's surface (or 100 km), taken as
// `surface_fog` takes them for geometry. So a fogged hillside fades into a fogged sky instead
// of ending in a hard bright edge, and the default haze thickens toward the horizon the way it
// does over distant ground. The sky pass calls this; `pixel` (the pixel's center) jitters the
// samples of the haze's mountain shadows.
fn apply_full_sky_fog(color: vec3<f32>, dir: vec3<f32>, pixel: vec2<f32>) -> vec3<f32> {
    // Below the horizon the ray ends on the planet.
    var end = 100000.0;
    if (frame.planet.w > 0.0) {
        let ground = ray_shell_mu(frame.camera_world.w, dot(dir, normalize(-frame.planet.xyz)), 0.0);
        if (ground.x > 0.0) { end = min(end, ground.x); }
    }
    var fog = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    var start = 0.0;
    if (frame.volumetrics.x > 0.0) {
        // The range is a view depth: toward the screen's edges it ends further along the ray.
        let depth = max(view_depth(dir), 1e-3);
        fog = volumetric_fog_at(dir, min(frame.volumetrics.x, end * depth));
        start = frame.volumetrics.x / depth;
    }
    // Near the horizon the haze to the sky thickens too fast between the table's rows (a
    // degree apart), so a band two degrees each side of it marches per pixel.
    let elevation = abs(dot(dir, fog_up(vec3<f32>(0.0))));
    if (elevation > 0.035 && aerial_reaches(dir * end, end)) {
        // The aerial perspective table holds the height fog beyond the volumetric range, so
        // the sky's haze is the one the hills in front of it fade into.
        if (frame.fog.x > 0.0 && start < end) {
            let a = aerial_at(dir * end, end);
            fog = vec4<f32>(fog.rgb + a.fog.rgb * fog.a, fog.a * a.fog.a);
        }
    } else if (frame.fog.x > 0.0 && start < end) {
        let tr = exp(-height_fog_optical_depth(dir, start, end));
        if (tr < 0.9999) {
            let sun = height_fog_sun_visibility(dir, start, end, tr, frame_noise(pixel));
            let at = height_fog_scatter_point(dir, start, end, tr);
            let in_fog = height_fog_sunlight_along(dir, start, end, tr);
            let l = pre_expose(height_fog_lit(dir, at, in_fog, 1.0, sun)) * (1.0 - tr);
            fog = vec4<f32>(fog.rgb + l * fog.a, fog.a * tr);
        }
    }
    fog = limit_fog_opacity(fog);
    return color * fog.a + fog.rgb;
}
