// Terrain patches (engine_terrain). Requires lib_types + lib_frame.
//
// Which ground is where comes from climate (moisture, temperature, altitude, slope) and
// painted layers; each ground material (grass, forest floor, soil, rock, sand, gravel,
// concrete) is a baked texture (materials.rs) whose detail multiplies the planet palette's
// color, blended by height so stones and blades poke through their neighbors. Rock is
// projected on three axes at two scales. Weather adds snow and mud that fill the low spots
// first, wetness, puddles with rain ripples; footprints and tracks come from the
// deformation grid as normals, occlusion and, on fine patches, a small vertex offset. Open
// sea is shaded as water.

// Must match `PlanetGpu` in render.rs.
struct PlanetGpu {
    rot: array<vec4<f32>, 3>,       // columns of terrain-local -> world rotation
    center: vec4<f32>,              // terrain origin relative to the camera, base radius
    colors: array<vec4<f32>, 10>,   // lush, dry, soil, rock, sand, snow, dark, ocean, mud, concrete
    params: vec4<f32>,              // snow below °C, rock slope, vegetation (0/1), ocean surface (0/1)
    params2: vec4<f32>,             // sphere (0/1), crater density, largest crater radius, crater seed
    motion: vec4<f32>,              // how far the terrain moved in the world since last frame
    params3: vec4<f32>,             // regolith scattering (0..1), rayed craters, young areas, smallest crater radius
    rays: array<vec4<f32>, 8>,      // rayed craters: center (planet-local unit direction), radius on the ground (m)
    young: array<vec4<f32>, 12>,    // young ground: middle (planet-local direction) × youth, angular radius
    params4: vec4<f32>,             // night lights (0..1), lamp page handoff distance (m), lava glow (cd/m²), melt latitude (rad)
    far: vec4<f32>,                 // far look: map layer (−1 none), near tint; locked to its star (0/1); shore mats 0..1
    far_mean: vec4<f32>,            // far look: mean linear albedo (unused); farmland 0..1
};

// Must match `MapsGpu` in render.rs.
struct Maps {
    deform: vec4<f32>,   // origin x/z relative to the camera, cell size, cells per side
    surface: vec4<f32>,  // origin x/z relative to the camera, cell size, cells per side
    flags: vec4<f32>,    // deformation on, surface layers on, LOD debug colors
    far: vec4<f32>,      // wetness, puddles, snow depth, scorch beyond the surface layers' grid
    wear_origin: vec4<f32>, // worn paths window: corner relative to the camera, cell size
    wear_u: vec4<f32>,      // the window's column axis, cells per side
    wear_v: vec4<f32>,      // the window's row axis, 1 when paths are drawn
    wear_far: vec4<f32>,    // the coarse window: corner relative to the camera, cell size
    paint_origin: vec4<f32>, // paint map: texel (0, 0) center relative to the camera, texel size
    paint_u: vec4<f32>,      // its column axis, texels per side
    paint_v: vec4<f32>,      // its row axis, 1 when there is a map
    paint_up: vec4<f32>,     // the home spot's up
    deform_base: vec4<f32>,  // the deformation window's start in its texture: share, cells
    surface_base: vec4<f32>, // the surface layers grid's start in its texture (it wraps): share
    track_origin: vec4<f32>, // roads' map (paint_tex layer 2): texel (0, 0) center relative to the camera, texel size
    track_u: vec4<f32>,      // its column axis, texels per side
    track_v: vec4<f32>,      // its row axis, 1 when there is a map
};

const C_LUSH: u32 = 0u;
const C_DRY: u32 = 1u;
const C_SOIL: u32 = 2u;
const C_ROCK: u32 = 3u;
const C_SAND: u32 = 4u;
const C_SNOW: u32 = 5u;
const C_DARK: u32 = 6u;
const C_OCEAN: u32 = 7u;
const C_MUD: u32 = 8u;
const C_CONCRETE: u32 = 9u;

@group(1) @binding(0) var<storage, read> planets: array<PlanetGpu>;
@group(1) @binding(1) var<uniform> maps: Maps;
@group(1) @binding(2) var deform_tex: texture_2d<f32>;   // r: print depth (m, + down), g: grass flattened 0..1
@group(1) @binding(3) var surface_tex: texture_2d<f32>;  // wetness, puddle depth (m), snow depth (m), scorch
@group(1) @binding(4) var map_sampler: sampler;
// The two newest prints reaching each deformation cell (slot + 1, 0 = none), and their shapes:
// the grid's 4 cm cells only carry a print's depth, the shader draws its outline and tread.
@group(1) @binding(11) var print_ids: texture_2d<u32>;
// Must match `PrintGpu` in render.rs.
struct Print {
    at: vec4<f32>,    // center relative to the deformation grid's corner (x/z), forward (x/z)
    size: vec4<f32>,  // half width, half length, depth (m), rim share
    info: vec4<f32>,  // grid depth at the center when pressed, contact kind, cell kind, unused
};
@group(1) @binding(12) var<storage, read> prints: array<Print>;
// Planets' looks from afar (far_look.rs): sRGB albedo, glowing melt in alpha; a layer each.
@group(1) @binding(13) var far_tex: texture_2d_array<f32>;
// The hand-made ground's paint map (`paint_map.rs`): layer 0 = paint layer / 255, weight,
// tint amount, painted; layer 1 = sqrt of the tint's linear color.
@group(1) @binding(14) var paint_tex: texture_2d_array<f32>;

// Cut-outs near the camera (cutout.rs): boxes of open space where the ground is cut away.
// Must match `CutsGpu` in render.rs (and `Cuts` in terrain_shadow.wgsl): for each box three
// rows taking a camera-relative point into the box's frame, the box the unit cube.
struct Cuts {
    count: vec4<u32>,
    rows: array<vec4<f32>, 96>,
};
@group(1) @binding(15) var<uniform> cuts: Cuts;

// Is the camera-relative point `rel` in a cut-out?
fn in_cut(rel: vec3<f32>) -> bool {
    let p = vec4<f32>(rel, 1.0);
    for (var i = 0u; i < cuts.count.x; i++) {
        let q = abs(vec3<f32>(
            dot(cuts.rows[i * 3u], p),
            dot(cuts.rows[i * 3u + 1u], p),
            dot(cuts.rows[i * 3u + 2u], p),
        ));
        if (all(q < vec3<f32>(1.0))) {
            return true;
        }
    }
    return false;
}

// Must match `MaterialsGpu` in render.rs.
struct Materials {
    info: array<vec4<f32>, 30>,  // per layer: (mean albedo, tile m), (mean roughness, mean occlusion, height m, 0)
    flags: vec4<f32>,            // textures ready
};
@group(1) @binding(5) var<uniform> mats: Materials;
// The night glow of the world's own lamps: one page per patch with lamps under it (lights.rs).
@group(1) @binding(10) var night_tex: texture_2d_array<f32>;
@group(1) @binding(6) var mat_albedo: texture_2d_array<f32>;  // sRGB albedo, height in alpha
@group(1) @binding(7) var mat_normal: texture_2d_array<f32>;  // normal xy, roughness, occlusion
@group(1) @binding(8) var mat_sampler: sampler;
@group(1) @binding(9) var wear_tex: texture_2d_array<f32>;  // r: path wear 0..1 (wear.rs); layer 1: share of bare path in 4× coarser cells

// Ground materials (`materials::GroundMaterial`).
const M_GRASS: u32 = 0u;
const M_FOREST: u32 = 1u;
const M_SOIL: u32 = 2u;
const M_MUD: u32 = 3u;
const M_ROCK: u32 = 4u;
const M_SNOW: u32 = 5u;
const M_SAND: u32 = 6u;
const M_GRAVEL: u32 = 7u;
const M_CONCRETE: u32 = 8u;
const MAT_COUNT: u32 = 9u;
// Scan variants (layers 9.., `materials::GroundMaterial::class`): a class draws one of these
// instead of its own layer where the ground calls for it. Without its scan a variant is a copy
// of its class, so the swap shows nothing.
const L_NEEDLES: u32 = 9u;   // forest floor under conifers
const L_MOSS: u32 = 10u;     // grass in wet, shaded hollows
const L_LAYERED: u32 = 11u;  // rock on bedded cliffs
const L_SCREE: u32 = 12u;    // gravel below cliffs and on alpine slopes
const L_COBBLE: u32 = 13u;   // soil on river banks
const L_WET_SAND: u32 = 14u; // sand along the waterline
const NO_LAYER: u32 = 99u;

fn variant_layer(i: u32) -> u32 {
    switch (i) {
        case 0u: { return L_MOSS; }
        case 1u: { return L_NEEDLES; }
        case 2u: { return L_COBBLE; }
        case 4u: { return L_LAYERED; }
        case 6u: { return L_WET_SAND; }
        case 7u: { return L_SCREE; }
        default: { return NO_LAYER; }
    }
}

// Each class's share of its variant at this pixel, 0..1 (set in `fs_main` before sampling).
var<private> mat_variant: array<f32, 9>;

// The layer a class mostly draws from here.
fn layer_of(i: u32) -> u32 {
    let v = variant_layer(i);
    return select(i, v, v != NO_LAYER && mat_variant[i] > 0.5);
}

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) altitude: f32,
    @location(3) climate: vec4<f32>,   // moisture, temperature (-130..60 °C), mare, flags/255
    // Weights of the painted layers 1..10 (mud, snow, sand, dirt, grass, rock, concrete, ash,
    // gravel, leaves), regional variety, local patches.
    @location(4) paint_a: vec4<f32>,
    @location(9) paint_b: vec4<f32>,
    @location(10) paint_c: vec4<f32>,
    @location(5) origin: vec3<f32>,
    @location(6) planet: u32,
    @location(7) lod: vec4<f32>,       // vertex spacing (m), level
    @location(8) tint: vec4<f32>,      // hand-made ground tint: sqrt(color), amount
    @location(11) river: vec4<f32>,    // river and lake water (0..1), lake share, river banks, spare
    @location(12) night: vec4<f32>,    // night glow page: face corner a, b, edge, layer·8 + face (−1 none)
    @location(13) parent_normal: vec2<f32>,  // the parent patch's normal here, octahedral
    @location(14) water_above: f32,    // the river's or lake's surface above the ground (m)
};

// `@invariant` keeps the prepass and the scene pass depths bit-identical.
struct VertexOut {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) up: vec3<f32>,
    @location(3) climate: vec4<f32>,      // moisture, temperature °C, mare, altitude (m)
    @location(4) ocean_paint: vec4<f32>,  // ocean flag, paint weight, regional variety, local patches (0..1)
    @location(5) @interpolate(flat) planet: u32,
    // Vertex spacing (m) and level, both continuous (morphing toward the parent's as the
    // geometry does), convexity (-1 gully .. +1 crest), morph 0..1.
    @location(6) lod: vec4<f32>,
    @location(7) tint: vec4<f32>,         // linear color, amount
    // Painted layer weights (see `VertexIn`), interpolated: painted areas meet smoothly
    // instead of in triangle steps.
    @location(8) paint_a: vec4<f32>,
    @location(9) paint_b: vec4<f32>,
    @location(10) paint_c: vec2<f32>,
    @location(11) water: vec3<f32>,       // river and lake water, lake share, river banks
    @location(12) @interpolate(flat) night: vec4<f32>,  // see `VertexIn`
};

// Geomorph offsets are stored in vertex spacings (`chunk::MORPH_RANGE`).
const MORPH_RANGE: f32 = 16.0;

fn planet_rot(p: PlanetGpu) -> mat3x3<f32> {
    return mat3x3<f32>(p.rot[0].xyz, p.rot[1].xyz, p.rot[2].xyz);
}

fn planet_up(p: PlanetGpu, rel: vec3<f32>) -> vec3<f32> {
    if (p.params2.x > 0.5) {
        return normalize(rel - p.center.xyz);
    }
    return p.rot[1].xyz;
}

// Window coordinates (0..1 across the deformation grid's window) of a camera-relative point.
fn deform_uv(rel: vec3<f32>) -> vec2<f32> {
    return (rel.xz - maps.deform.xy) / (maps.deform.z * maps.deform.w);
}

// Where window coordinates are in the deformation textures: the window wraps around in them
// (the sampler repeats, so filtering across the wrap is seamless).
fn deform_st(uv: vec2<f32>) -> vec2<f32> {
    return uv + maps.deform_base.xy;
}

fn ellipse_d(u: f32, v: f32, cu: f32, cv: f32, ru: f32, rv: f32) -> f32 {
    return length(vec2<f32>((u - cu) / ru, (v - cv) / rv));
}

// Distance-like measure from a print's middle (u, v ∈ [−1, 1], v forward): below 1 inside,
// 1 at its wall. Matches `shape_distance` in deform.rs.
fn print_distance(contact: u32, u: f32, v: f32) -> f32 {
    switch contact {
        case 0u: {
            let heel = ellipse_d(u, v, 0.0, -0.6, 0.82, 0.42);
            let fore = ellipse_d(u, v, 0.05, 0.35, 1.0, 0.64);
            let arch = ellipse_d(u, v, 0.08, -0.12, 0.74, 0.52);
            return min(min(heel, fore), arch);
        }
        case 1u: {
            var d = ellipse_d(u, v, 0.0, -0.35, 0.6, 0.45);
            d = min(d, ellipse_d(u, v, -0.62, 0.35, 0.24, 0.26));
            d = min(d, ellipse_d(u, v, -0.22, 0.62, 0.24, 0.26));
            d = min(d, ellipse_d(u, v, 0.22, 0.62, 0.24, 0.26));
            return min(d, ellipse_d(u, v, 0.62, 0.35, 0.24, 0.26));
        }
        case 2u: {
            let notch = ellipse_d(u, v, 0.0, -0.75, 0.3, 0.55);
            return select(ellipse_d(u, v, 0.0, 0.0, 1.0, 1.0), 1.0 + (1.0 - notch) * 0.5, notch < 1.0);
        }
        case 3u, 4u: {
            let u2 = u * u;
            let v2 = v * v;
            return pow(max(u2 * u2 * u2 + v2 * v2 * v2, 1e-12), 1.0 / 6.0);
        }
        default: {
            return length(vec2<f32>(u, v));
        }
    }
}

// Where a sole's lugs (boots), a tire's chevrons or a track's cleats pressed (1) and the gaps
// between them, at a point x (across) and y (along) meters from the print's middle.
fn print_tread(contact: u32, x: f32, y: f32, half_l: f32) -> f32 {
    switch contact {
        case 0u: {
            let v = y / half_l;
            // Forefoot: chevron lugs about 1.6 cm apart split by a center groove; heel: bars.
            let fore = smoothstep(0.1, 0.2, fract((y + abs(x) * 0.6) / 0.016)) * (1.0 - smoothstep(0.55, 0.65, fract((y + abs(x) * 0.6) / 0.016)))
                * smoothstep(0.003, 0.005, abs(x - 0.004));
            let heel = smoothstep(0.1, 0.2, fract(y / 0.013)) * (1.0 - smoothstep(0.6, 0.7, fract(y / 0.013)));
            let in_heel = 1.0 - smoothstep(-0.42, -0.34, v);
            let in_fore = smoothstep(-0.12, -0.04, v);
            return fore * in_fore + heel * in_heel;
        }
        case 3u: {
            let p = y * 40.0 + abs(x) * 25.0;
            return smoothstep(0.3, 0.6, abs(sin(p * 3.14159)));
        }
        case 4u: {
            return smoothstep(0.6, 0.8, abs(sin(y * 12.0 * 3.14159)));
        }
        default: {
            return 1.0;
        }
    }
}

// One print at grid point g: (pressed depth m, rim height m, inside 0..1, reach 0..1).
// `amp` its depth now, `relief` how much shallower the tread's gaps are (m).
fn print_one(i: u32, g: vec2<f32>, amp: f32, relief: f32) -> vec4<f32> {
    let p = prints[i];
    let rel = g - p.at.xy;
    let side = vec2<f32>(p.at.w, -p.at.z);
    let x = dot(rel, side);
    let y = dot(rel, p.at.zw);
    let contact = u32(p.info.y + 0.5);
    let d = print_distance(contact, x / p.size.x, y / p.size.y);
    let inside = 1.0 - smoothstep(0.82, 1.0, d);
    let edge = select(0.0, (1.0 - smoothstep(1.0, 1.7, d)) * smoothstep(0.9, 1.08, d), d >= 1.0);
    var press = amp * inside;
    if (contact == 0u) {
        // The arch barely touches.
        press *= 1.0 - 0.35 * (1.0 - smoothstep(0.08, 0.22, abs(y / p.size.y + 0.2)));
    }
    if (relief > 0.0 && inside > 0.0) {
        // Wheels' tread runs on along the rut (its prints overlap), soles' is their own.
        let ty = select(y, dot(g, p.at.zw), contact == 3u || contact == 4u);
        press -= relief * inside * (1.0 - print_tread(contact, x, ty, p.size.y));
    }
    return vec4<f32>(press, amp * p.size.w * edge, inside, 1.0 - smoothstep(2.2, 2.8, d));
}

// The newest two prints at grid point g: (depth m, + down; inside 0..1; rim 0..1; reach 0..1).
fn prints_at(ids: vec2<u32>, g: vec2<f32>, amp: vec2<f32>, relief: vec2<f32>) -> vec4<f32> {
    var a = vec4<f32>(0.0);
    if (ids.x != 0u) { a = print_one(ids.x - 1u, g, amp.x, relief.x); }
    if (ids.y != 0u) {
        let b = print_one(ids.y - 1u, g, amp.y, relief.y);
        a = vec4<f32>(max(a.x, b.x), max(a.y, b.y), max(a.z, b.z), max(a.w, b.w));
    }
    let amp_max = max(max(amp.x, amp.y), 1e-5);
    return vec4<f32>(a.x - a.y * (1.0 - a.z), a.z, saturate(a.y / amp_max) * (1.0 - a.z), a.w);
}

fn surface_uv(rel: vec3<f32>) -> vec2<f32> {
    let dims = vec2<f32>(textureDimensions(surface_tex));
    return (rel.xz - maps.surface.xy) / (maps.surface.z * dims);
}

// How worn the ground is at a camera-relative point, 0 untouched .. 1 a well-worn path, from
// the window of paths around the camera. Beyond it (fading over its outer cells), from the
// coarse window: there a cell's share of bare path stands in, as the wear that shows that
// much bare ground (a path is far narrower than a pixel there).
fn path_wear(rel: vec3<f32>) -> f32 {
    if (maps.wear_v.w < 0.5) {
        return 0.0;
    }
    let up = cross(maps.wear_u.xyz, maps.wear_v.xyz);
    let d = rel - maps.wear_origin.xyz;
    // (Only near the ground the paths lie on: the plane runs on under other planets.)
    if (abs(dot(d, up)) > 600.0) {
        return 0.0;
    }
    let uv = vec2<f32>(dot(d, maps.wear_u.xyz), dot(d, maps.wear_v.xyz)) / (maps.wear_origin.w * maps.wear_u.w);
    let edge = min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y));
    let near_in = smoothstep(0.0, 0.03, edge);
    var near = 0.0;
    if (near_in > 0.0) {
        near = textureSampleLevel(wear_tex, map_sampler, uv, 0, 0.0).r;
    }
    if (near_in >= 1.0) {
        return near;
    }
    let df = rel - maps.wear_far.xyz;
    let fuv = vec2<f32>(dot(df, maps.wear_u.xyz), dot(df, maps.wear_v.xyz)) / (maps.wear_far.w * maps.wear_u.w);
    let fedge = min(min(fuv.x, fuv.y), min(1.0 - fuv.x, 1.0 - fuv.y));
    let bare = textureSampleLevel(wear_tex, map_sampler, fuv, 1, 0.0).r * smoothstep(0.0, 0.03, fedge);
    let far = select(0.0, 0.45 + 0.4 * bare, bare > 0.004);
    return mix(far, near, near_in);
}

fn inside01(uv: vec2<f32>) -> f32 {
    return select(0.0, 1.0, all(uv > vec2(0.002)) && all(uv < vec2(0.998)));
}

// Wetness, puddle depth, snow depth and scorch. The weather keeps them on a grid around the
// player; beyond it the ground is as wet and snowy as the open ground along the grid's rim
// (fading in over the grid's outer tenth), so rain and snow don't end at a square around the
// player.
fn surface_layers(rel: vec3<f32>) -> vec4<f32> {
    if (maps.flags.y < 0.5) {
        return vec4<f32>(frame.weather.x, 0.0, frame.weather.y * 0.1, 0.0);
    }
    let uv = surface_uv(rel);
    let edge = min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y));
    // The texture wraps around (render.rs `SurfaceUpload`; the sampler repeats).
    let grid = textureSampleLevel(surface_tex, map_sampler, uv + maps.surface_base.xy, 0.0);
    return mix(maps.far, grid, smoothstep(0.0, 0.1, edge));
}

// Value noise whose lattice repeats every `period` cells. Detail patterns are built on
// `tiling_pos` (world position minus a 4096 m camera tile), so with frequencies that are powers
// of two the pattern stays put when the camera crosses a tile boundary.
fn pnoise3(p: vec3<f32>, period: f32) -> f32 {
    if ((TERRAIN_OFF & 512u) != 0u) { cost.y += 1.0; }
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let i0 = i - period * floor(i / period);
    let i1 = (i0 + 1.0) - period * floor((i0 + 1.0) / period);
    let a = mix(mix(hash13(vec3(i0.x, i0.y, i0.z)), hash13(vec3(i1.x, i0.y, i0.z)), u.x),
                mix(hash13(vec3(i0.x, i1.y, i0.z)), hash13(vec3(i1.x, i1.y, i0.z)), u.x), u.y);
    let b = mix(mix(hash13(vec3(i0.x, i0.y, i1.z)), hash13(vec3(i1.x, i0.y, i1.z)), u.x),
                mix(hash13(vec3(i0.x, i1.y, i1.z)), hash13(vec3(i1.x, i1.y, i1.z)), u.x), u.y);
    return mix(a, b, u.z);
}

// `pnoise3` with its own lattice period per axis, for patterns stretched along one axis.
fn pnoise3v(p: vec3<f32>, period: vec3<f32>) -> f32 {
    if ((TERRAIN_OFF & 512u) != 0u) { cost.y += 1.0; }
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let i0 = i - period * floor(i / period);
    let i1 = (i0 + 1.0) - period * floor((i0 + 1.0) / period);
    let a = mix(mix(hash13(vec3(i0.x, i0.y, i0.z)), hash13(vec3(i1.x, i0.y, i0.z)), u.x),
                mix(hash13(vec3(i0.x, i1.y, i0.z)), hash13(vec3(i1.x, i1.y, i0.z)), u.x), u.y);
    let b = mix(mix(hash13(vec3(i0.x, i0.y, i1.z)), hash13(vec3(i1.x, i0.y, i1.z)), u.x),
                mix(hash13(vec3(i0.x, i1.y, i1.z)), hash13(vec3(i1.x, i1.y, i1.z)), u.x), u.y);
    return mix(a, b, u.z);
}

// Wind-packed snow: low drifts and ridges stretched along the prevailing east-west wind,
// 16 m long and 4 m across down to a quarter of that. Height in meters (about ±10 cm).
// Slope of churned ground (sand and snow trampled by many feet): overlapping hollows and
// lumps a hand or two across, as a horizontal tilt to subtract from a normal.
fn churn_tilt(tp: vec3<f32>) -> vec3<f32> {
    let e = 0.05;
    let h = tile_fbm(tp, 5.0, 2);
    let hx = tile_fbm(tp + vec3<f32>(e, 0.0, 0.0), 5.0, 2);
    let hz = tile_fbm(tp + vec3<f32>(0.0, 0.0, e), 5.0, 2);
    return vec3<f32>(hx - h, 0.0, hz - h) / e * 0.04;
}

fn snow_drift(tp: vec3<f32>) -> f32 {
    var sum = 0.0;
    var amp = 0.06;
    var f = vec2<f32>(1.0 / 16.0, 1.0 / 4.0);
    for (var i = 0; i < 3; i++) {
        let q = vec3<f32>(tp.x * f.x, f32(i) * 17.0, tp.z * f.y);
        sum += amp * (pnoise3v(q, vec3<f32>(4096.0 * f.x, 4096.0, 4096.0 * f.y)) * 2.0 - 1.0);
        f *= 2.0;
        amp *= 0.5;
    }
    return sum;
}

// Cliff faces eroded into ribs and runnels along the fall line, 8 m and 32 m across and 16
// times as long (world y is up near the camera): the slope (world xyz) to tilt a rock face's
// normal by, so cliffs read as fluted, broken faces, not smooth clay.
fn rock_ribs(tp: vec3<f32>, pixel: f32) -> vec3<f32> {
    var g = vec3<f32>(0.0);
    var f = 1.0 / 8.0;
    var amp = 0.6;
    for (var o = 0; o < 2; o++) {
        let fade = 1.0 - smoothstep(0.15 / f, 0.4 / f, pixel);
        if (fade > 0.0) {
            let per = vec3<f32>(4096.0 * f, 256.0 * f, 4096.0 * f);
            let q = vec3<f32>(tp.x * f, tp.y * f / 16.0 + f32(o) * 5.0, tp.z * f);
            let e = 0.1;
            let h0 = pnoise3v(q, per);
            let hx = pnoise3v(q + vec3<f32>(e, 0.0, 0.0), per);
            let hz = pnoise3v(q + vec3<f32>(0.0, 0.0, e), per);
            g += vec3<f32>(hx - h0, 0.0, hz - h0) / e * amp * fade;
        }
        f *= 0.25;
        amp *= 1.6;
    }
    return g;
}

struct Crowns {
    cover: f32,        // the pixel's share of crown
    slope: vec2<f32>,  // the crown's slope there (x, z)
    tone: f32,         // per tree, 0..1
    shadow: f32,       // shade cast by the trees between it and the sun, 0..1
    crevice: f32,      // the dark hollows between the crown's leaf clumps, 0..1
};

// Tree crowns seen from above, for woods seen from a few dozen meters out (the foliage module
// draws the trees near the camera): one tree per 8 m cell, set off at random, with a crown of
// random size and height, standing in groups. A tree stands with probability `density`, so
// woods thin out tree by tree at their edges and close their canopy inside. Each crown casts
// a shadow away from the sun (`to_sun`, world) onto the gaps and crowns beside it.
fn crowns(tp: vec3<f32>, density: f32, conifer: f32, pixel: f32, to_sun: vec3<f32>) -> Crowns {
    let cell = 8.0;
    let p = tp.xz / cell;
    let base = floor(p);
    // Shadows fall a crown's height (about half a cell above the gaps) away from the sun.
    let sun_xz = to_sun.xz / max(length(to_sun.xz), 1e-4);
    let reach = clamp(0.5 * length(to_sun.xz) / max(to_sun.y, 0.05), 0.0, 1.0);
    let sun_up = smoothstep(0.0, 0.15, to_sun.y);
    var top = -1.0;
    var cr: Crowns;
    cr.slope = vec2<f32>(0.0);
    cr.tone = 0.5;
    var shade: array<f32, 9>;
    var win = 0;
    var n = 0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            shade[n] = 0.0;
            // Cells wrap with the 4096 m tile, so the trees stay put when the camera crosses one.
            let c = base + vec2<f32>(f32(i), f32(j));
            let k = c - floor(c / 512.0) * 512.0;
            let h = vec3<f32>(hash13(vec3<f32>(k, 3.1)), hash13(vec3<f32>(k, 7.7)), hash13(vec3<f32>(k, 12.9)));
            // Groups of trees a few dozen meters across, clearings between them.
            let group = pnoise3(vec3<f32>(k.x * 0.25, 5.0, k.y * 0.25), 128.0) - 0.5;
            if (h.z < density + group * 0.5 * density * (1.0 - density) * 4.0) {
                // Young trees to broad old ones (a few meters to over 11 m across).
                let size = hash13(vec3<f32>(k, 19.3));
                let tone = hash13(vec3<f32>(k, 29.5));
                // Spruces (most trees in the cold): narrow, pointed cones with a star of
                // branches, casting long shadows.
                let spruce = tone < spruce_share(conifer);
                let r = mix(0.22, 0.74, size * size * (3.0 - 2.0 * size)) * mix(0.8, 1.0, density) * select(1.0, 0.6, spruce);
                let center = c + 0.1 + h.xy * 0.8;
                let o = (p - center) / r;
                // Lumpy outlines: a few big boughs bulge out of each crown.
                let ang = atan2(o.y, o.x);
                let lobes = select(1.0 + 0.16 * sin(ang * 5.0 + h.x * 6.28) + 0.09 * sin(ang * 3.0 + h.y * 6.28),
                    1.0 + 0.2 * abs(sin(ang * 4.0 + h.x * 6.28)) - 0.1, spruce);
                let d2 = dot(o, o) / (lobes * lobes);
                // Taller trees hide the edges of the crowns next to them.
                let rise = mix(0.8, 1.0, hash13(vec3<f32>(k, 23.9)));
                let t = select(1.0 - d2, 1.0 - sqrt(d2), spruce) * rise;
                if (t > top) {
                    top = t;
                    win = n;
                    cr.slope = select(o / sqrt(max(1.0 - d2, 0.09)), o * 1.4 / max(sqrt(d2), 0.15), spruce);
                    cr.tone = tone;
                }
                let s = (p - (center - sun_xz * reach * select(1.0, 2.2, spruce))) / r;
                shade[n] = 1.0 - smoothstep(0.6, 1.0, dot(s, s));
            }
            n++;
        }
    }
    var shadow = 0.0;
    for (var m = 0; m < 9; m++) {
        if (m != win) {
            shadow = max(shadow, shade[m]);
        }
    }
    // Up close a crown is a heap of leaf clumps (about 2 m across) with dark hollows between
    // them, and its outline is lumpy.
    cr.crevice = 0.0;
    let fine = 1.0 - smoothstep(0.25, 1.0, pixel);
    if (fine > 0.0 && top > -0.4) {
        let q = tp.xz * 0.5;
        let qb = floor(q);
        var ct = -1.0;
        var cs = vec2<f32>(0.0);
        for (var j = -1; j <= 1; j++) {
            for (var i = -1; i <= 1; i++) {
                let c = qb + vec2<f32>(f32(i), f32(j));
                let k = c - floor(c / 2048.0) * 2048.0;
                let o = (q - (c + 0.15 + vec2<f32>(hash13(vec3<f32>(k, 41.1)), hash13(vec3<f32>(k, 43.7))) * 0.7)) / 0.8;
                let t = 1.0 - dot(o, o);
                if (t > ct) {
                    ct = t;
                    cs = o / sqrt(max(t, 0.09));
                }
            }
        }
        top += (ct - 0.3) * 0.35 * fine;
        cr.slope += cs * 0.5 * fine;
        cr.crevice = (1.0 - smoothstep(-0.2, 0.6, ct)) * fine;
    }
    // Anti-aliased crown edges; a crown's sunlit top stays out of its neighbors' shadow.
    let edge = pixel / (cell * 0.5);
    cr.cover = smoothstep(-edge, edge, top);
    cr.slope *= cr.cover;
    cr.shadow = shadow * sun_up * (1.0 - smoothstep(0.3, 0.9, top));
    return cr;
}

// Share of crowns that are spruces, for a woods' needle share (`conifer`).
fn spruce_share(conifer: f32) -> f32 {
    return mix(0.12, 0.92, conifer);
}

// Fractal sum of `pnoise3` on tiling coordinates, starting at `freq` cycles per meter (a power
// of two), doubling per octave. Returns about 0..1.
fn tile_fbm(tp: vec3<f32>, freq: f32, octaves: i32) -> f32 {
    if (shade_skip(SKIP_TERRAIN_NOISE)) { return 0.5; }
    var sum = 0.0;
    var amp = 0.5;
    var f = freq;
    for (var i = 0; i < octaves; i++) {
        sum += amp * pnoise3(tp * f + f32(i) * 17.0, 4096.0 * f);
        f *= 2.0;
        amp *= 0.5;
    }
    return sum / (1.0 - 2.0 * amp);
}

// Two fractal noises (0..1) over the planet's surface, from 64 km features down to a couple of
// pixels: per-pixel detail for views from high up, where vertices are kilometers apart.
fn far_noise(p: PlanetGpu, rel: vec3<f32>, pixel: f32) -> vec2<f32> {
    let local = transpose(planet_rot(p)) * (rel - p.center.xyz);
    let km = select(local, normalize(local) * p.center.w, p.params2.x > 0.5) * 0.001;
    let pixel_km = pixel * 0.001;
    var a = 0.0;
    var b = 0.0;
    var norm = 0.0;
    var amp = 0.5;
    var f = 1.0 / 64.0;
    for (var i = 0; i < 9; i++) {
        let keep = 1.0 - smoothstep(0.25, 0.5, f * pixel_km);
        // (Finer octaves are finer still.)
        if (keep <= 0.0) { break; }
        a += amp * keep * pnoise3(km * f + vec3(f32(i) * 7.1), 1.0e6);
        b += amp * keep * pnoise3(km * f + vec3(31.7 + f32(i) * 3.3), 1.0e6);
        norm += amp * keep;
        f *= 2.0;
        amp *= 0.55;
    }
    // Pixels wider than the coarsest features (along the limb of a planet seen from afar)
    // keep none of them: there the noise settles to its middle rather than to zero.
    return mix(vec2<f32>(0.5), vec2<f32>(a, b) / max(norm, 1e-4), saturate(norm * 4.0));
}

// Farmland seen from the air: fields in regions a few kilometers across (a village's or an
// estate's land), each region with its own field size and lay. Most regions are laid out in
// long strips across a few hundred meters (medium and large fields, 2.5-100 ha, Lesiv et al.
// 2019), split into fields of their own crops; field edges are grass margins or hedgerows, and
// tracks run between the regions. Coordinates are meters on the planet's cube face under the
// point (gnomonic), relative to the region's middle (f32 keeps half a meter there).
struct Fields {
    crop: f32,    // which crop, 0..1
    present: f32, // 0..1: whether the field is farmed (against the farmland's share)
    edge: f32,    // distance to the field's edge, meters
    track: f32,   // distance to the region's edge (a track or lane), meters
    rows: f32,    // across the field in meters, for the tramlines
    hedged: f32,  // 1 where fields are hedged (old enclosures)
}

const FIELD_REGION_M: f32 = 5000.0;

fn fields(p: PlanetGpu, rel: vec3<f32>) -> Fields {
    let local = transpose(planet_rot(p)) * (rel - p.center.xyz);
    let a = abs(local);
    var uv: vec2<f32>;
    var face: f32;
    if (a.x >= a.y && a.x >= a.z) {
        uv = local.yz / a.x;
        face = select(0.0, 1.0, local.x < 0.0);
    } else if (a.y >= a.z) {
        uv = local.xz / a.y;
        face = select(2.0, 3.0, local.y < 0.0);
    } else {
        uv = local.xy / a.z;
        face = select(4.0, 5.0, local.z < 0.0);
    }
    let m = uv * p.center.w;
    // The region: the nearest of jittered points a region apart, and how far its edge is.
    let rc = m / FIELD_REGION_M;
    let ic = floor(rc);
    var d1 = 1e9;
    var d2 = 1e9;
    var seed = vec2<f32>(0.0);
    var cell = vec2<f32>(0.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let c = ic + vec2<f32>(f32(i), f32(j));
            let s = c + 0.15 + 0.7 * vec2<f32>(hash13(vec3<f32>(c, face * 7.0 + 0.5)), hash13(vec3<f32>(c, face * 7.0 + 3.5)));
            let d = length(rc - s);
            if (d < d1) {
                d2 = d1;
                d1 = d;
                seed = s;
                cell = c;
            } else if (d < d2) {
                d2 = d;
            }
        }
    }
    let rh = hash13(vec3<f32>(cell, face * 7.0 + 5.5));
    let rh2 = hash13(vec3<f32>(cell.yx, face * 7.0 + 1.5));
    // The region's lay: one direction for its strips, and their width.
    let angle = rh * 3.14159265;
    let width = mix(110.0, 380.0, rh2 * rh2);
    let rel_m = m - seed * FIELD_REGION_M;
    let q = vec2<f32>(cos(angle) * rel_m.x + sin(angle) * rel_m.y, -sin(angle) * rel_m.x + cos(angle) * rel_m.y);
    // Strips side by side, each cut across into fields of its own length.
    let col_i = floor(q.x / width);
    let ch = hash13(vec3<f32>(col_i, rh * 913.0, 2.5));
    let len = width * mix(0.8, 3.2, ch);
    let along = q.y / len + hash13(vec3<f32>(col_i, rh * 913.0, 4.5));
    let row_j = floor(along);
    let fx = q.x / width - col_i;
    let fy = along - row_j;
    // Some fields are split down the middle between two crops.
    let split = select(0.0, step(0.5, fx) + 1.0, hash13(vec3<f32>(col_i, row_j, rh * 37.0 + 6.5)) < 0.3);
    var edge = min(min(fx, 1.0 - fx) * width, min(fy, 1.0 - fy) * len);
    if (split > 0.0) {
        edge = min(edge, abs(fx - 0.5) * width);
    }
    var out: Fields;
    out.crop = hash13(vec3<f32>(col_i * 3.0 + split, row_j, rh * 131.0 + 8.5));
    out.present = hash13(vec3<f32>(col_i * 3.0 + split, row_j, rh * 131.0 + 9.5));
    out.edge = edge;
    out.track = (d2 - d1) * 0.5 * FIELD_REGION_M;
    out.rows = q.x;
    out.hedged = step(0.62, 1.0 - rh2 + (rh - 0.5) * 0.3);
    return out;
}

// The planet's look from afar (far_look.rs) at planet-local direction `d`, filtered to the
// pixel's footprint: linear albedo, and in alpha where molten rock glows.
fn far_look(p: PlanetGpu, d: vec3<f32>, pixel: f32) -> vec4<f32> {
    let lat = asin(clamp(d.y, -1.0, 1.0));
    let lon = atan2(d.x, d.z);
    let uv = vec2<f32>(lon / 6.2831853 + 0.5, 0.5 - lat / 3.1415927);
    let size = vec2<f32>(textureDimensions(far_tex, 0));
    // Texels along the ground (east-west ones shrink toward the poles).
    let texel_m = 6.2831853 * p.center.w / size.x;
    let lod = log2(max(pixel / texel_m, 1.0));
    let v = clamp(uv.y, 0.5 / size.y, 1.0 - 0.5 / size.y);
    return textureSampleLevel(far_tex, mat_sampler, vec2<f32>(uv.x, v), i32(p.far.x), lod);
}

// How much of the far look the ground shows outright (0..1): all of it where a pixel spans
// kilometers, as from orbit, none below a few hundred meters.
fn far_look_weight(pixel: f32) -> f32 {
    return smoothstep(300.0, 3000.0, pixel);
}

// The latitude whose climate planet-local direction `d` has: on a world locked to its star ¾
// of the angle from the point under the star (+Z), as `Climate::climate_latitude` has it.
fn climate_latitude(p: PlanetGpu, d: vec3<f32>) -> f32 {
    if (p.far.z > 0.5) {
        return min(acos(clamp(d.z, -1.0, 1.0)) * 0.75, 1.5707964);
    }
    return asin(clamp(d.y, -1.0, 1.0));
}

// Where molten rock shows on a lava world (0..1): fissures between crust plates tens of meters
// across, rifts kilometers long where the coarse field crosses its middle, and pools of melt
// in the low ground and young plains. Hotter ground opens more of them. Where a pixel is
// wider than a fissure it takes the share of melt such ground has.
fn lava_melt(p: PlanetGpu, rel: vec3<f32>, tp: vec3<f32>, up: vec3<f32>, altitude: f32, mare: f32, pixel: f32) -> f32 {
    // Hot enough up to the melt latitude (the vertices' temperatures stop at 60 °C).
    let lat = climate_latitude(p, transpose(planet_rot(p)) * up);
    let melt_lat = p.params4.w;
    let heat = smoothstep(melt_lat + 0.08, melt_lat - 0.08, abs(lat));
    if (heat <= 0.0) {
        return 0.0;
    }
    let far = far_noise(p, rel, pixel);
    let rift = smoothstep(0.018, 0.004, abs(far.x - 0.5));
    let pool = smoothstep(0.72, 0.75, far.y + 0.06 * mare - altitude * 0.00005)
        * smoothstep(melt_lat - 0.1, melt_lat - 0.35, abs(lat));
    let plates = tile_fbm(tp, 1.0 / 32.0, 3);
    let crack = smoothstep(0.03, 0.006, abs(plates - 0.5));
    let cracks = mix(0.02, crack, 1.0 - smoothstep(1.0, 4.0, pixel));
    return saturate(max(max(rift, pool), cracks) * heat);
}

// How young the ground in planet-local direction `up` is (0 old .. 1 fresh lava): matches
// `Landforms::youth` in landforms.rs.
fn youth_at(p: PlanetGpu, up: vec3<f32>) -> f32 {
    var y = 0.0;
    let count = min(u32(p.params3.z), 12u);
    for (var i = 0u; i < count; i++) {
        let a = p.young[i];
        let youth = length(a.xyz);
        let d = dot(up, a.xyz / youth);
        if (d > cos(a.w)) {
            y = max(y, youth * (1.0 - smoothstep(0.75, 1.0, acos(min(d, 1.0)) / a.w)));
        }
    }
    return y;
}

// Must match `noise::cell_random32` in noise.rs.
fn crater_hash(c: vec3<i32>, seed: u32, salt: u32) -> f32 {
    var h = (bitcast<u32>(c.x) * 0x8da6b343u) ^ (bitcast<u32>(c.y) * 0xd8163841u)
        ^ (bitcast<u32>(c.z) * 0xcb1ab31fu) ^ seed ^ (salt * 0x9e3779b9u);
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return f32(h >> 8u) / 16777216.0;
}

// ---- Night lights: towns and cities on inhabited worlds glow on the night side, seen from
// a few kilometers off up to orbit (there are no buildings to see closer).
const SODIUM: vec3<f32> = vec3<f32>(1.0, 0.5, 0.16);
const LED: vec3<f32> = vec3<f32>(0.95, 0.88, 0.8);

// Smooth value noise in 0..1 with features `cell` meters wide.
fn light_noise(p: vec3<f32>, cell: f32, salt: u32) -> f32 {
    let q = p / cell;
    let i = vec3<i32>(floor(q));
    var f = fract(q);
    f = f * f * (3.0 - 2.0 * f);
    let a = mix(crater_hash(i, 0x11u, salt), crater_hash(i + vec3<i32>(1, 0, 0), 0x11u, salt), f.x);
    let b = mix(crater_hash(i + vec3<i32>(0, 1, 0), 0x11u, salt), crater_hash(i + vec3<i32>(1, 1, 0), 0x11u, salt), f.x);
    let c = mix(crater_hash(i + vec3<i32>(0, 0, 1), 0x11u, salt), crater_hash(i + vec3<i32>(1, 0, 1), 0x11u, salt), f.x);
    let d = mix(crater_hash(i + vec3<i32>(0, 1, 1), 0x11u, salt), crater_hash(i + vec3<i32>(1, 1, 1), 0x11u, salt), f.x);
    return mix(mix(a, b, f.y), mix(c, d, f.y), f.z);
}

// Lamps scattered `spacing` apart (a few cells left dark), each blob at least most of a
// pixel wide: 1 on average.
fn lamp_field(uv: vec2<f32>, spacing: f32, pixel: f32, salt: u32) -> f32 {
    let lw = max(spacing * 0.08, pixel * 0.6);
    let base = floor(uv / spacing - 0.5);
    var sum = 0.0;
    for (var k = 0; k < 4; k++) {
        let cell = base + vec2<f32>(f32(k & 1), f32(k >> 1));
        let ci = vec3<i32>(i32(cell.x), i32(cell.y), i32(salt));
        if (crater_hash(ci, 0x31u, 1u) < 0.4) {
            continue;
        }
        let at = (cell + 0.1 + 0.8 * vec2<f32>(crater_hash(ci, 0x31u, 2u), crater_hash(ci, 0x31u, 3u))) * spacing;
        let d = uv - at;
        sum += exp(-dot(d, d) / (lw * lw)) * (0.5 + crater_hash(ci, 0x31u, 4u));
    }
    // (Each blob holds π·lw² of light; 60 % of the cells have one.)
    return sum * spacing * spacing / (3.1416 * lw * lw * 0.6);
}

// A settlement's light seen from close enough to tell its parts apart (1 on average, so it
// changes nothing from far off): winding main roads lit brighter, and the lamps of the
// streets between them, in clusters from far and one by one up close.
fn street_lights(local: vec3<f32>, dir: vec3<f32>, turn: f32, pixel: f32) -> f32 {
    let wide = 1.0 - smoothstep(80.0, 400.0, pixel);
    if (wide <= 0.0) {
        return 1.0;
    }
    let e1 = normalize(cross(dir, select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(dir.y) > 0.9)));
    let e2 = cross(dir, e1);
    let a = turn * 6.2832;
    let uv = vec2<f32>(dot(local, e1) * cos(a) + dot(local, e2) * sin(a), -dot(local, e1) * sin(a) + dot(local, e2) * cos(a));
    // Main roads: where a smooth noise crosses its middle value, so they wind and fork.
    let ridge = 1.0 - abs(light_noise(vec3<f32>(uv, 0.0), 2800.0, 63u) * 2.0 - 1.0);
    let mw = max(10.0, pixel * 0.7);
    let k = 2.0 * mw / 2800.0;
    // (Broken into stretches, so they don't close into rings.)
    let roads = smoothstep(1.0 - k, 1.0, ridge) / (k * 1.2) * smoothstep(0.3, 0.5, light_noise(vec3<f32>(uv, 0.0), 1800.0, 64u)) * 1.6;
    let clusters = lamp_field(uv, 160.0, pixel, 6u);
    let near = 1.0 - smoothstep(12.0, 50.0, pixel);
    var lamps = clusters;
    if (near > 0.0) {
        lamps = mix(clusters, clusters * lamp_field(uv, 28.0, pixel, 7u), near);
    }
    return mix(1.0, roads * 0.3 + lamps * 0.7, wide);
}

// The light (radiance, cd/m²) of one size of settlement: places in cells `cell_m` wide,
// `odds` of a cell holding one, `r_min`..`r_max` across (most small, few large), `bright`
// in a large one's middle, `spokes` lit roads out of the bigger ones. `.a` is how near the
// place is, for the roads between them.
fn settlements(p: vec3<f32>, radius: f32, cell_m: f32, salt: u32, odds: f32, r_min: f32, r_max: f32, bright: f32, spokes: u32, pixel: f32) -> vec4<f32> {
    var light = vec3<f32>(0.0);
    var near = 0.0;
    let base = vec3<i32>(floor(p / cell_m - 0.5));
    for (var k = 0u; k < 8u; k++) {
        let c = base + vec3<i32>(i32(k & 1u), i32((k >> 1u) & 1u), i32((k >> 2u) & 1u));
        if (crater_hash(c, 0x5eu, salt) > odds) {
            continue;
        }
        let jitter = vec3<f32>(crater_hash(c, 0x5eu, salt + 1u), crater_hash(c, 0x5eu, salt + 2u), crater_hash(c, 0x5eu, salt + 3u));
        let center = normalize((vec3<f32>(c) + 0.15 + 0.7 * jitter) * cell_m) * radius;
        let size = pow(crater_hash(c, 0x5eu, salt + 4u), 3.0);
        // A place smaller than a pixel spreads over the pixel, as bright in all (no sparkle).
        let r_own = mix(r_min, r_max, size);
        let r = max(r_own, pixel * 0.8);
        let spread = (r_own / r) * (r_own / r);
        let local = p - center;
        let d = length(local);
        near = max(near, exp(-d / (r_own * 8.0)) * (0.3 + size));
        if (d > r * select(3.0, 12.0, spokes > 0u && size > 0.15)) {
            continue;
        }
        // Sprawl with ragged edges: suburbs reach out along a few directions.
        let ragged = light_noise(local, r * 0.6, salt + 5u) * 0.65 + light_noise(local, r * 0.2, salt + 8u) * 0.35;
        let x = d / r * (1.5 - 1.0 * ragged);
        // A bright middle and suburbs trailing off, in lit districts with dark parks and
        // fields between them (which a far pixel averages).
        let quarter = light_noise(local, max(r * 0.08, 150.0), salt + 9u) * 0.7 + light_noise(local, max(r * 0.02, 60.0), salt + 10u) * 0.3;
        let districts = mix(1.0, 0.25 + 1.5 * smoothstep(0.42, 0.56, quarter), 1.0 - smoothstep(r * 0.04, r * 0.15, pixel));
        let fall = exp(-x * x * 5.0) * 1.4 + exp(-x * 2.2) * 0.55 * districts;
        let tone = mix(SODIUM, LED, crater_hash(c, 0x5eu, salt + 6u) * 0.35 + 0.3 * smoothstep(0.3, 0.0, x));
        let streets = street_lights(local, center / radius, crater_hash(c, 0x5eu, salt + 7u), pixel);
        var glow = fall * streets;
        // Big places send lit roads out into the country, straight at first.
        if (spokes > 0u && size > 0.15) {
            let up = center / radius;
            let e1 = normalize(cross(up, select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(up.y) > 0.9)));
            let e2 = cross(up, e1);
            let w = max(80.0, pixel * 0.7);
            for (var j = 0u; j < spokes; j++) {
                let a = (f32(j) + crater_hash(c, 0x5eu, salt + 20u + j) * 0.8) * 6.2832 / f32(spokes);
                let way = e1 * cos(a) + e2 * sin(a);
                let side = cross(up, way);
                let along = dot(local, way);
                // Roads bend with the land.
                let bend = (light_noise(vec3<f32>(along, f32(j) * 977.0, 0.0), r * 0.8, salt + 30u) - 0.5) * r * 0.5;
                let off = dot(local, side) - bend;
                if (along > r * 0.3) {
                    glow += exp(-off * off / (w * w)) * (80.0 / w) * exp(-along / (r * 2.5)) * 0.25;
                }
            }
        }
        light += tone * glow * bright * spread * (0.35 + 0.65 * size);
    }
    return vec4<f32>(light, near);
}

// Every town's and city's light at a planet-local point `p` (meters from the center).
// Cube faces: outward normal, `a` axis, `b` axis (cube.rs `FACES`).
var<private> FACE_N: array<vec3<f32>, 6> = array<vec3<f32>, 6>(
    vec3(1.0, 0.0, 0.0), vec3(-1.0, 0.0, 0.0), vec3(0.0, 1.0, 0.0),
    vec3(0.0, -1.0, 0.0), vec3(0.0, 0.0, 1.0), vec3(0.0, 0.0, -1.0));
var<private> FACE_A: array<vec3<f32>, 6> = array<vec3<f32>, 6>(
    vec3(0.0, 0.0, -1.0), vec3(0.0, 0.0, 1.0), vec3(1.0, 0.0, 0.0),
    vec3(1.0, 0.0, 0.0), vec3(1.0, 0.0, 0.0), vec3(-1.0, 0.0, 0.0));
var<private> FACE_B: array<vec3<f32>, 6> = array<vec3<f32>, 6>(
    vec3(0.0, 1.0, 0.0), vec3(0.0, 1.0, 0.0), vec3(0.0, 0.0, -1.0),
    vec3(0.0, 0.0, 1.0), vec3(0.0, 1.0, 0.0), vec3(0.0, 1.0, 0.0));

// The lamps' glow (cd/m², linear RGB) at the planet-local direction `d`, from the page
// `page` (see `VertexIn.night`).
fn lamp_glow(page: vec4<f32>, d: vec3<f32>) -> vec3<f32> {
    let packed = u32(page.w);
    let face = packed % 8u;
    let k = dot(d, FACE_N[face]);
    if (k <= 0.0) {
        return vec3(0.0);
    }
    // Face coordinates (the tangent warp undone), then the page's texture coordinates.
    let ab = atan(vec2<f32>(dot(d, FACE_A[face]), dot(d, FACE_B[face])) / k) * (4.0 / 3.14159265);
    let uv = (ab - page.xy) / page.z;
    let edge = 0.5 / 128.0;
    if (any(uv < vec2(-edge)) || any(uv > vec2(1.0 + edge))) {
        return vec3(0.0);
    }
    return textureSampleLevel(night_tex, map_sampler, clamp(uv, vec2(edge), vec2(1.0 - edge)), packed / 8u, 0.0).rgb;
}

fn night_lights(p: vec3<f32>, radius: f32, pixel: f32) -> vec3<f32> {
    // Where people live in numbers: regions hundreds of kilometers wide are busy or nearly
    // empty (big cities stand in both).
    let region = light_noise(p, 1200000.0, 50u) * 0.6 + light_noise(p, 350000.0, 51u) * 0.4;
    let busy = smoothstep(0.35, 0.72, region);
    // Roads: thin strings of light, the main ones between cities, the rest across busy land.
    let road = 1.0 - abs(light_noise(p, 9000.0, 40u) * 2.0 - 1.0);
    let road2 = 1.0 - abs(light_noise(p, 3000.0, 41u) * 2.0 - 1.0);
    let width = clamp(pixel / 600.0, 0.004, 0.2);
    let on_road = smoothstep(1.0 - 0.015 - width, 1.0, road) + smoothstep(1.0 - 0.02 - width, 1.0, road2) * 0.6;
    let by_road = max(smoothstep(0.9, 0.99, road), smoothstep(0.92, 0.99, road2) * 0.7);
    // (Radiance as satellites measure it: a city's middle about 2 cd/m², its suburbs and
    // small towns a fraction of that.)
    let cities = settlements(p, radius, 120000.0, 10u, 0.6, 4000.0, 25000.0, 3.0, 5u, pixel);
    var light = cities.rgb * (0.35 + 0.65 * busy);
    if (busy > 0.0) {
        let towns = settlements(p, radius, 25000.0, 20u, 0.75, 800.0, 4000.0, 1.6, 0u, pixel);
        // Villages string out along the roads.
        let villages = settlements(p, radius, 5000.0, 30u, 0.7, 250.0, 700.0, 1.0, 0u, pixel);
        let near = saturate(cities.a + towns.a * 0.6);
        light += (towns.rgb + villages.rgb * (0.15 + 0.85 * by_road)) * busy
            + SODIUM * on_road * 0.2 / (1.0 + width * 20.0) * (0.2 + 0.8 * near) * busy;
    }
    return light;
}

// Derivative of smoothstep(e0, e1, x).
fn smoothstep_d(e0: f32, e1: f32, x: f32) -> f32 {
    let t = saturate((x - e0) / (e1 - e0));
    return 6.0 * t * (1.0 - t) / (e1 - e0);
}

// Slope (meters of height per crater radius) of `crater_profile` in shape.rs at `x` crater
// radii from the center: a fresh bowl (flat-floored inside `fl`) with a sharp-crested rim,
// turning into a shallow dish with a rounded rim as it wears.
fn crater_slope(x: f32, depth: f32, rim: f32, fl: f32, worn: f32) -> f32 {
    if (x >= 1.5) {
        return 0.0;
    }
    var bowl = 0.0;
    if (x < 1.0) {
        if (x > fl) {
            bowl = depth * 2.0 * (x - fl) / ((1.0 - fl) * (1.0 - fl));
        }
        bowl += rim * smoothstep_d(0.6, 1.0, x);
    } else {
        bowl = rim * 2.0 * (-smoothstep_d(1.0, 1.5, x) * (1.5 - x) - (1.0 - smoothstep(1.0, 1.5, x)));
    }
    let e = x - 1.05;
    let dish = depth * smoothstep_d(fl * 0.8, 1.25, x) - rim * sign(e) * smoothstep_d(0.0, 0.4, abs(e));
    return mix(bowl, dish, worn);
}

// Height (meters) of `crater_profile` in shape.rs.
fn crater_height(x: f32, depth: f32, rim: f32, fl: f32, worn: f32) -> f32 {
    if (x >= 1.5) {
        return 0.0;
    }
    var bowl = rim * (1.0 - smoothstep(1.0, 1.5, x)) * (1.5 - x) * 2.0;
    if (x < 1.0) {
        let xf = max((x - fl) / (1.0 - fl), 0.0);
        bowl = depth * (xf * xf - 1.0) + rim * smoothstep(0.6, 1.0, x);
    }
    let dish = depth * (smoothstep(fl * 0.8, 1.25, x) - 1.0) + rim * (1.0 - smoothstep(0.0, 0.4, abs(x - 1.05)));
    return mix(bowl, dish, worn);
}

// How much of the sun a crater's own rim hides at `d` (meters from its center, which may lie
// off the surface: see `craters` in shape.rs), 0..1: under a low sun the side of the bowl
// toward the sun lies in the rim's shadow. Normals alone only tilt the light, so without
// this small craters stayed lit to the bottom.
fn crater_shadow(d: vec3<f32>, up: vec3<f32>, sun: vec3<f32>, rc: f32, depth: f32, rim: f32, fl: f32, worn: f32) -> f32 {
    let sin_e = dot(sun, up);
    let flat_sun = sun - up * sin_e;
    let cos_e = length(flat_sun);
    if (sin_e <= 0.0 || cos_e < 1e-4) {
        return 0.0;
    }
    let toward = flat_sun / cos_e;
    let dz = dot(d, up);
    let o = d - up * dz;
    // The rim's circle on the ground, and how far it lies toward the sun.
    let r2 = rc * rc - dz * dz;
    let oo = dot(o, o);
    if (oo >= r2) {
        return 0.0;
    }
    let u = dot(o, toward);
    let to_rim = -u + sqrt(max(r2 - (oo - u * u), 0.0));
    let crest = max(crater_height(1.0, depth, rim, fl, worn), crater_height(1.05, depth, rim, fl, worn));
    let below = crest - crater_height(length(d) / rc, depth, rim, fl, worn) - to_rim * sin_e / cos_e;
    // A soft edge: the sun is half a degree wide, and the rim is not a perfect circle.
    let soft = 0.01 * rc + 0.0045 * to_rim;
    return smoothstep(0.0, 2.0 * soft, below);
}

// The rim's shadow where a crater too small for the mesh is drawn on flat ground: what the
// near rim would hide from the eye (`crater_shadow` toward the eye) shows the far wall in a
// real bowl, mostly lit, so the shadow is left out there. Otherwise a crater seen at a low
// angle with the sun behind the viewer drew a black disc where its lit far wall should be.
fn crater_seen_shadow(d: vec3<f32>, up: vec3<f32>, sun: vec3<f32>, eye: vec3<f32>, rc: f32, depth: f32, rim: f32, fl: f32, worn: f32) -> f32 {
    let shade = crater_shadow(d, up, sun, rc, depth, rim, fl, worn);
    if (shade <= 0.0) {
        return 0.0;
    }
    return shade * (1.0 - crater_shadow(d, up, eye, rc, depth, rim, fl, worn));
}

// Small craters on barren ground near the camera (none of them in the shape): their slopes,
// the albedo gain of fresh ones and their rims' shadows. Cells of 8 m down to 1 m divide the
// 4096 m tiling period, so `tp` keeps them in place.
struct Pocks {
    grad: vec3<f32>,  // slope along the surface
    bright: f32,      // albedo gain of fresh ones
    shadow: f32,      // share of the sun their rims hide
};

fn micro_craters(tp: vec3<f32>, up: vec3<f32>, sun: vec3<f32>, eye: vec3<f32>, pixel: f32, pixel_across: f32) -> Pocks {
    var grad = vec3<f32>(0.0);
    var bright = 0.0;
    var shadow = 0.0;
    var cell = 8.0;
    for (var size_class = 0u; size_class < 4u; size_class++) {
        let radius = cell / 3.2;
        let seen = smoothstep(0.7 * pixel, 2.5 * pixel, radius);
        if (seen <= 0.0) {
            break;
        }
        let base = vec3<i32>(floor(tp / cell - 0.5));
        let cs = 0x5eedu ^ (size_class * 0x9e37u);
        for (var k = 0; k < 8; k++) {
            let c = base + vec3<i32>(k & 1, (k >> 1) & 1, (k >> 2) & 1);
            // Crowded: below a few hundred meters the Moon's craters are as many as the ground
            // holds (new ones wipe out old ones).
            if (crater_hash(c, cs, 1u) > 0.8) {
                continue;
            }
            let center = (vec3<f32>(c) + vec3<f32>(crater_hash(c, cs, 2u), crater_hash(c, cs, 3u), crater_hash(c, cs, 4u))) * cell;
            let rc = radius * (0.5 + 0.5 * crater_hash(c, cs, 5u));
            let d = tp - center;
            let dist = length(d);
            let x = dist / rc;
            if (x >= 1.5) {
                continue;
            }
            let age = crater_hash(c, cs, 6u);
            let worn = smoothstep(0.1, 0.9, age);
            let wear = 1.0 - 0.7 * worn;
            let depth = rc * 0.2 * wear;
            let rim = rc * 0.05 * wear * wear;
            let dh = crater_slope(x, depth, rim, 0.0, worn);
            // Right under the camera a crater meters across would need its bowl in the mesh to
            // read as a pit: its shading and shadow alone look like a stain on flat ground
            // there, so it fades out.
            let flat_near = 1.0 - smoothstep(150.0 * pixel_across, 400.0 * pixel_across, rc);
            grad += d * (dh / (rc * max(dist, 1e-4))) * seen * flat_near;
            shadow = max(shadow, crater_seen_shadow(d, up, sun, eye, rc, depth, rim, 0.0, worn) * seen * flat_near);
            let fresh = 1.0 - smoothstep(0.1, 0.3, age);
            bright += fresh * seen * smoothstep(0.5, 0.9, x) * (1.0 - smoothstep(1.05, 1.5, x)) * 0.25;
        }
        cell *= 0.5;
    }
    var out: Pocks;
    out.grad = grad - up * dot(grad, up);
    out.bright = bright;
    out.shadow = shadow;
    return out;
}

// Slope (x/z) of low lumps and swales in the dust, 2 m and 50 cm across, a few centimeters
// high. Lattice frequencies divide the 4096 m tiling period, so `tp` keeps them in place.
fn dust_lumps(tp: vec3<f32>) -> vec2<f32> {
    let e = 0.04;
    var g = vec2<f32>(0.0);
    var f = 0.5;
    var amp = 0.06;
    for (var o = 0; o < 2; o++) {
        let q = vec3<f32>(tp.x * f, 3.0 + f32(o) * 7.0, tp.z * f);
        let per = 4096.0 * f;
        let h0 = pnoise3(q, per);
        let hx = pnoise3(q + vec3<f32>(e * f, 0.0, 0.0), per);
        let hz = pnoise3(q + vec3<f32>(0.0, 0.0, e * f), per);
        g += vec2<f32>(hx - h0, hz - h0) / e * amp;
        f *= 4.0;
        amp *= 0.3;
    }
    return g;
}

struct Craters {
    slope: vec3<f32>, // gradient of the crater height along the surface (world)
    bright: f32,      // albedo gain of fresh walls and ejecta
    shadow: f32,      // share of the sun the rims hide
};

// The craters the shape scatters (`craters` in shape.rs, same hash and profile) that the
// vertices are too far apart to draw, as slopes for shading, and the bright walls and ejecta
// of fresh ones (only craters at least a pixel across, and 40 m or more); and the shadows the
// rims of all of them down to the smallest cast into their bowls (the shadow maps are far too
// coarse for them).
fn crater_detail(p: PlanetGpu, rel: vec3<f32>, altitude: f32, pixel: f32, pixel_across: f32, spacing: f32) -> Craters {
    var out: Craters;
    out.slope = vec3<f32>(0.0);
    out.bright = 0.0;
    out.shadow = 0.0;
    var radius = p.params2.z;
    let rot = planet_rot(p);
    let local = transpose(rot) * (rel - p.center.xyz);
    let up = normalize(local);
    // Young lava keeps a tenth of the craters (the shape decides at each crater's center).
    let density = p.params2.y * (1.0 - 0.9 * youth_at(p, up));
    let pos = up * p.center.w;
    // The point from each crater's center as a small per-pixel part (camera-relative, down to
    // the base radius) plus the camera's offset from the center, the same for every pixel:
    // subtracting two planet-sized numbers per pixel left stair steps along shadow edges.
    let near = transpose(rot) * rel - up * altitude;
    let cam = -(transpose(rot) * p.center.xyz);
    let seed = u32(p.params2.w);
    let smallest = max(pixel * 0.7, 40.0);
    let smallest_shadow = max(pixel * 0.7, p.params3.w);
    let sun = transpose(rot) * frame.sun_dir.xyz;
    let eye = transpose(rot) * normalize(-rel);
    var grad = vec3<f32>(0.0);
    var size_class = 0u;
    loop {
        if (radius < smallest_shadow || size_class > 20u) {
            break;
        }
        let detail = radius >= smallest;
        // Vertices draw craters a few spacings across; pixels show ones a couple of pixels across.
        let shade = 1.0 - smoothstep(1.5 * spacing, 6.0 * spacing, radius);
        let seen = smoothstep(0.7 * pixel, 2.0 * pixel, radius);
        let cell = radius * 3.2;
        let base = vec3<i32>(floor(pos / cell - 0.5));
        let cs = seed ^ (size_class * 0x9e37u);
        for (var k = 0; k < 8; k++) {
            let c = base + vec3<i32>(k & 1, (k >> 1) & 1, (k >> 2) & 1);
            if (crater_hash(c, cs, 1u) > density) {
                continue;
            }
            let center = (vec3<f32>(c) + vec3<f32>(crater_hash(c, cs, 2u), crater_hash(c, cs, 3u), crater_hash(c, cs, 4u))) * cell;
            let rc = radius * (0.55 + 0.45 * crater_hash(c, cs, 5u));
            let d = near + (cam - center);
            let dist = length(d);
            let x = dist / rc;
            if (x >= 1.5) {
                continue;
            }
            let big = rc > 8000.0;
            let age = crater_hash(c, cs, 6u);
            let worn = smoothstep(0.1, 0.9, age);
            let wear = 1.0 - 0.65 * worn;
            let depth = rc * select(0.18, 0.06, big) * wear;
            let rim = rc * 0.045 * wear * wear;
            // (Large on the screen, the mesh carries the bowl and the shadow maps its shadow.)
            let small = 1.0 - smoothstep(150.0 * pixel_across, 400.0 * pixel_across, rc);
            out.shadow = max(out.shadow, crater_seen_shadow(d, up, sun, eye, rc, depth, rim, select(0.0, 0.55, big), worn) * seen * small);
            if (!detail) {
                continue;
            }
            let dh = crater_slope(x, depth, rim, select(0.0, 0.55, big), worn);
            grad += d * (dh / (rc * max(dist, 1e-3))) * shade;
            // Fresh craters are bright all over (new rock on the floor and walls, a blanket of
            // ejecta thinning out past the rim), so from afar they are bright spots with halos,
            // not rings.
            let fresh = 1.0 - smoothstep(0.08, 0.25, age);
            out.bright += fresh * seen * (1.0 - smoothstep(0.6, 1.5, x)) * 0.45;
        }
        radius *= 0.5;
        size_class += 1u;
    }
    out.slope = rot * (grad - up * dot(grad, up));
    return out;
}

// Rays of bright ejecta from the planet's youngest big craters (`PlanetShape::rayed_craters`):
// streaks of fresh material thrown straight out along great circles, each reaching its own
// distance (6 to 40 crater radii), broken into clumps where secondary craters landed, over a
// bright blanket around the rim. Returns how much of the ground is ray material, 0..1.
fn crater_rays(p: PlanetGpu, rel: vec3<f32>, pixel: f32) -> f32 {
    let count = min(u32(p.params3.y), 8u);
    if (count == 0u) {
        return 0.0;
    }
    let dir = normalize(transpose(planet_rot(p)) * (rel - p.center.xyz));
    var ray = 0.0;
    for (var k = 0u; k < count; k++) {
        let c = p.rays[k];
        // Along the ground (2R asin(chord / 2) stays exact at small distances).
        let d = 2.0 * asin(min(length(dir - c.xyz) * 0.5, 1.0)) * p.center.w;
        let x = d / c.w;
        if (x > 40.0 || x < 0.8) {
            continue;
        }
        let t1 = normalize(cross(c.xyz, select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(c.y) > 0.9)));
        let t2 = cross(c.xyz, t1);
        let around = atan2(dot(dir, t2), dot(dir, t1)) * 0.15915494 + 0.5;
        let salt = f32(k) * 17.0;
        // Streaks narrower than a few pixels fade into their average instead of shimmering.
        let lobe = 6.2831853 * d / pixel;
        let broad = pnoise3(vec3<f32>(around * 24.0, salt, 0.5), 24.0);
        let fine = mix(0.5, pnoise3(vec3<f32>(around * 96.0, salt + 5.0, 0.5), 96.0), smoothstep(96.0, 288.0, lobe));
        let streak = smoothstep(0.4, 0.75, broad) * 0.8 + smoothstep(0.55, 0.8, fine) * 0.35;
        // The broadest streaks reach farthest.
        let reach = mix(8.0, 40.0, broad);
        let clumps = mix(0.5, pnoise3(vec3<f32>(around * 96.0, log2(x) * 6.0, salt), 96.0), smoothstep(1.0, 3.0, 0.115 * d / pixel));
        let along = (1.0 - smoothstep(0.4 * reach, reach, x)) * mix(0.3, 1.0, clumps) * pow(min(1.0, 4.0 / x), 0.6);
        let blanket = (1.0 - smoothstep(1.1, 3.0, x)) * mix(0.7, 1.0, fine);
        ray = max(ray, smoothstep(0.8, 1.1, x) * max(blanket, saturate(streak) * along));
    }
    return ray;
}

// How far a vertex has morphed toward its parent patch, 0..1: it nears the distance where the
// parent takes over.
fn morph_of(in: VertexIn, rel: vec3<f32>) -> f32 {
    if (in.lod.w > 0.0) {
        return smoothstep(in.lod.z, in.lod.w, length(rel));
    }
    return 0.0;
}

fn octahedral(e: vec2<f32>) -> vec3<f32> {
    var n = vec3<f32>(e.x, 1.0 - abs(e.x) - abs(e.y), e.y);
    let t = saturate(-n.y);
    n.x += select(t, -t, n.x >= 0.0);
    n.z += select(t, -t, n.z >= 0.0);
    return normalize(n);
}

// The vertex's normal (planet frame), blended toward its parent patch's as it morphs.
fn morphed_normal(in: VertexIn, planet: PlanetGpu) -> vec3<f32> {
    let k = morph_of(in, in.origin + planet_rot(planet) * in.position);
    return mix(normalize(in.normal.xyz), octahedral(in.parent_normal), k);
}

// Camera-relative position of a vertex: geomorphed toward its parent patch and lowered by
// prints. Shared by the scene pass and the prepass so both rasterize the same depth.
fn place_vertex(in: VertexIn, planet: PlanetGpu) -> vec3<f32> {
    var rel = in.origin + planet_rot(planet) * in.position;
    let up = planet_up(planet, rel);
    // Geomorph toward the parent patch's shape as it nears the distance where it takes over.
    if (in.lod.w > 0.0) {
        rel += up * (in.normal.w * in.lod.x * MORPH_RANGE * morph_of(in, rel));
    }
    let flags = u32(round(in.climate.w * 255.0));
    // Prints and tracks lower fine patches a little (shading carries the detail).
    if (maps.flags.x > 0.5 && in.lod.x < 1.5 && (flags & 2u) == 0u) {
        let uv = deform_uv(rel);
        let o = 0.35 * in.lod.x / (maps.deform.z * maps.deform.w);
        var d = textureSampleLevel(deform_tex, map_sampler, deform_st(uv), 0.0).r * 0.4;
        d += textureSampleLevel(deform_tex, map_sampler, deform_st(uv + vec2(o, 0.0)), 0.0).r * 0.15;
        d += textureSampleLevel(deform_tex, map_sampler, deform_st(uv - vec2(o, 0.0)), 0.0).r * 0.15;
        d += textureSampleLevel(deform_tex, map_sampler, deform_st(uv + vec2(0.0, o)), 0.0).r * 0.15;
        d += textureSampleLevel(deform_tex, map_sampler, deform_st(uv - vec2(0.0, o)), 0.0).r * 0.15;
        rel -= up * d * inside01(uv);
    }
    // Worn paths sink a few centimeters into the ground.
    if (in.lod.x < 1.5 && (flags & 2u) == 0u) {
        rel -= up * smoothstep(0.2, 0.9, path_wear(rel)) * 0.035;
    }
    return rel;
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let planet = planets[in.planet];
    let rel = place_vertex(in, planet);
    var out = vertex_out(in, planet, rel);
    out.clip = frame.view_proj * vec4<f32>(rel, 1.0);
    return out;
}

// What a vertex at camera-relative `rel` (`place_vertex`) carries to the pixels but its clip
// position: the scene's (`vs_main`) or the ground colour map's (`vs_ground_map`).
fn vertex_out(in: VertexIn, planet: PlanetGpu, rel: vec3<f32>) -> VertexOut {
    let rot = planet_rot(planet);
    let up = planet_up(planet, rel);
    let flags = u32(round(in.climate.w * 255.0));
    let ocean = select(0.0, 1.0, (flags & 2u) != 0u);
    let convex = f32(flags >> 2u) / 63.0 * 2.0 - 1.0;

    var out: VertexOut;
    out.rel = rel;
    // The light, the spacing and the level morph with the shape, so nothing jumps where the
    // parent takes over (Losasso and Hoppe 2004 blend textures with the geometry's weight).
    let k = morph_of(in, in.origin + rot * in.position);
    out.normal = normalize(rot * morphed_normal(in, planet));
    out.up = up;
    out.climate = vec4<f32>(in.climate.x, in.climate.y * 190.0 - 130.0, in.climate.z, in.altitude);
    let painted = dot(in.paint_a, vec4(1.0)) + dot(in.paint_b, vec4(1.0)) + in.paint_c.x + in.paint_c.y;
    out.ocean_paint = vec4<f32>(ocean, saturate(painted), in.paint_c.zw);
    out.planet = in.planet;
    out.paint_a = in.paint_a;
    out.paint_b = in.paint_b;
    out.paint_c = in.paint_c.xy;
    out.lod = vec4<f32>(in.lod.x * (1.0 + k), in.lod.y - k, convex, k);
    out.water = in.river.xyz;
    out.night = in.night;
    out.tint = vec4<f32>(in.tint.rgb * in.tint.rgb, in.tint.a);
    return out;
}

// ---------------------------------------------------------------- ground colour map
// The ground's albedo seen from straight above, for the rays (`trial_cut_more::RAY_GROUND_MAP`,
// render.rs `GroundMapDraw`): the patches over the map's square through its own view, with
// `OFF_GROUND_MAP` (`ground_color` returns the albedo, linear: the map's sRGB target encodes
// it). The map's pixels are its own: 0.75 m on level ground, which `ground_color`'s fades go by.

// Must match `GroundMapGpu` in render.rs.
struct GroundMapView {
    view_proj: mat4x4<f32>,  // camera-relative position -> the map's clip space
    center: vec4<f32>,       // its centre relative to the camera (x, z), the trees' reach in the rays (m)
};
@group(2) @binding(8) var<uniform> ground_map: GroundMapView;

@vertex
fn vs_ground_map(in: VertexIn) -> VertexOut {
    let planet = planets[in.planet];
    let rel = place_vertex(in, planet);
    var out = vertex_out(in, planet, rel);
    out.clip = ground_map.view_proj * vec4<f32>(rel, 1.0);
    return out;
}

@fragment
fn fs_ground_map(in: VertexOut) -> @location(0) vec4<f32> {
    ground_map_at = ground_map.center;
    return ground_color(in, GroundSteps(dpdx(in.rel), dpdy(in.rel), fwidth(in.climate.w)));
}


// ---------------------------------------------------------------- depth prepass
// Depth, normals, roughness and motion for ambient occlusion, contact shadows, reflections and
// temporal anti-aliasing. The patch normal is enough for those, except where water lies still
// (open sea, puddles, flooded prints): that is flat and glossy so it mirrors the scene.

struct PrepassOut {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) motion_now: vec4<f32>,
    @location(2) motion_prev: vec4<f32>,
    @location(3) up: vec3<f32>,
    @location(4) ocean: f32,
    @location(5) rel: vec3<f32>,
    @location(6) river: f32,
};

@vertex
fn vs_prepass(in: VertexIn) -> PrepassOut {
    let planet = planets[in.planet];
    let rel = place_vertex(in, planet);
    let flags = u32(round(in.climate.w * 255.0));
    var out: PrepassOut;
    out.clip = frame.view_proj * vec4<f32>(rel, 1.0);
    out.normal = normalize(planet_rot(planet) * morphed_normal(in, planet));
    out.up = planet_up(planet, rel);
    out.rel = rel;
    out.motion_now = motion_clip(rel);
    out.motion_prev = prev_motion_clip(static_prev_rel(rel) - planet.motion.xyz);
    out.ocean = select(0.0, 1.0, (flags & 2u) != 0u) * planet.params.w;
    out.river = in.river.x;
    return out;
}

// Under a planar reflection's plane, in its view (a lake mirror, `engine_render::planar_reflection`):
// cut away, or the lake bed would stand in front of the reflected scene. Other views have a zero
// plane and skip the test.
fn under_mirror(rel: vec3<f32>) -> bool {
    return any(frame.clip_plane != vec4<f32>(0.0)) && clip_plane_distance(rel) < 0.0;
}

@fragment
fn fs_prepass(in: PrepassOut) -> PrepassOutput {
    // (Under a lake's mirror, or in a cellar's stairwell.)
    if (under_mirror(in.rel) || in_cut(in.rel)) {
        discard;
    }
    // Rain from the surface layers (or the weather where they don't reach), standing water and
    // prints, pooled the way the scene pass pools them (without the material detail).
    let layers = surface_layers(in.rel);
    // (Five print taps, the weather grid, the wear map and the paint map's eight loads.)
    cost_taps(5.0 + 1.0 + 2.0 + 8.0);
    let rain_wet = saturate(layers.x);
    let duv = deform_uv(in.rel);
    let depth = textureSampleLevel(deform_tex, map_sampler, deform_st(duv), 0.0).r * inside01(duv) * maps.flags.x;
    let snow = smoothstep(0.005, 0.03, layers.z);
    let pool = max(
        smoothstep(0.0005, 0.015, layers.y),
        smoothstep(0.015, 0.04, depth) * smoothstep(0.5, 0.85, rain_wet),
    );
    // A river's or lake's bed is wet ground (the water's surface is drawn over it later).
    let river = smoothstep(0.2, 0.6, in.river) * (1.0 - in.ocean);
    let water = max(pool * (1.0 - snow) * (1.0 - in.ocean), in.ocean);
    let n = normalize(mix(normalize(in.normal), in.up, water));
    let ground = mix(0.85 - 0.35 * rain_wet * (1.0 - snow), 0.45, river);
    let roughness = mix(ground, mix(0.04, 0.08, in.ocean), water);
    return prepass_output(n, roughness, in.motion_now, in.motion_prev);
}

// Bump the normal by a scalar height field `h` using screen-space derivatives
// (Mikkelsen, "Bump Mapping Unparametrized Surfaces on the GPU", 2010).
// Rills and spurs on a hillside, meters: ribs a few dozen meters apart running down the slope
// (the noise squashed along `down`, the slope's horizontal fall line), on broader swells.
fn rill_height(p: vec3<f32>, down: vec3<f32>) -> f32 {
    let q = p - down * dot(p, down) * 0.8;
    let rib = 1.0 - abs(2.0 * tile_fbm(q + 211.0, 1.0 / 34.0, 3) - 1.0);
    return rib * 9.0 + (tile_fbm(q + 37.0, 1.0 / 110.0, 2) - 0.5) * 16.0;
}

fn bump(n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, dh1: f32, dh2: f32) -> vec3<f32> {
    let r1 = cross(dp2, n);
    let r2 = cross(n, dp1);
    let det = dot(dp1, r1);
    let grad = sign(det) * (dh1 * r1 + dh2 * r2);
    let b = abs(det) * n - grad;
    let len = length(b);
    return select(n, b / len, len > 1e-12);
}

// A hand-made ground's tint that means snow (linear).
const SNOW_TINT = vec3<f32>(0.8, 0.83, 0.88);

// The nearest road at a camera-relative point, from the roads' map around the camera
// (track_map.rs): the signed distance across it from its center line (m), its half width (m)
// and how much of the point is on a road's ground (0 off the map or where none is near).
struct TrackAt {
    across: f32,
    half_width: f32,
    on: f32,
};

fn track_at(rel: vec3<f32>) -> TrackAt {
    var out = TrackAt(0.0, 0.0, 0.0);
    if (maps.track_v.w < 0.5) {
        return out;
    }
    let d = rel - maps.track_origin.xyz;
    let size = maps.track_u.w;
    let f = vec2<f32>(dot(d, maps.track_u.xyz), dot(d, maps.track_v.xyz)) / maps.track_origin.w;
    if (any(f < vec2(0.0)) || any(f > vec2(size - 1.0))) {
        return out;
    }
    let i0 = vec2<i32>(floor(f));
    let t = fract(f);
    var across = 0.0;
    var width = 0.0;
    var on = 0.0;
    var lo = 1e9;
    var hi = -1e9;
    for (var k = 0u; k < 4u; k++) {
        let o = vec2<i32>(i32(k & 1u), i32(k >> 1u));
        let wx = select(1.0 - t.x, t.x, o.x == 1);
        let wy = select(1.0 - t.y, t.y, o.y == 1);
        let p = textureLoad(paint_tex, i0 + o, 2, 0);
        let b = wx * wy * step(0.5, p.a);
        let ak = (round(p.r * 255.0) * 256.0 + round(p.g * 255.0)) / 512.0 - 64.0;
        across += b * ak;
        if (p.a > 0.5) {
            lo = min(lo, ak);
            hi = max(hi, ak);
        }
        width += b * p.b * 255.0 / 8.0;
        on += b;
    }
    out.across = across / max(on, 1e-4);
    out.half_width = width / max(on, 1e-4);
    // Fade in from the map's rim (16 texels).
    let rim = min(min(f.x, f.y), min(size - 1.0 - f.x, size - 1.0 - f.y));
    // Where two roads meet, or a sharp bend hands over from one segment to the next, the
    // nearest line changes and the distance across jumps between texels a quarter meter
    // apart: no ruts across that seam (blended, they would run crosswise).
    let seam = smoothstep(0.5, 0.8, hi - lo);
    out.on = on * smoothstep(0.0, 16.0, rim) * (1.0 - seam);
    return out;
}

// A road's surface across it, at `a` meters from its center line, `hw` its half width: how
// far the ground sits below the crown (m; ruts down, the crown up), and the share of wheel rut
// (`.y`), of the strip between the ruts (`.z`) and of loose margin along the edges (`.w`).
// Carts and wagons keep to one pair of ruts down the middle, a wagon's gauge apart (1.6 m),
// wandering by a hand or two over tens of meters (`wander`, m); a 2 % crown sheds the rain.
fn road_profile(a: f32, hw: f32, wander: f32, rut_depth: f32, rut_half: f32) -> vec4<f32> {
    let x = a - wander;
    let gauge = 0.8;
    let r = min(abs(x - gauge), abs(x + gauge));
    // A rut: a rounded trough (`rut_half` each side of the wheels' line), the earth it pushed
    // aside a low bank along it.
    let rut = 0.5 + 0.5 * cos(3.14159 * saturate(r / rut_half));
    let lip = smoothstep(rut_half * 0.8, rut_half * 1.3, r) * (1.0 - smoothstep(rut_half * 1.3, rut_half * 2.4, r));
    let crown = 0.02 * hw * (1.0 - saturate(a * a / max(hw * hw, 1e-3)));
    let h = crown - rut_depth * rut + rut_depth * 0.12 * lip;
    let middle = 1.0 - smoothstep(0.35, 0.55, abs(x));
    let margin = smoothstep(hw - 1.4, hw - 0.4, abs(a)) * (1.0 - rut);
    return vec4<f32>(h, rut, middle * (1.0 - rut), margin);
}

// Weight of each painted layer (index 0 = none) at a pixel.
fn paint_weights(in: VertexOut) -> array<f32, 11> {
    return array<f32, 11>(
        0.0, in.paint_a.x, in.paint_a.y, in.paint_a.z, in.paint_a.w,
        in.paint_b.x, in.paint_b.y, in.paint_b.z, in.paint_b.w, in.paint_c.x, in.paint_c.y,
    );
}

// The hand-made ground's paint at a pixel from the paint map: layer weights (index 0 unused),
// tint (linear color, amount) and how much the map covers the pixel (0 outside it).
struct MapPaint {
    w: array<f32, 11>,
    tint: vec4<f32>,
    cover: f32,
};

fn map_paint(rel: vec3<f32>) -> MapPaint {
    var out: MapPaint;
    if (maps.paint_v.w < 0.5) {
        return out;
    }
    let d = rel - maps.paint_origin.xyz;
    // Only near the home spot's ground (not another planet lined up with it).
    if (abs(dot(d, maps.paint_up.xyz)) > 4000.0) {
        return out;
    }
    let size = maps.paint_u.w;
    let f = vec2<f32>(dot(d, maps.paint_u.xyz), dot(d, maps.paint_v.xyz)) / maps.paint_origin.w;
    if (any(f < vec2(0.0)) || any(f > vec2(size - 1.0))) {
        return out;
    }
    // Bilinear per layer: each texel holds one layer, so the four taps add into the weights.
    let i0 = vec2<i32>(floor(f));
    let t = fract(f);
    var color = vec3<f32>(0.0);
    var amount = 0.0;
    for (var k = 0u; k < 4u; k++) {
        let o = vec2<i32>(i32(k & 1u), i32(k >> 1u));
        let wx = select(1.0 - t.x, t.x, o.x == 1);
        let wy = select(1.0 - t.y, t.y, o.y == 1);
        let b = wx * wy;
        let p = textureLoad(paint_tex, i0 + o, 0, 0);
        let c = textureLoad(paint_tex, i0 + o, 1, 0).rgb;
        let layer = u32(round(p.r * 255.0));
        if (layer >= 1u && layer <= 10u) {
            out.w[layer] += b * p.g;
        }
        color += b * p.b * c * c;
        amount += b * p.b;
    }
    out.tint = vec4<f32>(color / max(amount, 1e-4), amount);
    // Fade in from the map's rim (8 texels).
    let rim = min(min(f.x, f.y), min(size - 1.0 - f.x, size - 1.0 - f.y));
    out.cover = smoothstep(0.0, 8.0, rim);
    return out;
}

// Painted layer -> ground material.
fn paint_material(layer: u32) -> u32 {
    switch (layer) {
        case 1u: { return M_MUD; }
        case 2u: { return M_SNOW; }
        case 3u: { return M_SAND; }
        case 5u: { return M_GRASS; }
        case 6u: { return M_ROCK; }
        case 7u: { return M_CONCRETE; }
        case 9u: { return M_GRAVEL; }
        case 10u: { return M_FOREST; }
        default: { return M_SOIL; }
    }
}

fn paint_color(p: PlanetGpu, layer: u32) -> vec3<f32> {
    switch (layer) {
        case 1u: { return p.colors[C_MUD].rgb; }
        case 2u: { return p.colors[C_SNOW].rgb; }
        case 3u: { return p.colors[C_SAND].rgb; }
        case 4u: { return p.colors[C_SOIL].rgb * 0.85; }
        case 5u: { return p.colors[C_LUSH].rgb; }
        case 6u: { return p.colors[C_ROCK].rgb; }
        case 7u: { return p.colors[C_CONCRETE].rgb; }
        case 8u: { return vec3<f32>(0.03, 0.028, 0.027); }
        case 9u: { return mix(p.colors[C_ROCK].rgb, p.colors[C_SOIL].rgb, 0.35); }
        case 10u: { return p.colors[C_SOIL].rgb * vec3<f32>(0.8, 0.75, 0.7); }
        default: { return p.colors[C_SOIL].rgb; }
    }
}

// How porous a layer is (how much rain darkens it and how readily it turns to mud).
fn paint_porosity(layer: u32) -> f32 {
    switch (layer) {
        case 6u, 7u: { return 0.35; }
        case 9u: { return 0.5; }
        case 2u: { return 0.0; }
        default: { return 1.0; }
    }
}

// Expanding rings from raindrops on standing water: returns a height for bumping.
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

// ---------------------------------------------------------------- ground materials

// One material's look at a pixel: albedo detail (texel / mean, multiplied into the palette
// color), height 0..1 for blending, world normal, roughness and occlusion.
struct MatSample {
    detail: vec3<f32>,
    height: f32,
    normal: vec3<f32>,
    roughness: f32,
    occlusion: f32,
};

// Parts of `fs_main` switched off to measure what they cost (`TERRAIN_SHADER_OFF`, render.rs):
// 1 material textures (their means instead), 2 rock's larger scales, 4 parallax relief,
// 16 lighting (albedo only); 128 everything (a flat color: the floor), 256 everything after
// the materials are blended; 512 draws what the materials cost instead of the ground (`cost`).
// 1024 is the ground colour map's (`fs_ground_map`): the albedo alone, seen from straight
// above, with nothing that depends on the eye, the sun or the time.
override TERRAIN_OFF: u32 = 0u;
const OFF_GROUND_MAP: u32 = 1024u;

// The ground colour map's centre relative to the camera (x, z) and the trees' reach in the
// rays (z, m), as `fs_ground_map` sets them from its view before `ground_color` (a private
// copy, so the entry points that never draw the map need no binding of it).
var<private> ground_map_at: vec4<f32>;

fn ground_map_on() -> bool {
    return (TERRAIN_OFF & OFF_GROUND_MAP) != 0u;
}

// The cost view (`TERRAIN_SHADER_OFF=512`): what a pixel did up to the blended materials,
// counted as it ran. x: texture probes (one trilinear lookup each: an anisotropic sample is as
// many as its footprint is long, up to 16; a plain bilinear tap counts half), y: lattice noise
// evaluations (`pnoise3`). Drawn as red = probes / 2048, green = probes / 256, blue =
// noise / 128 (linear, straight to the target), for a tool to read back from a picture taken
// with tonemapping, fog and anti-aliasing off. Costs nothing unless the override asks for it.
var<private> cost: vec2<f32> = vec2<f32>(0.0);

// Counts one material sample of footprint `gx`, `gy` (texture coordinates per pixel) taken
// `n` times.
fn cost_samples(gx: vec2<f32>, gy: vec2<f32>, n: f32) {
    if ((TERRAIN_OFF & 512u) != 0u) {
        let lx = dot(gx, gx);
        let ly = dot(gy, gy);
        cost.x += n * clamp(ceil(sqrt(max(lx, ly) / max(min(lx, ly), 1e-24))), 1.0, 16.0);
    }
}

// Counts `n` plain taps (one mip level, no anisotropy).
fn cost_taps(n: f32) {
    if ((TERRAIN_OFF & 512u) != 0u) {
        cost.x += 0.5 * n;
    }
}
// The scene pass cuts the mirror's clip itself only when it tests depth `GreaterEqual`
// (`TERRAIN_DEPTH=greater`): by default it shades exactly the prepass's pixels (an equal test,
// no depth writes), which already left the clipped ones out, and a shader without `discard`
// keeps the GPU's early depth test.
override MIRROR_CLIP: bool = false;
// The ground's own pass for the patches a cut-out reaches (render.rs `ground_cut_pipeline`):
// the pixels in the boxes are cut away. Off for the rest, which keep their early depth test.
override TERRAIN_CUT: bool = false;

fn mat_tile(i: u32) -> f32 {
    return mats.info[i * 2u].w;
}

// The material's averages: what it looks like once its texture is too small to see.
fn mat_mean(i: u32, n: vec3<f32>) -> MatSample {
    let b = mats.info[i * 2u + 1u];
    return MatSample(vec3<f32>(1.0), 0.5, n, b.x, b.y);
}

struct Texels {
    albedo: vec4<f32>,
    normal: vec4<f32>,
};

// The most anisotropic probes a material sample may take: 16 (the sampler's own limit), less
// under the trial cuts (lib_frame.wgsl `trial_cut`). `scale` is the copy's size against the
// material's tile (1 = the texture itself), `fade` how much of it still shows (`mat_fade`).
fn mat_most(scale: f32, fade: f32) -> f32 {
    var most = 16.0;
    if (trial_cut(CUT_TERRAIN_ANISO_8)) { most = 8.0; }
    if (trial_cut(CUT_TERRAIN_ANISO_4)) { most = 4.0; }
    // The larger copies only modulate the ground from afar (grain, blocks, buttresses).
    if (trial_cut(CUT_TERRAIN_COPY_ANISO) && scale > 1.0) { most = min(most, 4.0); }
    // A texture fading into its mean color needs less sharpness along the view.
    if (trial_cut(CUT_TERRAIN_FADE_ANISO)) { most = min(most, max(2.0, ceil(16.0 * fade))); }
    return most;
}

// Two lookups at offsets picked by a slow noise, switched where the noise steps, so the tile
// never visibly repeats (Quilez, "texture repetition", technique 3). The taller texel wins
// near a switch. `uv` is in tiles; `period` is how many tiles the 4096 m camera tile holds.
// `most` holds the sampler's anisotropy to that many probes, by lengthening the footprint's
// short axis to that share of its long one (the sampler then picks the mip that fits and takes
// that many probes at most). `single` takes one lookup instead of the pair (the tile repeats).
fn mat_fetch(i: u32, uv: vec2<f32>, gx_in: vec2<f32>, gy_in: vec2<f32>, period: f32, most: f32, single: bool) -> Texels {
    var gx = gx_in;
    var gy = gy_in;
    if (most < 16.0) {
        let lx = dot(gx, gx);
        let ly = dot(gy, gy);
        let least = max(lx, ly) / (most * most);
        if (min(lx, ly) < least) {
            let stretch = sqrt(least / max(min(lx, ly), 1e-24));
            if (lx < ly) { gx *= stretch; } else { gy *= stretch; }
        }
    }
    if (single) {
        cost_samples(gx, gy, 2.0);
        return Texels(textureSampleGrad(mat_albedo, mat_sampler, uv, i, gx, gy),
            textureSampleGrad(mat_normal, mat_sampler, uv, i, gx, gy));
    }
    let k = pnoise3(vec3<f32>(uv * 0.25, f32(i) * 7.31), period * 0.25) * 8.0;
    let ia = floor(k);
    let f = fract(k);
    let oa = sin(vec2<f32>(3.0, 7.0) * ia);
    let ob = sin(vec2<f32>(3.0, 7.0) * (ia + 1.0));
    cost_samples(gx, gy, 4.0);
    let a0 = textureSampleGrad(mat_albedo, mat_sampler, uv + oa, i, gx, gy);
    let b0 = textureSampleGrad(mat_albedo, mat_sampler, uv + ob, i, gx, gy);
    let a1 = textureSampleGrad(mat_normal, mat_sampler, uv + oa, i, gx, gy);
    let b1 = textureSampleGrad(mat_normal, mat_sampler, uv + ob, i, gx, gy);
    // Leaves, needles and stones are whole things: a crossfade of two copies draws each one
    // half see-through, ghost crescents that read as fish scales. There the higher copy wins
    // outright, as a leaf lying on top would (forest floor and needles, gravel, scree, cobbles).
    let pieces = i == 1u || i == 7u || i == 9u || i == 12u || i == 13u;
    let half_w = select(0.3, 0.05, pieces);
    let t = smoothstep(0.5 - half_w, 0.5 + half_w, f + (b0.a - a0.a) * select(0.8, 1.6, pieces));
    return Texels(mix(a0, b0, t), mix(a1, b1, t));
}

fn unpack_tn(t: vec4<f32>) -> vec3<f32> {
    let xy = t.xy * 2.0 - 1.0;
    return vec3<f32>(xy, sqrt(saturate(1.0 - dot(xy, xy))));
}

// How much of a material's texture is still visible for a pixel covering `pixel` meters.
fn mat_fade(tile: f32, pixel: f32) -> f32 {
    return 1.0 - smoothstep(tile * 0.06, tile * 0.25, pixel);
}

fn finish_sample(i: u32, tx: Texels, n_detail: vec3<f32>, n: vec3<f32>, fade: f32) -> MatSample {
    let mean = mats.info[i * 2u].rgb;
    let avg = mats.info[i * 2u + 1u];
    var m: MatSample;
    m.detail = mix(vec3<f32>(1.0), tx.albedo.rgb / max(mean, vec3<f32>(1e-3)), fade);
    m.height = mix(0.5, tx.albedo.a, fade);
    m.normal = normalize(mix(n, n_detail, fade));
    m.roughness = mix(avg.x, tx.normal.z, fade);
    m.occlusion = mix(avg.y, tx.normal.w, fade);
    return m;
}

// Ground material projected straight down (x → world X, y → world Z), whiteout-blended
// onto the surface normal, at `scale` × its tile size.
fn sample_planar_at(i: u32, tp: vec3<f32>, n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, pixel: f32, scale: f32) -> MatSample {
    let tile = mat_tile(i) * scale;
    let fade = mat_fade(tile, pixel) * mats.flags.x;
    if (fade <= 0.0) {
        return mat_mean(i, n);
    }
    let single = scale > 1.0 && trial_cut(CUT_TERRAIN_COPY_SINGLE);
    let tx = mat_fetch(i, tp.xz / tile, dp1.xz / tile, dp2.xz / tile, 4096.0 / tile, mat_most(scale, fade), single);
    let tn = unpack_tn(tx.normal);
    let nd = normalize(vec3<f32>(tn.x + n.x, n.y * tn.z, tn.y + n.z));
    return finish_sample(i, tx, nd, n, fade);
}

// Ground material at its own tile size, handing over to a copy 4× larger further out. Past
// a few dozen meters the small texture is squeezed into a pixel or two along the view and
// reads as flat color; the large copy carries on there as tufts, clods and stones, so
// meadows, fields and roads keep their grain out to a kilometer (a landscape material's
// distance blend). Up close, where the small texture is sharp, it is drawn alone.
fn sample_planar(i: u32, tp: vec3<f32>, n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, pixel: f32) -> MatSample {
    let tile = mat_tile(i);
    let k = 1.0 - mat_fade(tile, max(length(dp1), length(dp2)));
    if (k <= 0.0) {
        return sample_planar_at(i, tp, n, dp1, dp2, pixel, 1.0);
    }
    let far = sample_planar_at(i, tp, n, dp1, dp2, pixel, 4.0);
    let near_fade = mat_fade(tile, pixel) * mats.flags.x;
    let near = sample_planar_at(i, tp, normalize(mix(n, far.normal, k)), dp1, dp2, pixel, 1.0);
    let mean_occl = max(mats.info[i * 2u + 1u].y, 0.3);
    var m = near;
    m.detail = near.detail * mix(vec3<f32>(1.0), far.detail, k);
    m.height = mix(near.height, mix(far.height, near.height, near_fade * 0.6), k);
    m.roughness = mix(near.roughness, far.roughness, k * (1.0 - near_fade));
    m.occlusion = near.occlusion * mix(1.0, far.occlusion / mean_occl, k);
    return m;
}

// Ground material projected along all three axes, weighted by the normal (Golus,
// "Normal Mapping for a Triplanar Shader", whiteout blend), at `scale` × its tile size.
fn sample_triplanar(i: u32, tp: vec3<f32>, n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, pixel: f32, scale: f32) -> MatSample {
    let tile = mat_tile(i) * scale;
    let fade = mat_fade(tile, pixel) * mats.flags.x;
    if (fade <= 0.0) {
        return mat_mean(i, n);
    }
    var w = pow(abs(n), vec3<f32>(4.0));
    // Two projections, not three: the weakest one's weight comes off all three, so it
    // fades out as another overtakes it (biplanar mapping, Quilez 2020).
    w = max(w - min(w.x, min(w.y, w.z)), vec3<f32>(0.0)) + w * 1e-3;
    w /= (w.x + w.y + w.z);
    let sg = select(vec3<f32>(-1.0), vec3<f32>(1.0), n >= vec3<f32>(0.0));
    let period = 4096.0 / tile;
    let most = mat_most(scale, fade);
    let single = scale > 1.0 && trial_cut(CUT_TERRAIN_ROCK_SINGLE);
    var albedo = vec4<f32>(0.0);
    var packed = vec4<f32>(0.0);
    var nd = vec3<f32>(0.0);
    var wsum = 0.0;
    if (w.x > 0.02) {
        let flip = vec2<f32>(sg.x, 1.0);
        let tx = mat_fetch(i, tp.zy / tile * flip, dp1.zy / tile * flip, dp2.zy / tile * flip, period, most, single);
        var tn = unpack_tn(tx.normal);
        tn.x *= sg.x;
        nd += vec3<f32>(n.x * tn.z, tn.y + n.y, tn.x + n.z) * w.x;
        albedo += tx.albedo * w.x;
        packed += tx.normal * w.x;
        wsum += w.x;
    }
    if (w.y > 0.02) {
        let flip = vec2<f32>(sg.y, 1.0);
        let tx = mat_fetch(i, tp.xz / tile * flip, dp1.xz / tile * flip, dp2.xz / tile * flip, period, most, single);
        var tn = unpack_tn(tx.normal);
        tn.x *= sg.y;
        nd += vec3<f32>(tn.x + n.x, n.y * tn.z, tn.y + n.z) * w.y;
        albedo += tx.albedo * w.y;
        packed += tx.normal * w.y;
        wsum += w.y;
    }
    if (w.z > 0.02) {
        let flip = vec2<f32>(-sg.z, 1.0);
        let tx = mat_fetch(i, tp.xy / tile * flip, dp1.xy / tile * flip, dp2.xy / tile * flip, period, most, single);
        var tn = unpack_tn(tx.normal);
        tn.x *= -sg.z;
        nd += vec3<f32>(tn.x + n.x, tn.y + n.y, n.z * tn.z) * w.z;
        albedo += tx.albedo * w.z;
        packed += tx.normal * w.z;
        wsum += w.z;
    }
    let inv = 1.0 / max(wsum, 1e-4);
    return finish_sample(i, Texels(albedo * inv, packed * inv), normalize(nd), n, fade);
}

// Rock at three scales: faces and buttresses at 64× the tile for mountainsides kilometers
// away (skipped up close, where the terrain's own shape takes over), blocks at 8×, then the
// close-up texture.
fn sample_rock(l: u32, tp: vec3<f32>, n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, pixel: f32) -> MatSample {
    if ((TERRAIN_OFF & 2u) != 0u) {
        return sample_triplanar(l, tp, n, dp1, dp2, pixel, 1.0);
    }
    var huge = mat_mean(l, n);
    if (pixel > 0.1) {
        huge = sample_triplanar(l, tp, n, dp1, dp2, pixel, 64.0);
        let keep = smoothstep(0.1, 0.5, pixel);
        huge.normal = normalize(mix(n, huge.normal, keep));
        huge.detail = mix(vec3<f32>(1.0), huge.detail, keep);
    }
    let big = sample_triplanar(l, tp, huge.normal, dp1, dp2, pixel, 8.0);
    let near = sample_triplanar(l, tp, big.normal, dp1, dp2, pixel, 1.0);
    let mean_occl = max(mats.info[l * 2u + 1u].y, 0.3);
    var m = near;
    m.detail = sqrt(huge.detail * big.detail) * near.detail;
    m.height = mix(big.height, near.height, 0.6);
    m.occlusion = big.occlusion * near.occlusion / mean_occl;
    return m;
}

// Class `i` drawn from layer `l` (itself or its scan variant).
fn sample_layer(i: u32, l: u32, tp: vec3<f32>, n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, pixel: f32) -> MatSample {
    if (i == M_ROCK) {
        return sample_rock(l, tp, n, dp1, dp2, pixel);
    }
    return sample_planar(l, tp, n, dp1, dp2, pixel);
}

// A variant's own color against its class's: the palette color of the class times this is
// the variant's (greener moss, redder needles, darker wet sand, grayer cobbles), kept partway
// toward the palette so planets still color it. 1 for a variant without its scan.
fn variant_tint(i: u32, l: u32) -> vec3<f32> {
    let mv = mats.info[l * 2u].rgb;
    let mc = max(mats.info[i * 2u].rgb, vec3<f32>(1e-3));
    let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
    // Most of the change in brightness, a third of the change in hue.
    let lr = max(dot(mv, luma), 1e-4) / max(dot(mc, luma), 1e-4);
    let hue = (mv / mc) / lr;
    return clamp(pow(lr, 0.6) * pow(hue, vec3<f32>(0.35)), vec3<f32>(0.5), vec3<f32>(1.8));
}

// Class `i` at a pixel: its own layer, its scan variant, or across the narrow border between
// them both, blended by height (the taller texel wins, so moss and needles creep over the
// ground they meet instead of fading into it).
fn sample_ground(i: u32, tp: vec3<f32>, n: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, pixel: f32) -> MatSample {
    let vl = variant_layer(i);
    let v = select(0.0, mat_variant[i], vl != NO_LAYER);
    if (v <= 0.02) {
        return sample_layer(i, i, tp, n, dp1, dp2, pixel);
    }
    var b = sample_layer(i, vl, tp, n, dp1, dp2, pixel);
    b.detail *= variant_tint(i, vl);
    if (v >= 0.98) {
        return b;
    }
    let a = sample_layer(i, i, tp, n, dp1, dp2, pixel);
    let t = smoothstep(0.35, 0.65, v + (b.height - a.height) * 0.35);
    var m: MatSample;
    m.detail = mix(a.detail, b.detail, t);
    m.height = mix(a.height, b.height, t);
    m.normal = normalize(mix(a.normal, b.normal, t));
    m.roughness = mix(a.roughness, b.roughness, t);
    m.occlusion = mix(a.occlusion, b.occlusion, t);
    return m;
}

// ---- Parallax relief near the eye (parallax occlusion mapping: Tatarchuk 2006; the
// research is in game-engine-research/planets-wave2.md). Pebbles, clods and grit stand out
// of the ground by their material's height, shift as the eye moves and shade each other
// under a low sun. Heights of the material's texels (albedo alpha) span this much, meters.
var<private> RELIEF_M: array<f32, 9> = array<f32, 9>(
    0.02,   // grass (the turf between blades)
    0.05,   // forest floor: litter, roots and clods
    0.025,  // soil
    0.02,   // mud
    0.0,    // rock: triplanar, drawn without
    0.015,  // snow
    0.012,  // sand ripples
    0.022,  // gravel
    0.004,  // concrete
);

// One material's height for the march: its anti-tiling pair as `mat_fetch` picks it, fixed
// per pixel (the switch noise varies over tiles, not texels).
struct ReliefLayer {
    i: u32,
    tile: f32,
    oa: vec2<f32>,
    ob: vec2<f32>,
    f: f32,
    weight: f32,
};

fn relief_layer(cls: u32, tp: vec3<f32>, weight: f32) -> ReliefLayer {
    let i = layer_of(cls);
    let tile = mat_tile(i);
    let uv = tp.xz / tile;
    let k = pnoise3(vec3<f32>(uv * 0.25, f32(i) * 7.31), 4096.0 / tile * 0.25) * 8.0;
    let ia = floor(k);
    return ReliefLayer(i, tile, sin(vec2<f32>(3.0, 7.0) * ia), sin(vec2<f32>(3.0, 7.0) * (ia + 1.0)), fract(k), weight);
}

fn relief_height(l: ReliefLayer, xz: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> f32 {
    if (l.weight <= 0.0) {
        return 0.0;
    }
    let uv = xz / l.tile;
    cost_samples(gx / l.tile, gy / l.tile, 2.0);
    let a = textureSampleGrad(mat_albedo, mat_sampler, uv + l.oa, l.i, gx / l.tile, gy / l.tile).a;
    let b = textureSampleGrad(mat_albedo, mat_sampler, uv + l.ob, l.i, gx / l.tile, gy / l.tile).a;
    return mix(a, b, smoothstep(0.2, 0.8, l.f + (b - a) * 0.8)) * l.weight;
}

// Depth below the relief's top (meters) of the ground at `xz`.
fn relief_depth(a: ReliefLayer, b: ReliefLayer, amp: f32, xz: vec2<f32>, gx: vec2<f32>, gy: vec2<f32>) -> f32 {
    return (1.0 - relief_height(a, xz, gx, gy) - relief_height(b, xz, gx, gy)) * amp;
}

struct Relief {
    // Where the eye's ray meets the relief, as an offset of the tiling position (x, z).
    offset: vec2<f32>,
    // How much of the sun the relief hides there (0..1).
    shadow: f32,
};

// March the eye's ray down into the relief of the two strongest planar materials, then
// toward the sun from where it lands. `strength` fades it all out with distance.
fn relief(w: array<f32, 9>, tp: vec3<f32>, rel: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, strength: f32) -> Relief {
    var out = Relief(vec2<f32>(0.0), 0.0);
    var i0 = 99u;
    var i1 = 99u;
    for (var i = 0u; i < MAT_COUNT; i++) {
        if (RELIEF_M[i] <= 0.0 || w[i] <= 0.003) {
            continue;
        }
        if (i0 == 99u || w[i] > w[i0]) {
            i1 = i0;
            i0 = i;
        } else if (i1 == 99u || w[i] > w[i1]) {
            i1 = i;
        }
    }
    if (i0 == 99u) {
        return out;
    }
    let w0 = w[i0];
    let w1 = select(0.0, w[i1], i1 != 99u);
    let total = w0 + w1;
    let amp = (RELIEF_M[i0] * w0 + select(0.0, RELIEF_M[i1] * w1, i1 != 99u)) / total * strength;
    if (amp < 1e-4) {
        return out;
    }
    let a = relief_layer(i0, tp, w0 / total);
    let b = relief_layer(select(i0, i1, i1 != 99u), tp, w1 / total);
    let gx = dp1.xz;
    let gy = dp2.xz;
    // The materials lie flat along world X/Z, their relief along Y.
    let v = normalize(rel);
    let down = max(-v.y, 0.2);
    let along = v.xz / down;
    let steps = mix(8.0, 24.0, 1.0 - down);
    let dd = amp / steps;
    var d_prev = 0.0;
    var s_prev = relief_depth(a, b, amp, tp.xz, gx, gy);
    var d = 0.0;
    var s = s_prev;
    for (var k = 1; k <= 24; k++) {
        if (f32(k) > steps || d >= s) {
            break;
        }
        d_prev = d;
        s_prev = s;
        d = dd * f32(k);
        s = relief_depth(a, b, amp, tp.xz + along * d, gx, gy);
    }
    // Between the last step above the ground and the first below it (secant).
    let gap_prev = s_prev - d_prev;
    let gap = s - d;
    let t = saturate(gap_prev / max(gap_prev - gap, 1e-5));
    let hit = mix(d_prev, d, t);
    out.offset = along * hit;
    // Toward the sun: does the relief rise above the ray back up to the top?
    let sun = frame.sun_dir.xyz;
    if (sun.y > 0.02 && hit > amp * 0.05) {
        let climb = sun.xz / max(sun.y, 0.08);
        let p = tp.xz + out.offset;
        for (var k = 1; k <= 6; k++) {
            let dk = hit * (1.0 - f32(k) / 7.0);
            let sk = relief_depth(a, b, amp, p + climb * (hit - dk), gx, gy);
            out.shadow = max(out.shadow, saturate((dk - sk) / (0.06 * amp)));
        }
        out.shadow *= saturate(sun.y * 6.0);
    }
    return out;
}

// Cover `height` (0..1) with a layer of the given amount (0..1): low spots fill first, high
// ones last.
fn fill_low(amount: f32, height: f32) -> f32 {
    return smoothstep(height - 0.12, height + 0.12, amount * 1.5 - 0.25);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    if (MIRROR_CLIP && under_mirror(in.rel)) {
        discard;
    }
    if (trial_cut(CUT_GROUND_ONCE) && shade_skip(SKIP_SHOW_GROUND_ONCE)) {
        return vec4<f32>(0.0, 1.0, 0.0, 1.0);
    }
    return ground_color(in, GroundSteps(dpdx(in.rel), dpdy(in.rel), fwidth(in.climate.w)));
}

// How the ground changes from a pixel to the next one across (`dp1`) and down (`dp2`) on the
// pixel's own triangle: the surface point (camera-relative, m) and the altitude (`alt_step`,
// the sum of both steps' sizes, as `fwidth` gives it). `ground_color` takes them from its
// caller, so it needs no neighbor: the rasterizer's own in `fs_main`, the stored ones in
// `fs_once`.
struct GroundSteps {
    dp1: vec3<f32>,
    dp2: vec3<f32>,
    alt_step: f32,
};

// The sea's and the ice's waves at a place in the camera tile (m).
fn wave_height(tp: vec3<f32>) -> f32 {
    let wave_t = frame.time.x;
    return pnoise3(vec3<f32>(tp.x * 0.25, wave_t * 0.25, tp.z * 0.25), 1024.0) * 0.6
        + pnoise3(vec3<f32>(tp.x * 2.0 + 11.0, wave_t * 0.6, tp.z * 2.0), 8192.0) * 0.15;
}

// The ground's color at a pixel (pre-exposed HDR), from what its vertices carry there and
// `st`: once a pixel in `fs_once` (the main view), or in `fs_main` for every triangle that
// touches the pixel's 2x2 block (extra views, and the patches the night's lamps glow on).
//
// Grit on a beaten road: stones from a pea to a hen's egg pressed into the earth, a share
// `density` of 14 cm cells holding one. Returns the stones' height above the earth (m) and
// their cover (0..1), and in `.z` each stone's own shade (-1..1) for its color.
fn road_grit(p: vec2<f32>, density: f32) -> vec3<f32> {
    let cell = 0.14;
    let g = floor(p / cell);
    var best = vec3<f32>(0.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let c = g + vec2<f32>(f32(i), f32(j));
            let h = hash12(c * 1.37 + 17.1);
            if (h < density) {
                let o = vec2<f32>(hash12(c + 3.7), hash12(c + 9.1));
                let center = (c + 0.15 + 0.7 * o) * cell;
                // Mostly small, now and then a larger one.
                let s = hash12(c + 21.3);
                let r = mix(0.008, 0.035, s * s * s) + 0.012 * h / max(density, 1e-3);
                // Flattened and turned: an ellipse, its long axis anywhere.
                let a = hash12(c + 5.9) * 6.2832;
                let d = p - center;
                let q = vec2<f32>(d.x * cos(a) + d.y * sin(a), -d.x * sin(a) + d.y * cos(a)) / vec2<f32>(r, r * 0.7);
                let t = 1.0 - dot(q, q);
                if (t > 0.0) {
                    let top = sqrt(t) * r * 0.55;
                    if (top > best.x) {
                        best = vec3<f32>(top, smoothstep(0.0, 0.15, t), hash12(c + 13.3) * 2.0 - 1.0);
                    }
                }
            }
        }
    }
    return best;
}

// A grass sward is not a flat painted surface: its blades shade each other, so from any
// distance it reflects about half of what one sunlit blade does (MODIS visible albedo of
// grassland 0.09 against 0.10-0.13 for a blade), brightest looking down-sun (the hot spot,
// where the shadows hide behind the blades) and darkest looking into the sun.
const GRASS_SWARD_ALBEDO: f32 = 0.5;
// Leaves soak up blue light (chlorophyll) and a sward's depth deepens the color with every
// bounce between blades, so it is a greener, less gray green than one blade's texture.
const SWARD_TONE = vec3<f32>(1.0, 1.0, 0.65);

// The sward's reflectance against Lambert's, for the sun `l` and the eye `v` over ground `n`:
// the Rahman-Pinty-Verstraete model with grassland's fit (k 0.78, Θ -0.1, ρc 0.18; Rahman et
// al. 1993), divided by its value for sun and eye both 45° up and a quarter turn apart, so a
// meadow seen across the light keeps its palette color. The model's brightening toward the
// horizon is left out (views lower than 27° are taken as 27°): it grows without bound there,
// and the foliage module's blades, which stand in front of the sward up close, don't show it.
fn grass_sward(n: vec3<f32>, l: vec3<f32>, v: vec3<f32>) -> f32 {
    let mu_i = max(dot(n, l), 0.02);
    let mu_v = max(dot(n, v), 0.45);
    let k = 0.78;
    let theta = -0.1;
    let rho_c = 0.18;
    // (Nor its brightening under a low sun: the renderer lights with Lambert's cosine and
    // the sky, and this factor scales both, so on a slope turned from the sun it lit the
    // sky's share up.)
    let mu_s = max(mu_i, 0.35);
    let shape = pow(mu_s * mu_v * (mu_s + mu_v), k - 1.0);
    let cos_g = clamp(dot(l, v), -1.0, 1.0);
    let hg = (1.0 - theta * theta) / pow(1.0 + 2.0 * theta * cos_g + theta * theta, 1.5);
    // Distance between the sun's and the eye's directions projected on the ground: 0 at the
    // hot spot.
    let t_i = sqrt(max(1.0 - mu_i * mu_i, 0.0)) / mu_i;
    let t_v = sqrt(max(1.0 - mu_v * mu_v, 0.0)) / mu_v;
    let li = l - n * dot(n, l);
    let vi = v - n * dot(n, v);
    let cos_phi = dot(li, vi) / max(length(li) * length(vi), 1e-5);
    let big_g = sqrt(max(t_i * t_i + t_v * t_v - 2.0 * t_i * t_v * cos_phi, 0.0));
    let hot = 1.0 + (1.0 - rho_c) / (1.0 + big_g);
    // (1.649: the same for 45°, 45° and a quarter turn.)
    return clamp(shape * hg * hot / 1.649, 0.45, 1.9);
}

// In the ground colour map (`ground_map_on`, `fs_ground_map`) it returns the albedo (linear,
// alpha 1) as soon as it has it, and holds nothing that depends on the eye, the sun or the
// time: the woods' canopy and the farmland go by the distance from the map's centre (which
// stands for the eye) and the canopy starts where the rays' trees end; no crowns, no
// regolith's view and sun, the surf still at time 0 in a steady wind; no footprints; no
// debug view. (The prints' and the small craters' sun shading fade out at its 0.75 m pixels.)
fn ground_color(in: VertexOut, st: GroundSteps) -> vec4<f32> {
    let map = ground_map_on();
    if ((TERRAIN_OFF & 128u) != 0u || (!map && shade_skip(SKIP_TERRAIN))) {
        return vec4<f32>(0.1, 0.2, 0.05, 1.0);
    }
    let planet = planets[in.planet];
    let up = normalize(in.up);
    let n_geo = normalize(in.normal);
    let moisture = in.climate.x;
    let temp_c = in.climate.y;
    let mare = in.climate.z;
    let altitude = in.climate.w;
    var paint_w = in.ocean_paint.y;
    let variety = in.ocean_paint.z;
    let patches = in.ocean_paint.w;
    var pw = paint_weights(in);
    var tint = in.tint;
    // Beyond the near patches the vertices are too far apart for roads and field edges: the
    // paint map draws them per pixel (blended in by vertex spacing, so patches don't seam).
    // (Read only where it can show: the near patches leave it out.)
    let by_spacing = smoothstep(1.2, 2.5, in.lod.x);
    var mp: MapPaint;
    if (by_spacing > 0.0) {
        mp = map_paint(in.rel);
        cost_taps(8.0);
    }
    let by_map = mp.cover * by_spacing;
    if (by_map > 0.0) {
        var sum = 0.0;
        for (var l = 1u; l < 11u; l++) {
            pw[l] = mix(pw[l], mp.w[l], by_map);
            sum += pw[l];
        }
        paint_w = saturate(sum);
        let a = mix(tint.a, mp.tint.a, by_map);
        let c = tint.rgb * tint.a * (1.0 - by_map) + mp.tint.rgb * mp.tint.a * by_map;
        tint = vec4<f32>(c / max(a, 1e-4), a);
    }
    let tp = tiling_pos(in.rel);
    let dist = length(in.rel);
    // (What stands for the eye's distance in the map: along the ground from its centre.)
    let eye_dist = select(dist, length(in.rel.xz - ground_map_at.xy), map);
    // Ridge outlines: where a crest hides the slope behind it, a sliver of that back slope
    // thinner than a pixel still fills whole pixels (there is no anti-aliasing). Its normal,
    // turned from the eye and often from the sun, drew a dark line along every ridge. Such
    // pixels stand for the crest around them, so they are shaded as level ground.
    let to_eye = in.rel / -max(dist, 1e-6);
    let ndv = dot(n_geo, to_eye);

    let dp1 = st.dp1;
    let dp2 = st.dp2;
    let pixel = max(length(dp1), length(dp2));
    // (The pixel's short side: how large things look on the screen, however low the view.)
    let pixel_across = min(length(dp1), length(dp2));
    // The ground textures are filtered anisotropically (up to 16:1), so seen at a glancing
    // angle they stay sharp across the view while foreshortened along it: their detail lasts
    // as long as the pixel's narrow side is small. (Procedural patterns aren't filtered and go
    // by `pixel`, the long side.)
    let tex_pixel = max(min(length(dp1), length(dp2)), pixel / 16.0);
    // Seen from high up, pixels span hundreds of meters or more and vertices kilometers: the
    // per-vertex climate then draws blocky, straight-edged woods, meadows and snowfields.
    // Noise on the planet's surface, per pixel, gives those edges natural shapes.
    let far = smoothstep(40.0, 400.0, pixel);
    var far_n = vec2<f32>(0.5);
    if (far > 0.0) {
        far_n = far_noise(planet, in.rel, pixel);
    }
    // (A sliver: seen edge-on, turned away, and a whole triangle within a pixel or two.)
    let sliver = (1.0 - smoothstep(0.03, 0.15, ndv)) * saturate((dot(up, to_eye) - ndv) * 8.0)
        * smoothstep(0.1, 0.4, pixel / max(in.lod.x, 1e-3));
    // Capped so far-off lowland at grazing angles never blends toward sea.
    let alt_width = clamp(st.alt_step, 1e-3, 2.0);
    // The meter-scale detail noises are finer than a pixel wider than 2-3 m, where every use
    // has faded them out (`fine_fade`): there they settle to their middle, uncomputed.
    var detail_n = 0.5;
    var detail_f = 0.5;
    let detail_keep = 1.0 - smoothstep(2.0, 3.0, pixel);
    if (detail_keep > 0.0) {
        detail_n = mix(0.5, tile_fbm(tp, 1.0, 4), detail_keep);
        detail_f = mix(0.5, pnoise3(tp * 8.0, 4096.0 * 8.0), detail_keep);
    }
    let macro_v = tile_fbm(tp, 1.0 / 64.0, 3);
    // Meter-scale clumps: every use fades them out by `clump_fade` (pixels wider than 12 m)
    // but the stones in river beds, so elsewhere they settle to their middle, uncomputed.
    let clump_fade = 1.0 - smoothstep(1.0, 12.0, pixel);
    var mid_v = 0.5;
    if (clump_fade > 0.0 || in.water.x > 0.002) {
        mid_v = tile_fbm(tp, 1.0 / 8.0, 3);
    }
    let patch_v = tile_fbm(tp, 1.0 / 32.0, 3);
    let meadow_v = tile_fbm(tp, 1.0 / 512.0, 3);

    // Sea: below sea level, with a smooth coastline between vertices. Seen from high up the
    // vertices are kilometers apart and the sea-level line across each triangle is straight,
    // so the coast drew the mesh's zigzag; there it wanders by up to a vertex spacing with the
    // per-pixel noise, into capes, bays and inlets.
    let coast_wander = (far_n.y - 0.5) * 1.6 * st.alt_step / max(pixel, 1e-3) * in.lod.x * far;
    // Beaches, shallows and the wash follow the same wandering coast.
    let coast_alt = altitude + coast_wander;
    let ocean = planet.params.w * saturate(0.5 - coast_alt / alt_width);
    // Waves, on the sea and on rivers' and lakes' ice, as far as they are drawn (pixels under
    // 8 m): their height's change to the next pixel across and down. (A bed shows them only
    // frozen over: open water is drawn over it by `fs_water`.)
    let frozen_beds = smoothstep(-2.0, -8.0, temp_c);
    var dw1 = 0.0;
    var dw2 = 0.0;
    if ((ocean > 0.0 || (in.water.x > 0.002 && frozen_beds > 0.0)) && pixel < 8.0) {
        let wave_h = wave_height(tp);
        dw1 = wave_height(tp + dp1) - wave_h;
        dw2 = wave_height(tp + dp2) - wave_h;
    }

    // Ground maps around the focus.
    let duv = deform_uv(in.rel);
    // (Never in the ground colour map: a print is a share of its 0.75 m texel, and every
    // step would have it drawn again.)
    let in_deform = inside01(duv) * maps.flags.x * (1.0 - ocean) * select(1.0, 0.0, map);
    let texel = 1.0 / maps.deform.w;
    // (Read inside the window only: everything they feed is scaled by `in_deform`.)
    var d0 = vec4<f32>(0.0);
    var dxp = 0.0;
    var dxn = 0.0;
    var dzp = 0.0;
    var dzn = 0.0;
    if (in_deform > 0.0) {
        d0 = textureSampleLevel(deform_tex, map_sampler, deform_st(duv), 0.0);
        dxp = textureSampleLevel(deform_tex, map_sampler, deform_st(duv + vec2(texel, 0.0)), 0.0).r;
        dxn = textureSampleLevel(deform_tex, map_sampler, deform_st(duv - vec2(texel, 0.0)), 0.0).r;
        dzp = textureSampleLevel(deform_tex, map_sampler, deform_st(duv + vec2(0.0, texel)), 0.0).r;
        dzn = textureSampleLevel(deform_tex, map_sampler, deform_st(duv - vec2(0.0, texel)), 0.0).r;
        cost_taps(5.0);
    }
    let layers = surface_layers(in.rel);
    // (The weather grid and the wear map.)
    cost_taps(1.0 + 2.0);

    // Worn paths: the wear, and its slope across the path (for the sunken bed's normal).
    let wear_raw = path_wear(in.rel) * (1.0 - ocean);
    var wear_grad = vec3<f32>(0.0);
    // How worn the ground a meter or so around is: people step off a path to pass each other,
    // so its margins are trodden too.
    var wear_near = 0.0;
    if (maps.wear_v.w > 0.5 && pixel < 1.0) {
        let r = 1.3;
        wear_near = 0.25 * (path_wear(in.rel + maps.wear_u.xyz * r) + path_wear(in.rel - maps.wear_u.xyz * r)
            + path_wear(in.rel + maps.wear_v.xyz * r) + path_wear(in.rel - maps.wear_v.xyz * r)) * (1.0 - ocean);
    }
    if (wear_raw > 0.003) {
        let e = maps.wear_origin.w * 0.75;
        let wu = maps.wear_u.xyz * e;
        let wv = maps.wear_v.xyz * e;
        wear_grad = (maps.wear_u.xyz * (path_wear(in.rel + wu) - path_wear(in.rel - wu))
            + maps.wear_v.xyz * (path_wear(in.rel + wv) - path_wear(in.rel - wv))) / (2.0 * e);
    }

    let print_fade = in_deform * (1.0 - smoothstep(maps.deform.z * 1.5, maps.deform.z * 8.0, pixel));
    let depth = d0.r * in_deform;
    let flattened = d0.g * in_deform;

    // Pattern fades: a pattern disappears once a pixel covers several of its cycles.
    let fine_fade = 1.0 - smoothstep(0.3, 3.0, pixel);
    let macro_fade = 1.0 - smoothstep(20.0, 200.0, pixel);

    // ---- Which ground is here: a palette color and a weight per material.
    let slope = 1.0 - saturate(dot(n_geo, up));
    let vegetation = planet.params.z;
    let veg = vegetation * smoothstep(-8.0, 6.0, temp_c);
    let meadow_fade = 1.0 - smoothstep(40.0, 400.0, pixel);
    // Ridge crests and gullies at the patch's vertex scale: crests are wind-blown, dry and
    // rocky; water, soil, trees and snow collect in gullies. Landforms only: fine patches
    // (craters, trenches, small bumps) keep their ground.
    let convex = in.lod.z * smoothstep(2.0, 8.0, in.lod.x);
    let crest = smoothstep(0.2, 0.7, convex);
    let gully = smoothstep(0.15, 0.6, -convex);
    // Seen from orbit a pixel spans many woods and fields: the land's colors follow its
    // climate region by region there. The patch noises at the scale of a few pixels drew it
    // as camouflage, sharp-edged blotches of sand, dry grass and woods tens of kilometers across.
    let orbit = smoothstep(500.0, 4000.0, pixel);
    let local_mix = 1.0 - 0.85 * orbit;
    let wet_bias = (macro_v - 0.5) * 0.35 * macro_fade + (meadow_v - 0.5) * 0.45 * meadow_fade
        + ((variety - 0.5) * 0.5 + (patches - 0.5) * 0.5 + (far_n.y - 0.5) * 0.6 * far) * local_mix
        + gully * 0.25 - crest * 0.2;
    var col: array<vec3<f32>, 9>;
    var w: array<f32, 9>;
    for (var i = 0u; i < MAT_COUNT; i++) {
        col[i] = vec3<f32>(0.5);
        w[i] = 0.0;
    }
    // Grass: lush to dry by moisture, with sunlit meadows and hay fields between the woods.
    var grass = mix(planet.colors[C_DRY].rgb, planet.colors[C_LUSH].rgb, smoothstep(0.2, 0.7, moisture + wet_bias));
    // (Patches come per vertex, kilometers apart from high up: the per-pixel noise breaks the
    // fields' edges there instead of drawing the mesh's squares.)
    let field = vegetation * smoothstep(0.56 - 0.06 * far, 0.64 + 0.06 * far, patches + (variety - 0.5) * 0.2 + (far_n.x - 0.5) * 0.5 * far)
        * smoothstep(4.0, 12.0, temp_c);
    grass = mix(grass, mix(planet.colors[C_DRY].rgb, planet.colors[C_LUSH].rgb, 0.45), field * 0.35);
    let worn = smoothstep(0.72, 0.84, patch_v + (patches - 0.5) * 0.3);
    grass = mix(grass, planet.colors[C_DRY].rgb, worn * 0.3 * smoothstep(0.1, 0.5, pixel));
    col[M_GRASS] = grass;
    // Bare ground (cold, barren, regolith) and dark maria.
    // Airless worlds from afar: maria with ragged, gradual shores, and in shades.
    let airless_far = far * (1.0 - vegetation);
    let mare_soft = saturate(mare + (far_n.y - 0.5) * 0.7 * airless_far);
    let mare_col = planet.colors[C_DARK].rgb * mix(1.0, 0.8 + 0.4 * far_n.x, airless_far);
    col[M_SOIL] = mix(planet.colors[C_SOIL].rgb, mare_col, mare_soft);
    // Woods: the forest floor up close, dark canopy from afar (the foliage module draws the
    // trees themselves).
    let forest_edge = (mid_v - 0.5) * 0.08 * clump_fade + (patch_v - 0.5) * 0.06 + (macro_v - 0.5) * 0.12 * macro_fade;
    // From orbit the woods' share of a pixel grows gradually with the wetness (a sharp
    // threshold traced the triangles of the vertices).
    let woodland = vegetation
        * smoothstep(0.40 - 0.1 * far - 0.12 * orbit, 0.52 + 0.1 * far + 0.15 * orbit, moisture * 0.6 + ((0.5 - patches) * 0.9 + (variety - 0.5) * 0.4 + (far_n.x - 0.5) * 0.9 * far) * local_mix + forest_edge + gully * 0.12 - crest * 0.12)
        * smoothstep(-6.0, 4.0, temp_c)
        * (1.0 - smoothstep(1800.0, 2600.0, altitude + (variety - 0.5) * 600.0));
    // Gallery woods: trees line the banks of rivers, in a ragged strip (on into dry country,
    // where nothing else grows).
    let gallery = vegetation
        * smoothstep(0.3, 0.65, in.water.z + (patch_v - 0.5) * 0.25 + (mid_v - 0.5) * 0.15 * clump_fade)
        * smoothstep(-6.0, 4.0, temp_c)
        * (1.0 - smoothstep(1800.0, 2600.0, altitude));
    let forest = max(woodland, gallery);
    // Needle trees in the cold: up mountains and toward the poles, mixed woods in between.
    // (`ForestCover` reports the same share, so the foliage module's trees match the paint.)
    let conifer = smoothstep(11.0, 3.0, temp_c + (variety - 0.5) * 5.0 + (macro_v - 0.5) * 3.0 * macro_fade + (moisture - 0.5) * 2.0);
    // From a couple of hundred meters the canopy (the foliage module draws trees near the camera,
    // and bare leaf litter there read as a brown hole in the land). Up close: ferns and grass
    // with patches of litter between them.
    // (In the map: where the rays have no trees, whose ground they would see from above.)
    let canopy = select(
        smoothstep(15.0, 90.0, dist),
        smoothstep(ground_map_at.z, ground_map_at.z + 40.0, eye_dist),
        map,
    );
    // Until a pixel spans a few meters, the canopy shows its trees: crowns with shade between
    // them inside the woods, and meadow between the last trees at their edges.
    // Crowns painted on the ground only pass for trees seen from well above them and from
    // high enough an angle (from lower down they read as flat discs: the canopy stays plain).
    let eye_height = dot(-in.rel, up);
    // (Never in the map: the rays' own leaves stop them, and the crowns' shade is the sun's.)
    let crown_k = canopy * (1.0 - smoothstep(1.5, 6.0, pixel)) * step(0.003, forest)
        * smoothstep(30.0, 80.0, eye_height) * smoothstep(0.15, 0.3, dot(to_eye, up))
        * select(1.0, 0.0, map);
    var crown = Crowns(1.0, vec2<f32>(0.0), 0.5, 0.0, 0.0);
    var woods = forest;
    if (crown_k > 0.0) {
        crown = crowns(tp, saturate(forest * 1.5 - 0.25), conifer, pixel, frame.sun_dir.xyz);
        woods = mix(forest, max(crown.cover, smoothstep(0.8, 1.0, forest)), crown_k);
    }
    let undergrowth = planet.colors[C_LUSH].rgb * vec3<f32>(0.6, 0.7, 0.55);
    let litter = mix(planet.colors[C_SOIL].rgb * vec3<f32>(0.75, 0.72, 0.65), undergrowth, 0.3);
    let forest_floor = mix(undergrowth, litter, smoothstep(0.6, 0.8, patch_v));
    // Dark needle woods and lighter broadleaf ones, and from high up stands of each.
    let needle = saturate(conifer + (far_n.y - 0.5) * 1.5 * far);
    let canopy_tone = mix(mix(vec3<f32>(0.5, 0.55, 0.7), vec3<f32>(0.56, 0.63, 0.42), far),
        mix(vec3<f32>(0.36, 0.44, 0.62), vec3<f32>(0.34, 0.45, 0.42), far), needle);
    col[M_FOREST] = mix(forest_floor, planet.colors[C_LUSH].rgb * canopy_tone, canopy);
    // Beaches and deserts. A beach is a strip some tens of meters wide above the water, its
    // width wandering along the coast: on a gentle coast it reaches only a little above the
    // sea, on a steeper one a few meters up. From afar the strip is far thinner than the
    // vertices that carry it, so it fades (it drew a white outline around every coast seen
    // from orbit).
    let nu = max(dot(n_geo, up), 0.05);
    let shore_tan = sqrt(max(1.0 - nu * nu, 0.0)) / nu;
    let beach_w = mix(40.0, 160.0, saturate((meadow_v - 0.35) * 2.5));
    let beach_top = clamp(shore_tan * beach_w, 0.8, 5.0);
    let beach_h = coast_alt + (mid_v - 0.5) * 0.5 * beach_top * clump_fade;
    let beach = vegetation * (1.0 - smoothstep(beach_top * 0.55, beach_top * 1.15, beach_h)) * step(-1.0, coast_alt) * (1.0 - 0.85 * smoothstep(30.0, 300.0, pixel));
    // Behind it, grass that salt and wind keep pale and thin.
    let dune = vegetation * planet.params.w * (1.0 - smoothstep(beach_top * 1.5, beach_top * 3.0, beach_h)) * step(0.0, coast_alt);
    // (From orbit the steppe thins into desert over a wide band of dryness: a narrow one cut
    // pale sand blotches out of the grass all over the dry country.)
    let desert = vegetation * (1.0 - smoothstep(0.08 - 0.06 * orbit, 0.22 + 0.16 * orbit, moisture + ((variety - 0.5) * 0.1 + (far_n.y - 0.5) * 0.15 * far) * local_mix)) * smoothstep(12.0, 22.0, temp_c);
    let sandy = saturate(beach + desert);
    col[M_SAND] = planet.colors[C_SAND].rgb;
    // Deserts are mostly stony plains and plateaus, browner and darker than the pale sand
    // seas between them.
    let reg = desert * smoothstep(0.42, 0.62, far_n.x + (variety - 0.5) * 0.3 + (macro_v - 0.5) * 0.2 * macro_fade);
    col[M_SAND] = mix(col[M_SAND], mix(planet.colors[C_SOIL].rgb * 1.6, planet.colors[C_ROCK].rgb, 0.4), reg * 0.6);
    // Rock on steep ground and bare alpine heights; scree below it. Coarse patches average
    // slopes out, so their thresholds are lower.
    // Grass and woods hold steeper ground below the tree line (rock shows on cliffs there).
    // Between grass slopes and cliffs, mountainsides are a patchwork: outcrops on spurs,
    // grass and scree in the hollows between them.
    let veg_hold = vegetation * (0.03 + 0.06 * (1.0 - smoothstep(1400.0, 2600.0, altitude + (variety - 0.5) * 600.0)));
    // (Mostly the land's own shape: rock on spurs and ribs, grass in the hollows and gullies
    // between them. Noise alone scattered green blobs over the faces like camouflage.)
    let outcrop = (macro_v - 0.5) * 0.2 * macro_fade + (mid_v - 0.5) * 0.1 * clump_fade
        + (far_n.y - 0.5) * 0.12 * far - convex * 0.14;
    let rock_slope = planet.params.y * (1.0 - 0.45 * smoothstep(4.0, 150.0, in.lod.x)) + veg_hold + outcrop;
    let alpine = smoothstep(2100.0, 3000.0, altitude + (variety - 0.5) * 800.0) * vegetation;
    // Sharp crests are bare rock even where their top is level, and mountain crests are stony;
    // rounded hills stay green.
    let sharp = smoothstep(0.5, 0.85, convex);
    let stony_crest = smoothstep(0.3, 0.6, convex) * smoothstep(600.0, 1400.0, altitude + (variety - 0.5) * 400.0);
    // Up close the edge between turf and rock is a line; from afar a pixel spans both, so the
    // change is gradual there (grass thinning out over the rock), not hard-edged patches.
    let rock_edge = 0.065 + 0.14 * smoothstep(1.0, 40.0, pixel);
    let rock = saturate(smoothstep(rock_slope - 0.015 - rock_edge, rock_slope - 0.015 + rock_edge, slope + (detail_n - 0.5) * 0.12 * fine_fade) + alpine * 0.8 + sharp * 0.8);
    // Weathered rock: warmer, iron-stained faces next to gray ones, water-darkened gullies.
    let stain = saturate((patch_v - 0.55) * 4.0) * macro_fade;
    let rock_col = mix(planet.colors[C_ROCK].rgb * (0.85 + 0.3 * variety), mare_col, mare_soft)
        * mix(vec3<f32>(1.0), vec3<f32>(1.08, 0.98, 0.86), stain * vegetation) * (1.0 - gully * 0.3);
    // Layered rock: bands along altitude, warped so they bend with the land, at 37 m and 10 m.
    let strata_h = altitude + (macro_v - 0.5) * 60.0 * macro_fade + (mid_v - 0.5) * 6.0 * clump_fade;
    let strata = sin(strata_h * 0.17) * 0.6 * (1.0 - smoothstep(4.0, 16.0, pixel))
        + sin(strata_h * 0.61 + 1.3) * 0.4 * (1.0 - smoothstep(1.0, 4.0, pixel));
    // Thick beds hundreds of meters apart, in canyon walls and big cliffs seen from afar.
    let beds_h = altitude + (macro_v - 0.5) * 300.0 * macro_fade;
    let beds = (sin(beds_h * 0.015) * 0.6 + sin(beds_h * 0.0048 + 2.0) * 0.4)
        * (1.0 - smoothstep(150.0, 600.0, pixel)) * (1.0 - 0.75 * vegetation);
    col[M_ROCK] = rock_col * (1.0 + strata * 0.1) * (1.0 + beds * 0.1);
    // Seen from kilometers a range's rock is not one gray: whole spurs and faces of buff, gray
    // and darker stone (other beds, other weathering), dark couloirs where water, shade and
    // lichen gather, and paler, fresher rock on the crests.
    // (Applied below, after paint and tint, so hand-made ranges get it too.)
    // Where water runs down cliffs it leaves streaks along the fall line, a few meters wide and
    // tens of meters long: dark varnish, and here and there a pale mineral stain. (World y is
    // up near the camera; elsewhere on a globe the streaks fade out.)
    let steep = smoothstep(0.35, 0.7, slope) * smoothstep(0.7, 0.9, abs(up.y)) * vegetation
        * (1.0 - smoothstep(8.0, 40.0, pixel));
    // Bedded cliffs: beds about nine meters thick, each its own shade of gray or buff. Each bed
    // weathers back from its top edge, so its face leans out toward the bottom (in shadow) and
    // back toward the top (lit), with a dark notch at the bedding plane; harder beds stand out
    // more.
    // (Only where rock can show: natural or painted. Elsewhere the rock's color goes unused.)
    let rock_shows = rock > 0.0 || pw[6] > 0.0;
    var bed_tilt = 0.0;
    let bed_fade = steep * (1.0 - smoothstep(1.0, 6.0, pixel));
    if (steep > 0.0 && rock_shows) {
        let bed_h = altitude + (macro_v - 0.5) * 40.0 * macro_fade + (patch_v - 0.5) * 4.0 * clump_fade;
        // (Uneven beds, five to thirteen meters.)
        let bh = (bed_h + 7.0 * sin(bed_h * 0.083 + 1.7)) / 9.0;
        let bed = floor(bh);
        let f = bh - bed;
        let hard = hash13(vec3<f32>(bed, 3.1, 7.7));
        let tone = hash13(vec3<f32>(bed, 11.3, 1.9));
        // (Gentle: from a few kilometers strong shades read as zebra stripes.)
        let bed_tone = mix(vec3<f32>(0.92, 0.93, 0.95), vec3<f32>(1.07, 1.03, 0.96), tone);
        col[M_ROCK] *= mix(vec3<f32>(1.0), bed_tone, steep * (1.0 - smoothstep(3.0, 15.0, pixel)));
        let profile = smoothstep(0.0, 0.85, f) * (1.0 - smoothstep(0.92, 1.0, f)) - 0.5;
        // Some stretches of cliff are massive rock with the bedding barely showing.
        let bedded = smoothstep(0.3, 0.6, macro_v + (variety - 0.5) * 0.4);
        bed_tilt = profile * mix(0.3, 1.0, hard) * mix(0.55, 1.0, bedded) * bed_fade;
        col[M_ROCK] *= 1.0 + bed_tilt * 0.2;
    }
    if (steep > 0.0 && rock_shows) {
        let s1 = pnoise3v(vec3<f32>(tp.x * 0.25, tp.y * 0.015625, tp.z * 0.25), vec3<f32>(1024.0, 64.0, 1024.0));
        let s2 = pnoise3v(vec3<f32>(tp.x * 0.0625, tp.y * 0.00390625 + 7.0, tp.z * 0.0625), vec3<f32>(256.0, 16.0, 256.0));
        let streak = ((s1 - 0.5) * (1.0 - smoothstep(1.0, 8.0, pixel)) + (s2 - 0.5) * 1.4) * steep;
        col[M_ROCK] *= mix(vec3<f32>(1.0), vec3<f32>(0.6, 0.58, 0.56), saturate(streak * 3.0 - 0.25))
            * mix(1.0, 1.15, saturate(-streak * 3.0 - 0.6));
    }
    let scree = (1.0 - rock) * saturate(smoothstep(rock_slope - 0.14, rock_slope - 0.04, slope) * 0.7 + alpine * 0.6 + stony_crest * 0.9);
    col[M_GRAVEL] = mix(mix(rock_col, planet.colors[C_SOIL].rgb, 0.35), mix(rock_col, col[M_SOIL], 0.6), 1.0 - vegetation);
    col[M_CONCRETE] = planet.colors[C_CONCRETE].rgb;
    col[M_MUD] = planet.colors[C_MUD].rgb;
    col[M_SNOW] = planet.colors[C_SNOW].rgb;

    // Worn, bare patches in open grassland, near the camera only: from afar they read as spots,
    // so there they are drier grass.
    let bare_near = 1.0 - smoothstep(0.1, 0.5, pixel);
    let bare_patch = worn * 0.8 * bare_near;
    w[M_GRASS] = max(veg - woods, 0.0) * (1.0 - bare_patch);
    w[M_FOREST] = min(woods, veg);
    w[M_SOIL] = 1.0 - veg + max(veg - woods, 0.0) * bare_patch;
    for (var i = 0u; i < MAT_COUNT; i++) { w[i] *= 1.0 - sandy; }
    w[M_SAND] = sandy;
    // Barren worlds: stones thrown out by impacts lie everywhere on the regolith, poking out
    // of the dust, and gather in stony patches.
    let barren = 1.0 - vegetation;
    let stony = w[M_SOIL] * barren * (0.3 + smoothstep(0.55, 0.8, patch_v + (detail_n - 0.5) * 0.3 * fine_fade) * 0.4);
    w[M_SOIL] -= stony;
    w[M_GRAVEL] += stony;
    for (var i = 0u; i < MAT_COUNT; i++) { w[i] *= 1.0 - scree; }
    w[M_GRAVEL] += scree;
    for (var i = 0u; i < MAT_COUNT; i++) { w[i] *= 1.0 - rock; }
    w[M_ROCK] += rock;
    // Past this a level's painted forest floor gives way to the woods' canopy.
    let painted_far = smoothstep(250.0, 500.0, eye_dist);
    // The rock's own shading so far (strata, beds, fall-line streaks), kept for painted rock:
    // a hand-made range takes its color from the paint and tint, and would lose it all.
    let rock_shade = col[M_ROCK] / max(rock_col, vec3<f32>(1e-3));
    // Painted ground, each layer by its weight (snow and mud paint are overlays, below).
    let paint_base = saturate(paint_w - pw[1] - pw[2]);
    for (var i = 0u; i < MAT_COUNT; i++) { w[i] *= 1.0 - paint_base; }
    for (var l = 3u; l < 11u; l++) {
        var p = pw[l];
        // Painted earth (yards, verges, tracks) meets turf in a torn edge, clumps of grass
        // holding on and bare earth biting in, not a smooth fade from green to brown.
        if (l == 4u && p > 0.0 && p < 1.0) {
            let tear = (mid_v - 0.5) * 0.6 * clump_fade + (detail_n - 0.5) * 0.5 * fine_fade + (patch_v - 0.5) * 0.25 * macro_fade;
            let q = smoothstep(0.3, 0.7, p + tear * (1.0 - p) * p * 4.0);
            p = q;
        }
        if (p > 0.0) {
            let m = paint_material(l);
            // The layer's color for its share of the material. (Painted woods seen from past
            // their near trees are canopy, as natural woods are: see `floor_kept`.)
            let own = select(1.0, 1.0 - canopy * painted_far, l == 10u);
            col[m] = mix(col[m], paint_color(planet, l), own * p / max(w[m] + p, 1e-4));
            w[m] += p;
        }
    }
    // Hand-made ground's tint (fields, roads): its color with each material's texture detail.
    // Snow and mud lie on top of the ground and keep their own colors. A tint as white as snow
    // is the level's snow: it settles as snow below (per pixel), and the ground it leaves bare
    // keeps its own color instead of turning white in the shape of the vertex grid.
    // (Far vertices carry the mean over their cell, so a tint partly snow is part white: that
    // share is snow, and the rest of the color is the ground's.)
    let tint_white = smoothstep(0.22, 0.75, min(tint.r, min(tint.g, tint.b)));
    let tint_ground = clamp((tint.rgb - SNOW_TINT * tint_white) / max(1.0 - tint_white, 0.05), vec3(0.0), vec3(1.0));
    let tint_a = tint.a * (1.0 - tint_white);
    if (tint_a > 0.001) {
        for (var i = 0u; i < MAT_COUNT; i++) {
            // (Not over painted woods' canopy, seen from afar. A region's tint is its grass's
            // color, its season's: the floor of its natural woods, leaf litter in the trees'
            // shade, takes only a little of it.)
            let litter_own = mix(0.35, 1.0, saturate(pw[10] / max(w[M_FOREST], 1e-4)));
            let own = select(1.0, (1.0 - canopy * painted_far) * litter_own, i == M_FOREST);
            if (i != M_SNOW && i != M_MUD) { col[i] = mix(col[i], tint_ground, tint_a * own); }
        }
    }
    // Turf on steep mountainsides, between the rocks, is thin, short and sun-dried: duller and
    // browner than a valley meadow, so it sits with the rock instead of glowing against it.
    let steep_turf = smoothstep(rock_slope - 0.3, rock_slope + 0.02, slope) * vegetation;
    col[M_GRASS] = mix(col[M_GRASS], mix(col[M_GRASS], planet.colors[C_DRY].rgb, 0.5) * 0.85, steep_turf * 0.75);
    col[M_ROCK] *= mix(vec3<f32>(1.0), clamp(rock_shade, vec3<f32>(0.5), vec3<f32>(1.5)), saturate(pw[6] * 4.0 + tint_a));
    let lith = smoothstep(0.3, 0.7, tile_fbm(tp + 913.0, 1.0 / 900.0, 3) + (variety - 0.5) * 0.3);
    col[M_ROCK] *= mix(vec3<f32>(0.86, 0.89, 0.94), vec3<f32>(1.1, 1.02, 0.9), lith)
        * mix(1.0, 0.7, gully) * mix(1.0, 1.08, sharp);
    // In warm, wet country bare rock never stays pale: algae, moss and lichen film it dark gray
    // green within years (tropical karst, rainforest crags), so cliffs and outcrops sit among
    // the trees instead of glaring out of them. Least on dry crests, most in damp hollows.
    let film = smoothstep(0.25, 0.65, moisture + wet_bias * 0.5) * smoothstep(8.0, 22.0, temp_c) * vegetation;
    col[M_ROCK] = mix(col[M_ROCK], col[M_ROCK] * vec3<f32>(0.46, 0.53, 0.43), film * 0.85);
    // Grassland seen from a few hundred meters (a town builder's camera, a hillside) is never
    // one color: clumps a few meters across, damp and dry patches tens of meters across, whole
    // bleached knolls and greener hollows. A hand-made tint flattens the climate's own patches,
    // so these lie over any tint. (Reuses the noises above: no extra cost.)
    let gb_lum = 1.0 + (mid_v - 0.5) * 0.7 * clump_fade + (patch_v - 0.5) * 0.8 * macro_fade
        + (macro_v - 0.5) * 0.6 * macro_fade + (meadow_v - 0.5) * 0.5 * meadow_fade;
    let gb_dry = smoothstep(-0.12, 0.22, (patch_v - 0.5) * 0.9 * macro_fade + (macro_v - 0.5) * 0.7 * macro_fade
        + (meadow_v - 0.5) * 0.6 * meadow_fade - gully * 0.25 + crest * 0.2);
    var gb = col[M_GRASS] * gb_lum;
    gb = mix(gb * vec3<f32>(0.9, 1.0, 0.92), gb * vec3<f32>(1.14, 1.03, 0.74), gb_dry * 0.75);
    col[M_GRASS] = mix(col[M_GRASS], gb, vegetation);
    col[M_SOIL] *= mix(1.0, 1.0 + (patch_v - 0.5) * 0.6 * macro_fade + (mid_v - 0.5) * 0.5 * clump_fade, vegetation);
    // ---- Worn paths. The edge of a path is ragged (turf holds on in tufts, bare earth bites
    // into it), and a well-used one has a bare middle and a trodden margin. Grass and leaf
    // litter are trodden flat and pale, then thin to packed earth; gravel is pushed aside
    // from the middle; sand is churned and darker.
    var wear = 0.0;
    var path_bare = 0.0;
    if (wear_raw > 0.003 || wear_near > 0.003) {
        // (Tufts a hand or two across, clumps of a meter.)
        let tufts = (tile_fbm(tp, 4.0, 2) - 0.5) * (1.0 - smoothstep(0.01, 0.12, pixel));
        let ragged = (detail_n - 0.5) * 0.5 * fine_fade + tufts * 0.55;
        wear = saturate(wear_raw + ragged * smoothstep(0.02, 0.25, wear_raw));
        let trod = max(smoothstep(0.04, 0.4, wear), smoothstep(0.05, 0.5, wear_near + tufts * 0.3) * 0.7);
        path_bare = smoothstep(0.45, 0.85, wear);
        // Turf gives way to earth; what is left of it is flattened, yellowed straw.
        let turf_lost = (w[M_GRASS] + w[M_FOREST]) * path_bare;
        w[M_GRASS] *= 1.0 - path_bare;
        w[M_FOREST] *= 1.0 - path_bare;
        w[M_SOIL] += turf_lost;
        col[M_GRASS] = mix(col[M_GRASS], mix(planet.colors[C_DRY].rgb, planet.colors[C_SOIL].rgb, 0.35) * 1.05, trod * 0.55);
        col[M_FOREST] = mix(col[M_FOREST], litter * 0.9, trod * 0.6 * (1.0 - canopy));
        // Gravel shoved aside: the middle of the track is finer and earthier.
        let shoved = w[M_GRAVEL] * path_bare * 0.55;
        w[M_GRAVEL] -= shoved;
        w[M_SOIL] += shoved;
        // Beaten earth: dusty and paler than the soil of bare patches (drier, and ground fine),
        // darker and firmer down the middle where the feet fall most.
        let soil_gray = vec3<f32>(dot(col[M_SOIL], vec3<f32>(0.3, 0.5, 0.2)));
        let dusty = mix(col[M_SOIL], soil_gray, 0.4) * 1.1;
        col[M_SOIL] = mix(col[M_SOIL], dusty * mix(1.0, 0.82, smoothstep(0.85, 1.0, wear_raw)), trod);
        col[M_SAND] *= mix(1.0, 0.88, trod);
    }
    // Grass grows in clumps whatever its color (natural, painted or tinted): straw-colored
    // tufts next to dark, dense ones, a couple of meters and several meters across, and
    // sunburnt and lush blue-green stretches tens of meters across.
    let tuft_fade = 1.0 - smoothstep(0.05, 0.5, pixel);
    var tuft = 0.0;
    if (tuft_fade > 0.0) {
        tuft = (tile_fbm(tp, 0.5, 2) - 0.5) * 2.0 * tuft_fade;
    }
    let clump = (mid_v - 0.5) * 2.0 * clump_fade + tuft * 0.5;
    let sward = (patch_v - 0.5) * 2.0 * macro_fade;
    let straw = planet.colors[C_DRY].rgb * 1.1;
    var grass_col = mix(col[M_GRASS], straw, saturate(clump) * 0.45 + saturate(sward - 0.2) * 0.25 + dune * 0.45);
    // Worlds of other stars: microbial mats (purple, red or orange) in blotches along the
    // shores and over wet lowlands, where Earth has salt grass and marsh.
    if (planet.far.w > 0.0) {
        let wet_low = smoothstep(0.62, 0.85, moisture) * (1.0 - smoothstep(40.0, 200.0, coast_alt));
        let blotch = smoothstep(0.38, 0.6, patch_v * macro_fade + 0.5 * (1.0 - macro_fade) + (mid_v - 0.5) * 0.5 * clump_fade);
        let mats = planet.far.w * saturate(dune * 1.5 + wet_low) * blotch * vegetation;
        grass_col = mix(grass_col, planet.colors[C_MUD].rgb * (0.8 + 0.4 * variety), mats);
    }
    grass_col *= (1.0 - saturate(-clump) * 0.35) * mix(vec3<f32>(1.0), vec3<f32>(0.88, 0.96, 1.05), saturate(-sward) * 0.5);
    // Hand-painted pasture (its tint sets one color) still lies across the land the way grass
    // grows: lusher and darker in hollows, sun-dried on crests and knolls, in drifts tens to
    // hundreds of meters across. (Natural grass has this in its own color already.)
    let lay = ((meadow_v - 0.5) * 2.5 * meadow_fade + (macro_v - 0.5) * 1.2 * macro_fade + (crest - gully) * 0.8) * tint.a;
    grass_col = mix(grass_col, straw, saturate(lay) * 0.5);
    grass_col *= mix(vec3<f32>(1.0), vec3<f32>(0.7, 0.85, 0.95), saturate(-lay));
    // Farmland, seen from a few hundred meters up and more: on level, mild, watered lowland in
    // settled country, the open grass gives way to fields (see `fields`): pasture and hay,
    // green crops, ripening and cut grain, ploughed and harrowed earth, and now and then
    // flowering rapeseed, with drier country growing more grain and wetter more grass. Near
    // the eye the ground stays as it was (the foliage module's grass grows there). From high
    // up, once fields are only a few pixels across, they settle to their mean color, and from
    // orbit to the land's own (the far look's).
    let field_k = planet.far_mean.w * (1.0 - smoothstep(250.0, 900.0, pixel)) * smoothstep(250.0, 700.0, eye_dist)
        * vegetation * (1.0 - paint_w) * (1.0 - tint.a);
    var farm = field_k * (1.0 - smoothstep(0.012, 0.035, slope))
        * smoothstep(3.0, 9.0, temp_c) * (1.0 - smoothstep(24.0, 30.0, temp_c))
        * smoothstep(0.12, 0.28, moisture + (variety - 0.5) * 0.1) * (1.0 - smoothstep(0.8, 0.95, moisture))
        * (1.0 - smoothstep(900.0, 1600.0, altitude + (variety - 0.5) * 400.0))
        * smoothstep(2.0, 12.0, coast_alt) * (1.0 - smoothstep(0.2, 0.5, in.water.z));
    if (farm > 0.002) {
        // Settled country, in stretches tens of kilometers across.
        let km = transpose(planet_rot(planet)) * (in.rel - planet.center.xyz) * 0.001;
        let settled = smoothstep(0.28, 0.42, pnoise3(km / 40.0 + vec3<f32>(3.1), 1.0e6) * 0.65 + pnoise3(km / 11.0 + vec3<f32>(8.7), 1.0e6) * 0.35);
        farm *= settled;
    }
    if (farm > 0.002) {
        let f = fields(planet, in.rel);
        // Fields come and go at the farmland's edges whole, not faded.
        let suited = farm / max(field_k, 1e-4);
        // (Seen at a glancing angle a field is foreshortened along the view only.)
        let blur = smoothstep(50.0, 160.0, sqrt(pixel * pixel_across));
        // (Where fields are a pixel or two across, the share of them farmed.)
        let farmed = mix(smoothstep(f.present - 0.03, f.present + 0.03, suited), suited, blur);
        let lush = planet.colors[C_LUSH].rgb;
        let dry = planet.colors[C_DRY].rgb;
        let soil = planet.colors[C_SOIL].rgb;
        // Dry country grows grain, wet country grass.
        let c = fract(f.crop + (0.5 - moisture) * 0.25);
        let pasture = mix(dry, lush, 0.6);
        let green = mix(lush, dry, 0.2) * vec3<f32>(0.85, 1.0, 0.8);
        let grain = dry * vec3<f32>(1.18, 1.02, 0.72);
        let stubble = dry * vec3<f32>(1.3, 1.22, 1.02);
        let ploughed = mix(soil, dry, 0.15) * 0.7;
        let harrowed = mix(soil, dry, 0.3) * 0.95;
        let hay = mix(dry, lush, 0.35) * 1.12;
        let rape = vec3<f32>(0.55, 0.47, 0.06);
        var crop = pasture * (0.92 + 0.16 * fract(f.crop * 7.3));
        if (c > 0.3) { crop = green; }
        if (c > 0.42) { crop = grain; }
        if (c > 0.58) { crop = stubble; }
        if (c > 0.68) { crop = ploughed; }
        if (c > 0.8) { crop = harrowed; }
        if (c > 0.88) { crop = hay; }
        if (c > 0.985) { crop = rape; }
        // Their mean, where fields are only a pixel or two across.
        let mean = pasture * 0.3 + green * 0.12 + grain * 0.16 + stubble * 0.1 + ploughed * 0.12
            + harrowed * 0.08 + hay * 0.105 + rape * 0.015;
        // Tramlines along the field, a tractor's boom apart.
        let tram = smoothstep(0.88, 0.96, abs(fract(f.rows / 18.0) - 0.5) * 2.0) * (1.0 - smoothstep(0.6, 2.5, pixel));
        crop *= 1.0 - tram * 0.12 * step(0.3, c) * step(c, 0.68);
        // Within a field: wetter and drier, thinner and thicker stretches.
        crop *= 1.0 + 0.12 * (patch_v - 0.5) * macro_fade;
        // Edges: a grass margin, or a hedgerow in old enclosed country; tracks between
        // the regions. (Thinner than a pixel, a line keeps its share of it.)
        var col_f = crop;
        let hedge_w = mix(2.5, 5.0, f.hedged);
        let hedge = (1.0 - smoothstep(max(hedge_w, pixel) * 0.5, max(hedge_w, pixel), f.edge)) * min(1.0, hedge_w / max(pixel, 1e-3));
        let hedge_col = mix(mix(dry, lush, 0.7), lush * vec3<f32>(0.42, 0.55, 0.4), f.hedged);
        col_f = mix(col_f, hedge_col, hedge * farmed);
        let track_w = 4.0;
        let track = (1.0 - smoothstep(max(track_w, pixel) * 0.5, max(track_w, pixel), f.track)) * min(1.0, track_w / max(pixel, 1e-3));
        col_f = mix(col_f, mix(soil, dry, 0.5) * 1.15, track);
        col_f = mix(col_f, mean, blur);
        grass_col = mix(grass_col, col_f, farm * max(farmed, track));
    }
    col[M_GRASS] = grass_col;
    // Bare ground in patches too: damper, darker earth next to dry, pale stretches.
    let bare_v = 1.0 + (mid_v - 0.5) * 0.3 * clump_fade + (patch_v - 0.5) * 0.2 * macro_fade;
    col[M_SOIL] *= bare_v;
    col[M_SAND] *= bare_v;
    col[M_GRAVEL] *= bare_v;

    // ---- Scan variants (fields-and-forests row T2): where a class draws its variant layer.
    // Borders are narrow and wander with the noise, so few pixels sample both layers.
    let vn = (patch_v - 0.5) * 0.5 + (mid_v - 0.5) * 0.3 * clump_fade + (detail_n - 0.5) * 0.15 * fine_fade;
    for (var i = 0u; i < MAT_COUNT; i++) {
        mat_variant[i] = 0.0;
    }
    // Needle litter, cones and twigs where the woods are conifers.
    mat_variant[M_FOREST] = smoothstep(0.42, 0.58, needle + vn * 0.6);
    // Moss carpets in wet hollows, on cool and temperate ground.
    mat_variant[M_GRASS] = smoothstep(0.68, 0.8, moisture + wet_bias * 0.6 + gully * 0.3 + vn)
        * (1.0 - smoothstep(18.0, 26.0, temp_c)) * vegetation;
    // Rounded cobbles on river banks.
    mat_variant[M_SOIL] = smoothstep(0.45, 0.6, in.water.z + vn * 0.5) * vegetation;
    // Layered sedimentary rock in beds a few dozen meters thick between massive ones, warped
    // with the land like the cliffs' bedding.
    let bed_alt = altitude + (macro_v - 0.5) * 24.0;
    // (Uneven beds: the spacing itself wanders, 30 to 110 m from one band to the next.)
    let rock_bed = sin(bed_alt * 0.09 + 2.6 * sin(bed_alt * 0.019 + variety * 4.0) + variety * 6.0)
        + 0.35 * sin(bed_alt * 0.031 + 1.7);
    // Only some ranges are layered (a regional choice), the rest massive, and the bands fade
    // softly into each other. Where a pixel spans more than a few meters the two scans settle
    // to their mix, so a far range doesn't wear even zebra stripes of light and dark stone.
    let layered = smoothstep(0.3, 0.6, variety + (macro_v - 0.5) * 0.3 * macro_fade);
    let band = smoothstep(0.1, 0.8, rock_bed + vn * 0.5) * layered;
    mat_variant[M_ROCK] = mix(band, 0.4 * layered, smoothstep(1.5, 12.0, pixel));
    // Angular scree on natural slopes below cliffs; painted gravel (paths, yards) stays gravel.
    mat_variant[M_GRAVEL] = smoothstep(0.25, 0.45, scree + vn * 0.2) * saturate(1.0 - pw[9] * 4.0);
    // Wet, darker sand along the waterline.
    mat_variant[M_SAND] = (1.0 - smoothstep(beach_top * 0.12, beach_top * 0.3, beach_h + vn * beach_top * 0.2))
        * step(-1.0, coast_alt) * vegetation;

    // ---- Parallax relief within a few meters (pixels under about 3–8 mm).
    let relief_k = (1.0 - smoothstep(0.003, 0.008, tex_pixel)) * (1.0 - far) * mats.flags.x
        * select(1.0, 0.0, (TERRAIN_OFF & 4u) != 0u)
        // (Not on painted earth, packed flat by wheels and feet: the soil scan's relief is
        // its cracks, which the sun would pick out.)
        * (1.0 - 0.9 * saturate(pw[4] * 1.5));
    var rel_shift = Relief(vec2<f32>(0.0), 0.0);
    if (relief_k > 0.0) {
        rel_shift = relief(w, tp, in.rel, dp1, dp2, relief_k);
    }
    let tp_m = tp + vec3<f32>(rel_shift.offset.x, 0.0, rel_shift.offset.y);

    // ---- Sample the materials present and blend them by height: the three strongest here
    // (each material's weight less the fourth strongest's, so one fades out as another
    // overtakes it, with no seam). A fourth, fifth.. at the corners of fields, roads and
    // forest edges cost as much as the rest and hardly showed.
    var top = vec4<f32>(0.0);
    var wsum = 0.0;
    for (var i = 0u; i < MAT_COUNT; i++) {
        let v = w[i];
        wsum += v;
        if (v > top.w) {
            if (v > top.x) {
                top = vec4<f32>(v, top.xyz);
            } else if (v > top.y) {
                top = vec4<f32>(top.x, v, top.yz);
            } else if (v > top.z) {
                top = vec4<f32>(top.xy, v, top.z);
            } else {
                top.w = v;
            }
        }
    }
    var wt: array<f32, 9>;
    var wt_sum = 0.0;
    for (var i = 0u; i < MAT_COUNT; i++) {
        // (A trace of each keeps a tie among four from leaving none.)
        wt[i] = max(w[i] - top.w, 0.0) + w[i] * 1e-4;
        wt_sum += wt[i];
    }
    let wt_scale = wsum / max(wt_sum, 1e-4);
    for (var i = 0u; i < MAT_COUNT; i++) {
        wt[i] *= wt_scale;
    }
    var ms: array<MatSample, 9>;
    // Painted leaves are a level's forest floor and keep their litter, but only as far as its
    // trees are drawn: the woods a continent paints run on to the horizon, and past the
    // foliage module's near trees their floor drew the far hills brown.
    let floor_kept = saturate(pw[10] / max(w[M_FOREST], 1e-4)) * (1.0 - painted_far);
    var bh: array<f32, 9>;
    var hmax = -10.0;
    for (var i = 0u; i < MAT_COUNT; i++) {
        if (wt[i] > 0.003) {
            if ((TERRAIN_OFF & 1u) != 0u || shade_skip(SKIP_TERRAIN_TEXTURES)) {
                ms[i] = mat_mean(i, n_geo);
                // The ground colour map keeps a scan variant's own colour (wet sand, moss,
                // needles, cobbles, scree, rock bands), blended as `sample_ground` blends it:
                // with the means both heights are the same.
                let vl = variant_layer(i);
                if (map && vl != NO_LAYER) {
                    let t = smoothstep(0.35, 0.65, mat_variant[i]);
                    ms[i].detail *= mix(vec3<f32>(1.0), variant_tint(i, vl), t);
                }
            } else {
                ms[i] = sample_ground(i, tp_m, n_geo, dp1, dp2, tex_pixel);
            }
            // Natural woods from a distance are canopy, not leaf litter: no litter texture
            // there (painted leaves are a level's forest floor and keep theirs).
            if (i == M_FOREST) {
                let c = canopy * (1.0 - floor_kept);
                // (A canopy is darker than the crowns' sunlit tops: shade between and inside them.)
                // Stands of trees lighter and darker over tens of meters, and once crowns are too
                // small to draw, their speckle.
                let k = crown_k * c / max(canopy, 1e-4);
                let stand = 1.0 + (patch_v - 0.5) * 0.5 * macro_fade + (mid_v - 0.5) * 0.6 * clump_fade * (1.0 - k);
                ms[i].detail = mix(ms[i].detail, vec3<f32>(0.8 * stand), c);
                ms[i].normal = normalize(mix(ms[i].normal, n_geo, c));
                ms[i].height = mix(ms[i].height, 0.5, c);
                // Crowns: sunlit domes, each tree its own shade of green, over dark gaps.
                if (k > 0.0) {
                    let dome = normalize(n_geo + vec3<f32>(crown.slope.x, 0.0, crown.slope.y) * 0.5);
                    // Broadleaf greens, dark spruces (most of the trees in the cold) and now and
                    // then a pale birch.
                    let t = crown.tone;
                    let tree = select(select(mix(vec3<f32>(0.8, 0.86, 0.9), vec3<f32>(1.05, 1.03, 0.9), saturate((t - 0.2) / 0.65)),
                        vec3<f32>(1.2, 1.15, 0.8), t > mix(0.85, 0.97, conifer)), vec3<f32>(0.6, 0.72, 0.8), t < spruce_share(conifer));
                    let lit = mix(vec3<f32>(0.3), tree * 0.7 * (1.0 - crown.crevice * 0.5), crown.cover) * (1.0 - crown.shadow * 0.55);
                    ms[i].normal = normalize(mix(ms[i].normal, dome, k));
                    ms[i].detail = mix(ms[i].detail, lit, k);
                    ms[i].occlusion *= mix(1.0, mix(0.6, 1.0 - crown.crevice * 0.4, crown.cover), k);
                    ms[i].height = mix(ms[i].height, 0.5 + 0.5 * crown.cover, k);
                }
            }
            // A sward past a few tens of meters: its blades' bumps are far below a pixel and
            // shade each other (in `grass_sward`), so the texture's normals only add stripes
            // and glints; it is matte.
            if (i == M_GRASS) {
                let k = smoothstep(0.02, 0.1, pixel);
                ms[i].normal = normalize(mix(ms[i].normal, n_geo, 0.75 * k));
                ms[i].roughness = mix(ms[i].roughness, 0.92, k);
            }
            // Cliff faces: ribs and runnels down the fall line.
            if (i == M_ROCK && steep > 0.0) {
                let g = rock_ribs(tp, pixel) * steep;
                let nr = ms[i].normal;
                ms[i].normal = normalize(nr - (g - nr * dot(g, nr)) * 0.5);
                // Each bed's face leans back toward its top.
                ms[i].normal = normalize(ms[i].normal + up * bed_tilt * 0.9);
                ms[i].occlusion *= 1.0 - max(-bed_tilt, 0.0) * 0.5;
            }
            // Barren worlds' bare ground is powdery regolith, not the cracked earth of the
            // soil texture: most of its relief and pattern is smoothed away (small craters
            // stand in for it).
            // Beaten earth is smooth and fine: the cracks and clods of the soil texture are
            // trodden out of it.
            // So is a road's or a yard's painted earth: packed by wheels and feet, not dried
            // into plates (grit is pressed into it, below).
            if (i == M_SOIL && pw[4] > 0.0) {
                let k = 0.95 * saturate(2.0 * pw[4] / max(w[M_SOIL], 1e-4));
                ms[i].normal = normalize(mix(ms[i].normal, n_geo, k));
                ms[i].detail = mix(ms[i].detail, vec3<f32>(0.92 + 0.16 * detail_f) * mix(1.0, 0.94 + 0.12 * mid_v, clump_fade), k);
                ms[i].height = mix(ms[i].height, 0.4, k);
                // (The scan's ambient occlusion and roughness are its cracks too.)
                ms[i].occlusion = mix(ms[i].occlusion, 0.92, k);
                ms[i].roughness = mix(ms[i].roughness, 0.85, k);
            }
            if (i == M_SOIL && path_bare > 0.0) {
                let k = 0.7 * path_bare;
                ms[i].normal = normalize(mix(ms[i].normal, n_geo, k));
                ms[i].detail = mix(ms[i].detail, vec3<f32>(0.9 + 0.2 * detail_f), k);
                ms[i].height = mix(ms[i].height, 0.35, k);
            }
            if (i == M_SOIL && barren > 0.0) {
                let k = 0.9 * barren;
                ms[i].normal = normalize(mix(ms[i].normal, n_geo, k));
                ms[i].detail = mix(ms[i].detail, vec3<f32>(1.0), k);
                ms[i].height = mix(ms[i].height, 0.5, k);
            }
            // Plants creep over the edges of roads, plazas and beds and bare ground bites
            // into the turf: where growing and bare ground meet, the border wanders instead
            // of following the paint.
            let creep = select(-1.0, 1.0, i == M_GRASS || i == M_FOREST);
            bh[i] = ms[i].height + wt[i] + creep * (detail_n - 0.5) * 1.2 * fine_fade;
            hmax = max(hmax, bh[i]);
        }
    }
    var albedo = vec3<f32>(0.0);
    var nsum = vec3<f32>(0.0);
    var roughness = 0.0;
    var occlusion = 0.0;
    var ground_h = 0.0;
    var bsum = 0.0;
    // Swards of grass (and the forest's undergrowth and litter, as deep and as self-shaded) by
    // the sun and the eye (`grass_sward`); in the map, where nothing goes by the eye, their
    // mean. On worlds without plants the palette's "grass" is no sward.
    var sward_k = GRASS_SWARD_ALBEDO;
    if (!map) {
        let shade = grass_sward(n_geo, frame.sun_dir.xyz, to_eye);
        sward_k *= mix(1.0, shade, smoothstep(0.0, 0.08, dot(n_geo, frame.sun_dir.xyz)));
    }
    sward_k = mix(1.0, sward_k, saturate(vegetation * 4.0));
    var sward_b = 0.0;
    for (var i = 0u; i < MAT_COUNT; i++) {
        if (wt[i] > 0.003) {
            // From afar a pixel covers a mix of grounds in proportion to their weights. So do
            // grounds whose weights come from vertices tens of meters apart (painted ground on
            // distant slopes): a sharp edge there follows the triangles, drawing hard-edged
            // polygons of grass on the rock like camouflage.
            let coarse = smoothstep(12.0, 60.0, in.lod.x);
            let b = mix(max(bh[i] - hmax + 0.3, 0.0), wt[i], max(far, coarse));
            var k = vec3<f32>(1.0);
            if (i == M_GRASS) {
                k = sward_k * SWARD_TONE;
                sward_b += b;
            } else if (i == M_FOREST) {
                k = vec3<f32>(mix(sward_k, 1.0, canopy * (1.0 - floor_kept)));
            }
            albedo += col[i] * ms[i].detail * b * k;
            nsum += ms[i].normal * b;
            roughness += ms[i].roughness * b;
            occlusion += ms[i].occlusion * b;
            ground_h += ms[i].height * b;
            bsum += b;
        }
    }
    let inv_b = 1.0 / max(bsum, 1e-4);
    albedo *= inv_b;
    // Pebbles and clods shade the hollows beside them; the light is all one input, so the
    // sun's share comes off the albedo (as for footprints).
    albedo *= 1.0 - rel_shift.shadow * 0.45;
    occlusion *= 1.0 - rel_shift.shadow * 0.1;
    roughness *= inv_b;
    occlusion *= inv_b;
    ground_h *= inv_b;
    var n = normalize(select(n_geo, nsum, bsum > 1e-4));
    // Grit in beaten earth: small stones pressed into the road, more of them loose along its
    // edges where the wheels throw them. Up close only (a stone is a few centimeters).
    let grit_k = saturate(pw[4]) * (1.0 - smoothstep(0.006, 0.03, pixel)) * (1.0 - ocean);
    if (grit_k > 0.0) {
        let density = 0.22 + 0.3 * (1.0 - smoothstep(0.55, 0.95, pw[4]));
        let g0 = road_grit(tp.xz, density);
        let g1 = road_grit((tp + dp1).xz, density);
        let g2 = road_grit((tp + dp2).xz, density);
        n = bump(n, dp1, dp2, (g1.x - g0.x) * grit_k, (g2.x - g0.x) * grit_k);
        let stone = mix(vec3<f32>(0.16, 0.15, 0.135), albedo * 1.1, 0.35) * (1.0 + 0.4 * g0.z);
        albedo = mix(albedo, stone, g0.y * grit_k);
        roughness = mix(roughness, 0.62, g0.y * grit_k);
        // The earth hugs each stone's foot.
        occlusion *= 1.0 - 0.25 * grit_k * smoothstep(0.0, 0.006, g0.x) * (1.0 - g0.y);
    }
    // Hand-made hills (Brightsund's islands, the Valley's painted slopes) are smooth between
    // their vertices, where real hillsides seen from a few hundred meters are ribbed with rills
    // and spurs running down them. A bump of the shading only: the ground stays where its maker
    // put it, so nothing standing on it moves.
    let rill_k = smoothstep(0.1, 0.3, slope) * saturate(paint_base * 2.0) * smoothstep(0.15, 1.0, pixel)
        * (1.0 - smoothstep(25.0, 80.0, pixel)) * (1.0 - ocean);
    if (rill_k > 0.0) {
        let fall = n_geo - up * dot(n_geo, up);
        let down = fall / max(length(fall), 1e-4);
        let h0 = rill_height(tp, down);
        n = bump(n, dp1, dp2, (rill_height(tp + dp1, down) - h0) * rill_k, (rill_height(tp + dp2, down) - h0) * rill_k);
    }
    // Dry grassland (savanna, steppe, sun-bleached downs) is dotted with shrubs and tussocks a
    // meter or a few across, dark against the straw: from a town builder's camera that dotting
    // is what makes it read as dry country and not a smooth yellow cloth. One bush at most per
    // 7 m cell, lumpy edged; past a pixel of half a meter the dots blend to their average.
    let grass_rg = col[M_GRASS].r / max(col[M_GRASS].g, 1e-3);
    let scrub_dry = max(smoothstep(0.8, 1.2, grass_rg), smoothstep(0.32, 0.12, moisture) * smoothstep(0.6, 0.9, grass_rg));
    let scrub_k = scrub_dry * saturate(w[M_GRASS] * 1.5) * vegetation * (1.0 - ocean) * (1.0 - saturate(pw[4] * 2.0))
        * (1.0 - smoothstep(2.0, 8.0, pixel));
    if (scrub_k > 0.0 && !map) {
        let q = tp.xz / 6.0;
        let g = floor(q);
        let f = q - g;
        // Thickets along the draws and on damp ground, open stretches between.
        let dense = 0.08 + 0.62 * smoothstep(0.4, 0.7, patch_v + (macro_v - 0.5) * 0.4 + gully * 0.35 - crest * 0.2);
        let here = step(1.0 - dense, hash13(vec3<f32>(g.x, 913.0, g.y)));
        let c = vec2<f32>(hash13(vec3<f32>(g.x, 17.0, g.y)), hash13(vec3<f32>(g.x, 29.0, g.y))) * 0.36 + 0.32;
        let rr = hash13(vec3<f32>(g.x, 41.0, g.y));
        let r = 0.05 + 0.15 * rr * rr;
        // Two lobes and a ragged outline, never a disc.
        let c2 = c + (vec2<f32>(hash13(vec3<f32>(g.x, 53.0, g.y)), hash13(vec3<f32>(g.x, 67.0, g.y))) - 0.5) * r * 1.3;
        let wob = ((tile_fbm(tp + 71.0, 1.0 / 0.9, 2) - 0.5) * 0.8 + (detail_n - 0.5) * 0.3) * fine_fade;
        let v1 = (f - c) / r;
        let v2 = (f - c2) / (r * 0.8);
        let v = select(v2, v1, dot(v1, v1) < dot(v2, v2));
        let d = length(v) + wob;
        let bush = here * (1.0 - smoothstep(0.7, 1.0, d));
        // Its shadow on the ground, away from the sun.
        let sun_g = frame.sun_dir.xz / max(frame.sun_dir.y, 0.3);
        let fs = f + sun_g * r * 0.8;
        let ds = min(length((fs - c) / r), length((fs - c2) / (r * 0.8))) + wob;
        let shadow = here * (1.0 - smoothstep(0.6, 1.0, ds)) * (1.0 - bush);
        let vis = 1.0 - smoothstep(0.3, 0.9, pixel);
        let cover = mix(dense * 0.07, bush, vis);
        let tone = hash13(vec3<f32>(g.x, 83.0, g.y));
        let shrub = mix(vec3<f32>(0.03, 0.05, 0.012), vec3<f32>(0.06, 0.07, 0.022), tone);
        albedo = mix(albedo, albedo * 0.5, shadow * vis * scrub_k * 0.85);
        albedo = mix(albedo, shrub, cover * scrub_k * 0.9);
        // A rounded crown: lit on its sunny side, dark on the other.
        let dome = normalize(up + (vec3<f32>(v.x, 0.0, v.y)) * 0.6);
        n = normalize(mix(n, dome, bush * vis * scrub_k * 0.85));
        roughness = mix(roughness, 0.8, cover * scrub_k);
    }
    // Trodden earth (the painted dirt of a road, a lane or a yard) is never one flat tone:
    // mottled by damp and dust a meter or a few across, darker and richer where it meets the
    // turf (humus, bruised grass), scuffed into shallow heel marks and hollows up close.
    let earth_k = saturate(pw[4] * 1.5) * (1.0 - ocean);
    if (earth_k > 0.0 && !map) {
        let mottle = tile_fbm(tp + 211.0, 1.0 / 2.5, 3);
        let damp = smoothstep(0.42, 0.72, tile_fbm(tp + 57.0, 1.0 / 9.0, 3));
        // Packed earth is warmer and darker than the dust a dry tint paints it.
        albedo = mix(albedo, albedo * vec3<f32>(0.86, 0.8, 0.72), earth_k);
        albedo *= mix(1.0, (0.8 + 0.34 * mottle) * mix(1.0, 0.7, damp), earth_k);
        roughness = mix(roughness, roughness * 0.82, damp * earth_k);
        // Where the turf gives out: both grounds share the pixel.
        let verge = saturate(3.0 * sqrt(saturate(w[M_GRASS] + w[M_FOREST]) * saturate(pw[4])));
        albedo *= mix(vec3<f32>(1.0), vec3<f32>(0.72, 0.74, 0.66), verge * earth_k);
        let fine = earth_k * (1.0 - smoothstep(0.004, 0.025, pixel));
        if (fine > 0.0) {
            let s0 = tile_fbm(tp, 1.0 / 0.35, 2);
            let s1 = tile_fbm(tp + dp1, 1.0 / 0.35, 2);
            let s2 = tile_fbm(tp + dp2, 1.0 / 0.35, 2);
            n = bump(n, dp1, dp2, (s1 - s0) * 0.012 * fine, (s2 - s0) * 0.012 * fine);
            // The hollows hold the shade and the damp.
            albedo *= 1.0 - 0.12 * fine * (1.0 - s0);
        }
    }
    // Roads laid out across: two wheel ruts, darker and packed smooth, the crown between them
    // and the margins along the edges paler and loose, with more grit; ruts deeper on soft
    // ground and on narrow tracks. Seen from up to a few hundred meters (a rut is a dozen
    // pixels from 90 m up); never in the map.
    var rut_low = 0.0;
    let road_paint = saturate(paint_w - pw[2]);
    if (road_paint > 0.05 && pixel < 0.25 && !map) {
        let tk = track_at(in.rel);
        let on_road = tk.on * road_paint * smoothstep(tk.half_width + 0.3, tk.half_width - 0.4, abs(tk.across))
            * (1.0 - ocean) * (1.0 - smoothstep(0.12, 0.25, pixel));
        if (on_road > 0.0) {
            let soft = saturate(w[M_SOIL] + w[M_MUD] + w[M_SAND] + w[M_FOREST] + w[M_GRASS] + 0.4 * w[M_GRAVEL]);
            // Deeper in places, worn away to nothing in others; wider where the wheels wandered.
            let depth = (0.02 + 0.035 * soft) * mix(1.0, 1.4, 1.0 - smoothstep(1.5, 3.0, tk.half_width))
                * (0.4 + 1.0 * tile_fbm(tp, 1.0 / 16.0, 2)) * mix(0.45, 1.0, smoothstep(0.3, 0.55, tile_fbm(tp + 91.0, 1.0 / 64.0, 2)));
            let rut_half = 0.17 + 0.12 * tile_fbm(tp + 37.0, 1.0 / 8.0, 2);
            let wander = (tile_fbm(tp, 1.0 / 64.0, 2) - 0.5) * 0.7 + (tile_fbm(tp + 13.0, 1.0 / 8.0, 2) - 0.5) * 0.12;
            let pr = road_profile(tk.across, tk.half_width, wander, depth, rut_half);
            // The road's slope across: the profile a pixel across and down.
            let t1 = track_at(in.rel + dp1);
            let t2 = track_at(in.rel + dp2);
            let h1 = road_profile(t1.across, tk.half_width, wander, depth, rut_half).x;
            let h2 = road_profile(t2.across, tk.half_width, wander, depth, rut_half).x;
            let shown = on_road * step(0.5, t1.on) * step(0.5, t2.on);
            n = bump(n, dp1, dp2, (h1 - pr.x) * shown, (h2 - pr.x) * shown);
            // Packed, darker, a little damp in the ruts; the crown and margins paler, looser.
            albedo *= mix(1.0, 0.78, pr.y * on_road) * mix(1.0, 1.08, (pr.z + pr.w) * on_road);
            // Damp hollows and dusty humps a few meters across.
            albedo *= mix(1.0, 0.86 + 0.28 * tile_fbm(tp + 5.0, 1.0 / 5.0, 3), on_road);
            roughness = mix(roughness, roughness * 0.8, pr.y * on_road);
            occlusion *= 1.0 - 0.15 * pr.y * on_road;
            // Narrow tracks keep a strip of grass between the ruts.
            let median = pr.z * on_road * (1.0 - smoothstep(2.0, 2.8, tk.half_width))
                * smoothstep(0.35, 0.6, tile_fbm(tp, 1.0 / 6.0, 2) + (detail_n - 0.5) * 0.3 * fine_fade);
            albedo = mix(albedo, col[M_GRASS] * sward_k * SWARD_TONE * (0.9 + 0.2 * detail_f), median * 0.85);
            roughness = mix(roughness, 0.9, median);
            // Stones thrown to the margins by the wheels.
            let loose = pr.w * on_road * (1.0 - smoothstep(0.006, 0.03, pixel));
            if (loose > 0.0) {
                let gm = road_grit(tp.xz * 1.13 + 7.0, 0.45);
                let stone = mix(vec3<f32>(0.19, 0.18, 0.165), albedo * 1.35, 0.5) * (1.0 + 0.3 * gm.z);
                albedo = mix(albedo, stone, gm.y * loose);
            }
            rut_low = pr.y * on_road * smoothstep(0.015, 0.04, depth);
        }
    }
    if ((TERRAIN_OFF & 512u) != 0u) {
        return vec4<f32>(cost.x / 2048.0, min(cost.x / 256.0, 1.0), cost.y / 128.0, 1.0);
    }
    if ((TERRAIN_OFF & 256u) != 0u) {
        return vec4<f32>(pre_expose(albedo * 0.3), 1.0);
    }
    // Worn paths: beaten smooth, sunk a few centimeters below the ground beside them (deeper
    // in soft sand), rock polished by the feet.
    if (wear_raw > 0.003) {
        let soft = saturate(w[M_SOIL] + w[M_GRASS] + w[M_FOREST] + w[M_MUD]);
        // (The turf beside a path stands above it by its own thickness.)
        let sink = 0.07 * soft + 0.07 * saturate(w[M_SAND]) + 0.025 * saturate(w[M_GRAVEL]);
        n = normalize(mix(n, n_geo, path_bare * 0.55 * soft));
        let g = wear_grad - up * dot(wear_grad, up);
        n = normalize(n + g * sink);
        // Sand trampled into lumps and hollows.
        let churned = smoothstep(0.1, 0.5, wear) * saturate(w[M_SAND]) * (1.0 - smoothstep(0.05, 0.3, pixel));
        if (churned > 0.0) {
            n = normalize(n - churn_tilt(tp) * churned);
        }
        let polish = smoothstep(0.3, 0.9, wear) * saturate(w[M_ROCK] + w[M_CONCRETE]);
        roughness = mix(roughness, roughness * 0.6, polish);
        albedo *= 1.0 + 0.06 * polish;
        ground_h = mix(ground_h, ground_h * 0.4, path_bare * soft);
        // The turf's edge shades the margin of the path.
        let lip = smoothstep(0.35, 0.6, wear) * (1.0 - smoothstep(0.65, 0.95, wear)) * soft;
        occlusion *= 1.0 - 0.25 * lip;
    }
    // Large-scale variation beyond the textures' reach.
    albedo *= mix(1.0, 0.88 + 0.24 * macro_v, macro_fade) * mix(1.0, 0.9 + 0.2 * far_n.x, far)
        * mix(1.0, 0.8 + 0.4 * far_n.y, airless_far);
    // Sun hidden by the rims of craters too small for the shadow maps.
    var crater_shade = 0.0;
    // Pockmarks near the camera: craters from 2.5 m down to 30 cm, smaller than the shape's.
    if (barren > 0.0 && planet.params2.y > 0.0 && pixel < 0.5) {
        let pock = micro_craters(tp, up, frame.sun_dir.xyz, normalize(-in.rel), pixel, pixel_across);
        // (In the dust, and among the stones strewn on it.)
        let dusty = barren * saturate(w[M_SOIL] * 2.5);
        n = normalize(n - pock.grad * dusty);
        albedo *= 1.0 + pock.bright * dusty;
        crater_shade = max(crater_shade, pock.shadow * dusty);
        // The dust is never quite flat: gentle lumps and swales a meter or two across.
        let lump_k = (1.0 - smoothstep(0.05, 0.4, pixel)) * barren * w[M_SOIL];
        if (lump_k > 0.0) {
            let g = dust_lumps(tp) * lump_k;
            let tilt = vec3<f32>(g.x, 0.0, g.y);
            n = normalize(n - (tilt - up * dot(tilt, up)));
        }
    }
    // Craters too small for the vertices, and fresh craters' bright ejecta.
    if (planet.params2.y > 0.0 && planet.params2.z > 0.0) {
        let crater = crater_detail(planet, in.rel, altitude, pixel, pixel_across, in.lod.x);
        // Past the terminator the walls of real craters sit in the shadow of the land around
        // them (which these slopes cannot cast), so they only shade where the sun is up. (The
        // ground colour map keeps them as by day: they tilt the snow's slope, and the map does
        // not follow the sun.)
        let sun_up = select(smoothstep(-0.02, 0.2, dot(up, frame.sun_dir.xyz)), 1.0, map);
        n = normalize(n - crater.slope * sun_up);
        albedo *= 1.0 + crater.bright;
        crater_shade = max(crater_shade, crater.shadow);
        let ray = crater_rays(planet, in.rel, pixel) * (1.0 - vegetation);
        albedo = mix(albedo, max(albedo, planet.colors[C_ROCK].rgb * 1.25), ray * 0.75);
    }
    var porosity = (1.0 - rock * 0.6) * (1.0 - paint_w);
    for (var l = 1u; l < 11u; l++) { porosity += pw[l] * paint_porosity(l); }
    // A sward's sheen is hidden among its blades: seen low across a meadow, the sky it would
    // mirror is blocked by the blades in front (it drew hillsides pale gray).
    var reflectance = mix(0.5, 0.15, saturate(sward_b * inv_b) * smoothstep(0.01, 0.06, pixel) * saturate(vegetation * 4.0));
    var subsurface = 0.0;

    // ---- Footprints and tracks: normals from the print depth field, darker hollows.
    let cell = maps.deform.z;
    var grad = vec2<f32>(dxp - dxn, dzp - dzn) / (2.0 * cell) * 1.4;
    var print_depth = depth;
    var rim = saturate(-depth * 20.0);
    var pressed = 0.0;
    var print_sharp = 0.0;
    let sun = frame.sun_dir.xyz;
    let sun_flat = length(sun.xz);
    // Prints with a shape: their outline, walls and tread at pixel scale instead of the grid's
    // 4 cm cells (a dry boot print is a few millimeters deep: what shows is its crisp wall and
    // the lugs, caught by a low sun).
    var ids = vec2<u32>(0u);
    if (print_fade > 0.0) {
        let n_cells = i32(maps.deform.w);
        let window_cell = clamp(vec2<i32>(floor(duv * maps.deform.w)), vec2<i32>(0), vec2<i32>(n_cells - 1));
        ids = textureLoad(print_ids, (window_cell + vec2<i32>(maps.deform_base.zw)) % n_cells, 0).rg;
    }
    if (ids.x != 0u) {
        let g = in.rel.xz - maps.deform.xy;
        let span = cell * maps.deform.w;
        // How deep each print is now: the grid's depth at its middle against when it was
        // pressed (sand softens, snow fills in, digging wipes it).
        var amp = vec2<f32>(0.0);
        var relief = vec2<f32>(0.0);
        let tread_fade = 1.0 - smoothstep(0.004, 0.012, pixel);
        for (var k = 0; k < 2; k++) {
            let id = ids[k];
            if (id == 0u) { continue; }
            let p = prints[id - 1u];
            let now = textureSampleLevel(deform_tex, map_sampler, deform_st(p.at.xy / span), 0.0).r;
            let left = select(1.0, saturate(now / p.info.x), p.info.x > 1e-4);
            amp[k] = p.size.z * left;
            relief[k] = min(amp[k] * 0.35, 0.004) * tread_fade;
        }
        let e = max(pixel * 0.5, 0.0015);
        let p0 = prints_at(ids, g, amp, relief);
        let px = prints_at(ids, g + vec2<f32>(e, 0.0), amp, relief);
        let pz = prints_at(ids, g + vec2<f32>(0.0, e), amp, relief);
        print_sharp = p0.w * print_fade;
        grad = mix(grad, vec2<f32>(px.x - p0.x, pz.x - p0.x) / e, print_sharp);
        print_depth = mix(depth, p0.x, print_sharp);
        rim = mix(rim, p0.z, print_sharp);
        pressed = p0.y * print_sharp;
        // The wall nearest the sun shades the floor: march toward the sun over the prints.
        if (p0.x > 0.0005 && sun.y > 0.0 && sun_flat > 1e-3) {
            let amp_max = max(amp.x, amp.y);
            let reach = min(amp_max * sun_flat / sun.y, 0.3);
            let dir = sun.xz / sun_flat;
            var shade = 0.0;
            for (var k = 1; k <= 8; k++) {
                let s = reach * f32(k) / 8.0;
                let dk = prints_at(ids, g + dir * s, amp, relief).x;
                shade = max(shade, saturate((p0.x - dk - s * sun.y / sun_flat) / max(amp_max * 0.12, 0.0004)));
            }
            albedo *= 1.0 - shade * 0.6 * print_sharp * saturate(sun.y * 5.0);
        }
    }
    let print_n = normalize(n + vec3<f32>(grad.x, 0.0, grad.y));
    n = normalize(mix(n, print_n, print_fade));
    let hollow = saturate(print_depth * 6.0);
    occlusion *= 1.0 - hollow * 0.35 * print_fade;
    // Under a low sun a print's near wall shades its floor, which is what makes shallow prints
    // (sand) read as hollows rather than bumps. March the depth grid toward the sun: a cell whose
    // surface rises above the sun ray hides this point. Surface has no direct-light-only input,
    // so the shadow darkens the albedo by roughly the sun's share of the light.
    if (print_sharp < 0.99 && depth > 0.002 && print_fade > 0.01 && sun.y > 0.0 && sun_flat > 1e-3) {
        let step_uv = sun.xz / sun_flat * texel;
        let rise = cell * sun.y / sun_flat;
        var print_shadow = 0.0;
        for (var k = 1; k <= 6; k++) {
            let dk = textureSampleLevel(deform_tex, map_sampler, deform_st(duv + step_uv * f32(k)), 0.0).r;
            print_shadow = max(print_shadow, saturate((depth - dk - rise * f32(k)) / 0.004));
        }
        albedo *= 1.0 - print_shadow * 0.6 * print_fade * (1.0 - print_sharp) * saturate(sun.y * 5.0);
    }
    // Pressed ground is packed: its fine grains settle, so it reads a little darker and
    // smoother. Soil pushed up around it is loose and dry on top: a little lighter.
    albedo *= (1.0 - pressed * 0.1) * (1.0 + rim * 0.15);
    roughness = mix(roughness, roughness * 0.8, pressed);
    // Trampled grass: flattened blades read slightly darker and yellower.
    albedo = mix(albedo, albedo * vec3<f32>(0.78, 0.82, 0.62), flattened * 0.7);
    roughness = mix(roughness, 0.7, flattened * 0.5);

    // ---- Snow (cold climate, snowfall in the surface layers, painted snow). It settles on
    // ledges and fills hollows first; steep faces stay bare.
    let snow_slope = 1.0 - saturate(dot(n, up));
    let snow_line = planet.params.x;
    // From afar a pixel spans patchy, drifted and wind-scoured snow, so cover thins out
    // gradually instead of ending at a line.
    let climate_snow = smoothstep(snow_line + 2.0 + 1.5 * far, snow_line - 3.0 - 1.5 * far, temp_c + (detail_n - 0.5) * 4.0 * fine_fade + (variety - 0.5) * 3.0 + (patches - 0.5) * 2.0 + crest * 2.0 - gully * 3.0 + (far_n.x - 0.5) * 8.0 * far)
        * (1.0 - smoothstep(rock_slope - 0.02, rock_slope + 0.14, snow_slope + (detail_n - 0.5) * 0.1 * fine_fade));
    let fallen = layers.z;
    let weather_snow = smoothstep(0.004, 0.04, fallen + (detail_f - 0.5) * 0.01 * fine_fade)
        * (1.0 - smoothstep(0.55, 0.8, snow_slope));
    // Hand-made snow (snow paint, or a snow-white tint) comes per vertex, tens of meters apart
    // on far mountains: on its own it lies in straight-edged blocks across faces too steep to
    // hold it. Per pixel it settles like the climate's snow: off the steep faces, deeper in the
    // hollows, thinner on the crests, its edges ragged instead of following the triangles.
    let hand_snow = max(pw[2], tint_white * smoothstep(0.0, 0.5, tint.a));
    let hand_edge = ((patch_v - 0.5) * 0.6 * macro_fade + (macro_v - 0.5) * 0.5 * macro_fade
        + (mid_v - 0.5) * 0.3 * clump_fade + gully * 0.3 - crest * 0.2 + (far_n.x - 0.5) * 0.8 * far)
        * (0.25 + 3.0 * hand_snow * (1.0 - hand_snow));
    // A patch of lying snow thins out toward its rim (the paint's weight falls toward a half
    // there): grass and stones poke through it in clumps, and the thin snow over dark ground
    // reads gray. Beyond the rim lies a ring of matted, sodden ground the melt has just let go.
    let hand_own = 1.0 - saturate(max(climate_snow, weather_snow) * 2.0);
    let hand_thin = (1.0 - smoothstep(0.55, 0.95, hand_snow + (patch_v - 0.5) * 0.3 * macro_fade + (mid_v - 0.5) * 0.2 * clump_fade))
        * hand_own * smoothstep(0.0, 0.05, hand_snow);
    let hand_poke = mix(0.5, smoothstep(0.35, 0.7, mid_v * 0.5 + detail_n * 0.5), clump_fade);
    let painted_snow = smoothstep(0.3, 0.7, hand_snow + hand_edge)
        * (1.0 - smoothstep(rock_slope + 0.12, rock_slope + 0.32, snow_slope - gully * 0.12 + (detail_n - 0.5) * 0.1 * fine_fade))
        * (1.0 - hand_thin * hand_poke * 0.85);
    let melt_ring = smoothstep(0.01, 0.22, hand_snow + (mid_v - 0.5) * 0.12 * clump_fade + (patch_v - 0.5) * 0.1 * macro_fade)
        * hand_own * (1.0 - ocean);
    let snow_amount = saturate(max(max(climate_snow, weather_snow), painted_snow)) * (1.0 - ocean);
    var snow = 0.0;
    var glint = 0.0;
    var glint_n = up;
    if (snow_amount > 0.003) {
        // Prints and worn tracks pack the snow; a busy track is trodden to glossy ice.
        let track = smoothstep(0.08, 0.45, wear);
        // (Only the busiest tracks: most stay packed, gray snow.)
        let icy = smoothstep(0.85, 1.0, wear) * 0.6;
        snow = mix(fill_low(snow_amount, ground_h), snow_amount, far);
        // Deep prints in thin snow show the ground below.
        let snow_depth = max(fallen, painted_snow * 0.25 + climate_snow * 0.5);
        snow *= 1.0 - smoothstep(0.7, 1.0, depth / max(snow_depth, 1e-3)) * print_fade;
        // A blanket of snow softens the shapes under it: a dusting shows the ground's relief,
        // a deeper cover buries litter, grass and pebbles (rock keeps more of its shape). The
        // wind lays it in drifts.
        let bury = mix(0.6, 1.0, smoothstep(0.02, 0.12, snow_depth) * (1.0 - rock * 0.5));
        var soft = normalize(mix(n, n_geo, bury * snow));
        let drift_fade = 1.0 - smoothstep(0.5, 6.0, pixel);
        var drift = 0.0;
        if (drift_fade > 0.0) {
            drift = snow_drift(tp);
            let e = 0.25;
            let dh = vec2<f32>(snow_drift(tp + vec3<f32>(e, 0.0, 0.0)), snow_drift(tp + vec3<f32>(0.0, 0.0, e))) - drift;
            // Feet trample the drifts flat and churn the snow.
            soft = normalize(soft - vec3<f32>(dh.x, 0.0, dh.y) / e * drift_fade * (1.0 - track));
            if (track > 0.0) {
                soft = normalize(soft - churn_tilt(tp) * track * (1.0 - icy) * drift_fade * 1.5);
            }
        }
        let sm = sample_planar(M_SNOW, tp, soft, dp1, dp2, tex_pixel);
        // Prints and worn tracks pack the snow.
        let packed = max(saturate(depth * 12.0) * print_fade, track);
        // Drift crests a touch whiter, the hollows between them a touch grayer.
        var snow_col = col[M_SNOW] * sm.detail * mix(1.0, 0.82, packed) * mix(vec3(1.0), vec3(0.93, 0.96, 1.0), packed)
            * mix(1.0, 0.86 + 0.18 * far_n.x, far) * (1.0 + drift * 0.6 * drift_fade);
        // Old snow lying out is never paper white: thin at the rim it takes the gray of the
        // ground through it, and across the patch it is soiled and sun-cupped in soft blotches.
        snow_col *= mix(vec3(1.0), vec3(0.66, 0.7, 0.74), hand_thin * 0.8)
            * mix(1.0, 0.9 + ((macro_v - 0.5) * 0.3 + (patch_v - 0.5) * 0.3) * macro_fade + (mid_v - 0.5) * 0.3 * clump_fade, hand_own);
        // On barren worlds the ice holds the planet's dust: thin frost near the cap's edge and
        // on trough walls takes on the ground's tint, in streaks.
        if (barren > 0.0) {
            let margin = snow_line - temp_c + (macro_v - 0.5) * 10.0 * macro_fade + (far_n.x - 0.5) * 12.0 * far;
            let dusty = barren * (1.0 - smoothstep(6.0, 30.0, margin));
            snow_col *= mix(vec3<f32>(1.0), min(planet.colors[C_SOIL].rgb * 3.0, vec3<f32>(1.0)), vec3<f32>(0.55 * dusty));
        }
        albedo = mix(albedo, snow_col, snow);
        n = normalize(mix(n, sm.normal, snow));
        roughness = mix(roughness, mix(mix(sm.roughness, 0.45, packed), 0.2, icy), snow);
        albedo = mix(albedo, albedo * vec3<f32>(0.82, 0.87, 0.94), icy * snow);
        // The packed track sits below the soft snow beside it.
        let g = wear_grad - up * dot(wear_grad, up);
        n = normalize(n + g * 0.1 * snow);
        // Glints: here and there an ice crystal faces just right and flashes in the sun. In
        // cells at least a pixel across, one in sixteen holds a tilted mirror facet (lit below,
        // on top of the snow's own shading, which it leaves alone).
        if (pixel < 0.03) {
            let cell = exp2(ceil(log2(max(pixel * 1.5, 0.002))));
            let gp = floor(tp / cell);
            glint = step(0.94, hash13(gp + vec3<f32>(0.0, 71.3, 0.0))) * (1.0 - smoothstep(0.012, 0.03, pixel))
                * snow * (1.0 - packed);
            let tilt = vec3<f32>(hash13(gp + 1.7), hash13(gp + 5.3), hash13(gp + 9.1)) * 2.0 - 1.0;
            glint_n = normalize(n + tilt * 0.5);
        }
        occlusion = mix(occlusion, sm.occlusion, snow);
        subsurface = mix(subsurface, 0.35, snow);
        ground_h = mix(ground_h, 1.0, snow);
    }
    porosity *= 1.0 - snow;
    // The ground round a melting patch: grass laid flat and browned, soil dark with meltwater.
    // Mostly pale, flattened straw; dark and sodden in the dips (half and half from afar, so
    // the ring never draws as an outline).
    let ring = melt_ring * (1.0 - snow);
    let sodden = mix(0.45, smoothstep(0.4, 0.65, detail_n * 0.5 + mid_v * 0.5 - gully * 0.2), clump_fade);
    let ring_col = mix(vec3<f32>(0.2, 0.17, 0.11), albedo * vec3<f32>(0.55, 0.5, 0.42), sodden);
    albedo = mix(albedo, ring_col, ring * 0.8);
    roughness = mix(roughness, roughness * 0.7, ring * sodden);

    // ---- Rain: wet ground darkens and gets glossy, soil turns to mud, water pools.
    let rain_wet = layers.x;
    let wet = saturate(rain_wet) * porosity;
    // Bare soil turns to mud; grass stays grass (darker, with a sheen) unless it is trodden.
    let natural_bare = 1.0 - veg;
    let bare = natural_bare * (1.0 - paint_w) + pw[1] + pw[4] + pw[8] + pw[10];
    let trodden = saturate(depth * 25.0) * print_fade + flattened * 0.6 + path_bare;
    // Sand soaks water up and darkens far more than grass or stone, glossy where it is
    // saturated, but it drains too fast to turn to mud.
    let sand = saturate(w[M_SAND]);
    let soil_like = (1.0 - rock) * saturate(bare + trodden) * (1.0 - sand);
    let mud_amount = saturate(max(pw[1], wet * soil_like * smoothstep(0.55, 0.9, rain_wet) * 0.8)) * (1.0 - snow);
    var mud = 0.0;
    if (mud_amount > 0.003) {
        mud = fill_low(mud_amount, ground_h) * 0.9;
        let mm = sample_planar(M_MUD, tp, n, dp1, dp2, tex_pixel);
        albedo = mix(albedo, col[M_MUD] * mm.detail * mix(1.0, 0.85 + 0.3 * detail_f, fine_fade), mud);
        n = normalize(mix(n, mm.normal, mud));
        roughness = mix(roughness, mm.roughness * mix(1.0, 0.5, saturate(rain_wet)), mud);
        occlusion = mix(occlusion, mm.occlusion, mud);
        ground_h = mix(ground_h, mm.height * 0.6, mud);
    }
    // Water darkens more in the hollows, where it collects.
    let wet_here = wet * (1.0 + 0.4 * (0.5 - ground_h));
    let wet_dark = mix(mix(0.72, 0.5, soil_like), 0.55, sand * (1.0 - mud));
    albedo *= mix(1.0, wet_dark, saturate(wet_here));
    let wet_rough = mix(mix(0.55, 0.35, soil_like), 0.3, sand * (1.0 - mud));
    roughness = mix(roughness, wet_rough, saturate(wet_here) * 0.8);

    // Puddles: from the surface layers, in prints on soaked ground, and in the low spots of
    // soaked soil and mud.
    // Ragged puddle edges, only where the surface layers hold standing water.
    let puddle_level = select(-1.0, layers.y + (detail_n - 0.5) * 0.02, layers.y > 0.0005);
    let print_pool = smoothstep(0.015, 0.04, depth) * smoothstep(0.5, 0.85, rain_wet) * porosity;
    let water_line = smoothstep(0.7, 1.0, rain_wet) * 0.2 * max(soil_like * 0.5, mud) * porosity;
    let low_pool = smoothstep(water_line + 0.01, water_line - 0.04, ground_h) * step(0.01, water_line);
    // Ruts hold the rain in long pools after a wet spell, broken where the road rises.
    let rut_pool = rut_low * smoothstep(0.45, 0.8, rain_wet) * smoothstep(0.45, 0.7, tile_fbm(tp, 1.0 / 12.0, 2) + (detail_n - 0.5) * 0.15);
    let puddle = saturate(max(max(max(smoothstep(0.0, 0.015, puddle_level), print_pool), low_pool), rut_pool)) * (1.0 - snow) * (1.0 - ocean);
    // Rain's rings on standing water: their height's change to the next pixel across and down.
    let rings = saturate(frame.weather.w * 0.2) * (1.0 - smoothstep(0.02, 0.2, pixel));
    var dr1 = 0.0;
    var dr2 = 0.0;
    if (puddle > 0.0 && rings > 0.0 && frame.weather.w > 0.01) {
        let rate = frame.weather.w * 0.25;
        let ripple_h = rain_ripples(tp.xz, frame.time.x, rate);
        dr1 = (rain_ripples(tp.xz + dp1.xz, frame.time.x, rate) - ripple_h) * 0.004;
        dr2 = (rain_ripples(tp.xz + dp2.xz, frame.time.x, rate) - ripple_h) * 0.004;
    }
    let ripple_n = bump(up, dp1, dp2, dr1, dr2);
    let still = normalize(mix(up, ripple_n, rings));
    n = normalize(mix(n, still, puddle));
    albedo = mix(albedo, albedo * 0.35, puddle);
    roughness = mix(roughness, 0.04, puddle);
    reflectance = mix(reflectance, 0.354, puddle);

    // ---- Rivers and lakes: the beds of the channels and basins the shape carves (rivers.rs);
    // their water's surface is drawn over them after the opaque scene (`fs_water`). Where the
    // vertices resolve a channel its banks are sharp and a little ragged; from afar, where a
    // river is narrower than the vertices, it is a share of the pixel. Frozen in hard frost,
    // the ice is drawn here.
    let river_in = in.water.x;
    var river = 0.0;
    if (river_in > 0.002) {
        let crisp = 1.0 - smoothstep(2.0, 12.0, in.lod.x);
        let banks = smoothstep(0.35, 0.6, river_in + (detail_n - 0.5) * 0.25 * fine_fade);
        river = mix(river_in, banks, crisp) * (1.0 - ocean);
        // A strip of wet mud and gravel along the water's edge.
        let shore = smoothstep(0.03, 0.3, river_in) * (1.0 - river) * crisp * (1.0 - in.water.y / max(river_in, 1e-3));
        albedo = mix(albedo, mix(col[M_SOIL], planet.colors[C_ROCK].rgb, 0.4) * 0.7, saturate(shore) * 0.7);
        roughness = mix(roughness, 0.5, saturate(shore) * 0.5);
        let frozen = frozen_beds;
        // The bed: dark wet silt and gravel in rivers, finer, paler silt on lake floors, with
        // stones showing in patches. Under ice, the ice.
        let lake_share = saturate(in.water.y / max(river_in, 1e-3));
        let stones = smoothstep(0.45, 0.7, detail_n + (mid_v - 0.5) * 0.4) * (1.0 - lake_share);
        var bed_col = mix(planet.colors[C_SOIL].rgb * 0.42, planet.colors[C_SAND].rgb * 0.55, lake_share * 0.6);
        bed_col = mix(bed_col, planet.colors[C_ROCK].rgb * 0.45, stones * 0.6);
        bed_col = mix(bed_col, planet.colors[C_SNOW].rgb * 0.85, frozen);
        let ice_n = normalize(mix(up, bump(up, dp1, dp2, dw1, dw2), (1.0 - smoothstep(0.5, 8.0, pixel)) * 0.1));
        // From afar a river is narrower than the vertices: no sheet can lie in its channel, so
        // its share of the pixel is drawn here as glossy water over the bed (lakes keep their
        // sheet at every distance; `fs_water` fades a river's out as this fades in).
        let far_water = (1.0 - crisp) * (1.0 - lake_share) * (1.0 - frozen);
        let river_col = mix(planet.colors[C_OCEAN].rgb * vec3<f32>(0.75, 1.1, 0.85), planet.colors[C_SOIL].rgb * 0.5, 0.35);
        bed_col = mix(bed_col, river_col, far_water);
        albedo = mix(albedo, bed_col, river);
        n = normalize(mix(n, mix(mix(n, ice_n, frozen), up, far_water), river));
        roughness = mix(roughness, mix(mix(0.45, 0.5, frozen), 0.06, far_water), river);
        reflectance = mix(reflectance, mix(mix(0.5, 0.354, frozen), 0.354, far_water), river);
        occlusion = mix(occlusion, 1.0, river * max(frozen, far_water));
        subsurface = mix(subsurface, 0.0, river);
    }

    // ---- Scorch marks.
    let scorch = layers.w;
    albedo = mix(albedo, vec3<f32>(0.025, 0.023, 0.022), scorch * 0.9);
    roughness = mix(roughness, 0.95, scorch);

    // ---- Open sea.
    let sea_depth = max(-coast_alt, 0.0);
    // The wind roughens the sea: the mean square slope of its waves (Cox and Munk 1954) sets
    // how wide the sun's glitter spreads, and the waves it raises break higher on the shore.
    // (The map holds a steady 5 m/s: the wind is the one at the eye, gusts and all.)
    let wind = select(min(length(frame.wind.xz), 20.0), 5.0, map);
    let slope_var = 0.003 + 0.00512 * wind;
    let breaker = clamp(0.3 + 0.012 * wind * wind, 0.3, 2.5);
    let wave_period = 6.0 + 0.3 * wind;
    let coast_near = planet.params.w * (1.0 - smoothstep(8.0, 60.0, pixel));
    // Seen from high up, the shelf seas along the coasts are paler and greener, most of all
    // in warm water; cold seas are a deeper, greener blue than the subtropical ones.
    let shelf = exp(-sea_depth / 150.0) * far * (0.35 + 0.65 * smoothstep(5.0, 25.0, temp_c));
    let deep = mix(vec3<f32>(1.0), vec3<f32>(0.8, 1.05, 0.95), (1.0 - smoothstep(0.0, 20.0, temp_c)) * far);
    let deep_col = planet.colors[C_OCEAN].rgb * deep;
    // Water over the coastal shelf scatters more light back (silt, plankton) than the open
    // ocean: paler and greener, least in warm, clear seas.
    let warm = smoothstep(10.0, 22.0, temp_c);
    let coastal = exp(-sea_depth / 25.0) * mix(0.7, 0.45, warm);
    var water = mix(deep_col, deep_col * vec3(1.6, 3.2, 2.6), max(coastal, shelf * 0.55));
    // That water takes the red out of the light within a few meters and the blue and green
    // over tens: in the shallows the bed shows through it (sand, with dark beds of weed and
    // rock), turquoise over sand. Light goes down and back up, on a slant. Warm seas are the
    // clearest; cooler ones are greener and murkier.
    let murk = mix(vec3<f32>(0.42, 0.13, 0.13), vec3<f32>(0.32, 0.07, 0.04), warm);
    let through = exp(-murk * sea_depth * 2.5);
    let weed = smoothstep(0.58, 0.75, patch_v + (detail_n - 0.5) * 0.25 * fine_fade) * macro_fade;
    let bed = mix(planet.colors[C_SAND].rgb * 0.85, mix(planet.colors[C_ROCK].rgb * 0.35, planet.colors[C_LUSH].rgb * 0.3, 0.6), weed * 0.75);
    water = mix(water, bed, through);
    let wave_fade = 1.0 - smoothstep(0.5, 8.0, pixel);
    var wave_n = normalize(mix(up, bump(up, dp1, dp2, dw1, dw2), wave_fade * 0.6));
    var sea_rough = mix(0.12, 0.05, wave_fade);
    // The sun's glitter: the sun mirrored in every wave facet that tilts the right way, a lobe
    // as wide as the waves are steep (added after shading, below; the surface itself stays
    // glossy so the sky mirrors in it). Up close the waves drawn carry part of that slope;
    // the rest is ripples smaller than a pixel. GGX's long tails spread a lobe more than the
    // Beckmann one the slopes were measured with, so its width is taken a little lower.
    var glitter_a = 0.7 * sqrt(mix(slope_var, max(slope_var - 0.012, 0.0025), wave_fade));
    // Surf: the waves steepen and break where the water gets about as shallow as they are
    // high, and their white water runs in to the shore in lines along it (lines of equal
    // depth), each with a sharp front and a fading trail, broken into patches. Froth lines the
    // water's edge. Where the lines get finer than a pixel they blend into their average.
    let surf_depth = breaker * 1.3;
    // (The map holds the surf still, at time 0.)
    let sea_t = select(frame.time.x, 0.0, map);
    let line_phase = sea_depth / max(breaker * 0.45, 0.12) + sea_t / wave_period + (meadow_v - 0.5) * 3.0;
    let line_f = fract(line_phase);
    let surf_front = smoothstep(0.0, 0.05, line_f) * (1.0 - smoothstep(0.05, 0.6, line_f));
    let broken = smoothstep(0.25, 0.65, detail_n + (mid_v - 0.5) * 0.5 * clump_fade);
    // (How far the phase moves from a pixel to the next: the depth's step over a line's.)
    let lines = mix(surf_front * broken, 0.2, smoothstep(0.3, 1.0, st.alt_step / max(breaker * 0.45, 0.12)));
    let froth = (1.0 - smoothstep(0.03, 0.08 + breaker * 0.1, sea_depth)) * (0.55 + 0.45 * broken);
    var foam = saturate(lines * (1.0 - smoothstep(surf_depth * 0.6, surf_depth, sea_depth)) + froth) * coast_near;
    // Sea ice on cold seas: floes of snow-covered ice with dark leads of open water between
    // them, thinning out to drift ice at its edge.
    let ice_edge = -9.0 + (far_n.x - 0.5) * 6.0 + (macro_v - 0.5) * 3.0 * macro_fade;
    let sea_ice = smoothstep(ice_edge + 2.0, ice_edge - 2.0, temp_c) * planet.params.z;
    if (sea_ice > 0.0) {
        let floes = smoothstep(0.35, 0.5, far_n.y + (detail_n - 0.5) * 0.2 * fine_fade + (patch_v - 0.5) * 0.3 * macro_fade);
        let cover = sea_ice * mix(floes, 1.0, smoothstep(0.3, 1.0, sea_ice));
        water = mix(water, planet.colors[C_SNOW].rgb * (0.82 + 0.18 * far_n.x), cover);
        wave_n = normalize(mix(wave_n, up, cover));
        sea_rough = mix(sea_rough, 0.6, cover);
        foam *= 1.0 - cover;
    }
    // The beach the waves wash: dark wet sand up to where the biggest ones run, and the thin
    // sheet of each wave sliding up it and back, glossy, with froth along its edge.
    let runup = 0.2 + breaker * 0.6;
    let shore_h = coast_alt + (detail_n - 0.5) * 0.06 * fine_fade;
    let washed = (1.0 - smoothstep(runup * 0.8, runup * 1.2, shore_h)) * step(0.0, coast_alt) * coast_near * (1.0 - ocean);
    let surge = runup * (0.45 + 0.4 * sin(6.2832 * (sea_t / wave_period + (meadow_v - 0.5) * 0.7)));
    let swash = (1.0 - smoothstep(surge - 0.02, surge, shore_h)) * washed;
    let swash_edge = smoothstep(surge - 0.06, surge - 0.015, shore_h) * swash * broken;
    albedo = mix(albedo, albedo * 0.6, washed);
    roughness = mix(roughness, 0.4, washed);
    albedo = mix(albedo, mix(albedo * 0.7, water, 0.4), swash);
    roughness = mix(roughness, 0.06, swash);
    reflectance = mix(reflectance, 0.354, swash);
    n = normalize(mix(n, up, swash));
    albedo = mix(albedo, vec3<f32>(0.8, 0.82, 0.82), swash_edge * 0.8);
    roughness = mix(roughness, 0.5, swash_edge);
    water = mix(water, vec3<f32>(0.8, 0.82, 0.82), foam * 0.85);
    wave_n = normalize(mix(wave_n, up, foam));
    sea_rough = mix(sea_rough, 0.5, foam);
    albedo = mix(albedo, water, ocean);
    n = normalize(mix(n, wave_n, ocean));
    roughness = mix(roughness, sea_rough, ocean);
    reflectance = mix(reflectance, 0.354, ocean);
    occlusion = mix(occlusion, 1.0, ocean);
    subsurface = mix(subsurface, 0.0, ocean);

    // Gullies get less sky.
    occlusion *= 1.0 - gully * 0.25 * (1.0 - ocean);

    // Sliver pixels show the level crest.
    n = normalize(mix(n, up, sliver));

    // Debug views (RenderSettings.debug_view; never in the map).
    let debug_view = select(frame.counts.z, 0u, map);
    if (debug_view == 1u) {
        return vec4<f32>(n * 0.5 + 0.5, 1.0);
    }
    if (debug_view == 3u) {
        return vec4<f32>(vec3(sky_visibility(in.rel, n)), 1.0);
    }
    if (debug_view == 4u) {
        return vec4<f32>(vec3(screen_ao(in.rel)), 1.0);
    }

    // Regolith on airless worlds scatters light back the way it came (Lommel–Seeliger, mixed
    // with Lambert by phase angle as in the lunar-Lambert model): a full Moon is as bright at
    // its limb as in its middle and its relief fades under a high sun, and dust lit from
    // straight behind the viewer brightens (the opposition surge). The surface is lit as
    // Lambertian, so the difference goes into the albedo where the sun is up.
    // (The map's albedo is the Lambertian one: this goes by the eye and the sun.)
    let regolith = select(planet.params3.x, 0.0, map) * (1.0 - ocean);
    if (regolith > 0.0) {
        let v = normalize(-in.rel);
        let l = frame.sun_dir.xyz;
        let mu0 = dot(n, l);
        let phase = acos(clamp(dot(l, v), -1.0, 1.0));
        let share = regolith * mix(1.0, 0.5, smoothstep(0.0, 2.0, phase)) * smoothstep(0.0, 0.05, mu0);
        let lommel = 2.0 / max(mu0 + max(dot(n, v), 0.0), 0.6);
        albedo *= mix(1.0, lommel, share) * (1.0 + 0.3 * regolith * (1.0 - smoothstep(0.0, 0.2, phase)));
    }

    // Seen from far above, the environment map's sky is the camera's: on the night side
    // (past twilight) there is no sky to reflect.
    let own_sky = atmosphere_sky_ambient_weight(in.rel);
    if (own_sky > 0.0 && planet.params2.x > 0.5) {
        occlusion *= mix(1.0, smoothstep(-0.25, 0.05, dot(up, frame.sun_dir.xyz)), own_sky);
    }
    // The planet's look from afar: from high up the ground wears its colors (so the planet
    // doesn't change as the ground takes over from the far view); nearer, they tint the
    // ground's own at the scale of whole provinces.
    var far_w = 0.0;
    var far_glow = 0.0;
    if (planet.far.x >= 0.0) {
        let look = far_look(planet, transpose(planet_rot(planet)) * up, pixel);
        far_w = far_look_weight(pixel);
        let tint = clamp(look.rgb / max(planet.far_mean.rgb, vec3<f32>(1e-3)), vec3<f32>(0.4), vec3<f32>(2.5));
        albedo = mix(albedo * mix(vec3<f32>(1.0), tint, planet.far.y), look.rgb, far_w);
        far_glow = look.a * far_w;
    }
    // Lava worlds: the crust over open melt is darkest; the melt glows (below). From afar the
    // far look's melt takes over.
    var melt = 0.0;
    if (planet.params4.z > 0.0) {
        if (far_w < 1.0) {
            melt = lava_melt(planet, in.rel, tp, up, altitude, mare, pixel) * (1.0 - ocean) * (1.0 - far_w);
        }
        albedo = mix(albedo, vec3<f32>(0.03, 0.02, 0.018), melt);
        melt += far_glow;
    }
    // Barren worlds' ground is dust and dust-coated rock: a powder's grains scatter the light
    // every way and mirror no sky. (The material scans' roughness maps keep their smoother
    // patches, which caught the bright sky round the sun as pale, frost-like blotches all over
    // Mars's plains and canyon walls.)
    let powder = barren * (1.0 - snow) * (1.0 - ocean) * (1.0 - saturate(melt));
    roughness = mix(roughness, max(roughness, 0.95), powder);
    reflectance = mix(reflectance, min(reflectance, 0.3), powder);
    var s = default_surface();
    s.albedo = saturate3(albedo);
    if (map) {
        return vec4<f32>(s.albedo, 1.0);
    }
    s.roughness = clamp(roughness, 0.03, 1.0);
    s.reflectance = reflectance;
    s.normal = n;
    s.occlusion = occlusion;
    s.subsurface = subsurface;
    // The planet's own shadow past the terminator. An atmosphere's sun transmittance does
    // this already; on airless worlds relief on the night side that faces the sun would catch
    // it. Peaks standing far above the land around them (taken as 3 km over the datum) still
    // see the sun a little below their horizon.
    let to_sun = frame.sun_dir.xyz;
    var planet_lit = 1.0;
    if (planet.params2.x > 0.5) {
        let dip = sqrt(2.0 * max(altitude - 3000.0, 0.0) / planet.center.w);
        planet_lit = smoothstep(-dip - 0.015, -dip + 0.01, dot(up, to_sun));
    }
    planet_lit *= 1.0 - crater_shade;
    var color = pre_expose(s.albedo);
    if ((TERRAIN_OFF & 16u) == 0u) {
        color = shade_surface_shadowed(s, in.rel, planet_lit);
    }
    let glitter = ocean * (1.0 - foam);
    if (glitter > 0.0 && dot(n, to_sun) > 0.0 && planet_lit > 0.0) {
        let v = normalize(-in.rel);
        let h = normalize(to_sun + v);
        let nl = saturate(dot(n, to_sun));
        let nv = max(dot(n, v), 1e-3);
        let spec = d_ggx(saturate(dot(n, h)), glitter_a) * v_smith_ggx_correlated(nv, nl, glitter_a)
            * f_schlick(vec3<f32>(0.02), saturate(dot(v, h))) * nl;
        color += pre_expose(frame.sun_color.rgb * sun_transmittance(in.rel) * shadow_factor(in.rel, n) * planet_lit * spec * glitter);
    }
    // Snow glints: the sun mirrored in a crystal facet (a glossy GGX lobe; facets stacked in
    // the crystal reflect far more than one ice surface's 2 %).
    if (glint > 0.0 && dot(n, to_sun) > 0.0 && planet_lit > 0.0) {
        let v = normalize(-in.rel);
        let d = d_ggx(saturate(dot(glint_n, normalize(to_sun + v))), 0.08);
        let flash = d * 0.15 * 0.25 / max(dot(n, v), 0.2) * glint;
        color += pre_expose(frame.sun_color.rgb * sun_transmittance(in.rel) * shadow_factor(in.rel, n) * planet_lit * flash);
    }
    if (maps.flags.z > 0.5) {
        let level = ceil(in.lod.y - 1e-3);
        let tint = vec3<f32>(fract(level * 0.37), fract(level * 0.61 + 0.3), fract(level * 0.83 + 0.6));
        color *= mix(vec3(1.0), tint * 1.6 + 0.2, 0.6);
    }
    // Molten rock glows by its own light (a 1400 K black body's color, luma 1).
    if (melt > 0.0) {
        color += pre_expose(vec3<f32>(3.26, 0.43, 0.0) * planet.params4.z * melt);
    }
    // Towns and cities light the night side (from a few kilometers off; up close there are no
    // buildings to hold them). People live on mild, wet, low, gentle land, most by coasts and
    // rivers; not on the sea, ice, deserts or mountains, nor on hand-made ground.
    if (planet.params4.x > 0.0) {
        let night = smoothstep(0.03, -0.1, dot(up, to_sun)) * smoothstep(1500.0, 6000.0, dist);
        let hab = planet.params4.x * (1.0 - ocean) * (1.0 - smoothstep(0.0, 0.3, tint.a))
            * smoothstep(-6.0, 4.0, temp_c) * (1.0 - smoothstep(27.0, 35.0, temp_c))
            * mix(0.15, 1.0, smoothstep(0.05, 0.3, moisture + in.water.z))
            * (1.0 - smoothstep(800.0, 2500.0, altitude)) * (1.0 - smoothstep(0.12, 0.3, slope))
            * (0.55 + 0.45 * smoothstep(500.0, 0.0, altitude) + 0.8 * in.water.z);
        if (night * hab > 0.001) {
            let rot = planet_rot(planet);
            let local = transpose(rot) * up;
            color += pre_expose(night_lights(local * planet.center.w, planet.center.w, pixel) * night * hab);
        }
    }
    // The world's own lamps, from where the renderer stops lighting the ground with them.
    if (in.night.w >= 0.0) {
        let handoff = planet.params4.y;
        let night = smoothstep(0.03, -0.1, dot(up, to_sun)) * smoothstep(handoff, handoff * 1.25 + 50.0, dist);
        if (night > 0.0) {
            let local = transpose(planet_rot(planet)) * up;
            color += pre_expose(lamp_glow(in.night, local) * night);
        }
    }
    color = apply_fog(color, in.rel);
    return vec4<f32>(color, 1.0);
}


// ---------------------------------------------------------------- the ground once a pixel
// How the main view draws the ground (`RenderSettings::trial_cuts` bit `GROUND_ONCE`,
// lib_frame.wgsl `CUT_GROUND_ONCE`; render.rs `prepass_own`).
//
// Why: a pass that colors the ground from its triangles runs `ground_color` once for every
// triangle that touches a pixel's 2x2 block, 1.9 to 2.6 times a pixel on the ground at
// 1600x900 (engine-perf/triangle-view), and each run reads 30 to 65 texture probes besides its
// light. Drawing the patches for depth first and for color after also draws every vertex
// twice.
//
// How: the patches are drawn once, in a pass of the ground's own over the prepass's targets.
// `fs_ground` writes what the prepass needs (depth, normal, roughness, motion) and writes
// down what the vertices carry at the pixel (six targets, 52 bytes a pixel). In the scene
// pass one triangle over the screen runs `fs_once`: at every pixel whose prepass normal
// still carries the ground's tag (nothing was drawn in front of it since) it builds the
// pixel's `VertexOut` and its `GroundSteps` from the targets and the depth and colors it
// with `ground_color`.
//
// Not here: where the night's lamps glow on a patch (their place in the lamp page is per
// patch): those pixels get the prepass's plain tag, and `fs_main` colors them from the
// patches drawn again where the depth is still the ground's. Extra views (mirrors) draw the
// ground with `fs_prepass` and `fs_main`.

// What `fs_ground` writes in the prepass normal's fourth channel where the ground lies and
// `fs_once` is to color it: read as "written" by everything else (above 0.5, no subsurface).
const GROUND_TAG: f32 = 0.75;

@group(2) @binding(2) var once_a: texture_2d<f32>;      // normal (octahedral), moisture, temperature °C
@group(2) @binding(3) var once_b: texture_2d<f32>;      // `VertexOut.lod`
// Regional variety, local patches, and the depth's change to the next pixel across and down
// on the pixel's own triangle (as a share of the depth).
@group(2) @binding(4) var once_c: texture_2d<f32>;
// The altitude (m) and its change to the next pixel across plus down (`fwidth`).
@group(2) @binding(5) var once_altitude: texture_2d<f32>;
// Bytes: paint_a | paint_b | paint_c.xy, mare, river banks | painted, planet (7 bits) and the
// ocean flag, river and lake water, lake share.
@group(2) @binding(6) var once_paint: texture_2d<u32>;
@group(2) @binding(7) var once_tint: texture_2d<f32>;   // sqrt(color), amount

struct GroundOut {
    @location(0) normal: vec4<f32>,   // the prepass's: octahedral normal, roughness, tag
    @location(1) motion: vec2<f32>,   // the prepass's
    @location(2) a: vec4<f32>,
    @location(3) b: vec4<f32>,
    @location(4) c: vec4<f32>,
    @location(5) altitude: vec4<f32>,
    @location(6) paint: vec4<u32>,
    @location(7) tint: vec4<f32>,
};

@fragment
fn fs_ground(in: VertexOut) -> GroundOut {
    if (TERRAIN_CUT && in_cut(in.rel)) {
        discard;
    }
    let planet = planets[in.planet];
    // The prepass's part, as `fs_prepass` works it out.
    let layers = surface_layers(in.rel);
    cost_taps(5.0 + 1.0 + 2.0 + 8.0);
    let rain_wet = saturate(layers.x);
    let duv = deform_uv(in.rel);
    let depth = textureSampleLevel(deform_tex, map_sampler, deform_st(duv), 0.0).r * inside01(duv) * maps.flags.x;
    let snow = smoothstep(0.005, 0.03, layers.z);
    let pool = max(
        smoothstep(0.0005, 0.015, layers.y),
        smoothstep(0.015, 0.04, depth) * smoothstep(0.5, 0.85, rain_wet),
    );
    let ocean = in.ocean_paint.x * planet.params.w;
    let river = smoothstep(0.2, 0.6, in.water.x) * (1.0 - ocean);
    let water = max(pool * (1.0 - snow) * (1.0 - ocean), ocean);
    let up = normalize(in.up);
    let n_geo = normalize(in.normal);
    let n = normalize(mix(n_geo, up, water));
    let ground = mix(0.85 - 0.35 * rain_wet * (1.0 - snow), 0.45, river);
    let roughness = mix(ground, mix(0.04, 0.08, ocean), water);
    let pre = prepass_output(n, roughness, motion_clip(in.rel),
        prev_motion_clip(static_prev_rel(in.rel) - planet.motion.xyz));

    let z = in.clip.z;
    var out: GroundOut;
    out.normal = pre.normal;
    out.motion = pre.motion;
    // Where the night's lamps glow on the patch, `fs_main` colors the pixel.
    let glows = in.night.w >= 0.0 && dot(up, frame.sun_dir.xyz) < 0.03
        && length(in.rel) > planet.params4.y;
    out.normal.w = select(GROUND_TAG, 1.0, glows);
    out.a = vec4<f32>(oct_encode(n_geo), in.climate.x, in.climate.y);
    out.b = in.lod;
    out.c = vec4<f32>(in.ocean_paint.zw, vec2<f32>(dpdx(z), dpdy(z)) / max(z, 1e-30));
    out.altitude = vec4<f32>(in.climate.w, fwidth(in.climate.w), 0.0, 0.0);
    let flag = select(0u, 128u, in.ocean_paint.x > 0.5);
    out.paint = vec4<u32>(
        pack4x8unorm(in.paint_a),
        pack4x8unorm(in.paint_b),
        pack4x8unorm(vec4<f32>(in.paint_c, in.climate.z, in.water.z)),
        pack4x8unorm(vec4<f32>(in.ocean_paint.y, 0.0, in.water.x, in.water.y))
            | ((min(in.planet, 127u) | flag) << 8u),
    );
    out.tint = vec4<f32>(sqrt(max(in.tint.rgb, vec3<f32>(0.0))), in.tint.a);
    return out;
}

// What the ground's vertices carry at a pixel `fs_ground` wrote.
fn once_vertex(at: vec4<f32>, pixel: vec2<i32>, z: f32) -> VertexOut {
    let a = textureLoad(once_a, pixel, 0);
    let c = textureLoad(once_c, pixel, 0);
    let bits = textureLoad(once_paint, pixel, 0);
    let third = unpack4x8unorm(bits.z);
    let fourth = unpack4x8unorm(bits.w);
    let tint = textureLoad(once_tint, pixel, 0);
    let uv = (vec2<f32>(pixel) + 0.5) * frame.viewport.zw;
    var v: VertexOut;
    v.clip = vec4<f32>(at.xy, z, at.w);
    v.rel = (frame.inv_view * vec4<f32>(view_position(uv, z), 0.0)).xyz;
    v.planet = (bits.w >> 8u) & 127u;
    v.normal = oct_decode(a.xy);
    v.up = planet_up(planets[v.planet], v.rel);
    v.climate = vec4<f32>(a.zw, third.z, textureLoad(once_altitude, pixel, 0).r);
    v.ocean_paint = vec4<f32>(select(0.0, 1.0, (bits.w & 32768u) != 0u), fourth.x, c.xy);
    v.lod = textureLoad(once_b, pixel, 0);
    v.tint = vec4<f32>(tint.rgb * tint.rgb, tint.a);
    v.paint_a = unpack4x8unorm(bits.x);
    v.paint_b = unpack4x8unorm(bits.y);
    v.paint_c = third.xy;
    v.water = vec3<f32>(fourth.zw, third.w);
    v.night = vec4<f32>(0.0, 0.0, 0.0, -1.0);
    return v;
}

// The pixel's `GroundSteps`: the surface point at the next pixel across and down, on the
// plane of the pixel's own triangle (the depth is linear across the screen on it).
fn once_steps(v: VertexOut, pixel: vec2<i32>, z: f32) -> GroundSteps {
    let slope = textureLoad(once_c, pixel, 0).zw;
    let uv = (vec2<f32>(pixel) + 0.5) * frame.viewport.zw;
    let across = view_position(uv + vec2<f32>(frame.viewport.z, 0.0), z * (1.0 + slope.x));
    let down = view_position(uv + vec2<f32>(0.0, frame.viewport.w), z * (1.0 + slope.y));
    var st: GroundSteps;
    st.dp1 = (frame.inv_view * vec4<f32>(across, 0.0)).xyz - v.rel;
    st.dp2 = (frame.inv_view * vec4<f32>(down, 0.0)).xyz - v.rel;
    st.alt_step = textureLoad(once_altitude, pixel, 0).g;
    return st;
}

struct OnceOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@vertex
fn vs_once(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return fullscreen_vertex(i, 0.0).position;
}

@fragment
fn fs_once(@builtin(position) at: vec4<f32>) -> OnceOut {
    let pixel = vec2<i32>(at.xy);
    // The ground's own pass had the prepass's last word on this pixel: the ground is what
    // the prepass saw here.
    if (abs(textureLoad(prepass_normal, pixel, 0).w - GROUND_TAG) > 0.1) {
        discard;
    }
    let z = textureLoad(prepass_depth, pixel, 0);
    var out: OnceOut;
    // One step nearer (reverse Z), tested as nearer than the scene's depth: the pixel is
    // colored only where the prepass's depth still stands (anything drawn in front since,
    // such as hair, keeps it), and patches drawn after for `fs_main` fail their equal depth
    // test here.
    out.depth = bitcast<f32>(bitcast<u32>(z) + 1u);
    if (shade_skip(SKIP_SHOW_GROUND_ONCE)) {
        out.color = vec4<f32>(1.0, 0.0, 1.0, 1.0);
        return out;
    }
    let v = once_vertex(at, pixel, z);
    out.color = ground_color(v, once_steps(v, pixel, z));
    return out;
}


// ---------------------------------------------------------------- rivers' and lakes' water
// The surface of the rivers and lakes the shape carves (rivers.rs), drawn over their beds after
// the opaque scene: the patch's own vertices raised to the water (below the ground on the banks,
// where the rising ground hides it, so the shore is where the land comes out of the water).
// Light: the sky and sun the surface mirrors (Fresnel), the light the water scatters back
// toward the eye, and the bed (the scene copy behind the pixel) dimmed by what the water absorbs
// on the way down and back up (Beer-Lambert, per color: the reds go first).

// The scene drawn so far (pre-exposed HDR, after the sky) and its reverse-Z depth: the bed seen
// through the water, and how far below the surface it lies along the view.
@group(2) @binding(0) var scene_color: texture_2d<f32>;
@group(2) @binding(1) var scene_depth: texture_depth_2d;

struct WaterOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) up: vec3<f32>,
    // Water over the ground here (m; negative on banks above it), how far the surface
    // reaches (0..1), the river and lake water there, and 1 where it is still (a lake).
    @location(2) water: vec4<f32>,
    // Temperature (°C), vertex spacing (m).
    @location(3) climate: vec2<f32>,
    @location(4) @interpolate(flat) planet: u32,
};

@vertex
fn vs_water(in: VertexIn) -> WaterOut {
    let planet = planets[in.planet];
    var rel = place_vertex(in, planet);
    let up = planet_up(planet, rel);
    // A vertex with no water near sinks well under the ground (not a kilometer: the triangles
    // toward it would be needlessly long). Far off, the surface rises a hair with distance so
    // shallow water doesn't flicker against its bed in the depth buffer.
    // The near byte: 7 bits of nearness, the top bit set for still water (a lake).
    let packed = u32(round(in.river.w * 255.0));
    let still = f32(packed >> 7u);
    let above = max(in.water_above, -30.0);
    rel += up * (above + length(rel) * 2e-5);
    var out: WaterOut;
    out.clip = frame.view_proj * vec4<f32>(rel, 1.0);
    out.rel = rel;
    out.up = up;
    out.water = vec4<f32>(above, f32(packed & 127u) / 127.0, in.river.x, still);
    out.climate = vec2<f32>(in.climate.y * 190.0 - 130.0, in.lod.x);
    out.planet = in.planet;
    return out;
}

@fragment
fn fs_water(in: WaterOut) -> @location(0) vec4<f32> {
    if (in_cut(in.rel)) {
        discard;
    }
    let planet = planets[in.planet];
    let up = normalize(in.up);
    let dist = length(in.rel);
    let to_eye = in.rel / -max(dist, 1e-6);
    let depth = max(in.water.x, 0.0);
    let temp_c = in.climate.x;
    // Screen derivatives up front (uniform control flow).
    let dp1 = dpdx(in.rel);
    let dp2 = dpdy(in.rel);
    let pixel = max(length(dp1), length(dp2));
    let tp = tiling_pos(in.rel);
    let t = frame.time.x;
    // Ripples and wind waves: two octaves drifting, a third finer one in the near field. Each
    // fades out before a pixel's footprint (its long side, at a slant) spans half its waves,
    // or its slopes alias into grain and streaks; the slope it no longer draws roughens the
    // mirror instead (as a mip of a normal map would, Toksvig 2005).
    let oct = vec3<f32>(
        1.0 - smoothstep(0.5, 2.0, pixel),
        1.0 - smoothstep(0.1, 0.45, pixel),
        1.0 - smoothstep(0.025, 0.11, pixel),
    );
    let wave_h = pnoise3(vec3<f32>(tp.x * 0.5, t * 0.35, tp.z * 0.5), 2048.0) * 0.08 * oct.x
        + pnoise3(vec3<f32>(tp.x * 2.3 + 7.0, t * 0.8, tp.z * 2.3), 8192.0) * 0.025 * oct.y
        + pnoise3(vec3<f32>(tp.x * 9.0 - 3.0, t * 1.7, tp.z * 9.0), 32768.0) * 0.006 * oct.z;
    let dw1 = dpdx(wave_h);
    let dw2 = dpdy(wave_h);
    if (under_mirror(in.rel)) {
        discard;
    }
    // Where the surface lies: up close wherever it reaches and stands above the ground (the
    // ground's depth test draws the shore); from afar, where the vertices are too sparse for a
    // channel, as much of the pixel as the channel covers. Fading over the last few
    // centimeters of depth keeps the waterline soft.
    // The bed behind this pixel, and how far the view runs through the water to reach it.
    let pix = vec2<i32>(in.clip.xy);
    let bed_z = textureLoad(scene_depth, pix, 0);
    let bed_view = select(1e6, frame.exposure.z / bed_z, bed_z > 1e-7);
    let surf_view = max(view_depth(in.rel), 1e-3);
    let along = max(bed_view - surf_view, 0.0) * dist / surf_view;
    let crisp = 1.0 - smoothstep(2.0, 12.0, in.climate.y);
    // (A lake's outline is where its floor rises out of it, which coarse vertices hold as well
    // as fine ones. A river narrower than the vertices is painted on the ground instead, by
    // `fs_main`.)
    let still = in.water.w;
    let cover = smoothstep(0.02, 0.3, in.water.y)
        * max(crisp, still)
        // The last 15 cm of water along the view fade out, so no glossy line marks the shore
        // (wider far off, where a pixel spans more).
        * saturate(along / (0.15 + pixel * 0.05))
        // Frozen over: the ground draws the ice.
        * (1.0 - smoothstep(-2.0, -8.0, temp_c));
    if (cover <= 0.001) {
        discard;
    }
    let n = normalize(bump(up, dp1, dp2, dw1, dw2));
    let cos_v = saturate(dot(n, to_eye));
    let fresnel = 0.02 + 0.98 * pow(1.0 - cos_v, 5.0);
    // Absorption (per meter) and the color the water scatters back: rivers carry silt (browner,
    // murkier), lakes are clearer and bluer.
    let lake = still;
    // (Pure water takes the red within meters; silt takes the blue most and scatters tan.
    // Estimates from pure water's absorption and Secchi depths, planet-water-research.md.)
    let sigma = mix(vec3<f32>(1.0, 1.2, 1.6), vec3<f32>(0.45, 0.13, 0.12), lake);
    let scatter = mix(vec3<f32>(0.11, 0.095, 0.06), vec3<f32>(0.02, 0.06, 0.07), lake);
    // The water between: along the view from the surface to the bed, then back up to the
    // surface from the bed on the refracted slant.
    let cos_in = sqrt(1.0 - (1.0 - cos_v * cos_v) / (1.33 * 1.33));
    // Down (the view's path) and back up from the bed (straight up through the depth there).
    let path = min(along, 200.0) + min(along * cos_in, depth * 4.0 + 1.0);
    let through = exp(-sigma * path);
    let bed = textureLoad(scene_color, pix, 0).rgb;
    let to_sun = frame.sun_dir.xyz;
    var lit = 1.0;
    if (planet.params2.x > 0.5) {
        lit = smoothstep(-0.015, 0.01, dot(up, to_sun));
    }
    // The mirror: a glossy, black dielectric (its reflectance is water's 2 %).
    var mirror = default_surface();
    mirror.albedo = vec3<f32>(0.0);
    mirror.roughness = 0.04 + 0.02 * (1.0 - oct.z) + 0.03 * (1.0 - oct.y) + 0.05 * (1.0 - oct.x);
    mirror.reflectance = 0.354;
    mirror.normal = n;
    mirror.smooth_normal = up;
    let reflected = shade_surface_shadowed(mirror, in.rel, lit);
    // The water body: light scattered back from within, as from a matte layer of its color.
    var body = default_surface();
    body.albedo = scatter;
    body.roughness = 1.0;
    body.reflectance = 0.0;
    body.normal = up;
    let scattered = shade_surface_shadowed(body, in.rel, lit) * (1.0 - through) * (1.0 - fresnel);
    let behind = through * (1.0 - fresnel);
    // The bed behind already carries its fog: the fog's light is added once, the bed's own
    // light is dimmed by the water (the bed is about as far as the surface).
    let fog_light = apply_fog(vec3<f32>(0.0), in.rel);
    let color = apply_fog(reflected + scattered, in.rel) + behind * max(bed - fog_light, vec3<f32>(0.0));
    // Blended over the scene by how much of the pixel the water covers.
    return vec4<f32>(max(color, vec3<f32>(0.0)) * cover, 1.0 - cover);
}
