// Standard PBR mesh feature. Requires lib_types + lib_frame.

struct Material {
    base_color: vec4<f32>,
    emissive: vec4<f32>,
    params: vec4<f32>,   // metallic, roughness, reflectance, alpha cutoff
    params2: vec4<f32>,  // subsurface, wind sway, normal scale, occlusion strength
    uv: vec4<f32>,       // uv scale xy, detail strength, detail scale (m)
    mapping: vec4<f32>,  // tiles per meter (1 / texture scale), parallax depth (m), triplanar sharpness, unused
    flags: vec4<u32>,    // x: bits 0-3 alpha mode, 4 unlit, 5 double sided, 6 receives wetness,
                         //    7-12 texture present (base color, normal, metallic/roughness, emissive,
                         //    occlusion, height), 13 detail anchored to the world,
                         //    14-15 mapping (0 UV, 1 triplanar, 2 triplanar in world space),
                         //    16 parallax self-shadowing, 17 anti-tiling, 18 anti-tiling rotates;
                         // y: virtual texture ids of slots 0-3 (8 bits each, 0 = an ordinary texture),
                         // z: of slots 4-5
};

const TEX_BASE_COLOR: u32 = 128u;
const TEX_NORMAL: u32 = 256u;
const TEX_METALLIC_ROUGHNESS: u32 = 512u;
const TEX_EMISSIVE: u32 = 1024u;
const TEX_OCCLUSION: u32 = 2048u;
const TEX_HEIGHT: u32 = 4096u;
const TEX_ANY: u32 = 8064u;
const DETAIL_IN_WORLD: u32 = 8192u;
const MAPPING_SHIFT: u32 = 14u;
const PARALLAX_SHADOWS: u32 = 65536u;
const ANTI_TILING: u32 = 131072u;
const ANTI_TILING_ROTATE: u32 = 262144u;
// Whether the pipeline hex-tiles anti-tiled materials (`ShaderFeatures`): off until a scene has
// one.
override ANTI_TILING_ENABLED: bool = true;
// Whether the scene pass alpha-tests masked materials. Off in the opaque pipelines: the depth
// prepass did the test, and the scene pass draws only where its depth equals the prepass's, so
// without a discard the GPU rejects hidden fragments before shading them (early depth test).
override SCENE_ALPHA_TEST: bool = true;
const SLOT_BASE_COLOR: u32 = 0u;
const SLOT_NORMAL: u32 = 1u;
const SLOT_METALLIC_ROUGHNESS: u32 = 2u;
const SLOT_EMISSIVE: u32 = 3u;
const SLOT_OCCLUSION: u32 = 4u;
const SLOT_HEIGHT: u32 = 5u;

@group(1) @binding(0) var<storage, read> materials: array<Material>;

// Per-material textures. Untextured materials bind 1x1 defaults; the TEX_* flags say which
// slots hold real images (or generated preset maps).
@group(2) @binding(0) var base_color_texture: texture_2d<f32>;
@group(2) @binding(1) var normal_texture: texture_2d<f32>;
@group(2) @binding(2) var metallic_roughness_texture: texture_2d<f32>;
@group(2) @binding(3) var emissive_texture: texture_2d<f32>;
@group(2) @binding(4) var occlusion_texture: texture_2d<f32>;
@group(2) @binding(5) var height_texture: texture_2d<f32>;
@group(2) @binding(6) var material_sampler: sampler;

struct VertexIn {
    @location(0) position: vec3<f32>,
    // w: the 2048s of a bone plant's color alpha (`plant_packed`, lib_wind.wgsl).
    @location(1) normal: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    // Instance: model matrix rows (camera-relative), normal matrix columns, extra data.
    @location(4) m0: vec4<f32>,
    @location(5) m1: vec4<f32>,
    @location(6) m2: vec4<f32>,
    @location(7) n0: vec4<f32>,
    @location(8) n1: vec4<f32>,
    @location(9) n2: vec4<f32>,
    @location(10) extra: vec4<u32>,  // material index, flags, mesh min y (f32 bits), mesh height (f32 bits)
    // Last frame's model matrix rows, relative to last frame's camera (motion vectors).
    @location(11) p0: vec4<f32>,
    @location(12) p1: vec4<f32>,
    @location(13) p2: vec4<f32>,
};

// `@invariant` keeps the prepass and the main pass depths bit-identical.
struct VertexOut {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) @interpolate(flat) material: u32,
    @location(5) local: vec3<f32>,
    // Object-space normal (for object-space triplanar weights) and the object's axes in the
    // world (unit length) that turn its projections into world directions.
    @location(6) object_normal: vec3<f32>,
    @location(7) @interpolate(flat) axis_x: vec3<f32>,
    @location(8) @interpolate(flat) axis_y: vec3<f32>,
    @location(9) @interpolate(flat) axis_z: vec3<f32>,
    // Its dither (`n0.w`, `dither_keeps` in lib_frame.wgsl; 0: drawn whole).
    @location(10) @interpolate(flat) dither: f32,
    // Snow a bone plant holds here (`vertex_snow`; 0 for other meshes).
    @location(11) snow: f32,
};

// Wind sway of a vertex (meters, camera-relative): the material's `wind_sway` times the vertex
// color's alpha, its wind weight (0 = still, such as a trunk's base; 1 = full sway, the default
// of meshes without vertex colors), growing with height in the mesh. Benders push the same
// vertices aside by that weight.
fn vertex_wind(in: VertexIn, rel: vec3<f32>) -> vec3<f32> {
    let sway = materials[in.extra.x].params2.y * saturate(in.color.a);
    if (sway <= 0.0) { return vec3<f32>(0.0); }
    let h01 = vertex_height01(in);
    // Pushed aside by the benders (characters, vehicles) near the camera, as grass is.
    return wind_offset(rel, h01, sway) + bender_offset(rel, h01, in.color.a);
}

// `vertex_wind` last frame for motion vectors: the wind at `prev_rel` (last frame's
// camera-relative position of the unswayed vertex) with last frame's wind and fronts; the
// benders' push as this frame's (at `rel`).
fn vertex_wind_prev(in: VertexIn, rel: vec3<f32>, prev_rel: vec3<f32>) -> vec3<f32> {
    let sway = materials[in.extra.x].params2.y * saturate(in.color.a);
    if (sway <= 0.0) { return vec3<f32>(0.0); }
    let h01 = vertex_height01(in);
    return wind_offset_prev(prev_rel, h01, sway) + bender_offset(rel, h01, in.color.a);
}

// How far up its mesh a vertex is (0 at the bottom, 1 at the top).
fn vertex_height01(in: VertexIn) -> f32 {
    return saturate((in.position.y - bitcast<f32>(in.extra.z)) / max(bitcast<f32>(in.extra.w), 1e-3));
}

// The model's scale along each object axis.
fn vertex_scale(in: VertexIn) -> vec3<f32> {
    return vec3<f32>(
        length(vec3<f32>(in.m0.x, in.m1.x, in.m2.x)),
        length(vec3<f32>(in.m0.y, in.m1.y, in.m2.y)),
        length(vec3<f32>(in.m0.z, in.m1.z, in.m2.z)),
    );
}

// Object-space position in meters (the model's scale applied, not its rotation or offset), so
// surface detail and triplanar textures stick to moving objects at a consistent size.
fn vertex_local(in: VertexIn) -> vec3<f32> {
    return in.position * vertex_scale(in);
}

// Normal of the scaled object-space surface (`vertex_local`).
fn vertex_object_normal(in: VertexIn) -> vec3<f32> {
    return normalize(in.normal.xyz / max(vertex_scale(in), vec3<f32>(1e-6)));
}

// World direction of an object axis (column `i` of the model matrix, normalized).
fn vertex_axis(in: VertexIn, i: u32) -> vec3<f32> {
    let c = vec3<f32>(in.m0[i], in.m1[i], in.m2[i]);
    return c / max(length(c), 1e-12);
}

// The vertex color the surface sees. On swaying materials the alpha is the wind weight
// (`vertex_wind`), not opacity.
fn vertex_surface_color(in: VertexIn) -> vec4<f32> {
    let swaying = materials[in.extra.x].params2.y > 0.0;
    return select(in.color, vec4<f32>(in.color.rgb, 1.0), swaying);
}

fn vertex_rel(in: VertexIn) -> vec3<f32> {
    return vertex_placed(in).rel;
}

// Where a vertex is drawn (camera-relative), its world normal, its surface color, and the
// benders' push in it.
struct Placed {
    rel: vec3<f32>,
    normal: vec3<f32>,
    color: vec4<f32>,
    bend: vec3<f32>,
};

// A bone plant's vertex (`plant_wind`, lib_wind.wgsl) in this frame's air or last frame's, at
// its unmoved camera-relative position `base` (last frame's for `prev`).
fn vertex_plant(in: VertexIn, entry: u32, base: vec3<f32>, prev: bool) -> Winded {
    var air = PlantAir(frame.plant_wind, frame.gusts, vec2<f32>(in.m0.w, in.m2.w) + frame.gust_offset.xy,
        base.xz + frame.gust_offset.xy, false, 3u, 1.0);
    if (prev) {
        air = PlantAir(frame.plant_wind_prev, frame.gusts_prev, vec2<f32>(in.p0.w, in.p2.w) + frame.gust_offset.zw,
            base.xz + frame.gust_offset.zw, true, 3u, 1.0);
    }
    let dir = plant_wind_dir(in.n0.xyz, in.n1.xyz, in.n2.xyz, air.wind);
    return plant_wind(in.position, in.normal.xyz, plant_packed(in.normal.w, in.color.a), entry, dir, air);
}

// A `MeshInstances` row's tint (`InstanceRow::packed_tint`, in the normal matrix's second
// spare lane): 0 for none, else `1 + r + 256 g + 65536 b` in 128ths.
fn instance_tint(in: VertexIn) -> vec3<f32> {
    if (in.n1.w < 0.5) {
        return vec3<f32>(1.0);
    }
    let v = u32(in.n1.w - 0.5);
    return vec3<f32>(f32(v & 255u), f32((v >> 8u) & 255u), f32(v >> 16u)) / 127.5;
}

// This frame's `Placed` of a vertex: bone plants on their bones, other meshes with the legacy
// sway (`vertex_wind`).
fn vertex_placed(in: VertexIn) -> Placed {
    let p = vec4<f32>(in.position, 1.0);
    let base = vec3<f32>(dot(in.m0, p), dot(in.m1, p), dot(in.m2, p));
    let normals = mat3x3<f32>(in.n0.xyz, in.n1.xyz, in.n2.xyz);
    let entry = plant_wind_entry(in.extra.y);
    if (entry != 0u) {
        let w = vertex_plant(in, entry, base, false);
        let q = vec4<f32>(w.pos, 1.0);
        let rel = vec3<f32>(dot(in.m0, q), dot(in.m1, q), dot(in.m2, q));
        let bend = bender_offset(rel, vertex_height01(in), w.tip);
        let gain = plant_underside_gain(entry, w.underside);
        return Placed(rel + bend, normalize(normals * w.normal),
            vec4<f32>(in.color.rgb * gain * instance_tint(in), 1.0), bend);
    }
    let color = vertex_surface_color(in);
    return Placed(base + vertex_wind(in, base), normalize(normals * in.normal.xyz),
        vec4<f32>(color.rgb * instance_tint(in), color.a), vec3<f32>(0.0));
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    return standard_vertex(in);
}

// The scene pass's vertex math, shared with the virtual geometry path (cluster.wgsl).
fn standard_vertex(in: VertexIn) -> VertexOut {
    let placed = vertex_placed(in);
    let rel = placed.rel;
    var out: VertexOut;
    out.rel = rel;
    out.normal = placed.normal;
    out.uv = in.uv;
    out.color = placed.color;
    out.material = in.extra.x;
    out.local = vertex_local(in);
    out.object_normal = vertex_object_normal(in);
    out.axis_x = vertex_axis(in, 0u);
    out.axis_y = vertex_axis(in, 1u);
    out.axis_z = vertex_axis(in, 2u);
    out.dither = in.n0.w;
    out.snow = vertex_snow(in, rel);
    out.clip = frame.view_proj * vec4<f32>(rel, 1.0);
    return out;
}

// Share of the ground's snow a bone plant holds on its crown: its species' `snow_hold` (spruce
// 1, bare birch 0.3). 0 for meshes without wind bones.
fn vertex_snow(in: VertexIn, rel: vec3<f32>) -> f32 {
    let entry = plant_wind_entry(in.extra.y);
    if (entry == 0u) { return 0.0; }
    return plant_snow_hold(entry);
}

// ---------------------------------------------------------------- surface detail
// `StandardMaterial::detail`: value-noise fbm in object (or world) space that bumps the normal
// and mottles color and roughness. Octaves finer than a few pixels fade out, so distant
// surfaces stay calm instead of sparkling.

// Detail position: object space, or world space (wrapping every 4096 m) for terrain.
fn detail_pos(mat: Material, local: vec3<f32>, rel: vec3<f32>) -> vec3<f32> {
    if ((mat.flags.x & DETAIL_IN_WORLD) != 0u) { return tiling_pos(rel); }
    return local;
}

// A rotation (Quilez's octave rotation for fbm).
const DETAIL_TURN: mat3x3<f32> = mat3x3<f32>(
    vec3<f32>(0.00, 0.80, 0.60),
    vec3<f32>(-0.80, 0.36, -0.48),
    vec3<f32>(-0.60, -0.48, 0.64),
);

// Bump height in [-1, 1] at `p` (meters) for bumps `scale` meters across; `footprint` is the
// size of a pixel there (meters).
fn detail_height(p: vec3<f32>, scale: f32, footprint: f32) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var wavelength = scale;
    var q = p / scale;
    for (var i = 0; i < 5; i++) {
        let fade = saturate(wavelength / (4.0 * footprint) - 0.5);
        if (fade <= 0.0) { break; }
        sum += amp * fade * (value_noise3(q) * 2.0 - 1.0);
        // Turn every octave so the noise lattices don't line up into streaks.
        q = DETAIL_TURN * q * 2.03 + vec3<f32>(17.1, 9.2, 3.7);
        amp *= 0.5;
        wavelength *= 0.4926;
    }
    return sum * 1.2;
}

// Normal bumped by a height field from its differences one pixel right (`dh1`) and down
// (`dh2`), in meters (Mikkelsen 2010, "Bump Mapping Unparametrized Surfaces on the GPU").
fn bump_normal(n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, dh1: f32, dh2: f32) -> vec3<f32> {
    let r1 = cross(dp2, n);
    let r2 = cross(n, dp1);
    let det = dot(dp1, r1);
    if (abs(det) < 1e-20) { return n; }
    let grad = sign(det) * (dh1 * r1 + dh2 * r2);
    let b = abs(det) * n - grad;
    let len = length(b);
    return select(n, b / len, len > 1e-20);
}

struct Detail {
    normal: vec3<f32>,
    height: f32,  // [-1, 1] at this pixel (0 without detail)
};

// Apply the material's surface detail to normal `n`. `dp1`/`dp2` are the screen derivatives
// of the camera-relative position, `dq1`/`dq2` those of the detail position.
fn surface_detail(mat: Material, n: vec3<f32>, p: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, dq1: vec3<f32>, dq2: vec3<f32>) -> Detail {
    var d: Detail;
    d.normal = n;
    d.height = 0.0;
    let strength = mat.uv.z;
    if (strength <= 0.0) { return d; }
    let scale = mat.uv.w;
    let footprint = max(max(length(dq1), length(dq2)), 1e-5);
    let h0 = detail_height(p, scale, footprint);
    let h1 = detail_height(p + dq1, scale, footprint);
    let h2 = detail_height(p + dq2, scale, footprint);
    let amplitude = 0.06 * scale * strength;
    d.normal = bump_normal(n, dp1, dp2, (h1 - h0) * amplitude, (h2 - h0) * amplitude);
    d.height = h0;
    return d;
}

// Mottled color: broad light/dark patches plus a faint warm/cool shift, and darker hollows.
fn detail_albedo(mat: Material, albedo: vec3<f32>, p: vec3<f32>, height: f32) -> vec3<f32> {
    let strength = mat.uv.z;
    if (strength <= 0.0) { return albedo; }
    let q = p / (8.0 * mat.uv.w);
    let patches = fbm3(q + vec3<f32>(5.2, 1.3, 7.7), 3) * 2.0 - 1.0;
    let hue = (value_noise3(q * 0.7 + vec3<f32>(11.0, 3.0, 5.0)) * 2.0 - 1.0) * 0.08 * strength;
    let light = 1.0 + strength * (0.35 * patches + 0.2 * height);
    return albedo * max(light, 0.0) * vec3<f32>(1.0 + hue, 1.0, 1.0 - hue);
}

// Normal mapping without precomputed tangents (Schüler, "Normal Mapping Without Precomputed
// Tangents", ShaderX5 / 2013): build the cotangent frame (the surface gradients of u and v)
// from screen-space derivatives of the position and the texture coordinates.
//
// `n` is the interpolated front-face unit normal, `tn` the tangent-space normal (+Y = green
// up, glTF/OpenGL convention). Two sign details:
// - WebGPU window y points down, the opposite of the GL setting the formula was written for;
//   multiplying by the sign of n·(dp1 × dp2) makes the frame independent of that.
// - glTF UVs start at the top-left, so its bitangent points toward decreasing v (-∇v).
fn perturb_normal(n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, duv1: vec2<f32>, duv2: vec2<f32>, tn: vec3<f32>) -> vec3<f32> {
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    let orientation = select(-1.0, 1.0, dot(n, cross(dp1, dp2)) >= 0.0);
    let t = (dp2perp * duv1.x + dp1perp * duv2.x) * orientation;
    let b = (dp2perp * duv1.y + dp1perp * duv2.y) * orientation;
    let len2 = max(dot(t, t), dot(b, b));
    if (len2 <= 1e-24) {
        return n;  // degenerate UVs (all equal): keep the interpolated normal
    }
    let inv = inverseSqrt(len2);
    let perturbed = t * (tn.x * inv) - b * (tn.y * inv) + n * tn.z;
    let len = length(perturbed);
    return select(n, perturbed / len, len > 1e-6);
}

// ---------------------------------------------------------------- texture projections
// A way of reading the material's textures at this pixel: the mesh UVs, or one of the three
// triplanar projections. `uv` is in texture tiles, `d1`/`d2` its screen derivatives (the
// sampling footprint), `grad_u`/`grad_v` the world-space gradients of u and v along the
// surface (tiles per meter; parallax steps through them), `t`/`b` the world directions in
// which the texture's +x and +y (image up) point (normal maps), `weight` the blend weight.
struct Projection {
    uv: vec2<f32>,
    d1: vec2<f32>,
    d2: vec2<f32>,
    grad_u: vec3<f32>,
    grad_v: vec3<f32>,
    t: vec3<f32>,
    b: vec3<f32>,
    weight: f32,
};

// What one projection reads, after parallax.
struct ProjectionSample {
    base: vec4<f32>,
    tangent_normal: vec3<f32>, // as filtered (shorter than 1 where the texels disagree)
    metallic_roughness: vec4<f32>,
    emissive: vec3<f32>,
    occlusion: f32,
    sun: f32,                  // parallax self-shadowing (1 = lit)
    height: f32,               // height map at the parallax hit (0..1)
};

// The world-space surface gradients of a UV set (see `perturb_normal`): `grad_u` and `grad_v`
// such that moving `dp` along the surface changes the UV by (grad_u·dp, grad_v·dp).
fn uv_gradients(n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, duv1: vec2<f32>, duv2: vec2<f32>) -> mat2x3<f32> {
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    let det = dot(dp1, dp2perp);
    if (abs(det) < 1e-24) { return mat2x3<f32>(vec3<f32>(0.0), vec3<f32>(0.0)); }
    return mat2x3<f32>(
        (dp2perp * duv1.x + dp1perp * duv2.x) / det,
        (dp2perp * duv1.y + dp1perp * duv2.y) / det,
    );
}

// Triplanar projection `k` (0 = along x, 1 = y, 2 = z) of the projection-space point `q`
// (tiles) with screen derivatives `q1`/`q2`. `s` is the side of the axis the surface faces:
// the image's u axis flips with it so no side shows the texture mirrored. `axes` turns the
// projection space into world directions; `tiles_per_m` converts its gradients to world.
fn triplanar_projection(k: u32, s: f32, q: vec3<f32>, q1: vec3<f32>, q2: vec3<f32>, axes: mat3x3<f32>, tiles_per_m: f32, weight: f32) -> Projection {
    var t: vec3<f32>;
    var b: vec3<f32>;
    if (k == 0u) {
        t = vec3<f32>(0.0, 0.0, -s);
        b = vec3<f32>(0.0, 1.0, 0.0);
    } else if (k == 1u) {
        t = vec3<f32>(s, 0.0, 0.0);
        b = vec3<f32>(0.0, 0.0, -1.0);
    } else {
        t = vec3<f32>(s, 0.0, 0.0);
        b = vec3<f32>(0.0, 1.0, 0.0);
    }
    var p: Projection;
    p.uv = vec2<f32>(dot(q, t), -dot(q, b));
    p.d1 = vec2<f32>(dot(q1, t), -dot(q1, b));
    p.d2 = vec2<f32>(dot(q2, t), -dot(q2, b));
    p.t = axes * t;
    p.b = axes * b;
    p.grad_u = p.t * tiles_per_m;
    p.grad_v = -p.b * tiles_per_m;
    p.weight = weight;
    return p;
}

// ---------------------------------------------------------------- reading a texture slot
// A slot holds an ordinary texture, or a streamed virtual texture (virtual_texture.wgsl) when
// the material's flags name one for it.

fn slot_virtual(mat: Material, slot: u32) -> u32 {
    let word = select(mat.flags.y, mat.flags.z, slot >= 4u);
    return (word >> ((slot & 3u) * 8u)) & 255u;
}

// The frame's texture mip bias (`frame.sky.w`, log2 levels: `frame::texture_mip_bias`):
// gradients scaled by 2^bias pick a level `bias` finer (or coarser), so under temporal
// anti-aliasing, whose jittered frames resolve detail finer than one frame's pixel, textures
// read a little sharper instead of a level blurrier than the output can show.
fn slot_sample(mat: Material, slot: u32, uv: vec2<f32>, d1_in: vec2<f32>, d2_in: vec2<f32>) -> vec4<f32> {
    let bias = exp2(frame.sky.w);
    let d1 = d1_in * bias;
    let d2 = d2_in * bias;
    if (VT_ENABLED) {
        let vt = slot_virtual(mat, slot);
        if (vt != 0u) {
            return vt_sample(vt, uv, d1, d2);
        }
    }
    switch slot {
        case 0u: { return textureSampleGrad(base_color_texture, material_sampler, uv, d1, d2); }
        case 1u: { return textureSampleGrad(normal_texture, material_sampler, uv, d1, d2); }
        case 2u: { return textureSampleGrad(metallic_roughness_texture, material_sampler, uv, d1, d2); }
        case 3u: { return textureSampleGrad(emissive_texture, material_sampler, uv, d1, d2); }
        case 4u: { return textureSampleGrad(occlusion_texture, material_sampler, uv, d1, d2); }
        default: { return textureSampleGrad(height_texture, material_sampler, uv, d1, d2); }
    }
}

// The slot's mean color (its coarsest level).
fn slot_mean(mat: Material, slot: u32) -> vec4<f32> {
    if (VT_ENABLED) {
        let vt = slot_virtual(mat, slot);
        if (vt != 0u) {
            return vt_mean(vt);
        }
    }
    if (slot == 0u) {
        return textureSampleLevel(base_color_texture, material_sampler, vec2<f32>(0.5), 16.0);
    }
    return vec4<f32>(0.5);
}

// ---------------------------------------------------------------- anti-tiling
// Hex-tiling (Mikkelsen 2022, "Practical Real-Time Hex-Tiling"): the texture is laid on a grid
// of hexagons, each showing it at a random offset (and, for textures without a direction, a
// random rotation), blended across the triangles between hexagon centers with weights that
// favor the brighter texel, so the blend follows the texture's own features instead of
// smearing. Color keeps its contrast in the blends by a variance-preserving blend around the
// texture's mean (Heitz and Neyret 2018; Burley 2019), so the repetition of a tiled texture
// disappears without the image getting flat.

struct AntiTiles {
    uv0: vec2<f32>,
    uv1: vec2<f32>,
    uv2: vec2<f32>,
    rot0: vec2<f32>,  // cos, sin of each hexagon's rotation
    rot1: vec2<f32>,
    rot2: vec2<f32>,
    w: vec3<f32>,     // barycentric weights (sharpened later)
    count: u32,       // 1: plain tiling (uv0 only), 3: hex-tiled
    sharp: f32,       // weight exponent and luminance preference: see `anti_tiles`
    contrast: f32,
};

const HEX_SHARPNESS: f32 = 7.0;
const HEX_CONTRAST: f32 = 0.6;
// Triangle grid cells per texture repeat: hexagons about two thirds of the texture across, big
// enough to keep its larger features whole.
const HEX_GRID: f32 = 1.7320508;

// Two numbers in [0, 1) from a hexagon's integer cell coordinates: an integer hash, so it is
// the same on every GPU and on the CPU (`material::hex_hash`, which displacement uses).
fn hex_hash(p: vec2<f32>) -> vec2<f32> {
    var v = bitcast<vec2<u32>>(vec2<i32>(p));
    v = v * 1664525u + 1013904223u;
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v = v ^ (v >> vec2<u32>(16u));
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v = v ^ (v >> vec2<u32>(16u));
    return vec2<f32>(v >> vec2<u32>(8u)) * (1.0 / 16777216.0);
}

fn hex_rotation(v: vec2<f32>, rotate: bool) -> vec2<f32> {
    if (!rotate) { return vec2<f32>(1.0, 0.0); }
    let a = (hex_hash(v + vec2<f32>(17.0, 3.0)).x * 2.0 - 1.0) * 3.14159265;
    return vec2<f32>(cos(a), sin(a));
}

fn hex_rotate(r: vec2<f32>, d: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(r.x * d.x - r.y * d.y, r.y * d.x + r.x * d.y);
}

fn hex_tile_uv(uv: vec2<f32>, v: vec2<f32>, r: vec2<f32>) -> vec2<f32> {
    // The hexagon's center in texture coordinates; rotate around it, then shift.
    let center = vec2<f32>(v.x + 0.5 * v.y, v.y / 1.15470054) / HEX_GRID;
    return hex_rotate(r, uv - center) + center + hex_hash(v);
}

// The three hexagons around `uv`; `d1`, `d2` its screen derivatives.
fn anti_tiles(mat: Material, uv: vec2<f32>, d1: vec2<f32>, d2: vec2<f32>) -> AntiTiles {
    var t: AntiTiles;
    t.uv0 = uv;
    t.rot0 = vec2<f32>(1.0, 0.0);
    t.w = vec3<f32>(1.0, 0.0, 0.0);
    t.count = 1u;
    t.sharp = HEX_SHARPNESS;
    t.contrast = HEX_CONTRAST;
    if (!ANTI_TILING_ENABLED || (mat.flags.x & ANTI_TILING) == 0u) {
        return t;
    }
    // Sharp, feature-following transitions while hexagons are big on screen; softer ones as
    // they shrink to a few dozen pixels, where crisp edges between differently lit hexagons
    // would read as a honeycomb.
    let hex_px = 1.0 / (HEX_GRID * max(max(length(d1), length(d2)), 1e-8));
    let near = smoothstep(16.0, 96.0, hex_px);
    t.sharp = mix(2.0, HEX_SHARPNESS, near);
    t.contrast = HEX_CONTRAST * near;
    let rotate = (mat.flags.x & ANTI_TILING_ROTATE) != 0u;
    // Triangle grid: which three hexagon centers surround the point, and its barycentrics.
    let s = uv * HEX_GRID;
    let skew = vec2<f32>(s.x - 0.57735027 * s.y, 1.15470054 * s.y);
    let cell = floor(skew);
    let f = fract(skew);
    let z = 1.0 - f.x - f.y;
    let flip = select(0.0, 1.0, z < 0.0);
    let sgn = 2.0 * flip - 1.0;
    t.w = vec3<f32>(-z * sgn, flip - f.y * sgn, flip - f.x * sgn);
    let v0 = cell + vec2<f32>(flip, flip);
    let v1 = cell + vec2<f32>(flip, 1.0 - flip);
    let v2 = cell + vec2<f32>(1.0 - flip, flip);
    t.rot0 = hex_rotation(v0, rotate);
    t.rot1 = hex_rotation(v1, rotate);
    t.rot2 = hex_rotation(v2, rotate);
    t.uv0 = hex_tile_uv(uv, v0, t.rot0);
    t.uv1 = hex_tile_uv(uv, v1, t.rot1);
    t.uv2 = hex_tile_uv(uv, v2, t.rot2);
    t.count = 3u;
    return t;
}

fn anti_tile_uv(t: AntiTiles, i: u32) -> vec2<f32> {
    if (i == 1u) { return t.uv1; }
    if (i == 2u) { return t.uv2; }
    return t.uv0;
}

fn anti_tile_rot(t: AntiTiles, i: u32) -> vec2<f32> {
    if (i == 1u) { return t.rot1; }
    if (i == 2u) { return t.rot2; }
    return t.rot0;
}

// Sharpened blend weights; `lum` the luminance of the three base color samples (1 = ignore).
fn anti_tile_weights(t: AntiTiles, lum: vec3<f32>) -> vec3<f32> {
    if (t.count == 1u) { return vec3<f32>(1.0, 0.0, 0.0); }
    let w = mix(vec3<f32>(1.0), lum, t.contrast) * pow(max(t.w, vec3<f32>(0.0)), vec3<f32>(t.sharp));
    return w / max(w.x + w.y + w.z, 1e-6);
}

// A slot read through the tiling, blended with `w`.
fn tiled_sample(mat: Material, slot: u32, t: AntiTiles, w: vec3<f32>, d1: vec2<f32>, d2: vec2<f32>) -> vec4<f32> {
    var sum = vec4<f32>(0.0);
    for (var i = 0u; i < t.count; i++) {
        if (w[i] <= 0.0) { continue; }
        let r = anti_tile_rot(t, i);
        sum += w[i] * slot_sample(mat, slot, anti_tile_uv(t, i), hex_rotate(r, d1), hex_rotate(r, d2));
    }
    return sum;
}

// The base color through the tiling, and the weights the other slots blend with.
struct TiledBase {
    color: vec4<f32>,
    w: vec3<f32>,
};

fn tiled_base(mat: Material, t: AntiTiles, d1: vec2<f32>, d2: vec2<f32>) -> TiledBase {
    var out: TiledBase;
    if (t.count == 1u) {
        out.color = slot_sample(mat, SLOT_BASE_COLOR, t.uv0, d1, d2);
        out.w = vec3<f32>(1.0, 0.0, 0.0);
        return out;
    }
    // Each hexagon shows another part of the texture; a scan's slow variation (a grassier
    // corner, a darker patch) would then show as light and dark hexagons. Only the detail is
    // hex-tiled: each sample's own low-pass (the texture blurred to a quarter of its size) is
    // swapped for the texture's mean color.
    let mean = slot_mean(mat, SLOT_BASE_COLOR);
    let q = vec2<f32>(0.25, 0.0);
    let mean_rgb = vec4<f32>(mean.rgb, 0.0);
    let c0 = slot_sample(mat, SLOT_BASE_COLOR, t.uv0, hex_rotate(t.rot0, d1), hex_rotate(t.rot0, d2))
        - vec4<f32>(slot_sample(mat, SLOT_BASE_COLOR, t.uv0, q, q.yx).rgb, 0.0) + mean_rgb;
    let c1 = slot_sample(mat, SLOT_BASE_COLOR, t.uv1, hex_rotate(t.rot1, d1), hex_rotate(t.rot1, d2))
        - vec4<f32>(slot_sample(mat, SLOT_BASE_COLOR, t.uv1, q, q.yx).rgb, 0.0) + mean_rgb;
    let c2 = slot_sample(mat, SLOT_BASE_COLOR, t.uv2, hex_rotate(t.rot2, d1), hex_rotate(t.rot2, d2))
        - vec4<f32>(slot_sample(mat, SLOT_BASE_COLOR, t.uv2, q, q.yx).rgb, 0.0) + mean_rgb;
    let lw = vec3<f32>(0.299, 0.587, 0.114);
    let w = anti_tile_weights(t, vec3<f32>(dot(c0.rgb, lw), dot(c1.rgb, lw), dot(c2.rgb, lw)));
    // Variance-preserving blend around the mean: blending lowers contrast by sqrt(sum w²).
    let k = inverseSqrt(max(dot(w, w), 1e-4));
    let blended = c0 * w.x + c1 * w.y + c2 * w.z;
    // Within the range of the samples blended, so no texel turns darker or brighter than the
    // texture has where two features overlap.
    var lo = vec4<f32>(2.0);
    var hi = vec4<f32>(-1.0);
    if (w.x > 0.01) { lo = min(lo, c0); hi = max(hi, c0); }
    if (w.y > 0.01) { lo = min(lo, c1); hi = max(hi, c1); }
    if (w.z > 0.01) { lo = min(lo, c2); hi = max(hi, c2); }
    let c = clamp(mean + (blended - mean) * k, min(lo, blended), max(hi, blended));
    out.color = clamp(c, vec4<f32>(0.0), vec4<f32>(1.0));
    out.w = w;
    return out;
}

// The tangent-space normal through the tiling (each hexagon's normal turned back by its
// rotation), blended with `w`; as filtered (shorter than 1 where texels disagree).
fn tiled_normal(mat: Material, t: AntiTiles, w: vec3<f32>, d1: vec2<f32>, d2: vec2<f32>) -> vec3<f32> {
    if (t.count == 1u) {
        return slot_sample(mat, SLOT_NORMAL, t.uv0, d1, d2).xyz * 2.0 - 1.0;
    }
    var sum = vec3<f32>(0.0);
    let q = vec2<f32>(0.25, 0.0);
    for (var i = 0u; i < t.count; i++) {
        if (w[i] <= 0.0) { continue; }
        let r = anti_tile_rot(t, i);
        let uv = anti_tile_uv(t, i);
        var tn = slot_sample(mat, SLOT_NORMAL, uv, hex_rotate(r, d1), hex_rotate(r, d2)).xyz * 2.0 - 1.0;
        // Like the color, only the detail is hex-tiled: a scan's slow slope (or an overall tilt)
        // turned a different way in each hexagon would light each hexagon differently.
        tn = vec3<f32>(tn.xy - (slot_sample(mat, SLOT_NORMAL, uv, q, q.yx).xy * 2.0 - 1.0), tn.z);
        // In texture axes (u, -v); turn by the inverse rotation.
        let q = vec2<f32>(r.x * tn.x - r.y * tn.y, -r.y * tn.x - r.x * tn.y);
        sum += w[i] * vec3<f32>(q.x, -q.y, tn.z);
    }
    return sum;
}

// The height map at `uv` through the tiling (parallax steps through it).
fn tiled_height(mat: Material, uv: vec2<f32>, d1: vec2<f32>, d2: vec2<f32>) -> f32 {
    let t = anti_tiles(mat, uv, d1, d2);
    return tiled_sample(mat, SLOT_HEIGHT, t, anti_tile_weights(t, vec3<f32>(1.0)), d1, d2).r;
}

const PARALLAX_MAX_STEPS: i32 = 32;
const PARALLAX_SHADOW_STEPS: i32 = 10;

// Parallax occlusion mapping (Tatarchuk 2006): march the view ray down through the height map
// (1 = the polygon's surface, 0 = `depth` meters below it) in `steps`, refine the hit linearly
// between the last two samples, and return the texture coordinate there with the hit height.
// `offset` is how far the texture coordinate moves when the ray sinks the full depth.
fn parallax_march(mat: Material, uv: vec2<f32>, offset: vec2<f32>, d1: vec2<f32>, d2: vec2<f32>, steps: i32) -> vec3<f32> {
    var prev_uv = uv;
    var prev_ray = 1.0;
    var prev_gap = 1.0 - tiled_height(mat, uv, d1, d2);
    if (prev_gap <= 0.0) { return vec3<f32>(uv, 1.0); }
    let step = 1.0 / f32(steps);
    for (var i = 1; i <= PARALLAX_MAX_STEPS; i++) {
        if (i > steps) { break; }
        let ray = 1.0 - f32(i) * step;
        let p = uv + offset * (1.0 - ray);
        let h = tiled_height(mat, p, d1, d2);
        let gap = ray - h;
        if (gap <= 0.0) {
            // The ray crossed the height field between the previous sample and this one.
            let t = prev_gap / max(prev_gap - gap, 1e-6);
            return vec3<f32>(mix(prev_uv, p, t), mix(prev_ray, ray, t));
        }
        prev_uv = p;
        prev_ray = ray;
        prev_gap = gap;
    }
    return vec3<f32>(uv + offset, 0.0);
}

// Soft self-shadowing of the relief toward the sun from the parallax hit (`uv`, height `h`):
// march up toward the light and darken by how far the height field rises above the ray, the
// more the closer to the hit (Tatarchuk 2006). `offset` is the texture coordinate shift for a
// full-depth rise toward the light.
fn parallax_shadow(mat: Material, uv: vec2<f32>, h: f32, offset: vec2<f32>, d1: vec2<f32>, d2: vec2<f32>) -> f32 {
    let rise = 1.0 - h;
    if (rise <= 0.02) { return 1.0; }
    var blocked = 0.0;
    for (var i = 1; i <= PARALLAX_SHADOW_STEPS; i++) {
        let f = f32(i) / f32(PARALLAX_SHADOW_STEPS);
        let ray = h + rise * f;
        let above = tiled_height(mat, uv + offset * rise * f, d1, d2) - ray;
        blocked = max(blocked, above * (1.0 - f) * 12.0);
    }
    return 1.0 - saturate(blocked);
}

// Read every texture through projection `p`, with parallax when the material has a height map.
// `n` is the shaded geometric normal, `v` the direction to the camera, `footprint` the size of a
// pixel on the surface (meters). `shadows` asks for the parallax self-shadow toward the sun;
// `base_only` for the base color alone (`evaluate_material_with`).
fn sample_projection(mat: Material, p: Projection, n: vec3<f32>, v: vec3<f32>, footprint: f32, shadows: bool, base_only: bool) -> ProjectionSample {
    let flags = mat.flags.x;
    var uv = p.uv;
    var out: ProjectionSample;
    out.sun = 1.0;
    out.height = 1.0;
    let depth = mat.mapping.y;
    if ((flags & TEX_HEIGHT) != 0u && depth > 0.0) {
        let v_n = dot(n, v);
        // Fade out where the relief is under about a pixel deep on screen, and at grazing
        // angles, where the offsets grow without bound.
        let relief_px = depth / max(footprint, 1e-6);
        let fade = saturate(relief_px * 0.5 - 0.25) * smoothstep(0.04, 0.15, v_n);
        if (fade > 0.0) {
            // Sinking the full depth moves the ray this far along the surface (meters).
            let lateral = -(v - n * v_n) / max(v_n, 0.08) * depth * fade;
            let offset = vec2<f32>(dot(p.grad_u, lateral), dot(p.grad_v, lateral));
            let lateral_px = length(lateral) / max(footprint, 1e-6);
            let steps = i32(clamp(lateral_px * 0.5 + relief_px * 0.25, 6.0, f32(PARALLAX_MAX_STEPS)));
            let hit = parallax_march(mat, uv, offset, p.d1, p.d2, steps);
            uv = hit.xy;
            out.height = mix(1.0, hit.z, fade);
            let l = frame.sun_dir.xyz;
            let l_n = dot(n, l);
            if (shadows && (flags & PARALLAX_SHADOWS) != 0u && l_n > 0.0) {
                let toward = (l - n * l_n) / max(l_n, 0.1) * depth * fade;
                let l_offset = vec2<f32>(dot(p.grad_u, toward), dot(p.grad_v, toward));
                out.sun = parallax_shadow(mat, uv, hit.z, l_offset, p.d1, p.d2);
            }
        }
    }
    // Anti-tiling: the hexagons around the (parallax-shifted) point; plain tiling otherwise.
    let tiles = anti_tiles(mat, uv, p.d1, p.d2);
    var w = anti_tile_weights(tiles, vec3<f32>(1.0));
    out.base = vec4<f32>(1.0);
    if ((flags & TEX_BASE_COLOR) != 0u) {
        let b = tiled_base(mat, tiles, p.d1, p.d2);
        out.base = b.color;
        w = b.w;
    }
    out.tangent_normal = vec3<f32>(0.0, 0.0, 1.0);
    if (base_only) {
        return out;
    }
    if ((flags & TEX_NORMAL) != 0u) {
        out.tangent_normal = tiled_normal(mat, tiles, w, p.d1, p.d2);
    }
    out.metallic_roughness = vec4<f32>(1.0);
    if ((flags & TEX_METALLIC_ROUGHNESS) != 0u) {
        out.metallic_roughness = tiled_sample(mat, SLOT_METALLIC_ROUGHNESS, tiles, w, p.d1, p.d2);
    }
    out.emissive = vec3<f32>(1.0);
    if ((flags & TEX_EMISSIVE) != 0u) {
        out.emissive = tiled_sample(mat, SLOT_EMISSIVE, tiles, w, p.d1, p.d2).rgb;
    }
    out.occlusion = 1.0;
    if ((flags & TEX_OCCLUSION) != 0u) {
        out.occlusion = tiled_sample(mat, SLOT_OCCLUSION, tiles, w, p.d1, p.d2).r;
    }
    return out;
}

// Extra roughness from a mip-filtered normal map (Toksvig; the vMF fit of Neubelt and Pettineo
// 2013): where the texels under a pixel point different ways, their average is shorter than 1
// and the surface should look rougher, not sparkle. Returns the added alpha² (alpha = roughness²).
fn normal_variance(filtered: vec3<f32>) -> f32 {
    // 8-bit texels are a bit short even when they agree.
    let r = min(length(filtered) + 0.004, 1.0);
    if (r >= 0.9999) { return 0.0; }
    let kappa = (3.0 * r - r * r * r) / (1.0 - r * r);
    return 0.5 / kappa;
}

// Surface gradient of a tangent-space normal `tn` mapped with world directions `t` (+x) and
// `b` (+y), relative to the surface normal `n` (Mikkelsen 2020, "Surface Gradient Based Bump
// Mapping Framework"): blendable between projections, resolved with `normalize(n - gradient)`.
fn surface_gradient(n: vec3<f32>, t: vec3<f32>, b: vec3<f32>, tn: vec3<f32>) -> vec3<f32> {
    let z = max(tn.z, 0.1);
    let g = t * (tn.x / z) + b * (tn.y / z);
    return n * dot(n, g) - g;
}

// ---------------------------------------------------------------- the material at a pixel
// Everything the main pass and the prepass need from the material, computed by the same code so
// the normals and roughness that ambient occlusion, reflections and TAA read from the prepass
// match what is shaded.
struct SurfaceIn {
    rel: vec3<f32>,
    normal: vec3<f32>,
    uv: vec2<f32>,
    color: vec4<f32>,
    material: u32,
    local: vec3<f32>,
    object_normal: vec3<f32>,
    axes: mat3x3<f32>,
    front: bool,
    // Snow a bone plant holds here (`vertex_snow`).
    snow: f32,
};

struct MaterialSample {
    base: vec4<f32>,        // linear base color (before detail mottling) and alpha
    albedo: vec3<f32>,      // with detail mottling
    normal: vec3<f32>,      // shaded world normal, facing the camera
    smooth_normal: vec3<f32>, // the interpolated vertex normal on the same side (no bumps)
    metallic: f32,
    roughness: f32,
    occlusion: f32,
    emissive: vec3<f32>,
    sun: f32,               // parallax self-shadowing toward the sun (1 = lit)
    subsurface: f32,
    face: vec3<f32>,        // the triangle's geometric normal, toward the camera (the side in view)
    thin: bool,             // a thin sheet (double-sided or alpha-masked): `shade_thin_surface`
};

const MATERIAL_DOUBLE_SIDED: u32 = 32u;

// Whether a material is a thin sheet seen from either side (leaves, petals, cloth, cards):
// double-sided, or alpha-masked (cutout cards, which are often drawn with a triangle per side).
fn material_is_thin(flags: u32) -> bool {
    return (flags & MATERIAL_DOUBLE_SIDED) != 0u || (flags & 15u) == 1u;
}

// Wets a surface: `rain` the rain's wetness on it (0 dry .. 1 soaked), `hollow` where its
// maps gather water (`Pbr.hollow` in material_gen_main.wgsl: up to 0.9 on the soil round a
// puddle, 1 the puddle), `soak` the ground's wetness there.
//
// Rough, porous surfaces (soil, grass, unsealed stone and wood) soak the water up: they darken
// to about half and lose only a fifth of their roughness. Smooth, sealed ones (paint, metal,
// glazed tile, polished stone) take none in and hardly darken, but carry a film of water that
// makes them nearly mirror-like. Porosity follows roughness (Lagarde 2013, "Water drop 3b:
// physically based wet surfaces").
//
// The soil round a hollow stays damp in dry weather and is the first to soak; next to the
// water a film fills its small bumps, flattening it toward the water's mirror; and once the
// ground is soaked water stands in the hollow, mirror-smooth and clear over the soaked bed, a
// little darker for the light its surface turns back on the way in and out (Lekner and Dorf
// 1988). A shore of middling roughness takes the lamps' highlights where neither the water nor
// the soil does, so the shore is the hollow's sharp edge (forest_soil.wgsl).
// The perceptual roughness of a soaked surface's water film.
const WET_FILM_ROUGHNESS: f32 = 0.18;

// Expanding rings from raindrops on standing water: a height for bumping (the terrain's own,
// `terrain.wgsl`, so a drop rings the same on a street as on the ground beside it).
fn rain_ripples(p: vec2<f32>, t: f32, rate: f32) -> f32 {
    var h = 0.0;
    let cell = floor(p * 2.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            var c = cell + vec2<f32>(f32(i), f32(j));
            // Wrap the cell ids so drops stay put across camera tiles (4096 m · 2 cells/m).
            c -= 8192.0 * floor(c / 8192.0);
            let r1 = hash12(c);
            let r2 = hash12(c + 17.31);
            let center = (cell + vec2<f32>(f32(i), f32(j)) + vec2(r1, r2)) * 0.5;
            let period = 1.0 / max(rate, 0.05);
            let phase = fract(t / period + hash12(c + 3.7));
            let d = length(p - center);
            let radius = phase * 0.35;
            let ring = exp(-sq((d - radius) * 40.0)) * (1.0 - phase);
            h += ring * sin((d - radius) * 90.0);
        }
    }
    return h;
}

// How far the rings tilt a level wet surface's normal (x, z), fading out past 6 to 14 m,
// where the rings are smaller than a pixel and would only shimmer.
fn rain_ripple_tilt(rel: vec3<f32>, rate: f32) -> vec2<f32> {
    let fade = 1.0 - smoothstep(6.0, 14.0, length(rel));
    if (fade <= 0.0) { return vec2<f32>(0.0); }
    let p = tiling_pos(rel).xz;
    let t = frame.time.x;
    let e = 0.004;
    let h = rain_ripples(p, t, rate);
    let gx = rain_ripples(p + vec2<f32>(e, 0.0), t, rate) - h;
    let gz = rain_ripples(p + vec2<f32>(0.0, e), t, rate) - h;
    return -vec2<f32>(gx, gz) / e * 0.006 * fade;
}

fn wet_surface(s: ptr<function, MaterialSample>, rain: f32, hollow: f32, soak: f32, rel: vec3<f32>) {
    let band = saturate(min(hollow, 0.9) / 0.9);
    let soaking = saturate(soak * 2.0);
    let wet = max(rain, band * mix(0.3, 1.0, soaking));
    let porosity = smoothstep(0.35, 0.8, (*s).roughness) * (1.0 - (*s).metallic);
    let darken = mix(mix(0.92, 0.5, porosity), 1.0, (*s).metallic);
    (*s).albedo *= mix(1.0, darken, wet);
    let soaked = (*s).roughness * (1.0 - 0.2 * wet * porosity);
    (*s).roughness = mix(soaked, min(soaked, 0.1), wet * (1.0 - porosity));
    // While rain falls on a porous surface soaked through, it takes no more in: the rest runs
    // over it as a thin sheet over its grain, and its tops shine like the water (Lagarde 2013,
    // "Water drop 3b": the saturated stage; the weather's surface model pools the same excess,
    // `weather::surface`). It keeps its shape (a sett's dome, a board's grain), so each stone
    // catches a lamp's light and the glints line up into the streak a wet street shows at
    // night. Once the rain stops the sheet runs off and the surface is only soaked again.
    let pouring = smoothstep(0.5, 3.0, frame.weather.w);
    let saturated = smoothstep(0.7, 1.0, min(rain, soak)) * porosity * pouring;
    (*s).roughness = mix((*s).roughness, min((*s).roughness, WET_FILM_ROUGHNESS), saturated);
    let standing = smoothstep(0.93, 0.97, hollow) * smoothstep(0.55, 0.85, soak);
    let film = max(band * band * soaking * 0.85, standing);
    if (film > 0.0) {
        (*s).normal = normalize(mix((*s).normal, (*s).smooth_normal, film));
        (*s).albedo *= mix(1.0, 0.8, standing);
        (*s).roughness = mix((*s).roughness, 0.045, standing);
    }
    // While it rains, drops ring the water lying on level ground (the sheet and what stands in
    // the hollows), so a lamp's reflection breaks up into the trembling streak of a street in
    // the rain instead of a still mirror's.
    let ringing = max(standing, saturated * 0.5) * pouring * smoothstep(0.7, 0.9, (*s).smooth_normal.y);
    if (ringing > 0.0) {
        let tilt = rain_ripple_tilt(rel, clamp(frame.weather.w * 0.25, 0.2, 3.0)) * ringing;
        (*s).normal = normalize((*s).normal + vec3<f32>(tilt.x, 0.0, tilt.y));
    }
}

// Waterline stains on what stands in the water (`frame.water_levels`, waterline.rs): above the
// water a band of wet wood or stone, as high as the water wicks up and splashes (35 to 60 cm,
// ragged along the line), and at the line a film of green-brown slime, a hand high, that grows
// where the water laps; under the water both. On sides and undersides (posts, piles, hulls, quay
// walls, the feet of houses); faces turned to the sky dry in the sun, and the shore's ground is
// the water module's own wet band (`SurfaceLayers::wetness`).
fn waterline_stain(s: ptr<function, MaterialSample>, rel: vec3<f32>) {
    let level = water_level_at(rel);
    if (level <= WATER_NONE) { return; }
    let h = rel.y - level;
    if (h > 0.8) { return; }
    let side = 1.0 - smoothstep(0.55, 0.85, (*s).smooth_normal.y);
    if (side <= 0.0) { return; }
    let p = tiling_pos(rel);
    // Ragged along the line, the same up a post's height: noise across the ground only.
    let along = value_noise2(p.xz * 1.9) * 0.6 + value_noise2(p.xz * 7.3) * 0.4;
    let top = 0.35 + 0.25 * along;
    let wet = (1.0 - smoothstep(top - 0.15, top, h)) * side;
    wet_surface(s, wet, 0.0, 1.0, rel);
    let reach = 0.06 + 0.1 * along;
    let slime = (1.0 - smoothstep(reach - 0.05, reach + 0.02, h)) * side;
    if (slime > 0.0) {
        let patches = value_noise3(p * 4.1);
        let tone = vec3<f32>(0.035, 0.05, 0.02) * (0.7 + 0.6 * patches);
        let cover = slime * mix(0.8, 1.0, patches);
        (*s).albedo = mix((*s).albedo, tone, cover);
        (*s).roughness = mix((*s).roughness, 0.28, cover);
        (*s).metallic *= 1.0 - cover;
    }
}

fn evaluate_material(si: SurfaceIn, shadows: bool) -> MaterialSample {
    return evaluate_material_with(si, shadows, false);
}

// `base_only`: nothing but `base` is worked out (the other fields are not to be read), by the
// same steps the whole material takes, so its alpha is the whole material's alpha. For a depth
// step that only needs to know where an alpha-tested material has its holes
// (`fs_once_depth`): one texture read where the whole material takes its normal map, surface
// maps, detail, weather and snow.
fn evaluate_material_with(si: SurfaceIn, shadows: bool, base_only: bool) -> MaterialSample {
    let mat = materials[si.material];
    let flags = mat.flags.x;
    let mapping = (flags >> MAPPING_SHIFT) & 3u;
    let tiles_per_m = mat.mapping.x;

    // Screen derivatives up front (uniform control flow): position, mesh UVs, the triplanar
    // projection space and the detail space.
    let dp1 = dpdx(si.rel);
    let dp2 = dpdy(si.rel);
    let uv = si.uv * mat.uv.xy * tiles_per_m;
    let duv1 = dpdx(uv);
    let duv2 = dpdy(uv);
    var q = si.local * tiles_per_m;
    if (mapping == 2u) { q = tiling_pos(si.rel) * tiles_per_m; }
    let q1 = dpdx(q);
    let q2 = dpdy(q);
    let dpos = detail_pos(mat, si.local, si.rel);
    let dd1 = dpdx(dpos);
    let dd2 = dpdy(dpos);

    // Back faces of double-sided materials are shaded with the normal turned toward the camera.
    var n = normalize(si.normal);
    if (!si.front) { n = -n; }
    let v = normalize(-si.rel);
    let footprint = max(max(length(dp1), length(dp2)), 1e-6);
    // The side of the triangle in view: its own plane's normal, turned toward the camera
    // (whatever the winding and the vertex normals say).
    let g = cross(dp1, dp2);
    let g_len = length(g);
    var face = select(n, g / g_len, g_len > 1e-24);
    if (dot(face, v) < 0.0) { face = -face; }

    var base = vec4<f32>(1.0);
    var mr = vec4<f32>(1.0);
    var emissive = vec3<f32>(1.0);
    var occlusion = 1.0;
    var sun = 1.0;
    var variance = 0.0;
    var shaded = n;
    if ((flags & TEX_ANY) != 0u) {
        let normal_scale = vec3<f32>(mat.params2.z, mat.params2.z, 1.0);
        if (mapping == 0u) {
            var p: Projection;
            p.uv = uv;
            p.d1 = duv1;
            p.d2 = duv2;
            let g = uv_gradients(n, dp1, dp2, duv1, duv2);
            p.grad_u = g[0];
            p.grad_v = g[1];
            p.weight = 1.0;
            let s = sample_projection(mat, p, n, v, footprint, shadows, base_only);
            base = s.base;
            mr = s.metallic_roughness;
            emissive = s.emissive;
            occlusion = s.occlusion;
            sun = s.sun;
            if ((flags & TEX_NORMAL) != 0u && !base_only) {
                variance = normal_variance(s.tangent_normal);
                shaded = perturb_normal(n, dp1, dp2, duv1, duv2, normalize(s.tangent_normal) * normal_scale);
            }
        } else {
            // Triplanar: weights from the normal in projection space, sharpened, and the
            // smallest ones dropped (smoothly, so no seams appear where they switch off).
            var axes = si.axes;
            var pn = normalize(si.object_normal);
            if (mapping == 2u) {
                axes = mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0));
                pn = normalize(si.normal);
            }
            var w = pow(abs(pn), vec3<f32>(mat.mapping.z));
            w = max(w / (w.x + w.y + w.z) - 0.02, vec3<f32>(0.0));
            w /= max(w.x + w.y + w.z, 1e-6);
            let side = select(vec3<f32>(-1.0), vec3<f32>(1.0), pn >= vec3<f32>(0.0));
            var gradient = vec3<f32>(0.0);
            base = vec4<f32>(0.0);
            mr = vec4<f32>(0.0);
            emissive = vec3<f32>(0.0);
            occlusion = 0.0;
            sun = 0.0;
            for (var k = 0u; k < 3u; k++) {
                if (w[k] <= 0.0) { continue; }
                let p = triplanar_projection(k, side[k], q, q1, q2, axes, tiles_per_m, w[k]);
                let s = sample_projection(mat, p, n, v, footprint, shadows, base_only);
                base += s.base * w[k];
                mr += s.metallic_roughness * w[k];
                emissive += s.emissive * w[k];
                occlusion += s.occlusion * w[k];
                sun += s.sun * w[k];
                if ((flags & TEX_NORMAL) != 0u && !base_only) {
                    variance += normal_variance(s.tangent_normal) * w[k];
                    gradient += surface_gradient(n, p.t, p.b, normalize(s.tangent_normal) * normal_scale) * w[k];
                }
            }
            let resolved = n - gradient;
            shaded = select(n, normalize(resolved), dot(resolved, resolved) > 1e-12);
        }
    }

    var out: MaterialSample;
    out.base = mat.base_color * si.color * base;
    if (base_only) {
        return out;
    }
    let detail = surface_detail(mat, shaded, dpos, dp1, dp2, dd1, dd2);
    out.normal = detail.normal;
    out.albedo = detail_albedo(mat, out.base.rgb, dpos, detail.height);
    out.metallic = saturate(mat.params.x * mr.b);
    var alpha = sq(clamp(mat.params.y * mr.g, 0.045, 1.0));
    alpha = sqrt(alpha * alpha + variance);
    // Detail: rougher on the bumps, smoother in the hollows; hollows also see less sky.
    out.roughness = clamp(sqrt(alpha) * (1.0 + 0.3 * mat.uv.z * detail.height), 0.045, 1.0);
    out.occlusion = 1.0;
    if ((flags & TEX_OCCLUSION) != 0u) {
        out.occlusion = mix(1.0, occlusion, mat.params2.w);
    }
    out.occlusion *= 1.0 - 0.3 * mat.uv.z * saturate(-detail.height * 1.5);
    out.emissive = mat.emissive.rgb * emissive;
    out.sun = sun;
    out.subsurface = mat.params2.x;
    out.face = face;
    out.thin = material_is_thin(flags);
    // A thin sheet is shaded on the side in view: a shading normal that points into the sheet
    // (vertex normals that disagree with the winding, a normal map tilting past the plane) is
    // mirrored out of it, so the side away from a light never lights up or catches its glare.
    let into = dot(out.normal, face);
    if (out.thin && into < 0.0) {
        out.normal = normalize(out.normal - 2.0 * into * face);
    }
    out.smooth_normal = n;
    let smooth_into = dot(n, face);
    if (out.thin && smooth_into < 0.0) {
        out.smooth_normal = normalize(n - 2.0 * smooth_into * face);
    }

    // Weather, per pixel from the ground's state where the surface stands (`surface_weather`;
    // walls read the ground just in front of them): fire scorch, rain and snow.
    if ((flags & 64u) != 0u) {
        let n_up = out.normal.y;
        let ground = surface_weather(si.rel + vec3<f32>(face.x, 0.0, face.z) * 0.5);
        // Scorch: singed darker, then charred to a matte soot that hides metal and lets no light
        // through.
        let scorch = ground.w;
        if (scorch > 0.0) {
            let soot = vec3<f32>(0.035, 0.03, 0.027) * (0.6 + 0.8 * value_noise2(tiling_pos(si.rel).xz * 3.1));
            out.albedo = mix(out.albedo * (1.0 - 0.6 * scorch), soot, smoothstep(0.35, 0.9, scorch));
            out.roughness = mix(out.roughness, 0.85, scorch);
            out.metallic *= 1.0 - scorch;
            out.subsurface *= 1.0 - scorch;
        }
        // Rain (`wet_surface`); puddles on open ground are the weather's own pass, those in a
        // material's hollows fill here as the ground soaks.
        wet_surface(&out, ground.x * saturate(n_up * 0.7 + 0.5), 1.0 - mr.a, ground.x, si.rel);
        // Snow settles on top faces.
        let fallen = saturate(ground.z * SURFACE_SNOW_SCALE_M * 10.0);
        let snow_cover = fallen * smoothstep(0.35, 0.8, n_up);
        let snow_noise = value_noise2(tiling_pos(si.rel).xz * 1.7);
        // (A bone plant's leaves and sprays hold theirs in clumps below instead: a soft wash
        // over their bent normals reads as a pale mint coat.)
        var snow = select(saturate(snow_cover * (0.75 + 0.5 * snow_noise)), 0.0, si.snow > 0.0 && out.thin);
        // Bone plants hold snow where it lands on them: on what faces the sky through the leaves
        // above (the canopy map: falling snow is caught layer by layer as rain is, exp(-k L) of
        // the leaf area above, `canopy_rain_through`; a branch also holds what lands on it, so
        // lower whorls keep about half), on the side in view only when it isn't the underside.
        // The geometric face decides that, not the shading normal (spray and card normals are
        // bent outward for soft lighting, which read as speckles): a card seen from below stays
        // green, a limb carries a white line along its top. Lumps in the plant's own space ride
        // with its sway. Conifers hold snow in shelves on every whorl (Hedstrom and Pomeroy
        // 1998: a spruce crown holds about 6 kg/m² per unit leaf area before it unloads).
        //
        // On leaves and sprays, held snow is clumps, not a wash: a pixel is snow or needles,
        // never a pale mix of both (which reads as mint). Exposure and inclination set how much of a surface is covered
        // (Ohlsson and Seipel 2004, "Real-time rendering of accumulated snow"), and a lumpy
        // field in the plant's space picks which parts, with a sharp edge, so white clumps sit
        // on the tops of the sprays with dark needle gaps between them.
        if (si.snow > 0.0 && fallen > 0.0) {
            let through = canopy_rain_through(si.rel + vec3<f32>(0.0, 0.3, 0.0));
            let exposed = si.snow * mix(0.45, 1.0, through);
            let lumps = value_noise3(si.local * 3.1) * 0.6 + value_noise3(si.local * 9.3) * 0.4;
            // Cards and sprays take it on the faces turned to the sky; bark (closed meshes) only
            // on the tops of limbs and branches, not down a trunk's sides.
            let up = select(smoothstep(0.3, 0.75, face.y), smoothstep(0.05, 0.45, face.y), out.thin);
            // Share of the surface under snow (at most three quarters: gaps always show), then
            // the clumps that make it up: the lumps above the matching level.
            let cover = saturate(exposed * up * fallen * 1.8) * 0.75;
            let level = 1.0 - cover;
            let spread = smoothstep(0.25, 0.75, lumps);
            let clumps = select(0.0, smoothstep(level - 0.03, level + 0.03, spread), cover > 0.02);
            // Bark keeps a soft line of snow along the tops of limbs and twigs.
            let line = saturate((exposed * up * 2.6 - 0.35 + 0.7 * lumps) * fallen);
            let held = select(line, clumps, out.thin);
            if (held > snow) {
                snow = held;
                // The snow's own surface faces up, whatever the leaf under it does.
                out.normal = normalize(mix(out.normal, vec3<f32>(0.0, 1.0, 0.0), held * 0.8));
                out.smooth_normal = normalize(mix(out.smooth_normal, vec3<f32>(0.0, 1.0, 0.0), held * 0.8));
            }
        }
        out.albedo = mix(out.albedo, vec3<f32>(0.9, 0.92, 0.95), snow);
        out.roughness = mix(out.roughness, 0.75, snow);
        out.subsurface = mix(out.subsurface, 0.3, snow);
        waterline_stain(&out, si.rel);
    } else if (mr.a < 1.0) {
        // Without the weather, a material's hollows show as its maps were made for: soaked,
        // with water standing in them.
        wet_surface(&out, 0.0, 1.0 - mr.a, 1.0, si.rel);
    }
    return out;
}

fn surface_in(in: VertexOut, front: bool) -> SurfaceIn {
    return SurfaceIn(in.rel, in.normal, in.uv, in.color, in.material, in.local, in.object_normal,
        mat3x3<f32>(in.axis_x, in.axis_y, in.axis_z), front, in.snow);
}

@fragment
fn fs_main(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return scene_fragment(in, front);
}

// `fs_main` with the depth test done before it runs (`trial_cut::MESHES_EARLY_Z`), for the
// opaque scene pass (depth equal to the prepass's, nothing written to it). The programs here
// can write a virtual texture request (`vt_feedback_store`), and a program that writes
// anywhere but its targets must by the rules run before the depth test, hidden fragments
// included, unless it asks for the test first: this asks. (With `VT_ENABLED` off the write
// is dead code, and a driver that sees that tests first without being asked.
// `GpuShared::shader` drops the attribute on a device without `SHADER_EARLY_DEPTH_TEST`.)
@fragment @early_depth_test(force)
fn fs_main_early(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return scene_fragment(in, front);
}

fn scene_fragment(in: VertexOut, front: bool) -> vec4<f32> {
    // Under a planar reflection's mirror (its view only; elsewhere the plane is zero).
    if (clip_plane_distance(in.rel) < 0.0) {
        discard;
    }
    // The prepass's dither again: where a fading pair's two meshes lie at the same depth (flat
    // faces both levels share), each shades only its own pixels: discarded after the material
    // is sampled (`dither_keeps`).
    let kept = dither_keeps(in.dither, in.clip.xy);
    let mat = materials[in.material];
    let flags = mat.flags.x;
    if (shade_skip(SKIP_MESH_SCENE) && (flags & 15u) == 0u) {
        if (!kept) {
            discard;
        }
        return vec4<f32>(0.2, 0.2, 0.2, 1.0);
    }
    // Blended materials have no prepass: they ask for their virtual texture tiles here, and
    // the screen-space maps hold the surfaces behind them.
    vt_feedback_on = (flags & 15u) == 2u && vt_feedback_pixel(in.clip.xy);
    if ((flags & 15u) == 2u) {
        in_prepass_never(in.rel);
    }
    let m = evaluate_material(surface_in(in, front), true);
    if (!kept || (SCENE_ALPHA_TEST && (flags & 15u) == 1u && m.base.a < mat.params.w)) {
        discard;
    }

    var s = default_surface();
    s.albedo = m.albedo;
    s.metallic = m.metallic;
    s.roughness = m.roughness;
    s.reflectance = mat.params.z;
    s.normal = m.normal;
    s.emissive = m.emissive;
    s.occlusion = m.occlusion;
    s.subsurface = m.subsurface;
    s.smooth_normal = m.smooth_normal;
    // The light alone (`DebugView::LightingOnly`): a plain mid-gray, not metal.
    if (frame.counts.z == 10u) {
        s.albedo = vec3<f32>(0.5);
        s.metallic = 0.0;
    }

    // Debug views (RenderSettings.debug_view).
    let n = m.normal;
    if (frame.counts.z == 1u) {
        return vec4<f32>(n * 0.5 + 0.5, 1.0);
    }
    if (frame.counts.z == 11u) {
        return vec4<f32>(vec3(s.roughness), 1.0);
    }
    if (frame.counts.z == 3u) {
        return vec4<f32>(vec3(sky_visibility(in.rel, m.smooth_normal)), 1.0);
    }
    if (frame.counts.z == 4u) {
        return vec4<f32>(vec3(screen_ao(in.rel)), 1.0);
    }
    if (frame.counts.z == 5u) {
        let r = screen_reflection(in.rel);
        return vec4<f32>(pre_expose(r.rgb) * r.a, 1.0);
    }
    if (frame.counts.z == 6u) {
        return vec4<f32>(pre_expose(screen_gi(in.rel)), 1.0);
    }
    // Virtual geometry clusters or levels: the cluster vertex stage puts the debug color in
    // `color` (cluster.wgsl); other meshes show their vertex color. Lit by a plain sun term.
    if (frame.counts.z == 7u || frame.counts.z == 8u) {
        let lambert = 0.25 + 0.75 * saturate(dot(n, frame.sun_dir.xyz));
        return vec4<f32>(in.color.rgb * lambert, 1.0);
    }
    // Virtual textures: the level shown, tile edges, fallbacks (virtual_texture.wgsl).
    if (frame.counts.z == 9u) {
        let lambert = 0.35 + 0.65 * saturate(dot(n, frame.sun_dir.xyz));
        return vec4<f32>(vt_debug_color() * lambert, 1.0);
    }
    var color: vec3<f32>;
    let unlit = (flags & 16u) != 0u;
    if (unlit) {
        color = s.albedo + pre_expose(s.emissive);
    } else if (m.thin) {
        // Leaves, petals, cloth: lit from behind they glow by `subsurface`, never shine.
        color = shade_thin_surface(s, in.rel, m.sun, m.face);
    } else {
        color = shade_surface_shadowed(s, in.rel, m.sun);
    }
    var alpha = m.base.a;
    if ((flags & 15u) == 2u) {
        // Blended, drawn premultiplied. A smooth one (glass, water) covers what it is drawn on
        // and lets part of it through: the light it scatters and gives off fades with its
        // alpha, what it reflects doesn't (a clear pane or a puddle still mirrors the sky and
        // the sun), and the share it reflects (Fresnel: most of it at grazing angles) hides what
        // lies behind it as its alpha does. A rough one (smoke, dust, ghosts) covers only part
        // of each pixel, so all of its light fades with its alpha.
        //
        // The vertex color's alpha is how much of the pixel the surface covers, whatever it is
        // made of: a smooth one fades out with it, its reflections and their cover too (the
        // edge of a sheet of water), while the material's and its textures' alpha say how
        // clear the surface is.
        let coverage = saturate(in.color.a);
        if (unlit) {
            color *= alpha;
        } else {
            let clear = select(0.0, saturate(alpha / coverage), coverage > 1e-4);
            let pane = 1.0 - smoothstep(0.25, 0.5, s.roughness);
            let specular = min(shade_specular, color) * pane;
            let f0 = mix(vec3(0.16 * s.reflectance * s.reflectance), s.albedo, s.metallic);
            let n_dot_v = max(dot(s.normal, normalize(-in.rel)), 1e-4);
            let reflected = env_brdf_approx(f0, s.roughness, n_dot_v);
            color = ((color - specular) * clear + specular) * coverage;
            alpha = mix(clear, 1.0, saturate(max(reflected.x, max(reflected.y, reflected.z))) * pane) * coverage;
        }
        let fog = surface_fog(in.rel);
        color = color * fog.transmittance + fog.inscatter * alpha;
    } else {
        color = apply_fog(color, in.rel);
    }
    if (frame.counts.z == 2u) {
        let depth = length(in.rel);
        var tint = vec3<f32>(1.0, 0.4, 0.4);
        if (depth > frame.shadow_splits[0]) { tint = vec3(0.4, 1.0, 0.4); }
        if (depth > frame.shadow_splits[1]) { tint = vec3(0.4, 0.4, 1.0); }
        if (depth > frame.shadow_splits[2]) { tint = vec3(1.0, 1.0, 0.4); }
        if (depth > frame.shadow_splits[3]) {
            // Magenta where only the far shadow map reaches.
            tint = select(vec3(1.0), vec3(1.0, 0.4, 1.0), length(in.rel) < frame.far_shadow_params.x);
        }
        color *= tint;
    }
    return vec4<f32>(color, alpha);
}

// ---------------------------------------------------------------- depth prepass
// Depth, normals, roughness and motion for ambient occlusion, contact shadows and temporal
// anti-aliasing. Same vertex positions as `vs_main` (invariant), so the main pass's depth test
// passes exactly where the prepass drew, and the same `evaluate_material`, so its normals and
// roughness (parallax and triplanar included) are the ones the main pass shades with.

struct PrepassVertexOut {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) @interpolate(flat) material: u32,
    @location(5) motion_now: vec4<f32>,
    @location(6) motion_prev: vec4<f32>,
    @location(7) local: vec3<f32>,
    @location(8) object_normal: vec3<f32>,
    @location(9) @interpolate(flat) axis_x: vec3<f32>,
    @location(10) @interpolate(flat) axis_y: vec3<f32>,
    @location(11) @interpolate(flat) axis_z: vec3<f32>,
    // Its dither (`n0.w`, `dither_keeps` in lib_frame.wgsl; 0: drawn whole).
    @location(12) @interpolate(flat) fade: f32,
};

// Each vertex skinned on the GPU: where it was posed last frame, in its mesh's space
// (`Skins::motion`, skinning.rs).
@group(1) @binding(2) var<storage, read> skin_motion: array<vec4<f32>>;
// An instance's `extra.y` bit for a mesh skinned on the GPU (`SKINNED_INSTANCE`,
// mesh_feature.rs); its entries in `skin_motion` start at its vertex index plus `n2.w`.
const SKINNED_INSTANCE: u32 = 0x8000u;

@vertex
fn vs_prepass(in: VertexIn, @builtin(vertex_index) vertex: u32) -> PrepassVertexOut {
    return prepass_vertex(in, vertex);
}

fn prepass_vertex(in: VertexIn, vertex: u32) -> PrepassVertexOut {
    var out = standard_prepass_vertex(in);
    if ((in.extra.y & SKINNED_INSTANCE) != 0u) {
        // Last frame's pose under last frame's transform: motion vectors follow the skin.
        let i = u32(max(i32(vertex) + i32(in.n2.w), 0));
        let q = vec4<f32>(skin_motion[min(i, arrayLength(&skin_motion) - 1u)].xyz, 1.0);
        out.motion_prev = prev_motion_clip(vec3<f32>(dot(in.p0, q), dot(in.p1, q), dot(in.p2, q)));
    }
    return out;
}

fn standard_prepass_vertex(in: VertexIn) -> PrepassVertexOut {
    let p = vec4<f32>(in.position, 1.0);
    let base = vec3<f32>(dot(in.m0, p), dot(in.m1, p), dot(in.m2, p));
    let placed = vertex_placed(in);
    let rel = placed.rel;
    // Last frame's position: last frame's transform and last frame's wind, so swaying leaves
    // get their own motion and temporal filtering doesn't smear them.
    let prev_base = vec3<f32>(dot(in.p0, p), dot(in.p1, p), dot(in.p2, p));
    var prev = prev_base;
    let entry = plant_wind_entry(in.extra.y);
    if (entry != 0u) {
        let w = vertex_plant(in, entry, prev_base, true);
        let q = vec4<f32>(w.pos, 1.0);
        prev = vec3<f32>(dot(in.p0, q), dot(in.p1, q), dot(in.p2, q)) + placed.bend;
    } else {
        prev += vertex_wind_prev(in, base, prev_base);
    }
    var out: PrepassVertexOut;
    out.rel = rel;
    out.normal = placed.normal;
    out.uv = in.uv;
    out.color = placed.color;
    out.material = in.extra.x;
    out.clip = frame.view_proj * vec4<f32>(rel, 1.0);
    out.motion_now = motion_clip(rel);
    out.motion_prev = prev_motion_clip(prev);
    out.local = vertex_local(in);
    out.object_normal = vertex_object_normal(in);
    out.axis_x = vertex_axis(in, 0u);
    out.axis_y = vertex_axis(in, 1u);
    out.axis_z = vertex_axis(in, 2u);
    out.fade = in.n0.w;
    return out;
}

@fragment
fn fs_prepass(in: PrepassVertexOut, @builtin(front_facing) front: bool) -> PrepassOutput {
    // Dithered out (`DitherFade`, or cross-fading into its impostor, which takes the pixels the
    // mesh leaves): the scene pass shades only what the prepass kept.
    // Under a planar reflection's mirror: cut away in its view, where the near plane alone
    // leaves what pokes up from the bottom (posts, banks) in front of the reflected scene.
    // Dithered out after the material is sampled (`dither_keeps`).
    if (clip_plane_distance(in.rel) < 0.0) {
        discard;
    }
    let kept = dither_keeps(in.fade, in.clip.xy);
    let mat = materials[in.material];
    // (A swaying mesh marks its pixels for the sun's rays: `prepass_sway_mark`.)
    let sways = mat.params2.y > 0.0;
    if (shade_skip(SKIP_MESH_PREPASS_MATERIAL) && (mat.flags.x & 15u) == 0u) {
        if (!kept) {
            discard;
        }
        var quick = prepass_output(normalize(in.normal), 0.6, in.motion_now, in.motion_prev);
        if (material_is_thin(mat.flags.x)) {
            quick.normal.w = PREPASS_THIN;
        }
        quick.normal.w = prepass_sway_mark(quick.normal.w, sways);
        return quick;
    }
    vt_feedback_on = vt_feedback_pixel(in.clip.xy);
    let si = SurfaceIn(in.rel, in.normal, in.uv, in.color, in.material, in.local, in.object_normal,
        mat3x3<f32>(in.axis_x, in.axis_y, in.axis_z), front, 0.0);
    let m = evaluate_material(si, false);
    if (!kept || ((mat.flags.x & 15u) == 1u && m.base.a < mat.params.w)) {
        discard;
    }
    var out = prepass_output(m.normal, m.roughness, in.motion_now, in.motion_prev);
    if (m.thin) {
        out.normal.w = PREPASS_THIN;
    }
    out.normal.w = prepass_sway_mark(out.normal.w, sways);
    return out;
}

// ---------------------------------------------------------------- the material once a pixel
// `trial_cut::MESHES_ONCE` (mesh_feature.rs "once"): opaque meshes drawn in a prepass of their
// own, which writes what the shared prepass writes and stores the rest of the material too, so
// the scene pass doesn't draw them again: mesh_once.wgsl lights each pixel from what is stored.
// The material is worked out here only, not in the prepass and again in the scene pass.

struct OnceVertexOut {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) @interpolate(flat) material: u32,
    @location(5) motion_now: vec4<f32>,
    @location(6) motion_prev: vec4<f32>,
    @location(7) local: vec3<f32>,
    @location(8) object_normal: vec3<f32>,
    @location(9) @interpolate(flat) axis_x: vec3<f32>,
    @location(10) @interpolate(flat) axis_y: vec3<f32>,
    @location(11) @interpolate(flat) axis_z: vec3<f32>,
    @location(12) @interpolate(flat) fade: f32,
    // Snow a bone plant holds here (`vertex_snow`), as the scene pass's vertices carry it.
    @location(13) snow: f32,
    // The instance's number in its draw plus one (`instance_index`; 0 for the clusters), which
    // the depth step writes into the motion target (`slot_mark`).
    @location(14) @interpolate(flat) slot: u32,
};

@vertex
fn vs_once(
    in: VertexIn,
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) instance: u32,
) -> OnceVertexOut {
    return once_main(in, vertex, instance);
}

fn once_main(in: VertexIn, vertex: u32, instance: u32) -> OnceVertexOut {
    let p = prepass_vertex(in, vertex);
    var out = once_vertex(p, vertex_snow(in, p.rel));
    out.slot = instance + 1u;
    return out;
}

// `trial_cut_more::MESHES_SEEN_ONLY`: the instances found in the picture after the depth step,
// by their number plus one (mesh_seen.wgsl); the first word is 1 when the marks are this
// frame's (0: draw every instance).
@group(1) @binding(3) var<storage, read> seen_slots: array<u32>;

// Instances numbered from here on are not written into the motion target (`slot_mark`): its
// two half floats hold whole numbers below 2048 exactly, 22 bits.
const SLOT_LIMIT: u32 = 4194304u;

// The material step's vertex program (`fs_once_early`): an instance the depth step drew but
// that has no pixel in view is placed off screen with nothing worked out. Its triangles would
// have found no pixel of equal depth.
@vertex
fn vs_once_seen(
    in: VertexIn,
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) instance: u32,
) -> OnceVertexOut {
    let slot = instance + 1u;
    if (seen_slots[0] != 0u && slot < SLOT_LIMIT && slot < arrayLength(&seen_slots)
        && seen_slots[slot] == 0u) {
        var out: OnceVertexOut;
        out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return out;
    }
    return once_main(in, vertex, instance);
}

// What the depth step writes into the motion target at the pixels it draws: the instance's
// number plus one in two half floats, 11 bits each (0: none). The material step writes the
// real motion over it wherever the instance stays in view, and whatever is drawn nearer
// writes its own.
fn slot_mark(slot: u32) -> vec2<f32> {
    if (slot >= SLOT_LIMIT) {
        return vec2<f32>(0.0);
    }
    return vec2<f32>(f32(slot & 2047u), f32(slot >> 11u));
}

struct DepthMark {
    @location(1) motion: vec2<f32>,
};

// The prepass's vertex with the snow it holds (shared with the virtual geometry path,
// cluster.wgsl).
fn once_vertex(p: PrepassVertexOut, snow: f32) -> OnceVertexOut {
    var out: OnceVertexOut;
    out.clip = p.clip;
    out.rel = p.rel;
    out.normal = p.normal;
    out.uv = p.uv;
    out.color = p.color;
    out.material = p.material;
    out.motion_now = p.motion_now;
    out.motion_prev = p.motion_prev;
    out.local = p.local;
    out.object_normal = p.object_normal;
    out.axis_x = p.axis_x;
    out.axis_y = p.axis_y;
    out.axis_z = p.axis_z;
    out.fade = p.fade;
    out.snow = snow;
    return out;
}

// The prepass's two targets, then the stored material (`FORMATS`, mesh_once.rs).
struct OnceOutput {
    @location(0) normal: vec4<f32>,
    @location(1) motion: vec2<f32>,
    // Albedo, occlusion.
    @location(2) albedo: vec4<f32>,
    // Emissive light (pre-exposed), parallax self-shadowing toward the sun.
    @location(3) emissive: vec4<f32>,
    // The smooth normal and the side in view, octahedral.
    @location(4) normals: vec4<f32>,
    // Metallic, subsurface, reflectance, alpha.
    @location(5) surface: vec4<f32>,
    // The depth drawn here, and the kind of surface: 1 lit, 2 a thin sheet, 3 unlit (0: none).
    @location(6) depth: vec2<f32>,
};

@fragment
fn fs_once(in: OnceVertexOut, @builtin(front_facing) front: bool) -> OnceOutput {
    return once_fragment(in, front, true);
}

// `trial_cut::MESHES_DEPTH_FIRST`: the shared prepass draws the meshes' depth first
// (`fs_once_depth`) and their own pass then their material where the depth is equal, with the
// test before the program (`fs_main_early` says why), so the material is worked out for the
// layer in view only, not for every layer drawn. The depth step alone decides where an
// alpha-tested material has its holes: no alpha test here, or a pixel the two disagree on by
// rounding would keep its depth and get no material.
@fragment @early_depth_test(force)
fn fs_once_early(in: OnceVertexOut, @builtin(front_facing) front: bool) -> OnceOutput {
    return once_fragment(in, front, false);
}

// Depth only (the pass's color targets are not written): what `fs_once` discards is discarded
// here, so the depth laid down is the depth `fs_once` would have left. Only alpha-tested
// materials read anything for that, and only their base color (`evaluate_material_with`):
// they come here with `trial_cut::MESHES_HOLES_FIRST`, so that leaves and other cut-outs,
// too, get their whole material for the layer in view only.
@fragment
fn fs_once_depth(in: OnceVertexOut, @builtin(front_facing) front: bool) -> DepthMark {
    if (clip_plane_distance(in.rel) < 0.0) {
        discard;
    }
    // Dithered out after the material is sampled (`dither_keeps`).
    let kept = dither_keeps(in.fade, in.clip.xy);
    let mat = materials[in.material];
    var hole = false;
    if ((mat.flags.x & 15u) == 1u) {
        let si = SurfaceIn(in.rel, in.normal, in.uv, in.color, in.material, in.local,
            in.object_normal, mat3x3<f32>(in.axis_x, in.axis_y, in.axis_z), front, in.snow);
        let m = evaluate_material_with(si, false, true);
        hole = m.base.a < mat.params.w;
    }
    if (!kept || hole) {
        discard;
    }
    return DepthMark(slot_mark(in.slot));
}

// The depth step of a batch whose material has no holes (not alpha-tested): what
// `vs_once` places, the same position to the bit (`vertex_placed`, `@invariant`), and nothing
// else. `vs_once` works the wind out twice (this frame's and last frame's, for the motion),
// and the snow, the surface's axes and its colour, which the depth needs none of: the forest's
// depth step is vertex work (17 Nov 2026, PC). An alpha-tested batch takes
// `vs_once_depth_holes` and `fs_once_depth`, whose holes need the material.
struct DepthVertexOut {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) @interpolate(flat) fade: f32,
    @location(2) @interpolate(flat) slot: u32,
};

@vertex
fn vs_once_depth(in: VertexIn, @builtin(instance_index) instance: u32) -> DepthVertexOut {
    let rel = vertex_placed(in).rel;
    var out: DepthVertexOut;
    out.clip = frame.view_proj * vec4<f32>(rel, 1.0);
    out.rel = rel;
    out.fade = in.n0.w;
    out.slot = instance + 1u;
    return out;
}

// The depth step of an alpha-tested batch: what `fs_once_depth` reads to find the holes, as
// `vs_once` gives it (the same `vertex_placed`, the same surface inputs), and not last frame's
// place nor the motion, which the depth step never writes. For a bone plant that is half its
// wind (`vertex_plant` with last frame's air), and leaves are the forest's alpha-tested batches.
@vertex
fn vs_once_depth_holes(in: VertexIn, @builtin(instance_index) instance: u32) -> OnceVertexOut {
    let placed = vertex_placed(in);
    var out: OnceVertexOut;
    out.clip = frame.view_proj * vec4<f32>(placed.rel, 1.0);
    out.rel = placed.rel;
    out.normal = placed.normal;
    out.uv = in.uv;
    out.color = placed.color;
    out.material = in.extra.x;
    out.local = vertex_local(in);
    out.object_normal = vertex_object_normal(in);
    out.axis_x = vertex_axis(in, 0u);
    out.axis_y = vertex_axis(in, 1u);
    out.axis_z = vertex_axis(in, 2u);
    out.fade = in.n0.w;
    out.snow = vertex_snow(in, placed.rel);
    out.slot = instance + 1u;
    return out;
}

// `fs_once_depth` for a material without holes: the mirror's clip plane and the dither.
@fragment
fn fs_once_depth_solid(in: DepthVertexOut) -> DepthMark {
    if (clip_plane_distance(in.rel) < 0.0) {
        discard;
    }
    if (!dither_keeps(in.fade, in.clip.xy)) {
        discard;
    }
    return DepthMark(slot_mark(in.slot));
}

// `holes`: alpha-tested materials are tested here (not when a depth step has done it).
fn once_fragment(in: OnceVertexOut, front: bool, holes: bool) -> OnceOutput {
    if (clip_plane_distance(in.rel) < 0.0) {
        discard;
    }
    // Dithered out after the material is sampled (`dither_keeps`).
    let kept = dither_keeps(in.fade, in.clip.xy);
    let mat = materials[in.material];
    let flags = mat.flags.x;
    vt_feedback_on = vt_feedback_pixel(in.clip.xy);
    let si = SurfaceIn(in.rel, in.normal, in.uv, in.color, in.material, in.local, in.object_normal,
        mat3x3<f32>(in.axis_x, in.axis_y, in.axis_z), front, in.snow);
    let m = evaluate_material(si, true);
    if (!kept || (holes && (flags & 15u) == 1u && m.base.a < mat.params.w)) {
        discard;
    }
    var basic = prepass_output(m.normal, m.roughness, in.motion_now, in.motion_prev);
    if (m.thin) {
        basic.normal.w = PREPASS_THIN;
    }
    basic.normal.w = prepass_sway_mark(basic.normal.w, mat.params2.y > 0.0);
    var out: OnceOutput;
    out.normal = basic.normal;
    out.motion = basic.motion;
    out.albedo = vec4<f32>(m.albedo, m.occlusion);
    out.emissive = vec4<f32>(pre_expose(m.emissive), m.sun);
    out.normals = vec4<f32>(oct_encode(m.smooth_normal), oct_encode(m.face));
    out.surface = vec4<f32>(m.metallic, m.subsurface, mat.params.z, m.base.a);
    var kind = 1.0;
    if ((flags & 16u) != 0u) {
        kind = 3.0;
    } else if (m.thin) {
        kind = 2.0;
    }
    out.depth = vec2<f32>(in.clip.z, kind);
    return out;
}
