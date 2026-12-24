// ============================================================================
// Water: lakes and oceans (Gerstner waves + interactive ripples), flowing water (shallow-water
// grid), puddles, and the underwater view. Composed after lib_types + lib_frame.
//
// Light model, per pixel above water:
//   reflection (SSR, then the sky) × Fresnel
// + (the refracted scene behind the surface, absorbed along the light's path through the water,
//    plus sun caustics on the bottom) × (1 − Fresnel)
// + light scattered back by the water itself (its color: blue-green, silt brown, algae green)
// + sun glitter, crest glow, foam.
// ============================================================================

const MAX_WAVES: u32 = 24u;
const MAX_BODIES: u32 = 16u;

struct GpuWave {
    a: vec4<f32>, // dir.x, dir.z, k (rad/m), amplitude (m)
    b: vec4<f32>, // horizontal amplitude (m), phase (rad), omega (rad/s), unused
};

struct GpuBody {
    origin: vec4<f32>,  // wave reference point rel camera (x, z), still level rel camera (y), extent kind (0 ∞, 1 circle, 2 rect)
    extent: vec4<f32>,  // extent center rel camera x, z, radius | half x, half z
    rot: vec4<f32>,     // cos yaw, sin yaw, bed kind (0 terrain, 1 flat, 2 bowl), bed depth (m)
    bed: vec4<f32>,     // bowl shore width (m), typical depth (m), wind speed (m/s), wave count
    absorb: vec4<f32>,  // absorption rgb (1/m), scattering (1/m)
    scatter: vec4<f32>, // scatter color rgb, roughness
    look: vec4<f32>,    // foam, caustics, refraction, interactive (1/0)
    grid: vec4<f32>,    // the ring from which the rings spread twice as fast, unused, inner spacing s0 (m), growth alpha a ring
    grid2: vec4<f32>,   // rings, segments, outer radius (m), max wave amplitude (m)
    wind: vec4<f32>,    // wind direction x, z, current x, z (m/s)
    detail: vec4<f32>,  // fine waves: amplitude scale, cos and sin of the turn from the tiles' wind, slope variance nothing draws
    scum: vec4<f32>,    // what floats: duckweed, scum, oil, litter (0..1 cover)
    waves: array<GpuWave, 24>,
};

struct Globals {
    ripple: vec4<f32>,   // grid origin rel camera x, z, size (m), enabled
    rain: vec4<f32>,     // weather rain (mm/h), world time (s, wrapped), underwater body (-1 none), camera depth (m)
    showers: array<vec4<f32>, 4>, // center rel camera x, z, radius (m), rate (mm/h)
    puddle: vec4<f32>,   // origin rel camera x, z, cell (m), texels per side
    puddle2: vec4<f32>,  // height the puddle texture's ground is relative to (rel camera y), unused
    counts: vec4<u32>,   // bodies, showers, puddles on, plunges
    under: vec4<f32>,    // underwater absorption rgb, scattering
    under2: vec4<f32>,   // underwater scatter color rgb, surface level rel camera y
    detail: vec4<f32>,   // fine waves: 1/tile size (1/m) x, y; streams' amplitude scale; ripples from surface_tex (1/0)
    detail2: vec4<f32>,  // fine waves: tiles' wind direction x, z; on (1/0), unused
    plunges: array<vec4<f32>, 16>, // where falls land: foot rel camera xyz, boil radius (m; negative under a creek's step, which spreads no plume)
    coarse: vec4<f32>,   // dispersive ripples' coarse level: corner rel camera x, z, size (m), drawn (1/0)
    mirror_vp: mat4x4<f32>, // the lake mirror's picture: view-projection of camera-relative points
    mirror: vec4<f32>,   // its exposure / ours, near plane (m), mips, body slot (-1 none)
    mirror2: vec4<f32>,  // the mirrored eye rel camera xyz, the plane's y rel camera
    shelter: vec4<f32>,  // wind exposure mask (crate::shelter): corner rel camera x, z, size (m), body slot (-1 none)
    gather: vec4<f32>,   // where a sump's skin gathers (crate::gather): corner rel camera x, z, size (m), body slot (-1 none)
    gather_far: vec4<f32>, // the far field over the same body (crate::gather::GatherFar): corner rel camera x, z, size (m), on (1/0)
    swash: vec4<f32>,    // the swash (render/swash.rs): corner rel camera x, z, size (m), on (1/0)
    swash2: vec4<f32>,   // its datum rel camera y, cell (m), swash debug, reflection debug
    waterline: vec4<f32>,  // the camera at the waterline: split per pixel (1/0), lens dome radius (m), lens wetness 0..1, seconds since it surfaced
    waterline2: vec4<f32>, // meters of the dome per pixel, drop seed, unused, unused
    trail: vec4<f32>,      // the ripple grid's trail (`trail.rs`): corner rel camera x, z, size (m), on
    falls: vec4<f32>,      // where the falls' strips were built relative to, rel camera xyz; unused
    plume: vec4<f32>,      // a flood's plume round the plunges and stream mouths in a lake: radius (m), strength, mouths; the streams' mud 0..1
    flood_absorb: vec4<f32>,  // flood water's absorption rgb (1/m), scattering (1/m)
    flood_scatter: vec4<f32>, // its scatter color rgb, roughness
    mouths: array<vec4<f32>, 4>, // where streams run into lakes: plume middle rel camera xyz, share of the radius
    plunge_dirs: array<vec4<f32>, 16>, // each plunge's way on (world xz, unit), landing speed (m/s)
    cheaper: vec4<f32>,  // lakes' sky share and fog from their vertices (1/0, `WaterSettings::vertex_sky_and_fog`); the tallest waves (m, summed) of a body that may reflect through the frame's rays (`use_rays`); the straight view under water (1/0, `WaterSettings::bent_view` off); unused
    outfalls: array<vec4<f32>, 16>,     // drains pouring in (`crate::outfall`), nearest first: where each lands rel camera xyz (at the drain's height), its stain's length (m)
    outfall_dirs: array<vec4<f32>, 16>, // the way each pours (world xz, unit), its waste (`Waste::index`), its boil's radius (m)
    outfall_n: vec4<f32>,               // how many drains; unused
    waste_absorb: array<vec4<f32>, 5>,  // each waste's water: absorption rgb, scattering
    waste_scatter: array<vec4<f32>, 5>, // scatter colour rgb (times backscatter), roughness
};

struct WaterUniform {
    g: Globals,
    bodies: array<GpuBody, 16>,
};

@group(1) @binding(0) var<uniform> water: WaterUniform;
@group(1) @binding(1) var ripple_tex: texture_2d<f32>;      // r height, g foam, b dh/dx, a dh/dz
@group(1) @binding(2) var scene_color: texture_2d<f32>;     // pre-exposed HDR, before transparents
@group(1) @binding(3) var scene_depth: texture_depth_2d;    // reverse-Z
@group(1) @binding(4) var puddle_tex: texture_2d<f32>;      // r depth (m), g ground y rel puddle2.x
@group(1) @binding(5) var current_tex: texture_2d<f32>;     // ripple grid currents: x, z (m/s), unused, bubbles
@group(1) @binding(6) var detail_tex: texture_2d_array<f32>; // fine waves, per tile: (dh/dx, dh/dz, h, Jacobian), (moments, foam)
@group(1) @binding(7) var surface_tex: texture_2d<f32>;     // dispersive ripples on the ripple grid: height, dh/dx, dh/dz
@group(1) @binding(8) var coarse_tex: texture_2d<f32>;      // their long waves, on a grid 4 times larger: the same
@group(1) @binding(9) var mirror_tex: texture_2d<f32>;      // the lake mirror's picture: pre-exposed HDR, mip chain
@group(1) @binding(10) var mirror_depth: texture_depth_2d;  // its depth (reverse-Z, near / view depth)
@group(1) @binding(11) var shelter_tex: texture_2d<f32>;    // top left SHELTER_N²: wind exposure over the nearest lake (r: 0 lee .. 1 open); under it GATHER_N²: where a sump's skin gathers (`gather_at`)
@group(1) @binding(12) var swash_a: texture_2d<f32>;        // the swash: level drawn (m over its datum; below -1e3 none), depth (m), strip weight, foam
@group(1) @binding(13) var swash_b: texture_2d<f32>;
@group(1) @binding(15) var swash_c: texture_2d<f32>;        // what breaking leaves: air under the surface, breaking now, sand stirred up, the wall's share
@group(1) @binding(16) var swash_d: texture_2d<f32>;        // how the swash moves: velocity x, z (m/s), two waves closing on each other (m/s)
@group(1) @binding(17) var swash_e: texture_2d<f32>;        // a front about to break or breaking (`front_find` in swash.wgsl): the trough's level ahead of it (m over the swash's datum), its height, its face's length (m), how long it has been breaking (s), each times `swash_f.w`
@group(1) @binding(19) var swash_t: texture_2d<f32>;        // a texel a square meter of the swash's window: 1 where a front is in it or just beside it (`front_tiles` in swash.wgsl)
@group(1) @binding(18) var swash_f: texture_2d<f32>;        // the way it faces (x, z) and how far behind its foot the place lies (m), each times w; w: how much of one is there
@group(1) @binding(14) var trail_tex: texture_2d<f32>;       // foam and bubbles the ripple grid's wakes left, 4 times wider        // what its sand remembers: sheen, damp, mark, bed (m over the datum)

// The body being shaded reflects through the lake mirror (set by fs_body).
var<private> use_mirror: bool = false;
// The most roughness the water's glitter and reflections take here (set by fs_body: a
// swamp's glassy water between its patches of breeze). 1: no cap.
var<private> rough_cap: f32 = 1.0;
// The body being shaded is calm enough to reflect through the frame's rays where the screen's
// march finds nothing (set by fs_body; `ray_reflection` asks them only in the bodies' traced
// pipeline, trial_cut_more::RAY_WATER, and finds nothing in every other: flows, creeks, puddles).
var<private> use_rays: bool = false;
// How much the bed seen through the water darkens: the swash's sand is soaked, though the scene
// colour the water refracts was drawn dry (the sand decal goes on after it is copied).
var<private> wet_bed: f32 = 1.0;
// How high the bank of froth along a swash front stands at this pixel, m (`fs_body` sets it:
// white water running fast with clear water or dry sand just ahead of it; `shade_water`
// draws it).
var<private> roller: f32 = 0.0;
// How much of this pixel's water is the swash's, 0..1 (`fs_body` sets it): only its racing
// froth heaves as a bore's does (a river's rapids are drawn their own way).
var<private> surf: f32 = 0.0;
// Where a pixel's froth is read from, off where it lies (x/z, m), and how much of a tumbling
// front it is, 0..1 (`fs_body` sets both). Froth is drawn by where it lies on the ground, and
// on the face of a tall bore a hand's breadth of ground is an arm's length of face: its lumps
// came out as upright streaks. There the pattern is read as if the face were laid out flat
// ahead of its crest, and from where the point was before `tumble_at` pushed it.
var<private> froth_shift: vec2<f32> = vec2<f32>(0.0, 0.0);
var<private> tumbling: f32 = 0.0;
// The size of a pixel on a tumbling front, m (`pixel_footprint` takes the water to lie level:
// on a face that stands up to the eye a pixel covers far less than on the sea round it).
var<private> face_pixel: f32 = 0.0;
// White water (what a breaker's landed lip throws up, and the roll it runs on as) at this
// pixel: where on it this is, m along the crest and m round its cross-section from its foot;
// how much of the surface is that; and how far its froth has thinned there, 0..1.
var<private> white: vec4<f32> = vec4<f32>(0.0);
// What `shade_water` would otherwise work out per pixel, from the surface's vertices instead
// (`WaterSettings::vertex_sky_and_fog`, lakes only): the open sky's share above the water, and
// the fog between the eye and it. A negative sky share: work both out per pixel.
var<private> given_sky: f32 = -1.0;
// The colour a drain's waste gives the froth on the water round where it pours (white
// elsewhere): the froth boiling at a tannery flume's foot is its liquor's tan, not white
// (`pour_froth`; set in `fs_body` from `outfalls_at`).
var<private> foam_dye: vec3<f32> = vec3<f32>(1.0);
// One duckweed frond's own brightness and the tilt of its domed top (`floating_at`, drawn near
// in `shade_floating`).
var<private> frond_lit: f32 = 1.0;
var<private> frond_tilt: vec2<f32> = vec2<f32>(0.0);
// Where on the drifting skin this pixel is (`floating_at`'s `p`): the mats' grain rides with them.
var<private> float_p: vec2<f32> = vec2<f32>(0.0);
var<private> given_fog_in: vec3<f32> = vec3<f32>(0.0);
var<private> given_fog_t: vec3<f32> = vec3<f32>(1.0);
// The bed seen through running water is the stream's own stones (set by fs_flow), the current
// there (m/s) sorting them by size.
var<private> stream_bed: f32 = 0.0;
var<private> stream_speed: f32 = 0.0;
var<private> stream_depth: f32 = 0.0;
var<private> stream_dir: vec2<f32> = vec2<f32>(0.0);
// What floats on a sump here (`fs_body` sets it from the body's `WaterScum`, `floating_at`):
// how much of the pixel is duckweed, tan scum, oil film and litter, 0..1 each; and their
// looks: the weed's hue (0 fresh green .. 1 yellowed, negative: rotting brown), the oil
// film's thickness (µm), the leaf's tone, and how far inside a weed mat this is (0 at its
// ragged edge .. 1 well in).
var<private> floating: vec4<f32> = vec4<f32>(0.0);
var<private> float_look: vec4<f32> = vec4<f32>(0.0);
// A green film of algae in the water's top centimeters, 0..1: it tints, it doesn't hide.
var<private> algae: f32 = 0.0;
// The body's own `WaterScum` (duckweed, scum, oil, litter), for what packs against posts.
var<private> sump: vec4<f32> = vec4<f32>(0.0);

struct FlowGpu {
    origin: vec4<f32>,  // corner rel camera x, base y, z, cell (m)
    dims: vec4<f32>,    // cells x, z, cos and sin of the grid's yaw
    absorb: vec4<f32>,
    scatter: vec4<f32>,
    look: vec4<f32>,    // foam, caustics, refraction, spate (0 usual .. 1 a stream in flood, crate::freshet)
};
@group(2) @binding(0) var<uniform> flow: FlowGpu;
@group(2) @binding(1) var flow_tex: texture_2d<f32>;        // r surface (m above base), g depth, b vel x, a vel z

// Deep water's reflectance (Gordon) gives what one look straight down sees; light scattered
// in from the sides and the view's slant through the bright top layer add to it.
const SCATTER_GAIN: f32 = 2.5;
// Backscattering of the bubble cloud under a fresh wake, 1/m: bubbles swamp what the water's
// own particles scatter back many times over just after a breaker (Terrill, Melville and
// Stramski 2001), so the cloud glows well above the water around it, far below white foam.
const BUBBLE_BB: f32 = 0.06;

// ---------------------------------------------------------------- helpers
struct WaterLook {
    absorb: vec3<f32>,
    scattering: f32,
    scatter_color: vec3<f32>,
    roughness: f32,
    foam: f32,
    caustics: f32,
    refraction: f32,
};

fn body_look(bi: u32) -> WaterLook {
    let b = water.bodies[bi].absorb;
    let s = water.bodies[bi].scatter;
    let l = water.bodies[bi].look;
    return WaterLook(b.rgb, b.w, s.rgb, s.w, l.x, l.y, l.z);
}

// A flood's brown plume in a lake round where its falls come in (`crate::freshet`): turbid
// water spreading out from each plunge with a billowing, sharp-ish front (river plumes keep a
// clear edge against the lake water they push into), browning `look` in log space.
fn plume_from(foot: vec3<f32>, share: f32, rel: vec3<f32>, wp: vec2<f32>, seed: f32) -> f32 {
    let pl = water.g.plume;
    if (abs(foot.y - rel.y) > 3.0) { return 0.0; }
    let radius = pl.x * share;
    // The wind drives the surface water and carries the plume off downwind (a lake's wind
    // drift is a few percent of the wind's speed, so in minutes it moves tens of meters).
    let drift = select(vec2<f32>(0.0), water.g.detail2.xy * 0.3 * radius, water.g.detail2.z > 0.5);
    let d = length(rel.xz - foot.xz - drift);
    if (d > radius * 1.4) { return 0.0; }
    let t = time_s();
    // A billowing edge, and fine wisps along it.
    let billow = fbm2(wp * (3.0 / max(radius, 4.0)) + vec2<f32>(seed * 7.3, t * 0.004), 3) / 0.875;
    let fine = fbm2(wp * 0.6 + vec2<f32>(t * 0.01, seed), 2) / 0.75;
    let edge = radius * (0.6 + 0.6 * billow) + 1.5 * (fine - 0.5);
    return 1.0 - smoothstep(edge * 0.7, edge, d);
}

// A flood's mud spreading into a lake round where its falls come down and its streams come in
// (`crate::freshet::Freshet::plume_m`).
fn flood_plume(look: WaterLook, rel: vec3<f32>) -> WaterLook {
    let pl = water.g.plume;
    if (pl.y < 0.001) { return look; }
    let wp = tiling_pos(rel).xz;
    var p = 0.0;
    for (var i = 0u; i < min(water.g.counts.w, 16u); i++) {
        // A plume's area goes with the water coming in: its radius with √power, from the
        // boil's radius (`boil_radius`: 0.8 + √(power / 9.81 kW)), full by ~100 kW (1 m³/s
        // falling 10 m).
        let pg = water.g.plunges[i];
        if (pg.w < 0.0) { continue; }
        let share = clamp((pg.w - 0.8) / 3.2, 0.3, 1.0);
        p = max(p, plume_from(pg.xyz, share, rel, wp, f32(i)));
    }
    for (var i = 0u; i < min(u32(pl.z), 4u); i++) {
        let m = water.g.mouths[i];
        p = max(p, plume_from(m.xyz, m.w, rel, wp, f32(i) + 11.0));
    }
    p *= pl.y;
    if (p <= 0.0) { return look; }
    let fa = water.g.flood_absorb;
    let fs = water.g.flood_scatter;
    let ln_mix = (log(max(look.absorb, vec3<f32>(1e-4))) * (1.0 - p) + log(max(fa.rgb, vec3<f32>(1e-4))) * p);
    let scat = exp(log(max(look.scattering, 1e-4)) * (1.0 - p) + log(max(fa.w, 1e-4)) * p);
    return WaterLook(exp(ln_mix), scat, mix(look.scatter_color, fs.rgb, p), look.roughness,
                     look.foam, mix(look.caustics, 0.15, p), mix(look.refraction, 0.3, p));
}

// Drains pouring waste into the water (`crate::outfall`): how stained the water is here
// (x, 0..1), how hard it boils where a drain pours in (y, 0..1), and the waste of the
// strongest stain (z, `Waste::index`). Each stain is a turbulent wake: it runs out the way
// the drain pours and bends off downwind, widens a sixth of a meter a meter (and thins as it
// widens), wanders, and breaks into patches that drift on along it.
// A drain's plume (`outfalls_at`): how far its strands are bent and curled (m), and how many
// strands there are across it.
const PLUME_CURL: f32 = 2.2;
const PLUME_STRANDS: f32 = 2.6;
// Once a pixel is this share of the finest strands' spacing (a quarter of the strands'), the
// strands give way to eddies: up to there they read as strands of dye, past it as brush strokes.
const PLUME_RESOLVE: f32 = 0.6;
fn outfalls_at(rel: vec3<f32>, wp: vec2<f32>, wind_dir: vec2<f32>, wind: f32, pixel: f32) -> vec3<f32> {
    var out = vec3<f32>(0.0);
    let n = min(u32(water.g.outfall_n.x), 16u);
    if (n == 0u) { return out; }
    let t = time_s();
    for (var i = 0u; i < n; i++) {
        let o = water.g.outfalls[i];
        let od = water.g.outfall_dirs[i];
        // A drain is above its water (a meter or a few); not one on another level.
        let up = o.y - rel.y;
        if (up < -1.0 || up > 8.0) { continue; }
        let d = rel.xz - o.xz;
        let len = o.w;
        let r0 = od.w;
        if (dot(d, d) > (len * 1.2 + 4.0) * (len * 1.2 + 4.0)) { continue; }
        let seed = f32(i) * 7.31 + o.x * 0.013;
        // Its way: the way it pours, bent downwind as the wind drives the top of the water.
        let axis = normalize(od.xy + wind_dir * clamp(wind * 0.3, 0.0, 1.6) + vec2<f32>(1e-4, 0.0));
        let side = vec2<f32>(-axis.y, axis.x);
        let x = dot(d, axis);
        let xa = max(x, 0.0);
        // It wanders, the more the further it has run.
        let wander = (fbm2(vec2<f32>(x * 0.045 - t * 0.012, seed), 2) / 0.75 - 0.5) * (0.6 + 0.3 * xa);
        let y = dot(d, side) + wander;
        let sigma = r0 * 1.2 + 0.17 * xa;
        // Thinner as it widens (what came in spreads over more water), gone by its length.
        let core = exp(-y * y / (2.0 * sigma * sigma)) * sqrt(r0 * 1.2 / sigma) * exp(-xa / len)
            * smoothstep(-r0 * 3.0, 0.0, x);
        // A cloud round where it lands, pushed out against the water round it.
        let pool = exp(-dot(d, d) / (r0 * r0 * 9.0));
        var c = max(core, pool);
        // Patches and swirls drifting on along it: turbulence doesn't mix it evenly.
        let q = vec2<f32>(x - t * 0.06, y) * 0.35 + vec2<f32>(seed, seed * 0.7);
        let blot = fbm2(q, 3) / 0.875;
        c *= mix(0.35, 1.35, blot);
        // Drawn out by the drift into tendrils along its way, curling at their edges, as a dye
        // poured into still water: strands a hand to a stride across with clearer water
        // between, not one soft cloud. (Warped, so the strands wander and curl; the warp and
        // the strands grow with how far it has run.)
        let curl = vec2<f32>(value_noise2(vec2<f32>(x * 0.22, y * 0.5) + vec2<f32>(seed, 3.3)),
                             value_noise2(vec2<f32>(x * 0.22, y * 0.5) + vec2<f32>(7.7, seed))) - 0.5;
        let wq = vec2<f32>(x - t * 0.04, y) + curl * (1.0 + 0.25 * xa) * PLUME_CURL;
        let strand = fbm2(vec2<f32>(wq.x * 0.07, wq.y * PLUME_STRANDS / max(sigma, 0.3)) + vec2<f32>(seed * 1.3, 2.1), 3) / 0.875;
        // (Only where a pixel is a few times finer than the finest strands: from the air, past
        // that, the strands came out as thin red brush strokes ten meters long. There it is a cloud of
        // eddies about as wide as the plume and a few times as long, as a dye plume is seen
        // from above, its billows shading off into each other.)
        let resolve = 1.0 - smoothstep(PLUME_RESOLVE * 0.4, PLUME_RESOLVE, pixel * PLUME_STRANDS * 4.0 / max(sigma, 0.3));
        let billow = fbm2(vec2<f32>(wq.x * 0.6, wq.y * 1.6) / max(sigma, 0.5) + vec2<f32>(seed * 0.7, 5.1), 3) / 0.875;
        c *= mix(mix(0.2, 1.75, smoothstep(0.3, 0.7, billow)), mix(0.2, 1.45, smoothstep(0.32, 0.68, strand)), resolve);
        // (A little sharper at its edges than a haze, no stronger: a dye at full strength
        // reads as paint.)
        c = smoothstep(mix(0.04, 0.1, resolve), 0.7, c);
        // Where it pours in, the water boils.
        let r = length(d);
        let flick = value_noise2(wp * 3.0 + vec2<f32>(t * 1.7, seed));
        let boil = (1.0 - smoothstep(r0 * (0.5 + 0.4 * flick), r0 * 1.3, r)) * step(-0.5, up);
        if (c > out.x) { out.x = c; out.z = od.z; }
        out.y = max(out.y, boil);
    }
    return out;
}

// The water stained by a drain's waste (`outfalls_at`), mixed in log space as a flood's mud is.
fn outfall_stain(look: WaterLook, fall: vec3<f32>) -> WaterLook {
    let p = fall.x * 0.75;
    if (p <= 0.001) { return look; }
    let k = min(u32(fall.z + 0.5), 4u);
    let wa = water.g.waste_absorb[k];
    let ws = water.g.waste_scatter[k];
    let ln_mix = log(max(look.absorb, vec3<f32>(1e-4))) * (1.0 - p) + log(max(wa.rgb, vec3<f32>(1e-4))) * p;
    let scat = exp(log(max(look.scattering, 1e-4)) * (1.0 - p) + log(max(wa.w, 1e-4)) * p);
    return WaterLook(exp(ln_mix), scat, mix(look.scatter_color, ws.rgb, p), look.roughness,
                     look.foam, mix(look.caustics, 0.1, p), mix(look.refraction, 0.3, p));
}

// Foam on turbid water takes the color of what is in it: a flood's froth is beige, not
// white (the silt and the humic matter that make it foam), and duller. Tan at most: it is
// still froth, mostly air; in full sun white froth clips to white, so the tint dims it too. `scattering` 0.2 /m is a clear stream, 8-15 /m a brown flood.
fn foam_tint(look: WaterLook) -> vec3<f32> {
    let hue = look.scatter_color / max(max(look.scatter_color.r, max(look.scatter_color.g, look.scatter_color.b)), 1e-6);
    return mix(vec3<f32>(1.0), hue * 0.75, 0.6 * smoothstep(1.0, 8.0, look.scattering));
}

// The same for the falls, from how muddy the streams run (`crate::freshet`, `plume.w`).
fn flood_froth() -> vec3<f32> {
    // Light beige, not brown: a flood's falls are still mostly air and spray, the most
    // brightly lit white in the scene (a dim tan curtain read as a weaker fall, not a bigger one).
    return mix(vec3<f32>(1.0), vec3<f32>(0.92, 0.8, 0.64), 0.4 * saturate(water.g.plume.w));
}

fn flow_look() -> WaterLook {
    return WaterLook(flow.absorb.rgb, flow.absorb.w, flow.scatter.rgb, flow.scatter.w,
                     flow.look.x, flow.look.y, flow.look.z);
}

// View depth of a reverse-Z infinite depth value (sky = far away).
fn linear_depth(d: f32) -> f32 {
    if (d <= 1e-7) { return 1e6; }
    return frame.exposure.z / d;
}

fn time_s() -> f32 { return water.g.rain.y; }

// Torn foam: patches with holes in them.
fn froth_noise(p: vec2<f32>) -> f32 {
    return value_noise2(p * 2.3) * 0.6 + value_noise2(p * 6.1 + vec2<f32>(4.1, 2.7)) * 0.4;
}

// Where a fall lands, the water boils: a churned white core where the falling water drives
// air under, and the foam it brings up carried outward in torn patches, thinning as it
// spreads. x: foam, yz: slope of the churned surface.
fn plunge_boil(rel: vec3<f32>) -> vec3<f32> {
    var out = vec3<f32>(0.0);
    let wp = tiling_pos(rel).xz;
    let t = time_s();
    for (var i = 0u; i < min(water.g.counts.w, 16u); i++) {
        var p = water.g.plunges[i];
        let step = p.w < 0.0;
        p.w = abs(p.w);
        let d = rel.xz - p.xz;
        let r = length(d);
        if (r > p.w * 2.5 || abs(rel.y - p.y) > 1.5) { continue; }
        let way = water.g.plunge_dirs[i];
        if (step && dot(way.xy, way.xy) > 0.5) {
            out = max_foam(out, step_roller(d, p.w, way, wp, t));
            continue;
        }
        let x = r / p.w;
        let dir = d / max(r, 1e-3);
        // The foam rides the outflow (about 1 m/s): two copies carried outward, cross-faded.
        let ph0 = fract(t * 0.25);
        let ph1 = fract(t * 0.25 + 0.5);
        let n0 = froth_noise(wp - dir * ph0 * 4.0);
        let n1 = froth_noise(wp - dir * ph1 * 4.0 + vec2<f32>(5.3, 1.7));
        let patches = mix(n0, n1, abs(ph0 - 0.5) * 2.0);
        // Froth is bubbles, not paint: fine lace tears holes in it, more as it thins out.
        let lace = value_noise2(wp * 11.0 - dir * ph0 * 44.0) * 0.5
            + value_noise2(wp * 23.0 + vec2<f32>(t * 0.7, 1.3)) * 0.5;
        let core = 1.0 - smoothstep(0.1, 0.7, x + (patches - 0.5) * 0.4);
        let spread = smoothstep(0.45 + 0.1 * x, 0.75 + 0.1 * x, patches) * (1.0 - smoothstep(0.4, 2.4, x));
        let holes = smoothstep(0.1 + 0.2 * x, 0.45 + 0.2 * x, lace);
        out.x = max(out.x, (core * 1.4 + spread * 0.9) * mix(0.5, 1.0, holes));
        // The core heaves and churns.
        let e = 0.05;
        let q = wp * 3.0 + vec2<f32>(t * 2.1, -t * 1.7);
        let h = value_noise2(q);
        let g = vec2<f32>(value_noise2(q + vec2<f32>(e, 0.0)) - h, value_noise2(q + vec2<f32>(0.0, e)) - h) / e;
        let churn = 1.0 - smoothstep(0.0, 1.3, x);
        out = vec3<f32>(out.x, out.yz + g * 0.06 * churn);
    }
    return out;
}

// The larger foam of two, adding their slopes.
fn max_foam(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(max(a.x, b.x), a.yz + b.yz);
}

// Under a creek's step the falling sheet drives into the pool as a submerged hydraulic jump
// (Carrillo et al. 2021, after Beiqing et al. 1998): a bright line across the sheet where it
// plunges in (the toe), and behind it a roller about six downstream depths long whose surface
// runs back toward the toe (Ervine et al. 1997: ~0.035 of the jet's speed, but it boils), white
// where it breaks the surface and glassy between; past it the froth goes on downstream
// (`plunge_trail`). `d`: from the foot (m, xz); `radius`: the step's boil radius, about the
// sheet's half-width; `way`: the way on (xy) and the landing speed (z).
fn step_roller(d: vec2<f32>, radius: f32, way: vec4<f32>, wp: vec2<f32>, t: f32) -> vec3<f32> {
    let along = dot(d, way.xy);
    let across = abs(d.x * way.y - d.y * way.x);
    let span = 2.2 * radius;
    if (along < -radius || along > span * 1.3 || across > radius * 1.4) {
        return vec3<f32>(0.0);
    }
    let jitter = value_noise2(wp * 7.0 + vec2<f32>(t * 1.3, 0.0)) - 0.5;
    let inside = 1.0 - smoothstep(0.7, 1.15, across / radius + jitter * 0.3);
    // The toe: where the sheet goes in, white and churning.
    let toe = 1.0 - smoothstep(0.0, 0.22 * radius, abs(along + 0.05 * radius) + jitter * 0.1 * radius);
    // The roller's froth drifts back up to the toe, two copies cross-faded.
    let back = 0.25 + 0.035 * way.z;
    let ph0 = fract(t * 0.4);
    let ph1 = fract(t * 0.4 + 0.5);
    let w = abs(ph0 - 0.5) * 2.0;
    let n0 = froth_noise((wp + way.xy * ph0 * back * 2.5) * 1.8);
    let n1 = froth_noise((wp + way.xy * ph1 * back * 2.5) * 1.8 + vec2<f32>(5.3, 1.7));
    let patches = mix(n0, n1, w);
    let lace = value_noise2(wp * 13.0 + way.xy * ph0 * 3.0) * 0.5
        + value_noise2(wp * 27.0 + vec2<f32>(t * 0.9, 2.1)) * 0.5;
    let x = saturate(along / span);
    let roller = smoothstep(0.3 + 0.25 * x, 0.55 + 0.2 * x, patches)
        * smoothstep(-0.15, 0.1, along / radius) * (1.0 - smoothstep(0.55, 1.0, x));
    let holes = smoothstep(0.15 + 0.2 * x, 0.5 + 0.2 * x, lace);
    let foam = (toe * 1.5 + roller * 0.9 * holes) * inside;
    // The roller heaves; the toe churns hardest.
    let e = 0.05;
    let q = wp * 4.0 + vec2<f32>(t * 2.3, -t * 1.9);
    let h = value_noise2(q);
    let g = vec2<f32>(value_noise2(q + vec2<f32>(e, 0.0)) - h, value_noise2(q + vec2<f32>(0.0, e)) - h) / e;
    let churn = saturate(toe + (1.0 - x) * 0.6) * inside;
    return vec3<f32>(foam, g * 0.05 * churn);
}

// The boil's outflow at `rel` (m/s, x and z): radially out from the nearest plunge.
fn plunge_flow(rel: vec3<f32>) -> vec2<f32> {
    var v = vec2<f32>(0.0);
    for (var i = 0u; i < min(water.g.counts.w, 16u); i++) {
        var p = water.g.plunges[i];
        p.w = abs(p.w);
        let d = rel.xz - p.xz;
        let r = length(d);
        if (r > p.w * 2.5 || abs(rel.y - p.y) > 1.5) { continue; }
        v += d / max(r, 1e-3) * (1.0 - smoothstep(0.3, 2.4, r / p.w));
    }
    return v;
}

// Where a fall lands in running water (`vel`, m/s), its froth doesn't stay round the foot:
// white where the falling water drives in, then swept downstream in a trail of torn froth
// that widens and thins as its bubbles rise and burst, a few boil radii long, longer the
// faster the current. The froth rides the current. Foam, 0..~1.3.
fn plunge_trail(rel: vec3<f32>, vel: vec2<f32>) -> f32 {
    var out = 0.0;
    let speed = length(vel);
    let dir = vel / max(speed, 1e-3);
    for (var i = 0u; i < min(water.g.counts.w, 16u); i++) {
        var p = water.g.plunges[i];
        p.w = abs(p.w);
        let d = rel.xz - p.xz;
        let along = dot(d, dir);
        let across = abs(d.x * dir.y - d.y * dir.x);
        // How far the current carries the froth in the few seconds its bubbles last.
        let reach = p.w * (1.0 + 1.5 * min(speed, 3.0));
        if (along < -p.w * 1.5 || along > reach + p.w || across > p.w * 2.0
            || abs(rel.y - p.y) > 1.5) { continue; }
        let wp = tiling_pos(rel).xz;
        let t = time_s();
        // Carried with the current: two copies cross-faded, as the stream's own lumps.
        let ph0 = fract(t * 0.5);
        let ph1 = fract(t * 0.5 + 0.5);
        let w = abs(ph0 - 0.5) * 2.0;
        let q0 = wp - vel * ph0 * 2.0;
        let q1 = wp - vel * ph1 * 2.0 + vec2<f32>(5.3, 1.7);
        let n = mix(froth_noise(q0), froth_noise(q1), w);
        let lace = mix(value_noise2(q0 * 11.0), value_noise2(q1 * 11.0), w) * 0.5
            + value_noise2(wp * 23.0 + vec2<f32>(t * 0.7, 1.3)) * 0.5;
        let core = 1.0 - smoothstep(0.05, 0.55, length(d) / p.w + (n - 0.5) * 0.5);
        let down = saturate(along / reach);
        let width = p.w * (0.6 + 0.6 * down);
        let trail = (1.0 - smoothstep(0.5, 1.0, across / width + (n - 0.5) * 0.4))
            * (1.0 - smoothstep(0.3, 1.0, down)) * smoothstep(-0.6, 0.1, along / p.w);
        let patches = smoothstep(0.4 + 0.25 * down, 0.7 + 0.2 * down, n);
        let holes = smoothstep(0.1 + 0.3 * down, 0.45 + 0.3 * down, lace);
        out = max(out, (core * 1.3 + trail * patches * 0.9) * mix(0.5, 1.0, holes));
    }
    return out;
}

// A pixel's footprint on a level surface at camera-relative `rel`: `across` the view (meters)
// and stretched `stretch` times along the horizontal view direction `view`, where at grazing
// angles a pixel covers a long strip of water.
struct Footprint {
    across: f32,
    stretch: f32,
    view: vec2<f32>,
}

fn footprint(rel: vec3<f32>) -> Footprint {
    let dist = length(rel);
    let across = 2.0 * dist / (frame.proj[1][1] * frame.viewport.y);
    let stretch = 1.0 / max(abs(rel.y) / max(dist, 1e-4), 0.03);
    let view = rel.xz / max(length(rel.xz), 1e-4);
    return Footprint(across, stretch, view);
}

// The footprint's length along horizontal direction `dir`: waves running along the view alias
// first at grazing angles, waves running across it stay sharp.
fn footprint_along(fp: Footprint, dir: vec2<f32>) -> f32 {
    let d = dot(dir, fp.view);
    return fp.across * sqrt(1.0 + d * d * (fp.stretch * fp.stretch - 1.0));
}

// One size for the footprint (the geometric mean of its width and length).
fn pixel_footprint(rel: vec3<f32>) -> f32 {
    let fp = footprint(rel);
    return fp.across * sqrt(fp.stretch);
}

// Extent-local offset of a camera-relative x/z point.
fn body_local(bi: u32, rel_xz: vec2<f32>) -> vec2<f32> {
    let d = rel_xz - water.bodies[bi].extent.xy;
    let c = water.bodies[bi].rot.x;
    let s = water.bodies[bi].rot.y;
    return vec2<f32>(c * d.x - s * d.y, s * d.x + c * d.y);
}

// Distance inward from the extent's edge (negative outside).
fn body_inset(bi: u32, local: vec2<f32>) -> f32 {
    let kind = water.bodies[bi].origin.w;
    let e = water.bodies[bi].extent;
    if (kind < 0.5) { return 1e9; }
    if (kind < 1.5) { return e.z - length(local); }
    return min(e.z - abs(local.x), e.w - abs(local.y));
}

// Still-water depth for wave shoaling (terrain beds use the body's typical depth).
fn body_depth(bi: u32, rel_xz: vec2<f32>) -> f32 {
    let kind = water.bodies[bi].rot.z;
    let depth = water.bodies[bi].rot.w;
    if (kind < 0.5) { return water.bodies[bi].bed.y; }
    if (kind < 1.5) { return depth; }
    let inset = body_inset(bi, body_local(bi, rel_xz));
    let t = saturate(inset / max(water.bodies[bi].bed.x, 0.01));
    return depth * t * t * (3.0 - 2.0 * t);
}

struct WaveOut {
    offset: vec3<f32>,
    normal: vec3<f32>,
    jacobian: f32,
    // Mean square slope of the waves faded out for being too short to draw.
    slope_var: f32,
};

// Sum of Gerstner waves at rest position p0 (rel. the body's reference). Waves shorter than
// `min_len` meters fade out (they would alias on the grid or in the pixel).
fn eval_waves(bi: u32, p0: vec2<f32>, depth: f32, min_len: f32) -> WaveOut {
    var off = vec3<f32>(0.0);
    var dhx = 0.0;
    var dhz = 0.0;
    var jxx = 0.0;
    var jzz = 0.0;
    var jxz = 0.0;
    var faded = 0.0;
    let count = min(u32(water.bodies[bi].bed.w), MAX_WAVES);
    for (var i = 0u; i < count; i++) {
        let w = water.bodies[bi].waves[i];
        let k = w.a.z;
        let lod = saturate((TAU / max(k, 1e-4)) / max(min_len, 1e-4) - 1.0);
        let shoal = tanh(k * max(depth, 0.0) * 1.2);
        // What fading takes away from the drawn slopes still roughens the pixel.
        let ka_full = k * w.a.w * shoal;
        faded += 0.5 * ka_full * ka_full * (1.0 - lod * lod);
        let f = shoal * lod;
        if (f <= 0.0) { continue; }
        let a = w.a.w * f;
        let c = w.b.x * f;
        let dir = w.a.xy;
        let theta = k * dot(dir, p0) - w.b.y;
        let s = sin(theta);
        let co = cos(theta);
        off += vec3<f32>(c * dir.x * co, a * s, c * dir.y * co);
        let ka = k * a;
        let kc = k * c;
        dhx += ka * dir.x * co;
        dhz += ka * dir.y * co;
        jxx += kc * dir.x * dir.x * s;
        jzz += kc * dir.y * dir.y * s;
        jxz += kc * dir.x * dir.y * s;
    }
    let tx = vec3<f32>(1.0 - jxx, dhx, -jxz);
    let tz = vec3<f32>(-jxz, dhz, 1.0 - jzz);
    var out: WaveOut;
    out.offset = off;
    out.normal = normalize(cross(tz, tx));
    out.jacobian = (1.0 - jxx) * (1.0 - jzz) - jxz * jxz;
    out.slope_var = faded;
    return out;
}

// ---------------------------------------------------------------- fine wind waves
// The fine waves' tiles (`render/detail.rs`) at world x/z `p`, for a body that shows them at
// `scale` (amplitude) with its wind turned `turn` (cos, sin) from the tiles' wind. The pixel's
// footprint `fp` picks the mip, and what the mip averages away comes back as slope variance
// (LEAN mapping: the mips hold the slopes' second moments too).
struct Detail {
    grad: vec2<f32>,  // dh/dx, dh/dz
    variance: f32,    // mean square slope the pixel doesn't resolve
    height: f32,
    squeeze: f32,     // 1 − Jacobian of the chop: > 0 where crests pinch
    foam: f32,        // foam lingering where they broke
};

fn turn_by(v: vec2<f32>, turn: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(turn.x * v.x - turn.y * v.y, turn.y * v.x + turn.x * v.y);
}

fn detail_at(p: vec2<f32>, scale: f32, turn: vec2<f32>, fp: Footprint) -> Detail {
    var out = Detail(vec2<f32>(0.0), 0.0, 0.0, 0.0, 0.0);
    if (scale <= 0.0 || water.g.detail2.z < 0.5) { return out; }
    // Into the tiles' frame.
    let back = vec2<f32>(turn.x, -turn.y);
    let q = turn_by(p, back);
    let along = turn_by(fp.view, back);
    let side = vec2<f32>(-along.y, along.x);
    // The sampler filters isotropically: the footprint's geometric mean along the view, so
    // grazing views keep their ripples (what it misses is in the variance anyway).
    let len_along = fp.across * sqrt(fp.stretch);
    var g = vec2<f32>(0.0);
    for (var c = 0; c < 2; c++) {
        let inv = select(water.g.detail.y, water.g.detail.x, c == 0);
        let uv = q * inv;
        let ddx = along * (len_along * inv);
        let ddy = side * (fp.across * inv);
        let a = textureSampleGrad(detail_tex, linear_repeat, uv, c * 2, ddx, ddy);
        let m = textureSampleGrad(detail_tex, linear_repeat, uv, c * 2 + 1, ddx, ddy);
        g += a.xy;
        out.variance += max(m.x - a.x * a.x, 0.0) + max(m.y - a.y * a.y, 0.0);
        out.height += a.z;
        out.squeeze += 1.0 - a.w;
        out.foam = max(out.foam, m.w);
    }
    out.grad = turn_by(g, turn) * scale;
    out.variance *= scale * scale;
    out.height *= scale;
    out.squeeze *= scale;
    return out;
}

// The fine waves' height at a vertex `spacing` meters from its neighbors (mips average away
// what the grid can't hold).
fn detail_height(p: vec2<f32>, scale: f32, turn: vec2<f32>, spacing: f32) -> f32 {
    if (scale <= 0.0 || water.g.detail2.z < 0.5) { return 0.0; }
    let q = turn_by(p, vec2<f32>(turn.x, -turn.y));
    var h = 0.0;
    for (var c = 0; c < 2; c++) {
        let inv = select(water.g.detail.y, water.g.detail.x, c == 0);
        // Texels per grid cell; a cell needs two texels' worth of mip to hold a wave.
        let lod = log2(max(spacing * 2.0 * inv * 128.0, 1.0));
        h += textureSampleLevel(detail_tex, linear_repeat, q * inv, c * 2, lod).z;
    }
    return h * scale;
}

// How much of a camera-centred grid (the ripples, the dispersive surface's levels) shows at
// `uv` (0..1 across it): all of it in the middle, fading out over the outer third of a round
// patch. A square cut at the edge read from the air as a sharp-edged block of detailed water
// under a low-flying craft (playtest 2026-10-29 item 7).
fn grid_fade(uv: vec2<f32>) -> f32 {
    return 1.0 - smoothstep(0.65, 0.98, length(uv - vec2<f32>(0.5)) * 2.0);
}

// Interactive ripples at a camera-relative x/z: (height, foam, dh/dx, dh/dz), faded at the edge.
fn ripple_at(rel_xz: vec2<f32>) -> vec4<f32> {
    if (water.g.ripple.w < 0.5) { return vec4<f32>(0.0); }
    // The dispersive surface's long waves, out to 128 m (`surface.wgsl`'s coarse level).
    var long = vec4<f32>(0.0);
    if (water.g.coarse.w > 0.5) {
        let cuv = (rel_xz - water.g.coarse.xy) / water.g.coarse.z;
        if (all(cuv > vec2<f32>(0.0)) && all(cuv < vec2<f32>(1.0))) {
            let s = textureSampleLevel(coarse_tex, linear_clamp, cuv, 0.0);
            long = vec4<f32>(s.x, 0.0, s.y, s.z) * grid_fade(cuv);
        }
    }
    let uv = (rel_xz - water.g.ripple.xy) / water.g.ripple.z;
    if (any(uv <= vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) { return long; }
    let fade = grid_fade(uv);
    var r = textureSampleLevel(ripple_tex, linear_clamp, uv, 0.0);
    if (water.g.detail.w > 0.5) {
        // The dispersive surface's short waves, with the grid's foam.
        let s = textureSampleLevel(surface_tex, linear_clamp, uv, 0.0);
        r = vec4<f32>(s.x, r.y, s.y, s.z);
    }
    return r * fade + long;
}

// ---------------------------------------------------------------- swash
// The swash over the beaches (`crate::swash`), at a camera-relative x/z: (level rel camera y,
// depth m, how much of it runs free 0..1, foam), bilinear over the cells that hold water
// (cells outside the band hold none). w = 0 where there is no swash.
struct Swash {
    level: f32,
    depth: f32,
    w: f32,
    foam: f32,
};

fn swash_at(rel_xz: vec2<f32>) -> Swash {
    var out = Swash(0.0, 0.0, 0.0, 0.0);
    if (water.g.swash.w < 0.5) { return out; }
    let n = i32(textureDimensions(swash_a).x);
    let g = (rel_xz - water.g.swash.xy) / water.g.swash2.y - vec2<f32>(0.5);
    if (any(g < vec2<f32>(0.0)) || any(g > vec2<f32>(f32(n) - 1.0))) { return out; }
    let i = min(vec2<i32>(floor(g)), vec2<i32>(n - 2));
    let f = g - vec2<f32>(i);
    var sum = vec4<f32>(0.0);
    var weight = 0.0;
    for (var c = 0; c < 4; c++) {
        let o = vec2<i32>(c & 1, c >> 1);
        let t = textureLoad(swash_a, i + o, 0);
        if (t.x < -1e3) { continue; }
        let wo = mix(1.0 - f.x, f.x, f32(o.x)) * mix(1.0 - f.y, f.y, f32(o.y));
        sum += t * wo;
        weight += wo;
    }
    if (weight < 1e-4) { return out; }
    let t = sum / weight;
    // Faded out at the window's edge, as the ripple grids are.
    let fade = grid_fade((g + 0.5) / f32(n)) * saturate(weight * 2.0);
    out.level = water.g.swash2.x + t.x;
    out.depth = t.y;
    out.w = saturate(1.0 - t.z) * fade;
    out.foam = t.w;
    return out;
}

// The swash as body `bi` draws it: its own shore's, none of another lake's. The swash is one
// grid under every lake in reach, and each lake's mesh is rings round the camera out to its
// far side. A lake that took any swash for its own drew over another's beach wherever its
// rings crossed it: a second, coarser sheet in its own colours, with spikes where its points
// fell back to its own level (the cove's far end under the main lake's rings, 2026-12-01).
fn swash_of(bi: u32, rel_xz: vec2<f32>) -> Swash {
    let none = Swash(0.0, 0.0, 0.0, 0.0);
    if (water.bodies[bi].look.w < 0.5) { return none; }
    let sw = swash_at(rel_xz);
    if (sw.w <= 0.0) { return none; }
    let own = water.bodies[bi].origin.y;
    // The lake whose still water lies there, by its level. Up a beach past any lake's still
    // water the grid can't say: there, the lake in reach whose level the sheet stands near.
    let n = i32(textureDimensions(swash_d).x);
    let cell = clamp(vec2<i32>(floor((rel_xz - water.g.swash.xy) / water.g.swash2.y)), vec2<i32>(0), vec2<i32>(n - 1));
    let still = textureLoad(swash_d, cell, 0).w;
    if (still > -1e3) {
        if (abs(water.g.swash2.x + still - own) > SWASH_LEVEL_M) { return none; }
    } else if (body_inset(bi, body_local(bi, rel_xz)) < -SWASH_REACH_M || abs(sw.level - own) > SWASH_RISE_M) {
        return none;
    }
    return sw;
}

// What the sand remembers at a camera-relative x/z: (sheen, damp, mark, ground rel camera y).
fn swash_sand(rel_xz: vec2<f32>) -> vec4<f32> {
    if (water.g.swash.w < 0.5) { return vec4<f32>(0.0, 0.0, 0.0, -1e9); }
    let uv = (rel_xz - water.g.swash.xy) / water.g.swash.z;
    if (any(uv <= vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) { return vec4<f32>(0.0, 0.0, 0.0, -1e9); }
    let t = textureSampleLevel(swash_b, linear_clamp, uv, 0.0);
    return vec4<f32>(t.xyz * grid_fade(uv), water.g.swash2.x + t.w);
}

// What breaking has left in the swash at a camera-relative x/z: (air under the surface,
// breaking now, sand stirred up, the share of it that is water thrown against rock).
fn froth_at(rel_xz: vec2<f32>) -> vec4<f32> {
    if (water.g.swash.w < 0.5) { return vec4<f32>(0.0); }
    let uv = (rel_xz - water.g.swash.xy) / water.g.swash.z;
    if (any(uv <= vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) { return vec4<f32>(0.0); }
    // Read over two cells each way, not one: what is breaking is found from the flow a cell
    // either side of each cell, so at a thin front every other cell can say it breaks and
    // its neighbours not, and read cell by cell that drew the front's edge as a grid of
    // white dots (2026-12-02). Four taps half a cell out weigh three cells 1, 2, 1, which
    // is blind to exactly that pattern.
    let h = vec2<f32>(0.5, -0.5) * water.g.swash2.y / water.g.swash.z;
    let t = textureSampleLevel(swash_c, linear_clamp, uv + h.xx, 0.0)
        + textureSampleLevel(swash_c, linear_clamp, uv + h.xy, 0.0)
        + textureSampleLevel(swash_c, linear_clamp, uv + h.yx, 0.0)
        + textureSampleLevel(swash_c, linear_clamp, uv + h.yy, 0.0);
    return 0.25 * t * grid_fade(uv);
}

// How the swash moves at a camera-relative x/z: (velocity x, z in m/s, how fast two waves are
// closing on each other there in m/s, the still level there, which `swash_of` reads unblended).
fn swash_flow(rel_xz: vec2<f32>) -> vec4<f32> {
    if (water.g.swash.w < 0.5) { return vec4<f32>(0.0); }
    let uv = (rel_xz - water.g.swash.xy) / water.g.swash.z;
    if (any(uv <= vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) { return vec4<f32>(0.0); }
    return textureSampleLevel(swash_d, linear_clamp, uv, 0.0) * grid_fade(uv);
}

// Sand a breaker has stirred off the bed (`silt` 0..1): the water turns milky and sand-colored
// and hides the bottom, as a surf zone's does between sets.
// A sump is not one even colour: seen from the air its water is marbled, clouds of silt
// stirred up and carried on the drift (paler, tan), swirls of bloom in the top meter (green),
// stagnant reaches gone near black with what has rotted in them, each tens to a hundred meters
// across and drawn out in the slow eddies. On a body with a sump's skin (`WaterScum`), by how
// dirty it is; the bloom by its duckweed.
const MURK_SILT: f32 = 2.2;
const MURK_BLOOM: f32 = 1.5;
const MURK_DARK: f32 = 0.75;
const MURK_SILT_COLOR: vec3<f32> = vec3<f32>(0.56, 0.45, 0.29);
const MURK_BLOOM_COLOR: vec3<f32> = vec3<f32>(0.3, 0.56, 0.14);
fn sump_murk(look: WaterLook, wp: vec2<f32>, sc: vec4<f32>) -> WaterLook {
    let k = saturate(2.0 * max(max(sc.x, sc.y), max(sc.z, sc.w)));
    if (k <= 0.0) { return look; }
    // (Warped twice, the second warp drawn out by the first: plumes in filaments and swirls,
    // not round blots.)
    let w1 = vec2<f32>(value_noise2(wp * 0.005 + vec2<f32>(1.3, 8.2)), value_noise2(wp * 0.005 + vec2<f32>(6.1, 2.7))) - 0.5;
    let q = wp + w1 * 140.0;
    let w2 = vec2<f32>(value_noise2(q * 0.018 + vec2<f32>(4.6, 0.9)), value_noise2(q * 0.018 + vec2<f32>(2.2, 7.3))) - 0.5;
    let q2 = q + w2 * 40.0;
    let silt = smoothstep(0.5, 0.8, fbm2(TURN_A * q2 * 0.011 + vec2<f32>(3.9, 5.5), 3) / 0.875) * k;
    let bloom = smoothstep(0.52, 0.8, fbm2(TURN_B * q2 * 0.019 + vec2<f32>(7.4, 1.6), 3) / 0.875)
        * (1.0 - 0.6 * silt) * saturate(sc.x * 2.5) * k;
    let dark = smoothstep(0.5, 0.78, fbm2(TURN_C * q * 0.008 + vec2<f32>(0.7, 9.3), 2) / 0.75) * (1.0 - silt) * (1.0 - bloom) * k;
    // (The water's glow goes nearly with its scattering.)
    let absorb = look.absorb * (1.0 + 0.3 * dark);
    let scat = look.scattering * (1.0 + MURK_SILT * silt + MURK_BLOOM * bloom) * (1.0 - MURK_DARK * dark);
    // (`scatter_color` is the share of the scattering sent back, a few percent: only the hue
    // changes, its size stays. Taken as given, the colours sent back ten times the light.)
    let size = dot(look.scatter_color, vec3<f32>(1.0 / 3.0));
    let silt_col = MURK_SILT_COLOR * size / dot(MURK_SILT_COLOR, vec3<f32>(1.0 / 3.0));
    let bloom_col = MURK_BLOOM_COLOR * size / dot(MURK_BLOOM_COLOR, vec3<f32>(1.0 / 3.0));
    let col = mix(mix(look.scatter_color, silt_col, 0.7 * silt), bloom_col, 0.6 * bloom);
    return WaterLook(absorb, scat, col, look.roughness, look.foam, look.caustics * (1.0 - 0.6 * silt), look.refraction);
}

fn stirred(look: WaterLook, silt: f32) -> WaterLook {
    if (silt < 0.004) { return look; }
    let sand = vec3<f32>(0.62, 0.53, 0.37);
    return WaterLook(look.absorb + vec3<f32>(0.25, 0.12, 0.08) * silt,
                     look.scattering + 1.6 * silt,
                     mix(look.scatter_color, sand, saturate(silt * 1.3)), look.roughness,
                     look.foam, look.caustics * (1.0 - 0.7 * silt), look.refraction);
}

// The swash's level as the mesh holds it at a vertex `spacing` m from its neighbours: its
// mean over that far, taken cell by cell. A front or a ridge narrower than the mesh (a bore
// a meter high running over drained sand, two bores meeting) taken at single points comes
// out a saw's edge, a tooth per ring; a mean of a few taps moved in steps as a tap crossed
// the front, and drew the teeth as a grid of dots down the wave's face.
// With it (`y`), how steep the mesh stands there, rise over run: the mesh holds a narrow
// ridge wider than the cells do, so its flanks lie on cells that are flat. (Zero where the
// mesh is finer than the cells, whose own slope says it there.)
fn swash_mesh_level(bi: u32, rest: vec2<f32>, sw: Swash, spacing: f32) -> vec2<f32> {
    let cell = water.g.swash2.y;
    if (sw.w <= 0.0 || 0.5 * spacing < cell) { return vec2<f32>(sw.level, 0.0); }
    // Taps a cell apart across the mesh's spacing, an even count each way (at most six: far
    // from the eye the mesh is meters wide and its teeth are smaller than a pixel).
    let half = clamp(i32(ceil(0.5 * spacing / cell)), 1, 3);
    let step = spacing / f32(2 * half);
    var sum: array<f32, 4>;
    var weight: array<f32, 4>;
    for (var j = -half; j < half; j++) {
        for (var i = -half; i < half; i++) {
            let t = swash_of(bi, rest + (vec2<f32>(f32(i), f32(j)) + 0.5) * step);
            if (t.w > 0.0) {
                let q = i32(i >= 0) + 2 * i32(j >= 0);
                sum[q] += t.level;
                weight[q] += 1.0;
            }
        }
    }
    let all = weight[0] + weight[1] + weight[2] + weight[3];
    if (all < 0.5) { return vec2<f32>(sw.level, 0.0); }
    let level = (sum[0] + sum[1] + sum[2] + sum[3]) / all;
    var steep = 0.0;
    if (min(min(weight[0], weight[1]), min(weight[2], weight[3])) > 0.5) {
        let q = vec4<f32>(sum[0] / weight[0], sum[1] / weight[1], sum[2] / weight[2], sum[3] / weight[3]);
        steep = length(vec2<f32>(q.y + q.w - q.x - q.z, q.z + q.w - q.x - q.y)) / spacing;
    }
    return vec2<f32>(level, steep);
}

// The swash's slope at a camera-relative x/z (d level/dx, d level/dz).
fn swash_slope(rel_xz: vec2<f32>) -> vec2<f32> {
    let e = water.g.swash2.y;
    let xp = swash_at(rel_xz + vec2<f32>(e, 0.0));
    let xm = swash_at(rel_xz - vec2<f32>(e, 0.0));
    let zp = swash_at(rel_xz + vec2<f32>(0.0, e));
    let zm = swash_at(rel_xz - vec2<f32>(0.0, e));
    if (xp.w * xm.w * zp.w * zm.w <= 0.0) { return vec2<f32>(0.0); }
    return vec2<f32>(xp.level - xm.level, zp.level - zm.level) / (2.0 * e);
}

// Currents stirred into the ripple grid at a camera-relative x/z: (x, z m/s, 0, bubbles 0..1),
// faded at the edge.
fn current_at(rel_xz: vec2<f32>) -> vec4<f32> {
    if (water.g.ripple.w < 0.5) { return vec4<f32>(0.0); }
    let uv = (rel_xz - water.g.ripple.xy) / water.g.ripple.z;
    if (any(uv <= vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) { return vec4<f32>(0.0); }
    return textureSampleLevel(current_tex, linear_clamp, uv, 0.0) * grid_fade(uv);
}

// Foam and bubbles the ripple grid's wakes left behind at a camera-relative x/z: the trail's
// share, which takes over as the grid fades out (Crest's blend from one level of its cascade
// to the next), and fades out itself in a circle four times as wide.
fn trail_at(rel_xz: vec2<f32>) -> vec2<f32> {
    if (water.g.trail.w < 0.5) { return vec2<f32>(0.0); }
    let tuv = (rel_xz - water.g.trail.xy) / water.g.trail.z;
    if (any(tuv <= vec2<f32>(0.0)) || any(tuv >= vec2<f32>(1.0))) { return vec2<f32>(0.0); }
    var t = textureSampleLevel(trail_tex, linear_clamp, tuv, 0.0).xy * grid_fade(tuv);
    if (water.g.ripple.w > 0.5) {
        let uv = (rel_xz - water.g.ripple.xy) / water.g.ripple.z;
        if (all(uv > vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0))) { t *= 1.0 - grid_fade(uv); }
    }
    return t;
}

// Rain falling at a camera-relative x/z, mm/h.
fn rain_at(rel_xz: vec2<f32>) -> f32 {
    var r = water.g.rain.x;
    for (var i = 0u; i < min(water.g.counts.y, 4u); i++) {
        let s = water.g.showers[i];
        if (length(rel_xz - s.xy) < s.z) { r += s.w; }
    }
    return r;
}

// Gusts: the breeze roughens the water in drifting patches (cat's paws), calm in between.
// About 1 on average.
fn gusts(p: vec2<f32>, wind_dir: vec2<f32>, wind: f32) -> f32 {
    let drift = wind_dir * time_s() * (0.4 + 0.1 * wind);
    let gust = value_noise2(p * 0.09 - drift * 0.09) * 0.65 + value_noise2(p * 0.31 - drift * 0.31) * 0.35;
    return 0.35 + 1.3 * smoothstep(0.3, 0.75, gust);
}

// A swamp's patches of breeze (`fs_body`): how finely (1/m), and the water's mean square
// slope in the calm between them and in them, against an even breeze's. (Roughness goes as
// its fourth root: a calm patch needs a twentieth of the slope to read as a mirror.)
const PAW_SCALE: f32 = 0.022;
const PAW_CALM: f32 = 0.04;
const PAW_GUST: f32 = 2.0;
// And how rough the glassy water between them can be, at most. (Roughness goes as the
// slopes' fourth root, so cutting the slopes alone left it at 0.25 to 0.35 and the far water
// a pale sheet of glitter still; at 0.15 it is a dark mirror with the trees in it.)
const PAW_GLASS_ROUGH: f32 = 0.15;
// Near the eye (pixels under this, m, fading out by four times it) a paw roughens the water
// instead of steepening its drawn waves, by this mean square slope per unit of `paw` over 1.
const PAW_NEAR_M: f32 = 0.015;
const PAW_SHIVER_MSS: f32 = 0.006;
// How much lower than elsewhere a filmed sump's drawn waves lie near the eye.
const SUMP_NEAR_CALM: f32 = 0.45;

// How much of the wind reaches body `bi`'s water at camera-relative `rel` (crate::shelter):
// 0 in the lee of its banks and crags .. 1 in the open.
fn shelter_at(bi: u32, rel: vec3<f32>) -> f32 {
    let s = water.g.shelter;
    if (i32(bi) != i32(s.w)) { return 1.0; }
    let uv = (rel.xz - s.xy) / s.z;
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) { return 1.0; }
    let t = clamp(uv * SHELTER_N, vec2<f32>(0.5), vec2<f32>(SHELTER_N - 0.5));
    return textureSampleLevel(shelter_tex, linear_clamp, t / ATLAS, 0.0).r;
}

// The shelter mask's and the gather field's texture: the mask's SHELTER_N² texels in the top
// left corner, the field's GATHER_N² under them (render/mod.rs `ATLAS_W`, `ATLAS_H`).
const SHELTER_N: f32 = 64.0;
const GATHER_N: f32 = 192.0;
const ATLAS: vec2<f32> = vec2<f32>(192.0, 448.0);
// crate::gather::DIST_MAX_M: the field's distances to a wall are kept to this (m).
const GATHER_DIST_M: f32 = 16.0;

// Where a sump's skin gathers on body `bi` at camera-relative `rel` (crate::gather): distance
// to the nearest wall, pile or hull (m), how shut in the water is (0 open .. 1 walled round),
// how near the next obstacle downwind is (0 none .. 1 right there), and how much of the field
// is there (1 inside, fading to 0 at its edge; 0 with none: a neutral, open-ish water).
// The atlas at `t` (texels, centers at .5) through a cubic B-spline, in four bilinear taps.
fn sample_smooth(t: vec2<f32>) -> vec4<f32> {
    let tc = t - 0.5;
    let i = floor(tc);
    let f = tc - i;
    let f2 = f * f;
    let f3 = f2 * f;
    let w0 = (1.0 - 3.0 * f + 3.0 * f2 - f3) / 6.0;
    let w1 = (4.0 - 6.0 * f2 + 3.0 * f3) / 6.0;
    let w2 = (1.0 + 3.0 * f + 3.0 * f2 - 3.0 * f3) / 6.0;
    let w3 = f3 / 6.0;
    let g0 = w0 + w1;
    let g1 = w2 + w3;
    let h0 = (i - 0.5 + w1 / g0) / ATLAS;
    let h1 = (i + 1.5 + w3 / g1) / ATLAS;
    return g0.y * (g0.x * textureSampleLevel(shelter_tex, linear_clamp, h0, 0.0)
            + g1.x * textureSampleLevel(shelter_tex, linear_clamp, vec2<f32>(h1.x, h0.y), 0.0))
        + g1.y * (g0.x * textureSampleLevel(shelter_tex, linear_clamp, vec2<f32>(h0.x, h1.y), 0.0)
            + g1.x * textureSampleLevel(shelter_tex, linear_clamp, h1, 0.0));
}

fn gather_at(bi: u32, rel: vec3<f32>) -> vec4<f32> {
    let g = water.g.gather;
    let open = vec3<f32>(GATHER_DIST_M, 0.3, 0.0);
    if (i32(bi) != i32(g.w)) { return vec4<f32>(open, 0.0); }
    // The far field (coarse, over the whole town from the air) where the near one doesn't
    // reach; the near one over it.
    let near = gather_field(rel, g.xyz, SHELTER_N);
    var here = vec4<f32>(open, 0.0);
    let gf = water.g.gather_far;
    if (gf.w > 0.5 && near.w < 1.0) {
        let far = gather_field(rel, gf.xyz, SHELTER_N + GATHER_N);
        here = vec4<f32>(mix(open, far.xyz, far.w), far.w);
    }
    return vec4<f32>(mix(here.xyz, near.xyz, near.w), max(near.w, here.w));
}

// One gather field's texel at `rel` (`place`: its corner rel camera x, z and size, m; `row`:
// its first row in the atlas): distance to a wall (m), shut in, downwind (`gather_at`), and how
// far inside the field (0 outside, fading in over its rim).
fn gather_field(rel: vec3<f32>, place: vec3<f32>, row: f32) -> vec4<f32> {
    let uv = (rel.xz - place.xy) / place.z;
    let inside = smoothstep(0.0, 0.06, min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y)));
    if (inside <= 0.0) { return vec4<f32>(0.0); }
    // Cubic B-spline, not bilinear: a bilinear field's contours (the edge of a mat, of the
    // canal lane) break at every texel into a staircase a boat's eye sees close up.
    let t = clamp(uv * GATHER_N, vec2<f32>(1.5), vec2<f32>(GATHER_N - 1.5)) + vec2<f32>(0.0, row);
    let f = sample_smooth(t);
    return vec4<f32>(f.x * GATHER_DIST_M, f.y, f.z, inside);
}

// Natural slicks (0..1): below about 4 m/s, films of surfactant (algae, pollen) damp the short
// waves in smooth bands and patches drawn out downwind, which drift with the breeze (EPFL's
// Lake Geneva slicks); a stronger wind tears them up.
fn slicks(p: vec2<f32>, wind_dir: vec2<f32>, wind: f32) -> f32 {
    let calm = 1.0 - smoothstep(2.5, 4.5, wind);
    if (calm <= 0.0) { return 0.0; }
    let across = vec2<f32>(-wind_dir.y, wind_dir.x);
    let drift = time_s() * 0.08;
    let q = vec2<f32>(dot(p, wind_dir) * 0.025 - drift * 0.025, dot(p, across) * 0.09);
    let warp = value_noise2(p * 0.05 + vec2<f32>(4.1, 9.3)) * 2.0;
    let bands = value_noise2(q + vec2<f32>(warp, 0.0)) * 0.7 + value_noise2(q * 2.7 + vec2<f32>(1.3, 6.1)) * 0.3;
    return smoothstep(0.52, 0.66, bands) * calm;
}

// ---------------------------------------------------------------- what floats on a sump
// A stagnant town water grows a skin (`WaterScum`): duckweed in mats tens of meters across,
// with ragged edges, fingers and loose fronds drifting off them; tan scum drawn out by the
// breeze into windrows (Langmuir rows) and gathered in the lee; oil in thin marbled films;
// sodden leaves. Boats and swimmers push it aside (`churn`: their wakes' foam and bubbles),
// and the lanes they leave fill in slowly. The mats drift with the wind at a few cm/s.
// (Seen from the air these break the water into a sump's patchwork; from a deck the mats
// are a carpet of fronds you could count.)
// (Measured duckweed reflects about a tenth of the green, half that of the red, a thirtieth
// of the blue: a dull olive, not a lawn.)
// (Sump weed is dulled further by the scum and silt on it.)
const WEED_ALBEDO: vec3<f32> = vec3<f32>(0.05, 0.075, 0.026);
const WEED_YELLOW: vec3<f32> = vec3<f32>(0.075, 0.1, 0.03);
const WEED_ROT: vec3<f32> = vec3<f32>(0.05, 0.045, 0.025);
const WEED_SILT: vec3<f32> = vec3<f32>(0.05, 0.047, 0.03);
// A bloom's film in the top of the water: its hue, how much brighter than the water it is,
// and how much of the water's own light it stands in for where thickest.
const ALGAE_TINT: vec3<f32> = vec3<f32>(0.78, 1.0, 0.46);
const ALGAE_GAIN: f32 = 0.9;
const ALGAE_HIDES: f32 = 0.6;
const SCUM_ALBEDO: vec3<f32> = vec3<f32>(0.24, 0.21, 0.14);
const LEAF_ALBEDO: vec3<f32> = vec3<f32>(0.2, 0.11, 0.04);
// The mats' patches from the air (`shade_floating`): from pixels this size (m) up, fully by
// five times it; how far their tone goes toward thick-yellowed / thin-sodden, and how much
// of a thin patch's cover the water shows through.
const FAR_MOTTLE_FROM: f32 = 0.03;
const FAR_MOTTLE: f32 = 0.75;
const FAR_THIN: f32 = 0.85;
// A mat's grain between its fronds and the air (`mat_grain`): from pixels this size (m) up
// over to twice it; how far its rafts of fronds go lighter and darker; how much of a loose
// mat's area the threads and the pinholes of water between them cover (the share of the
// drawn ones, which stands in for them once they are under a pixel).
const GRAIN_FROM: f32 = 0.012;
const GRAIN_TONE: f32 = 0.75;
const GRAIN_THREADS: f32 = 0.063;
const GRAIN_PINS: f32 = 0.034;
// The fronds' waxy glints averaged over a pixel too large to draw them (`shade_floating`):
// the broad lobe their domed tops make together (a Blinn exponent).
// and how strong it is. (As strong in all as the drawn glints, it frosted a mat in the sun
// grey: a pixel's fronds shade one another's glints.)
const MAT_SHEEN: f32 = 14.0;
const MAT_SHEEN_SHARE: f32 = 0.018;
// How far a packed band's edge is torn along the wind into tongues and gaps, m (`floating_at`).
const MAT_TONGUE_M: f32 = 7.0;
// A mat's fringe (`floating_at`): how far out of its edge (in the mat field's units) broken-off
// islets of weed lie, drawn out along the wind, and how much of that band they cover at most.
const FRINGE_REACH: f32 = 0.3;
const FRINGE_COVER: f32 = 0.85;
// How far (m) off the edge of a mat packed against a wall its islets reach.
const FRINGE_M: f32 = 6.0;
// How much thinner the islets lie down the middle of a shut-in canal.
const FRINGE_LANE: f32 = 0.7;
// Leads: cracks of open water through a mat, where the wind split it or a punt went through.
// Their half width (m) at the widest, and how far apart they wander (the field's scale, 1/m).
const LEAD_HALF_M: f32 = 1.5;
const LEAD_SCALE: f32 = 0.05;
// How far a sump's films calm the wind's short waves over all of it, at full cover.
const SUMP_CALM: f32 = 0.8;
// How far a mat drifts with the wind, m/s.
const FLOAT_DRIFT_MS: f32 = 0.03;
// The weed's fronds (m): a few millimeters, told apart only close up.
const FROND_M: f32 = 0.006;
// How much of the water shows between the fronds of a thin mat (half that in a packed one),
// how domed a frond's top is, and how glossy it is (its sun highlight's Blinn exponent).
const FROND_GAP: f32 = 0.8;
const FROND_DOME: f32 = 1.1;
const FROND_GLOSS: f32 = 160.0;
// Loose fronds and clumps off a mat's edge, m apart.
const CLUMP_M: f32 = 0.05;
// Leaves: one cell (m) a leaf at most.
const LEAF_CELL_M: f32 = 0.35;
// Holes in a mat: one cell (m) a hole at most.
const HOLE_CELL_M: f32 = 2.4;
// Turns for the mats' noise octaves (37°, 71°, 113°).
const TURN_A: mat2x2<f32> = mat2x2<f32>(0.7986, 0.6018, -0.6018, 0.7986);
const TURN_B: mat2x2<f32> = mat2x2<f32>(0.3256, 0.9455, -0.9455, 0.3256);
const TURN_C: mat2x2<f32> = mat2x2<f32>(-0.3907, 0.9205, -0.9205, -0.3907);
// Rubbish: one cell (m) a piece at most.
const JUNK_CELL_M: f32 = 1.1;
// How the gather field moves the mats (`floating_at`'s `heap`): a wall's pull and how far it
// reaches (m), how much shut-in water closes over, how much a downwind end piles up, and how
// far all that lowers the mats' threshold.
const GATHER_WALL: f32 = 0.6;
const GATHER_WALL_M: f32 = 1.8;
const GATHER_SHUT: f32 = 0.2;
const GATHER_DOWN: f32 = 0.35;
const GATHER_LANE: f32 = 0.42;
const GATHER_MATS: f32 = 0.6;
// How much harder a sparse weed (duckweed 0 rather than 0.55 and up) is drawn to where it
// gathers.
const GATHER_SPARSE: f32 = 2.6;
// How much of the wind a canal shut in between rafts and houses keeps off its water (fs_body).
const CANAL_LEE: f32 = 0.8;
// How far a drain's pour takes the colour of its waste (`fall_dirt`): its froth mostly so,
// its glassy water nearly wholly, at this share of its froth's brightness.
const POUR_TINT: f32 = 0.75;
const POUR_MURK: f32 = 0.5;
// How much darker a dark waste's froth is than white, and how much of its colour goes grey.
const POUR_SHADE: f32 = 0.3;
const POUR_GREY: f32 = 0.25;
// How much less of a drain's stream is froth than a clean stream's (`fs_falls`).
const POUR_GLASSY: f32 = 0.8;
// How far a drain's stream fades into what is behind it, meters (it pours off a hull).
const POUR_SOFT_M: f32 = 0.02;

// The windrows' field at `a` across the wind and `b` along it (m): its rows run where it is
// one half.
// The leads' field (`floating_at`): a lead runs where it crosses its middle.
fn lead_field(q: vec2<f32>) -> f32 {
    return value_noise2(TURN_C * q * LEAD_SCALE + vec2<f32>(4.2, 7.7)) * 0.75
        + value_noise2(TURN_A * q * LEAD_SCALE * 3.3 + vec2<f32>(0.6, 3.9)) * 0.25;
}
// How much the weed is drawn to a place `wall_d` meters from the nearest wall (`floating_at`).
fn gather_heap(wall_d: f32, gat: vec4<f32>) -> f32 {
    // (Away from the walls a canal's middle is a lane kept open by the boats and the drift
    // that carries the mats to the sides: dark water, not a lawn.)
    let lane = smoothstep(1.2, 3.5, wall_d) * gat.w;
    return GATHER_WALL * exp(-wall_d / GATHER_WALL_M) + GATHER_SHUT * (gat.y - 0.3)
        + GATHER_DOWN * gat.z * exp(-wall_d / 8.0) - GATHER_LANE * lane;
}
fn windrow_field(a: f32, b: f32) -> f32 {
    // (Two wobbles: rows a few meters off true over tens of meters, and slow meanders over a
    // hundred or two, so from the air they don't run ruler-straight.)
    let wob = (value_noise2(vec2<f32>(b * 0.03, a * 0.04)) - 0.5) * 14.0
        + (value_noise2(vec2<f32>(b * 0.007 + 3.1, a * 0.01)) - 0.5) * 30.0;
    return value_noise2(vec2<f32>(b * 0.012, (a + wob) * 0.12));
}
// The step (m) its slope is taken over.
const WINDROW_STEP_M: f32 = 0.25;
// How much of the water loose froth flecks cover, seen from afar (what their threshold
// `smoothstep(0.67, 0.73, ..)` leaves of the noise).
const FLECK_COVER: f32 = 0.12;
// How much of a row its froth covers from afar, where its clots are averaged (`floating_at`).
const ROW_FAR_COVER: f32 = 0.55;
// From afar: how often along the wind (1/m) a row swells and thins, and how broad it swells
// (times its half width); how often it breaks into lengths (1/m); how far its faint cast of
// loose froth reaches (times the swollen half width) and how much of it that covers.
const ROW_SWELL_FREQ: f32 = 0.05;
const ROW_SWELL_MAX: f32 = 3.2;
const ROW_GAP_FREQ: f32 = 0.04;
const ROW_CAST_W: f32 = 3.5;
const ROW_CAST_COVER: f32 = 0.22;
// Near, a row's dense core and the band its loose flecks are strewn over, as shares of its
// half width.
const ROW_CORE: f32 = 0.55;
const ROW_SPREAD: f32 = 1.8;
// Rafts of weed adrift (`weed_rafts`): the grid's cell (m), the share of cells with one (at a
// duckweed of 0.25 or more), and their radius (m).
const RAFT_CELL_M: f32 = 3.0;
const RAFT_SHARE: f32 = 0.7;
const RAFT_MIN_M: f32 = 0.25;
const RAFT_MAX_M: f32 = 1.2;
// How much longer along the wind than across a raft is drawn out.
const RAFT_STRETCH: f32 = 1.8;
// How far a sump's oil spreads its slicks (`floating_at`: the threshold drops by this times
// the oil).
const OIL_SPREAD: f32 = 0.3;
// How much of a thin film's colours are washed to grey (a sheen is a faint swirl, not a
// rainbow: at 0.5 the wide slicks over open water went purple and green from a boat).
const OIL_MUTE: f32 = 0.72;

fn floating_at(wp: vec2<f32>, sc: vec4<f32>, wind_dir: vec2<f32>, lee: f32, churn: f32, pixel: f32, gat: vec4<f32>) {
    sump = sc;
    let t = time_s();
    let p = wp - wind_dir * t * FLOAT_DRIFT_MS;
    float_p = p;
    let across = vec2<f32>(-wind_dir.y, wind_dir.x);
    // Shared warp: the mats, slicks and rows bend round the same slow eddies.
    let warp = vec2<f32>(value_noise2(p * 0.011 + vec2<f32>(3.1, 7.4)), value_noise2(p * 0.011 + vec2<f32>(11.7, 1.9))) - 0.5;
    let q = p + warp * 60.0;
    // How finely the noise can be drawn here: an octave whose cells are under a few pixels
    // is averaged (its share stays, its detail goes), so the far water doesn't crawl.
    let fine_seen = 1.0 - smoothstep(0.04, 0.25, pixel);
    let finer_seen = 1.0 - smoothstep(0.01, 0.06, pixel);

    // A second, finer warp drawn out by the first: what the drift makes of a bloom, marbled
    // filaments and swirls (seen from the air the most telling thing about a dirty water).
    let warp2 = vec2<f32>(value_noise2(q * 0.035 + vec2<f32>(8.2, 0.7)), value_noise2(q * 0.035 + vec2<f32>(1.4, 6.6))) - 0.5;
    let q2 = q + warp2 * 22.0;

    // Where it gathers (`gather_at`): packed against walls, piles and hulls, closed over the
    // shut-in canals, piled into the downwind ends, thin over open water. (The distance is
    // wobbled so the packed band along a wall isn't ruled.)
    // (Torn along the wind into tongues meters long and narrow gaps: wobbled only a meter or
    // two, the packed band rounded into lobes, felt from the air.)
    let tongue = value_noise2(vec2<f32>(dot(q, wind_dir) * 0.05, dot(q, across) * 0.3) + vec2<f32>(3.7, 8.8)) - 0.5;
    let wall_d = max(gat.x + MAT_TONGUE_M * tongue + (value_noise2(q * 0.3 + vec2<f32>(6.2, 1.4)) - 0.5) * 2.2
        + (value_noise2(q * 1.4 + vec2<f32>(2.5, 8.1)) - 0.5) * 0.7 * fine_seen, 0.0);
    let at_wall = exp(-wall_d / GATHER_WALL_M);
    let heap = gather_heap(wall_d, gat);
    // (The same as if the wall were half the fringe and the whole fringe nearer: where the
    // mat would reach, its islets do.)
    let heap_half = gather_heap(max(wall_d - FRINGE_M * 0.5, 0.0), gat);
    let heap_far = gather_heap(max(wall_d - FRINGE_M, 0.0), gat);

    // ---- algae and duckweed
    var weed = 0.0;
    var inside = 0.0;
    var frond = 0.0;
    var mat_field = 0.0;
    var mat_th = 1.0;
    if (sc.x > 0.0) {
        // A green film in the water's top centimeters where the bloom is thick: it tints the
        // water, it doesn't hide it.
        algae = smoothstep(0.32 - 0.25 * heap, 0.62 - 0.2 * heap, fbm2(q2 * 0.018 + vec2<f32>(4.4, 2.0), 3)) * min(1.0, sc.x * 1.5);
        // Mats a few strides to tens of meters across, more in the lee of the banks.
        // (Each octave turned its own way: value noise is drawn on a square grid, and a mat's
        // edge cut from it at one angle shows the squares from the air.)
        let big = fbm2(TURN_A * q * 0.055, 3);
        let mid = value_noise2(TURN_B * q * 0.3 + vec2<f32>(5.3, 2.2)) - 0.5;
        let rag = (value_noise2(TURN_C * q * 1.7 + vec2<f32>(1.1, 8.3)) - 0.5) * fine_seen;
        let tear = (value_noise2(q * 9.0) - 0.5) * finer_seen;
        // (What there is gathers: a water with little weed still chokes its canals and lines
        // its walls, only its open water is clear. Less weed in all, so the more it is drawn
        // to where it gathers.)
        let gathers = GATHER_MATS * (1.0 + GATHER_SPARSE * saturate((0.55 - sc.x) / 0.55));
        mat_field = big + 0.14 * mid + 0.07 * rag + 0.03 * tear + 0.1 * (1.0 - lee) + 0.08 * algae + gathers * heap;
        mat_th = 0.75 - 0.28 * sc.x;
        // (Edge as sharp as the pixel lets it be: a mat's edge is a line of fronds.)
        let w = max(0.004, pixel * 0.6);
        // Holes of open water in it, where a fish rose or a coot went through.
        // (Round, each its own size, at jittered places: a threshold on the value noise cut
        // them square, in a checkerboard seen from the air.)
        let hc = stone_cell(q / HOLE_CELL_M + vec2<f32>(9.9, 3.3));
        let hole_r = mix(0.1, 0.36, hash12(hc.id + vec2<f32>(2.9, 7.1))) * step(hash12(hc.id + vec2<f32>(6.3, 0.4)), 0.4);
        let hole_w = max(0.03, pixel / HOLE_CELL_M * 0.7);
        let holes = (1.0 - smoothstep(hole_r - hole_w, hole_r + hole_w, hc.d1 + 0.06 * rag)) * step(0.001, hole_r)
            * (1.0 - smoothstep(0.0, 0.15, mat_field - mat_th - 0.05));
        let mat = smoothstep(mat_th - w, mat_th + w, mat_field) * (1.0 - holes);
        inside = smoothstep(mat_th, mat_th + 0.08, mat_field);
        // Streaks: the bloom's filaments, where the drift has gathered the fronds into lines.
        let ridge = 1.0 - abs(2.0 * fbm2(q2 * 0.04 + vec2<f32>(2.9, 5.1), 3) / 0.875 - 1.0);
        let wide = max(0.012, pixel * 0.08);
        let streak = smoothstep(0.9 - wide, 0.93 + wide, ridge + 0.04 * rag) * smoothstep(0.15, 0.5, algae + 0.3 * sc.x);
        // Loose fronds and clumps scattered off the edges, thinning out over a few meters.
        let loose = max(smoothstep(mat_th - 0.09, mat_th, mat_field) * (1.0 - mat), smoothstep(0.82, 0.9, ridge) * 0.6 * (1.0 - streak));
        let clumps_seen = 1.0 - smoothstep(0.006, 0.02, pixel);
        var clump = 0.0;
        if (clumps_seen > 0.0 && loose > 0.0) {
            let c = stone_cell(p / CLUMP_M);
            let has = step(hash12(c.id + vec2<f32>(4.7, 1.3)), loose * 0.5);
            clump = has * (1.0 - smoothstep(0.2, 0.32, c.d1));
        }
        weed = max(max(mat, streak * 0.95), mix(loose * 0.25, clump, clumps_seen));
        // Off its edge the mat breaks up: islets of weed torn off it and drawn out along the
        // wind, thinning out over several meters of water. (Seen from the air an edge cut
        // clean from the field is a smooth painted outline, a lawn's.)
        // (Off a mat packed against a wall the band is meters wide however steeply the
        // heap falls off there: the field as it would be nearer the wall says how far out.)
        let near_half = smoothstep(mat_th - 0.04, mat_th + 0.04, mat_field + gathers * (heap_half - heap));
        let near_far = smoothstep(mat_th - 0.04, mat_th + 0.04, mat_field + gathers * (heap_far - heap));
        // (Thinner down a shut-in canal's middle: the boats keep their lane open.)
        let fringe = max(smoothstep(mat_th - FRINGE_REACH, mat_th, mat_field), 0.6 * near_half + 0.4 * near_far)
            * (1.0 - mat) * (1.0 - FRINGE_LANE * smoothstep(1.2, 3.5, wall_d) * smoothstep(0.35, 0.6, gat.y) * gat.w);
        if (fringe > 0.0) {
            let isl_n = value_noise2(vec2<f32>(dot(q, wind_dir) * 0.2, dot(q, across) * 0.55) + vec2<f32>(7.3, 2.9)) * 0.7
                + value_noise2(TURN_C * q * 1.1 + vec2<f32>(0.4, 5.2)) * 0.3 * fine_seen;
            let isl_th = 1.0 - 0.85 * fringe;
            let isl_w = max(0.02, pixel * 0.3);
            let islet = smoothstep(isl_th - isl_w, isl_th + isl_w, isl_n);
            // (Past a meter a pixel the islets are smaller than it: only how much they cover.)
            let islet_seen = 1.0 - smoothstep(0.4, 1.5, pixel);
            weed = max(weed, FRINGE_COVER * mix(fringe * fringe * 0.5, islet, islet_seen));
        }
        // Leads: cracks of dark water wandering through the mat, opening and closing along
        // their length. (Not along a wall, where the weed is packed tight.) How far off a
        // lead's line a place is (m) comes from the field's slope, so a lead stays a crack of
        // the same width where the field runs flat.
        if (inside > 0.0) {
            let lf = lead_field(q2);
            let lgx = (lead_field(q2 + vec2<f32>(0.3, 0.0)) - lf) / 0.3;
            let lgy = (lead_field(q2 + vec2<f32>(0.0, 0.3)) - lf) / 0.3;
            let off_m = abs(lf - 0.5) / max(length(vec2<f32>(lgx, lgy)), 0.002);
            let open = smoothstep(0.25, 0.6, value_noise2(q * 0.04 + vec2<f32>(5.1, 8.4)));
            let half_m = LEAD_HALF_M * (open * 1.2 - 0.2) + (value_noise2(q * 0.6) - 0.5) * 0.3 * fine_seen;
            let e = max(0.04, pixel * 0.7);
            let lead = (1.0 - smoothstep(half_m - e, half_m + e, off_m)) * step(0.0, half_m) * inside
                * (1.0 - smoothstep(0.7, 0.95, at_wall));
            weed *= 1.0 - lead * 0.92;
        }
        // Rafts of weed broken off the mats, adrift over the open water (`weed_rafts`): from
        // a boat the open sump is never clear water.
        let rafts = weed_rafts(p, wind_dir, sc.x, pixel);
        weed = max(weed, rafts * (1.0 - mat));
        // The fronds themselves: each its own green, with the water between them showing
        // through the thin parts.
        // (Each an oval leaf a little longer than wide, turned its own way, larger and
        // overlapping where the mat is packed; the dark water shows between them. Each its
        // own green, and domed, so the sun catches each one: a mat close up glitters.)
        if (pixel < FROND_M * 3.0 && weed > 0.0) {
            let f = stone_cell(p / FROND_M);
            // (Only on a mat: over the open water, where a weed of a few percent is drawn as a
            // faint cast, leaf by leaf it was a grain of glittering dots.)
            let seen = (1.0 - smoothstep(FROND_M * 0.5, FROND_M * 3.0, pixel)) * smoothstep(0.45, 0.85, weed);
            let ang = hash12(f.id + vec2<f32>(5.3, 1.1)) * TAU;
            let ax = vec2<f32>(cos(ang), sin(ang));
            let el = vec2<f32>(dot(f.off, ax), dot(f.off, vec2<f32>(-ax.y, ax.x)) * mix(1.25, 1.6, hash12(f.id + vec2<f32>(0.7, 8.8))));
            let r = length(el) / mix(0.4, 0.58, inside);
            let gap = smoothstep(0.82, 1.0, r) * mix(FROND_GAP, FROND_GAP * 0.45, inside);
            weed *= 1.0 - gap * seen;
            frond = (hash12(f.id) - 0.5) * seen;
            frond_lit = mix(1.0, mix(0.55, 1.4, hash12(f.id + vec2<f32>(2.2, 4.4))), seen);
            frond_tilt = smoothstep(0.3, 0.8, inside) * (f.off * FROND_DOME + (vec2<f32>(hash12(f.id + vec2<f32>(9.1, 0.3)), hash12(f.id + vec2<f32>(1.7, 6.2))) - 0.5) * 0.35) * seen;
        }
        // Pushed aside by wakes; the cleared lane's edges are packed.
        let part = smoothstep(0.08, 0.4, churn);
        weed = weed * (1.0 - part) + mat * smoothstep(0.02, 0.1, churn) * (1.0 - part) * 0.3;
        weed = saturate(weed) * min(1.0, sc.x * 3.0);
        // (A raft is whole however little weed the water carries: there are only fewer.)
        weed = max(weed, rafts * (1.0 - part));
        algae *= 1.0 - 0.7 * part;
        // Its colour: fresh green, yellowed in the sun, brown and rotting where it piles up.
        let hue = value_noise2(q * 0.09 + vec2<f32>(2.7, 9.1)) * 0.7 + value_noise2(q * 0.8) * 0.3 * fine_seen;
        float_look.x = smoothstep(0.45, 0.8, hue) - 0.8 * smoothstep(0.55, 0.85, inside * value_noise2(q * 0.05 + vec2<f32>(7.0, 3.0)) * 1.4) + frond;
        // Packed against a wall the fronds ride on one another, thick and rotting.
        float_look.w = max(max(inside, 0.5 * streak), at_wall * smoothstep(-0.1, 0.3, heap));
        float_look.x -= 0.6 * smoothstep(0.5, 0.9, at_wall) * smoothstep(0.3, 0.7, value_noise2(q * 0.5 + vec2<f32>(1.7, 4.2)));
    }

    // ---- scum: tan froth in thin lines along the wind (Langmuir rows), and rimming the mats
    var scum = 0.0;
    if (sc.y > 0.0) {
        let a = dot(p, across);
        let b = dot(p, wind_dir);
        // A row is where the rows' field crosses its middle; how far off that line a place is
        // (m) comes from the field's slope there, so a row stays a line of the same width
        // where the field runs flat (cut from the field's value alone, it swelled into a pad
        // tens of meters wide there).
        let n0 = windrow_field(a, b);
        let ga = (windrow_field(a + WINDROW_STEP_M, b) - n0) / WINDROW_STEP_M;
        let gb = (windrow_field(a, b + WINDROW_STEP_M) - n0) / WINDROW_STEP_M;
        let off_m = abs(n0 - 0.5) / max(length(vec2<f32>(ga, gb)), 0.004);
        let half_w = (0.2 + 0.45 * sc.y) * (0.6 + 0.8 * value_noise2(TURN_B * p * 0.07 + vec2<f32>(3.7, 1.2)));
        let edge = max(0.04, pixel * 0.8);
        let line = 1.0 - smoothstep(half_w - edge, half_w + edge, off_m);
        // How a row swells and thins along the wind, and where it breaks off (`row_far`).
        let along = dot(p, wind_dir);
        let swell = value_noise2(vec2<f32>(along * ROW_SWELL_FREQ, a * 0.08) + vec2<f32>(7.3, 2.9));
        let gap_n = value_noise2(vec2<f32>(along * ROW_GAP_FREQ, a * 0.2) + vec2<f32>(1.9, 8.4));
        let lengths = smoothstep(0.22, 0.42, gap_n);
        // Lumpy, broken lines: clots of froth strung along them, gaps between, the clots drawn
        // out along the row. (Round clots a meter apart strung on a line of one width read
        // from a roof as beads on a rope.)
        let lump = value_noise2(vec2<f32>(along * 0.4, a * 1.5) + vec2<f32>(t * 0.008, 3.3)) * 0.65 + value_noise2(TURN_C * p * 3.7) * 0.35 * fine_seen;
        // (From afar the clots are averaged, the line left thin and streaky, fading in and
        // out along its length: clots and gaps a meter or so long drawn there read from the
        // air as the dashes painted down a road.)
        let lump_seen = 1.0 - smoothstep(0.05, 0.2, pixel);
        let streak = 0.25 + 0.75 * smoothstep(0.25, 0.75, value_noise2(vec2<f32>(dot(p, wind_dir) * 0.035, dot(p, across) * 0.2) + vec2<f32>(5.5, 1.3)));
        // Near, a row is a dense core of clots with loose flecks strewn either side of it,
        // its edges ragged: cut clean at one width it read from a roof or a boat as a band
        // of tan paint, dashed where the clots part.
        let fleck_seen = 1.0 - smoothstep(0.06, 0.35, pixel);
        let fleck_n = value_noise2(TURN_B * p * 2.3 + vec2<f32>(t * 0.03, 1.9)) * 0.7 + value_noise2(TURN_A * p * 6.1) * 0.3;
        // (Near too it swells and thins, its core gone where it breaks off and only a few
        // flecks left strewn across the gap.)
        let half_n = half_w * mix(0.35, 2.4, swell);
        let lengths_n = smoothstep(0.32, 0.55, gap_n);
        let rag = ((value_noise2(TURN_C * p * 1.3 + vec2<f32>(4.1, 0.6)) - 0.5) * 0.8 * fine_seen
            + (value_noise2(TURN_B * p * 4.5 + vec2<f32>(2.2, 7.3)) - 0.5) * 0.35 * finer_seen) * half_n;
        let core = (1.0 - smoothstep(half_n * ROW_CORE - edge, half_n * ROW_CORE + edge, off_m + rag)) * lengths_n;
        let band = 1.0 - smoothstep(half_n * ROW_SPREAD - edge, half_n * ROW_SPREAD + edge, off_m + rag);
        // (Strewn thicker near the core, thinning out to the band's edge.)
        let fl_th = mix(0.6, 0.78, saturate((off_m - ROW_CORE * half_n) / ((ROW_SPREAD - ROW_CORE) * half_n)));
        let strewn = band * (1.0 - core) * mix(FLECK_COVER * 1.2, smoothstep(fl_th - 0.03, fl_th + 0.03, fleck_n), fleck_seen) * mix(0.3, 1.0, lengths_n);
        let row_near = max(core * smoothstep(0.3, 0.55, lump), strewn * smoothstep(0.15, 0.4, lump));
        // From afar a row is not one even thread: it swells into broad soft patches and thins
        // to nothing, broken into lengths with open water between, a faint ragged cast of loose
        // froth either side. (Drawn as one line of the same width the length of a reach, the
        // rows read from the roofs as ropes laid on the water.)
        let half_far = half_w * mix(0.45, ROW_SWELL_MAX, swell * swell);
        let rag_far = (value_noise2(TURN_C * p * 0.45 + vec2<f32>(6.2, 3.3)) - 0.5) * half_far * 1.6;
        let core_far = 1.0 - smoothstep(half_far * 0.5 - edge, half_far + edge, off_m + 0.4 * rag_far);
        let cast_far = 1.0 - smoothstep(half_far, half_far * ROW_CAST_W + edge, off_m + rag_far);
        let row_far = (core_far * ROW_FAR_COVER * mix(0.55, 1.0, swell) + (cast_far - core_far * cast_far) * ROW_CAST_COVER) * lengths * mix(1.0, streak, 0.4);
        let row = mix(row_far, row_near, lump_seen);
        // The froth catches on a mat's edge, a ragged tan rim.
        // (Thin, and fainter from afar: a wide tan rim round every mat read from the air as
        // the sand round a bank.)
        let rim = (1.0 - smoothstep(0.0, 0.012 + pixel * 0.03, abs(mat_field - mat_th + 0.012))) * mix(0.35, 1.0, fine_seen);
        // The drift line: froth packed tight along the wall, broadest where the wind drives at it.
        let drift = (1.0 - smoothstep(0.15, 0.9 + 1.6 * gat.z, wall_d)) * (0.45 + 0.55 * gat.z) * gat.w;
        // Where the rows' field runs flat the froth lies loose: flecks and clots strewn over
        // a stretch of water, not a solid pad. Near, each fleck is drawn; from afar only how
        // much of the water they cover (else they shimmer), a dirty tan cast on the water.
        let loose = smoothstep(0.8, 0.97, 1.0 - abs(2.0 * n0 - 1.0)) * smoothstep(0.3, 0.65, fbm2(TURN_C * p * 0.035 + vec2<f32>(2.1, 6.6), 2) / 0.75);
        let fleck = mix(FLECK_COVER, smoothstep(0.67, 0.73, fleck_n), fleck_seen) * loose;
        scum = saturate(max(max(max(row, fleck), rim * smoothstep(0.35, 0.6, lump) * 0.5), drift * smoothstep(0.3, 0.5, lump)) * min(1.0, sc.y * 2.0));
        scum *= 1.0 - smoothstep(0.1, 0.5, churn);
    }

    // ---- oil: marbled films, rainbow at their thin edges, dull bronze where thick
    var oil = 0.0;
    if (sc.z > 0.0) {
        let o = fbm2(q * 0.045 + vec2<f32>(21.0, 6.0) + warp * 3.0, 3);
        // (Oil spreads widest over the open water, where nothing holds it: there it lies in
        // marbled slicks over a third of the surface at a sump's 0.4.)
        let th = 0.62 - OIL_SPREAD * sc.z - 0.1 * heap;
        oil = smoothstep(th, th + 0.07, o) * min(1.0, sc.z * 2.0);
        // How thick it lies (µm): marbled streaks, thinning to nothing at the edge.
        let swirl = value_noise2(q * 0.4 + warp * 8.0) * 0.65 + value_noise2(q * 1.3 + vec2<f32>(t * 0.01, 0.0)) * 0.35 * fine_seen;
        // (Mostly past the colours, a dull bronze; the bands only toward the thin edges.)
        float_look.y = mix(0.15, 2.4, smoothstep(0.0, 0.1, o - th) * smoothstep(0.15, 0.6, swirl));
        // The weed and the scum lie over it (it spreads between them).
        oil *= 1.0 - max(weed, scum);
        // A hull's churn breaks it into ragged islands that run back together.
        oil *= 1.0 - 0.6 * smoothstep(0.1, 0.6, churn);
    }

    // ---- litter: sodden leaves, a few to a square meter
    var litter = 0.0;
    if (sc.w > 0.0) {
        let seen = 1.0 - smoothstep(0.012, 0.04, pixel);
        if (seen > 0.0) {
            let c = stone_cell(p / LEAF_CELL_M);
            if (hash12(c.id + vec2<f32>(2.2, 7.7)) < sc.w * 0.25 * (0.3 + weed) * clamp(0.3 + 1.5 * heap, 0.1, 1.5)) {
                let ang = hash12(c.id + vec2<f32>(9.4, 0.3)) * TAU;
                let d = c.off * LEAF_CELL_M;
                let u = vec2<f32>(dot(d, vec2<f32>(cos(ang), sin(ang))), dot(d, vec2<f32>(-sin(ang), cos(ang))));
                let len = mix(0.04, 0.1, hash12(c.id + vec2<f32>(1.9, 5.5)));
                // A leaf: pointed at both ends, wider at a third of its length.
                let x = u.x / len;
                let wide = mix(0.22, 0.36, hash12(c.id + vec2<f32>(3.3, 8.8))) * len * sqrt(max(1.0 - x * x, 0.0)) * (1.0 - 0.3 * x);
                let e = max(pixel, 0.002);
                litter = (1.0 - smoothstep(wide - e, wide + e, abs(u.y))) * step(abs(x), 1.0) * seen;
                float_look.z = hash12(c.id + vec2<f32>(6.1, 2.8));
            }
        }
        // Rubbish where the drift leaves it: sticks and broken staves, rags and paper, packed
        // in the corners and along the downwind walls.
        let junk_seen = 1.0 - smoothstep(0.03, 0.09, pixel);
        let junk_here = saturate(1.6 * heap + 0.8 * (1.0 - smoothstep(0.0, 2.5, wall_d)) * gat.w - 0.25);
        if (junk_seen > 0.0 && junk_here > 0.0 && litter < 0.5) {
            let c = stone_cell(p / JUNK_CELL_M);
            if (hash12(c.id + vec2<f32>(5.1, 0.9)) < sc.w * 0.35 * junk_here) {
                let ang = hash12(c.id + vec2<f32>(0.6, 7.3)) * TAU;
                let d = c.off * JUNK_CELL_M;
                var u = vec2<f32>(dot(d, vec2<f32>(cos(ang), sin(ang))), dot(d, vec2<f32>(-sin(ang), cos(ang))));
                let kind = hash12(c.id + vec2<f32>(8.8, 3.1));
                let e = max(pixel, 0.003);
                var half_len = 0.0;
                var half_w = 0.0;
                if (kind < 0.85) {
                    // A stick or a stave: long and thin, a little bowed.
                    half_len = mix(0.12, 0.42, hash12(c.id + vec2<f32>(2.4, 6.6)));
                    half_w = mix(0.012, 0.04, hash12(c.id + vec2<f32>(7.2, 1.8)));
                    u.y += 0.06 * (u.x / half_len) * (u.x / half_len) * (hash12(c.id + vec2<f32>(4.0, 4.0)) - 0.5);
                } else {
                    // A rag or a sodden sheet of paper: ragged, near square.
                    half_len = mix(0.05, 0.13, hash12(c.id + vec2<f32>(2.4, 6.6)));
                    half_w = half_len * mix(0.6, 1.0, hash12(c.id + vec2<f32>(7.2, 1.8)));
                    half_w *= 0.85 + 0.3 * value_noise2(u * 40.0 + c.id);
                }
                let junk = (1.0 - smoothstep(half_len - e, half_len + e, abs(u.x)))
                    * (1.0 - smoothstep(half_w - e, half_w + e, abs(u.y))) * junk_seen;
                if (junk > litter) {
                    litter = junk;
                    // (Negative: wood, -1 .. -2 by how weathered; -0.5: something pale.)
                    float_look.z = select(-0.5, -1.0 - hash12(c.id + vec2<f32>(3.9, 9.2)), kind < 0.85);
                }
            }
        }
        litter *= 1.0 - smoothstep(0.2, 0.6, churn);
    }
    floating = vec4<f32>(weed, scum, oil, litter);
}

// Rafts of duckweed broken off the mats and adrift (`floating_at`): a ragged round raft from
// a hand to two strides across on some of the cells of a jittered grid over the whole water,
// more of them the more weed it carries. From afar only the share of the water they cover.
fn weed_rafts(p: vec2<f32>, wind_dir: vec2<f32>, duckweed: f32, pixel: f32) -> f32 {
    let share = RAFT_SHARE * saturate(duckweed * 4.0);
    if (share <= 0.0) { return 0.0; }
    // (A raft of mean radius r, half of it lace, on a share of the cells covers about that
    // share of pi r^2 / 2 per cell.)
    let r_mean = 0.5 * (RAFT_MIN_M + RAFT_MAX_M);
    let mean_cover = share * 3.14159 * r_mean * r_mean * 0.5 / (RAFT_CELL_M * RAFT_CELL_M);
    // (Drawn one by one only near: from the air they read as a scatter of dots.)
    let seen = 1.0 - smoothstep(0.02, 0.08, pixel);
    if (seen <= 0.0) { return mean_cover; }
    // Drawn out along the wind, which strings them out.
    let across = vec2<f32>(-wind_dir.y, wind_dir.x);
    let s = vec2<f32>(dot(p, wind_dir) / RAFT_STRETCH, dot(p, across));
    let q = s / RAFT_CELL_M + vec2<f32>(4.1, 8.3);
    let cell = floor(q);
    let w = max(0.02, pixel * 0.7);
    let rag = value_noise2(TURN_B * p * 1.6 + vec2<f32>(5.5, 1.1)) - 0.5;
    var raft = 0.0;
    var reach = 0.0;
    // (Every neighbouring cell's raft: one reaching over the cell's edge is not cut off by
    // the nearer point of an empty cell.)
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let c = cell + vec2<f32>(f32(i), f32(j));
            if (hash12(c + vec2<f32>(1.7, 3.9)) >= share) { continue; }
            let o = vec2<f32>(hash12(c + vec2<f32>(0.3, 9.1)), hash12(c + vec2<f32>(7.7, 2.6))) * 0.6 + 0.2;
            let r = mix(RAFT_MIN_M, RAFT_MAX_M, hash12(c + vec2<f32>(5.2, 0.8)));
            let d = length(q - c - o) * RAFT_CELL_M + rag * 0.6 * r;
            let here = 1.0 - smoothstep(r - w, r + w, d);
            if (here > raft) {
                raft = here;
                reach = saturate(1.0 - d / r);
            }
        }
    }
    // Not a disc: a lace of clumps, packed toward its middle, torn into fronds at its edge.
    let lace = value_noise2(TURN_C * p * 2.2 + vec2<f32>(2.2, 7.7)) * 0.7
        + value_noise2(TURN_A * p * 7.5) * 0.3 * (1.0 - smoothstep(0.01, 0.04, pixel));
    raft *= smoothstep(0.55, 0.63, lace + 0.45 * reach);
    return mix(mean_cover, raft, seen);
}

// The skin of a sump over the water's own colour `color` (`floating_at` set what lies here).
// Oil tints the reflection with a thin film's colours and darkens what is under it; weed,
// scum and leaves are matte stuff lying on the water, lit by the sun and the sky as the bank
// is, with a wet sheen. Against posts and hulls (`contact`) the weed packs and the scum rims.
// The lamps' light falling on what floats at camera-relative `rel` facing `n` (irradiance, as
// the sun's `sun_lit * lambert`): every lamp that reaches it, with its shadow, as the ground
// round it is lit (`crates/weather` ground.wgsl).
fn lamps_on(rel: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var out = vec3<f32>(0.0);
    let count = frame.counts.x;
    if (count == 0u) { return out; }
    let lamps = lamp_mask(rel, count);
    let here = sky_volume_at(rel + vec3<f32>(0.0, 0.05, 0.0));
    let noise = frame_noise(pixel_of(rel));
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
            let nl = dot(n, to_light) / max(sqrt(dist2), 1e-4);
            if (nl <= 0.0) { continue; }
            var reach = lamp_reach_sized(lamp_room(light), here, light.position_range.xyz, rel, lamp_radius(light));
            if (reach <= 0.0) { continue; }
            reach *= lamp_shadow(light, rel, vec3<f32>(0.0, 1.0, 0.0), noise);
            if (reach <= 0.0) { continue; }
            let falloff = reach * sq(saturate(1.0 - sq(dist2 / (range * range)))) / max(dist2, sq(lamp_radius(light)));
            out += light.color_radius.rgb * falloff * nl;
        }
    }
    return out;
}

// The lamps mirrored in the water (radiance toward the eye): each lamp a sphere, its glint
// the lobe of the point on it nearest the mirrored ray, widened by the angle it fills (Karis
// 2013, as lib_frame's surfaces), so a calm canal shows a lamp as a spot of its own size and
// the ripples draw it out into a column of broken light toward the eye. `rough` as the sun's.
fn lamp_glints(rel: vec3<f32>, n: vec3<f32>, v: vec3<f32>, n_dot_v: f32, rough: f32) -> vec3<f32> {
    var out = vec3<f32>(0.0);
    let count = frame.counts.x;
    if (count == 0u) { return out; }
    let lamps = lamp_mask(rel, count);
    let here = sky_volume_at(rel + vec3<f32>(0.0, 0.05, 0.0));
    let noise = frame_noise(pixel_of(rel));
    let r_dir = reflect(-v, n);
    let a = max(rough * rough, 0.002);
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
            if (dist2 > range * range || to_light.y <= 0.0) { continue; }
            let dist = sqrt(dist2);
            let bulb = lamp_radius(light);
            let to_ray = dot(to_light, r_dir) * r_dir - to_light;
            let sl = normalize(to_light + to_ray * saturate(bulb / max(length(to_ray), 1e-6)));
            let nl = saturate(dot(n, sl));
            if (nl <= 0.0) { continue; }
            let a_wide = saturate(a + bulb / (2.0 * max(dist, 1e-3)));
            let h = normalize(sl + v);
            let lobe = d_ggx(saturate(dot(n, h)), a_wide) * sq(a / a_wide);
            // (Most of the water sends back nothing of a lamp: skip the reach and shadow tests.)
            if (lobe * nl < 1e-3) { continue; }
            var reach = lamp_reach_sized(lamp_room(light), here, light.position_range.xyz, rel, bulb);
            if (reach <= 0.0) { continue; }
            reach *= lamp_shadow(light, rel, vec3<f32>(0.0, 1.0, 0.0), noise);
            if (reach <= 0.0) { continue; }
            let falloff = reach * sq(saturate(1.0 - sq(dist2 / (range * range)))) / max(dist2, sq(bulb));
            let spec = lobe * v_smith_ggx_correlated(n_dot_v, nl, a) * f_schlick(vec3<f32>(0.02), saturate(dot(sl, h))) * nl;
            out += spec * light.color_radius.rgb * falloff;
        }
    }
    return out;
}

// One octave of a mat's grain: value noise in cells `s` m across, toward its mean (0) once its
// cells shrink under a few pixels.
fn grain_octave(q: vec2<f32>, s: f32, pixel: f32) -> f32 {
    return (value_noise2(q / s) - 0.5) * (1.0 - smoothstep(s * 0.3, s * 0.9, pixel));
}

// A mat's grain at `q` (m, on the drifting skin) seen in pixels `pixel` m across: (tone, -0.5
// to 0.5; how much of the mat there is water showing between the rafts of fronds). Duckweed
// floats in rafts of a few hundred fronds, packed edge to edge in the middle of a mat, with
// threads and pinholes of dark water between them where it lies loose. Each octave is drawn
// only as fine as the pixel lets, then only its mean: past a few cm a pixel the pinholes are
// a share of the water showing through, the same on average as drawn (so a mat keeps its
// tone as it recedes).
fn mat_grain(q: vec2<f32>, pixel: f32) -> vec2<f32> {
    let tone = 0.5 * grain_octave(TURN_A * q + vec2<f32>(3.1, 7.7), 0.9, pixel)
        + 0.35 * grain_octave(TURN_B * q + vec2<f32>(8.4, 1.6), 0.3, pixel)
        + 0.3 * grain_octave(TURN_C * q + vec2<f32>(5.9, 4.2), 0.1, pixel);
    // (Loose here, packed there, over a few meters.)
    let loose = smoothstep(0.3, 0.7, value_noise2(TURN_B * q * 0.18 + vec2<f32>(2.6, 9.3)));
    // Threads of water where the rafts part, wandering meters and broken along their length
    // (where a slow noise crosses its middle: a few cm to a hand wide), and pinholes between.
    // (Pinholes alone, all the same size, pocked the mat like a leopard's coat.)
    let tn = value_noise2(TURN_C * q / 2.5 + vec2<f32>(4.8, 2.2));
    let thread = (1.0 - smoothstep(0.03, 0.06, abs(tn - 0.5))) * smoothstep(0.45, 0.6, value_noise2(TURN_A * q / 0.7 + vec2<f32>(9.6, 3.1)));
    let gn = 0.6 * value_noise2(TURN_C * q / 0.1 + vec2<f32>(6.6, 0.8)) + 0.4 * value_noise2(TURN_A * q / 0.3 + vec2<f32>(1.3, 5.5));
    let pin = 1.0 - smoothstep(0.18, 0.24, gn);
    let threads = mix(GRAIN_THREADS, thread, 1.0 - smoothstep(0.05, 0.14, pixel));
    let pins = mix(GRAIN_PINS, pin, 1.0 - smoothstep(0.03, 0.08, pixel));
    let gap = max(threads, pins) * mix(0.15, 1.0, loose);
    return vec2<f32>(tone, gap);
}

fn shade_floating(color_in: vec3<f32>, rel: vec3<f32>, n: vec3<f32>, v: vec3<f32>, refl: vec3<f32>,
                  water_col: vec3<f32>, fresnel: f32, sun_lit: vec3<f32>, sky_vis: f32, contact: f32) -> vec3<f32> {
    var color = color_in;
    let l = frame.sun_dir.xyz;
    // The film: the reflection the water already gives, through the oil's colours, a little
    // stronger (oil's index is higher) and the water under it duller.
    let oil = floating.z;
    if (oil > 0.0) {
        let cos_t = sqrt(1.0 - (1.0 - dot(n, v) * dot(n, v)) / (1.45 * 1.45));
        let film = oil_film(float_look.y, cos_t);
        let f_oil = min(fresnel * 1.6 + 0.012, 1.0);
        // (Muted: a real sheen is a faint swirl of magenta, green and gold, not a rainbow.)
        let sheen = refl * f_oil * mix(film, vec3<f32>(0.5), OIL_MUTE) * 1.25;
        let under = water_col * (1.0 - f_oil) * 0.75;
        color = mix(color, under + sheen, oil);
    }
    // The algae film: the light the water sends back comes up through green, and more of it.
    // (As bright as the water it lies in, a little more where the sun is on it, but olive: a
    // film lit on its own terms glowed pool green over the dark sump.)
    if (algae > 0.0) {
        let luma = dot(water_col, vec3<f32>(0.2126, 0.7152, 0.0722));
        let olive = ALGAE_TINT / dot(ALGAE_TINT, vec3<f32>(0.2126, 0.7152, 0.0722));
        let film = olive * luma * ALGAE_GAIN;
        color += (1.0 - fresnel) * algae * ALGAE_HIDES * (film - water_col);
    }
    // Matte stuff on the water: weed, scum, leaves, each a wet diffuse layer.
    // (Against a post or a hull the weed packs in a ragged collar, with a rim of froth.)
    var weed = saturate(floating.x + contact * 0.8 * saturate(sump.x * 2.0));
    // From the air a mat is not one even felt: it lies thick and sunlit in places, thin and
    // sodden in others, the dark water showing through it in blotches a few meters across
    // (seen near, the fronds and holes `floating_at` draws carry that).
    let wq = tiling_pos(rel).xz;
    let far = smoothstep(FAR_MOTTLE_FROM, FAR_MOTTLE_FROM * 5.0, pixel_footprint(rel));
    var thick = 0.5;
    if (far > 0.0 && weed > 0.0) {
        thick = smoothstep(0.25, 0.75, fbm2(TURN_B * wq * 0.07 + vec2<f32>(8.1, 2.6), 3) / 0.875);
        let thin = smoothstep(0.35, 0.6, fbm2(TURN_C * wq * 0.22 + vec2<f32>(1.9, 6.4), 2) / 0.75);
        weed *= 1.0 - far * FAR_THIN * (1.0 - thin) * (1.0 - 0.6 * thick);
    }
    // Past the fronds and short of the air its grain: rafts of fronds lighter and darker, the
    // water showing between them. (At a boat's length across a canal a mat drawn without it
    // was a sheet of green paint.)
    let pix = pixel_footprint(rel);
    let grain_in = smoothstep(GRAIN_FROM, GRAIN_FROM * 2.0, pix) * step(0.25, floating.x);
    var grain = vec2<f32>(0.0);
    if (grain_in > 0.0) {
        grain = mat_grain(float_p, pix) * grain_in;
        weed *= 1.0 - grain.y;
    }
    let scum = saturate(floating.y * (1.0 - floating.x) + contact * 0.5 * saturate(sump.y * 2.0) * (1.0 - weed));
    let leaf = floating.w;
    let cover = saturate(weed + scum + leaf);
    if (cover > 0.0) {
        // Lying on the water it follows the long waves, not the ripples.
        // (A mat lies matte and nearly flat: the ripples die under it, the swell lifts it.)
        let nf = normalize(mix(n, vec3<f32>(0.0, 1.0, 0.0), 0.8));
        let lambert = max(dot(nf, l), 0.0);
        let sky = sky_ambient(nf) * sky_vis * PI;
        // (and the lanterns along the quays: by night the weed and froth under them are lit
        // warm, as the decks are, where the water round them only mirrors the lamps)
        let light = sun_lit * lambert + sky + lamps_on(rel, nf);
        let hue = float_look.x;
        var weed_alb = mix(WEED_ALBEDO, WEED_YELLOW, saturate(hue));
        // (Silted over: a sump's weed carries its mud.)
        weed_alb = mix(weed_alb, WEED_SILT, 0.12);
        weed_alb = mix(weed_alb, WEED_ROT, saturate(-hue));
        // A mat's edge is a single layer of fronds over dark water; well inside they pile up.
        weed_alb *= mix(0.6, 1.0, float_look.w);
        // Clumps and drifts in the mat: some thicker and sunlit, some sodden and dark.
        let wp = tiling_pos(rel).xz;
        weed_alb *= mix(0.6, 1.3, fbm2(wp * 0.45 + vec2<f32>(3.3, 1.7), 3) / 0.875);
        // (and hand-sized clusters, where the fronds ride on one another)
        let near = 1.0 - smoothstep(0.02, 0.08, pixel_footprint(rel));
        weed_alb *= 1.0 + 0.45 * near * (value_noise2(wp * 7.0 + vec2<f32>(1.2, 4.4)) - 0.5);
        // (and from the air its patches: fresh and yellowed where it lies thick, brown where
        // it is thin and sodden)
        weed_alb = mix(weed_alb, mix(WEED_ROT * 0.6, WEED_YELLOW * 1.35, thick), far * FAR_MOTTLE);
        // (and each frond its own, near)
        weed_alb *= frond_lit;
        weed_alb *= 1.0 + GRAIN_TONE * grain.x;
        // Leaves of every age: yellow, russet, brown, near black where sodden.
        let age = float_look.z;
        var leaf_alb = mix(mix(vec3<f32>(0.16, 0.11, 0.04), LEAF_ALBEDO, smoothstep(0.0, 0.3, age)), vec3<f32>(0.05, 0.035, 0.02), smoothstep(0.35, 0.9, age));
        // Rubbish: grey weathered wood, dark where it has soaked; rags and paper gone grey-tan.
        if (age < -0.9) {
            leaf_alb = mix(vec3<f32>(0.2, 0.17, 0.13), vec3<f32>(0.07, 0.055, 0.04), saturate(-1.0 - age));
        } else if (age < 0.0) {
            leaf_alb = vec3<f32>(0.2, 0.185, 0.15);
        }
        let lump = 0.85 + 0.3 * value_noise2(wp * 3.0);
        let alb = (weed_alb * weed + SCUM_ALBEDO * lump * scum + leaf_alb * leaf) / max(weed + scum + leaf, 1e-4);
        // A wet waxy sheen: a few percent of what the water mirrors.
        let wet = refl * (0.02 + 0.5 * pow(1.0 - max(dot(nf, v), 0.0), 5.0)) * mix(0.6, 0.2, weed);
        // The fronds' waxy tops catch the sun, each domed its own way: close up a mat glitters
        // in the sun with a highlight on every leaf.
        var gloss = vec3<f32>(0.0);
        // (The mat's own fronds only: the collar packed round a hull or a crate is drawn
        // from its contact, where a glint per leaf was confetti.)
        if (dot(frond_tilt, frond_tilt) > 0.0 && floating.x > 0.25) {
            let nw = normalize(nf + vec3<f32>(frond_tilt.x, 0.0, frond_tilt.y));
            let h = normalize(l + v);
            let spec = (FROND_GLOSS + 8.0) / (8.0 * PI) * pow(max(dot(nw, h), 0.0), FROND_GLOSS);
            gloss = sun_lit * spec * 0.05 * max(dot(nw, l), 0.0) * smoothstep(0.25, 0.7, floating.x) * min(weed, floating.x) / max(cover, 1e-4);
        }
        // (Too far to draw them, the glints of a pixel's fronds together: a broad sheen on the
        // mat toward the sun.)
        let sheen_in = smoothstep(FROND_M * 0.5, FROND_M * 3.0, pix);
        if (sheen_in > 0.0 && floating.x > 0.25) {
            let h = normalize(l + v);
            let spec = (MAT_SHEEN + 8.0) / (8.0 * PI) * pow(max(dot(nf, h), 0.0), MAT_SHEEN);
            gloss += sun_lit * spec * MAT_SHEEN_SHARE * lambert * sheen_in * smoothstep(0.25, 0.7, floating.x) * min(weed, floating.x) / max(cover, 1e-4);
        }
        let stuff = pre_expose(alb * light * INV_PI + gloss) + wet;
        color = mix(color, stuff, saturate(cover));
    }
    return color;
}

// Light off a thin oil film on water, per channel (two-beam interference): `d_um` thick, seen
// at cos θ inside the film. Oil (n 1.45) over water (1.33): one of the two reflections flips
// phase, so the film is dark where it is thinnest and bands through the colours as it thickens;
// past a micron and a half the bands blur to a bronze sheen.
fn oil_film(d_um: f32, cos_t: f32) -> vec3<f32> {
    let lambda = vec3<f32>(0.65, 0.53, 0.45);
    let path = 2.0 * 1.45 * d_um * cos_t;
    let bands = 0.5 - 0.5 * cos(TAU * path / lambda + PI);
    let blur = smoothstep(0.8, 1.6, d_um);
    return mix(bands, vec3<f32>(0.62, 0.5, 0.36), blur);
}

// Small wind ripples (capillary waves): gradient (dh/dx, dh/dz) of short analytic waves
// spread around the wind direction. `wind` m/s; waves shorter than a few pixels of `fp` (along
// their direction) fade out instead of shimmering.
fn capillary_gradient(p: vec2<f32>, wind_dir: vec2<f32>, wind: f32, fp: Footprint) -> vec2<f32> {
    let base = atan2(wind_dir.y, wind_dir.x);
    let strength = 0.02 + 0.07 * saturate(wind / 8.0);
    var g = vec2<f32>(0.0);
    let t = time_s();
    // Bend the crests a little so the few long waves left at a distance don't line up into
    // fingerprint-like bands.
    let q = p + (vec2<f32>(value_noise2(p * 0.37), value_noise2(p * 0.37 + vec2<f32>(17.3, 5.1))) - 0.5) * 1.0;
    for (var i = 0; i < 12; i++) {
        let fi = f32(i);
        let ang = base + (hash12(vec2<f32>(fi, 3.7)) - 0.5) * 3.0;
        let dir = vec2<f32>(cos(ang), sin(ang));
        let lambda = 0.06 + 0.7 * pow(hash12(vec2<f32>(fi, 9.1)), 1.7);
        let lod = saturate(lambda / (footprint_along(fp, dir) * 4.0) - 1.0);
        if (lod <= 0.0) { continue; }
        let k = TAU / lambda;
        let omega = sqrt(9.81 * k + 0.074 / 1000.0 * k * k * k);
        let phase = hash12(vec2<f32>(fi, 1.3)) * TAU;
        let a = strength * lambda / TAU * lod;
        g += dir * (a * k * cos(k * dot(dir, q) - omega * t + phase));
    }
    // Gusts: the breeze roughens the water in drifting patches (cat's paws), calm in between.
    let drift = wind_dir * t * (0.4 + 0.1 * wind);
    let gust = value_noise2(p * 0.09 - drift * 0.09) * 0.65 + value_noise2(p * 0.31 - drift * 0.31) * 0.35;
    return g * (0.25 + 1.5 * smoothstep(0.3, 0.75, gust));
}

// Raindrop rings: gradient of expanding rings in a scattered grid of drop sites. On running
// water (`vel`, m/s) each ring rides the current from where its drop fell, and rapids tear
// rings up before they can spread (on white water a drop is lost in the chop).
// The mean square slope rain adds to the water (`fs_body`'s `slope_var`): the drops' craters,
// crowns and ring waves, a few centimeters, roughen it as a stiff breeze would (rain on a calm
// pond takes its mirror; Bliven et al. 1997 measure ring waves' slopes of 0.1 and more under
// 10-30 mm/h). Near, where `rain_gradient` draws the rings, the rest is what is smaller still.
const RAIN_MSS: f32 = 0.004;
fn rain_rough(mm_h: f32, pixel: f32) -> f32 {
    if (mm_h <= 0.01) { return 0.0; }
    let drawn = 1.0 - smoothstep(0.01, 0.03, pixel);
    return RAIN_MSS * sqrt(saturate(mm_h / 10.0)) * mix(1.0, 0.5, drawn);
}

// Where the drops land the water jumps: a crown and a jet a few centimeters high, gone in a
// tenth of a second, white where they catch the light. Close up the specks (x, 0..1: drawn
// over the shaded water in `fs_body`, as froth's torn cover would eat specks this small),
// from afar their share of the water as foam (y), a faint grey haze on it. `RAIN_SPECK_M`:
// the grid they're scattered on.
const RAIN_SPECK_M: f32 = 0.14;
const RAIN_SPECK_HAZE: f32 = 0.02;
const RAIN_SPECK_ALBEDO: f32 = 0.5;
fn rain_specks(wp: vec2<f32>, mm_h: f32, pixel: f32) -> vec2<f32> {
    if (mm_h <= 0.01) { return vec2<f32>(0.0); }
    let k = sqrt(saturate(mm_h / 10.0));
    let mean = RAIN_SPECK_HAZE * k;
    let seen = 1.0 - smoothstep(0.01, 0.04, pixel);
    if (seen <= 0.0) { return vec2<f32>(0.0, mean); }
    let t = time_s();
    var specks = 0.0;
    for (var layer = 0; layer < 2; layer++) {
        let lf = f32(layer);
        let c = stone_cell(wp / RAIN_SPECK_M + vec2<f32>(lf * 5.7, lf * 2.3));
        let h = hash12(c.id + vec2<f32>(lf * 3.1, 7.7));
        // Each cell's drop lands now and then; it shows for a short share of its period.
        let period = 0.6 + h * 0.9;
        let life = fract(t / period + hash12(c.id + vec2<f32>(9.3, lf)));
        let on = step(life, 0.12) * step(h, 0.35 + 0.5 * k);
        // A crown first, a thin ring spreading out with dark water in it, then the jet that
        // rises from its middle: a point. (Round white dots read as confetti on the water.)
        let u = life / 0.12;
        let ring_r = mix(0.04, 0.17, u);
        // (No thinner than a pixel, and dimmer for it: a sub-pixel ring would flicker.)
        let pw = pixel / RAIN_SPECK_M;
        let rw = max(0.024, pw);
        let ring = (1.0 - smoothstep(rw * 0.5, rw * 1.5, abs(c.d1 - ring_r))) * min(1.0, 0.024 / rw) * (1.0 - u) * 0.8;
        let jr = max(0.035, pw);
        let jet = (1.0 - smoothstep(jr * 0.6, jr * 1.4, c.d1)) * min(1.0, 0.035 / jr) * smoothstep(0.3, 0.5, u);
        let bright = 0.5 + 0.5 * hash12(c.id + vec2<f32>(4.2, lf));
        specks = max(specks, on * max(ring, jet) * bright);
    }
    return vec2<f32>(specks * seen, mean * (1.0 - seen));
}

// Life in a swamp's still water (`swamp_rises`): the rings where marsh gas bubbles up and
// bursts, and fewer, wider ones where a fish or a frog breaks the surface. Each class: its
// grid's cell (m), the share of cells with a source, the time between rings (s, least and
// spread), the share of that the ring runs, how fast it spreads (m/s), its crests' length
// (m) and its steepest slope. (Ripples a few centimeters long run at a quarter to a third of
// a meter a second and fade within a meter or two; the drawn crests stand for the packet.)
const RISE_GAS_CELL: f32 = 2.5;
const RISE_GAS_SHARE: f32 = 0.45;
const RISE_FISH_CELL: f32 = 9.0;
const RISE_FISH_SHARE: f32 = 0.5;
// How fast a ring's train of crests lengthens, against how fast it runs (capillary ripples
// disperse: the short ones outrun the long).
const RISE_SPREAD: f32 = 0.25;
// Seen past the pixel: the band a ring's crests break the mirror over, as a share of how far
// it has run at most, how strongly (a share of the crests' mean square slope), and how far
// the mirror may roughen for it (a share of what that slope says).
const RISE_FAR_BAND: f32 = 0.3;
const RISE_FAR_GAIN: f32 = 0.08;
const RISE_FAR_ROUGH: f32 = 0.6;

// One class of rings at world `p`: slope (x, y), the burst's fleck of froth (z), and the mean
// square slope of crests too fine for the pixel to draw (w). (Seen from a roof the crests are
// lost, but a ring still shows, as a band where the mirror breaks up; that band widens as the
// ring runs, its crests dispersing into a train.)
fn rise_layer(p: vec2<f32>, cell_m: f32, share: f32, period0: f32, period_span: f32, runs: f32,
              speed: f32, lambda: f32, slope: f32, pixel: f32, seed: f32) -> vec4<f32> {
    let seen = 1.0 - smoothstep(lambda * 0.2, lambda * 0.45, pixel);
    let q = p / cell_m;
    let cell = floor(q);
    let k = TAU / lambda;
    let t = time_s();
    var out = vec4<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let c = cell + vec2<f32>(f32(x), f32(y));
            let h = hash12(c + vec2<f32>(seed, 1.3));
            if (h > share) { continue; }
            let period = period0 + period_span * hash12(c + vec2<f32>(5.1, seed));
            let life = fract(t / period + hash12(c + vec2<f32>(seed, 8.7)));
            if (life > runs) { continue; }
            let u = life / runs;
            let age = life * period;
            // (Each ring from a new place in its cell: a burst doesn't come up twice at a spot.)
            let turn = floor(t / period + hash12(c + vec2<f32>(seed, 8.7)));
            let at = (c + vec2<f32>(0.15) + 0.7 * vec2<f32>(hash12(c + vec2<f32>(turn, seed)), hash12(c + vec2<f32>(seed, turn + 3.7)))) * cell_m;
            let d = p - at;
            let r = length(d);
            let front = speed * age;
            let x0 = r - front;
            let w = 1.3 * lambda + RISE_SPREAD * front;
            if (abs(x0) > 3.0 * w) {
                // (Still the burst's fleck, while it lasts.)
                out.z = max(out.z, (1.0 - smoothstep(lambda * 0.3, lambda * 0.6, r)) * (1.0 - smoothstep(0.0, 0.12, u)));
                continue;
            }
            // A ring spreads its energy over its turn and loses it as it goes: fainter as it
            // widens and as it ages.
            let a = slope / k * min(1.0, sqrt(lambda * 6.0 / max(front, 1e-3))) * (1.0 - u);
            let env = exp(-(x0 * x0) / (w * w));
            let dhdr = a * env * (-k * sin(k * x0) - cos(k * x0) * 2.0 * x0 / (w * w));
            out = vec4<f32>(out.xy + d / max(r, 1e-3) * dhdr * seen, out.zw);
            out.z = max(out.z, (1.0 - smoothstep(lambda * 0.3, lambda * 0.6, r)) * (1.0 - smoothstep(0.0, 0.12, u)) * seen);
            // (Past the pixel: the train's mean square slope, smeared over the pixel it falls in.
            // Its band no wider than a third of how far the ring has run, and drawn only once
            // the ring is several times that band across: young, a ring's train is as wide as
            // the ring, and seen from a roof it was a pale blurred disc on the water, a smudge
            // on the lens, not a ring.)
            let wb = min(w, RISE_FAR_BAND * front);
            let wpx = max(wb, pixel);
            let band = exp(-(x0 * x0) / (wpx * wpx)) * wb / wpx * smoothstep(2.0 * wpx, 4.0 * wpx, front);
            out.w += RISE_FAR_GAIN * (a * k) * (a * k) * band * (1.0 - seen);
        }
    }
    return out;
}

// The swamp's rings at world `p` (`fs_body`, on a sump's still water between the breeze's
// patches): slope (x, y), froth (z) and the unresolved crests' mean square slope (w).
fn swamp_rises(p: vec2<f32>, pixel: f32) -> vec4<f32> {
    let gas = rise_layer(p, RISE_GAS_CELL, RISE_GAS_SHARE, 3.0, 5.0, 0.55, 0.26, 0.07, 0.3, pixel, 2.0);
    let fish = rise_layer(p, RISE_FISH_CELL, RISE_FISH_SHARE, 7.0, 9.0, 0.7, 0.34, 0.22, 0.3, pixel, 11.0);
    return vec4<f32>(gas.xy + fish.xy, gas.z * 0.7, gas.w + fish.w);
}

fn rain_gradient(p: vec2<f32>, mm_h: f32, fade_in: f32, vel: vec2<f32>) -> vec2<f32> {
    let fade = fade_in * (1.0 - smoothstep(1.2, 3.0, length(vel)));
    if (mm_h <= 0.01 || fade <= 0.0) { return vec2<f32>(0.0); }
    let density = saturate(0.25 + mm_h * 0.06);
    var g = vec2<f32>(0.0);
    let t = time_s();
    for (var layer = 0; layer < 2; layer++) {
        let lf = f32(layer);
        let scale = 2.5 + lf * 1.7;
        let q = p * scale + vec2<f32>(lf * 7.3, lf * 3.1);
        let cell = floor(q);
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let c = cell + vec2<f32>(f32(x), f32(y));
                let h = hash12(c + vec2<f32>(lf * 13.0, 0.0));
                if (h > density) { continue; }
                let period = 0.7 + h * 0.8;
                let life = fract(t / period + hash12(c + vec2<f32>(3.3, lf)));
                // Carried downstream for as long as it has been spreading.
                let center = c + vec2<f32>(hash12(c + vec2<f32>(1.7, 0.2)), hash12(c + vec2<f32>(2.9, 5.1)))
                    + vel * (life * period * scale);
                let d = q - center;
                let r = length(d);
                let x0 = r - life * 1.1;
                let env = exp(-x0 * x0 * 30.0) * (1.0 - life) * (1.0 - life);
                let dr = (cos(x0 * 22.0) * 22.0 - 60.0 * x0 * sin(x0 * 22.0)) * env;
                g += d / max(r, 1e-3) * dr * 0.012;
            }
        }
    }
    return g * fade;
}

// Bright line network of sunlight focused by the waves, on a bottom at world x/z.
fn caustic_layer(p: vec2<f32>, t: f32) -> f32 {
    let i = floor(p);
    let f = fract(p);
    var d1 = 8.0;
    var d2 = 8.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let g = vec2<f32>(f32(x), f32(y));
            let h = vec2<f32>(hash12(i + g), hash12(i + g + vec2<f32>(19.1, 7.3)));
            let o = 0.5 + 0.42 * sin(t * (0.5 + h * 0.6) + h * TAU);
            let d = length(g + o - f);
            if (d < d1) { d2 = d1; d1 = d; } else if (d < d2) { d2 = d; }
        }
    }
    let edge = 1.0 - smoothstep(0.0, 0.32, d2 - d1);
    return edge * edge;
}

fn caustics(p: vec2<f32>) -> f32 {
    let t = time_s();
    let a = caustic_layer(p * 0.8, t * 0.9);
    let b = caustic_layer(p * 1.15 + vec2<f32>(3.1, 1.7), t * 1.2);
    return a * b * 2.5 + (a + b) * 0.45;
}

// Radiance the water itself sends back (in-scattering of sun and sky), not pre-exposed.
fn medium_radiance(look: WaterLook, rel: vec3<f32>, depth_below: f32) -> vec3<f32> {
    return backscatter(look, rel, depth_below, 0.0, 1.0);
}

// Henyey-Greenstein phase function (1/sr) at the cosine of the scattering angle.
fn phase_hg(cos_t: f32, g: f32) -> f32 {
    let d = 1.0 + g * g - 2.0 * g * cos_t;
    return (1.0 - g * g) / (4.0 * PI * d * sqrt(d));
}

// The water's own light seen along `dir` from inside it, `depth_below` meters under the
// surface, as far as the eye sees: the light coming down scattered once toward the eye,
// L = b·β̃(θ)·E / c per band. Natural waters scatter mostly forward: a Henyey-Greenstein
// phase function with g = 0.924 matches Petzold's measured average (Mobley, Ocean Optics Web
// Book): about 0.004 /sr sideways, a bright halo looking toward the sun, dark looking down
// (the light comes from above: Tyler 1960). The light coming down fades with depth by the
// diffuse attenuation, about (a + bb) / 0.8, not by the beam's a + b. Seen from above the
// water is what it sends back up (`medium_radiance`); from inside it this, which is far less
// saturated: a green lake is a pale green-grey under the water, not a deep green.
fn in_water_radiance(look: WaterLook, dir: vec3<f32>, depth_below: f32) -> vec3<f32> {
    let up = vec3<f32>(0.0, 1.0, 0.0);
    let bb = look.scattering * look.scatter_color;
    let b = look.scattering * look.scatter_color / max(dot(look.scatter_color, vec3<f32>(1.0 / 3.0)), 1e-6);
    let c = look.absorb + b;
    let down = exp(-(look.absorb + bb) / 0.8 * max(depth_below, 0.0));
    // The sun's beam, bent down through the surface (Fresnel's loss is a few percent).
    let sun_in = refract(-frame.sun_dir.xyz, up, 1.0 / 1.333);
    let sun = water_sun(vec3<f32>(0.0)) * max(frame.sun_dir.y, 0.0) * shadow_factor(vec3<f32>(0.0), up);
    let p_sun = phase_hg(dot(sun_in, -dir), 0.924);
    // The sky's light comes down within Snell's window: a broad beam from overhead.
    let sky = sky_ambient(up) * sky_visibility(vec3<f32>(0.0), up) * PI;
    let p_sky = phase_hg(-dir.y, 0.6);
    // Multiple scattering spreads some of it every way.
    let spread = (sun + sky) * (0.15 * b / max(c, vec3<f32>(1e-5))) / (4.0 * PI);
    return pre_expose((b / max(c, vec3<f32>(1e-5)) * (sun * p_sun + sky * p_sky) + spread) * down);
}

// Sunlight reaching camera-relative `rel` through the air and under the clouds' shadows, as the
// ground beside the water gets it (lib_frame `cloud_shadow`).
fn water_sun(rel: vec3<f32>) -> vec3<f32> {
    return frame.sun_color.rgb * sun_transmittance(rel) * cloud_shadow(rel);
}

// `medium_radiance` with `extra_bb` (1/m) more backscattering, white: bubbles, which scatter
// every color alike. What comes back is still tinted by what the water absorbs on the way, so
// a bubble cloud glows in the water's own color, paler: turquoise in a green lake. `sun_vis`:
// how much of the sun reaches the water (a cloud just under the surface sits in its shadows).
fn backscatter(look: WaterLook, rel: vec3<f32>, depth_below: f32, extra_bb: f32, sun_vis: f32) -> vec3<f32> {
    return backscatter_in(look, depth_below, extra_bb, water_sun(rel) * sun_vis,
        sky_visibility(rel, vec3<f32>(0.0, 1.0, 0.0)));
}

// `backscatter` under sunlight `sun_air` (`water_sun` times how much of it reaches the water)
// and the open sky's share `sky_vis` overhead, which a caller that has them passes in.
fn backscatter_in(look: WaterLook, depth_below: f32, extra_bb: f32, sun_air: vec3<f32>, sky_vis: f32) -> vec3<f32> {
    let sun = sun_air * max(frame.sun_dir.y, 0.0);
    let sky = sky_ambient(vec3<f32>(0.0, 1.0, 0.0)) * sky_vis * PI;
    let down = exp(-(look.absorb + vec3<f32>(look.scattering)) * max(depth_below, 0.0));
    let e = (sun * 0.98 + sky) * INV_PI * down;
    // Light the water sends back up from below the surface: Gordon's reflectance of deep
    // water, r = (0.0949 + 0.0794 u) u with u = bb / (a + bb), per band. It is what the
    // particles scatter back (`scatter_color` is backscattering per meter of scattering)
    // against what the water absorbs: blue for pure water, turquoise for rock flour, green
    // for algae, brown for silt and tannins.
    let bb = look.scattering * look.scatter_color + vec3<f32>(extra_bb);
    let u = bb / max(look.absorb + bb, vec3<f32>(1e-5));
    let r = (0.0949 + 0.0794 * u) * u;
    return r * e * PI * SCATTER_GAIN;
}

// Where the mirror's picture shows camera-relative point `p`: uv and view depth.
fn mirror_uv(p: vec3<f32>) -> vec3<f32> {
    let c = water.g.mirror_vp * vec4<f32>(p, 1.0);
    let w = max(c.w, 1e-4);
    return vec3<f32>(c.x / w * 0.5 + 0.5, 0.5 - c.y / w * 0.5, c.w);
}

// The lake mirror (crate::mirror, engine_render::PlanarReflection): the scene rendered from the
// eye mirrored in the lake's plane, so every point of the plane shows what a flat mirror there
// reflects, the crag above the screen's top edge and boats' undersides included. Looks up what
// lies along the reflected ray `r` from surface point `rel`, blurred by the GGX lobe of
// perceptual roughness `rough`. Returns (pre-exposed color, weight): 0 off the picture, or where
// the picture holds something under the plane (a post's foot, a swimmer's legs), which the
// mirrored view can't clip without an oblique near plane.
fn mirror_reflection(rel: vec3<f32>, r: vec3<f32>, rough: f32) -> vec4<f32> {
    let m = water.g.mirror;
    let eye = water.g.mirror2.xyz;
    let plane = water.g.mirror2.w;
    let size = vec2<f32>(textureDimensions(mirror_depth));
    // The flat mirror's ray through this point (the waves are centimeters on a calm lake), and
    // how far beyond the plane it meets something, from the picture's depth there (the sky: far).
    let p = vec3<f32>(rel.x, plane, rel.z);
    let s0 = mirror_uv(p);
    if (any(s0.xy < vec2<f32>(0.0)) || any(s0.xy > vec2<f32>(1.0))) { return vec4<f32>(0.0); }
    let d0 = textureLoad(mirror_depth, vec2<i32>(min(s0.xy * size, size - 1.0)), 0);
    var hit = 4000.0;
    if (d0 > 0.0) {
        hit = clamp((m.y / d0 - s0.z) / s0.z * length(p - eye), 0.0, 4000.0);
    }
    // Something under the plane (a post's foot, a hull) stands in the flat ray's way.
    let flat_ok = d0 <= 0.0 || m.y / d0 > s0.z - 0.05;
    // The waves tilt the ray: look up what lies that far along the tilted one, where the
    // mirrored eye sees it (parallax-correct for small tilts, unlike a fixed uv offset).
    let q = p + r * hit;
    var s = mirror_uv(q);
    if (s.z <= 1e-3) { return vec4<f32>(0.0); }
    // Tilted past the picture's margin: its edge holds about what lies there (mostly sky),
    // trusted less the farther out.
    let edge = min(min(s.x, s.y), min(1.0 - s.x, 1.0 - s.y));
    s = vec3<f32>(clamp(s.xy, vec2<f32>(0.0), vec2<f32>(1.0)), s.z);
    // What the picture holds there must lie beyond the plane: its ray meets the plane at the
    // fraction f of the way from the mirrored eye to q.
    // If the tilted ray's is (the shore's slope under the water, seen along a grazing ray),
    // the flat mirror's ray stands in for it.
    let texel = vec2<i32>(min(s.xy * size, size - 1.0));
    let d = textureLoad(mirror_depth, texel, 0);
    let f = saturate((plane - eye.y) / max(q.y - eye.y, 1e-4));
    if (d > 0.0 && m.y / d < s.z * f - 0.05) {
        if (!flat_ok) { return vec4<f32>(0.0); }
        s = vec3<f32>(s0.xy, s.z);
    }
    // Blur: the lobe's width where the ray ends, as the picture sees it, picks the mip.
    let a = rough * rough;
    let side = normalize(cross(r, vec3<f32>(0.0, 1.0, 0.0)) + vec3<f32>(1e-4, 0.0, 0.0));
    let s2 = mirror_uv(q + side * max(hit, 0.05) * a);
    let blur = length((s2.xy - s.xy) * size);
    let lod = clamp(log2(max(blur, 1.0)), 0.0, m.z - 1.0);
    let color = textureSampleLevel(mirror_tex, linear_clamp, s.xy, lod).rgb * m.x;
    return vec4<f32>(color, 1.0 - smoothstep(0.0, 0.25, -edge));
}

// Screen-space reflection: march the reflected ray against the scene depth copy.
// Returns (pre-exposed color, confidence).
fn trace_reflection(rel: vec3<f32>, r: vec3<f32>, size: vec2<f32>, roughness: f32) -> vec4<f32> {
    if (roughness > 0.5) { return vec4<f32>(0.0); }
    let dist = length(rel);
    // The first thing the ray went behind, standing up out of the water, where it met nothing
    // the screen shows (`SSR_BEHIND_M`): its colour and weight.
    var behind = vec4<f32>(0.0);
    var t_prev = 0.0;
    var t = 0.3 + dist * 0.01;
    for (var i = 0; i < 28; i++) {
        let c = frame.view_proj * vec4<f32>(rel + r * t, 1.0);
        if (c.w <= 0.01) { break; }
        let ndc = c.xyz / c.w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) { break; }
        if (textureLoad(scene_depth, vec2<i32>(uv * size), 0) > ndc.z) {
            // The ray went behind the scene between the last two steps: bisect for where it
            // meets it, so the hit doesn't jump from step to step (banding).
            var lo = t_prev;
            var hi = t;
            for (var k = 0; k < 6; k++) {
                let mid = 0.5 * (lo + hi);
                let cm = frame.view_proj * vec4<f32>(rel + r * mid, 1.0);
                let nm = cm.xyz / cm.w;
                let um = vec2<f32>(nm.x * 0.5 + 0.5, 0.5 - nm.y * 0.5);
                if (textureLoad(scene_depth, vec2<i32>(clamp(um, vec2<f32>(0.0), vec2<f32>(0.999)) * size), 0) > nm.z) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            let ch = frame.view_proj * vec4<f32>(rel + r * hi, 1.0);
            let nh = ch.xyz / ch.w;
            let uh = clamp(vec2<f32>(nh.x * 0.5 + 0.5, 0.5 - nh.y * 0.5), vec2<f32>(0.0), vec2<f32>(0.999));
            let z_scene = linear_depth(textureLoad(scene_depth, vec2<i32>(uh * size), 0));
            if (ch.w - z_scene < 0.15 + hi * 0.06) {
                let edge = min(min(uh.x, uh.y), min(1.0 - uh.x, 1.0 - uh.y));
                let fade = smoothstep(0.0, 0.08, edge) * (1.0 - roughness * 2.0);
                return vec4<f32>(textureSampleLevel(scene_color, linear_clamp, uh, 0.0).rgb, fade);
            }
            // Passed behind something: keep going, it may come out the other side.
            // (What it went behind stands for what it would meet there, if nothing else
            // answers: see `SSR_BEHIND_M`.)
            // (Only what stands beyond the water point: a post between it and the eye hides
            // the ray too, but the water there mirrors what is behind the post.)
            if (behind.a <= 0.0 && ch.w - z_scene < SSR_BEHIND_M && z_scene > view_depth(rel)) {
                let d = textureLoad(scene_depth, vec2<i32>(uh * size), 0);
                let up = frame.inv_view_proj * vec4<f32>(uh.x * 2.0 - 1.0, 1.0 - uh.y * 2.0, d, 1.0);
                if (up.y / up.w - rel.y > SSR_BEHIND_ABOVE_M) {
                    let edge = min(min(uh.x, uh.y), min(1.0 - uh.x, 1.0 - uh.y));
                    let fade = smoothstep(0.0, 0.08, edge) * (1.0 - roughness * 2.0);
                    behind = vec4<f32>(textureSampleLevel(scene_color, linear_clamp, uh, 0.0).rgb * SSR_BEHIND_SHADE, fade * SSR_BEHIND_WEIGHT);
                }
            }
        }
        t_prev = t;
        t *= 1.32;
    }
    return behind;
}

// From above, what still water mirrors is hidden: the reflected ray meets a tree's trunk and
// the underside of its crown, a house's wall under its eaves, all behind what the eye sees of
// them from up there (the crown's sunlit top, the roof), and the march found nothing and gave
// the sky: a swamp seen from the air mirrored no trees at all, only pale sky right up to their
// feet, a flat sheet with the stands pasted on it. Where the ray goes behind something that
// stands up out of the water, less than this far (m) behind what the screen shows there, and
// meets nothing the screen shows after, that thing stands in for what it hides, darkened as
// its shaded side is (`SSR_BEHIND_SHADE`), at this share of a hit's weight.
const SSR_BEHIND_M: f32 = 14.0;
const SSR_BEHIND_ABOVE_M: f32 = 0.4;
const SSR_BEHIND_SHADE: f32 = 0.5;
const SSR_BEHIND_WEIGHT: f32 = 0.85;

// Refraction: the view ray, bent down at the surface (`bent`, Snell), marched through the water
// against the scene depth copy to what it meets. Under the water a point of the ray lies below
// the surface point on the screen, where the copy holds the bed (or a stone, a hull, a leg)
// seen through nearer water: a grazing look meets the bed just under where it enters, so what
// stands in the water is drawn short under its waterline, as it is seen, where a straight
// line of sight drew a rock's sunk side as a tall column under it.
// Steps grow from `t0` (m); returns (uv of what it meets, the path's length m), length < 0
// where it meets nothing the screen holds: -1 where it went behind something on the screen
// (what it meets is hidden), -2 where it left the screen in the open (the uv is then where
// it was, off the screen, at the nearest look to the screen's edge).
fn trace_refraction(rel: vec3<f32>, bent: vec3<f32>, t0: f32, size: vec2<f32>) -> vec3<f32> {
    let row = 1.0 / (max(-rel.y, 0.3) * size.y);
    var t_prev = 0.0;
    var t = t0;
    var pulled = 0;
    var hidden = false;
    var left = vec2<f32>(0.0);
    for (var i = 0; i < 10; i++) {
        let c = frame.view_proj * vec4<f32>(rel + bent * t, 1.0);
        let ndc = c.xyz / max(c.w, 0.01);
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if (c.w <= 0.01 || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
            // Off the screen: it may meet the bed before it leaves, between the last step
            // and this one, so the step is halved (three times at most).
            left = select(vec2<f32>(0.0), uv, c.w > 0.01);
            if (pulled >= 3) { break; }
            pulled++;
            t = 0.5 * (t_prev + t);
            continue;
        }
        if (textureLoad(scene_depth, vec2<i32>(min(uv, vec2<f32>(0.999)) * size), 0) > ndc.z) {
            var lo = t_prev;
            var hi = t;
            for (var k = 0; k < 5; k++) {
                let mid = 0.5 * (lo + hi);
                let cm = frame.view_proj * vec4<f32>(rel + bent * mid, 1.0);
                let nm = cm.xyz / cm.w;
                let um = vec2<f32>(nm.x * 0.5 + 0.5, 0.5 - nm.y * 0.5);
                if (textureLoad(scene_depth, vec2<i32>(clamp(um, vec2<f32>(0.0), vec2<f32>(0.999)) * size), 0) > nm.z) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            let ch = frame.view_proj * vec4<f32>(rel + bent * hi, 1.0);
            let nh = ch.xyz / ch.w;
            let uh = clamp(vec2<f32>(nh.x * 0.5 + 0.5, 0.5 - nh.y * 0.5), vec2<f32>(0.0), vec2<f32>(0.999));
            let z_scene = linear_depth(textureLoad(scene_depth, vec2<i32>(uh * size), 0));
            // (A bed seen edge-on steps by `row` of view depth from one pixel row to the next.)
            if (ch.w - z_scene < 0.05 + hi * 0.1 + 1.5 * row * ch.w * ch.w) {
                return vec3<f32>(uh, hi);
            }
            // Behind something nearer than the water (a post, a hull above it): keep going.
            hidden = true;
        }
        t_prev = t;
        t *= REFRACT_STEP;
    }
    if (pulled > 0 && !hidden) { return vec3<f32>(left, -2.0); }
    return vec3<f32>(0.0, 0.0, -1.0);
}

// How bright a bed under water in a rock's shadow is, of the same bed in the sun (the sky
// lights it there: bluer).
const BED_SHADE: vec3<f32> = vec3<f32>(0.14, 0.32, 0.5);

// A stand-in for a bed the screen doesn't show (`trace_refraction` found it hidden): of the
// places either side of `q_uv`, in its row of the screen (six each side, twice as far each
// time, out to a third of the screen), that show ground under the water not much deeper than
// here (`over`, m) and about as far off, the brightest (the nearer ones often lie in the shadow
// of what hides the bed, or are its sunk side). Where all of those are in shadow or there are
// none, the brightest of them that is under water at all (the shallower bed up the beach).
// Returns that place's uv and its depth under the surface point `rel`, depth < 0 where there
// is none.
fn borrow_bed(q_uv: vec2<f32>, rel: vec3<f32>, z_frag: f32, over: f32, size: vec2<f32>) -> vec3<f32> {
    var best = vec3<f32>(0.0, 0.0, -1.0);
    var best_lum = -1.0;
    var loose = vec3<f32>(0.0, 0.0, -1.0);
    var loose_lum = -1.0;
    for (var side = 0; side < 2; side++) {
        var reach = 0.005;
        for (var i = 0; i < 6; i++) {
            reach *= 2.0;
            let u = vec2<f32>(q_uv.x + select(-reach, reach, side == 0), q_uv.y);
            if (u.x <= 0.0 || u.x >= 1.0) { break; }
            let d = textureLoad(scene_depth, vec2<i32>(u * size), 0);
            if (d <= 1e-7) { continue; }
            let p4 = frame.inv_view_proj * vec4<f32>(u.x * 2.0 - 1.0, 1.0 - u.y * 2.0, d, 1.0);
            let below = rel.y - p4.y / p4.w;
            let z = linear_depth(d);
            if (z <= 0.5 * z_frag || z >= 2.0 * z_frag || below <= 0.03 || below >= 2.0 * over + 0.6) { continue; }
            let c = textureSampleLevel(scene_color, linear_clamp, u, 0.0).rgb;
            let lum = dot(c, vec3<f32>(0.3, 0.6, 0.1));
            if (below > 0.4 * over && below < 2.0 * over + 0.1) {
                if (lum > best_lum) {
                    best_lum = lum;
                    best = vec3<f32>(u, below);
                }
            } else if (lum > loose_lum) {
                loose_lum = lum;
                loose = vec3<f32>(u, below);
            }
        }
    }
    if (best_lum >= 0.5 * loose_lum) { return best; }
    return loose;
}

// Foam on running water (0..1 pattern at `wp`): streaks drawn out along the current `vel`
// and carried downstream (two copies over 4 s, cross-faded). Streaks run along the two nearest
// of eight fixed headings, blended by the current's own, so where the current turns the pattern
// bends with it instead of winding up.
// Froth's structure, 0..1: aged foam gathers along the walls between the cells of the water
// it floats on and opens in their middles, a web of lines round clear patches (the lace seen
// on any wake or swash from above). High along the walls of two warped cell sizes, about
// 0.55 m and 0.2 m, so the web tears into finer threads as it thins; far off, where a pixel
// spans the cells, their mean.
fn foam_cells(wp: vec2<f32>, rel: vec3<f32>) -> f32 {
    let warp = vec2<f32>(value_noise2(wp * 0.9), value_noise2(wp * 0.9 + vec2<f32>(5.2, 1.3))) - 0.5;
    let q = wp + warp * 0.7;
    let big = stone_cell(q / 0.55 + vec2<f32>(13.1, 7.7));
    let small = stone_cell(q / 0.2 + vec2<f32>(3.9, 21.4));
    let web_big = 1.0 - smoothstep(0.0, 0.22, big.d2 - big.d1);
    let web_small = 1.0 - smoothstep(0.0, 0.3, small.d2 - small.d1);
    let v = 0.2 + 0.55 * web_big + 0.25 * web_small;
    let pixel = pixel_footprint(rel);
    let near = mix(v, 0.2 + 0.55 * web_big + 0.25 * 0.45, smoothstep(0.08, 0.2, pixel));
    return mix(near, 0.5, smoothstep(0.2, 0.5, pixel));
}

fn streak_foam(wp: vec2<f32>, vel: vec2<f32>, period: f32) -> f32 {
    let t = time_s() / period;
    let ph0 = fract(t);
    let ph1 = fract(t + 0.5);
    let fade = abs(ph0 - 0.5) * 2.0;
    let s = atan2(vel.y, vel.x) / (PI * 0.25);
    let k0 = floor(s);
    // Each copy is carried from half a period behind where it lies to half a period ahead,
    // and shows most as it passes through (Uncharted's flow: it is least pulled about when
    // it counts most); each time round it starts from somewhere new.
    let p0 = wp - vel * period * (ph0 - 0.5) + floor(t) * vec2<f32>(0.37, 0.61);
    let p1 = wp - vel * period * (ph1 - 0.5) + floor(t + 0.5) * vec2<f32>(0.53, 0.29);
    var sum = 0.0;
    for (var k = 0; k < 2; k++) {
        let a = (k0 + f32(k)) * PI * 0.25;
        let d = vec2<f32>(cos(a), sin(a));
        let side = vec2<f32>(-d.y, d.x);
        // Three times longer along the current than across it.
        let q0 = vec2<f32>(dot(p0, d) * 0.33, dot(p0, side)) * 2.3;
        let q1 = vec2<f32>(dot(p1, d) * 0.33, dot(p1, side)) * 2.3 + vec2<f32>(5.2, 1.3);
        let w = select(1.0 - (s - k0), s - k0, k == 1);
        sum += w * mix(fbm2(q0, 4), fbm2(q1, 4), fade);
    }
    // Blending two headings evens the pattern out: restore its contrast about the mean.
    let f = s - k0;
    return 0.47 + (sum - 0.47) * inverseSqrt(f * f + (1.0 - f) * (1.0 - f));
}

// Froth's relief: a film of lace stands this high off the water (m), packed froth this much
// higher in its mounds, more again where two waves drive it together, and its bubbles fizz
// by this much; no slope of it tilts the light more than `FROTH_STEEPEST`.
// How far from a pixel the white of a breaking front is read (m, x/z; see `fs_body`): lobes
// half a meter wide that swell and sink where they are (two noises sliding across each
// other), with a finer raggedness on them.
const TOE_LOBE_M: f32 = 0.32;
const TOE_JAG_M: f32 = 0.07;
fn toe_reach(wp: vec2<f32>) -> vec2<f32> {
    let t = time_s();
    let q = wp * 2.1;
    let lobe = vec2<f32>(
        value_noise2(q + vec2<f32>(t * 0.55, 0.0)) + value_noise2(q.yx * 1.13 + vec2<f32>(17.3, -t * 0.6)),
        value_noise2(q + vec2<f32>(41.7, t * 0.5)) + value_noise2(q.yx * 1.13 + vec2<f32>(-t * 0.65, 63.1))) - 1.0;
    let j = wp * 8.3;
    let jag = vec2<f32>(value_noise2(j + vec2<f32>(t * 1.7, 5.1)), value_noise2(j + vec2<f32>(23.9, -t * 1.7))) - 0.5;
    return lobe * TOE_LOBE_M + jag * TOE_JAG_M;
}

// Froth being made this moment heaves like something boiling: clumps of bubbles the size of
// a fist, round on top with creases between them, and the grain of the bubbles on them, that
// swell and sink in a fraction of a second without going anywhere. Their heights, 0..1.
fn boil(wp: vec2<f32>) -> vec2<f32> {
    let t = time_s();
    let a = value_noise2(wp * 8.5 + vec2<f32>(t * 1.1, t * 0.4)) + value_noise2(wp.yx * 9.6 + vec2<f32>(9.7 - t * 1.0, 3.3));
    let b = value_noise2(wp * 26.0 + vec2<f32>(-t * 2.1, 2.7)) + value_noise2(wp.yx * 29.0 + vec2<f32>(6.1, t * 1.9));
    return vec2<f32>(abs(a - 1.0), abs(b - 1.0)) * 1.6;
}
// The bank of froth along a front (`roller`): at most `ROLL_FRONT_M` high, at least
// `ROLL_LEAST_M` (an uprush sheet's lip), `ROLL_OF_DEPTH` of the water's depth between; from
// `ROLL_FACE_M` to `ROLL_LONG_M` behind the toe; on water running at `ROLL_FROM_MS` or
// faster. `ROLL_STANDS` of that the mesh itself is lifted by (the rest is lit relief only).
// And how high the clumps and the grain stand on it and on the bore's racing back, m.
const ROLL_FRONT_M: f32 = 0.13;
const ROLL_LEAST_M: f32 = 0.03;
const ROLL_OF_DEPTH: f32 = 0.5;
const ROLL_LONG_M: f32 = 0.45;
const ROLL_FACE_M: f32 = 0.09;
const ROLL_FROM_MS: f32 = 0.45;
const ROLL_STANDS: f32 = 0.8;
const ROLL_LUMP_M: f32 = 0.025;
const ROLL_GRAIN_M: f32 = 0.006;

// White water behind a bore, where the air it drove under is still rising: how much foam that
// brings up just behind the front (`TRAIL_FOAM`, gone first) and as lace after (`TRAIL_LACE`);
// from how much air in the cells (0..1) to how much; and how deep the water has to be (m): a
// sheet a hand deep has no air to give.
const TRAIL_FOAM: f32 = 0.45;
const TRAIL_LACE: f32 = 0.2;
const TRAIL_FROM: f32 = 0.15;
const TRAIL_FULL: f32 = 0.55;
const TRAIL_FROM_M: f32 = 0.12;
const TRAIL_FULL_M: f32 = 0.3;
// Its rafts: how many to a meter, what share of the foam is left between them, and from how
// much air the white is whole (just behind the front).
const TRAIL_RAFT: f32 = 0.7;
const TRAIL_BETWEEN: f32 = 0.3;
const TRAIL_WHOLE: f32 = 0.9;
// A tall bore's front tumbles: the water at its top runs faster than the front itself and
// falls down its face, so the face stands steep and bulges forward in lobes, here past
// upright, there held back (the solver's cells know it as a ramp ruled straight). Each point
// of the mesh is pushed the way the water runs by `TUMBLE_PUSH` of how far it stands over the
// foot of the front (the lowest water within `TUMBLE_REACH_M` ahead), more and less from lobe
// to lobe, at most `TUMBLE_MOST_M` (the push swells in from nothing at the foot and is nearly
// whole by mid-face: `TUMBLE_BELLY` under 1 brings the belly lower); and lifted by
// `TUMBLE_HEAD` of that at the crest, give or take `TUMBLE_LIFT`, so the front has a roll's
// head and its crest is not a ruled line.
// Fronts under `TUMBLE_TALL_FROM_M` high from foot to crest stand as their bank alone (all
// of this comes in up to `TUMBLE_TALL_FULL_M`); water that neither runs at
// `TUMBLE_FROM_MS` nor slopes by `TUMBLE_FROM_SLOPE` (over twice `TUMBLE_LOOK_M`) has no
// front; and a front tumbles only where it has broken (`swash_white` there or the foam
// behind it from `TUMBLE_FROM_WHITE`, wholly at `TUMBLE_FULL_WHITE`). Its froth is whole
// from the foot to a little behind the crest (where fewer than `TUMBLE_BACK_FROM` of the
// looks ahead still find the foot it has thinned out). (x and z push, lift, height over the
// foot where the froth is whole.)
const TUMBLE_FROM_M: f32 = 0.1;
// The froth of a tumbling front is drawn while the mesh's points are no further apart than
// this (m), fading out from the first to the second.
const TUMBLE_SEEN_FROM_M: f32 = 0.35;
const TUMBLE_SEEN_TO_M: f32 = 0.7;
const TUMBLE_REACH_M: f32 = 1.2;
const TUMBLE_PUSH: f32 = 0.85;
const TUMBLE_MOST_M: f32 = 0.6;
const TUMBLE_LIFT: f32 = 0.3;
const TUMBLE_HEAD: f32 = 0.35;
const TUMBLE_BELLY: f32 = 0.75;
const TUMBLE_FROM_MS: f32 = 0.5;
const TUMBLE_FROM_SLOPE: f32 = 0.2;
const TUMBLE_LOOK_M: f32 = 0.25;
const TUMBLE_FROM_WHITE: f32 = 0.25;
const TUMBLE_FULL_WHITE: f32 = 0.6;
const TUMBLE_BACK_FROM: f32 = 0.6;
const TUMBLE_TALL_FROM_M: f32 = 0.25;
const TUMBLE_TALL_FULL_M: f32 = 0.38;
// A front this far over its foot is all tumbling froth, and this far over it is lit as the
// pushed mesh faces; and how much of its height over the foot its froth's pattern is laid
// out ahead by (`froth_shift`: none at the foot, so the froth on the water ahead of it and
// everywhere else in the swash lies where it did).
const TUMBLE_FULL_M: f32 = 0.1;
const TUMBLE_FACES_M: f32 = 0.3;
// Its froth's lumps: how high, m, and how many times wider than `boil`'s clumps (as 1 over it).
const TUMBLE_LUMP_M: f32 = 0.07;
const TUMBLE_LUMP_WIDE: f32 = 0.5;
const FACE_UNFOLD: f32 = 1.0;
fn tumble_at(rest: vec2<f32>, wp: vec2<f32>, sw: Swash) -> vec4<f32> {
    if (sw.w <= 0.0 || sw.depth < TUMBLE_FROM_M) { return vec4<f32>(0.0); }
    // The way the front faces: down the water's slope taken over half a meter, and where
    // it lies level (behind the crest) the way the water runs. (Not the flow alone: on the
    // face itself the water is only gathering speed, and at its foot it stands still. A
    // push that went by the flow left the face where it was and moved the water behind
    // it: a saw's edge along the crest, 2026-12-07.)
    let e = TUMBLE_LOOK_M;
    let xp = swash_at(rest + vec2<f32>(e, 0.0));
    let xm = swash_at(rest - vec2<f32>(e, 0.0));
    let zp = swash_at(rest + vec2<f32>(0.0, e));
    let zm = swash_at(rest - vec2<f32>(0.0, e));
    var heading = swash_flow(rest).xy / TUMBLE_FROM_MS;
    // (Its height is taken over the same half meter: the cells hold a front's whole face in
    // two or three of them, and a push that went by the height at the point itself leapt
    // out between one point of the mesh and the next, a row of teeth along the waterline.)
    var level = sw.level;
    if (xp.w * xm.w * zp.w * zm.w > 0.0) {
        heading -= vec2<f32>(xp.level - xm.level, zp.level - zm.level) / (2.0 * e * TUMBLE_FROM_SLOPE);
        level = (2.0 * sw.level + xp.level + xm.level + zp.level + zm.level) / 6.0;
    }
    let sure = length(heading);
    if (sure < 0.5) { return vec4<f32>(0.0); }
    let dir = heading / sure;
    var low = sw.level;
    var drop = 0.0;
    for (var i = 1; i <= 4; i++) {
        let t = swash_at(rest + dir * (TUMBLE_REACH_M * (0.16 + 0.021 * f32(i)) * f32(i)));
        if (t.w > 0.0) {
            low = min(low, t.level);
            drop += max(sw.level - t.level, 0.0);
        }
    }
    let over = max(level - low - TUMBLE_FROM_M, 0.0) * smoothstep(0.5, 1.0, sure);
    if (over <= 0.0) { return vec4<f32>(0.0); }
    // The front's whole height, from its crest (the highest water within reach behind): the
    // push grows fastest a third of the way up the face, so the face bellies out like a
    // roll, not a ramp, and starts from nothing at the foot (a push that leapt out at the
    // foot left the roll standing on a ragged undercut, like a shelf of ice).
    var high = sw.level;
    var behind = vec2<f32>(0.0);
    for (var i = 1; i <= 3; i++) {
        let t = swash_at(rest - dir * (0.2 + 0.1 * f32(i)) * f32(i));
        if (t.w > 0.0) {
            high = max(high, t.level);
            behind += vec2<f32>(t.foam, 1.0);
        }
    }
    // Only a front that has broken tumbles: white here, or white behind it (a wave still
    // running in green behind a line of foam at its toe keeps its face: a boat's wake on
    // the tarn's beach came out a white slab two meters wide).
    let white = max(sw.foam * 1.2 + froth_at(rest).y * 1.3, 1.2 * behind.x / max(behind.y, 1.0));
    let whole = max(high - low - TUMBLE_FROM_M, over);
    // And only a tall one: a bore a hand or two high keeps its bank of froth with its
    // lumps and the torn rafts behind it (`roller_at`); tumbling, it was a smooth white
    // bank at one's feet, like snow.
    let broken = smoothstep(TUMBLE_FROM_WHITE, TUMBLE_FULL_WHITE, white)
        * smoothstep(TUMBLE_TALL_FROM_M, TUMBLE_TALL_FULL_M, whole + TUMBLE_FROM_M);
    if (broken <= 0.0) { return vec4<f32>(0.0); }
    let share = pow(over / whole, TUMBLE_BELLY);
    let up = share * share * (3.0 - 2.0 * share);
    // How near the front this is: 1 on its face and at its crest, falling away over the
    // reach behind it (the share of the looks ahead that find the foot).
    let front = saturate(drop / (4.0 * max(sw.level - low, 1e-3)) * 1.6);
    // Lobes a meter wide that swell and sink over seconds, and lumps a forearm wide on them
    // that heave in a fraction of one.
    let t = time_s();
    let lobe = value_noise2(wp * 0.9 + vec2<f32>(t * 0.35, 3.1)) + value_noise2(wp.yx * 1.3 + vec2<f32>(11.7, -t * 0.3)) - 1.0;
    let lump = value_noise2(wp * 1.9 + vec2<f32>(-t * 0.7, t * 0.4)) + value_noise2(wp.yx * 2.3 + vec2<f32>(5.3 + t * 0.6, 1.9)) - 1.0;
    let far = min(TUMBLE_PUSH * max(1.0 + 0.9 * lobe + 0.4 * lump, 0.15) * whole * up * front, TUMBLE_MOST_M) * broken;
    // The crest stands over the water behind it (a roll's head), higher and lower from
    // lobe to lobe.
    let lift = (TUMBLE_HEAD * front + TUMBLE_LIFT * (0.6 * lobe + 0.4 * lump)) * over * front * broken;
    // The froth is whole on the face and the crest; behind the crest it thins out within
    // half a meter to the torn rafts a bore leaves (white all the way back, a bore seen
    // from across the cove was a slab of plaster).
    let whole_froth = smoothstep(TUMBLE_BACK_FROM, 1.0, front);
    return vec4<f32>(dir.x * far, lift, dir.y * far, over * front * whole_froth * broken);
}

// A tall wave stands up, curls over, throws its lip and lands: a plunging breaker. The
// solver's cells know the wave before it breaks as a long low ramp and after as a bore (the
// shallow-water equations have no way to hold a wave short and steep, let alone one that
// hangs over), so where `front_find` has a front the mesh is laid along the wave's own
// cross-section instead (as Horizon Forbidden West's shore waves are: Malan, SIGGRAPH 2022),
// each point by how far behind the front's foot it lies and by how long that stretch of the
// crest has been breaking (the front's clock, `swash_e.w`):
// - the face, from the foot up to the crest: standing steeper from `CURL_FROM_SLOPE`, then
//   hollowing into the back wall of a tube as the crest goes over forward (`CURL_OVER_S`);
// - the lip, a sheet thrown from the crest that falls as thrown water falls (each part of it
//   left the crest at `CURL_THROW_V` of sqrt(g H) and has dropped since), so that it lands
//   about 0.8 H ahead of the crest after about sqrt(2 H / g): a third to a half of a second
//   for a wave waist to head high (Feddersen et al. 2023: 0.9 H; Erinin et al. 2023: 0.6 to
//   0.8 crest heights);
// - its upper side, back from its edge over the crest, and the wave's back down to where
//   the cells' own water is taken up again.
// The mesh runs round all of that in one go, so it has to be fine: it stretches to two or
// three times its length (`holds`; coarser, the wave only stands). Where the lip lands the
// water under it is thrown up ahead of it and the tube falls in (`splash`), and what runs
// on is a roll of white water with a sloping, lobed front and billows on it, the size of
// the bore the cells have by then. `push`: x, lift, z, m; `glass`: how much of it is still clear water; `lip`: how
// white it is; `thin`: how much of the sun comes through; `wall`: how much the front is
// drawn here (`tumble_at`'s roll is for fronts too low to be found); `face`: the way its surface faces (zero where the curl does not
// shape it).
struct Curl {
    push: vec3<f32>,
    glass: f32,
    lip: f32,
    thin: f32,
    wall: f32,
    face: vec3<f32>,
    // The white water it has become (`white`).
    roll: vec4<f32>,
};
const CURL_FROM_SLOPE: f32 = 0.05;
const CURL_FULL_SLOPE: f32 = 0.14;
const CURL_MOST_M: f32 = 3.0;
const CURL_TOE_M: f32 = 0.4;
// What the cells say of a front is evened out along its crest over twice this far each way, m.
const CURL_EVEN_M: f32 = 0.15;
// A breaker stands this much taller than the bore it becomes (a bore is 0.5 to 0.8 of the
// breaker's height: Ting & Kirby 1994).
const CURL_PEAK: f32 = 1.35;
// The mesh is taken up again this many wave heights behind the foot (and no nearer than the
// second, m, behind the cells' crest).
const CURL_BACK: f32 = 2.6;
const CURL_BACK_M: f32 = 1.4;
// The crest goes over within this many sqrt(H / g), and the lip leaves it from this share
// of that on, at this many sqrt(g H). All of it runs `CURL_SLOW` times slower than a wave of
// the height the cells have would (a wave twice as tall takes 1.4 times as long, and reads
// as one: what breaks here is waist high).
const CURL_SLOW: f32 = 1.3;
const CURL_OVER_S: f32 = 0.8;
const CURL_THROW_FROM: f32 = 0.55;
const CURL_THROW_V: f32 = 0.62;
// The lip's thickness where it leaves the crest and at its edge, wave heights.
const CURL_LIP_THICK: f32 = 0.17;
const CURL_TIP_THICK: f32 = 0.045;
// Where the lip lands the water under it is thrown up and on, ahead of the falling lip (the
// splash-up: it rises about as high as the crest was, Bonmarin 1989). In sqrt(H / g): it is
// at its highest `CURL_UP_S` after the landing, `CURL_UP` wave heights tall, its foot
// `CURL_AHEAD` wave heights past the landing; by `CURL_DOWN_S` it has come down to the roll
// a bore drives before it, `CURL_ROLL` times as tall as the cells have the bore, its top
// `CURL_ROLL_BACK` of its height behind its foot. The old crest behind it has sunk to the
// cells' level by `CURL_CREST_S`. All of it is white within `CURL_BURSTS_S`, and its
// surface `CURL_ROLL_LUMPS` of its height uneven (from the lowest dimple to the highest
// billow).
const CURL_UP_S: f32 = 0.55;
const CURL_DOWN_S: f32 = 1.6;
const CURL_UP: f32 = 0.95;
const CURL_AHEAD: f32 = 0.55;
const CURL_ROLL: f32 = 1.2;
const CURL_ROLL_BACK: f32 = 1.7;
const CURL_ROLL_ROWS: f32 = 0.72;
const CURL_CREST_S: f32 = 0.9;
const CURL_BURSTS_S: f32 = 0.3;
const CURL_ROLL_LUMPS: f32 = 0.36;
// All of that is for a wave at least `CURL_BIG_M` tall. A smaller one (a boat's wake on a
// sand bank) is thrown up and rolls on lower for its height, more evenly and smoother, down
// to `CURL_SMALL_M`: drawn as the cove's breaker in small, a knee-high wake ran up the
// tarn's beach as banks of white as tall as the boat.
const CURL_SMALL_M: f32 = 0.35;
const CURL_BIG_M: f32 = 0.7;
// What is thrown up stands this much taller and lower along the crest (of its height, each
// way), in jets.
const CURL_JETS: f32 = 0.6;
// And a stretch of the roll thrown up again stands this much taller.
const CURL_PULSE: f32 = 0.35;
// How far the froth has thinned at the roll's very foot (0 whole, 1 gone).
const CURL_FOOT_THIN: f32 = 0.75;
// How much more of the sun comes through a curling wave than through a sea wave's crest.
const CURL_GLOW: f32 = 4.0;
const CURL_G: f32 = 9.81;

// A breaker's cross-section at one moment, in its own plane (x toward the shore from its
// foot, y up from the trough, m).
struct Breaker {
    // Where the lip leaves the crest, the way the face arrives there, and the hermite
    // weights of the face at its foot and there.
    k: vec2<f32>,
    t1: vec2<f32>,
    m0: f32,
    m1: f32,
    // The lip: the velocity it leaves with, how long ago its edge left, and how long a
    // part of it takes to land.
    v: vec2<f32>,
    a_tip: f32,
    a_land: f32,
    hh: f32,
    // Where the mesh is taken up again behind the wave.
    end: vec2<f32>,
    // The mesh's share (0..1 of the way from the foot to `end`) that reaches the lip's
    // edge; of that, the face's share; and of the rest, the back's.
    q_tip: f32,
    face_share: f32,
    back_share: f32,
};
fn breaker(hh: f32, over: f32, thrown_s: f32, end: vec2<f32>) -> Breaker {
    var b: Breaker;
    b.hh = hh;
    b.k = mix(vec2<f32>(-0.5, 1.0), vec2<f32>(-0.1, 0.93), over) * hh;
    // (From leaning back a little to level, toward the shore.)
    let turn = mix(1.8, 0.0, over);
    b.t1 = vec2<f32>(cos(turn), sin(turn));
    b.m0 = mix(0.5, 1.3, over) * hh;
    b.m1 = mix(0.7, 1.35, over) * hh;
    b.v = b.t1 * CURL_THROW_V * sqrt(CURL_G * hh);
    b.a_land = (b.v.y + sqrt(b.v.y * b.v.y + 2.0 * CURL_G * b.k.y)) / CURL_G;
    b.a_tip = clamp(thrown_s, 0.0, b.a_land);
    b.end = end;
    let l_face = hh * mix(1.15, 1.95, over);
    let l_sheet = length(b.v * b.a_tip + vec2<f32>(0.0, -0.5 * CURL_G * b.a_tip * b.a_tip)) * 1.08;
    let l_back = length(end - b.k) * 1.05;
    b.q_tip = (l_face + l_sheet) / (l_face + 2.0 * l_sheet + l_back);
    b.face_share = l_face / (l_face + l_sheet);
    b.back_share = l_back / (l_sheet + l_back);
    return b;
}
fn curl_hermite(p0: vec2<f32>, t0: vec2<f32>, p1: vec2<f32>, t1: vec2<f32>, t: f32) -> vec2<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return p0 * (2.0 * t3 - 3.0 * t2 + 1.0) + t0 * (t3 - 2.0 * t2 + t) + p1 * (3.0 * t2 - 2.0 * t3) + t1 * (t3 - t2);
}
// The point of the cross-section a point `q` of the way round it lies at (`xy`); which part
// of it that is (`z`: 0 the face, 1 the lip's underside, 2 its upper side, 3 the back); and
// how far along that part (`w`: the lip's by its fall, 1 where it lands).
fn breaker_at(b: Breaker, q: f32) -> vec4<f32> {
    if (q <= b.q_tip) {
        let u = q / b.q_tip;
        if (u <= b.face_share) {
            let t = u / b.face_share;
            return vec4<f32>(curl_hermite(vec2<f32>(0.0), vec2<f32>(-b.m0, 0.0), b.k, b.t1 * b.m1, t), 0.0, t);
        }
        let a = (u - b.face_share) / max(1.0 - b.face_share, 1e-4) * b.a_tip;
        return vec4<f32>(b.k + b.v * a + vec2<f32>(0.0, -0.5 * CURL_G * a * a), 1.0, a / b.a_land);
    }
    let u = (q - b.q_tip) / (1.0 - b.q_tip);
    let top_share = 1.0 - b.back_share;
    // The lip's root is as thick as the lip that has left it is long, up to its whole.
    let root = CURL_LIP_THICK * b.hh * saturate(b.a_tip / (0.25 * b.a_land));
    if (u < top_share) {
        let a = (1.0 - u / top_share) * b.a_tip;
        let tv = b.v + vec2<f32>(0.0, -CURL_G * a);
        let out_n = vec2<f32>(-tv.y, tv.x) / max(length(tv), 1e-4);
        // Thinner as it falls (it is drawn out), and rounded off at its edge.
        let thick = mix(root, CURL_TIP_THICK * b.hh, saturate(a / b.a_land)) * sqrt(saturate((b.a_tip - a) / (0.12 * b.a_land)));
        return vec4<f32>(b.k + b.v * a + vec2<f32>(0.0, -0.5 * CURL_G * a * a) + out_n * thick, 2.0, a / b.a_land);
    }
    let s = (u - top_share) / max(b.back_share, 1e-4);
    let start = b.k + vec2<f32>(-b.t1.y, b.t1.x) * root;
    let m = length(b.end - start);
    let leaves = normalize(vec2<f32>(-1.0, mix(-0.25, 0.3, saturate(b.t1.x))));
    return vec4<f32>(curl_hermite(start, leaves * m, b.end, vec2<f32>(-m, 0.0), s), 3.0, s);
}
// The front after its lip has landed, `a` sqrt(H / g) ago: the splash-up ahead of where it
// came down (its foot on the trough's level and its top), the dip behind that, where the
// lip went in, and what is left of the crest; `sunk` 0..1 how far the crest has given way.
struct Splash {
    foot: f32,
    top: vec2<f32>,
    dip: vec2<f32>,
    crest: vec2<f32>,
    sunk: f32,
    // 0 while it is thrown up, 1 once it is the roll.
    fall: f32,
    // The mesh's share (0..1 of the way from the foot back) that is laid over the
    // splash-up, from its foot over its top to the dip.
    rows: f32,
};
fn splash(b: Breaker, a: f32, whole: f32, big: f32, uneven: f32, scallop: f32) -> Splash {
    var s: Splash;
    let hh = b.hh;
    let land = b.k.x + b.v.x * b.a_land;
    let rise = smoothstep(0.0, CURL_UP_S, a);
    let fall = smoothstep(CURL_UP_S, CURL_DOWN_S, a);
    let tall = mix(mix(0.05 * hh, mix(0.6, 1.0, big) * CURL_UP * hh, rise), mix(0.9, CURL_ROLL, big) * whole, fall) * uneven;
    // (Its foot runs ahead as it is thrown; then the front the cells have catches it up.)
    let on = 1.0 - saturate(a / (CURL_UP_S * 1.6));
    // (The roll's front is not a straight line: it runs ahead in lobes and hangs back
    // between them, `scallop` of its height.)
    s.foot = mix(land + (0.05 + CURL_AHEAD * (1.0 - on * on) * uneven) * hh, 0.2 * whole, smoothstep(CURL_UP_S, CURL_DOWN_S * 1.5, a))
        + scallop * tall * mix(0.3, 1.0, fall);
    s.top = vec2<f32>(s.foot - mix(0.4, CURL_ROLL_BACK, fall) * tall, tall);
    s.fall = fall;
    s.sunk = smoothstep(0.0, CURL_CREST_S, a);
    // (As the lip's share was while the old crest gives way; then most of the mesh goes to
    // the roll, whose billows need it: on a third of it they stood a row and a half of
    // points each, drawn out down the roll's face as folds in a curtain.)
    s.rows = mix(b.q_tip, max(b.q_tip, CURL_ROLL_ROWS), smoothstep(0.55, 1.3, a));
    s.dip = vec2<f32>(mix(land - 0.1 * hh * rise, s.top.x - mix(0.8, 1.3, fall) * tall, smoothstep(0.0, CURL_UP_S * 1.5, a)),
                      mix(0.7, 1.0, fall) * whole * smoothstep(0.0, CURL_CREST_S * 0.8, a));
    let crest0 = b.k + vec2<f32>(0.0, CURL_LIP_THICK * hh);
    s.crest = vec2<f32>(mix(crest0.x, min(s.dip.x - 0.6 * hh, -0.8 * hh), s.sunk), mix(crest0.y, whole, s.sunk));
    return s;
}
// A point of that, laid out as the breaker's cross-section is (what was the face and the
// lip's underside is the splash-up, the lip's upper side the dip and the crest). `z`: 4 the
// splash-up's front, 5 its back, 6 from the dip to the crest, 3 the back.
fn splash_at(b: Breaker, s: Splash, q: f32) -> vec4<f32> {
    if (q <= s.rows) {
        let u = q / s.rows;
        if (u <= 0.55) {
            // (Thrown up, a front that bulges out over its own foot. The roll's is an apron
            // of froth running out ahead of it, low, then a face that steepens to half-way
            // up and rounds off into its top: with a round nose standing straight up from
            // its foot it was a bank of snow.)
            let leaves = mix(vec2<f32>(0.5, 1.0) * 1.3, vec2<f32>(-0.9, 0.06), s.fall) * s.top.y;
            let arrives = vec2<f32>(-mix(0.9, 0.8, s.fall), 0.0) * s.top.y;
            return vec4<f32>(curl_hermite(vec2<f32>(s.foot, 0.0), leaves, s.top, arrives, u / 0.55), 4.0, u / 0.55);
        }
        let t = (u - 0.55) / 0.45;
        let m = length(s.dip - s.top);
        return vec4<f32>(curl_hermite(s.top, vec2<f32>(-0.9 * m, 0.0), s.dip, vec2<f32>(-0.7 * m, 0.0), t), 5.0, t);
    }
    // (The lip's upper side and the back as they were when it landed, giving way.)
    let old = breaker_at(b, q).xy;
    let gives = smoothstep(0.0, 1.0, s.sunk * 1.5);
    let u = (q - s.rows) / (1.0 - s.rows);
    let top_share = 1.0 - b.back_share;
    if (u < top_share) {
        let t = u / top_share;
        let m = length(s.crest - s.dip);
        return vec4<f32>(mix(old, curl_hermite(s.dip, vec2<f32>(-0.7 * m, 0.0), s.crest, vec2<f32>(-m, 0.0), t), gives), 6.0, t);
    }
    let t = (u - top_share) / max(b.back_share, 1e-4);
    let m = length(b.end - s.crest);
    return vec4<f32>(mix(old, curl_hermite(s.crest, vec2<f32>(-m, 0.0), b.end, vec2<f32>(-m, 0.0), t), gives), 3.0, t);
}
// A point of the front's cross-section: the breaker's, and from the moment its lip lands
// (`a` sqrt(H / g) ago) the splash-up's and the roll's.
fn front_point(b: Breaker, s: Splash, q: f32, a: f32) -> vec4<f32> {
    if (a <= 0.0) { return breaker_at(b, q); }
    let r = splash_at(b, s, q);
    // (What was the face and the tube's roof is drawn in under the falling lip.)
    let morph = smoothstep(0.0, 0.25, a);
    if (morph < 1.0 && r.z > 3.5 && r.z < 5.5) {
        return vec4<f32>(mix(breaker_at(b, q).xy, r.xy, morph), r.zw);
    }
    return r;
}
// How much taller than its measure the white water stands at a place along the crest (m
// along it), `jets` more uneven while it is being thrown up.
fn splash_uneven(crest_way: f32, t: f32, jets: f32, big: f32) -> f32 {
    let heave = fbm2(vec2<f32>(crest_way * 0.6, t * 0.8), 2) / 0.75 - 0.5;
    let jet = value_noise2(vec2<f32>(crest_way * 1.5, t * 1.6 + 5.0)) - 0.5;
    // (White water does not run in evenly: here and there along it a stretch a stride or two
    // wide is thrown up again for a third of a second, and sinks back.)
    let pulse = smoothstep(0.6, 0.9, value_noise2(vec2<f32>(crest_way * 0.8 + 21.0, t * 1.7)));
    return 1.0 + (0.5 * heave + jets * jet + CURL_PULSE * pulse) * mix(0.3, 1.0, big);
}
// The lumps of froth on it, -0.5..0.5, at a place along the crest and round the
// cross-section (both m): round billows two hands across, packed like a cauliflower's, that
// roll forward over its top and down its front, with smaller ones on them. (None finer than
// the mesh can hold: lumps a hand wide stood as a fence of spikes; and round, not drawn
// out down the front: those were streaks.)
fn roll_lumps(crest_way: f32, round_m: f32, t: f32) -> f32 {
    let c = stone_cell(vec2<f32>(crest_way, round_m + t * 0.9) * 1.7);
    let big = 1.0 - smoothstep(0.0, 0.8, c.d1);
    // (Smooth ones: the mesh's steps are a fifth of their width, and domes that met in
    // creases stood on it as crags with ridges down them, a range of snow peaks. The
    // creases are the pixels' to draw: `billows`.)
    let small = value_noise2(vec2<f32>(crest_way + 3.0, round_m + t * 1.6) * 4.5) - 0.5;
    return big - 0.5 + 0.2 * small;
}
// How far ahead of its measure the roll's foot runs at a place along the crest, of its
// height.
fn roll_scallop(crest_way: f32, t: f32) -> f32 {
    return (value_noise2(vec2<f32>(crest_way * 0.4, t * 0.22 + 11.0)) - 0.5) * 0.9
        + (value_noise2(vec2<f32>(crest_way * 1.1 + 7.0, t * 0.4)) - 0.5) * 0.4;
}
fn curl_at(rest: vec2<f32>, wp: vec2<f32>, sw: Swash, holds: f32, far: f32, under: f32) -> Curl {
    var out = Curl(vec3<f32>(0.0), 0.0, 0.0, 0.0, 0.0, vec3<f32>(0.0), vec4<f32>(0.0));
    if (sw.w <= 0.0 || sw.depth < TUMBLE_FROM_M) { return out; }
    let uv = (rest - water.g.swash.xy) / water.g.swash.z;
    if (any(uv <= vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) { return out; }
    // (Both hold sums over the cells round each, weighted by how surely each is on a
    // front: `f.w` is the weight.)
    let f_here = textureSampleLevel(swash_f, linear_clamp, uv, 0.0);
    if (f_here.w < 0.02 || dot(f_here.xy, f_here.xy) < 1e-6) { return out; }
    // (Evened out along the crest, over a few cells each way: the cells find the front's
    // foot each for itself, a few centimeters further on here and further back there, and
    // laid out from that the wave's cross-section stood a little further on in one row of
    // the mesh than in the next: folds down the face of the white water, as in a curtain,
    // and its billows drawn out along them.)
    let beside = select(vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0), abs(f_here.x) > abs(f_here.y)) * (CURL_EVEN_M / water.g.swash.z);
    var f = f_here;
    var e_all = textureSampleLevel(swash_e, linear_clamp, uv, 0.0);
    for (var k = 1; k <= 2; k++) {
        let off = beside * f32(k);
        f += textureSampleLevel(swash_f, linear_clamp, uv + off, 0.0) + textureSampleLevel(swash_f, linear_clamp, uv - off, 0.0);
        e_all += textureSampleLevel(swash_e, linear_clamp, uv + off, 0.0) + textureSampleLevel(swash_e, linear_clamp, uv - off, 0.0);
    }
    f *= 0.2;
    if (f.w < 0.02 || dot(f.xy, f.xy) < 1e-6) { return out; }
    let e = e_all * 0.2 / f.w;
    let dir = normalize(f.xy);
    // How far behind the front's foot this point lies, m; the wave's height and its face's
    // length as the cells have them; and the trough's level.
    let d = f.z / f.w;
    let whole = max(e.y, 1e-3);
    let long = clamp(e.z, 0.1, CURL_MOST_M);
    let hh = whole * mix(1.0, CURL_PEAK, far);
    let big = smoothstep(CURL_SMALL_M, CURL_BIG_M, whole);
    let d_end = max(CURL_BACK * hh, long + CURL_BACK_M);
    if (d <= -CURL_TOE_M || d >= d_end) { return out; }
    let slope = 0.76 * whole / long;
    let stand = smoothstep(CURL_FROM_SLOPE, CURL_FULL_SLOPE, slope);
    if (stand <= 0.0) { return out; }
    // Each stretch of the crest in its own time, a little sooner here and later there.
    let t = time_s();
    let uneven = value_noise2(wp * 0.45 + vec2<f32>(t * 0.2, 7.3)) - 0.5;
    let unit_s = sqrt(hh / CURL_G) * CURL_SLOW;
    let clock = max(e.w + 0.25 * unit_s * uneven, 0.0);
    let over_s = CURL_OVER_S * unit_s;
    let over = smoothstep(0.0, over_s, clock) * holds;
    // (The lip's edge is ragged: fingers of it are a little ahead of the rest.)
    let ragged = value_noise2(wp * 2.3 + vec2<f32>(3.1, t * 0.3)) - 0.5;
    let fingers = value_noise2(wp * 7.0 + vec2<f32>(1.7, t * 0.5)) - 0.5;
    let thrown_s = max(clock - CURL_THROW_FROM * over_s, 0.0) / CURL_SLOW * (1.0 + 0.12 * ragged + 0.1 * fingers) * holds;
    let b = breaker(hh, over, thrown_s, vec2<f32>(-d_end, whole));
    // When the lip lands: from then the water under it is thrown up ahead of it, and the
    // front becomes the roll.
    let lands_s = CURL_THROW_FROM * over_s + b.a_land * CURL_SLOW;
    let since = clock - lands_s;
    // (Also where the mesh is too coarse to have thrown a lip: there the wave stands, and
    // then is the roll.)
    let landed = since / unit_s;
    let burst = smoothstep(0.0, CURL_BURSTS_S, landed);
    // Where along the crest this is, m, for what differs along it. (Not measured across the
    // way the front faces here: that way differs by a hair from one point of the mesh to
    // the next, and so far from the world's origin a hair turned the measure by a hand: the
    // lip's edge stood in saw teeth and the white water in spikes.)
    let crest_way = select(wp.x, wp.y, abs(dir.x) > abs(dir.y));
    // (Its top is higher here and lower there along the crest, and each lump of it comes
    // up, rolls forward and goes under within a second; what is thrown up as the lip lands
    // goes up in jets, some twice as high as others.)
    let jets = CURL_JETS * smoothstep(0.0, CURL_UP_S * 0.5, landed) * (1.0 - smoothstep(CURL_UP_S, CURL_DOWN_S, landed));
    let dc = 0.06;
    let uneven_here = splash_uneven(crest_way, t, jets, big);
    let uneven_next = splash_uneven(crest_way + dc, t, jets, big);
    let scallop_here = roll_scallop(crest_way, t);
    let sp = splash(b, landed, whole, big, uneven_here, scallop_here);
    let there = grid_fade(uv) * sw.w;
    let wall = saturate(f.w * 2.0) * stand * there;
    if (wall <= 0.0) { return out; }
    // The water is clear over the whole of the front, also at its ends along the crest where
    // the mesh is moved only part of the way, until the lip has landed.
    let clear = 1.0 - smoothstep(0.0, CURL_CREST_S * unit_s, since);
    let glassy = saturate(f.w * 8.0) * saturate(stand * 3.0) * grid_fade(uv) * sw.w * far * clear;
    // Just ahead of the foot nothing moves, but the water is clear there too (the first
    // step of the mesh up the wall is steep, and steep water in the swash is drawn white).
    if (d <= 0.0) {
        out.glass = glassy * smoothstep(-CURL_TOE_M, -0.4 * CURL_TOE_M, d);
        return out;
    }
    // Under a fine tile the rings lie on the trough's level, out of sight below the wave the
    // tile draws.
    if (under > 0.5) {
        out.push = vec3<f32>(0.0, (water.g.swash2.x + e.x - 0.05 - sw.level) * saturate(wall * 6.0), 0.0);
        out.wall = wall;
        return out;
    }
    let q = d / d_end;
    var at = front_point(b, sp, q, landed);
    let dq = 0.004;
    var next = front_point(b, sp, min(q + dq, 1.0), landed);
    var prev = front_point(b, sp, max(q - dq, 0.0), landed);
    // The white water is lumps of froth tumbling over it: pushed out and drawn in along its
    // own facing.
    // How the surface rises along the crest (m/m), for its facing: the cross-section alone
    // does not know of the lumps and jets beside it.
    var rises = 0.0;
    // (Round the splash-up from its foot over its top to the dip, 0..1, and on to the old
    // crest, ..2; in meters, so that the billows are as wide as they are long, by the roll's
    // own measure and not by how tall it stands here this moment: the froth is not drawn
    // out and squeezed as a stretch of it heaves.)
    let round_it = select(select(0.55 * at.w, 0.55 + 0.45 * at.w, at.z > 4.5), 1.0 + at.w, at.z > 5.5);
    let girth = 3.2 * mix(0.9, CURL_ROLL, big) * whole;
    if (burst > 0.0 && at.z > 3.5) {
        let much = CURL_ROLL_LUMPS * mix(0.4, 1.0, big) * sp.top.y * burst * select(sqrt(sin(saturate(round_it) * 3.14159)), 0.4 * sin(at.w * 3.14159), at.z > 5.5);
        let round_m = round_it * girth;
        let lumps = roll_lumps(crest_way, round_m, t);
        let way = normalize(next.xy - prev.xy + vec2<f32>(1e-6, 0.0));
        let out_n = vec2<f32>(way.y, -way.x);
        let swell = out_n * much * lumps;
        at = vec4<f32>(at.xy + swell, at.zw);
        // (The points either side of it round the cross-section, each with its own lump.)
        let dr = dq / sp.rows * girth;
        next = vec4<f32>(next.xy + out_n * much * roll_lumps(crest_way, round_m + dr, t), next.zw);
        prev = vec4<f32>(prev.xy + out_n * much * roll_lumps(crest_way, round_m - dr, t), prev.zw);
        rises = much * (roll_lumps(crest_way + dc, round_m, t) - lumps) / dc;
        if (at.z < 5.5) {
            rises += at.y * (uneven_next / uneven_here - 1.0) / dc * out_n.y
                + (roll_scallop(crest_way + dc, t) - scallop_here) / dc * sp.top.y * mix(0.3, 1.0, sp.fall) * out_n.x;
        }
    }
    // Where the cells have this point: `d` behind the foot, its own level over the trough's.
    let own = vec2<f32>(-d, sw.level - (water.g.swash2.x + e.x));
    // (The back runs out into the cells' own water.)
    let part = at.z;
    let joins = select(0.0, smoothstep(0.55, 1.0, at.w), part > 2.5 && part < 3.5);
    let p = mix(at.xy, own, joins);
    let shift = (p - own) * wall;
    out.push = vec3<f32>(dir.x * shift.x, shift.y, dir.y * shift.x);
    out.wall = wall;
    // Its facing, from the way the cross-section runs there: the air is on its right hand.
    var along = next.xy - prev.xy;
    if (dot(along, along) > 1e-10 && joins < 0.5) {
        along = normalize(along);
        let n2 = vec2<f32>(along.y, -along.x);
        out.face = normalize(vec3<f32>(dir.x * n2.x, n2.y, dir.y * n2.x) - vec3<f32>(-dir.y, 0.0, dir.x) * rises) * wall;
    }
    // White: the lip's edge from the moment it is thrown, and more of the sheet the further
    // it has fallen, in streaks along its fall.
    // (The lip's upper side stays what it was after it has landed: `part` 6, laid out from
    // where it went in up to the crest.)
    let on_lip = step(0.5, part) * step(part, 2.5) + step(5.5, part);
    let lip_w = select(at.w, 1.0 - at.w, part > 5.5);
    let streaks = fbm2(vec2<f32>(crest_way * 7.0, lip_w * 1.8 - t * 1.2), 3) / 0.875;
    let fallen = saturate(lip_w);
    let edge = smoothstep(0.8, 1.0, saturate(lip_w * b.a_land / max(b.a_tip, 1e-3)));
    let sheet_white = on_lip * max(edge, smoothstep(0.1, 0.75, fallen + 0.45 * (streaks - 0.5)));
    // The crest's own edge feathers white as it goes over.
    let crest_edge = select(0.0, smoothstep(0.9, 1.0, at.w), part < 0.5) * smoothstep(0.3, 0.8, over) * (0.4 + streaks);
    // The roll is froth from its foot over its top, thinning to rafts down its back.
    // (Its back is white for about its own height behind the crest, whatever the length of
    // mesh the back is laid out over: a low wave dragged meters of white behind it.)
    let back_m = at.w * max(d_end - hh, 0.1);
    let roll_white = select(1.0 - smoothstep(0.2 * hh, 1.3 * hh, back_m), 1.0, part > 3.5);
    // (Where on the white water this is, for the pixels: `white`. At its very foot the froth
    // is a ragged film the water shows through, not a wall's clean edge.)
    let thin = select(0.0, CURL_FOOT_THIN * (1.0 - smoothstep(0.0, 0.25, round_it)), part > 3.5 && part < 4.5);
    let round_m = select(2.0 * girth + back_m, round_it * girth, part > 3.5);
    out.roll = vec4<f32>(crest_way, round_m, wall * far * burst * roll_white, thin);
    out.lip = wall * far * mix(max(sheet_white, crest_edge * 0.7), roll_white, burst);
    out.glass = glassy * (1.0 - joins);
    out.thin = wall * far * clear * mix(mix(0.3 + 0.5 * at.w, 0.6, saturate(part - 2.0)), 1.0, on_lip);
    return out;
}

// What a front does to a point of the mesh, the curl and the tumbling roll together (the roll
// takes over as the curl goes): `xyz` push, `w` height over the foot where the froth is whole.
struct Front {
    push: vec4<f32>,
    curl: vec4<f32>,
    face: vec3<f32>,
    roll: vec4<f32>,
};
fn front_at(rest: vec2<f32>, wp: vec2<f32>, sw: Swash, holds: f32, far: f32, under: f32) -> Front {
    let c = curl_at(rest, wp, sw, holds, far, under);
    let roll = tumble_at(rest, wp, sw) * vec4<f32>(holds, holds, holds, far) * (1.0 - c.wall);
    return Front(roll + vec4<f32>(c.push, 0.0), vec4<f32>(c.glass, c.lip, c.thin, c.wall), c.face, c.roll);
}

// White water is not a bank of snow: it is froth thrown up and falling back all over, in
// billows that swell, roll forward and burst, with smaller ones on them, each a dome that
// meets the next in a dark crease (a cauliflower's surface, boiling). The largest the pixels
// draw are `BILLOW_M` across (the mesh holds the still larger ones: `roll_lumps`), each
// size 0.4 of the one before and `BILLOW_TALL` of its width high; the creases see this share
// of the sky and of the sun; and the froth reflects `WHITE_ALBEDO` of the light (thick fresh
// foam, lit so that its sunlit tops are the brightest thing in the picture and its far
// sides stand in their own blue shade: lit softly all round, it was a bank of snow).
const BILLOW_M: f32 = 0.26;
const BILLOW_TALL: f32 = 0.45;
const BILLOW_BEATS: f32 = 1.4;
const WHITE_CREASE_SKY: f32 = 0.5;
const WHITE_CREASE_SUN: f32 = 0.55;
const WHITE_ALBEDO: f32 = 0.92;
// How much of the sun's light a face of it turned edge-on to the sun still gives back (it
// comes through the froth), and how far its shade is greyed.
const WHITE_FILL: f32 = 0.6;
const WHITE_SHADE_GREY: f32 = 0.3;
// `x`: how high the billows stand at a place on it (`white.xy`), m; `y`: 0 in a crease
// between the largest of them, 1 on their tops; `zw`: how their height changes along the
// crest and round the roll, m/m (known outright: read from how the height changes across the
// screen, billows a few pixels wide came out as a weave of squares). A pixel that spans a
// billow leaves it out.
fn billows(q: vec2<f32>, pixel: f32) -> vec4<f32> {
    let t = time_s();
    var h = 0.0;
    var grad = vec2<f32>(0.0);
    var first = 0.5;
    var size = BILLOW_M;
    for (var k = 0; k < 3; k++) {
        let seen = 1.0 - smoothstep(0.15 * size, 0.35 * size, pixel);
        if (seen <= 0.0) { break; }
        let fk = f32(k);
        // Each billow swells, stands a third of a second and bursts, and another comes up
        // beside where it was: two sets of them, each fading out as the other stands, and
        // set out afresh each time it has faded.
        let beat = t * BILLOW_BEATS + 0.37 * fk;
        var dome = 0.0;
        var slope = vec2<f32>(0.0);
        for (var m = 0; m < 2; m++) {
            let turn = beat + 0.5 * f32(m);
            let share = 0.5 - 0.5 * cos(fract(turn) * 6.2832);
            // (Each size rolls forward at its own pace, a sixth of its width a frame at most:
            // faster, it flickered.)
            let c = stone_cell(vec2<f32>(q.x, q.y + t * 4.5 * size) / size + vec2<f32>(13.7, 5.1) * (fk + 3.0 * f32(m)) + vec2<f32>(7.9, 3.3) * floor(turn));
            // (A dome over each point, meeting the next in a crease.)
            let r2 = dot(c.off, c.off) / 0.56;
            if (r2 < 1.0) {
                dome += share * (1.0 - r2);
                slope -= share * 2.0 * c.off / 0.56;
            }
        }
        h += size * BILLOW_TALL * dome * seen;
        grad += BILLOW_TALL * slope * seen;
        if (k == 0) { first = mix(0.5, dome, seen); }
        size *= 0.4;
    }
    return vec4<f32>(h, first, grad);
}

// Froth's big bubbles: the cell one stands in (m; it is 0.4 to 0.9 of that wide), how steep
// its dome is, how much brighter its rim is than the froth round it, how much of the froth
// its clear dome takes away, and how bright the sun's glint in it, as a share of the sun.
const BUBBLE_M: f32 = 0.04;
const BUBBLE_TALL: f32 = 0.3;
const BUBBLE_RIM: f32 = 0.22;
const BUBBLE_CLEAR: f32 = 0.6;
const BUBBLE_GLINT: f32 = 0.6;

// Froth's grain, at the finest size the eye can tell apart from where it is (cells
// `GRAIN_PIXELS` pixels wide, never under `GRAIN_M`, in sizes that double, each fading into
// the next): froth is not a white skin but bubbles with gaps between their clusters, so some
// cells hold a dark pore and a few a bubble's glint; each comes, stands a second and goes
// (froth fizzes). `x`: how far inside a pore, `y`: inside a glint.
const GRAIN_M: f32 = 0.006;
const GRAIN_PIXELS: f32 = 3.5;
// A pore in thick froth is this much darker; in a film it takes this much of the froth away.
const PORE_DARK: f32 = 0.5;
const PORE_CLEAR: f32 = 0.6;
fn froth_grain(wp: vec2<f32>, pixel: f32, fresh: f32) -> vec2<f32> {
    let lv = log2(max(pixel * GRAIN_PIXELS, GRAIN_M) / GRAIN_M);
    let l0 = floor(lv);
    let f = lv - l0;
    let t = time_s();
    var g = vec2<f32>(0.0);
    for (var k = 0; k < 2; k++) {
        let level = l0 + f32(k);
        let c = stone_cell(wp / (GRAIN_M * exp2(level)) + vec2<f32>(17.3, 5.9) * level);
        let own = hash12(c.id + vec2<f32>(7.1, 3.3) + level * 13.7);
        let age = fract(own * 13.0 + t * (0.4 + 0.8 * own));
        let lives = smoothstep(0.0, 0.2, age) * (1.0 - smoothstep(0.8, 1.0, age));
        let kind = fract(own * 5.3);
        let wide = 0.24 + 0.22 * fract(own * 9.7);
        let w = select(1.0 - f, f, k == 1) * lives;
        g.x += w * (1.0 - smoothstep(0.45 * wide, wide, c.d1)) * step(kind, 0.55);
        g.y += w * (1.0 - smoothstep(0.2 * wide, 0.7 * wide, c.d1)) * step(0.9 - 0.05 * fresh, kind);
    }
    return g;
}

// How white the swash is at a camera-relative x/z, for telling where a front is: the foam it
// carries and what breaks there this moment.
fn swash_white(rel_xz: vec2<f32>) -> f32 {
    return swash_at(rel_xz).foam * 1.2 + froth_at(rel_xz).y * 1.3;
}

// How high the bank of froth along a front stands at a camera-relative x/z where the swash
// is `sw`, m (`toe`: `toe_reach` there). The front of white water that runs is a bank of
// froth: the roller a bore pushes ahead of it, the lip an uprush sheet's tip carries up the
// sand, thicker the deeper the water behind it (within bounds). The front is where what
// lies a step ahead, the way the water runs, is not white yet; the bank rises from a hand
// behind the toe (its face slopes, and a thin tongue runs out before it) and falls away
// over a few hands more: a roll, not a wall. (How hard the cells say it breaks is no guide
// to it: a running sheet breaks in patches all over, and a bank drawn from that stood as
// round platters.)
fn roller_at(rest: vec2<f32>, toe: vec2<f32>, sw: Swash) -> f32 {
    if (sw.w <= 0.0) { return 0.0; }
    let flow = swash_flow(rest);
    let speed = length(flow.xy);
    if (speed <= ROLL_FROM_MS) { return 0.0; }
    let on = flow.xy / speed;
    let face = smoothstep(0.15, 0.85, swash_white(rest + toe + on * ROLL_FACE_M));
    let back = 1.0 - smoothstep(0.15, 0.85, swash_white(rest + toe + on * ROLL_LONG_M));
    return sw.w * smoothstep(ROLL_FROM_MS, 2.0 * ROLL_FROM_MS, speed) * face * back
        * clamp(ROLL_LEAST_M + ROLL_OF_DEPTH * sw.depth, ROLL_LEAST_M, ROLL_FRONT_M);
}

const FROTH_FILM_M: f32 = 0.006;
const FROTH_BODY_M: f32 = 0.07;
const FROTH_PRESS_M: f32 = 0.12;
const FROTH_FIZZ_M: f32 = 0.01;
const FROTH_STEEPEST: f32 = 1.6;
// Water faster than this (m/s; fully at twice it) turns its foam's pattern over every
// `FOAM_FAST_S` seconds.
const FOAM_FAST_MS: f32 = 0.7;
const FOAM_FAST_S: f32 = 0.7;
// Two waves closing on each other this fast (m/s) start to squeeze the froth between them
// up into a ridge, and this fast do it fully.
const CLASH_FROM_MS: f32 = 0.35;
const CLASH_FULL_MS: f32 = 1.6;
// The swash's surface sloping this much (m/m) starts to show white, and this much is all
// white (a wave's face breaks at about 0.45).
const STEEP_FROM: f32 = 0.4;
const STEEP_FULL: f32 = 0.9;
// Water this deep (m) over whatever lies right behind it froths against it (`contact`).
const CONTACT_M: f32 = 0.12;
// The bent view ray is marched against the screen (`trace_refraction`) out to this far (m, fading
// from 0.7 of it): further out the bed is taken to be level under the surface point.
const REFRACT_FAR_M: f32 = 200.0;
// Each step of that march is this many times the last.
const REFRACT_STEP: f32 = 1.8;
// Wet sand against dry, the albedo it keeps (Lagarde: soaked sand about 0.6 of dry).
const WET_SAND: f32 = 0.58;
// A bed this far under the still water (m) and deeper is the lake's own, not sand made wet.
const WET_BED_M: f32 = 0.3;
// A lake's swash runs no further than this past its edge (m), and stands no further than
// this from its level (m: the band's highest rise, `crate::swash::Strip::rise_m`).
const SWASH_REACH_M: f32 = 24.0;
const SWASH_RISE_M: f32 = 3.0;
// Two still levels this close (m) are the same lake's (the grid holds them in half floats).
const SWASH_LEVEL_M: f32 = 0.05;

// Full water surface shading seen from above. `n` world normal, `foam` 0..1, `crest` 0..1 how
// high on a wave this point is, `wind` m/s. Returns pre-exposed radiance with fog applied.
// `edge` is how deep the water gets before the waterline is fully drawn, meters.
// `shore_depth`: water shallower than this laps at the shore (a lake's beach; 0 for none,
// as for streams, which lap by their own depth). `vel`: the current (m/s), which carries the
// foam downstream. `bubbles` 0..1: the cloud churned under foam, lingering after it bursts.
fn shade_water(rel: vec3<f32>, n_in: vec3<f32>, look: WaterLook, foam_in: f32, crest: f32,
               frag: vec4<f32>, wind: f32, edge: f32, shore_depth: f32, vel: vec2<f32>,
               slope_var: f32, bubbles: f32, press: f32) -> vec3<f32> {
    let dist = length(rel);
    let v = -rel / max(dist, 1e-4);
    var n = n_in;
    let ndv0 = dot(n, v);
    if (ndv0 < 0.02) { n = normalize(n + v * (0.02 - ndv0)); }
    let n_dot_v = max(dot(n, v), 1e-3);
    // Wind roughens the water below what the waves and ripples resolve (`slope_var`, the mean
    // square slope of what the pixel holds but can't draw; all of it adds up to Cox and Munk's
    // 0.003 + 0.00512·U). Rough water blurs the reflections and breaks up the grazing mirror
    // (facets tilt toward the eye).
    let unresolved = sqrt(max(slope_var, 0.0));
    let fresnel = 0.02 + 0.98 * pow(1.0 - n_dot_v, 5.0) * (1.0 - 0.55 * saturate(unresolved * 2.0));
    let size = vec2<f32>(textureDimensions(scene_color));
    let pix = vec2<i32>(frag.xy);
    let uv0 = frag.xy / size;
    let z_frag = max(view_depth(rel), 1e-3);

    // ---- refraction: what's behind the surface, and how much water is in between
    let z0 = linear_depth(textureLoad(scene_depth, pix, 0));
    let thick0 = max(z0 - z_frag, 0.0);
    // Water depth straight below this point, from the ground seen through it: the waterline
    // fades in over a few centimeters instead of showing the mesh edge.
    var shoreline = 1.0;
    var contact = 0.0;
    if (rel.y < 0.0 && z0 < 1e5) {
        let d_behind = -rel.y * max(z0 / z_frag - 1.0, 0.0);
        shoreline = smoothstep(0.0, edge, d_behind);
        // Contact: where something crosses the surface (a post, a hull, a stone, the beach),
        // the water froths in a thin ragged ring against it (depth-difference foam, as Crest
        // and most AAA water do): the "it touches the water" cue.
        let wp = tiling_pos(rel).xz;
        let ragged = 0.5 + value_noise2(wp * 3.1 + vec2<f32>(time_s() * 0.25, 0.0));
        contact = 1.0 - smoothstep(0.0, CONTACT_M * ragged, d_behind);
    }
    let nv = (frame.view * vec4<f32>(n, 0.0)).xyz;
    let strength = look.refraction * 0.05 * saturate(thick0 * 0.7) * min(1.0, 12.0 / z_frag);
    var uv = clamp(uv0 + vec2<f32>(nv.x, -nv.y) * strength, vec2<f32>(0.0), vec2<f32>(0.999));
    var z_bottom = linear_depth(textureLoad(scene_depth, vec2<i32>(uv * size), 0));
    if (z_bottom < z_frag) {
        uv = uv0;
        z_bottom = z0;
    }
    let ratio = z_bottom / z_frag;
    // Along the straight line of sight (what the copy holds behind this pixel)...
    var thick = dist * max(ratio - 1.0, 0.0);
    var bottom_rel = rel * ratio;
    var depth_below = max(rel.y - bottom_rel.y, 0.0);
    // ...and along the ray as the surface bends it (seen from above the water): it goes down
    // far more steeply than a grazing look, so it meets the bed just under where it enters
    // and through little water. Where the screen's march finds what it meets (`w`), that is
    // what shows; elsewhere the straight look does (or the bed beside a rock that hides it),
    // through the water the bent ray would cross.
    var borrowed = vec3<f32>(1.0);
    if (water.g.cheaper.z < 0.5 && look.refraction > 0.0 && rel.y < 0.0 && thick < 1e5 && stream_bed <= 0.0) {
        let ripple = look.refraction * min(1.0, 12.0 / z_frag);
        let n_r = normalize(mix(vec3<f32>(0.0, 1.0, 0.0), n, ripple));
        let bent = refract(-v, n_r, 1.0 / 1.333);
        let down = max(-bent.y, 0.05);
        // The bed under this point where the march can't tell (the ray goes behind a rock in
        // front of it on the screen, or off the screen, or it is too far): from the swash's
        // ground where it has it, met by the bent ray in two looks. Elsewhere the bed is
        // taken to be level at the depth the straight look found, which on a grazing look
        // down a beach is far too deep.
        var path = depth_below / down;
        // (Water drawn over a rock is taken to be a hand deep at the least.)
        let ground = swash_sand(rel.xz).w;
        let over = max(rel.y - ground, 0.1);
        if (ground > -1e8) {
            path = over / down;
            let q = rel + bent * path;
            let ground_q = swash_sand(q.xz).w;
            if (ground_q > -1e8) { path *= over / max(over - (q.y - ground_q), 0.25 * over); }
        }
        if (thick0 > 0.02 && z_frag < REFRACT_FAR_M) {
            let hit = trace_refraction(rel, bent, clamp(0.12 * path, 0.03, 2.0), size);
            if (hit.z > 0.0) {
                let w = 1.0 - smoothstep(0.7, 1.0, z_frag / REFRACT_FAR_M);
                uv = mix(uv, hit.xy, w);
                path = mix(path, hit.z, w);
            } else if (ground > -1e8 && (hit.z > -1.5 || hit.y > 1.0)) {
                // What the ray meets is not on the screen, and a bed that is stands in for it.
                // Hidden (a rock stands before it: for meters behind a rock on a grazing
                // look, where the straight look over the rock shows the bed far beyond or the
                // far shore): the bed beside what hides it (`borrow_bed`). Below the screen's
                // foot (the ray left the screen there, on its way to a bed nearer than any
                // the screen holds, where the straight look shows what lies far behind: a
                // sunk rock's side, drawn long, where its bed should be): the bed as far
                // above the foot as the bed met lies below it. (Where the ray left the
                // screen at a side or its top the straight look stays.)
                let q = rel + bent * path;
                let qc = frame.view_proj * vec4<f32>(q, 1.0);
                let q_uv = vec2<f32>(qc.x / qc.w * 0.5 + 0.5, 0.5 - qc.y / qc.w * 0.5);
                let below = hit.z < -1.5;
                if (qc.w > 0.01 && q_uv.y > 0.0 && (below || q_uv.y < 1.0)) {
                    var stand = vec3<f32>(clamp(q_uv.x, 0.001, 0.999), 1.0 - clamp(q_uv.y - 1.0, 1.5 / size.y, 0.1), 1.0);
                    if (!below) { stand = borrow_bed(q_uv, rel, z_frag, over, size); }
                    if (stand.z > 0.0) {
                        let d = textureLoad(scene_depth, vec2<i32>(stand.xy * size), 0);
                        let p4 = frame.inv_view_proj * vec4<f32>(stand.x * 2.0 - 1.0, 1.0 - stand.y * 2.0, d, 1.0);
                        let p = p4.xyz / p4.w;
                        if (!below) {
                            uv = stand.xy;
                            // The bed that stands in may lie in the sun where the bed met lies
                            // in the rock's shadow (or the other way round): it is lit as the
                            // bed met is, so the shadow is not cut short where its bed is hidden.
                            let up = vec3<f32>(0.0, 1.0, 0.0);
                            let there = mix(BED_SHADE, vec3<f32>(1.0), shadow_factor(p, up));
                            borrowed = mix(BED_SHADE, vec3<f32>(1.0), shadow_factor(q, up)) / there;
                        } else if (d > 1e-7 && linear_depth(d) < 2.0 * z_frag && rel.y - p.y > 0.03) {
                            // (Only a bed under the water, about as far off.)
                            uv = stand.xy;
                        }
                    }
                }
            }
        }
        thick = path;
        depth_below = path * down;
        bottom_rel = rel + bent * path;
    }
    var behind = textureSampleLevel(scene_color, linear_clamp, uv, 0.0).rgb * wet_bed * borrowed;
    if (stream_bed > 0.0) {
        // The bed under the stream's own depth along the bent view ray (the scene copy's depth
        // there holds the channel's ground, which a thin sheet hardly differs from).
        // The flat surface bends the ray as a whole; its ripples only shift the bed by a
        // fraction of the depth (all of it would scramble the stones pixel by pixel).
        let bent = refract(-v, vec3<f32>(0.0, 1.0, 0.0), 1.0 / 1.333);
        let bed_rel = rel + bent * (stream_depth / max(-bent.y, 0.25))
            + vec3<f32>(n.x, 0.0, n.z) * stream_depth * 0.35;
        // Only where what the view meets behind the surface is the bed: a stone, a leg or
        // anything else standing in the water well above it is seen as it is.
        var on_bed = 1.0;
        if (rel.y < 0.0) {
            let below = -rel.y * max(ratio - 1.0, 0.0);
            on_bed = smoothstep(0.5, 0.85, below / max(stream_depth, 0.01));
        }
        behind = mix(behind, river_stones(bed_rel, rel, stream_speed, stream_dir, bent), stream_bed * on_bed * smoothstep(0.0, 0.03, stream_depth));
    }
    let sigma_t = look.absorb + vec3<f32>(look.scattering);
    // Light reaching the bottom lost depth_below on the way down, then `thick` back up to us.
    let t_view = exp(-sigma_t * min(thick, 400.0));
    let t_bottom = t_view * exp(-look.absorb * min(depth_below, 400.0));

    // Sun caustics on the bottom (only where it is in water and lit).
    var lit_bottom = behind;
    let sun_up = saturate(frame.sun_dir.y * 3.0);
    if (look.caustics > 0.0 && sun_up > 0.0 && depth_below > 0.02 && depth_below < 30.0) {
        let bottom_world = tiling_pos(bottom_rel);
        // Project along the refracted sun so the pattern sits under the waves that make it.
        let sun_in = refract(-frame.sun_dir.xyz, vec3<f32>(0.0, 1.0, 0.0), 1.0 / 1.333);
        let p = bottom_world.xz - sun_in.xz / max(-sun_in.y, 0.2) * depth_below;
        let c = caustics(p * 1.4);
        let k = look.caustics * sun_up * saturate(depth_below * 3.0) * exp(-depth_below * 0.18)
            * shadow_factor(rel, vec3<f32>(0.0, 1.0, 0.0));
        lit_bottom = behind * (1.0 + c * k * 1.6);
    }

    // The sunlight through the air and the open sky's share overhead, worked out once: the
    // water's own glow, its bubbles, the glitter, the reflections and the foam all take them
    // (each looked them up again before: the sky's share is two rings of taps a pixel).
    let sun = water_sun(rel);
    var sky_vis = given_sky;
    if (sky_vis < 0.0) { sky_vis = sky_visibility(rel, vec3<f32>(0.0, 1.0, 0.0)); }
    let medium = pre_expose(backscatter_in(look, 0.0, 0.0, sun, sky_vis));
    let water_col = lit_bottom * t_bottom + medium * (1.0 - t_view);

    // ---- reflection
    var r = reflect(-v, n);
    if (r.y < 0.02) { r = normalize(vec3<f32>(r.x, 0.02 + (0.02 - r.y) * 0.5, r.z)); }
    // GGX's α² follows the facets' mean square slope (as Beckmann's m² does).
    let base_a = look.roughness * look.roughness;
    let rough = clamp(min(sqrt(sqrt(base_a * base_a + slope_var)), rough_cap), 0.02, 0.75);
    let fill = frame.ambient.rgb;
    let env = (mix(sample_env(r), sky_ambient(r), saturate(rough * 1.5)) - fill) * sky_vis + fill;
    var refl = pre_expose(env);
    // The lake mirror where it has the answer; screen-space reflections, then the sky, where
    // it doesn't. Where the screen's march finds nothing (off the screen, behind something) or
    // fades at the screen's edge, a calm body asks the frame's rays (`use_rays`) for what it
    // would have found there, faded by roughness as the march is: the sky keeps what neither
    // answers. Without the rays, or where they meet nothing, today's mix exactly.
    var mirrored = vec4<f32>(0.0);
    if (use_mirror) { mirrored = mirror_reflection(rel, r, rough); }
    var ssr_a = 0.0;
    var ray_w = 0.0;
    if (mirrored.a < 0.999) {
        let ssr = trace_reflection(rel, r, size, rough);
        // The march's weight: its confidence times this (trace_reflection).
        let fade = saturate(1.0 - rough * 2.0);
        if (use_rays && ssr.a < fade - 1e-3) {
            let rayed = ray_reflection(rel, r, rough);
            ray_w = (fade - ssr.a) * rayed.a;
            // (Under the march, which takes `ssr.a` of what this leaves.)
            if (ray_w > 0.0) { refl = mix(refl, rayed.rgb, ray_w / (1.0 - ssr.a)); }
        }
        refl = mix(refl, ssr.rgb, ssr.a);
        ssr_a = ssr.a;
    }
    refl = mix(refl, mirrored.rgb, mirrored.a);
    if (water.g.swash2.w > 0.5) {
        // Debug (ENGINE_WATER_REFLECT_DEBUG): where each reflection comes from. Red: the lake
        // mirror's picture; green: screen-space reflections; blue: the sky; magenta in diagonal
        // stripes, black between them: the frame's rays (so that no blend of the other three
        // reads as them). Darker where the sun's shadow lies.
        let from_ssr = (1.0 - mirrored.a) * ssr_a;
        let stripe = select(0.0, 1.0, fract((frag.x + frag.y) * 0.125) < 0.5);
        let from_ray = (1.0 - mirrored.a) * ray_w * stripe;
        let from_sky = (1.0 - mirrored.a) * (1.0 - ssr_a - ray_w);
        let lit = shadow_factor(rel, n);
        // (Pre-exposed output: these land mid-bright on screen.)
        return vec3<f32>(mirrored.a + from_ray, from_ssr, from_sky + from_ray) * (0.3 + 0.5 * lit);
    }

    // ---- sun glitter
    let l = frame.sun_dir.xyz;
    let h = normalize(l + v);
    let n_dot_l = saturate(dot(n, l));
    // The sun is a disk, not a point: its glitter spreads over at least its own width, so a
    // calm surface mirrors a sun, not a burning pixel.
    let tan_sun = tan(frame.sun_dir.w);
    let a = sqrt(rough * rough * rough * rough + tan_sun * tan_sun);
    let spec = d_ggx(saturate(dot(n, h)), a) * v_smith_ggx_correlated(n_dot_v, max(n_dot_l, 1e-3), a)
        * f_schlick(vec3<f32>(0.02), saturate(dot(l, h))) * n_dot_l;

    // ---- light through thin crests (wave tips glow when the sun is behind them)
    let behind_sun = pow(saturate(dot(v, -normalize(vec3<f32>(l.x, 0.0, l.z) + vec3<f32>(0.0001)))), 3.0);
    // Light through a crest: what a meter and a half of this water lets through, tinted by
    // what its particles scatter.
    let bs = look.scatter_color / max(max(look.scatter_color.r, max(look.scatter_color.g, look.scatter_color.b)), 1e-5);
    let through = exp(-look.absorb * 1.5) * mix(vec3<f32>(1.0), bs, 0.5);
    let tint = through / max(max(through.r, max(through.g, through.b)), 1e-5);
    // The sun's shadow (a dozen or more taps of the cascades) only where something here shows
    // it: the glitter, light through a crest, bubbles or foam. Elsewhere it multiplies nothing
    // a pixel can show (under a millionth of the sunlight).
    let lit_by_sun = max(spec.r, max(spec.g, spec.b)) > 1e-6 || behind_sun * crest > 1e-6
        || bubbles > 0.001 || foam_in + contact * 0.45 > 0.0 || shore_depth > 0.0
        || dot(floating, vec4<f32>(1.0)) + algae > 0.0;
    var shadow = 1.0;
    if (lit_by_sun) { shadow = shadow_factor(rel, n); }
    // The lamps' glints, where no reflection already shows the lamp itself (the screen's
    // march, the mirror or the rays find its globe there): from the air, or past the screen's
    // edge, a quay's lanterns still lay their streaks of light on the water.
    let found = max(max(ssr_a, mirrored.a), ray_w);
    let lamp_glint = lamp_glints(rel, n, v, n_dot_v, rough) * (1.0 - found);
    let glitter = pre_expose(spec * sun * shadow + lamp_glint);
    let sss = pre_expose(tint * 0.6 * sun * shadow * behind_sun * crest * 0.012);

    var color = water_col * (1.0 - fresnel) + refl * fresnel + glitter + sss;
    if (dot(floating, vec4<f32>(1.0)) + algae + contact * dot(sump, vec4<f32>(1.0)) > 0.0) {
        color = shade_floating(color, rel, n, v, refl, water_col, fresnel, sun * shadow, sky_vis, contact);
    }

    // ---- bubbles: churned under the foam, they rise out over seconds after it has burst. The
    // cloud scatters light back up just under the surface and hides what is below, so a wake
    // fades from white through a pale trail in the water's own color before it clears. It
    // thins in wisps from its edges, as the foam does.
    if (bubbles > 0.001 && thick < 1e5) {
        let wp = tiling_pos(rel).xz;
        let wisps = fbm2(wp * 1.3 + vec2<f32>(3.7, time_s() * 0.03), 3) / 0.875;
        let theta = 1.0 - bubbles * 1.2;
        let dense = smoothstep(theta - 0.25, theta + 0.25, wisps) * saturate(bubbles * 1.5) * 0.8;
        let cloud = pre_expose(backscatter_in(look, 0.0, BUBBLE_BB, sun * shadow, sky_vis));
        color += (1.0 - fresnel) * dense * (cloud - water_col);
    }

    // ---- foam: whitecaps, wakes, splashes, shoreline
    var foam = foam_in + contact * 0.45;
    let shore = 1.0 - smoothstep(0.0, max(shore_depth, 1e-4), depth_below);
    if (thick < 1e5 && shore_depth > 0.0) {
        let wp = tiling_pos(rel).xz;
        let lap = 0.5 + 0.5 * sin(time_s() * 1.3 + value_noise2(wp * 0.7) * 6.0);
        foam += shore * lap * 0.6;
    }
    foam = saturate(foam * look.foam);
    // How high the froth stands off the water here (m), how much of the water it hides and
    // the fizz of its bubbles: its relief is lit below, from how the height changes across
    // the screen (so it has to be known, as nothing, where there is no foam too).
    var froth_m = 0.0;
    var cover = 0.0;
    var body = 0.0;
    var fizz_lit = 1.0;
    // How high froth can stand here (m): the hollows are told from the mounds by it.
    var tall = FROTH_FILM_M + FROTH_BODY_M;
    // How much of the froth's cover is left between its clumps.
    var gaps = 1.0;
    // Its big bubbles, where the eye is near enough to tell them apart: how far inside one's
    // clear dome this is, how far on its bright rim, and how bright the sun's glint in it.
    var window = 0.0;
    var rim = 0.0;
    var glint = 0.0;
    var bubble_tilt = vec2<f32>(0.0);
    // Its grain: how far inside a pore this is, and how thick the froth is there.
    var pore = 0.0;
    var packed = 0.0;
    // How much of the sky and of the sun the creases between white water's billows see, and
    // the billows' own slopes (`billows`).
    var crease = 1.0;
    var billow_slope = vec2<f32>(0.0);
    if (foam > 0.001) {
        // (White water's froth lies on its own surface, measured along the crest and round
        // the roll: read by where it lies on the ground, it was drawn out down the roll's
        // steep front in streaks, as plaster smoothed with a trowel.)
        let wp = select(tiling_pos(rel).xz + froth_shift, white.xy, white.z > 0.5);
        var pattern = fbm2(wp * 2.3 + vec2<f32>(time_s() * 0.07, 0.0), 4);
        // Moving water draws its foam out into streaks along the current (blended in, so
        // a slowing current doesn't leave a seam where one pattern gives way to the other).
        let moving = smoothstep(0.02, 0.15, length(vel));
        var racing = 0.0;
        if (moving > 0.0) {
            // A slow current carries one pattern for seconds; fast water (a bore, a
            // backwash) would shear it to smears in that time, so its pattern turns over
            // in a fraction of a second, as its froth does.
            let fast = smoothstep(FOAM_FAST_MS, 2.0 * FOAM_FAST_MS, length(vel));
            racing = fast;
            var streaks = 0.0;
            if (fast < 1.0) { streaks = streak_foam(wp, vel, 4.0); }
            if (fast > 0.0) { streaks = mix(streaks, streak_foam(wp, vel, FOAM_FAST_S), fast); }
            pattern = mix(pattern, streaks, moving);
        }
        // Foam is lace, not a sheet (Crest's coverage, HDRP's erosion): a broad noise picks
        // where it thins first; as it ages it opens along the walls between its bubble
        // clusters into a web of streaks, then holes, then scattered flecks.
        let broad = value_noise2(wp * 0.35 + vec2<f32>(7.3, 1.9));
        // Fresh, thick froth (a splash, a wake's churn) is a packed mass of bubbles, white
        // with soft clumped edges; only as it thins does it open into the web of lines round
        // clear patches (Sea of Thieves and Crest erode a foam texture by its coverage, so
        // dense foam reads solid and old foam as lace). Webbing a fresh splash read as cracks
        // (playtest 2026-11-01 item 9).
        let fresh = smoothstep(0.3, 0.75, foam);
        pattern = mix(pattern, foam_cells(wp, rel), 0.6 * (1.0 - fresh));
        // Thick froth covers more of the pattern than its amount alone says, with soft edges.
        let theta = 1.0 - foam * (0.7 + 0.6 * broad) - 0.3 * fresh;
        cover = mix(smoothstep(theta, theta + mix(0.15, 0.3, fresh), pattern), 1.0, tumbling);
        // Its bubbles: a fine fizz of brighter and darker clumps, gone where a pixel spans them.
        let fizz = value_noise2(wp * 19.0 + vec2<f32>(0.0, time_s() * 0.4)) * 0.6
            + value_noise2(wp * 41.0 + vec2<f32>(3.1, 8.7)) * 0.4;
        let pixel = mix(pixel_footprint(rel), face_pixel, tumbling);
        let bubbly = fresh * (1.0 - smoothstep(0.04, 0.12, pixel));
        fizz_lit = mix(1.0, 0.82 + 0.36 * fizz, bubbly);
        // Packed froth is a body, not paint: it stands centimeters off the water in mounds
        // the size of its clumps, highest where the pattern is furthest over its edge and
        // where the water is being driven together (`press`); lace is a film a few bubbles
        // thick. Past where a pixel spans a mound the relief is left out.
        body = mix(smoothstep(theta - 0.05, theta + 0.6, pattern), 1.0, tumbling);
        let seen = 1.0 - smoothstep(0.05, 0.22, pixel);
        froth_m = body * (FROTH_FILM_M + fresh * (FROTH_BODY_M * (0.6 + 0.8 * broad) + FROTH_PRESS_M * press)
            + FROTH_FIZZ_M * (fizz - 0.5) * bubbly) * seen;
        // (Froth on racing water is smeared flat, and its pattern turns over too fast to
        // stand as mounds: lit as mounds, a bore's back showed a grid of pits, the pattern
        // of one moment against the next, 2026-12-01. The mounds stand where it slows.)
        froth_m *= 1.0 - racing;
        if (white.z > 0.0) {
            let b = billows(white.xy, pixel);
            billow_slope = b.zw * white.z;
            crease = mix(1.0, smoothstep(0.0, 0.5, b.y), white.z);
            // At its foot the froth is torn: it opens first in the creases between billows.
            let torn = 0.55 * b.y + 0.45 * fbm2(white.xy * 1.9 + vec2<f32>(3.7, time_s() * 0.3), 3) / 0.875;
            let thin = saturate(white.w) * 1.2;
            cover *= mix(1.0, smoothstep(thin - 0.2, thin, torn), white.z);
        }
        // What does stand on racing water is the roller: a bank of froth along the front
        // (`roller`), and on it and on the bore's back the clumps and the grain of froth as
        // it is made, heaving where they are (not carried by the flow, so nothing turns
        // over to pit them). Each is left out past where a pixel spans it. Between the
        // clumps on the back the water shows: froth is clumps of bubbles, not a skin.
        let back = fresh * racing * surf;
        if (roller + back + tumbling > 0.0) {
            let lumps = boil(wp);
            let near = 1.0 - smoothstep(0.035, 0.12, pixel);
            let clumps = lumps.x * near;
            let grain = lumps.y * (1.0 - smoothstep(0.012, 0.04, pixel));
            let bank = roller * (0.5 + 0.5 * clumps) * (1.0 - smoothstep(0.12, 0.45, pixel));
            let rough = max(saturate(roller / ROLL_LEAST_M), back) * (ROLL_LUMP_M * clumps + ROLL_GRAIN_M * grain);
            tall += roller;
            froth_m += (bank + rough) * smoothstep(0.0, 0.3, cover);
            // A tumbling front's froth stands in lumps a hand high and two wide, on top of
            // the bulges the mesh itself holds.
            if (tumbling > 0.0) {
                let big = boil(wp * TUMBLE_LUMP_WIDE).x * (1.0 - smoothstep(0.06, 0.2, pixel));
                tall += tumbling * TUMBLE_LUMP_M;
                froth_m += tumbling * TUMBLE_LUMP_M * big;
            }
            // Behind the front the white is torn: rafts of froth with a film between them
            // that the water shows through, drawn out along the flow, and between the
            // clumps of a raft the water shows too. Froth is clumps of bubbles, not a skin.
            let thin = 1.0 - smoothstep(0.36, 0.56, pattern);
            let torn = mix(1.0, 0.3, thin) * mix(1.0, smoothstep(0.08, 0.4, lumps.x), 0.7 * near);
            gaps = mix(1.0, torn, back * (1.0 - saturate(roller / ROLL_LEAST_M)) * (1.0 - tumbling));
        }
        // Froth is bubbles. Most are too fine to tell apart (its grain), but here and
        // there one has grown as wide as a thumb, more of them as the froth ages into a
        // film: near enough, each is a clear dome that the water shows through, with a
        // bright rim where it stands in the froth and the sun's glint in it. Each swells,
        // stands a while and bursts, and another comes up somewhere else (they are not
        // carried by the water: on racing water they are left out, a blur). Further off,
        // where a pixel spans a few, what is left of them is the glints: a sparkle that
        // comes and goes.
        let slow = 1.0 - racing;
        let apart = (1.0 - smoothstep(0.15 * BUBBLE_M, 0.3 * BUBBLE_M, pixel)) * slow;
        if (apart > 0.0 && cover > 0.0) {
            let c = stone_cell(wp / BUBBLE_M);
            let own = hash12(c.id + vec2<f32>(7.1, 3.3));
            let age = fract(own * 13.0 + time_s() * (0.15 + 0.35 * own));
            let there = step(mix(0.3, 0.68, fresh), fract(own * 5.3));
            let swollen = smoothstep(0.0, 0.12, age) * (1.0 - smoothstep(0.96, 1.0, age)) * apart * there
                * smoothstep(0.0, 0.3, cover);
            let wide = 0.2 + 0.25 * fract(own * 9.7);
            let d = c.d1 / wide;
            window = (1.0 - smoothstep(0.8, 1.0, d)) * swollen;
            rim = smoothstep(0.65, 0.95, d) * (1.0 - smoothstep(0.95, 1.15, d)) * swollen;
            // (Its slope is known outright: lit from how its height changes across the
            // screen, a bubble three pixels wide came out a weave of squares.)
            let dd = min(d, 0.9);
            bubble_tilt = -c.off / max(c.d1, 1e-4) * (dd / sqrt(1.0 - dd * dd)) * BUBBLE_TALL * window;
            // The sun's image in a dome sits where its skin faces half-way between the
            // sun and the eye.
            let half_way = normalize(l - normalize(rel));
            let at = c.off / wide - half_way.xz;
            glint = (1.0 - smoothstep(0.06, 0.25, length(at))) * step(0.0, half_way.y) * window;
        }
        // And its grain everywhere, the bank included: pores that are dark pits where
        // the froth is thick and show the water where it is a film (to about where a pixel
        // spans a centimeter and a half), and glints, which carry further off as a sparkle
        // that comes and goes.
        let grain_seen = 1.0 - smoothstep(0.08, 0.24, pixel);
        if (grain_seen > 0.0 && cover > 0.0) {
            let g = froth_grain(wp, pixel, fresh);
            pore = g.x * (1.0 - smoothstep(0.008, 0.02, pixel)) * (1.0 - window);
            glint = max(glint, g.y * grain_seen * 0.8);
            packed = max(saturate(roller / ROLL_LEAST_M), fresh * smoothstep(0.2, 0.7, body));
        }
    }
    let froth_dx = dpdx(froth_m);
    let froth_dy = dpdy(froth_m);
    let white_dx = dpdx(white.xy);
    let white_dy = dpdy(white.xy);
    let across_x = dpdx(rel);
    let across_y = dpdy(rel);
    if (cover > 0.0) {
        // The mounds' slopes tilt the light (Mikkelsen's surface gradient, from how the
        // height and the surface change across the screen).
        let r1 = cross(across_y, n);
        let r2 = cross(n, across_x);
        let det = dot(across_x, r1);
        var tilt = (froth_dx * r1 + froth_dy * r2) * (sign(det) / max(abs(det), 1e-9));
        // (White water's billows: their slopes along the crest and round the roll, laid on
        // the surface along the ways those two run on it.)
        let qd = white_dx.x * white_dy.y - white_dy.x * white_dx.y;
        if (abs(qd) > 1e-12 && dot(billow_slope, billow_slope) > 0.0) {
            let along = (across_x * white_dy.y - across_y * white_dx.y) / qd;
            let round_it = (across_y * white_dx.x - across_x * white_dy.x) / qd;
            tilt += along * (billow_slope.x / max(dot(along, along), 0.25)) + round_it * (billow_slope.y / max(dot(round_it, round_it), 0.25));
        }
        let steep = length(tilt);
        if (steep > FROTH_STEEPEST) { tilt *= FROTH_STEEPEST / steep; }
        let nf = normalize(n - tilt - vec3<f32>(bubble_tilt.x, 0.0, bubble_tilt.y));
        // The hollows between mounds see less of the sky; the mounds' sunward sides are
        // bright and their far sides in their own shade. Thin froth lets the water through.
        let stands = saturate(froth_m / tall);
        let hollow = mix(1.0, mix(mix(0.55, 0.8, tumbling), 1.0, smoothstep(0.0, 0.7, stands)), saturate(steep * 4.0 + stands))
            * mix(WHITE_CREASE_SKY, 1.0, crease);
        // (A tumbling front's froth is deep enough that the light in it has lost its way:
        // a face that leans over still takes most of its light from the sky, not from the
        // dark water under it.)
        var up = sky_ambient(normalize(mix(nf, vec3<f32>(0.0, 1.0, 0.0), 0.65 * tumbling))) * sky_vis * PI * hollow;
        // (Light bounces many times inside white water's froth: its shade is a pale grey
        // with a little of the sky's blue in it, not the sky's own blue.)
        up = mix(up, vec3<f32>(dot(up, vec3<f32>(0.2126, 0.7152, 0.0722))), WHITE_SHADE_GREY * white.z);
        // Foam is a dense froth: light gets through it, so it glows even with the sun behind.
        // Its albedo is well under snow's (whitecaps reflect at most about 55%, Whitlock 1982;
        // ours is brighter, fresh froth on fresh water), and thin lace lets the water through.
        // (A tumbling front is froth a hand deep and more: the sun comes through it, and
        // its shaded face is not grey.)
        // (White water's billows are lit as the round things they are, their creases in
        // each other's shade.)
        let wrap = mix(mix(max(dot(nf, l) * 0.68 + 0.32, 0.0), max(dot(nf, l) * 0.3 + 0.62, 0.0), tumbling),
                       max(dot(nf, l) * (1.0 - WHITE_FILL) + WHITE_FILL, 0.0) * mix(WHITE_CREASE_SUN, 1.0, crease), white.z);
        // (Measured: thick fresh foam reflects about half the light, thin lace under a
        // fifth, Dierssen 2019. Ours is a little over, fresh froth on clear water; any
        // brighter and the sunlit sheet clips to white and its relief with it.)
        // (A tumbling front's froth is a hand deep and more: what light goes into it comes
        // back out, as it does from the thickest foam measured.)
        let albedo = mix(mix(mix(0.34, 0.66, body), 0.78, tumbling), WHITE_ALBEDO, white.z);
        var foam_col = pre_expose(albedo * (sun * shadow * wrap + up) * INV_PI) * foam_tint(look) * foam_dye;
        // A big bubble's rim is froth piled against it, brighter; its dome is a clear
        // skin (the water shows through); the glint is the sun itself, small (the skin
        // mirrors a few percent of it).
        foam_col = foam_col * (1.0 + BUBBLE_RIM * rim) + pre_expose(sun * shadow * BUBBLE_GLINT) * glint;
        gaps *= 1.0 - BUBBLE_CLEAR * window * (1.0 - glint);
        foam_col *= 1.0 - PORE_DARK * pore * packed * (1.0 - glint);
        gaps *= 1.0 - PORE_CLEAR * pore * (1.0 - packed) * (1.0 - glint);
        let hides = mix(cover * mix(0.8, 0.95, saturate(foam * 2.0)) * mix(0.72, 1.0, smoothstep(0.0, 0.5, body)) * gaps, cover, tumbling);
        color = mix(color, foam_col * fizz_lit, hides);
    }
    var fogged: vec3<f32>;
    if (given_sky < 0.0) {
        fogged = apply_fog(color, rel);
    } else {
        fogged = color * given_fog_t + given_fog_in;
    }
    // Off the waterline's last centimeters there is no film: no second look at the scene.
    if (shoreline >= 1.0) { return fogged; }
    let ground = textureSampleLevel(scene_color, linear_clamp, uv0, 0.0).rgb * wet_bed;
    // The last centimeters at the waterline are a film over the sand: no water color to speak
    // of, but it darkens the grains a little more and mirrors the sky and the sun like the
    // water does (a swash film's sheen), before the mesh's edge gives way to the ground.
    // (The ground behind is fogged already: darken only its own light, and fog the sheen the
    // film adds, or in a mist the waterline shows as a bright unfogged thread.)
    var fog_in = given_fog_in;
    var fog_t = given_fog_t;
    if (given_sky < 0.0) {
        let fog = surface_fog(rel);
        fog_in = fog.inscatter;
        fog_t = fog.transmittance;
    }
    let damp = ground - 0.15 * max(ground - fog_in, vec3<f32>(0.0));
    let film = mix(ground, damp + (refl * fresnel + glitter) * fog_t, smoothstep(0.0, 0.35, shoreline));
    return mix(film, fogged, shoreline);
}

// Where along its steps a ray march starts at pixel `px`, 0..1: interleaved gradient noise
// instead of banding, turned by the golden ratio every frame so TAA averages it away (a fixed
// pattern stays as a fine grid).
fn march_jitter(px: vec2<f32>) -> f32 {
    let ign = fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
    return fract(ign + frame.time.w * 0.6180339);
}

// What the underside of the surface at `rel` mirrors along `r` (heading down into the water):
// the screen's view that way where it shows something under the water (from just under the
// surface the mirror image is the view flipped about the horizon: a hull, a post, the bed),
// through the water the light travels; else the water's own light.
fn under_mirror(look: WaterLook, rel: vec3<f32>, r: vec3<f32>, jitter: f32) -> vec3<f32> {
    let c = frame.view_proj * vec4<f32>(rel + r * 50.0, 1.0);
    if (c.w > 1e-4) {
        let uv = vec2<f32>(c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5);
        if (all(uv > vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0))) {
            let size = vec2<f32>(textureDimensions(scene_depth));
            let d = textureLoad(scene_depth, vec2<i32>(uv * size), 0);
            if (d > 1e-7) {
                let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
                let p4 = frame.inv_view_proj * vec4<f32>(ndc, d, 1.0);
                let p = p4.xyz / p4.w;
                if (p.y < water.g.under2.w) {
                    let path = length(rel) + length(p - rel);
                    let tr = exp(-(look.absorb + vec3<f32>(look.scattering)) * path);
                    let seen = textureSampleLevel(scene_color, linear_clamp, uv, 0.0).rgb;
                    return seen * tr + under_light(look, r, path, jitter);
                }
            }
        }
    }
    return under_light(look, r, 1e3, jitter);
}

// The surface seen from below: Snell's window to the world above, total internal reflection
// of the deep around it, all through the water between the camera and the surface.
fn shade_underside(rel: vec3<f32>, n_up: vec3<f32>, look: WaterLook, frag: vec4<f32>) -> vec3<f32> {
    let dist = length(rel);
    let v = -rel / max(dist, 1e-4);
    let n = -n_up;
    let cos_i = max(dot(n, v), 1e-3);
    let t = refract(-v, n, 1.333);
    let medium = in_water_radiance(look, -v, water.g.rain.w);
    // What the surface mirrors from below (all of it past the critical angle): the water under
    // it, lit as the view down into it is, and what stands in it.
    var mirrored = medium;
    if (water.g.rain.z >= 0.0) {
        let jitter = march_jitter(frag.xy);
        mirrored = under_mirror(look, rel, reflect(-v, n), jitter);
    }
    var color = mirrored;
    if (dot(t, t) > 0.0) {
        // Leaving the water: Fresnel from the water side.
        let f = 0.02 + 0.98 * pow(1.0 - cos_i, 5.0);
        let size = vec2<f32>(textureDimensions(scene_color));
        let nv = (frame.view * vec4<f32>(n_up, 0.0)).xyz;
        let uv = clamp(frag.xy / size + vec2<f32>(nv.x, -nv.y) * 0.03, vec2<f32>(0.0), vec2<f32>(0.999));
        let above = textureSampleLevel(scene_color, linear_clamp, uv, 0.0).rgb;
        let sky = pre_expose(sample_env(t));
        let world = mix(sky, above, 0.65);
        color = world * (1.0 - f) * 1.4 + mirrored * f;
    }
    let sigma_t = look.absorb + vec3<f32>(look.scattering);
    let tr = exp(-sigma_t * dist);
    return color * tr + medium * (1.0 - tr);
}

// The nearest two of a grid of jittered points (one per cell) to `q`: distances, the
// nearest's cell and the offset from it.
struct StoneCell {
    d1: f32,
    d2: f32,
    id: vec2<f32>,
    off: vec2<f32>,
};

fn stone_cell(q: vec2<f32>) -> StoneCell {
    let cell = floor(q);
    var out = StoneCell(9.0, 9.0, vec2<f32>(0.0), vec2<f32>(0.0));
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let c = cell + vec2<f32>(f32(i), f32(j));
            let o = vec2<f32>(hash12(c), hash12(c + vec2<f32>(19.7, 3.1))) * 0.8 + 0.1;
            let dv = q - c - o;
            let d = length(dv);
            if (d < out.d1) {
                out.d2 = out.d1;
                out.d1 = d;
                out.id = c;
                out.off = dv;
            } else if (d < out.d2) {
                out.d2 = d;
            }
        }
    }
    return out;
}

// The bed of a stream seen through its water: cobbles lying packed on it with pebbles and
// sand in the gaps between them, wet, lit by the sun and sky through the water (the caller
// adds the caustics and what the water absorbs).
//
// The cobbles stand up from the bed: a height field of flattened ellipsoids, one on each cell
// of a jittered grid, each its own size, overlapping where they pack. The current lays them as
// it does on any gravel bed: long axes across the flow, flat faces dipping upstream, each
// shingled on the one below it (imbrication), and sorts them: it carries off whatever it can
// lift (Shields 1936), so fast water runs over coarse cobbles, slow water over finer ones.
// Near the camera the refracted view ray is marched through the cobbles' layer, so they hide
// one another and their sides show (parallax occlusion mapping, Tatarchuk 2006), and a short
// march toward the sun lets them shade each other; the gaps between them are dark. Each layer
// fades to its mean where a pixel spans several of its stones.

// Cobbles' grid, meters (one cobble a cell).
const COBBLE_GRID: f32 = 0.34;
// The cobbles' layer: the gap floor to the crowns of the biggest, meters.
const COBBLE_LAYER: f32 = 0.18;

// The top of a stone layer at a point: height over the gap floor (m), its slope (dh/dx,
// dh/dz), the stone's cell (for its look; the floor's when there is none) and how far out
// toward its rim the point is (0 middle .. 1 rim).
struct BedTop {
    h: f32,
    grad: vec2<f32>,
    id: vec2<f32>,
    rim: f32,
};

// One layer of stones on a grid `grid` meters, `long` times longer across the current
// (`flow`, a unit vector downstream) than along it; `coarse` 0..1 makes them bigger.
fn stone_layer(p: vec2<f32>, grid: f32, long: f32, flow: vec2<f32>, coarse: f32) -> BedTop {
    let q = p / grid;
    let cell = floor(q);
    var best = BedTop(0.0, vec2<f32>(0.0), vec2<f32>(-1.0), 1.0);
    let across = vec2<f32>(-flow.y, flow.x);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let c = cell + vec2<f32>(f32(i), f32(j));
            let h0 = hash12(c);
            let h1 = hash12(c + vec2<f32>(19.7, 3.1));
            let h2 = hash12(c + vec2<f32>(5.5, 2.2));
            let h3 = hash12(c + vec2<f32>(8.3, 11.9));
            let d = p - (c + vec2<f32>(h0, h1) * 0.8 + 0.1) * grid;
            // Mostly middling, a few big ones (a skewed spread of sizes).
            let s = grid * mix(0.8, 1.05, coarse) * (0.68 + 0.4 * h2 + 0.55 * h2 * h2 * h2 * h2);
            // The long axis across the current, give or take 35 degrees.
            let turn = (h3 - 0.5) * 1.2;
            let ax = across * cos(turn) + flow * sin(turn);
            let ay = vec2<f32>(-ax.y, ax.x);
            let a = 0.36 * s * long;
            let b = 0.36 * s;
            let u = dot(d, ax) / a;
            let v = dot(d, ay) / b;
            let r2 = u * u + v * v;
            if (r2 >= 1.0) { continue; }
            let dome = sqrt(1.0 - r2);
            // Flattened; partly sunk in the bed; tipped up at the downstream end.
            let c_h = s * mix(0.3, 0.45, hash12(c + vec2<f32>(2.9, 6.1)));
            let t = clamp(dot(d, flow) / b, -1.0, 1.0);
            let sunk = 0.25 * hash12(c + vec2<f32>(4.4, 0.3));
            let h = c_h * (dome * (1.0 + 0.3 * t) - sunk);
            if (h > best.h) {
                let dd = -(u * ax / a + v * ay / b) / max(dome, 0.2);
                let grad = c_h * ((1.0 + 0.3 * t) * dd + 0.3 * dome * flow / b);
                best = BedTop(h, grad, c, sqrt(r2));
            }
        }
    }
    return best;
}

// The cobbles alone (what the rays are marched through).
fn cobble_height(p: vec2<f32>, flow: vec2<f32>, coarse: f32) -> f32 {
    return stone_layer(p, COBBLE_GRID, 1.35, flow, coarse).h;
}

// One stone's wet colour by its rock: granite greys, rusty sandstone, near-black basalt,
// green-grey schist and the odd white quartz, each a shade of its own, speckled with its
// grain.
fn stone_albedo(id: vec2<f32>, p: vec2<f32>) -> vec3<f32> {
    let kind = hash12(id + vec2<f32>(7.1, 5.9));
    var albedo = vec3<f32>(0.27, 0.26, 0.24);
    if (kind > 0.45) { albedo = vec3<f32>(0.31, 0.23, 0.15); }
    if (kind > 0.7) { albedo = vec3<f32>(0.075, 0.08, 0.085); }
    if (kind > 0.84) { albedo = vec3<f32>(0.17, 0.19, 0.15); }
    if (kind > 0.95) { albedo = vec3<f32>(0.55, 0.53, 0.49); }
    albedo *= 0.7 + 0.6 * hash12(id + vec2<f32>(1.1, 9.3));
    // Grain: crystals in the granites, mottling in the rest.
    let grain = value_noise2(p * 61.0 + id * 7.0) * 0.6 + value_noise2(p * 13.0 + id * 3.0) * 0.4;
    return albedo * (0.75 + 0.5 * grain);
}

fn river_stones(rel: vec3<f32>, surface_rel: vec3<f32>, speed: f32, flow_in: vec2<f32>, bent: vec3<f32>) -> vec3<f32> {
    let p0 = tiling_pos(rel).xz;
    let flow = select(vec2<f32>(1.0, 0.0), flow_in / max(length(flow_in), 1e-4), length(flow_in) > 1e-4);
    let coarse = smoothstep(0.3, 1.8, speed);
    let pixel = pixel_footprint(rel);
    let up = vec3<f32>(0.0, 1.0, 0.0);
    let sun_in = -refract(-frame.sun_dir.xyz, up, 1.0 / 1.333);
    // Shadowed as the surface above it is: the bed itself lies under the shadow map's bias.
    let sun = water_sun(surface_rel) * max(frame.sun_dir.y, 0.0) * shadow_factor(surface_rel, up);
    let sky = sky_ambient(up) * sky_visibility(rel, up) * PI;
    // Where a pixel spans several cobbles, their mean.
    let mean = vec3<f32>(0.15, 0.14, 0.12) * 0.72 * INV_PI * (sun * 0.8 + sky * 0.75);
    let far = smoothstep(0.3, 1.0, pixel / COBBLE_GRID);
    if (far >= 1.0) {
        return pre_expose(mean);
    }
    // March the view ray down from the crowns' plane (`rel` is where it meets it) to the gap
    // floor; near, in more steps the more it slants.
    let detail = 1.0 - smoothstep(0.05, 0.25, pixel / COBBLE_GRID);
    let down = max(-bent.y, 0.3);
    let travel = bent.xz / down * COBBLE_LAYER;
    var t_hit = 0.5;
    if (detail > 0.0) {
        let steps = i32(round(mix(6.0, 16.0, 1.0 - down) * detail)) + 2;
        var t_prev = 0.0;
        var gap_prev = COBBLE_LAYER - cobble_height(p0, flow, coarse);
        t_hit = 1.0;
        if (gap_prev <= 0.0) {
            t_hit = 0.0;
        } else {
            for (var i = 1; i <= steps; i++) {
                let t = f32(i) / f32(steps);
                let gap = COBBLE_LAYER * (1.0 - t) - cobble_height(p0 + travel * t, flow, coarse);
                if (gap <= 0.0) {
                    // Between the last two: where the ray crosses the stone's top.
                    t_hit = t_prev + (t - t_prev) * saturate(gap_prev / max(gap_prev - gap, 1e-5));
                    break;
                }
                t_prev = t;
                gap_prev = gap;
            }
        }
    }
    let p = p0 + travel * t_hit;
    var top = stone_layer(p, COBBLE_GRID, 1.35, flow, coarse);
    // Pebbles and grit in the gaps (close up), half in the cobbles' shade.
    let pebble_fade = smoothstep(0.2, 0.7, pixel / (COBBLE_GRID * 0.3));
    var albedo = vec3<f32>(0.15, 0.13, 0.095);
    if (top.h > 0.0) {
        albedo = stone_albedo(top.id, p);
    }
    if (pebble_fade < 1.0) {
        let pb = stone_layer(p + vec2<f32>(31.7, 17.3), COBBLE_GRID * 0.3, 1.2, flow, 0.5);
        let ph = pb.h * 0.6;
        if (ph > top.h) {
            let alb = stone_albedo(pb.id + vec2<f32>(91.0, 13.0), p) * 0.85;
            albedo = mix(alb, albedo, pebble_fade);
            top = BedTop(ph, mix(pb.grad * 0.6, top.grad, pebble_fade), pb.id, pb.rim);
        }
    }
    // Slow water films the stones' tops with algae.
    let algae = (1.0 - smoothstep(0.2, 0.9, speed)) * smoothstep(0.02, 0.08, top.h);
    albedo *= mix(vec3<f32>(1.0), vec3<f32>(0.62, 0.72, 0.42), algae * 0.6);
    var g = top.grad;
    let len = length(g);
    if (len > 3.0) { g *= 3.0 / len; }
    let n = normalize(vec3<f32>(-g.x, 1.0, -g.y));
    // Each other's shade: from the hit, toward the sun, does a stone stand above the ray?
    var lit_sun = 1.0;
    if (detail > 0.0 && sun_in.y > 0.0 && top.h < COBBLE_LAYER) {
        let run = sun_in.xz / max(sun_in.y, 0.25);
        let rise = max(COBBLE_LAYER - top.h, 0.0);
        for (var i = 1; i <= 6; i++) {
            let k = f32(i) / 6.0;
            let h_ray = top.h + rise * k;
            let over = cobble_height(p + run * rise * k, flow, coarse) - h_ray;
            lit_sun = min(lit_sun, saturate(1.0 - over / (0.01 + 0.3 * rise * k)));
        }
        lit_sun = mix(1.0, lit_sun, detail);
    }
    // Deep in a gap little sky reaches; nor under a stone's rolled-under rim.
    let cavity = mix(0.3, 1.0, smoothstep(0.0, 0.07, top.h)) * (1.0 - 0.3 * smoothstep(0.75, 1.0, top.rim) * step(0.001, top.h));
    var lit = albedo * INV_PI
        * (sun * lit_sun * max(dot(n, sun_in), 0.0) / max(sun_in.y, 0.2) + sky * cavity * (0.55 + 0.45 * n.y));
    lit = mix(lit, mean, far);
    return pre_expose(lit);
}

// ---------------------------------------------------------------- lakes and oceans
struct BodyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) p0: vec2<f32>,
    @location(2) rest: vec2<f32>,
    @location(3) @interpolate(flat) body: u32,
    @location(4) jac: f32,
    @location(5) crest: f32,
    // The open sky's share and the fog from the vertices (`Globals::cheaper.x`), or -1.
    @location(6) sky: f32,
    @location(7) fog_in: vec3<f32>,
    @location(8) fog_t: vec3<f32>,
    // How steep the swash stands as the mesh holds it (`swash_mesh_level`), rise over run.
    @location(9) steep: f32,
    // How far a tumbling front has pushed this point (x, z; `tumble_at`), and how high it
    // stands over the front's foot, m.
    @location(10) tumble: vec3<f32>,
    // The pushed front's own facing there (zero where nothing is pushed).
    @location(11) faces: vec3<f32>,
    // A wave curling over (`curl_at`): how much of its face is still clear water, how white
    // its lip is, how thin the water is (the sun comes through), and how much the front is
    // this wave and not yet the roll.
    @location(12) curl: vec4<f32>,
    // The white water a landed breaker has become (`white`).
    @location(13) roll: vec4<f32>,
};

@vertex
fn vs_body(@builtin(vertex_index) vid: u32, @builtin(instance_index) bi: u32) -> BodyOut {
    let segs = u32(water.bodies[bi].grid2.y);
    let ring = vid / segs;
    let seg = vid % segs;
    let s0 = water.bodies[bi].grid.z;
    let alpha = water.bodies[bi].grid.w;
    // Rings round the camera: `s0` apart at its feet and as far apart as the points round
    // them from there (square cells) out to ring `turn`, about 60 m; twice as fast beyond
    // (`ring_radius` in render/mod.rs).
    let turn = water.bodies[bi].grid.x;
    let fine = min(f32(ring), turn);
    var gap = s0 * exp(alpha * fine);
    var r = (gap - s0) / alpha;
    if (f32(ring) > turn) {
        let grown = exp(2.0 * alpha * (f32(ring) - turn));
        r += gap * (grown - 1.0) / (2.0 * alpha);
        gap *= grown;
    }
    let ang = (f32(seg) + 0.5 * f32(ring & 1u)) / f32(segs) * TAU;
    let rest = vec2<f32>(cos(ang), sin(ang)) * r;
    let spacing = max(gap, r * TAU / f32(segs));
    return body_point(bi, rest, spacing, 0.0);
}

// The fine tiles: where a wave stands and curls, the rings' points lie too far apart to hold
// it from more than a few strides off (its cross-section stretches the mesh to two or three
// times its length round the tube and the lip), so the swash's window is also laid out in
// tiles `FINE_TILE_M` wide of `FINE_N` steps a side, and those with a front in them
// (`swash_t`) within `FINE_TO_M` of the eye are drawn over the rings, which dive under the
// wave there (`curl_at`'s `under`). The rest fold away to nothing. An instance is a tile of
// a body (`bi << 16 | tile`, row by row from the window's corner).
const FINE_TILE_M: f32 = 1.0;
const FINE_N: u32 = 20u;
const FINE_FROM_M: f32 = 36.0;
const FINE_TO_M: f32 = 44.0;
// How much of a curl's fold the fine tiles hold at a place (the fold goes before the tiles
// do), 0 where there are none.
fn fine_reach(rest: vec2<f32>) -> f32 {
    return (1.0 - smoothstep(FINE_FROM_M, FINE_TO_M - 1.0, length(rest))) * step(1.5, water.g.swash.w);
}
@vertex
fn vs_fine(@builtin(vertex_index) vid: u32, @builtin(instance_index) inst: u32) -> BodyOut {
    let bi = inst >> 16u;
    let tile = inst & 0xffffu;
    let side = u32(ceil(water.g.swash.z / FINE_TILE_M));
    let at = vec2<f32>(f32(tile % side), f32(tile / side));
    let corner = water.g.swash.xy + at * FINE_TILE_M;
    // A front in it or within a quarter of a tile of it, as the swash found once for the
    // whole tile (asked of `swash_f` nine times by every point of every tile of every lake,
    // this was a third of the frame on a machine without a graphics card).
    let live = water.bodies[bi].look.w > 0.5 && water.g.swash.w > 1.5
        && length(corner + vec2<f32>(0.5 * FINE_TILE_M)) < FINE_TO_M
        && textureLoad(swash_t, vec2<i32>(at), 0).x > 0.5;
    if (!live) {
        var none: BodyOut;
        none.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0);
        return none;
    }
    let n1 = FINE_N + 1u;
    let rest = water.g.swash.xy + (at * f32(FINE_N) + vec2<f32>(f32(vid % n1), f32(vid / n1))) * (FINE_TILE_M / f32(FINE_N));
    // (The open water's waves as the rings would hold them there.)
    let r = length(rest);
    let spacing = max(water.bodies[bi].grid.z + water.bodies[bi].grid.w * r, r * TAU / water.bodies[bi].grid2.y);
    return body_point(bi, rest, spacing, 1.0);
}

// A point of a body's surface at `rest` (rel the camera, x and z), on a mesh whose points lie
// `spacing` m apart there (`tile`: 1 on a fine tile, whose own points lie closer).
fn body_point(bi: u32, rest: vec2<f32>, spacing: f32, tile: f32) -> BodyOut {
    let depth = body_depth(bi, rest);
    let p0 = rest - water.bodies[bi].origin.xz;
    let w = eval_waves(bi, p0, depth, spacing * 2.5);
    var y = water.bodies[bi].origin.y + w.offset.y;
    var free = 0.0;
    var steep = 0.0;
    var tumble = vec4<f32>(0.0);
    var curl = vec4<f32>(0.0);
    var roll = vec4<f32>(0.0);
    var faces = vec3<f32>(0.0);
    if (water.bodies[bi].look.w > 0.5) {
        y += ripple_at(rest).x;
        // Up the beach the swash carries the water (and dives under the sand where it's dry).
        let sw = swash_of(bi, rest);
        free = sw.w;
        let mesh = select(spacing, FINE_TILE_M / f32(FINE_N), tile > 0.5);
        let held = swash_mesh_level(bi, rest, sw, mesh);
        y = mix(y, held.x, free);
        steep = held.y;
        // The bank of froth along a front (`roller_at`) stands on the water, where the
        // mesh is fine enough to hold it: seen from low down it hides what is behind it.
        let reach = fine_reach(rest);
        let holds = select(1.0 - smoothstep(0.12, 0.35, spacing), reach, tile > 0.5);
        // (Under a fine tile the rings do not draw the wave: `curl_at`.)
        let under = select(step(length(rest), FINE_TO_M - 2.5) * step(1.5, water.g.swash.w), 0.0, tile > 0.5);
        // (A tumbling front is froth all over from further off than the mesh can hold its
        // push: without it the roll went back to a grey ramp at twenty-odd meters.)
        let far = 1.0 - smoothstep(TUMBLE_SEEN_FROM_M, TUMBLE_SEEN_TO_M, mesh);
        if (free > 0.0 && far > 0.0) {
            if (holds > 0.0) {
                let toe = toe_reach(tiling_pos(vec3<f32>(rest.x, y, rest.y)).xz);
                y += roller_at(rest, toe, sw) * holds * ROLL_STANDS;
            }
            let wp = tiling_pos(vec3<f32>(rest.x, y, rest.y)).xz;
            let here = front_at(rest, wp, sw, holds, far, under);
            tumble = here.push * free;
            curl = here.curl * free;
            roll = here.roll * vec4<f32>(1.0, 1.0, free, 1.0);
            // Its facing, from where the points a step away each way are pushed to (the
            // pixels can't tell it from the cells' slope: that is the ramp's).
            let own = length(here.face);
            if (tumble.w + curl.w > 0.0 && own < 0.5) {
                let e = max(mesh, water.g.swash2.y);
                let sx = swash_at(rest + vec2<f32>(e, 0.0));
                let sz = swash_at(rest + vec2<f32>(0.0, e));
                if (sx.w > 0.0 && sz.w > 0.0) {
                    let tx = front_at(rest + vec2<f32>(e, 0.0), wp + vec2<f32>(e, 0.0), sx, holds, far, under).push * free;
                    let tz = front_at(rest + vec2<f32>(0.0, e), wp + vec2<f32>(0.0, e), sz, holds, far, under).push * free;
                    let px = vec3<f32>(e + tx.x - tumble.x, sx.level + tx.y - sw.level - tumble.y, tx.z - tumble.z);
                    let pz = vec3<f32>(tz.x - tumble.x, sz.level + tz.y - sw.level - tumble.y, e + tz.z - tumble.z);
                    faces = normalize(cross(pz, px));
                }
            }
            // (A curling wave's cross-section gives its facing itself: the lip's edge and
            // its underside lie within a step of the mesh of each other.)
            if (own > 1e-3) {
                faces = normalize(mix(faces, here.face / own, saturate(own * 2.0)));
            }
            // (Where a fine tile lies on the rings' own water, the rings' is the one seen.)
            y -= 0.01 * tile * (1.0 - saturate(curl.w * 8.0));
        }
    }
    var out: BodyOut;
    out.steep = steep;
    out.tumble = tumble.xzw;
    out.faces = faces;
    out.curl = curl;
    out.roll = roll;
    out.rel = vec3<f32>(rest.x + w.offset.x + tumble.x, y + tumble.y, rest.y + w.offset.z + tumble.z);
    // The fine waves near the camera, where the grid is fine enough to hold them.
    let bd = water.bodies[bi].detail;
    out.rel.y += detail_height(tiling_pos(out.rel).xz, bd.x, bd.yz, spacing) * (1.0 - free);
    out.clip = frame.view_proj * vec4<f32>(out.rel, 1.0);
    out.p0 = p0;
    out.rest = rest;
    out.body = bi;
    out.jac = w.jacobian;
    out.crest = saturate(w.offset.y / max(water.bodies[bi].grid2.w, 1e-3) * 0.5 + 0.5);
    // Both change over meters, not over the waves: the grid's vertices hold them as well as
    // its pixels (translucent surfaces take their fog per vertex in Unreal unless asked not
    // to). The share of the sky is two rings of taps of the sky occluders and the canopy.
    out.sky = -1.0;
    out.fog_in = vec3<f32>(0.0);
    out.fog_t = vec3<f32>(1.0);
    if (water.g.cheaper.x > 0.5) {
        out.sky = sky_visibility(out.rel, vec3<f32>(0.0, 1.0, 0.0));
        let fog = surface_fog(out.rel);
        out.fog_in = fog.inscatter;
        out.fog_t = fog.transmittance;
    }
    return out;
}

@fragment
fn fs_body(in: BodyOut) -> @location(0) vec4<f32> {
    // Whether the eye is under the surface here, from the triangles' own facing: exact where
    // the camera straddles the waterline (the surface on one side of the screen seen from
    // below, on the other from above).
    let ng = cross(dpdx(in.rel), dpdy(in.rel));
    let from_below = dot(in.rel, ng * sign(ng.y)) > 0.0;
    let bi = in.body;
    // Under a lake mirror's plane, in its view (`clip_plane_distance` is 0 elsewhere).
    // Past the lake's edge only where the swash has run up the beach.
    let sw = swash_of(bi, in.rest);
    let up_the_beach = sw.w > 0.5 && sw.depth > 5e-4;
    if ((body_inset(bi, body_local(bi, in.rest)) < 0.0 && !up_the_beach) || clip_plane_distance(in.rel) < 0.0) { discard; }
    // At the waterline the lens's dome decides which side each pixel sees from (`fs_under`):
    // the surface closer than the dome would cut across that.
    let dome = water.g.waterline.y;
    if (water.g.waterline.x > 0.5 && dot(in.rel, in.rel) < dome * dome) { discard; }
    use_mirror = i32(bi) == i32(water.g.mirror.w);
    use_rays = water.bodies[bi].grid2.w <= water.g.cheaper.y;
    // Sand the swash has run up over is wet under it. Sand that lies under the still water
    // anyway is drawn as a bed already: darkened there too, the shallows the swash holds
    // stood out from the sea beside them as a dark patch with an edge (the cove's far end
    // in a low swell, 2026-12-01).
    if (sw.w > 0.0) {
        let over_still = swash_sand(in.rest).w - water.bodies[bi].origin.y;
        wet_bed = mix(1.0, WET_SAND, sw.w * smoothstep(-WET_BED_M, 0.0, over_still));
    }
    if (in.sky >= 0.0) {
        given_sky = in.sky;
        given_fog_in = in.fog_in;
        given_fog_t = in.fog_t;
    }
    // What the breakers have left here: air, white water, sand off the bed.
    // A roller's toe is jagged: tongues of froth run out ahead of it in lobes wider than
    // they are long and are overrun, never the same from one moment to the next (the
    // "mushrooms" and "spider webs" along a bore's toe, Wüthrich, Shi and Chanson 2021). The
    // solver's cells know one straight front, so the white is read from a little way off,
    // a way that changes from place to place and heaves in time.
    var froth = vec4<f32>(0.0);
    var foam_left = sw.foam;
    if (sw.w > 0.0) {
        let toe = toe_reach(tiling_pos(in.rel).xz);
        froth = froth_at(in.rest + toe) * sw.w;
        let there = swash_at(in.rest + toe);
        if (there.w > 0.0) { foam_left = there.foam; }
        roller = roller_at(in.rest, toe, sw);
        surf = sw.w;
    }
    let look_in = stirred(flood_plume(body_look(bi), in.rel), froth.z);
    let dist = length(in.rel);
    // Size of a pixel here, meters: drop detail finer than that.
    let pixel = pixel_footprint(in.rel);
    let depth = body_depth(bi, in.rest);
    let w = eval_waves(bi, in.p0, depth, pixel * 3.0);
    let wind = water.bodies[bi].bed.z;
    let wp = tiling_pos(in.rel).xz;
    let wind_dir = normalize(water.bodies[bi].wind.xy + vec2<f32>(1e-4, 0.0));
    // What the drains pour in stains the water (`crate::outfall`).
    let fall = outfalls_at(in.rel, wp, wind_dir, wind, pixel);
    let look = outfall_stain(sump_murk(look_in, wp, water.bodies[bi].scum), fall);
    // (Only where a drain's waste is in the water: mixed in at a weight of nothing, a NaN
    // from it still turned all the foam black.)
    let dyed = smoothstep(0.05, 0.4, fall.x);
    if (dyed > 0.0) { foam_dye = mix(vec3<f32>(1.0), pour_froth(fall.z + 1.0), dyed); }
    // How much wind reaches the water here: the lee of the banks and the crag lies calm, and
    // the breeze touches down there only in its strongest gusts (cat's paws). Where it stays
    // under about 4 m/s, slicks smooth the short waves in bands. Only the wind's own waves
    // calm down: wakes, rings and swell come through.
    // (And a canal shut in between rafts and houses lies in their lee, near glassy, the
    // houses mirrored in it: only the gusts touch down there. `gather_at` knows how shut in
    // the water is, on a body with a sump's skin.)
    let gat = gather_at(bi, in.rel);
    let pent = smoothstep(0.28, 0.58, gat.y) * gat.w;
    let exposure = shelter_at(bi, in.rel) * (1.0 - CANAL_LEE * pent);
    let g0 = gusts(wp, wind_dir, wind);
    // Over a swamp's open water among the trees the breeze comes down in patches tens of
    // meters across, drifting with it, and between them the water lies near glassy: the sun's
    // glitter breaks up into bright drifting fields with dark mirror between, the trees
    // mirrored in it. (One even roughness, it was a pale sheet of glitter woven like a
    // corrugated roof from the rainworks.)
    // (Over all of the water's slopes, the drawn waves' too: on the gusts alone it changed
    // nothing, as a sump's films already hold the fine waves down, and the glitter there
    // comes from the wind's own waves the mesh draws.)
    let sk = water.bodies[bi].scum;
    let swampy = smoothstep(0.02, 0.15, max(sk.x, sk.y));
    var paw = 1.0;
    var gusty = 1.0;
    // How still and open it lies here, for the swamp's rings.
    var glass = 0.0;
    if (swampy > 0.0) {
        let drift = wind_dir * time_s() * (0.4 + 0.1 * wind);
        let pn = value_noise2(TURN_A * (wp - drift) * PAW_SCALE + vec2<f32>(6.3, 2.8)) * 0.7
            + value_noise2(TURN_C * (wp - drift) * PAW_SCALE * 2.7 + vec2<f32>(1.9, 7.4)) * 0.3;
        // (The noise's middle is breeze-touched in this way only where it tops 0.6: from
        // 0.52 on, the patches ran together across the far water into one pale field.)
        gusty = smoothstep(0.6, 0.76, pn);
        paw = mix(1.0, PAW_CALM + (PAW_GUST - PAW_CALM) * gusty, swampy);
        rough_cap = mix(1.0, mix(PAW_GLASS_ROUGH, 1.0, gusty), swampy);
        glass = swampy * (1.0 - gusty);
    }
    let touch = smoothstep(1.15, 1.6, g0);
    let reach = max(exposure, touch * 0.7);
    let sheltering = water.g.shelter.w > -1.5;
    let film = select(0.0, slicks(wp, wind_dir, wind * reach), sheltering);
    // A sump's films (its scum and oil, `WaterScum`) lie over all of it, not only where they
    // gather, and hold the wind's short waves down: a dirty town water lies near glassy
    // between its houses, with a slow swell of light on it.
    let sc = water.bodies[bi].scum;
    let filmed = 1.0 - SUMP_CALM * max(sc.y, sc.z);
    let calm = select(1.0, reach * (1.0 - 0.85 * film), sheltering) * filmed;
    // Near the eye a patch of breeze on a filmed sump is a cat's paw: a dark shiver of
    // ripples a few centimeters long, too fine to draw, not the drawn waves grown twice as
    // steep (from a boat that made the wide water between the wards a choppy lake). There it
    // roughens what the pixel holds (`slope_var` keeps `paw`), and the drawn waves keep their
    // calm; from afar, where those fine ripples are the glitter, as before.
    let paw_near = 1.0 - smoothstep(PAW_NEAR_M, PAW_NEAR_M * 4.0, pixel);
    let paw_drawn = mix(paw, min(paw, 1.0), paw_near * swampy);
    // (And the short waves it does draw there lie lower still under the film: a sump's wide
    // water seen from a boat is a slow, oily heave with the houses in it, not a lake's chop.)
    let tilt = mix(0.2, 1.0, calm) * sqrt(paw_drawn) * (1.0 - SUMP_NEAR_CALM * paw_near * swampy);
    var n = normalize(vec3<f32>(w.normal.x * tilt, w.normal.y, w.normal.z * tilt));
    // Where a drain pours in it froths (and the froth parts the weed).
    var foam = fall.y * (0.55 + 0.45 * value_noise2(wp * 5.0 + vec2<f32>(time_s() * 2.3, 0.0)));
    var vel = water.bodies[bi].wind.zw;
    var bubbles = 0.0;
    var press = 0.0;
    if (water.bodies[bi].look.w > 0.5) {
        let rp = ripple_at(in.rest);
        n = normalize(n + vec3<f32>(-rp.z, 0.0, -rp.w));
        foam += rp.y * 1.6;
        // Foam rides the stirred currents: its streaks follow their swirls.
        let cur = current_at(in.rest);
        vel += cur.xy;
        bubbles = cur.w;
        let trail = trail_at(in.rest);
        foam += trail.x * 1.6;
        bubbles += trail.y;
    }
    // What floats on a sump: weed, scum, oil, litter, pushed aside where the water churns.
    var skin = 1.0;
    if (max(max(sc.x, sc.y), max(sc.z, sc.w)) > 0.0) {
        // (A drain's stream keeps a lane open through the weed a little way out, too.)
        floating_at(wp, sc, wind_dir, exposure, saturate(bubbles * 1.5 + foam + 0.3 * fall.x * fall.x), pixel, gat);
        // A mat or a film holds the short ripples down (oil most of all: the calm, glassy
        // patches of a harbour); the long waves lift it as they pass.
        skin = 1.0 - 0.9 * max(floating.x, floating.z) - 0.5 * floating.y;
    }
    // The fine waves, roughened in gusts, calmed in the lee and the slicks.
    let bd = water.bodies[bi].detail;
    let fine = detail_at(wp, bd.x, bd.yz, footprint(in.rel));
    let gust = g0 * calm;
    // Whitecaps where the waves pinch (the long waves and the fine ones riding them), and the
    // foam the fine ones leave as they break, thinning.
    let jac = in.jac - fine.squeeze * gust;
    foam += saturate((0.55 - jac) * 2.5) * saturate((wind * reach - 4.0) * 0.25);
    foam += fine.foam * saturate(bd.x) * saturate((wind * reach - 5.0) * 0.2) * 0.6;
    // In a strong wind the crests break all over, in patches too small and quick for the waves
    // above to pinch: about 3.84e-6·U^3.41 of the sea is white (Monahan), the breakers drawn
    // out downwind. The wind drags the surface along at about 3% of its speed, so foam streaks
    // run with it.
    let caps = 3.84e-6 * pow(max(wind, 0.0), 3.41);
    if (caps > 0.002) {
        let across = vec2<f32>(-wind_dir.y, wind_dir.x);
        let q = vec2<f32>(dot(wp, wind_dir) * 0.35, dot(wp, across)) - vec2<f32>(time_s() * 0.4, 0.0);
        let breaking = value_noise2(q * 1.7) * 0.6 + value_noise2(q * 4.1 + vec2<f32>(3.1, 7.7)) * 0.4;
        // The noise rarely tops 0.9: a threshold of 1 − 1.5·√caps whitens about `caps` of it.
        let edge = 1.0 - min(1.5 * sqrt(caps), 0.45);
        // A breaker is froth, not a sheet: fine noise tears holes in it.
        let lace = value_noise2(wp * 5.3 + vec2<f32>(time_s() * 0.9, 0.0)) * 0.6
            + value_noise2(wp * 13.0 + vec2<f32>(1.7, time_s() * 1.3)) * 0.4;
        // Waves break at their crests: the white gathers there, thin in the troughs.
        let on_crest = 0.3 + 0.7 * smoothstep(0.45, 0.8, in.crest + fine.squeeze);
        foam += smoothstep(edge, edge + 0.15, breaking) * smoothstep(0.3, 0.6, lace) * on_crest;
        // From a near gale on, the foam the breakers leave is drawn into rows along the wind.
        let rows = value_noise2(vec2<f32>(dot(wp, wind_dir) * 0.06, dot(wp, across) * 1.1));
        foam += smoothstep(0.6, 0.8, rows) * 0.35 * smoothstep(10.0, 16.0, wind);
        vel += wind_dir * wind * 0.03;
    }
    // A boat's churned track drains the fine ripples (its turbulence and the films its bubbles
    // bring up), so it lies glassy for a while after the white has gone: the dark slick wake
    // seen from the air and on radar (Peltzer et al. 1992, Milgram et al. 1993).
    let slick = 1.0 - 0.35 * smoothstep(0.05, 0.5, bubbles) * (1.0 - saturate(foam * 3.0));
    var g = fine.grad * gust * slick * skin;
    // What the pixel can't resolve roughens it: waves faded for being too short to draw, fine
    // waves averaged away by the mips, and ripples under 2 cm.
    var slope_var = w.slope_var * tilt * tilt + (fine.variance * gust * gust + bd.w * calm * calm) * slick * slick * skin * skin;
    slope_var *= paw;
    g *= sqrt(paw_drawn);
    // (What the drawn ripples give up near the eye in a paw, the pixel's roughness takes.)
    slope_var += PAW_SHIVER_MSS * max(paw - paw_drawn, 0.0) * skin * skin;
    let rain_mm = rain_at(in.rest);
    g += rain_gradient(wp, rain_mm, saturate(1.0 - pixel / 0.02), vec2<f32>(0.0));
    // Rain pocks even a sump's filmed, sheltered water (the drops punch through the film): its
    // rings and craters, too small to draw past a few meters, roughen it all over, and its
    // splashes stand up off it in white specks (`rain_rough`, `rain_specks`).
    let pocks = rain_rough(rain_mm, pixel);
    slope_var += pocks;
    // (The rain pocks the glassy water too.)
    rough_cap = max(rough_cap, sqrt(sqrt(pocks)));
    let specks = rain_specks(wp, rain_mm, pixel);
    foam += specks.y;
    let boil = plunge_boil(in.rel);
    foam += boil.x;
    bubbles += boil.x * 0.8;
    g += boil.yz;
    vel += plunge_flow(in.rel);
    // The swamp's still water is alive: rings spread where marsh gas bursts and where a fish
    // or a frog breaks the surface, crossing the houses mirrored in it. (Not under the weed,
    // which holds the ripples down, nor in the breeze's patches, where the wind's own waves
    // hide them.)
    let lively = glass * (1.0 - saturate(floating.x + floating.y));
    if (lively > 0.0) {
        let rises = swamp_rises(wp, pixel);
        g += rises.xy * lively;
        foam += rises.z * lively;
        slope_var += rises.w * lively;
        // (Held to a faint roughening: let the mirror go as rough as the crests' slope says
        // and from a roof each ring was a pale doughnut, as bright on a green film as on the
        // dark water.)
        rough_cap = max(rough_cap, RISE_FAR_ROUGH * sqrt(sqrt(rises.w * lively)));
    }
    n = normalize(n + vec3<f32>(-g.x, 0.0, -g.y));
    // The swash: its own slope where it runs free (the lake's waves have become it), and the
    // foam its bores and run-up tips make.
    if (sw.w > 0.0) {
        let ss = swash_slope(in.rest);
        let flow = swash_flow(in.rest);
        let run = length(flow.xy);
        if (in.tumble.z > 0.0) { tumbling = saturate(in.tumble.z / TUMBLE_FULL_M); }
        // (The white of a curling wave's lip is froth as deep as a tumbling front's, and lit like it:
        // as a film of foam on the face, with the sun behind the wave, it was a wall of wet concrete.)
        tumbling = max(tumbling, saturate(in.curl.y));
        white = in.roll;
        // (The water that shows through its torn foot is full of air, pale and milky: clear,
        // it showed the sea behind the roll, as blue glass.)
        bubbles = max(bubbles, in.roll.z);
        face_pixel = pixel;
        froth_shift = -in.tumble.xy - flow.xy / max(run, TUMBLE_FROM_MS) * FACE_UNFOLD * in.tumble.z;
        // The wind's fine ripples ride it too, flattening out only in the last few centimeters.
        let keep = mix(0.3, 1.0, saturate(sw.depth / 0.15));
        let n_swash = normalize(vec3<f32>(-ss.x - g.x * keep, 1.0, -ss.y - g.y * keep));
        n = normalize(mix(n, n_swash, sw.w));
        // A front the mesh has pushed forward (`tumble_at`) faces as the mesh stands there,
        // not as the cells' ramp does; and it is froth all over. (Its facing comes in over
        // `TUMBLE_FACES_M` of height, slower than its white does: at the foot the push
        // starts within one step of the mesh, and lit by their own facing those triangles
        // stood as a row of teeth along the waterline.)
        if (dot(in.faces, in.faces) > 0.25) {
            let facing = abs(dot(normalize(in.rel), normalize(in.faces)));
            face_pixel = min(footprint(in.rel).across / sqrt(max(facing, 0.03)), pixel);
            // (Under a curling wave's lip the mesh faces down: lit as if it faced up, or the
            // underside is black.)
            let up = vec3<f32>(in.faces.x, mix(in.faces.y, abs(in.faces.y), saturate(in.curl.w * 4.0)), in.faces.z);
            n = normalize(mix(n, normalize(up) + vec3<f32>(-g.x, 0.0, -g.y) * keep, max(smoothstep(0.0, TUMBLE_FACES_M, in.tumble.z), saturate(in.curl.w * 2.0))));
        }
        // The swash's foam is a thin film riding sheets of water centimeters deep: lace
        // and streaks, never a white sheet, however much the bores have churned (a sheet
        // only where it is fresh and thick, which the lake's own breaking draws).
        // What a bore leaves thins fast behind it, from a packed white to open lace.
        let left = mix(foam_left, foam_left * foam_left, 0.8);
        foam += min(left, 0.6) * sw.w * 1.1;
        // Where it is breaking this moment (a bore's front, water thrown on a rock, two
        // sheets meeting) the white is fresh and packed. Behind it the air it drove under
        // is a pale cloud in the water for a couple of seconds, with torn foam over it and
        // not a white sheet: a bore is a white front with green water and lace behind.
        foam += froth.y * 1.3 + smoothstep(0.35, 1.0, froth.x) * 0.28;
        // A bore that drives enough air under leaves white water behind it: the bubbles go
        // on rising for seconds, and what they bring up is foam, packed just behind the
        // front and opening into lace as the cloud under it thins. A tall bore's cells are
        // full of air for meters behind it, a small one's hold a third as much for a
        // stride. (Read from the foam the cells keep, which says only how long ago a front
        // passed and not how hard it broke, a bore a hand high dragged a white carpet over
        // water that had been clear down to the sand.)
        let trail = smoothstep(TRAIL_FROM, TRAIL_FULL, froth.x) * smoothstep(TRAIL_FROM_M, TRAIL_FULL_M, sw.depth);
        if (trail > 0.0) {
            // (Not a carpet: a little way behind the front it has parted into rafts a
            // stride or two wide, with the pale water and a web of lace between them.)
            let parts = fbm2(wp * TRAIL_RAFT + vec2<f32>(time_s() * 0.11, 31.7), 3);
            let rafts = mix(TRAIL_BETWEEN, 1.0, max(smoothstep(0.42, 0.6, parts), smoothstep(TRAIL_WHOLE, 1.0, froth.x)));
            foam += (TRAIL_FOAM * trail * trail + TRAIL_LACE * trail) * rafts;
        }
        // (The cloud is no deeper than the water: a hand's depth of run-up over the sand
        // shows the sand through it, however hard it broke on its way in.)
        bubbles += froth.x * 0.9 * smoothstep(0.03, 0.3, sw.depth);
        // The foam rides the sheet: its pattern is carried and drawn out by the swash's own
        // flow, not left standing while the white slides over it. Where two waves are closing
        // on each other the froth between them is squeezed up into a ridge.
        vel = mix(vel, flow.xy, sw.w);
        press = sw.w * smoothstep(CLASH_FROM_MS, CLASH_FULL_MS, flow.z);
        foam += press * 0.8;
        // Water standing this steep is tumbling, whatever the cells either side say: a
        // bore's face is a white roller down to its toe, and so are the flanks of the ridge
        // two of them throw up, not a wall of clear water.
        // (The mesh's own slope counts too: it holds a narrow ridge wider than the cells
        // do, and its flanks fell on cells that lie flat. From its vertices, not from each
        // triangle's facing, which drew the mesh itself as a grid of white dots.)
        let steep = max(length(ss), in.steep);
        foam += sw.w * smoothstep(STEEP_FROM, STEEP_FULL, steep) * 0.9 + tumbling;
        // A wave curling over is clear water on its face, however steep it stands, and
        // white only along its lip's edge and where the lip's water comes down the face.
        foam = foam * (1.0 - in.curl.x) + in.curl.y * 1.2;
    }
    var color: vec3<f32>;
    // Seen from below when the camera is under the water (at the waterline, where it is).
    if (water.g.rain.z >= 0.0 && (water.g.waterline.x < 0.5 || from_below)) {
        color = shade_underside(in.rel, n, look, in.clip);
    } else {
        // Where the swash runs, the shore's procedural lapping gives way to it.
        color = shade_water(in.rel, n, look, foam, max(in.crest, in.curl.z * CURL_GLOW), in.clip, wind, 0.05, 0.3 * (1.0 - sw.w), vel, slope_var, bubbles, press);
    }
    // The rain's splashes: drops of water thrown up, lit by the grey sky over them (where no
    // weed or froth lies over the water: on a mat they land soft).
    if (specks.x > 0.0) {
        let sky = sky_ambient(vec3<f32>(0.0, 1.0, 0.0)) * PI;
        let lit = pre_expose(RAIN_SPECK_ALBEDO * (sky + water_sun(in.rel) * 0.3) * INV_PI);
        color = mix(color, lit, specks.x * (1.0 - saturate(floating.x + floating.y)) * 0.85);
    }
    return vec4<f32>(color, 1.0);
}

// ---------------------------------------------------------------- flowing water
struct FlowOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) depth: f32,
    @location(2) vel: vec2<f32>,
    @location(3) normal: vec3<f32>,
    // How fast the current turns here (1/s): eddy lines behind stones and along the banks.
    @location(4) shear: f32,
    // White water a creek's ribbon marks itself (`creeks.rs`): the jump below each step.
    @location(5) white: f32,
};

fn flow_load(i: i32, j: i32) -> vec4<f32> {
    let nx = i32(flow.dims.x);
    let nz = i32(flow.dims.y);
    return textureLoad(flow_tex, vec2<i32>(clamp(i, 0, nx - 1), clamp(j, 0, nz - 1)), 0);
}

@vertex
fn vs_flow(@builtin(vertex_index) vid: u32) -> FlowOut {
    let nx = u32(flow.dims.x);
    let i = i32(vid % nx);
    let j = i32(vid / nx);
    let s = flow_load(i, j);
    let cell = flow.origin.w;
    // Dry points were placed on the CPU: continuing the surface into the bank, or under it.
    let y = s.r;
    // Normal from the neighbors' surfaces (dry neighbors count as level with us).
    let l = flow_load(i - 1, j);
    let r = flow_load(i + 1, j);
    let b = flow_load(i, j - 1);
    let t = flow_load(i, j + 1);
    let hl = select(s.r, l.r, l.g > 0.003);
    let hr = select(s.r, r.r, r.g > 0.003);
    let hb = select(s.r, b.r, b.g > 0.003);
    let ht = select(s.r, t.r, t.g > 0.003);
    // Grid axes to world axes: the grid turns with its entity's yaw.
    let c = flow.dims.z;
    let sn = flow.dims.w;
    let turn = mat2x2<f32>(vec2<f32>(c, -sn), vec2<f32>(sn, c));
    var out: FlowOut;
    let gn = vec3<f32>(hl - hr, 2.0 * cell, hb - ht);
    out.normal = normalize(vec3<f32>(turn * gn.xz, gn.y).xzy);
    let along = turn * ((vec2<f32>(f32(i), f32(j)) + 0.5) * cell);
    out.rel = vec3<f32>(flow.origin.x + along.x, flow.origin.y + y, flow.origin.z + along.y);
    out.clip = frame.view_proj * vec4<f32>(out.rel, 1.0);
    out.depth = s.g;
    out.vel = s.ba;
    // The current's curl, from the wet neighbors (dry ones hold no current to shear against).
    let vl = select(s.ba, l.ba, l.g > 0.003);
    let vr = select(s.ba, r.ba, r.g > 0.003);
    let vb = select(s.ba, b.ba, b.g > 0.003);
    let vt = select(s.ba, t.ba, t.g > 0.003);
    out.shear = ((vr.y - vl.y) - (vt.x - vb.x)) / (2.0 * cell);
    // A hydraulic jump: water running faster than a wave can (Froude number near or over 1)
    // brought up short, where it runs into slower, deeper water below a step or a stone. It
    // boils white there (Grant and Mizuyama 1991: a jump below each step of a step-pool creek).
    let squeeze = -((vr.x - vl.x) + (vt.y - vb.y)) / (2.0 * cell);
    let froude = length(s.ba) / sqrt(9.81 * max(s.g, 0.005));
    out.white = smoothstep(0.8, 2.5, squeeze) * smoothstep(0.6, 1.1, froude) * saturate(s.g * 20.0);
    return out;
}

// fbm stretched along the current (`stretch`: its scale along and across) and carried down it
// at a steady 1.2 m/s (at the current's own speed, which differs from place to place, the
// pattern would shear apart more every second).
// The pattern is drawn in two fixed directions, the eighths of a turn either side of the
// current's, and cross-faded: turned to the current itself (which turns from place to place,
// while the world position runs to hundreds of meters) it would smear into zigzags.
fn flow_streaks(wp: vec2<f32>, vel: vec2<f32>, stretch: vec2<f32>, t: f32) -> f32 {
    let turns = atan2(vel.y, vel.x) / (PI / 4.0);
    let k = floor(turns);
    var sum = 0.0;
    for (var i = 0; i < 2; i++) {
        // Each direction's own pattern (the same one either side of the wrap at ±π).
        let bin = (k + f32(i)) - 8.0 * floor((k + f32(i)) / 8.0);
        let a = bin * (PI / 4.0);
        let along = vec2<f32>(cos(a), sin(a));
        let q = vec2<f32>(dot(wp, along), dot(wp, vec2<f32>(-along.y, along.x))) * stretch;
        let w = select(1.0 - (turns - k), turns - k, i == 1);
        sum += w * fbm2(q - vec2<f32>(t * 1.2 * stretch.x, 0.0) + bin * 7.3, 3);
    }
    return sum;
}

@fragment
fn fs_flow(in: FlowOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if (clip_plane_distance(in.rel) < 0.0) { discard; }
    // Where the surface drops more than its width in one cell, and at least half a meter
    // (`FALL_SLOPE`, `FALL_LEAST_DROP`), the water falls free: the curtain (`fs_falls`) draws
    // it, not the grid's steep triangles.
    let face = normalize(cross(dpdx(in.rel), dpdy(in.rel)));
    let tan_fall = max(1.0, 0.5 / flow.origin.w);
    if (abs(face.y) < inverseSqrt(1.0 + tan_fall * tan_fall) * 1.02) { discard; }
    // Triangles touching water are drawn whole: the terrain hides the parts under it, so
    // the waterline follows the ground rather than the grid.
    if (in.depth < 0.0005) { discard; }
    return shade_stream(in, front);
}

// Creeks drawn without simulation (`creeks.rs`): a ribbon along each, carrying the depth and
// current a flow grid would, so they shade as the simulated streams do.
struct CreekIn {
    @location(0) pos_depth: vec4<f32>, // relative to the ribbons' anchor (flow.origin), depth
    @location(1) vel_shear: vec4<f32>, // current x, z (m/s), shear (1/s), meters from the source
    @location(2) normal: vec4<f32>,    // w: white water (0..1)
};

@vertex
fn vs_creek(v: CreekIn) -> FlowOut {
    var out: FlowOut;
    out.rel = flow.origin.xyz + v.pos_depth.xyz;
    out.clip = frame.view_proj * vec4<f32>(out.rel, 1.0);
    out.depth = v.pos_depth.w;
    out.vel = v.vel_shear.xy;
    out.normal = v.normal.xyz;
    out.shear = v.vel_shear.z;
    out.white = v.normal.w;
    return out;
}

@fragment
fn fs_creek(in: FlowOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if (clip_plane_distance(in.rel) < 0.0) { discard; }
    if (in.depth < 0.0005) { discard; }
    return shade_stream(in, front);
}

// Running water's colour: a flow grid's (`fs_flow`) or a creek's ribbon (`fs_creek`).
fn shade_stream(in: FlowOut, front: bool) -> vec4<f32> {
    let look = flow_look();
    let pixel = pixel_footprint(in.rel);
    let speed = length(in.vel);
    stream_bed = 1.0;
    stream_speed = speed;
    stream_depth = in.depth;
    stream_dir = in.vel;
    let wp = tiling_pos(in.rel).xz;
    // Flow-mapped ripples: two copies of the pattern scrolled downstream, cross-faded.
    let t = time_s();
    let phase0 = fract(t * 0.6);
    let phase1 = fract(t * 0.6 + 0.5);
    let shift = in.vel * 1.6 * smoothstep(0.05, 0.3, speed);
    let fp = footprint(in.rel);
    // The ripples' directions follow the wind, not the local current: a direction that turns
    // from place to place would wind the pattern up into fine moiré far from the camera.
    let wind_dir = normalize(frame.wind.xz + vec2<f32>(1e-4, 0.0));
    // The fine waves' tiles turned to the wind here, carried downstream.
    let tiles = water.g.detail2.xy;
    let turn = vec2<f32>(dot(tiles, wind_dir), tiles.x * wind_dir.y - tiles.y * wind_dir.x);
    // A stream's surface rolls in boils and bulges bigger than a breeze's ripples: the tiles
    // drawn 2.5 times larger (slopes kept), livelier where the water runs fast, and patchy.
    let big = 2.5;
    var fp_big = fp;
    fp_big.across = fp.across / big;
    // A stream in spate runs rough and confused: bigger boils, standing waves breaking white.
    let spate = saturate(flow.look.w);
    let lively = (1.0 + speed * 0.5) * gusts(wp - shift * 0.5, wind_dir, 3.0 + speed) * (1.0 + 1.5 * spate);
    let d0 = detail_at((wp - shift * phase0) / big, water.g.detail.z, turn, fp_big);
    let d1 = detail_at((wp - shift * phase1) / big + vec2<f32>(4.7, 1.3), water.g.detail.z, turn, fp_big);
    let wgt = abs(phase0 - 0.5) * 2.0;
    var g = mix(d0.grad, d1.grad, wgt) * lively;
    // The current livens what can be seen; what a pixel can't is the breeze's alone, or
    // fast water would go milky with roughness.
    let slope_var = mix(d0.variance, d1.variance, wgt);
    g += rain_gradient(wp, rain_at(in.rel.xz), saturate(1.0 - pixel / 0.02), in.vel);
    // Rings, wakes and foam from whatever moves through the stream (the interactive field
    // covers streams near the camera too).
    let rp = ripple_at(in.rel.xz);
    g += rp.zw;
    let boil = plunge_boil(in.rel);
    g += boil.yz;
    // Fast shallow water heaps up into standing waves over the stones of its bed, and breaks
    // white on their crests: chop big enough to see from afar, so rapids never mirror the sky
    // as a smooth sheet. The waves stand where the stones are, trembling.
    let rapid = saturate(smoothstep(0.8, 2.6, speed) + 0.7 * spate) * saturate(in.depth * 20.0);
    var crests = 0.0;
    if (rapid > 0.0) {
        // In fixed world axes: turned to the local current (which turns from place to place,
        // while the world position runs to hundreds of meters) the pattern smeared into zigzags.
        let q = wp * 1.3 + vec2<f32>(sin(t * 3.1), cos(t * 2.3)) * 0.05;
        let e = 0.05;
        let h = fbm2(q, 3) / 0.875;
        let dh = vec2<f32>(fbm2(q + vec2<f32>(e, 0.0), 3), fbm2(q + vec2<f32>(0.0, e), 3)) / 0.875 - h;
        let slope = dh * 1.3 / e;
        g += slope * 0.08 * rapid * (1.0 + speed * 0.15);
        crests = smoothstep(0.55, 0.75, h) * rapid;
    }
    let n = normalize(in.normal + vec3<f32>(-g.x, 0.0, -g.y));
    // White water: fast, steep or tumbling. Fast water breaks into streaks and patches of
    // white over its riffles, never a white sheet.
    let steep = 1.0 - in.normal.y;
    let churn = saturate((speed - 1.8) * 0.25) * 0.5 + saturate(steep * 2.5 - 0.3) * 1.3;
    // Even tumbling water is never one white sheet: it rolls down in lumps of froth with
    // darker, glassier water between them, all carried along with the current.
    let l0 = fbm2((wp - shift * phase0) * 1.3, 3);
    let l1 = fbm2((wp - shift * phase1) * 1.3 + vec2<f32>(2.9, 6.1), 3);
    let lumps = smoothstep(0.3, 0.65, mix(l0, l1, wgt) / 0.875);
    // (`shade_water` covers nearly everything in foam from about 0.6: the white water stays
    // under that, so the dark glassy water between its lumps shows.)
    var foam = min(min(churn, 1.0) * mix(0.0, 0.55, lumps) + crests * 0.25 * (1.0 - lumps), 0.55);
    // Where the slack water behind a stone meets the current, the eddy line gathers the foam
    // the riffles above it made into a line trailing downstream, torn into flecks.
    let flecks = smoothstep(0.45, 0.7, flow_streaks(wp, in.vel, vec2<f32>(0.7, 6.0), t) / 0.875);
    foam += smoothstep(0.8, 2.5, abs(in.shear)) * smoothstep(0.2, 0.6, speed) * flecks * 0.45;
    foam *= saturate(in.depth * 30.0);
    // A pool boils round where a fall lands; running water sweeps that froth downstream.
    let running = smoothstep(0.3, 0.8, speed);
    var white = boil.x * (1.0 - running);
    if (running > 0.0) {
        // Swept off the boil it rides the current in lumps with dark water between them, as
        // the stream's own white water does: a flood's big boil swept one flat sheet of froth
        // down its whole channel.
        white += min(plunge_trail(in.rel, in.vel), 1.0) * running * mix(0.05, 0.9, lumps);
    }
    foam += rp.y * 1.2 + white;
    // A creek's steps: the jump at each one's foot boils white, torn into lumps carried off
    // down the pool, and the chute above it runs aerated.
    // Torn into froth and darker gaps, fewer gaps where it boils hardest.
    let raw = mix(l0, l1, wgt) / 0.875;
    var froth = smoothstep(0.55 - 0.35 * in.white, 0.8 - 0.25 * in.white, raw);
    // Froth is bubbles: mottled at a hand's size and drawn out along the current, not one
    // flat sheet of white (fine detail fades out where a pixel spans it).
    let fine_on = 1.0 - smoothstep(0.02, 0.06, pixel);
    if (fine_on > 0.0) {
        let along = normalize(in.vel + vec2<f32>(1e-4, 0.0));
        let across = vec2<f32>(-along.y, along.x);
        let q = vec2<f32>(dot(wp, along) * 2.5, dot(wp, across) * 7.0);
        let qs = vec2<f32>(length(shift), 0.0) * 2.5;
        let m0 = fbm2(q - qs * phase0, 2);
        let m1 = fbm2(q - qs * phase1 + vec2<f32>(3.3, 1.7), 2);
        let mottle = smoothstep(0.25, 0.7, mix(m0, m1, wgt) / 0.75);
        froth *= mix(1.0, mix(0.35, 1.0, mottle), fine_on * (1.0 - 0.5 * in.white));
    }
    foam += in.white * froth * 0.8;
    let lap = 0.5 + 0.5 * sin(t * 1.3 + value_noise2(wp * 0.7) * 6.0);
    foam += (1.0 - smoothstep(0.002, 0.01, in.depth)) * lap * 0.5;
    var color: vec3<f32>;
    if (front) {
        // Streams run shallow over riffles: only the last centimeter fades. Their banks lap
        // white by the stream's own depth (above), not the depth seen through it: a sheet a
        // centimeter or two deep over a slab looks like shoreline all over from here.
        color = shade_water(in.rel, n, look, foam, saturate(steep * 2.0), in.clip, 3.0 + speed, 0.01, 0.0, in.vel, slope_var, 0.0, 0.0);
    } else {
        color = shade_underside(in.rel, n, look, in.clip);
    }
    return vec4<f32>(color, 1.0);
}

// ---------------------------------------------------------------- falling water
// A curtain arcs out over each lip (`FlowSim::lips`) on its free-fall path down to the water or
// ground below, sliding down any rock face it meets on the way (`FlowSim::fall_path`). It leaves the lip as a glassy sheet and breaks up into aerated white streaks as
// it speeds up; the streak pattern rides down with the water, so it stretches as it falls.
struct FallIn {
    @location(0) rel_q: vec4<f32>,       // camera-relative position, m²/s over the lip
    @location(1) normal_frac: vec4<f32>, // outward normal, 0 at the lip .. 1 at the foot
    @location(2) across_side: vec4<f32>, // direction across the curtain, strip edge (-1, 1)
    @location(3) uv_speed: vec4<f32>,    // meters across, seconds since the lip, lip speed
    @location(4) edge: vec4<f32>,        // x 1 on a side where the fall ends (it frays there)
};

struct FallOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) across: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) look: vec4<f32>,        // q, frac, side, lip speed
    @location(5) kind: f32,              // 2 splash clump; 1 spray cloud; -1 spray round a curtain; -2 wet rock under it; under a half a curtain, 0.45 where it slides down rock
    @location(6) edge: f32,              // 1 toward a side where the fall ends
    @location(7) jet: vec3<f32>,         // break-up length L_b (m), drop here (m), lip turbulence
    @location(8) waste: f32,             // what the water carries: 0 clean, else 1 + its waste (`fall_dirt`)
};

@vertex
fn vs_falls(v: FallIn, @builtin(instance_index) layer: u32) -> FallOut {
    var out: FallOut;
    out.rel = v.rel_q.xyz;
    // Curtains, spray and wet rock are built once relative to where the camera was then;
    // spray clouds and splashes are built for this view.
    if (v.uv_speed.w < 0.5) {
        out.rel += water.g.falls.xyz;
    }
    out.uv = v.uv_speed.xy;
    if (layer == 1u) {
        // A falling jet is a body of water, not one sheet: a second sheet of it behind the
        // first, its streaks elsewhere, fills the gaps between the first's (games layer
        // curtain cards the same way, waterfall-research.md). It stands further back as the
        // jet spreads. Only a curtain falling free has one: everything else is dropped.
        if (v.uv_speed.w != 0.0) {
            out.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
            return out;
        }
        out.rel -= v.normal_frac.xyz * (0.08 + 0.3 * v.normal_frac.w);
        out.uv.x += 23.7;
    }
    out.clip = frame.view_proj * vec4<f32>(out.rel, 1.0);
    out.normal = v.normal_frac.xyz;
    out.across = v.across_side.xyz;
    out.waste = 0.0;
    if (v.uv_speed.w < 0.5) {
        // A curtain's across is level: its y carries the waste the water carries
        // (`fall_strip`).
        out.across.y = 0.0;
        out.waste = v.across_side.y;
    }
    out.look = vec4<f32>(v.rel_q.w, v.normal_frac.w, v.across_side.w, v.uv_speed.z);
    out.kind = v.uv_speed.w;
    out.edge = v.edge.x;
    out.jet = v.edge.yzw;
    if (out.kind > 2.5) {
        // The surf's spray, flown on the CPU (`spray.rs`): how far through its flight it is
        // comes with it.
        out.look = vec4<f32>(v.across_side.w, v.normal_frac.w, v.across_side.x, 0.0);
    } else if (out.kind > 1.5) {
        // A splash clump flies on its arc and falls back, over and over (`splash_crown`):
        // thrown at `across_side.xyz` m/s, landing again after `uv_speed.y` seconds, each at
        // its own point of the cycle (`across_side.w`). Its height is v t (1 - t / T), so it
        // falls slower than freely (the air holds its drops back).
        let period = v.uv_speed.y;
        let life = fract(time_s() / period + v.across_side.w);
        let tt = life * period;
        let thrown = v.across_side.xyz;
        out.rel += vec3<f32>(thrown.x * tt, thrown.y * tt * (1.0 - life), thrown.z * tt);
        out.clip = frame.view_proj * vec4<f32>(out.rel, 1.0);
        out.look = vec4<f32>(life, v.normal_frac.w, 0.0, 0.0);
    }
    return out;
}

// How far in from a fall's ragged outer edge a point is, from `side` (-1..1 across its strip)
// and `edge` (1 toward a side where the fall ends): where neighboring strips carry the sheet
// on, |side| itself; at the fall's ends the edge wanders in and out down the rock or the
// fall (fixed in the world: the brink and the rock shape it), so a fall isn't a ruled
// rectangle. Over 1 is past the edge.
fn fall_side(side: f32, edge: f32, rel: vec3<f32>, u: f32) -> f32 {
    let w = tiling_pos(rel);
    let wander = fbm2(vec2<f32>(w.y * 0.55 + u * 0.13, u * 0.31 + 5.1), 3) / 0.875;
    return abs(side) + edge * (wander - 0.4) * 0.8;
}

// Rock a sheet slides down, and the band round it the flow and its splashes keep wet: darker
// (the water fills its pores, Lagarde 2013) and with a film on it that mirrors the sky at a
// glancing look and glints where the water runs over a bump. Drawn under the sheet,
// darkening what is behind (premultiplied: the color added, alpha the darkening).
fn fall_wet(in: FallOut) -> vec4<f32> {
    let w = tiling_pos(in.rel);
    let side = fall_side(in.look.z, in.edge, in.rel, in.uv.x);
    // Ragged at its rim, with streaks of wetter rock where rills run down.
    let rim = fbm2(vec2<f32>(in.uv.x * 0.9, w.y * 0.7), 3) / 0.875;
    let cover = 1.0 - smoothstep(0.45 + 0.25 * rim, 1.0, side);
    if (cover <= 0.01) { discard; }
    let rills = value_noise2(vec2<f32>(in.uv.x * 2.7 + 3.3, w.y * 0.12));
    let wetness = cover * (0.75 + 0.25 * rills);
    // A decal on the rock: only what lies just behind the strip (the rock it stands off) gets
    // wet, never the far side of the gorge seen past an edge.
    let size = vec2<f32>(textureDimensions(scene_color));
    let pix = vec2<i32>(clamp(in.clip.xy, vec2<f32>(0.0), size - 1.0));
    let gap = linear_depth(textureLoad(scene_depth, pix, 0)) - max(view_depth(in.rel), 1e-3);
    let near = 1.0 - smoothstep(0.7, 1.5, gap);
    let alpha = wetness * 0.45 * near;
    if (alpha < 0.004) { discard; }
    let v = -in.rel / max(length(in.rel), 1e-4);
    var n = in.normal;
    // The film ripples as it runs down.
    let t0 = time_s() - in.uv.y;
    let ripple = value_noise2(vec2<f32>(in.uv.x * 6.0, t0 * 9.0)) - 0.5;
    let along = cross(n, in.across);
    n = normalize(n + along * ripple * 0.35 * wetness);
    let n_dot_v = max(dot(n, v), 1e-3);
    let fresnel = 0.02 + 0.98 * pow(1.0 - n_dot_v, 5.0);
    let sky_vis = sky_visibility(in.rel, n);
    let fill = frame.ambient.rgb;
    let refl = pre_expose((sample_env(reflect(-v, n)) - fill) * sky_vis + fill);
    let l = frame.sun_dir.xyz;
    let h = normalize(l + v);
    let n_dot_l = saturate(dot(n, l));
    let a = 0.08 * 0.08;
    let spec = d_ggx(saturate(dot(n, h)), a) * v_smith_ggx_correlated(n_dot_v, max(n_dot_l, 1e-3), a)
        * f_schlick(vec3<f32>(0.02), saturate(dot(l, h))) * n_dot_l;
    let sun = water_sun(in.rel) * shadow_factor(in.rel, n);
    let color = (refl * fresnel + pre_expose(spec * sun)) * wetness * near;
    // The rock behind is fogged already (rock · T + in-scatter): darken only the rock, and
    // fog the film's light as the rock's.
    let fog = surface_fog(in.rel);
    return vec4<f32>(color * fog.transmittance + fog.inscatter * alpha, alpha);
}

// The cloud of spray where a fall lands: a camera-facing puff (corner -1..1 in `normal.xy`,
// radius `normal.z`, density `look.y`, a seed in `uv.x`) billowing up from the pool.
fn fall_mist(in: FallOut) -> vec4<f32> {
    let c = in.normal.xy;
    let r = length(c);
    if (r >= 1.0) { discard; }
    let t = time_s();
    let p = c * 1.6 + vec2<f32>(in.uv.x, 0.0);
    let billow = fbm2(p + vec2<f32>(0.0, -t * 0.45), 4) / 0.9375;
    let wisps = fbm2(p * 2.3 + vec2<f32>(5.3, -t * 0.9), 3) / 0.875;
    // Densest where it boils off the pool, thinning out as it rises and spreads.
    let shape = (1.0 - smoothstep(0.1, 1.0, r)) * (1.0 - 0.8 * smoothstep(-0.1, 0.9, c.y));
    var alpha = shape * smoothstep(0.15, 0.75, billow * 0.65 + wisps * 0.35) * in.look.y;
    // Soft against the rock behind, the pool and the bank.
    let size = vec2<f32>(textureDimensions(scene_color));
    let pix = vec2<i32>(clamp(in.clip.xy, vec2<f32>(0.0), size - 1.0));
    let z_scene = linear_depth(textureLoad(scene_depth, pix, 0));
    alpha *= saturate((z_scene - max(view_depth(in.rel), 1e-3)) / (in.normal.z * 0.35));
    // ...and into the pool's surface, which writes no depth (`edge` holds its height): no
    // cloud under the water, and no hard line where a card meets it.
    alpha *= smoothstep(in.edge - 0.05, in.edge + max(in.normal.z * 0.3, 0.4), in.rel.y);
    if (alpha < 0.003) { discard; }
    // Fine droplets: bright toward the sun, lit by the open sky in front of the cliff.
    let v = -in.rel / max(length(in.rel), 1e-4);
    let l = frame.sun_dir.xyz;
    // Light diffuses through the cloud, so a shadow edge on it is soft, never the shadow
    // map's line drawn across a flat card (the hard dark arc at the falls' foot).
    let sun = water_sun(in.rel) * mix(shadow_factor(in.rel, l), 1.0, 0.55);
    let phase = 0.5 + 1.6 * pow(saturate(dot(-v, l)), 6.0);
    let out_dir = normalize(vec3<f32>(v.x, 0.0, v.z) + vec3<f32>(0.0, 1e-3, 0.0));
    let n = normalize(out_dir + vec3<f32>(0.0, 0.7, 0.0));
    // A dense cloud scatters many times over: the blue of the sky light washes out to grey.
    let sky_in = sky_ambient(n) * sky_visibility(in.rel, n) * PI;
    let sky = mix(sky_in, vec3<f32>(dot(sky_in, vec3<f32>(0.2126, 0.7152, 0.0722))), 0.6);
    let color = apply_fog(pre_expose(0.9 * (sun * phase + sky) * INV_PI), in.rel);
    return vec4<f32>(color * alpha, alpha);
}

// Thrown water right at the eye is a few drops crossing the lens, not the white wall its
// cards add up to there: they thin out over the last meters.
fn spray_near(rel: vec3<f32>) -> f32 {
    return mix(0.25, 1.0, smoothstep(0.8, 3.5, length(rel)));
}

// A clump of white water thrown up where a fall lands (`splash_crown`): a camera-facing card
// (corner -1..1 in `normal.xy`, radius `normal.z`, seed `uv.x`, how far through its flight
// `look.x`, density `look.y`) drawn as lumps of froth torn into drops, spreading as it flies
// and thinning as it falls back.
fn fall_splash(in: FallOut) -> vec4<f32> {
    let life = in.look.x;
    let grow = 0.5 + 0.5 * sqrt(life);
    let c = in.normal.xy / grow;
    let seed = in.uv.x;
    // The surf's spray (`spray.rs`) is water thrown, drawn out along its flight (the card's
    // long way): ligaments, not a puff.
    let flung = in.kind > 2.5;
    var p = c * 2.2 + vec2<f32>(seed, seed * 0.37);
    if (flung) { p = vec2<f32>(c.x * 3.6, c.y * 1.5) + vec2<f32>(seed, seed * 0.37); }
    let wisp = fbm2(p + vec2<f32>(0.0, life * 1.3), 3) / 0.875;
    // A ragged outline, never a disc.
    // (Thrown water is narrower across its flight than its card: a string, not a petal.)
    // (A cluster of fine drops, `look.z`, is as wide as it is long.)
    let r = length(vec2<f32>(c.x * select(1.0, mix(1.45, 1.0, in.look.z), flung), c.y)) + (wisp - 0.5) * select(0.5, 0.85, flung);
    if (r >= 1.0) { discard; }
    let shape = 1.0 - smoothstep(0.0, 1.0, r);
    // Torn froth at first, flying apart into drops: a soft spray, and the drops in it.
    var spray = smoothstep(0.3, 0.8, wisp * 0.5 + shape * 0.6) * (0.55 - 0.3 * life);
    let drops = value_noise2(p * 7.0 + vec2<f32>(seed * 1.7, life * 3.0));
    var beads = smoothstep(0.7, 0.85, drops) * smoothstep(0.0, 0.4, shape) * 0.8;
    if (flung) {
        // Thrown water leaves as a torn sheet, nearly solid, and comes apart into strings
        // of drops on its way: less haze about it than a fall's splash has, more beads.
        let torn = smoothstep(0.5, 0.64, wisp * 0.62 + shape * 0.5) * 0.9;
        spray = mix(torn, spray * 0.6, smoothstep(0.05, 0.4, life));
        beads = smoothstep(0.62 - 0.1 * life, 0.8, drops) * smoothstep(0.0, 0.3, shape) * 0.85;
        // A small bore's front throws no sheet to tear: drops from the first (`look.z`,
        // how fine), with a breath of haze between them so that a cluster a pixel across
        // still shows as a fleck.
        let fine = in.look.z;
        spray = mix(spray, spray * 0.45 + shape * 0.14, fine);
        beads = mix(beads, smoothstep(0.55, 0.75, drops) * smoothstep(0.0, 0.3, shape) * 0.9, fine);
    }
    var alpha = max(spray, beads);
    alpha *= in.look.y * smoothstep(0.0, 0.06, life) * (1.0 - smoothstep(0.7, 1.0, life));
    // Out before the card's own edge: a young clump's ragged outline runs past it, and a big
    // one close to the eye showed the card's straight side.
    alpha *= 1.0 - smoothstep(0.72, 1.0, max(abs(in.normal.x), abs(in.normal.y)));
    if (flung) { alpha *= spray_near(in.rel); }
    // Soft against the rock behind, and gone under the pool's surface (`edge`).
    let size = vec2<f32>(textureDimensions(scene_color));
    let pix = vec2<i32>(clamp(in.clip.xy, vec2<f32>(0.0), size - 1.0));
    let z_scene = linear_depth(textureLoad(scene_depth, pix, 0));
    // (Fine drops skim a sheet of water a hand deep: soft against the sand under it over
    // their own size, not over a clump's.)
    alpha *= saturate((z_scene - max(view_depth(in.rel), 1e-3)) / max(in.normal.z * 0.5, select(0.05, 0.012, flung && in.look.z > 0.3)));
    alpha *= smoothstep(in.edge - 0.03, in.edge + select(0.06, 0.015, flung && in.look.z > 0.3), in.rel.y);
    alpha = min(alpha, 0.95);
    if (alpha < 0.004) { discard; }
    let v = -in.rel / max(length(in.rel), 1e-4);
    // Froth flying in the open is lit by the whole sky over it, not a wall of it.
    let n = normalize(v * 0.4 + vec3<f32>(0.0, 1.0, 0.0));
    // White: light bounces many times among the drops, washing out the sky's blue.
    let lit = froth_light(in.rel, n, v);
    let grey = vec3<f32>(dot(lit, vec3<f32>(0.2126, 0.7152, 0.0722)));
    let color = apply_fog(mix(lit, grey, 0.6) * 1.1, in.rel);
    return vec4<f32>(color * alpha, alpha);
}

// What a drain's stream carries (`FallOut::waste`: 0 clean, else 1 + its waste): its froth
// takes the colour of the waste water, the light it sends back per band (its scatter colour
// times its single-scattering albedo, squared for the many bounces in froth), mostly: rust
// tan off a tannery, grey-beige off a sewer, milky off lime. w is 1 for a dirty stream.
fn fall_dirt(waste: f32) -> vec4<f32> {
    if (waste < 0.5) { return vec4<f32>(1.0, 1.0, 1.0, 0.0); }
    // A dark waste's stream is dark: the tannery's liquor runs brown, not a sunlit pink froth
    // a shade off white. (A pale one, lime wash, stays pale.)
    let tint = mix(vec3<f32>(1.0), waste_colour(waste), POUR_TINT);
    let lum = dot(tint, vec3<f32>(0.2126, 0.7152, 0.0722));
    let shade = mix(POUR_SHADE, 1.0, lum * lum);
    return vec4<f32>(mix(vec3<f32>(lum), tint, 1.0 - POUR_GREY) * shade, 1.0);
}

// The froth a waste's stream throws where it breaks up and plunges, relative to white: its
// liquor's colour and half again (a tannery's froth is tan, not the pale flesh of a lightly
// tinted white; lime's stays near white).
fn pour_froth(waste: f32) -> vec3<f32> {
    let d = fall_dirt(waste).rgb;
    return d * mix(vec3<f32>(1.0), d, 0.5);
}

// The colour of a waste's water (1 + its index, as `FallOut::waste`) relative to white
// froth: its scatter colour's hue times its single-scattering albedo squared.
fn waste_colour(waste: f32) -> vec3<f32> {
    let k = min(u32(max(waste - 0.5, 0.0)), 4u);
    let wa = water.g.waste_absorb[k];
    let ws = water.g.waste_scatter[k].rgb;
    let hue = ws / max(max(ws.r, max(ws.g, ws.b)), 1e-6);
    let albedo = wa.w / max(wa.rgb + wa.w, vec3<f32>(1e-6));
    return hue * albedo * albedo;
}

// A ball of clear water held in the air (`crate::held`), on a camera-facing card: shaded as
// the lump it stands for. It is a lens: what is behind it shows through flipped and small,
// tinted by the water the light crosses; its skin mirrors the sky, most at the rim, and
// glints in the sun. Its outline and its skin heave as it is moved (`look.x`, 0 still .. 1
// thrown about), and it is drawn out along its flight (`across`: the flight's direction on
// the card, and by how much).
// A sheet of water thrown up where two waves meet or a wave runs into rock (`spray.rs`): a
// wall of it standing on the line, whole at its foot, its top torn into fingers, opening in
// holes from the top down as it stretches and coming apart into strings and drops as it
// falls back. `normal.xy`: across it (-1..1 along the line) and up it (0 at its foot, 1 at
// its top); `normal.z` its height now (m); `across.x` half its width (m); `look.x` how far
// through its flight it is.
fn fall_sheet(in: FallOut) -> vec4<f32> {
    let x = in.normal.x;
    let y = in.normal.y;
    let high = in.normal.z;
    let life = in.look.x;
    let seed = in.uv.x;
    let u = x * in.across.x + seed * 3.1;
    let ym = y * high;
    // A tongue thrown higher than it is wide draws in to a point as it climbs, its sides
    // wandering: a card that stayed as wide to its top stood in the air as a plank.
    let slim = saturate((high / max(2.0 * in.across.x, 0.1) - 1.2) / 1.2);
    let side = (fbm2(vec2<f32>(ym * 1.7 + seed * 5.0, seed), 2) / 0.75 - 0.5) * 0.5 * y;
    let xs = (x + side * slim) / (1.0 - 0.55 * slim * pow(y, 0.8));
    // The rim gathers into fingers, longer as it flies.
    let fingers = fbm2(vec2<f32>(u * 4.5, seed + life * 0.7), 3) / 0.875;
    let top = 1.0 - (0.22 + 0.5 * life) * fingers;
    let whole = 1.0 - smoothstep(top - 0.1, top, y);
    // Holes open where it has stretched thinnest: up it, and later.
    let tear = fbm2(vec2<f32>(u * 6.5, ym * 3.2 - life * 1.8 + seed), 3) / 0.875;
    // (And by how far it has been drawn out: water thrown two meters up is strings and
    // drops by then, whatever share of its own height that is.)
    // A tongue is whole only at its root: the upper half of it is strings and drops from
    // the moment it leaves, or it stands in the air as a white spear.
    let thin = saturate(smoothstep(0.1, 1.0, y) * (0.3 + 0.7 * life) + smoothstep(1.0, 3.0, ym) * 0.55
        + slim * smoothstep(0.25, 0.9, y) * 0.45);
    let open = thin * 0.8 - 0.12;
    var alpha = whole * smoothstep(open, open + 0.14, tear);
    // The drops it sheds: off the fingers' ends and out of the holes' rims.
    let drops = value_noise2(vec2<f32>(u * 21.0, ym * 13.0 - life * 4.0) + vec2<f32>(seed, seed * 1.7));
    let shed = smoothstep(0.72 - 0.12 * life, 0.86, drops) * smoothstep(0.25, 0.7, y + 0.4 * life) * 0.8;
    alpha = max(alpha * mix(0.92, 0.6, thin), shed * (1.0 - smoothstep(top + 0.02, top + 0.12, y) * (1.0 - life)));
    // Out at its ends (its neighbours carry the line on), at its foot into the water it
    // stands on, against what stands behind it, and away as it lands.
    alpha *= 1.0 - smoothstep(0.62, 1.0, abs(xs));
    alpha *= smoothstep(in.edge - 0.03, in.edge + 0.1, in.rel.y);
    let size = vec2<f32>(textureDimensions(scene_color));
    let pix = vec2<i32>(clamp(in.clip.xy, vec2<f32>(0.0), size - 1.0));
    let z_scene = linear_depth(textureLoad(scene_depth, pix, 0));
    alpha *= saturate((z_scene - max(view_depth(in.rel), 1e-3)) / 0.15);
    alpha *= in.look.y * smoothstep(0.0, 0.05, life) * (1.0 - smoothstep(0.8, 1.0, life));
    // (A sheet is a card: within a few meters of the eye it is seen to be one, a pane
    // standing in the air. There the clumps it sheds carry the spray alone.)
    alpha *= spray_near(in.rel) * mix(0.12, 1.0, smoothstep(2.5, 6.5, length(in.rel)));
    if (alpha < 0.004) { discard; }
    let v = -in.rel / max(length(in.rel), 1e-4);
    // Lit as froth in the open is (`fall_splash`), a little glassy where it is whole: the
    // unbroken foot of the sheet is water, not yet foam.
    let n = normalize(v * 0.4 + vec3<f32>(0.0, 1.0, 0.0));
    let lit = froth_light(in.rel, n, v);
    let grey = vec3<f32>(dot(lit, vec3<f32>(0.2126, 0.7152, 0.0722)));
    let ridges = 0.86 + 0.28 * fbm2(vec2<f32>(u * 9.0, ym * 2.0 - life * 3.0), 2);
    let color = apply_fog(mix(lit, grey, 0.6) * 1.1 * ridges * mix(0.82, 1.0, thin), in.rel);
    return vec4<f32>(color * alpha, alpha);
}

fn fall_ball(in: FallOut) -> vec4<f32> {
    let wob = in.look.x;
    let seed = in.uv.x;
    let t = time_s();
    // The card is a third wider than the ball, for its lobes.
    var c = in.normal.xy * 1.3;
    let along = dot(c, in.across.xy);
    c -= in.across.xy * along * (in.across.z / (1.0 + in.across.z));
    let ang = atan2(c.y, c.x);
    let lobes = sin(ang * 2.0 + t * 1.7 + seed) * 0.5 + sin(ang * 3.0 - t * 2.6 + seed * 1.7) * 0.32
        + sin(ang * 5.0 + t * 3.9 + seed * 0.6) * 0.18;
    let rim = 1.0 + wob * 0.14 * lobes;
    let d = length(c) / rim;
    if (d >= 1.0) { discard; }
    let z = sqrt(1.0 - d * d);
    let r_m = in.normal.z / 1.3;
    let v = -in.rel / max(length(in.rel), 1e-4);
    let right = normalize((frame.inv_view * vec4<f32>(1.0, 0.0, 0.0, 0.0)).xyz);
    let up = normalize((frame.inv_view * vec4<f32>(0.0, 1.0, 0.0, 0.0)).xyz);
    let back = normalize(cross(right, up));
    // Its skin heaves: slow swells run over it.
    let rip = wob * 0.2 * vec2<f32>(
        sin(c.y * 7.0 + t * 4.1 + seed) + 0.6 * sin(c.x * 11.0 - t * 5.3 + seed * 2.3),
        cos(c.x * 6.0 - t * 3.3 + seed * 2.0) + 0.6 * cos(c.y * 9.0 + t * 4.7 + seed));
    let nv = normalize(vec3<f32>(c / rim + rip * z, z));
    let n = normalize(right * nv.x + up * nv.y + back * nv.z);
    // Behind what stands before it, and gone into the water it lands in (`edge`).
    let size = vec2<f32>(textureDimensions(scene_color));
    let frag_uv = in.clip.xy / size;
    let pix = vec2<i32>(clamp(in.clip.xy, vec2<f32>(0.0), size - 1.0));
    let z_scene = linear_depth(textureLoad(scene_depth, pix, 0));
    let z_front = max(view_depth(in.rel) - z * r_m, 1e-3);
    var alpha = saturate((z_scene - z_front) / 0.06) * smoothstep(1.0, 0.94, d);
    alpha *= smoothstep(in.edge - 0.02, in.edge + 0.1, in.rel.y);
    if (alpha < 0.004) { discard; }
    // Through it: the view about its middle, flipped and shrunk, bent hardest near the rim.
    let center = in.rel - (right * in.normal.x + up * in.normal.y) * in.normal.z;
    let cc = frame.view_proj * vec4<f32>(center, 1.0);
    let uv_c = vec2<f32>(cc.x / cc.w * 0.5 + 0.5, 0.5 - cc.y / cc.w * 0.5);
    var uv = clamp(uv_c - (frag_uv - uv_c) * (0.5 + 0.4 * d * d) + rip * 0.012,
        vec2<f32>(0.001), vec2<f32>(0.999));
    // Never what stands in front of the ball.
    if (linear_depth(textureLoad(scene_depth, vec2<i32>(uv * size), 0)) < z_front) { uv = frag_uv; }
    let behind = textureSampleLevel(scene_color, linear_clamp, uv, 0.0).rgb;
    let thick = 2.0 * z * r_m;
    // Sea water, and a good deal less clear than the sea's own (a ball of that is as good
    // as glass, and takes the colour of whatever stands behind it: over pale sand it read
    // as a cream balloon): red goes first, then green.
    let tr = exp(-vec3<f32>(0.85, 0.2, 0.12) * thick);
    let l = frame.sun_dir.xyz;
    let sun = water_sun(in.rel) * mix(shadow_factor(in.rel, n), 1.0, 0.3);
    // The light it scatters inside, brightest looking toward the sun through it.
    let toward = pow(saturate(dot(-v, l)), 3.0);
    let sky = sky_ambient(vec3<f32>(0.0, 1.0, 0.0)) * PI;
    let inside = pre_expose((sun * (0.35 + 1.4 * toward) + sky) * INV_PI * vec3<f32>(0.2, 0.72, 0.84))
        * (1.0 - exp(-0.22 * thick));
    // Its skin: the sky mirrored, and the sun's glint.
    let n_dot_v = saturate(dot(n, v));
    let f = 0.02 + 0.98 * pow(1.0 - n_dot_v, 5.0);
    let r = reflect(-v, n);
    let refl = pre_expose(sample_env(r));
    let h = normalize(l + v);
    let a = 0.05;
    let n_dot_l = saturate(dot(n, l));
    let spec = d_ggx(saturate(dot(n, h)), a) * v_smith_ggx_correlated(max(n_dot_v, 1e-3), max(n_dot_l, 1e-3), a)
        * f_schlick(vec3<f32>(0.02), saturate(dot(l, h))) * n_dot_l;
    // The sunlight it gathers to a bright crescent on its far side.
    let far = saturate(dot(n, -normalize(l - v * dot(l, v) + vec3<f32>(1e-4))));
    let gathered = pre_expose(sun * INV_PI) * pow(far, 6.0) * smoothstep(0.35, 0.8, d) * 0.5
        * vec3<f32>(0.7, 0.95, 1.0);
    let color = behind * tr * (1.0 - f) + inside + gathered + refl * f + pre_expose(spec * sun);
    return vec4<f32>(color * alpha, alpha);
}

// Streaks of the curtain at `u` meters across for water that left the lip at time `t0`:
// fingers about a meter apart that come and go as the flow over the lip pulses, with finer
// threads in them (`fine` fades those out where a pixel is wider than a thread), 0..1.
fn fall_streaks(u: f32, t0: f32, fine: f32) -> f32 {
    let broad = fbm2(vec2<f32>(u * 1.6, t0 * 2.2), 3) / 0.875;
    let mid = value_noise2(vec2<f32>(u * 5.0 + 11.3, t0 * 5.0));
    let thread = value_noise2(vec2<f32>(u * 17.0 + 3.7, t0 * 11.0));
    let raw = broad * 0.6 + mid * 0.4;
    return smoothstep(0.25, 0.75, mix(raw, raw * 0.7 + thread * 0.3, fine));
}

// How broken up a free-falling jet is (`jet`: its break-up length L_b, how far it has fallen
// here, its turbulence): compact and glassy at first, its aeration growing from about 0.3 L_b
// to broken clumps and spray by L_b (L_b = 6 q^0.32, Horeni 1956; rectangular jets break up
// at 0.5-3 L_b, Castillo et al.), 0..1. A tall fall of little water is white nearly all the
// way down; a thick nappe stays glassy and green for meters.
fn fall_broken(jet: vec3<f32>) -> f32 {
    return smoothstep(0.3, 1.0, max(jet.y, 0.0) / max(jet.x, 0.1));
}

// How rough the water leaving the lip is, 0 a smooth spill .. 1 rapids over rough rock: its
// surface is torn white from the brink on.
fn fall_rough(jet: vec3<f32>) -> f32 {
    return saturate((jet.z - 0.02) / 0.13);
}

// Aerated water lit like froth: the sun wrapping round it and glowing through it with the
// sun behind, and the sky over it.
fn froth_light(rel: vec3<f32>, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let l = frame.sun_dir.xyz;
    let sun = water_sun(rel);
    let shadow = shadow_factor(rel, n);
    // Light bounces many times inside froth: the sky's blue washes out toward grey-white.
    let sky = sky_ambient(n) * sky_visibility(rel, n) * PI;
    let up = mix(sky, vec3<f32>(dot(sky, vec3<f32>(0.2126, 0.7152, 0.0722))), 0.5);
    let wrap = saturate(dot(n, l) * 0.6 + 0.4);
    let through = pow(saturate(dot(-v, l)), 4.0) * 0.8;
    return pre_expose(0.9 * (sun * shadow * (wrap + through) + up) * INV_PI);
}

// The aerated water and spray round a falling core: none over the brink, then, as the jet
// breaks up, white clumps streaming down with it, frayed into drops at their edges, and a
// haze of fine spray between them that thickens toward the foot. Seen edge-on it is
// thicker (the look passes through more of it).
fn fall_shell(in: FallOut) -> vec4<f32> {
    // A drain's stream falls a hand's height: no envelope of spray round it.
    if (in.waste > 0.5) { discard; }
    let q = in.look.x;
    let frac = in.look.y;
    let tau = in.uv.y;
    let u = in.uv.x;
    let v = -in.rel / max(length(in.rel), 1e-4);
    let broken = max(fall_broken(in.jet), fall_rough(in.jet) * 0.35 * smoothstep(0.05, 0.4, tau));
    if (broken < 0.01) { discard; }
    let t0 = time_s() - tau;
    let fine = saturate(1.5 - footprint(in.rel).across * 40.0);
    let body = saturate(q * 6.0 + 0.2);
    // A heavy flow (a flood over the brink, past a metre and a half per meter of lip) throws a
    // spray envelope as dense as its body: white water through, not a veil round it.
    let heavy = fall_heavy(q);
    // Clumps stretch as the water speeds up: the pattern rides with it (time since the lip).
    let clumps = fbm2(vec2<f32>(u * 1.9, t0 * 4.2), 4) / 0.9375;
    let drops = value_noise2(vec2<f32>(u * 21.0 + 4.1, t0 * 27.0));
    // Fine spray hangs thickest low down, where the clumps have shed most of it.
    let haze = 0.05 + 0.3 * frac * frac + 0.3 * heavy;
    var alpha = smoothstep(0.42, 0.78, clumps) * 0.7 + haze * smoothstep(0.2, 0.6, clumps);
    alpha = max(alpha, fine * 0.35 * smoothstep(0.6, 0.95, drops) * smoothstep(0.3, 0.6, clumps));
    let n_dot_v = abs(dot(in.normal, v));
    alpha *= broken * body * mix(1.5, 0.75, n_dot_v) * (1.0 + 0.8 * heavy);
    // Frayed at the sides, ragged where the fall ends.
    alpha *= 1.0 - smoothstep(0.3, 1.0, fall_side(in.look.z, in.edge, in.rel, u) + (clumps - 0.5) * 0.6);
    // Soft against the rock behind and the pool below.
    let size = vec2<f32>(textureDimensions(scene_color));
    let pix = vec2<i32>(clamp(in.clip.xy, vec2<f32>(0.0), size - 1.0));
    let z_scene = linear_depth(textureLoad(scene_depth, pix, 0));
    alpha *= saturate((z_scene - max(view_depth(in.rel), 1e-3)) / mix(0.6, POUR_SOFT_M, step(0.5, in.waste)));
    alpha = min(alpha, mix(0.92, 0.97, heavy));
    if (alpha < 0.004) { discard; }
    var n = in.normal;
    if (dot(n, v) < 0.0) { n = -n; }
    let color = apply_fog(froth_light(in.rel, n, v) * (0.75 + 0.35 * clumps + 0.2 * heavy) * pour_froth(in.waste), in.rel);
    return vec4<f32>(color * alpha, alpha);
}

// How heavy a curtain's flow is, 0 at a river's usual 0.6 m²/s per meter of lip or less, 1 at
// a flood's 1.8 (`crate::freshet`): the more water, the denser and whiter it falls.
fn fall_heavy(q: f32) -> f32 {
    return smoothstep(0.6, 1.8, q);
}

@fragment
fn fs_falls(in: FallOut) -> @location(0) vec4<f32> {
    if (in.kind > 4.5) { return fall_sheet(in); }
    if (in.kind > 3.5) { return fall_ball(in); }
    if (in.kind > 1.5) { return fall_splash(in); }
    if (in.kind > 0.5) { return fall_mist(in); }
    if (in.kind < -1.5) { return fall_wet(in); }
    if (in.kind < -0.5) { return fall_shell(in); }
    // No lip is level: the water gathers into tongues where the rock dips and runs thin
    // between them (the pattern is fixed to the rock, `u` being meters across in the world).
    let gather = value_noise2(vec2<f32>(in.uv.x * 0.45, 3.7)) * 0.65
        + value_noise2(vec2<f32>(in.uv.x * 1.3, 9.1)) * 0.35;
    let tongue = smoothstep(0.3, 0.7, gather);
    let q = in.look.x * mix(0.4, 1.5, tongue);
    let frac = in.look.y;
    let side = in.look.z;
    let tau = in.uv.y;
    let u = in.uv.x;
    let dist = length(in.rel);
    let v = -in.rel / max(dist, 1e-4);
    // The pattern belongs to the water: what is here now left the lip `tau` seconds ago.
    let t0 = time_s() - tau;
    let fine = saturate(1.5 - footprint(in.rel).across * 40.0);
    let s = fall_streaks(u, t0, fine);
    let s_du = fall_streaks(u + 0.03, t0, fine);
    let s_dt = fall_streaks(u, t0 + 0.02, fine);
    // Glassy as it rolls over the lip, white with air a few tenths of a second later. From
    // behind or below, the churned water under the tongue shows.
    let front = dot(in.normal, v) >= 0.0;
    // Past its break-up length the core is no longer a sheet but clumps of white water.
    let broken = fall_broken(in.jet);
    // A rough lip's surface is torn white within tenths of a second; a smooth spill's
    // fingers stay glassy until the jet itself breaks up.
    let rough = fall_rough(in.jet);
    let torn = smoothstep(0.03, 0.22, tau + (s - 0.5) * 0.1) * mix(0.25, 1.0, rough);
    var aerated = max(torn, select(0.6, 0.0, front));
    aerated = max(aerated, broken);
    // Sliding down rock (`ROCK_KIND`), the sheet tumbles over every bump: white in its
    // streaks, glassier between them.
    let rock = saturate(in.kind / 0.45);
    aerated = max(aerated, rock * mix(0.45, 0.9, s));

    // Coverage: a thick flow stays a closed sheet; lower down and at its edges it frays into
    // fingers with the rock showing between them, and thin threads are see-through.
    let body = saturate(q * 8.0 + 0.15);
    // Over rock the sheet thins into a lace of rivulets from the start, the wet rock showing
    // dark between them.
    let gaps = max(smoothstep(0.1, 1.0, frac) * 0.45 * (1.2 - body * 0.4), rock * (0.3 + 0.15 * frac));
    // Falling free, the fingers tear into packets of water lower down (the pattern rides with
    // the water, so they stretch as it speeds up), each fraying at its edges into spray, and a
    // thin haze of drops hangs between them. A thick flow and a sheet sliding down rock stay
    // whole.
    // (From afar the torn packets blur together with the spray: the fall reads whole.)
    let tear = max(smoothstep(0.15, 0.9, frac) * 0.5, broken) * (1.0 - rock * 0.7) * mix(0.35, 1.0, fine);
    let packets = fbm2(vec2<f32>(u * 3.1 + 7.7, t0 * 7.0), 3) / 0.875;
    let edge = 0.2 + 0.3 * tear;
    var alpha = smoothstep(gaps, gaps + edge, s - (1.0 - packets) * 0.35 * tear * (1.3 - body * 0.7)) * body
        * (0.7 + 0.3 * smoothstep(0.2, 0.7, s));
    let drops = value_noise2(vec2<f32>(u * 23.0 + 1.9, t0 * 31.0));
    alpha = max(alpha, tear * body * 0.3 * smoothstep(0.35, 0.95, drops) * smoothstep(0.1, 0.5, s));
    // From afar those drops blur into a veil across the gaps.
    alpha = max(alpha, (1.0 - fine) * body * 0.4 * smoothstep(0.15, 0.9, frac) * smoothstep(0.0, 0.35, s));
    // Ragged where the fall ends at its sides (threads of it stray past that edge), and
    // fading in where the water comes up to the brink.
    let edge_x = fall_side(side, in.edge, in.rel, u);
    var keep = (1.0 - smoothstep(0.6, 1.0, edge_x + (s - 0.5) * 0.4))
        * (1.0 - smoothstep(0.08, 0.3, -tau * in.look.w));
    alpha *= keep;
    // Sheets from neighboring lips overlap where they spread over rock: each is a thin film
    // there, so together they still read as one lacy veil and not an opaque white slab.
    alpha *= mix(1.0, 0.55, rock);
    // Between the tongues the flow is thinner and streakier, still water.
    alpha *= mix(0.35 + 0.6 * smoothstep(0.3, 0.8, s), 1.0, tongue);
    // The aerated core: past its glassy first tenths of a second a falling jet is white
    // water, opaque in its middle and eroded only at its edges (a jet loses its solid core
    // past L_b = 6 q^0.32, yet its body stays dense; games draw it as an opaque, masked
    // white sheet, waterfall-research.md). Thin threads were all the showcase falls showed.
    let whitens = max(smoothstep(0.15, 0.8, max(in.jet.y, 0.0) / max(in.jet.x, 0.1)), rough * smoothstep(0.08, 0.35, tau));
    let heavy = fall_heavy(in.look.x);
    let core = body * whitens * (1.0 - rock * 0.45)
        * (1.0 - smoothstep(0.3 + 0.35 * heavy, 0.85 + 0.1 * heavy, edge_x + (s - 0.5) * 0.3))
        * mix(mix(0.7, 1.0, tongue), 1.0, heavy)
        * (1.0 - smoothstep(0.08, 0.3, -tau * in.look.w));
    alpha = max(alpha, core * smoothstep(0.12, 0.45, s * 0.7 + packets * 0.3) * 0.95);
    // ...and white with air.
    aerated = max(aerated, core * 0.9);
    // Soft where it meets the rock behind it and the pool it lands in.
    let size = vec2<f32>(textureDimensions(scene_color));
    let pix = vec2<i32>(clamp(in.clip.xy, vec2<f32>(0.0), size - 1.0));
    let z_scene = linear_depth(textureLoad(scene_depth, pix, 0));
    let z_frag = max(view_depth(in.rel), 1e-3);
    // (A sheet on the rock lies a few centimeters off it: soft over far less.)
    // (Free falling, over 15 cm: a curtain a hand's width off the cliff is still a full
    // curtain, not half see-through as with a fade over half a meter.)
    // (A drain's stream pours a hand's width off the hull: soft over a couple of
    // centimeters, or the wall behind it fades it away.)
    let soft = mix(mix(0.15, 0.03, rock), POUR_SOFT_M, step(0.5, in.waste));
    keep *= saturate((z_scene - z_frag) / soft);
    alpha *= saturate((z_scene - z_frag) / soft);
    let stray = in.edge * smoothstep(0.75, 1.0, edge_x) * (1.0 - smoothstep(0.88, 1.0, abs(side)));
    alpha = max(alpha, stray * body * 0.7 * smoothstep(0.62, 0.9, s) * saturate((z_scene - z_frag) / 0.03));
    // Where it plunges in, the curtain vanishes into its own splash and boil, raggedly: the
    // water writes no depth to fade it against, and a ruled line there reads as a sheet
    // stopping short in the air.
    if (rock < 0.5) {
        alpha *= 1.0 - 0.75 * smoothstep(0.88, 1.0, frac + (s - 0.5) * 0.12 + (packets - 0.5) * 0.06);
    }
    // A drain's short stream: into the water over its last third (it lands in its own boil,
    // and the wavy surface would show a ruled foot).
    alpha *= 1.0 - step(0.5, in.waste) * smoothstep(0.6, 1.0, frac + (s - 0.5) * 0.25);
    if (alpha < 0.004) { discard; }

    // Streak relief: each finger is rounded across, and the surges in it ripple the tongue.
    // Lit from the side we see: the outer face, or the cliff side and underside from behind.
    let along = cross(in.normal, in.across);
    var n = normalize(in.normal + in.across * (s - s_du) * 6.0 + along * (s - s_dt) * 4.0);
    if (!front) { n = -n; }
    let n_dot_v = max(dot(n, v), 1e-3);

    // Light: sun (wrapping round, and glowing through the froth with the sun behind it),
    // sky, and glints off the wet surface.
    let l = frame.sun_dir.xyz;
    let sun = water_sun(in.rel);
    let shadow = shadow_factor(in.rel, n);
    let sky_vis = sky_visibility(in.rel, n);
    let up = sky_ambient(n) * sky_vis * PI;
    let wrap = saturate(dot(n, l) * 0.6 + 0.4);
    let through = pow(saturate(dot(-v, l)), 4.0) * 0.8;
    let froth = pre_expose(0.9 * (sun * shadow * (wrap + through) + up) * INV_PI) * flood_froth();

    // The glassy tongue: what is behind it, bent and dimmed by the water it passes through
    // (a long way at a glancing look, where the stirred water's own color takes over), plus
    // the sky in it.
    let nv = (frame.view * vec4<f32>(n, 0.0)).xyz;
    let uv = clamp(in.clip.xy / size + vec2<f32>(nv.x, -nv.y) * 0.04, vec2<f32>(0.0), vec2<f32>(0.999));
    let behind = textureSampleLevel(scene_color, linear_clamp, uv, 0.0).rgb;
    let thick = clamp(q / max(in.look.w, 0.3), 0.01, 0.5);
    let path = thick / max(n_dot_v, 0.05);
    let tint = exp(-vec3<f32>(0.5, 0.11, 0.08) * path * 6.0 - path * 5.0);
    // Stirred water seen through a thick nappe: the green of a deep river (fine sediment and
    // the water's own red absorption), greyer through a thin film.
    // In a flood it is the brown of the silt it carries (`plume.w`; `froth` is beige then).
    let stirred_clear = mix(vec3<f32>(0.3, 0.38, 0.36), vec3<f32>(0.1, 0.4, 0.29), saturate(thick * 4.0));
    let stirred = froth * mix(stirred_clear, vec3<f32>(0.62, 0.5, 0.36), saturate(water.g.plume.w));
    // From below (its underside) it reflects the dark water and rock under it, not the sky.
    let fresnel = (0.02 + 0.98 * pow(1.0 - n_dot_v, 5.0)) * select(0.2, 1.0, front);
    let r = reflect(-v, n);
    let fill = frame.ambient.rgb;
    let refl = pre_expose((sample_env(r) - fill) * sky_vis + fill);
    let glass = (behind * tint + stirred * (1.0 - tint)) * (1.0 - fresnel) + refl * fresnel;

    let h = normalize(l + v);
    let n_dot_l = saturate(dot(n, l));
    let a = 0.12 * 0.12;
    let spec = d_ggx(saturate(dot(n, h)), a) * v_smith_ggx_correlated(n_dot_v, max(n_dot_l, 1e-3), a)
        * f_schlick(vec3<f32>(0.02), saturate(dot(l, h))) * n_dot_l;
    let glint = pre_expose(spec * sun * shadow) * (0.3 + 0.7 * s);

    // A drain's stream is its waste: its froth that colour, and through the glassy water
    // nothing behind shows (`fall_dirt`).
    let dirt = fall_dirt(in.waste);
    let murky = mix(glass, froth * waste_colour(in.waste) * POUR_MURK, 0.9 * dirt.w);
    // (Waste water is less froth than a clean stream torn white: it runs as a rope of its
    // own colour, frothing in streaks.)
    // (A dark liquor more so: it runs glassy brown; lime wash stays a milky froth.)
    let dark = saturate(1.5 * (1.0 - dot(dirt.rgb, vec3<f32>(0.2126, 0.7152, 0.0722))));
    aerated *= 1.0 - POUR_GLASSY * dirt.w * dark;
    // Denser froth is whiter; thin threads let a little of the water's own color through.
    var color = mix(murky, froth * dirt.rgb * (0.7 + 0.45 * s + 0.25 * heavy), aerated) + glint;
    // Over the lip the tongue is unbroken: `glass` already lets what's behind show through.
    alpha = mix(max(alpha, body * keep), alpha, aerated);
    color = apply_fog(color, in.rel);
    return vec4<f32>(color * alpha, alpha);
}

// ---------------------------------------------------------------- the jets' aerated bodies
// A falling jet is a body of water, not a sheet: past its brink it tears into clumps of white
// water that stream down with it, spreading as they fall (the jet's turbulent spread and,
// once broken up, the spray thrown off its clumps; `jet_spread`). Each stretch of a jet
// (`FallSeg`) carries up to BODY_PER_SEG clumps; where each is follows from a seed and the
// time alone, so nothing is simulated. A clump rides from the stretch's top to its bottom
// along the jet's path (a cubic through both ends and their velocities, exact for a free
// fall), past both ends by a quarter, fading in and out over that overlap so the stretches
// join seamlessly. It is drawn as a camera-facing card stretched along its velocity (the
// motion blur of a falling clump), lit as froth.
struct BodyIn {
    @location(0) p0: vec4<f32>,
    @location(1) p1: vec4<f32>,
    @location(2) v0: vec4<f32>,
    @location(3) v1: vec4<f32>,
    @location(4) across: vec4<f32>,
    @location(5) shape: vec4<f32>,
    @location(6) misc: vec4<f32>,
    @location(7) foot: vec4<f32>,
};

struct BodyClumpOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) corner: vec2<f32>,      // -1..1 across, along the card
    @location(2) look: vec4<f32>,        // density, radius (m), seed, how stretched (length / width)
    @location(3) light: vec4<f32>,       // across axis xyz, self-shadow
    @location(4) foot: f32,              // the pool's height: no clump under it
    @location(5) waste: f32,             // what the water carries (`fall_dirt`)
};

fn fall_hash(x: f32) -> f32 {
    return fract(sin(x * 12.9898) * 43758.547);
}

// Clumps are drawn in full out to this distance, meters; further out fewer, larger ones
// (the same cover). As `BODY_LOD_M` in mod.rs.
const BODY_LOD_M: f32 = 45.0;
const BODY_PER_SEG: u32 = 64u;

@vertex
fn vs_fall_body(s: BodyIn, @builtin(vertex_index) vid: u32) -> BodyClumpOut {
    var out: BodyClumpOut;
    out.clip = vec4<f32>(0.0, 0.0, -1.0, 1.0);
    let k = vid / 6u;
    let shift = water.g.falls.xyz;
    let mid = 0.5 * (s.p0.xyz + s.p1.xyz) + shift;
    // Thinned for distance when built (`thin_body`), and further as the camera goes away.
    let lod = min(clamp(BODY_LOD_M / max(length(mid), 1.0), 0.2, 1.0) / max(s.foot.w, 0.01), 1.0);
    let count = s.misc.z * lod;
    if (f32(k) >= ceil(count)) { return out; }
    let seed = s.foot.y + f32(k) * 7.13;
    let h0 = fall_hash(seed);
    let h1 = fall_hash(seed + 1.37);
    let h2 = fall_hash(seed + 2.71);
    let h3 = fall_hash(seed + 3.97);
    let h4 = fall_hash(seed + 5.23);
    let h5 = fall_hash(seed + 6.61);
    let h6 = fall_hash(seed + 8.11);
    let dt = max(s.p1.w - s.p0.w, 1e-3);
    // From a quarter before the top to a quarter past the bottom, at the water's own pace.
    let phase = fract(time_s() / (1.5 * dt) + h0);
    let x = -0.25 + 1.5 * phase;
    let fade = saturate((x + 0.25) / 0.5) * saturate((1.25 - x) / 0.5);
    // Hermite through both ends: a parabola, as the jet falls free.
    let x2 = x * x;
    let x3 = x2 * x;
    let m0 = s.v0.xyz * dt;
    let m1 = s.v1.xyz * dt;
    var pos = (2.0 * x3 - 3.0 * x2 + 1.0) * s.p0.xyz + (x3 - 2.0 * x2 + x) * m0
        + (-2.0 * x3 + 3.0 * x2) * s.p1.xyz + (x3 - x2) * m1;
    let vel = ((6.0 * x2 - 6.0 * x) * s.p0.xyz + (3.0 * x2 - 4.0 * x + 1.0) * m0
        + (-6.0 * x2 + 6.0 * x) * s.p1.xyz + (3.0 * x2 - 2.0 * x) * m1) / dt;
    let xc = saturate(x);
    let half = mix(s.shape.x, s.shape.y, xc);
    let reach = mix(s.shape.z, s.shape.w, xc);
    let drop = mix(s.misc.x, s.misc.y, x);
    // (Its y carries the waste, `body_segment`: across is level.)
    let across = vec3<f32>(s.across.x, 0.0, s.across.z);
    out.waste = s.across.y;
    let speed = max(length(vel), 0.1);
    let dir = vel / speed;
    let normal = normalize(cross(across, dir) + vec3<f32>(0.0, 1e-4, 0.0));
    let flags = u32(s.foot.z + 0.5);
    let on_rock = (flags & 1u) != 0u;
    // Across the sheet, frayed where the fall ends (fewer clumps strayed past its edge);
    // in and out of it, thickest in the middle (a sum of three is near a bell).
    var u = h1 * 2.0 - 1.0;
    let open = select(0.0, 1.0, (u < 0.0 && (flags & 2u) != 0u) || (u > 0.0 && (flags & 4u) != 0u));
    var o = (h2 + h3 + h4) / 1.5 - 1.0;
    // On rock the white water tumbles over the sheet, never into the rock.
    if (on_rock) { o = abs(o) * 0.6; }
    // A fifth of them are drops and small clumps flung out of the jet: a ragged halo of
    // spray round its body, not a slab with a ruled surface.
    let flung = select(1.0, 1.8 + 1.2 * h6, h6 > 0.8);
    // Each clump wanders a little as it falls (the jet's eddies).
    let wobble = time_s() * 0.9 + h5 * 6.28;
    pos += across * (u * (half + reach * 0.8 * flung) + sin(wobble) * reach * 0.15)
        + normal * (o * reach * flung + cos(wobble * 1.3) * reach * 0.1);
    let rel = pos + shift;
    // How broken up the jet is here, and how many clumps its turbulence tears off the surface
    // before that.
    let lb = max(s.v1.w, 0.1);
    let broken = smoothstep(0.3, 1.0, drop / lb);
    let torn = min(s.across.w * 3.0, 0.5);
    var density = fade * mix(torn, 1.0, broken) * (1.0 - open * smoothstep(0.6, 1.0, abs(u)) * 0.7);
    // Clumps behind the jet's core, seen through it once it is white, are hidden by it.
    let to_eye = -rel / max(length(rel), 1e-3);
    let behind = select(0.0, 1.0, o * dot(normal, to_eye) < 0.0) * (1.0 - smoothstep(0.0, 0.4, abs(o)) * 0.5);
    density *= 1.0 - behind * broken * 0.85;
    // A thin trickle is a few threads.
    density *= saturate(s.v0.w * 6.0 + 0.2) * select(1.0, 0.7, on_rock);
    // Clumps grow as the jet breaks up and falls; fewer, larger ones far off.
    let r = clamp(0.05 + 0.035 * sqrt(max(drop, 0.0)) * (0.5 + broken), 0.04, 1.0)
        * (0.7 + 0.6 * h5) * s.misc.w * inverseSqrt(lod) * select(1.0, 0.6, flung > 1.0);
    density *= select(1.0, 0.6, flung > 1.0);
    if (density < 0.01) { return out; }
    // Stretched along the velocity on screen (the motion blur of a 50th of a second).
    let side = normalize(cross(dir, to_eye) + vec3<f32>(1e-4, 0.0, 0.0));
    let up = normalize(cross(to_eye, side));
    let len = r + speed * 0.02;
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    );
    let c = corners[vid % 6u];
    out.rel = rel + side * (c.x * r) + up * (c.y * len);
    out.clip = frame.view_proj * vec4<f32>(out.rel, 1.0);
    out.corner = c;
    out.look = vec4<f32>(density, r, h5 * 31.0 + f32(k), len / r);
    // Light reaches the sunny face of the jet; clumps deep inside it or on its far side are
    // shaded by the water between.
    let l = frame.sun_dir.xyz;
    let sunward = o * sign(dot(normal, l));
    let shade = mix(0.7, 1.0, saturate(0.55 + 0.45 * sunward)) * mix(1.0, 0.88, broken * (1.0 - abs(o)));
    out.light = vec4<f32>(side, shade);
    out.foot = s.foot.x + shift.y;
    return out;
}

@fragment
fn fs_fall_body(in: BodyClumpOut) -> @location(0) vec4<f32> {
    let e = in.look.w;
    let c = in.corner;
    // A capsule: round at its ends, as long as the clump's blur.
    let along = max(abs(c.y) * e - (e - 1.0), 0.0);
    let seed = in.look.z;
    let wisp = fbm2(vec2<f32>(c.x * 1.3 + seed, c.y * e * 0.8 - seed * 0.37), 3) / 0.875;
    let d = length(vec2<f32>(c.x, along)) + (wisp - 0.5) * 0.8;
    if (d >= 1.0) { discard; }
    var alpha = (1.0 - smoothstep(0.3, 0.95, d)) * in.look.x * 0.7;
    // Torn into drops at its rim.
    let drops = value_noise2(vec2<f32>(c.x * 6.0 + seed * 1.7, c.y * e * 3.0));
    alpha = max(alpha, smoothstep(0.75, 0.9, drops) * smoothstep(1.0, 0.6, d) * in.look.x * 0.5);
    // Soft against the rock and ground behind, and gone into the pool's surface.
    let size = vec2<f32>(textureDimensions(scene_color));
    let pix = vec2<i32>(clamp(in.clip.xy, vec2<f32>(0.0), size - 1.0));
    let z_scene = linear_depth(textureLoad(scene_depth, pix, 0));
    alpha *= saturate((z_scene - max(view_depth(in.rel), 1e-3)) / max(in.look.y * 0.8, 0.05));
    alpha *= smoothstep(in.foot - 0.1, in.foot + max(in.look.y, 0.2), in.rel.y);
    // A dark liquor tears into few clumps of froth (as `fs_falls` makes its stream glassy):
    // sunlit, even tan froth clips to a pale flesh, a pale blob round a brown stream.
    let dirt = fall_dirt(in.waste);
    let dark = saturate(1.5 * (1.0 - dot(dirt.rgb, vec3<f32>(0.2126, 0.7152, 0.0722))));
    alpha *= 1.0 - POUR_GLASSY * dirt.w * dark;
    alpha = min(alpha, 0.9);
    if (alpha < 0.004) { discard; }
    let v = -in.rel / max(length(in.rel), 1e-4);
    // Round: lit as a lump of froth facing us, its rim turning away.
    let rim = sqrt(max(1.0 - d * d, 0.05));
    let up = normalize(cross(v, in.light.xyz));
    let n = normalize(v * rim + in.light.xyz * c.x * 0.7 + up * clamp(c.y, -1.0, 1.0) * 0.4);
    // Lit as froth, but light diffuses through a cloud of spray, so a rock's shadow falls on it
    // softly, never as the shadow map's outline traced across each card.
    let l = frame.sun_dir.xyz;
    let shadow = mix(shadow_factor(in.rel, n), 1.0, 0.45);
    let sky = sky_ambient(n) * sky_visibility(in.rel, n) * PI;
    let up_light = mix(sky, vec3<f32>(dot(sky, vec3<f32>(0.2126, 0.7152, 0.0722))), 0.5);
    let wrap = saturate(dot(n, l) * 0.6 + 0.4);
    let through = pow(saturate(dot(-v, l)), 4.0) * 0.8;
    let lit = pre_expose(0.9 * (water_sun(in.rel) * shadow * (wrap + through) + up_light) * INV_PI) * in.light.w;
    let grey = vec3<f32>(dot(lit, vec3<f32>(0.2126, 0.7152, 0.0722)));
    let color = apply_fog(mix(lit, grey, 0.25) * (1.0 + 0.3 * wisp) * flood_froth() * pour_froth(in.waste), in.rel);
    return vec4<f32>(color * alpha, alpha);
}

// ---------------------------------------------------------------- puddles
struct PuddleOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) depth: f32,
};

@vertex
fn vs_puddle(@builtin(vertex_index) vid: u32) -> PuddleOut {
    let n = u32(water.g.puddle.w);
    let i = vid % n;
    let j = vid / n;
    let s = textureLoad(puddle_tex, vec2<i32>(i32(i), i32(j)), 0);
    let cell = water.g.puddle.z;
    let xz = water.g.puddle.xy + (vec2<f32>(f32(i), f32(j)) + 0.5) * cell;
    var out: PuddleOut;
    out.rel = vec3<f32>(xz.x, water.g.puddle2.x + s.g + 0.004 + s.r * 0.4, xz.y);
    out.clip = frame.view_proj * vec4<f32>(out.rel, 1.0);
    out.depth = s.r;
    return out;
}

@fragment
fn fs_puddle(in: PuddleOut) -> @location(0) vec4<f32> {
    if (clip_plane_distance(in.rel) < 0.0) { discard; }
    let wp = tiling_pos(in.rel).xz;
    // Water fills the low spots first: a noise "micro-relief" decides where the edge runs.
    let relief = fbm2(wp * 0.9, 4);
    let fill = in.depth / 0.035;
    let mask = smoothstep(relief - 0.06, relief + 0.06, fill * 0.85);
    if (mask <= 0.01) { discard; }
    let dist = length(in.rel);
    let v = -in.rel / max(dist, 1e-4);
    let pixel = pixel_footprint(in.rel);
    var g = capillary_gradient(wp, normalize(frame.wind.xz + vec2<f32>(1e-4)), length(frame.wind.xyz), footprint(in.rel)) * 0.35;
    g += rain_gradient(wp, rain_at(in.rel.xz), saturate(1.0 - pixel / 0.02), vec2<f32>(0.0));
    let n = normalize(vec3<f32>(-g.x, 1.0, -g.y));
    let size = vec2<f32>(textureDimensions(scene_color));
    let ground = textureLoad(scene_color, vec2<i32>(in.clip.xy), 0).rgb;
    let n_dot_v = max(dot(n, v), 1e-3);
    let fresnel = 0.02 + 0.98 * pow(1.0 - n_dot_v, 5.0);
    var r = reflect(-v, n);
    r.y = max(r.y, 0.02);
    let sky_vis = sky_visibility(in.rel, vec3<f32>(0.0, 1.0, 0.0));
    let fill_light = frame.ambient.rgb;
    var refl = pre_expose((sample_env(normalize(r)) - fill_light) * sky_vis + fill_light);
    let ssr = trace_reflection(in.rel, normalize(r), size, 0.05);
    refl = mix(refl, ssr.rgb, ssr.a);
    let l = frame.sun_dir.xyz;
    let h = normalize(l + v);
    let spec = d_ggx(saturate(dot(n, h)), 0.004) * v_smith_ggx_correlated(n_dot_v, max(dot(n, l), 1e-3), 0.004)
        * f_schlick(vec3<f32>(0.02), saturate(dot(l, h))) * saturate(dot(n, l));
    let sun = pre_expose(spec * water_sun(in.rel) * shadow_factor(in.rel, n));
    // Wet ground under a film of water: darker, then the mirror on top.
    let under = ground * 0.6;
    let color = under * (1.0 - fresnel) + refl * fresnel + sun;
    return vec4<f32>(mix(ground, color, mask), 1.0);
}

// Water running down a rock's face after a wave has been over it: at `p` (m along the face,
// level; m up) and time `t`, (where it gathers: sheets a hand wide and lanes about 3 cm wide
// in them, fixed to the stone, wandering a little on their way down, 0..1; the pulses that
// run down them at 0.7 m/s, 0..1; the torn foam that slides down with it, 0..1).
fn run_lane(p: vec2<f32>, t: f32) -> vec3<f32> {
    let wander = (value_noise2(vec2<f32>(p.x * 2.3, p.y * 3.1)) - 0.5) * 0.08;
    let u = (p.x + wander) * 30.0;
    let lane = 0.55 * value_noise2(vec2<f32>(u * 0.35, p.y * 0.8)) + 0.45 * value_noise2(vec2<f32>(u, p.y * 1.3));
    let pulse = value_noise2(vec2<f32>(u, (p.y + 0.7 * t) * 6.0));
    let lace = value_noise2(vec2<f32>(u * 0.6, (p.y + 0.55 * t) * 3.0)) * 0.6
        + value_noise2(vec2<f32>(u * 1.7, (p.y + 0.7 * t) * 8.0)) * 0.4;
    return vec3<f32>(lane, pulse, lace);
}

// How long the film a wave leaves takes to go (s): swash.wgsl's `SHEEN_S`.
const FILM_S: f32 = 4.0;

// ---------------------------------------------------------------- wet sand
// Over the scene, where the swash has been: sand darkened while the water is in it (light is
// trapped in the water between the grains, Lekner & Dorf 1988), a glassy sheen while a film is
// on it, and the foam the run left at its top. Blended as dst · a + rgb.
@fragment
fn fs_sand(in: FullscreenOut) -> @location(0) vec4<f32> {
    let pix = vec2<i32>(in.position.xy);
    let d = textureLoad(scene_depth, pix, 0);
    if (d <= 1e-7) { discard; }
    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let p = frame.inv_view_proj * vec4<f32>(ndc, d, 1.0);
    let rel = p.xyz / p.w;
    var sand = swash_sand(rel.xz);
    let across = cross(dpdx(rel), dpdy(rel));
    if (water.g.swash2.z > 0.5) {
        // Debug (ENGINE_WATER_SWASH_DEBUG): depth red, damp green, sheen blue, ground step white.
        if (sand.w < -1e8) { discard; }
        let sw = swash_at(rel.xz);
        let off = select(0.0, 1.0, abs(rel.y - sand.w) > 0.25);
        return vec4<f32>(vec3<f32>(saturate(sw.depth * 20.0), sand.y, sand.x) * 0.8 + off * 0.2, 0.0);
    }
    // A rock's cells carry no foam mark but -1 (swash.wgsl's `memory`). Its dome is rounder
    // than the rock, so the rock's own surface is looked for further from it.
    var rocky = smoothstep(-0.2, -0.7, sand.z);
    // A rock is wider than its dome in places: a steep face standing over cells with no rock
    // in them is the rock's where there is rock just inside it.
    let lean = length(across.xz);
    if (rocky < 0.5 && sand.w > -1e8 && rel.y - sand.w > 0.25 && lean > 0.6 * length(across)) {
        let inward = across.xz / lean * sign(dot(across, rel));
        for (var m = 1; m <= 2; m++) {
            let inner = swash_sand(rel.xz + inward * 0.3 * f32(m));
            if (inner.z < -0.7 && abs(rel.y - inner.w) < 0.8) {
                sand = inner;
                rocky = 1.0;
                break;
            }
        }
    }
    let mark = max(sand.z, 0.0);
    // Only the ground itself (not a post or a boat standing in it).
    if (abs(rel.y - sand.w) > mix(0.25, 0.6, rocky) || sand.y + mark < 0.01) { discard; }
    let wp = tiling_pos(rel).xz;
    // Dries unevenly: the grains' own pattern breaks up the edge.
    let grain = value_noise2(wp * 7.0) * 0.5 + value_noise2(wp * 23.0) * 0.5;
    let damp = saturate(sand.y * (0.85 + 0.3 * grain));
    let dark = mix(1.0, WET_SAND, damp);
    let dist = length(rel);
    let v = -rel / max(dist, 1e-4);
    let n = vec3<f32>(0.0, 1.0, 0.0);
    let n_dot_v = max(dot(n, v), 1e-3);
    let fresnel = 0.02 + 0.98 * pow(1.0 - n_dot_v, 5.0);
    let sky_vis = sky_visibility(rel, n);
    let fill = frame.ambient.rgb;
    let refl = pre_expose((sample_env(reflect(-v, n)) - fill) * sky_vis + fill);
    let l = frame.sun_dir.xyz;
    let h = normalize(l + v);
    let a = 0.06 * 0.06;
    let spec = d_ggx(saturate(dot(n, h)), a) * v_smith_ggx_correlated(n_dot_v, max(dot(n, l), 1e-3), a)
        * f_schlick(vec3<f32>(0.02), saturate(dot(l, h))) * saturate(dot(n, l));
    let shadow = shadow_factor(rel, n);
    let sun = water_sun(rel);
    // The film mirrors the sky and holds stranded foam on ground that lies flat. Up a steep
    // face (a rim's wall, a bank) water runs straight off: drawn there too, the wall's foot
    // wore a band of sky with white teeth in it, the marks stretched down the face.
    let lies = smoothstep(0.75, 0.92, abs(across.y) / max(length(across), 1e-9)) * (1.0 - rocky);
    // The film drains unevenly: it stays longest in the sand's hollows, so the mirror breaks
    // up into patches that shrink, where an even fade would dim one sheet.
    let hollows = 0.6 * value_noise2(wp * 1.3) + 0.4 * grain;
    let sheen = smoothstep(0.0, 0.15, sand.x - (1.0 - sand.x) * hollows) * lies;
    var add = (refl * fresnel + pre_expose(spec * sun * shadow)) * sheen;
    // Damp sand with no film on it is still smoother than dry: a broad, dull shine.
    let a_damp = 0.3 * 0.3;
    let dull = d_ggx(saturate(dot(n, h)), a_damp) * v_smith_ggx_correlated(n_dot_v, max(dot(n, l), 1e-3), a_damp)
        * f_schlick(vec3<f32>(0.02), saturate(dot(l, h))) * saturate(dot(n, l));
    add += (refl * fresnel * 0.25 + pre_expose(dull * sun * shadow)) * damp * (1.0 - sheen) * lies;
    // Wet stone, and any face too steep to hold a film: it glistens by its own facets, in
    // the sun and against the sky, for as long as it is wet (stone soaks nothing up).
    // (Not along a silhouette, where the scene's depth jumps from one thing to another and
    // its slope says nothing of either: a rock wore a bright rim of sky there.)
    let jump = max(length(dpdx(rel)), length(dpdy(rel))) / max(dist, 1e-3);
    let steep = (1.0 - lies) * smoothstep(0.03, 0.012, jump);
    var keep = dark;
    if (steep > 0.01) {
        var ng = normalize(across);
        ng *= sign(dot(ng, v));
        let g_dot_v = max(dot(ng, v), 1e-3);
        // (Rough stone under the water on it: far from a mirror even at a grazing angle.)
        let g_fresnel = 0.02 + 0.4 * pow(1.0 - g_dot_v, 5.0);
        var r = reflect(-v, ng);
        r.y = max(r.y, 0.02);
        let g_vis = sky_visibility(rel, ng);
        let g_refl = pre_expose((sample_env(normalize(r)) - fill) * g_vis + fill);
        let a_stone = 0.16 * 0.16;
        let glint = d_ggx(saturate(dot(ng, h)), a_stone) * v_smith_ggx_correlated(g_dot_v, max(dot(ng, l), 1e-3), a_stone)
            * f_schlick(vec3<f32>(0.02), saturate(dot(l, h))) * saturate(dot(ng, l));
        let wet = max(sand.x, 0.6 * sand.y) * steep;
        let g_shadow = shadow_factor(rel, ng);
        var gloss = (g_refl * g_fresnel + pre_expose(glint * sun * g_shadow)) * wet;
        // Water running off a rock a wave has been over. As the wave leaves, all of the stone
        // runs with it, white if the wave broke over it; a second later a third of it does,
        // gathered into lanes down the faces; after three seconds threads; and on a top,
        // where it has nowhere to run, it dries back into the stone's hollows, the deepest of
        // which hold a pool for as long as the rock is damp.
        if (rocky > 0.5 && sand.x > 0.02) {
            // Seconds since the last of the wave's water left this part of the rock (0 while
            // a film still stands on it).
            let t_off = -FILM_S * log(min(sand.x, 1.0));
            let white = saturate(-sand.z - 1.0);
            let share = 0.85 * exp(-t_off / 1.2) + 0.15 * exp(-t_off / 5.0);
            let q = tiling_pos(rel);
            // (Lanes are laid out on the world's two upright planes and blended by which of
            // them the face looks along.)
            let flat2 = ng.x * ng.x + ng.z * ng.z;
            let faces = vec2<f32>(ng.z * ng.z, ng.x * ng.x) / max(flat2, 1e-4);
            let t = time_s();
            let lane = run_lane(vec2<f32>(q.x, q.y), t) * faces.x + run_lane(vec2<f32>(q.z, q.y), t) * faces.y;
            let hollow = 0.6 * value_noise2(q.xz * 5.0) + 0.4 * value_noise2(q.xz * 14.0);
            let top = smoothstep(0.8, 0.95, abs(ng.y));
            let on = mix(share, max(share, 0.18 * smoothstep(0.3, 0.7, sand.y)), top);
            let th = mix(0.82, 0.12, on);
            // (Far off, where a pixel spans the lanes: their mean.)
            let far = smoothstep(0.012, 0.04, pixel_footprint(rel));
            let runs = mix(smoothstep(th - 0.09, th + 0.09, mix(lane.x, hollow, top)), on, far) * steep;
            // The water: a smooth skin over the stone's facets, its pulses tilting it as
            // they pass, so the sun and the sky glint down the lanes.
            let level = vec3<f32>(-ng.z, 0.0, ng.x) / max(sqrt(flat2), 1e-2);
            let nw = normalize(ng + level * (lane.y - 0.5) * 0.5 * (1.0 - top) * (1.0 - far));
            let w_dot_v = max(dot(nw, v), 1e-3);
            let w_fresnel = 0.02 + 0.98 * pow(1.0 - w_dot_v, 5.0);
            var rw = reflect(-v, nw);
            rw.y = max(rw.y, 0.02);
            let w_refl = pre_expose((sample_env(normalize(rw)) - fill) * g_vis + fill);
            let a_w = 0.05 * 0.05;
            let w_glint = d_ggx(saturate(dot(nw, h)), a_w) * v_smith_ggx_correlated(w_dot_v, max(dot(nw, l), 1e-3), a_w)
                * f_schlick(vec3<f32>(0.02), saturate(dot(l, h))) * saturate(dot(nw, l));
            gloss = mix(gloss, w_refl * w_fresnel + pre_expose(w_glint * sun * g_shadow), runs);
            // The foam the wave left runs off with it: torn lace sliding down the lanes,
            // standing a moment in the hollows of a top.
            let lace = mix(lane.z, mix(fbm2(q.xz * 3.1, 4), foam_cells(q.xz, rel), 0.5), top);
            let torn = mix(0.8, 0.33, white);
            let cover = runs * smoothstep(0.0, 0.25, white) * smoothstep(torn, torn + 0.2, lace) * 0.92;
            let up = sky_ambient(ng) * g_vis * PI;
            let foam_col = pre_expose(0.75 * (sun * g_shadow * max(dot(ng, l) * 0.6 + 0.4, 0.0) + up) * INV_PI);
            gloss = mix(gloss, foam_col, cover);
            keep *= 1.0 - cover;
        }
        add += gloss;
    }
    // The swash mark: lace of stranded foam, torn as it pops.
    if (mark > 0.01) {
        let pattern = mix(fbm2(wp * 3.1, 4), foam_cells(wp, rel), 0.6);
        // Stranded foam is a line of lace popping on the sand, never a sheet, however much of
        // it the swash leaves.
        let theta = 1.0 - mark * 0.6;
        let cover = smoothstep(theta, theta + 0.12, pattern) * 0.9 * lies;
        let up = sky_ambient(n) * sky_vis * PI;
        let foam_col = pre_expose(0.75 * (sun * shadow * max(dot(n, l) * 0.6 + 0.4, 0.0) + up) * INV_PI);
        add = mix(add, foam_col, cover);
        keep *= 1.0 - cover;
    }
    let fog = surface_fog(rel);
    return vec4<f32>(add * fog.transmittance, keep);
}

// ---------------------------------------------------------------- the waterline
// A camera half in the water sees the waterline cross its lens: below it the water's fog, above
// it the air, a meniscus of water clinging along the line (Crest's and HDRP's underwater views
// split the screen the same way). The line is where the water meets the lens's dome: a pixel
// sees from under the water if the dome's point along its ray is. A dome of 20 cm, the size an
// over-under shot is taken through, holds the line steady across the frame while the water
// laps at it; the 5 cm near plane would flip the whole screen with every ripple.

// The surface's height (rel camera y) over a camera-relative x/z of body `bi`, as `vs_body`
// lifts its mesh there: the Gerstner waves' sideways push undone by a fixed-point step, then
// the ripples, the swash and the fine waves.
fn surface_y(bi: u32, xz: vec2<f32>) -> f32 {
    let origin = water.bodies[bi].origin;
    let s0 = water.bodies[bi].grid.z;
    var rest = xz;
    var w = eval_waves(bi, rest - origin.xz, body_depth(bi, rest), s0 * 2.5);
    rest = xz - w.offset.xz;
    w = eval_waves(bi, rest - origin.xz, body_depth(bi, rest), s0 * 2.5);
    var y = origin.y + w.offset.y;
    var free = 0.0;
    if (water.bodies[bi].look.w > 0.5) {
        y += ripple_at(rest).x;
        let sw = swash_of(bi, rest);
        free = sw.w;
        y = mix(y, sw.level, free);
    }
    let bd = water.bodies[bi].detail;
    return y + detail_height(tiling_pos(vec3<f32>(xz.x, y, xz.y)).xz, bd.x, bd.yz, s0) * (1.0 - free);
}

// The view ray through a screen uv (0..1, y down), camera-relative.
fn view_dir(uv: vec2<f32>) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let far = frame.inv_view_proj * vec4<f32>(ndc, 1e-6, 1.0);
    return normalize(far.xyz / far.w);
}

// How far the lens's dome along `dir` is above the water, meters (below 0: under it). The
// water clings to the dome in a capillary wobble a few tenths of a millimeter high.
fn dome_above(dir: vec3<f32>) -> f32 {
    let q = dir * water.g.waterline.y;
    let wobble = (value_noise2(vec2<f32>(atan2(dir.x, dir.z) * 25.0, time_s() * 2.5)) - 0.5) * 4e-4;
    return q.y - surface_y(u32(water.g.rain.z), q.xz) + wobble;
}

// The water's own light along a view ray through `in_water` meters of it from the camera: the
// medium scattering in, brightened in the sheets of light the waves focus down. `jitter` (0..1,
// per pixel) staggers the march.
fn under_light(look: WaterLook, dir: vec3<f32>, in_water: f32, jitter: f32) -> vec3<f32> {
    let level = water.g.under2.w;
    let medium = in_water_radiance(look, dir, water.g.rain.w);
    let tr = exp(-(look.absorb + vec3<f32>(look.scattering)) * in_water);
    var glow = medium * (1.0 - tr);
    // Light shafts: the waves focus sunlight into moving sheets and columns. March the view
    // ray through the first stretch of water; each point is lit through the spot on the surface
    // straight up the refracted sun ray from it, so shafts line up with the sun and the
    // caustics on the bottom.
    let sun_up = saturate(frame.sun_dir.y * 3.0);
    if (sun_up > 0.0) {
        let sun_in = refract(-frame.sun_dir.xyz, vec3<f32>(0.0, 1.0, 0.0), 1.0 / 1.333);
        let up_sun = -sun_in / max(-sun_in.y, 0.2);
        let reach = min(in_water, 30.0);
        var rays = 0.0;
        var weight = 0.0;
        for (var i = 0; i < 12; i++) {
            let t = reach * (f32(i) + jitter) / 12.0;
            let s = dir * t;
            let below = max(level - s.y, 0.0);
            let at = tiling_pos(s).xz + up_sun.xz * below;
            let w = exp(-0.12 * t - 0.06 * below);
            rays += (caustics(at * 1.4) - 0.3) * w;
            weight += w;
        }
        rays /= max(weight, 1e-3);
        // Brightest looking toward the sun, faint looking away.
        let toward = 0.4 + 2.0 * pow(saturate(dot(dir, -sun_in)), 6.0);
        glow *= max(1.0 + rays * 2.2 * toward * sun_up * shadow_factor(vec3<f32>(0.0), vec3<f32>(0.0, 1.0, 0.0)), 0.0);
    }
    return glow;
}

// ---------------------------------------------------------------- underwater
@vertex
fn vs_under(@builtin(vertex_index) vid: u32) -> FullscreenOut {
    return fullscreen_vertex(vid, 0.0);
}

@fragment
fn fs_under(in: FullscreenOut) -> @location(0) vec4<f32> {
    let pix = vec2<i32>(in.position.xy);
    let d = textureLoad(scene_depth, pix, 0);
    var color = textureLoad(scene_color, pix, 0).rgb;
    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let dir = view_dir(in.uv);
    // At the waterline only the pixels whose dome is under the water see through it.
    let split = water.g.waterline.x > 0.5;
    var above = 0.0;
    if (split) {
        above = dome_above(dir);
        if (above > 0.0) { discard; }
    }
    var dist = 1e5;
    var rel = dir * 1e5;
    if (d > 1e-7) {
        let p = frame.inv_view_proj * vec4<f32>(ndc, d, 1.0);
        rel = p.xyz / p.w;
        dist = length(rel);
    }
    let level = water.g.under2.w;
    // Only the stretch of the ray below the surface is in water (from the dome, at the
    // waterline: up to the surface over it).
    var in_water = dist;
    if (split) {
        in_water = max(dist - water.g.waterline.y, 0.0);
        if (dir.y > 1e-4) { in_water = min(in_water, -above / dir.y); }
    } else if (dir.y > 1e-4) {
        in_water = min(dist, level / dir.y);
    }
    let look = WaterLook(water.g.under.rgb, water.g.under.w, water.g.under2.rgb, 0.05, 0.0, 1.0, 0.0);
    // Caustics dance on everything under the surface.
    if (d > 1e-7 && rel.y < level) {
        let sun_up = saturate(frame.sun_dir.y * 3.0);
        let depth_below = level - rel.y;
        let k = sun_up * exp(-depth_below * 0.2) * shadow_factor(rel, vec3<f32>(0.0, 1.0, 0.0));
        color *= 1.0 + caustics(tiling_pos(rel).xz * 1.4) * k * 1.4;
        color *= exp(-look.absorb * depth_below * 0.5);
    }
    let tr = exp(-(look.absorb + vec3<f32>(look.scattering)) * in_water);
    let jitter = march_jitter(in.position.xy);
    return vec4<f32>(color * tr + under_light(look, dir, in_water, jitter), 1.0);
}

// ---------------------------------------------------------------- the lens
// Water on the camera: the meniscus along the waterline, and as the camera comes up out of the
// water the sheet that drains off its glass and the drops it leaves behind. A drop has no color
// of its own: it is a tiny wide lens showing the scene shrunk and upside down, dark at its rim
// and with the sky's highlight on its upper side, wider at its foot as it sags (Hargreaves,
// "MotoGP: raindrops keep falling on my lens"). Drops past a critical size slide (gravity beats
// the pinning of contact angle hysteresis: Furmidge 1962); smaller ones stay and evaporate.
// Blended as dst · a + rgb.

// What the lens sees along `uv`: the scene copy taken before the water was drawn, with the
// lake's surface put back as a plane (its deep tint, the sky mirrored), which is all a blurred
// drop shows of it.
fn lens_scene(uv: vec2<f32>) -> vec3<f32> {
    let u = clamp(uv, vec2<f32>(0.0), vec2<f32>(0.999));
    var color = textureSampleLevel(scene_color, linear_clamp, u, 0.0).rgb;
    let level = water.g.under2.w;
    let dir = view_dir(u);
    if (level < 0.0 && dir.y < -1e-4) {
        let size = vec2<f32>(textureDimensions(scene_depth));
        let d = textureLoad(scene_depth, vec2<i32>(u * size), 0);
        var hidden = d <= 1e-7;
        if (!hidden) {
            let ndc = vec2<f32>(u.x * 2.0 - 1.0, 1.0 - u.y * 2.0);
            let p = frame.inv_view_proj * vec4<f32>(ndc, d, 1.0);
            hidden = p.y / p.w < level;
        }
        if (hidden) {
            let look = WaterLook(water.g.under.rgb, water.g.under.w, water.g.under2.rgb, 0.05, 0.0, 1.0, 0.0);
            let fresnel = 0.02 + 0.98 * pow(1.0 - saturate(-dir.y), 5.0);
            let sky = pre_expose(sample_env(reflect(dir, vec3<f32>(0.0, 1.0, 0.0))));
            color = mix(pre_expose(medium_radiance(look, vec3<f32>(0.0), 0.0)), sky, fresnel);
        }
    }
    return color;
}

@fragment
fn fs_lens(in: FullscreenOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let size = vec2<f32>(textureDimensions(scene_color));
    let aspect = size.x / size.y;
    let sky_up = pre_expose(sample_env(vec3<f32>(0.0, 1.0, 0.0)));
    var add = vec3<f32>(0.0);
    var keep = 1.0;
    if (water.g.waterline.x > 0.5) {
        // The meniscus: water climbing the dome a millimeter or two over the line bends the
        // dark water below up into a band, its top edge catching the sky.
        let above = dome_above(view_dir(uv));
        let w = max(0.0015, water.g.waterline2.x * 2.5);
        let t = above / w;
        let band = exp(-(t - 0.5) * (t - 0.5) / 0.5) * 0.85;
        let rim = exp(-(t - 1.35) * (t - 1.35) / 0.03);
        if (band + rim > 0.01) {
            // The film is water: it tints what it bends toward the water's own color.
            let look = WaterLook(water.g.under.rgb, water.g.under.w, water.g.under2.rgb, 0.05, 0.0, 1.0, 0.0);
            let bent = lens_scene(uv + vec2<f32>(0.0, w / max(water.g.waterline2.x, 1e-6) * 2.0 / size.y));
            let tint = mix(bent * exp(-look.absorb * 0.3), pre_expose(medium_radiance(look, vec3<f32>(0.0), 0.0)), 0.5);
            add = tint * band + sky_up * rim * 0.3;
            keep = 1.0 - band;
        }
        // Under the line the lens is in the water: nothing clings to it.
        if (above < 0.0) { return vec4<f32>(add, keep); }
    }
    let wet = water.g.waterline.z;
    if (wet > 0.0) {
        let since = water.g.waterline.w;
        let seed = water.g.waterline2.y;
        let p = vec2<f32>(uv.x * aspect, uv.y);
        // The sheet draining off: its ragged front runs down the glass, gone about a second
        // after the camera is out. It dims what is seen through it a little, and its runnels
        // catch the sky in streaks down the glass.
        let front = since * 1.6 - 0.1 + (value_noise2(vec2<f32>(p.x * 9.0, seed)) - 0.5) * 0.12;
        let sheet = smoothstep(front - 0.03, front + 0.03, uv.y) * saturate(1.0 - since / 1.2);
        if (sheet > 0.0) {
            let runnels = value_noise2(vec2<f32>(p.x * 38.0, p.y * 2.5 - since * 5.0));
            let lip = exp(-pow((uv.y - front) / 0.012, 2.0));
            add += sky_up * sheet * (0.12 * pow(runnels, 6.0) + 0.1 * lip);
            keep *= 1.0 - sheet * (0.2 + 0.15 * runnels);
        }
        // The drops: big ones (some sliding) over a scatter of small ones.
        for (var layer = 0; layer < 2; layer++) {
            let big = layer == 0;
            let cell = select(0.035, 0.09, big);
            var q = p;
            let col = floor(q.x / cell);
            let slides = big && hash12(vec2<f32>(col, seed + 3.0)) > 0.55;
            q.y -= select(0.0, (0.03 + 0.12 * hash12(vec2<f32>(col, seed + 7.0))) * since, slides);
            let id = floor(q / cell);
            let f = q / cell - id;
            let k = id + vec2<f32>(seed * 13.1, f32(layer) * 17.3);
            let h = vec4<f32>(hash12(k), hash12(k + 1.7), hash12(k + 3.1), hash12(k + 5.9));
            if (h.x > select(0.3, 0.2, big)) { continue; }
            // Each drop dries off at its own time as the wetness falls.
            let life = saturate((wet - h.y * 0.9) * 8.0);
            if (life <= 0.0) { continue; }
            let r = mix(0.12, 0.36, h.z);
            let c = vec2<f32>(r + (1.0 - 2.0 * r) * h.w, r + (1.0 - 2.0 * r) * fract(h.w * 7.3 + h.z));
            var d = (f - c) / r;
            d.y *= select(1.0, 0.85, d.y > 0.0);
            let d2 = dot(d, d);
            if (d2 >= 1.0) { continue; }
            let a = smoothstep(1.0, 0.8, sqrt(d2)) * life;
            let r_uv = r * cell;
            let seen = lens_scene(uv - vec2<f32>(d.x / aspect, d.y) * (r_uv + 0.12));
            var drop = seen * (1.0 - 0.55 * smoothstep(0.55, 1.0, sqrt(d2)));
            let hl = d - vec2<f32>(-0.3, -0.45);
            drop += sky_up * 0.5 * exp(-dot(hl, hl) * 30.0);
            add = mix(add, drop, a);
            keep *= 1.0 - a;
        }
    }
    if (keep > 0.999) { discard; }
    return vec4<f32>(add, keep);
}
