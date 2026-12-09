// ============================================================================
// The swash band (`crate::swash`, whose CPU step this mirrors): the full shallow-water
// equations on a 0.125 m grid along the shore, so waves run up the sand, thin out and drain.
// Finite volumes, HLL fluxes on Audusse's hydrostatic reconstruction (depth ≥ 0, a lake at
// rest stays at rest), minmod slopes where the water is wet all round, SSP-RK2 in time,
// Manning friction, sand soaking water up; in a strip offshore the state is blended toward the
// dispersive surface's waves and the ripple grid's currents (relaxation zones).
//
// Work goes by tiles of 16×16 cells, one workgroup each, from `tiles` (the band, and the
// tiles round it that the band reads, flagged by the top bit when in the band).
//
// Each frame: `sample_targets` samples the surface's waves over the band; then per step `prep_a`
// (slopes of this frame's state), `stage1` (an Euler stage into the second half of `water`),
// `prep_b`, `stage2` (the average, friction, the sand, the strip); then `after` makes and
// fades foam, keeps what the sand remembers and writes the textures the water shader reads.
// ============================================================================

struct Params {
    grid: vec4<f32>,    // cells per side, cell (m), a step's dt (s), the frame's dt (s)
    look: vec4<f32>,    // foam life (s), the lake's waves, the surface's fine level on (1/0), its coarse level on
    fine: vec4<f32>,    // the surface's fine level: corner rel this grid's corner x, z (m), cell (m), cells
    coarse: vec4<f32>,  // its coarse level, the same
    ripple: vec4<f32>,  // the ripple grid, the same
    shift: vec4<i32>,   // cells this grid moved by since the last frame (x, z), pushes, pours
    more: vec4<f32>,    // cells per reach cell (1 m), breaking energy on (1/0), how far over its still water the lake's waves keep the sand damp (m), unused
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read_write> water: array<vec4<f32>>;   // (h, hu, hv, foam·h): this frame's, then a stage's
@group(0) @binding(2) var<storage, read_write> slopes: array<vec4<f32>>;  // per cell, along x then z: (h, level, u, v)
@group(0) @binding(3) var<storage, read> ground: array<vec4<f32>>;        // bed, still level (NONE: none), the strip's weight, flags (1: its tile is in the band, 2: a rock stands in it, from 8: the way to a rock beside it, `SwashBed::packed`)
@group(0) @binding(4) var<storage, read_write> sand: array<vec4<f32>>;    // sheen, damp, mark, foam while covered
@group(0) @binding(5) var<storage, read_write> targets: array<vec4<f32>>; // the surface's height, velocity x, z, foam
@group(0) @binding(6) var<storage, read> tiles: array<u32>;
@group(0) @binding(7) var<storage, read> fine: array<vec2<f32>>;          // (h, φ) per cell
@group(0) @binding(8) var<storage, read> coarse: array<vec2<f32>>;
@group(0) @binding(9) var ripple_tex: texture_2d<f32>;                    // r height, g foam
@group(0) @binding(10) var current_tex: texture_2d<f32>;                  // currents x, z
@group(0) @binding(11) var out_a: texture_storage_2d<rgba16float, write>; // level drawn (m over the datum), depth, strip weight, foam
@group(0) @binding(12) var out_b: texture_storage_2d<rgba16float, write>; // sheen, damp, mark (a rock: -1 less how white its run-off is, `memory`), bed (m over the datum)
@group(0) @binding(13) var<storage, read> waves: array<vec4<f32>>;        // per wave: (dir x, z, k, amp), (ω, phase at the corner, 0, 0)
@group(0) @binding(14) var<storage, read_write> press: array<f32>;        // pressure head of what stands in the water (m)
@group(0) @binding(15) var<storage, read> pushes: array<vec4<f32>>;      // per push: (x, z from the corner, radius, depth), (stir x, z, foam, stirs 1/0); then from MAX_PUSHES per pour, four: (x, z, radius, depth), (velocity x, z, foam, 0), (half the line it lands along, x, z; 0, 0), unused
@group(0) @binding(16) var<storage, read_write> reach: array<vec4<f32>>; // per meter: (damp, breaking, its level, its wall share), (its velocity x, z, 0, 0), (mean depth, mean velocity x, z, mean level or NONE where it doesn't run free), (where in the meter it breaks hardest, x, z from its middle in meters; what throws it up there, x, z in m/s)
@group(0) @binding(17) var<storage, read_write> froth: array<vec4<f32>>; // air under the surface, breaking now, sand stirred up, unused
@group(0) @binding(18) var out_c: texture_storage_2d<rgba16float, write>; // the same, for the water shader
@group(0) @binding(19) var out_d: texture_storage_2d<rgba16float, write>; // how the sheet moves: velocity x, z (m/s), two waves closing on each other (m/s), the still level there (m over the datum; NONE: no lake's)
@group(0) @binding(20) var<storage, read_write> fronts: array<vec4<f32>>; // per cell, three (the third: how long the front has been breaking, s, as `front_find` leaves it, and as `front_spread` keeps it for the next frame); the first two: a front about to break as the cell finds it (`front_find`): (the white it left 1.3 and 1.9 m behind its crest 0..1, its height, its face's length in m, the white it left 0.45 and 0.9 m behind its crest), (the way it faces x, z; how far behind its foot the cell lies, m; how much it counts)
@group(0) @binding(21) var out_e: texture_storage_2d<rgba16float, write>; // the same spread over the cells round each (`front_spread`), each times how much it counts, for the water shader
@group(0) @binding(22) var out_f: texture_storage_2d<rgba16float, write>;
@group(0) @binding(23) var out_t: texture_storage_2d<rgba16float, write>; // a texel a square meter of the grid: 1 where a front is in it or just beside it (`front_tiles`)

// Cells per side (256 to 1024 by the simulation quality: `crate::swash::cell_for`).
fn gn() -> u32 {
    return u32(params.grid.x);
}
const TILE: u32 = 16u;
const G: f32 = 9.81;
// `swash::` constants.
const DRY_M: f32 = 5e-4;
const H_EPS: f32 = 1e-3;
const MANNING: f32 = 0.025;
const INFILTRATION_MS: f32 = 6e-4;
const MAX_SPEED: f32 = 5.0;
const SHEEN_S: f32 = 4.0;
const DAMP_S: f32 = 90.0;
// The foreshore never dries below this between two waves.
const FORESHORE_DAMP: f32 = 0.7;
const MARK_S: f32 = 20.0;
const TABLE_M: f32 = 0.05;
const BORE_SLOPE: f32 = 0.3;
const BORE_FOAM: f32 = 4.0;
const TIP_DEPTH_M: f32 = 0.02;
const TIP_SPEED_MS: f32 = 0.4;
const TIP_FOAM: f32 = 2.0;
// A still level below this is none.
const NONE: f32 = -1e4;
const STIR_RATE: f32 = 8.0;
const MAX_PRESS_M: f32 = 1.0;
const MAX_PUSHES: u32 = 64u;
const CREST_FOAM: f32 = 8.0;
const AIR_RATE: f32 = 5.0;
const AIR_LIFE_S: f32 = 2.6;
const AIR_THIN_S: f32 = 0.45;
const FOAM_THICK: f32 = 0.4;
const FOAM_THICK_S: f32 = 0.7;
const CLASH_CELLS: i32 = 3;
const CLASH_FROM: f32 = 0.5;
const CLASH_FULL: f32 = 2.0;
const CREST_HOLD_S: f32 = 0.15;
const SILT_FROM: f32 = 0.3;
const SILT_FULL: f32 = 3.0;
const SILT_UP_S: f32 = 0.4;
const SILT_DOWN_S: f32 = 2.5;
const WALL_M: f32 = 0.05;
// The steepest a dry cell's drawn level climbs away from water (m/m).
const DRY_RISE: f32 = 0.3;
// How far a dry cell looks for water to be held by, cells.
const DRY_REACH: i32 = 64;
// Water on a rock's dome is drawn from this deep, fully at twice it (m).
const ROCK_FILM_M: f32 = 0.07;
// How long the white of the water that ran over a rock stays in what drains off it (s).
const ROCK_WHITE_S: f32 = 1.6;
// What runs off a rock into the sea: how far from the rock it lands (m, the share left
// falling by 1/e), and the foam and the air under the surface it makes there when all of the
// stone is running (1/s).
const RUNOFF_SPREAD_M: f32 = 0.2;
const RUNOFF_FOAM: f32 = 3.0;
const RUNOFF_AIR: f32 = 1.0;

// `swash::crest_energy`: how hard water `h` deep is breaking, moving at `v`, its surface
// sloping by `grad`, its velocity diverging by `div`, running at `into_wall` into ground that
// stands over it, the water either side of it closing on it at `closing`. y: the share thrown
// up (against a wall, or against water coming the other way).
fn crest_energy(h: f32, v: vec2<f32>, grad: vec2<f32>, div: f32, into_wall: f32, closing: f32) -> vec2<f32> {
    let speed = length(v);
    let deep = smoothstep(0.03, 0.12, h);
    var front = 0.0;
    if (dot(grad, v) < 0.0) {
        front = smoothstep(0.6 * BORE_SLOPE, 1.6 * BORE_SLOPE, length(grad)) * smoothstep(0.3, 1.2, speed);
    }
    let meet = clamp((-div - 1.1) * 0.22, 0.0, 1.0);
    let wall = 1.5 * smoothstep(0.4, 2.0, into_wall) + 1.5 * smoothstep(CLASH_FROM, CLASH_FULL, closing);
    let e = min((front + meet + wall) * deep, 2.0) * params.more.y;
    return vec2<f32>(e, min(wall * deep / max(front + meet + wall, 1e-3), 1.0) * step(1e-3, e));
}

fn velocity(h: f32, q: f32) -> f32 {
    let h4 = h * h * h * h;
    let e = H_EPS * H_EPS * H_EPS * H_EPS;
    let v = 1.41421356 * h * q / sqrt(h4 + max(h4, e));
    return clamp(v, -MAX_SPEED, MAX_SPEED);
}

fn minmod3(a: f32, b: f32, c: f32) -> f32 {
    if (a > 0.0 && b > 0.0 && c > 0.0) { return min(a, min(b, c)); }
    if (a < 0.0 && b < 0.0 && c < 0.0) { return max(a, max(b, c)); }
    return 0.0;
}

fn slope(l: f32, c: f32, r: f32) -> f32 {
    let theta = 1.3;
    return minmod3(theta * (c - l), 0.5 * (r - l), theta * (r - c));
}

fn at(i: i32, j: i32) -> u32 {
    let m = i32(gn()) - 1;
    return u32(clamp(j, 0, m)) * gn() + u32(clamp(i, 0, m));
}

// The cell this invocation steps, and whether its tile is in the band.
struct Work {
    k: u32,
    i: i32,
    j: i32,
    band: bool,
};

fn work(wg: u32, local: vec2<u32>) -> Work {
    let t = tiles[wg];
    let tile = t & 0x7fffffffu;
    let per_row = gn() / TILE;
    let i = (tile % per_row) * TILE + local.x;
    let j = (tile / per_row) * TILE + local.y;
    return Work(j * gn() + i, i32(i), i32(j), (t >> 31u) != 0u);
}

// The bed the water flows over: the ground, and the pressure of what stands on the water.
fn bed(k: u32) -> f32 {
    return ground[k].x + press[k];
}

fn wet(base: u32, k: u32) -> bool {
    return water[base + k].x > DRY_M;
}

// (h, level, u, v) of cell k in the state at `base`.
fn quantities(base: u32, k: u32) -> vec4<f32> {
    let c = water[base + k];
    return vec4<f32>(c.x, c.x + bed(k), velocity(c.x, c.y), velocity(c.x, c.z));
}

fn prep(base: u32, wg: u32, local: vec2<u32>) {
    let w = work(wg, local);
    let k = w.k;
    let nb = array<u32, 4>(at(w.i - 1, w.j), at(w.i + 1, w.j), at(w.i, w.j - 1), at(w.i, w.j + 1));
    if (!wet(base, k) || !wet(base, nb[0]) || !wet(base, nb[1]) || !wet(base, nb[2]) || !wet(base, nb[3])) {
        slopes[2u * k] = vec4<f32>(0.0);
        slopes[2u * k + 1u] = vec4<f32>(0.0);
        return;
    }
    let c = quantities(base, k);
    let we = quantities(base, nb[0]);
    let ea = quantities(base, nb[1]);
    let so = quantities(base, nb[2]);
    let no = quantities(base, nb[3]);
    var sx: vec4<f32>;
    var sz: vec4<f32>;
    for (var m = 0; m < 4; m++) {
        sx[m] = slope(we[m], c[m], ea[m]);
        sz[m] = slope(so[m], c[m], no[m]);
    }
    slopes[2u * k] = sx;
    slopes[2u * k + 1u] = sz;
}

@compute @workgroup_size(16, 16)
fn prep_a(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    prep(0u, wg.x, l.xy);
}

@compute @workgroup_size(16, 16)
fn prep_b(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    prep(gn() * gn(), wg.x, l.xy);
}

// One side of cell k's face along `axis` (0 x, 1 z), `sign` +1 the far face: depth, bed,
// velocity across and along it, foam.
struct Side {
    h: f32,
    b: f32,
    un: f32,
    ut: f32,
    c: f32,
};

fn side(base: u32, k: u32, axis: u32, sign: f32) -> Side {
    let c = water[base + k];
    let d = slopes[2u * k + axis];
    let h = max(c.x + 0.5 * sign * d.x, 0.0);
    let level = c.x + bed(k) + 0.5 * sign * d.y;
    let u = velocity(c.x, c.y) + 0.5 * sign * d.z;
    let v = velocity(c.x, c.z) + 0.5 * sign * d.w;
    var foam = 0.0;
    if (c.x > DRY_M) { foam = clamp(c.w / c.x, 0.0, 1.0); }
    if (axis == 0u) {
        return Side(h, level - h, u, v, foam);
    }
    return Side(h, level - h, v, u, foam);
}

fn mirrored(s: Side) -> Side {
    return Side(s.h, s.b, -s.un, s.ut, s.c);
}

// Flux through a face (depth, normal and tangential discharge, foam) and the hydrostatic
// corrections each side adds to its normal momentum.
struct Flux {
    f: vec4<f32>,
    corr_l: f32,
    corr_r: f32,
};

fn face_flux(l: Side, r: Side) -> Flux {
    let b = max(l.b, r.b);
    let hl = max(l.h + l.b - b, 0.0);
    let hr = max(r.h + r.b - b, 0.0);
    let corr_l = 0.5 * G * (l.h * l.h - hl * hl);
    let corr_r = 0.5 * G * (r.h * r.h - hr * hr);
    if (hl <= 0.0 && hr <= 0.0) { return Flux(vec4<f32>(0.0), corr_l, corr_r); }
    let cl = sqrt(G * hl);
    let cr = sqrt(G * hr);
    let sl = min(l.un - cl, r.un - cr);
    let sr = max(l.un + cl, r.un + cr);
    let fl = vec3<f32>(hl * l.un, hl * l.un * l.un + 0.5 * G * hl * hl, hl * l.un * l.ut);
    let fr = vec3<f32>(hr * r.un, hr * r.un * r.un + 0.5 * G * hr * hr, hr * r.un * r.ut);
    var f: vec3<f32>;
    if (sl >= 0.0) {
        f = fl;
    } else if (sr <= 0.0) {
        f = fr;
    } else {
        let ul = vec3<f32>(hl, hl * l.un, hl * l.ut);
        let ur = vec3<f32>(hr, hr * r.un, hr * r.ut);
        f = (sr * fl - sl * fr + sl * sr * (ur - ul)) / (sr - sl);
    }
    let c = select(r.c, l.c, f.x >= 0.0);
    return Flux(vec4<f32>(f, f.x * c), corr_l, corr_r);
}

// d(h, hu, hv, foam·h)/dt of cell (i, j) in the state at `base`.
fn rate(base: u32, w: Work) -> vec4<f32> {
    let k = w.k;
    let inv_dx = 1.0 / params.grid.y;
    var d = vec4<f32>(0.0);
    for (var axis = 0u; axis < 2u; axis++) {
        var lo: u32;
        var hi: u32;
        var first: bool;
        var last: bool;
        if (axis == 0u) {
            lo = at(w.i - 1, w.j);
            hi = at(w.i + 1, w.j);
            first = w.i == 0;
            last = w.i == i32(gn()) - 1;
        } else {
            lo = at(w.i, w.j - 1);
            hi = at(w.i, w.j + 1);
            first = w.j == 0;
            last = w.j == i32(gn()) - 1;
        }
        let near = side(base, k, axis, -1.0);
        let far = side(base, k, axis, 1.0);
        var beyond_hi = side(base, hi, axis, -1.0);
        if (last) { beyond_hi = mirrored(far); }
        var beyond_lo = side(base, lo, axis, 1.0);
        if (first) { beyond_lo = mirrored(near); }
        let f_hi = face_flux(far, beyond_hi);
        let f_lo = face_flux(beyond_lo, near);
        let source = -G * 0.5 * (near.h + far.h) * (far.b - near.b);
        let dn = -(f_hi.f.y + f_hi.corr_l - f_lo.f.y - f_lo.corr_r) + source;
        let dt_ = -(f_hi.f.z - f_lo.f.z);
        d.x -= (f_hi.f.x - f_lo.f.x) * inv_dx;
        d.w -= (f_hi.f.w - f_lo.f.w) * inv_dx;
        if (axis == 0u) {
            d.y += dn * inv_dx;
            d.z += dt_ * inv_dx;
        } else {
            d.z += dn * inv_dx;
            d.y += dt_ * inv_dx;
        }
    }
    return d;
}

fn clamp_cell(c: vec4<f32>) -> vec4<f32> {
    if (c.x <= 0.0) { return vec4<f32>(0.0); }
    return vec4<f32>(c.x, c.y, c.z, clamp(c.w, 0.0, c.x));
}

@compute @workgroup_size(16, 16)
fn stage1(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    let w = work(wg.x, l.xy);
    if (!w.band) {
        water[gn() * gn() + w.k] = water[w.k];
        return;
    }
    water[gn() * gn() + w.k] = clamp_cell(water[w.k] + params.grid.z * rate(0u, w));
}

@compute @workgroup_size(16, 16)
fn stage2(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    let w = work(wg.x, l.xy);
    if (!w.band) { return; }
    let k = w.k;
    let dt = params.grid.z;
    let euler = water[gn() * gn() + k] + dt * rate(gn() * gn(), w);
    var c = clamp_cell(0.5 * (water[k] + euler));
    let g = ground[k];
    // Friction, and the sand soaking water up.
    if (c.x <= DRY_M) {
        c = vec4<f32>(c.x, 0.0, 0.0, c.w);
    } else {
        let speed = length(vec2<f32>(velocity(c.x, c.y), velocity(c.x, c.z)));
        let keep = 1.0 / (1.0 + G * MANNING * MANNING * dt * speed / pow(c.x, 4.0 / 3.0));
        c = vec4<f32>(c.x, c.y * keep, c.z * keep, c.w);
        if (g.y > NONE && g.x > g.y) {
            let h = max(c.x - INFILTRATION_MS * dt, 0.0);
            c *= h / c.x;
        }
    }
    // The strip: toward the surface's waves.
    if (g.z > 0.0 && g.y > NONE) {
        let t = targets[k];
        let h = max(g.y + t.x - bed(k), 0.0);
        c = mix(c, vec4<f32>(h, h * t.y, h * t.z, h * t.w), g.z);
    }
    water[k] = clamp_cell(c);
}

// Bilinear (h, φ) of a surface level at `p` m from this grid's corner, and φ's gradient.
fn level_sample(lv: vec4<f32>, which: u32, p: vec2<f32>) -> vec3<f32> {
    let n = i32(lv.w);
    let g = (p - lv.xy) / lv.z - vec2<f32>(0.5);
    if (any(g < vec2<f32>(1.0)) || any(g > vec2<f32>(f32(n) - 2.0))) { return vec3<f32>(0.0); }
    let i = vec2<i32>(floor(g));
    let f = g - vec2<f32>(i);
    var v: array<vec2<f32>, 16>;
    for (var dj = 0; dj < 4; dj++) {
        for (var di = 0; di < 4; di++) {
            let idx = u32((i.y + dj - 1) * n + i.x + di - 1);
            if (which == 0u) { v[dj * 4 + di] = fine[idx]; } else { v[dj * 4 + di] = coarse[idx]; }
        }
    }
    // Height bilinear from the middle four; φ's slope by differences across them.
    let h = mix(mix(v[5].x, v[6].x, f.x), mix(v[9].x, v[10].x, f.x), f.y);
    let px0 = mix(v[6].y - v[4].y, v[10].y - v[8].y, f.y) * 0.5;
    let px1 = mix(v[7].y - v[5].y, v[11].y - v[9].y, f.y) * 0.5;
    let pz0 = mix(v[9].y - v[1].y, v[10].y - v[2].y, f.x) * 0.5;
    let pz1 = mix(v[13].y - v[5].y, v[14].y - v[6].y, f.x) * 0.5;
    let grad = vec2<f32>(mix(px0, px1, f.x), mix(pz0, pz1, f.y)) / lv.z;
    return vec3<f32>(h, grad);
}

fn ripple_load(p: vec2<f32>) -> vec4<f32> {
    let n = i32(params.ripple.w);
    let g = (p - params.ripple.xy) / params.ripple.z - vec2<f32>(0.5);
    let i = clamp(vec2<i32>(floor(g)), vec2<i32>(0), vec2<i32>(n - 2));
    let fr = clamp(g - vec2<f32>(i), vec2<f32>(0.0), vec2<f32>(1.0));
    let a = textureLoad(ripple_tex, i, 0);
    let b = textureLoad(ripple_tex, i + vec2<i32>(1, 0), 0);
    let c = textureLoad(ripple_tex, i + vec2<i32>(0, 1), 0);
    let d = textureLoad(ripple_tex, i + vec2<i32>(1, 1), 0);
    let ca = textureLoad(current_tex, i, 0);
    let cb = textureLoad(current_tex, i + vec2<i32>(1, 0), 0);
    let cc = textureLoad(current_tex, i + vec2<i32>(0, 1), 0);
    let cd = textureLoad(current_tex, i + vec2<i32>(1, 1), 0);
    let r = mix(mix(a, b, fr.x), mix(c, d, fr.x), fr.y);
    let cur = mix(mix(ca, cb, fr.x), mix(cc, cd, fr.x), fr.y);
    // (height, foam, current x, z)
    return vec4<f32>(r.x, r.y, cur.x, cur.y);
}

@compute @workgroup_size(16, 16)
fn sample_targets(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    let w = work(wg.x, l.xy);
    if (!w.band || ground[w.k].z <= 0.0) { return; }
    let p = (vec2<f32>(f32(w.i), f32(w.j)) + 0.5) * params.grid.y;
    let r = ripple_load(p);
    var eta = r.x;
    var vel = r.zw;
    if (params.look.z > 0.5) {
        let s = level_sample(params.fine, 0u, p);
        eta = s.x;
        vel += s.yz;
    }
    if (params.look.w > 0.5) {
        let s = level_sample(params.coarse, 1u, p);
        eta += s.x;
        vel += s.yz;
    }
    // The lake's own waves, faded in the shallows as the water shader fades them, each moving
    // the water under it at a ω/(k·d) of its height (linear waves, averaged over the depth).
    let depth = max(ground[w.k].y - ground[w.k].x, 0.1);
    for (var i = 0u; i < u32(params.look.y); i++) {
        let a = waves[2u * i];
        let b = waves[2u * i + 1u];
        let shoal = tanh(a.z * depth * 1.2);
        let eta_i = a.w * shoal * sin(a.z * dot(a.xy, p) - b.y);
        eta += eta_i;
        vel += a.xy * eta_i * b.x / (a.z * depth);
    }
    let speed = length(vel);
    if (speed > MAX_SPEED) { vel *= MAX_SPEED / speed; }
    targets[w.k] = vec4<f32>(eta, vel, saturate(r.y));
}

// Whether cell `k` holds water that is drawn (not a film on a rock's dome, which is not).
fn shown(k: u32) -> bool {
    let h = water[k].x;
    return h > DRY_M && !((u32(ground[k].w) & 2u) != 0u && h < 2.0 * ROCK_FILM_M);
}

// How damp the lake's waves keep ground `g` that no water has yet run over here: the
// foreshore, wet up to their run-up over the still water with every big swash and never dry
// between two of them. A beach starts so, and a cell the grid has just come to.
fn foreshore(g: vec4<f32>) -> f32 {
    if (g.y <= NONE) { return 0.0; }
    let reach = max(params.more.z, 1e-3);
    return 1.0 - smoothstep(0.7 * reach, reach, g.x - g.y);
}

// What the water shader reads of the sand's memory at a cell: sheen, damp, the foam mark, the
// bed. A rock's dome holds no mark: there the mark is -1 (the shader knows a rock by it) less
// how white the water that last ran over it was (0..1, `ROCK_WHITE_S`), so -1 to -2.
fn memory(s: vec4<f32>, g: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(s.x, s.y, select(s.z, -1.0 - saturate(s.z), (u32(g.w) & 2u) != 0u), g.x);
}

// The level a cell with no water to draw is drawn at (`g`: its ground).
fn dry_level(i: i32, j: i32, g: vec4<f32>) -> f32 {
    // Next to water: just under its level, so the drawn waterline comes from the real
    // ground's depth test, not from these cells. (All eight round it: the surface between
    // four cells is drawn from all four, so a dry cell corner to corner with a wet one shares
    // a patch with it.)
    let dirs = array<vec2<i32>, 8>(vec2<i32>(1, 0), vec2<i32>(-1, 0), vec2<i32>(0, 1), vec2<i32>(0, -1),
                                   vec2<i32>(1, 1), vec2<i32>(-1, 1), vec2<i32>(1, -1), vec2<i32>(-1, -1));
    var best = NONE;
    for (var m = 0; m < 8; m++) {
        let k = at(i + dirs[m].x, j + dirs[m].y);
        if (shown(k)) { best = max(best, water[k].x + ground[k].x); }
    }
    if (best > NONE) { return best - 0.01; }
    // Further off: just under its own ground, so a sheet running up a beach meets it there.
    // Never above the still water, though: the mesh between cell centers is a straight
    // chord, and up a bank steeper than the cells (a crag's foot, a river's cut bank) a
    // chord from the waterline to a dry cell drawn just under its own ground runs out of
    // the slope, glassy shards metres above the water (playtest 2026-11-01 item 6). Held
    // under the still level the sheet stays inside the bank, and the ground's depth test
    // still draws the waterline.
    var dry = g.x - 0.05;
    if (g.y > NONE) { dry = min(dry, g.y - 0.05); }
    // Where there is no still level (past the lake's edge: the foot of the wall round a
    // cove) the same is kept by the water nearby: no higher over it than a beach would
    // climb in that distance. The surface's own mesh is coarser than the cells far from the
    // eye (meters between its points across a cove), and a point of it on a wall's top drawn
    // at the wall's height lifts a tent of water up to it: so this reaches that far out.
    for (var r = 2; r <= DRY_REACH; r *= 2) {
        for (var m = 0; m < 8; m++) {
            let k = at(i + dirs[m].x * r, j + dirs[m].y * r);
            if (shown(k)) { dry = min(dry, water[k].x + ground[k].x + DRY_RISE * f32(r) * params.grid.y); }
        }
    }
    return dry;
}

@compute @workgroup_size(16, 16)
fn after(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    let w = work(wg.x, l.xy);
    if (!w.band) { return; }
    let k = w.k;
    let dt = params.grid.w;
    let c = water[k];
    let g = ground[k];
    var s = sand[k];
    let s_was = s;
    var fr = froth[k];
    let fade = exp(-dt / max(params.look.x, 1e-3));
    var level = c.x + g.x;
    var foam = 0.0;
    var flow = vec4<f32>(0.0);
    if (c.x > DRY_M) {
        let v = vec2<f32>(velocity(c.x, c.y), velocity(c.x, c.z));
        // A bore front: the surface steep and the water running into the slope.
        let here = level;
        var lv: array<f32, 4>;
        let nb = array<u32, 4>(at(w.i + 1, w.j), at(w.i - 1, w.j), at(w.i, w.j + 1), at(w.i, w.j - 1));
        for (var m = 0; m < 4; m++) {
            let o = water[nb[m]];
            lv[m] = select(here, o.x + ground[nb[m]].x, o.x > DRY_M);
        }
        let grad = vec2<f32>(lv[0] - lv[1], lv[2] - lv[3]) * (0.5 / params.grid.y);
        var make = 0.0;
        if (length(grad) > BORE_SLOPE && dot(grad, v) < 0.0) { make += BORE_FOAM * dt; }
        // Breaking: the front of a bore, water piling into itself, water thrown at a rock. It
        // foams, drives air under and stirs the sand up.
        let dirs = array<vec2<f32>, 4>(vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(0.0, -1.0));
        var into_wall = 0.0;
        var vel: array<vec2<f32>, 4>;
        for (var m = 0; m < 4; m++) {
            let o = water[nb[m]];
            vel[m] = v;
            if (o.x > DRY_M) {
                vel[m] = vec2<f32>(velocity(o.x, o.y), velocity(o.x, o.z));
            } else if (nb[m] != k && ground[nb[m]].x > level + WALL_M) {
                into_wall = max(into_wall, dot(v, dirs[m]));
            }
        }
        let div = (vel[0].x - vel[1].x + vel[2].y - vel[3].y) * (0.5 / params.grid.y);
        // Two waves meeting head-on: the water a few cells either side running at each other
        // (a bore has still water ahead of it; here both sides come on).
        var closing = vec2<f32>(0.0);
        let far = array<u32, 4>(at(w.i + CLASH_CELLS, w.j), at(w.i - CLASH_CELLS, w.j), at(w.i, w.j + CLASH_CELLS), at(w.i, w.j - CLASH_CELLS));
        let e = water[far[0]];
        let wst = water[far[1]];
        let nth = water[far[2]];
        let sth = water[far[3]];
        if (e.x > DRY_M && wst.x > DRY_M) { closing.x = max(min(velocity(wst.x, wst.y), -velocity(e.x, e.y)), 0.0); }
        if (nth.x > DRY_M && sth.x > DRY_M) { closing.y = max(min(velocity(sth.x, sth.z), -velocity(nth.x, nth.z)), 0.0); }
        let crest = crest_energy(c.x, v, grad, div, into_wall, length(closing));
        flow = vec4<f32>(v, length(closing), 0.0);
        make += CREST_FOAM * crest.x * dt;
        // The air leaves a thin sheet in a moment: it has centimeters to rise.
        let air_life = mix(AIR_THIN_S, AIR_LIFE_S, smoothstep(0.15, 1.0, c.x));
        fr.x = min(fr.x * exp(-dt / air_life) + AIR_RATE * crest.x * dt, 1.0);
        // What throws spray is held a moment, so a meeting that lasts a frame is not missed
        // between two readings.
        let held = fr.y * exp(-dt / CREST_HOLD_S);
        if (crest.x >= held) { fr.w = crest.y; }
        fr.y = max(crest.x, held);
        let stir = dot(v, v) / pow(max(c.x, 0.02), 1.0 / 3.0);
        let want = max(smoothstep(SILT_FROM, SILT_FULL, stir), 0.5 * min(crest.x, 1.0));
        let rate = select(SILT_DOWN_S, SILT_UP_S, want > fr.z);
        fr.z += (want - fr.z) * (1.0 - exp(-dt / rate));
        // The tip of the uprush: thin, fast, toward dry sand.
        let ahead = at(w.i + i32(sign(v.x)), w.j + i32(sign(v.y)));
        if (c.x < TIP_DEPTH_M && length(v) > TIP_SPEED_MS && water[ahead].x <= DRY_M) {
            make += TIP_FOAM * dt;
        }
        // Where a rock's run-off lands in the sea: the streams drive air under and leave a
        // skirt of foam at the rock's foot, white if the water that went over it was, which
        // the swash then carries off. (`ground`'s flags name the rock's nearest cell.)
        let to_rock = u32(g.w) >> 3u;
        if (to_rock != 0u) {
            let step = vec2<i32>(i32(to_rock & 15u), i32((to_rock >> 4u) & 15u)) - 8;
            let rk = at(w.i + step.x, w.j + step.y);
            if (water[rk].x < ROCK_FILM_M) {
                let rs = sand[rk];
                let t_off = -SHEEN_S * log(clamp(rs.x, 1e-3, 1.0));
                let share = 0.85 * exp(-t_off / 1.2) + 0.15 * exp(-t_off / 5.0);
                let pour = share * exp(-length(vec2<f32>(step)) * params.grid.y / RUNOFF_SPREAD_M);
                make += RUNOFF_FOAM * pour * (0.35 + 0.65 * saturate(rs.z)) * dt;
                fr.x = min(fr.x + RUNOFF_AIR * pour * dt, 1.0);
            }
        }
        // A packed white sheet opens into lace in a second (its big bubbles burst); the lace
        // lasts.
        let all = min(clamp(c.w / c.x, 0.0, 1.0) + make, 1.0);
        let thick = max(all - FOAM_THICK, 0.0);
        foam = (all - thick) * fade + thick * exp(-dt / FOAM_THICK_S);
        water[k].w = foam * c.x;
        s = vec4<f32>(1.0, 1.0, s.z, foam);
    } else {
        // Just drained: the foam it carried stays on the sand.
        if (s.x >= 1.0) { s.z = max(s.z, s.w); }
        s.w = 0.0;
        water[k].w = 0.0;
        fr = vec4<f32>(0.0);
        s.x *= exp(-dt / SHEEN_S);
        let table = g.y > NONE && g.x <= g.y + TABLE_M;
        if (!table) { s.y = max(s.y * exp(-dt / DAMP_S), FORESHORE_DAMP * foreshore(g)); }
        s.z *= exp(-dt / MARK_S);
        level = dry_level(w.i, w.j, g);
    }
    // On a rock the bed is its dome, rounder than the rock: a film left draining off it would
    // be drawn as a pool cut through the rock's top. Only water deep enough to be going over
    // the rock is drawn there; the rest is drawn as a dry cell is.
    var drawn = c.x;
    var seen = 1.0;
    // A rock has no sand to stir up into the water over it, and foam stranded on it runs
    // off with the film it lay on: no milky skirt round it, no web of white left on its top.
    // Its mark is how white the water over it is, and for a moment after was: white water
    // pours off a rock a wave broke over, clear water off one a swell only lifted over.
    // Its sheen counts from when the water over it gets too thin to be drawn (the film that
    // is left runs off it for seconds more: that is what the shader draws running).
    if ((u32(g.w) & 2u) != 0u) {
        fr.z = 0.0;
        if (c.x >= ROCK_FILM_M) {
            s.z = max(foam, s_was.z * exp(-dt / ROCK_WHITE_S));
        } else {
            s.x = s_was.x * exp(-dt / SHEEN_S);
            s.z = s_was.z * exp(-dt / ROCK_WHITE_S);
        }
    }
    if ((u32(g.w) & 2u) != 0u && c.x > DRY_M) {
        let over = smoothstep(ROCK_FILM_M, 2.0 * ROCK_FILM_M, c.x);
        level = mix(dry_level(w.i, w.j, g), level, over);
        drawn = c.x * over;
        foam *= over;
        flow *= over;
        seen = over;
    }
    sand[k] = s;
    froth[k] = fr;
    let p = vec2<i32>(w.i, w.j);
    textureStore(out_a, p, vec4<f32>(level, drawn, g.z, foam));
    textureStore(out_b, p, memory(s, g));
    textureStore(out_c, p, fr * seen);
    textureStore(out_d, p, vec4<f32>(flow.xyz, g.y));
}

// What stands in the water this frame (`crate::swash::SwashField::push`): its pressure, over
// every tile stepped (the band reads its neighbours' beds); its wash and foam, over the band.
@compute @workgroup_size(16, 16)
fn push(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    let w = work(wg.x, l.xy);
    let k = w.k;
    let p = (vec2<f32>(f32(w.i), f32(w.j)) + 0.5) * params.grid.y;
    let drag = 1.0 - exp(-STIR_RATE * params.grid.w);
    var head = 0.0;
    var c = water[k];
    for (var m = 0u; m < u32(params.shift.z); m++) {
        let a = pushes[2u * m];
        let r = max(a.z, params.grid.y * 0.75);
        let dist = length(p - a.xy) / r;
        if (dist > 2.0) { continue; }
        let g = exp(-2.0 * dist * dist);
        head = min(head + max(a.w, 0.0) * g, MAX_PRESS_M);
        if (!w.band || c.x <= DRY_M) { continue; }
        let b = pushes[2u * m + 1u];
        if (b.w > 0.5) {
            var v = vec2<f32>(velocity(c.x, c.y), velocity(c.x, c.z));
            v += (b.xy - v) * (drag * g);
            c = vec4<f32>(c.x, c.x * v, c.w);
        }
        c.w = min(c.w + c.x * b.z * g, c.x);
    }
    // What lands on it (`crate::swash::SwashField::pour`): its depth, its momentum, its foam.
    if (w.band) {
        for (var m = 0u; m < u32(params.shift.w); m++) {
            let at = 2u * (MAX_PUSHES + 2u * m);
            let a = pushes[at];
            // Round its middle, or along its line where it lands as a front.
            let across = pushes[at + 2u].xy;
            let rel = p - a.xy;
            let len2 = dot(across, across);
            var along = 0.0;
            if (len2 > 0.0) { along = clamp(dot(rel, across) / len2, -1.0, 1.0); }
            let dist = length(rel - across * along) / max(a.z, params.grid.y * 0.75);
            if (dist > 2.0) { continue; }
            let add = a.w * exp(-2.0 * dist * dist);
            let b = pushes[at + 1u];
            if (add < 0.0) {
                // Drawn up out of it: what is left keeps its speed.
                if (c.x > DRY_M) {
                    let keep = max(c.x + add, 0.0) / c.x;
                    let h = c.x * keep;
                    c = vec4<f32>(h, c.yz * keep, min(c.w * keep + h * b.z * (1.0 - keep), h));
                }
            } else {
                c = vec4<f32>(c.x + add, c.yz + add * b.xy, min(c.w + add * b.z, c.x + add));
            }
        }
    }
    press[k] = head;
    if (w.band) { water[k] = c; }
}

// Per meter, for the shore's wetness and the spray (read back every few frames): how damp
// the sand is, and where the water breaks hardest, how hard, its level there and its velocity.
@compute @workgroup_size(8, 8)
fn reach_damp(@builtin(global_invocation_id) id: vec3<u32>) {
    let block = u32(params.more.x);
    let m = gn() / block;
    if (id.x >= m || id.y >= m) { return; }
    var d = 0.0;
    var best = vec4<f32>(0.0);
    var hot = 0u;
    // For what floats or stands in it: the water over the meter (depth, momentum), and how
    // high it stands.
    var sum = vec3<f32>(0.0);
    var levels = 0.0;
    var wet_cells = 0.0;
    // For the water that falls from a rock's ledges: how hard the rock in this meter is
    // shedding what a wave left on it (the clock `after` feeds the foam at its foot by).
    var shed = 0.0;
    for (var j = 0u; j < block; j++) {
        for (var i = 0u; i < block; i++) {
            let k = (id.y * block + j) * gn() + id.x * block + i;
            d = max(d, sand[k].y);
            if ((u32(ground[k].w) & 2u) != 0u && water[k].x < ROCK_FILM_M) {
                let t_off = -SHEEN_S * log(clamp(sand[k].x, 1e-3, 1.0));
                shed = max(shed, (0.85 * exp(-t_off / 1.2) + 0.15 * exp(-t_off / 5.0)) * (0.35 + 0.65 * saturate(sand[k].z)));
            }
            // Only where the swash runs free: in the strip and past it the water is the
            // lake's own, which the lake answers for.
            let wk = water[k];
            if (wk.x > DRY_M && ground[k].z < 0.5) {
                sum += wk.xyz;
                levels += wk.x + ground[k].x;
                wet_cells += 1.0;
            }
            // For the spray: water deep enough to throw some (a run-up's tip is a film), or
            // thrown against rock.
            var f = froth[k];
            f.y *= max(smoothstep(0.08, 0.3, water[k].x), f.w);
            if (f.y > best.y) {
                best = f;
                hot = k;
            }
        }
    }
    let c = water[hot];
    let o = 4u * (id.y * m + id.x);
    let v = vec2<f32>(velocity(c.x, c.y), velocity(c.x, c.z));
    reach[o] = vec4<f32>(d, best.y, c.x + ground[hot].x, best.w);
    reach[o + 1u] = vec4<f32>(v, shed, 0.0);
    // What throws it up there, for the spray's curtain: the water either side closing on it,
    // or the wall it runs into (the way and the speed, m/s). The curtain stands across that.
    let ai = i32(hot % gn());
    let aj = i32(hot / gn());
    var thrown = vec2<f32>(0.0);
    let e = water[at(ai + CLASH_CELLS, aj)];
    let wst = water[at(ai - CLASH_CELLS, aj)];
    let nth = water[at(ai, aj + CLASH_CELLS)];
    let sth = water[at(ai, aj - CLASH_CELLS)];
    if (e.x > DRY_M && wst.x > DRY_M) { thrown.x = max(min(velocity(wst.x, wst.y), -velocity(e.x, e.y)), 0.0); }
    if (nth.x > DRY_M && sth.x > DRY_M) { thrown.y = max(min(velocity(sth.x, sth.z), -velocity(nth.x, nth.z)), 0.0); }
    let level = c.x + ground[hot].x;
    let dirs = array<vec2<f32>, 4>(vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(0.0, -1.0));
    let nb = array<u32, 4>(at(ai + 1, aj), at(ai - 1, aj), at(ai, aj + 1), at(ai, aj - 1));
    for (var q = 0; q < 4; q++) {
        if (nb[q] != hot && water[nb[q]].x <= DRY_M && ground[nb[q]].x > level + WALL_M) {
            thrown += dirs[q] * max(dot(v, dirs[q]), 0.0);
        }
    }
    let within = (vec2<f32>(f32(hot % gn() % block), f32(hot / gn() % block)) + 0.5) / f32(block) - 0.5;
    reach[o + 3u] = vec4<f32>(within, thrown);
    // A meter mostly dry or mostly the lake's has none to speak of.
    if (wet_cells * 4.0 >= f32(block * block)) {
        reach[o + 2u] = vec4<f32>(sum.x / wet_cells, sum.yz / max(sum.x, H_EPS), levels / wet_cells);
    } else {
        reach[o + 2u] = vec4<f32>(0.0, 0.0, 0.0, NONE);
    }
}

// A fresh bed: the water at rest, the sand dry above the foreshore, nothing drawn.
@compute @workgroup_size(16, 16)
fn rest(@builtin(global_invocation_id) id: vec3<u32>) {
    let k = id.y * gn() + id.x;
    let g = ground[k];
    var h = 0.0;
    if (g.y > NONE) { h = max(g.y - g.x, 0.0); }
    water[k] = vec4<f32>(h, 0.0, 0.0, 0.0);
    sand[k] = vec4<f32>(0.0, foreshore(g), 0.0, 0.0);
    froth[k] = vec4<f32>(0.0);
    targets[k] = vec4<f32>(0.0);
    textureStore(out_a, vec2<i32>(id.xy), vec4<f32>(NONE, 0.0, 1.0, 0.0));
    textureStore(out_b, vec2<i32>(id.xy), memory(sand[k], g));
    textureStore(out_c, vec2<i32>(id.xy), vec4<f32>(0.0));
    textureStore(out_d, vec2<i32>(id.xy), vec4<f32>(0.0, 0.0, 0.0, g.y));
}

// The band drew in where the grid stands (`ground.w`: 1 in the band's tiles): the tiles it
// left are stepped no more, so they go back to rest and are not drawn. Left as they were,
// the waves of that moment stood out there frozen.
@compute @workgroup_size(16, 16)
fn shed(@builtin(global_invocation_id) id: vec3<u32>) {
    let k = id.y * gn() + id.x;
    let g = ground[k];
    if ((u32(g.w) & 1u) != 0u) { return; }
    var h = 0.0;
    if (g.y > NONE) { h = max(g.y - g.x, 0.0); }
    water[k] = vec4<f32>(h, 0.0, 0.0, 0.0);
    froth[k] = vec4<f32>(0.0);
    targets[k] = vec4<f32>(0.0);
    textureStore(out_a, vec2<i32>(id.xy), vec4<f32>(NONE, 0.0, 1.0, 0.0));
    textureStore(out_b, vec2<i32>(id.xy), memory(sand[k], g));
    textureStore(out_c, vec2<i32>(id.xy), vec4<f32>(0.0));
    textureStore(out_d, vec2<i32>(id.xy), vec4<f32>(0.0, 0.0, 0.0, g.y));
}

// The grid moved by `params.shift` cells: carry the water and the sand along (into the
// scratch halves), new cells at rest.
@compute @workgroup_size(16, 16)
fn shift_out(@builtin(global_invocation_id) id: vec3<u32>) {
    let k = id.y * gn() + id.x;
    let src = vec2<i32>(id.xy) + params.shift.xy;
    let g = ground[k];
    var c = vec4<f32>(0.0);
    var s = vec4<f32>(0.0);
    if (all(src >= vec2<i32>(0)) && all(src < vec2<i32>(i32(gn())))) {
        let o = u32(src.y) * gn() + u32(src.x);
        c = water[o];
        s = sand[o];
    } else {
        if (g.y > NONE) { c = vec4<f32>(max(g.y - g.x, 0.0), 0.0, 0.0, 0.0); }
        s.y = foreshore(g);
    }
    water[gn() * gn() + k] = c;
    slopes[k] = s;
}

@compute @workgroup_size(16, 16)
fn shift_in(@builtin(global_invocation_id) id: vec3<u32>) {
    let k = id.y * gn() + id.x;
    water[k] = water[gn() * gn() + k];
    sand[k] = slopes[k];
    // (What breaking left is gone with the move: a second or two of it.)
    froth[k] = vec4<f32>(0.0);
    targets[k] = vec4<f32>(0.0);
    textureStore(out_c, vec2<i32>(id.xy), vec4<f32>(0.0));
    textureStore(out_d, vec2<i32>(id.xy), vec4<f32>(0.0, 0.0, 0.0, ground[k].y));
    textureStore(out_a, vec2<i32>(id.xy), vec4<f32>(NONE, 0.0, 1.0, 0.0));
    textureStore(out_b, vec2<i32>(id.xy), memory(sand[k], ground[k]));
}

// ---------------------------------------------------------------- fronts about to break
// A tall wave about to break, for the water shader to stand up and curl over (`curl_at` in
// water.wgsl; these equations hold such a wave as a long low ramp until it is a bore). Each
// cell looks along the line the front faces, cell by cell, for the front's foot (the lowest
// water ahead) and crest (the highest behind), and writes what every point of that cut
// through the front has in common: the front's height, the length of its face (between an
// eighth of the height over the foot and an eighth under the crest), the trough's level
// ahead of it, and how long it has been breaking (the front's clock, below); and how far
// behind the foot the cell itself lies. `front_spread` then
// averages these over the cells round each: found by each point of the water's mesh for
// itself, from a few looks, they differed from one point to the next by a hand, and the face
// stood in terraces and teeth (2026-12-08).
// (Further ahead than behind: a cell behind the crest still has to find the foot.)
const FRONT_REACH_M: f32 = 4.6;
const FRONT_REACH_BACK_M: f32 = 3.2;
const FRONT_LOOK_M: f32 = 0.5;
const FRONT_STEPS: i32 = 40;
// A front slopes at least this much over its face (rise over run), and counts in full from
// the second; it is this tall from foot to crest (m, in full from the second), and the water
// behind it that much deeper than ahead (a sheet draining down the beach slopes too, with
// the sand under it). Where the water at its foot runs on faster than the water at its top
// by `FRONT_SPILL` times sqrt(g x height) it is no front at all but a spill.
const FRONT_FROM_SLOPE: f32 = 0.05;
const FRONT_FULL_SLOPE: f32 = 0.08;
const FRONT_TALL_FROM_M: f32 = 0.25;
const FRONT_TALL_FULL_M: f32 = 0.38;
const FRONT_SPILL: f32 = 0.3;
// Behind the crest a cell still belongs to the front for this far, m.
const FRONT_BACK_M: f32 = 1.5;
// A front's clock (s since it began to break) starts when its face slopes this much and it
// stands `CLOCK_FROM_DEPTH` times as tall as the water it runs into is deep
// (waves break at about 0.8 of the depth; these equations hold them lower than they are);
// found already steeper than the second slope, it is a bore and starts at `CLOCK_BORE_S`.
// A front counts from `CLOCK_STANDS` of that height for its depth: lower, it is a swell
// passing over deep water and is left as the cells have it.
// A cell reads the clock from this far behind it, m; no clock runs past `CLOCK_MOST_S`.
const CLOCK_FROM_DEPTH: f32 = 0.45;
const CLOCK_STANDS: f32 = 0.6;
const CLOCK_BED_M: f32 = 0.4;
const CLOCK_FROM_SLOPE: f32 = 0.14;
const CLOCK_BORE_SLOPE: f32 = 0.6;
const CLOCK_BORE_S: f32 = 4.0;
const CLOCK_LOOK_M: f32 = 0.75;
const CLOCK_MOST_S: f32 = 30.0;
// Where and when a breaking front's lip lands, as the water's shader draws it (`curl_at` in
// water.wgsl: keep the two alike): the front stands `LAND_PEAK` times its height as it goes
// over, its lip lands `LAND_AFTER` times sqrt(height / g) after the clock starts and
// `LAND_AHEAD` heights ahead of the foot. What it lands on is thrown up for `LAND_SPRAY_S`
// seconds, as hard as `LAND_ENERGY` (many times a bore's own front) and half of it upright
// as off a wall (`LAND_WALL`: the first splash-up rises to about the height of the crest),
// from `LAND_TOP` heights over the trough and on at `LAND_ON` times the wave's speed.
// Fronts lower than `LAND_FROM_M` throw nothing worth it, and in full from the second.
const LAND_PEAK: f32 = 1.35;
const LAND_AFTER: f32 = 2.35;
const LAND_AHEAD: f32 = 0.75;
const LAND_SPRAY_S: f32 = 0.2;
const LAND_ENERGY: f32 = 8.0;
const LAND_WALL: f32 = 0.15;
const LAND_TOP: f32 = 0.6;
const LAND_ON: f32 = 1.8;
const LAND_FROM_M: f32 = 0.4;
const LAND_FULL_M: f32 = 0.6;
const LAND_FOOT_M: f32 = 0.35;
// A landed front this tall (m) starts to leave the water behind it white, and this tall
// leaves it all white.
const LEFT_FROM_M: f32 = 0.4;
const LEFT_FULL_M: f32 = 0.65;
// The roll's top, heights over the trough.
const LEFT_TOP: f32 = 1.1;
// What a roll throws off its top: as hard as this (a bore's own front is 1 to 2), for about
// this long after the landing (s) and this share of it from then on; from this many heights
// behind the foot, on at this many times sqrt(g x height); and this much of a landing's haze.
const ROLL_ENERGY: f32 = 1.5;
const ROLL_SPRAY_S: f32 = 2.5;
const ROLL_SPRAY_OLD: f32 = 0.35;
const ROLL_SPRAY_BACK: f32 = 1.2;
const ROLL_SPRAY_ON: f32 = 1.1;
const ROLL_HAZE: f32 = 0.4;
// How much foam it leaves (of a white sheet) and how much air under it (of all the cells
// hold): rafts of white with lace and pale water between them from the first, not a sheet
// (left all white, the water behind the roll lay as a shelf of snow).
const LEFT_FOAM: f32 = 0.5;
const LEFT_AIR: f32 = 0.7;

// The water at a place between cells (`p` in cells): its level, depth and foam (0..1), over
// the wet cells round it; `w` 0 where there is none.
fn front_water(p: vec2<f32>) -> vec4<f32> {
    let n = f32(gn());
    if (p.x < 0.0 || p.y < 0.0 || p.x > n - 1.0 || p.y > n - 1.0) { return vec4<f32>(0.0); }
    let i = vec2<i32>(floor(p));
    let f = p - floor(p);
    var sum = vec3<f32>(0.0);
    var weight = 0.0;
    for (var c = 0; c < 4; c++) {
        let o = vec2<i32>(c & 1, c >> 1);
        let k = at(i.x + o.x, i.y + o.y);
        let cw = water[k];
        if (cw.x <= DRY_M) { continue; }
        let wo = mix(1.0 - f.x, f.x, f32(o.x)) * mix(1.0 - f.y, f.y, f32(o.y));
        sum += vec3<f32>(cw.x + ground[k].x, cw.x, clamp(cw.w / cw.x, 0.0, 1.0)) * wo;
        weight += wo;
    }
    if (weight < 0.5) { return vec4<f32>(0.0); }
    return vec4<f32>(sum / weight, 1.0);
}

@compute @workgroup_size(16, 16)
fn front_find(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    let w = work(wg.x, l.xy);
    let k = w.k;
    fronts[3u * k] = vec4<f32>(0.0);
    fronts[3u * k + 1u] = vec4<f32>(0.0);
    // (Its clock as the last frame left it stays for the cells ahead to read.)
    fronts[3u * k + 2u] = vec4<f32>(0.0, fronts[3u * k + 2u].y, 0.0, 0.0);
    if (!w.band) { return; }
    let c = water[k];
    let g = ground[k];
    if (c.x < 0.1 || (u32(g.w) & 2u) != 0u) { return; }
    let cell = params.grid.y;
    let here = vec2<f32>(f32(w.i), f32(w.j));
    let r = max(round(FRONT_LOOK_M / cell), 1.0);
    let xp = front_water(here + vec2<f32>(r, 0.0));
    let xm = front_water(here - vec2<f32>(r, 0.0));
    let zp = front_water(here + vec2<f32>(0.0, r));
    let zm = front_water(here - vec2<f32>(0.0, r));
    if (xp.w * xm.w * zp.w * zm.w == 0.0) { return; }
    let grad = vec2<f32>(xp.x - xm.x, zp.x - zm.x) / (2.0 * r * cell);
    let v = vec2<f32>(velocity(c.x, c.y), velocity(c.x, c.z));
    let heading = v / 1.5 - grad / FRONT_FROM_SLOPE;
    let sure = length(heading);
    if (sure < 0.5) { return; }
    let dir = heading / sure;
    let level = c.x + g.x;
    let steps = min(i32(ceil(FRONT_REACH_M / cell)), FRONT_STEPS);
    let steps_back = min(i32(ceil(FRONT_REACH_BACK_M / cell)), FRONT_STEPS);
    // A first look, four places each way: most of the water has no tall front near it.
    var lo = level;
    var hi = level;
    for (var i = 1; i <= 4; i++) {
        let d = f32(steps * i) * 0.25;
        let f = front_water(here + dir * d);
        if (f.w > 0.0) { lo = min(lo, f.x); }
        let b = front_water(here - dir * (f32(steps_back * i) * 0.25));
        if (b.w > 0.0) { hi = max(hi, b.x); }
    }
    if (hi - lo < 0.6 * FRONT_TALL_FROM_M) { return; }
    var ahead: array<f32, 41>;
    var back: array<f32, 41>;
    ahead[0] = level;
    back[0] = level;
    var low = level;
    var low_depth = c.x;
    var high = level;
    var high_depth = c.x;
    var n_ahead = steps;
    var n_back = steps_back;
    var i_low = 0;
    var i_high = 0;
    for (var i = 1; i <= steps; i++) {
        let f = front_water(here + dir * f32(i));
        if (f.w == 0.0) { n_ahead = i - 1; break; }
        ahead[i] = f.x;
        if (f.x < low) { low = f.x; low_depth = f.y; i_low = i; }
    }
    for (var i = 1; i <= steps_back; i++) {
        let f = front_water(here - dir * f32(i));
        if (f.w == 0.0) { n_back = i - 1; break; }
        back[i] = f.x;
        if (f.x > high) { high = f.x; high_depth = f.y; i_high = i; }
    }
    let whole = high - low;
    let tall = smoothstep(FRONT_TALL_FROM_M, FRONT_TALL_FULL_M, min(whole, (high_depth - low_depth) * 1.2));
    if (tall <= 0.0) { return; }
    let foot = low + 0.12 * whole;
    let top = high - 0.12 * whole;
    // The water ahead of the foot is not part of the front.
    if (level <= foot) { return; }
    var to_foot = -1.0;
    var to_edge = 0.0;
    var edge_found = level < top;
    for (var i = 1; i <= n_ahead; i++) {
        if (!edge_found && ahead[i] < top) {
            to_edge = f32(i - 1) + clamp((ahead[i - 1] - top) / max(ahead[i - 1] - ahead[i], 1e-5), 0.0, 1.0);
            edge_found = true;
        }
        if (ahead[i] <= foot) {
            to_foot = f32(i - 1) + clamp((ahead[i - 1] - foot) / max(ahead[i - 1] - ahead[i], 1e-5), 0.0, 1.0);
            break;
        }
    }
    if (to_foot < 0.0) { return; }
    var to_crest = select(f32(n_back), 0.0, level >= top);
    if (level < top) {
        for (var i = 1; i <= n_back; i++) {
            if (back[i] >= top) {
                to_crest = f32(i - 1) + clamp((top - back[i - 1]) / max(back[i] - back[i - 1], 1e-5), 0.0, 1.0);
                break;
            }
        }
    }
    let long = (max(to_foot - to_edge, 0.0) + to_crest) * cell;
    let slope = 0.76 * whole / max(long, 0.08);
    // Water that runs away faster at the foot than at the top is drawn down, not piled up:
    // a spill (a lake's outlet, the backwash), not a wave. In a wave or a bore the water
    // behind runs into the water ahead.
    let at_low = vec2<i32>(round(here + dir * f32(i_low)));
    let at_high = vec2<i32>(round(here - dir * f32(i_high)));
    let wl = water[at(at_low.x, at_low.y)];
    let wh = water[at(at_high.x, at_high.y)];
    let runs = dot(vec2<f32>(velocity(wl.x, wl.y), velocity(wl.x, wl.z)) - vec2<f32>(velocity(wh.x, wh.y), velocity(wh.x, wh.z)), dir);
    let piles = 1.0 - smoothstep(0.0, FRONT_SPILL, runs / sqrt(G * whole));
    var counts = tall * smoothstep(FRONT_FROM_SLOPE, FRONT_FULL_SLOPE, slope) * step(to_edge * cell, FRONT_BACK_M) * piles;
    if (counts <= 0.0) { return; }
    // How long it has been breaking, s: the clock the front carries with it. Each cell takes
    // the most the cells just behind it along the front's way held a frame ago (the front
    // has come on since, by less than that), never from the cells beside it: the break runs
    // along a crest, and each stretch of it throws its lip in its own time. It starts when
    // the face stands steep; a front found already a bore (lost for a moment in the wash,
    // or come round a rock) is not a wave about to break, and starts as a roller.
    var clock = 0.0;
    let look = i32(ceil(CLOCK_LOOK_M / cell));
    for (var i = 0; i <= look; i++) {
        let q = vec2<i32>(round(here - dir * f32(i))) + params.shift.xy;
        if (any(q < vec2<i32>(0)) || any(q >= vec2<i32>(i32(gn())))) { continue; }
        clock = max(clock, fronts[3u * at(q.x, q.y) + 2u].y);
    }
    // (Only a wave tall for the water it runs into stands up and breaks: a boat's wake
    // crossing water deeper than itself stood as a wedge, went over and ran on as a roll of
    // white water. The depth is the trough's, or the bed's under the crest where that lies
    // more than `CLOCK_BED_M` lower still than a beach's slope has it: under a boat's hull
    // the water is thin over a deep bed, and every wave the hull made started its clock
    // there. And a front that runs out over deep water is a swell again, whatever its clock
    // says: there the clock ends.)
    let shoals = whole / max(max(low_depth, high_depth - whole - CLOCK_BED_M), 0.02);
    counts *= smoothstep(CLOCK_STANDS * CLOCK_FROM_DEPTH, CLOCK_FROM_DEPTH, shoals);
    if (counts <= 0.0) { return; }
    if (clock > 0.0) {
        clock += params.grid.w;
    } else if (shoals > CLOCK_FROM_DEPTH) {
        if (slope > CLOCK_BORE_SLOPE) {
            clock = CLOCK_BORE_S;
        } else if (slope > CLOCK_FROM_SLOPE) {
            clock = params.grid.w;
        }
    }
    fronts[3u * k] = vec4<f32>(low, whole, long, min(clock, CLOCK_MOST_S));
    fronts[3u * k + 1u] = vec4<f32>(dir, to_foot * cell, counts);
    fronts[3u * k + 2u].x = min(clock, CLOCK_MOST_S);
    // The spray (`reach_damp` has just told where the water breaks hardest, meter by meter).
    // A front that is going over throws nothing yet: its lip is in the air. Where the lip
    // lands, the water under it is thrown up.
    if (clock <= 0.0) { return; }
    let hh = whole * LAND_PEAK;
    let unit_s = sqrt(hh / G);
    let lands_s = LAND_AFTER * unit_s;
    // White water: from the moment the lip has landed the front is a roll of froth, and what
    // it runs over is left white and full of air behind it, a carpet that opens into lace
    // over seconds as the air comes up (`after` fades both). A bore's own front makes foam
    // only along its steep edge: a breaker a meter tall ran in as a bank of white with
    // clear water right behind it.
    if (clock >= lands_s) {
        let left = counts * smoothstep(LEFT_FROM_M, LEFT_FULL_M, whole);
        if (left > 0.0) {
            water[k].w = max(c.w, LEFT_FOAM * left * c.x);
            froth[k].x = max(froth[k].x, LEFT_AIR * left);
        }
        // And it goes on throwing drops and a haze off its top as it runs, most in its first
        // seconds: its top stands over the cells' own front as the water's shader draws it
        // (what the cells' front throws from its own level flies unseen inside the roll).
        if (left > 0.0 && clock > lands_s + LAND_SPRAY_S && to_foot * cell <= LAND_FOOT_M) {
            let young = exp(-(clock - lands_s) / ROLL_SPRAY_S);
            let energy = ROLL_ENERGY * left * mix(ROLL_SPRAY_OLD, 1.0, young);
            let p = here + dir * (to_foot - ROLL_SPRAY_BACK * whole / cell);
            let q = vec2<i32>(round(p));
            if (all(q >= vec2<i32>(0)) && all(q < vec2<i32>(i32(gn())))) {
                let kq = at(q.x, q.y);
                let blk = u32(params.more.x);
                let o = 4u * ((u32(q.y) / blk) * (gn() / blk) + u32(q.x) / blk);
                if (water[kq].x >= 0.05 && (u32(ground[kq].w) & 2u) == 0u && energy >= reach[o].y) {
                    reach[o] = vec4<f32>(reach[o].x, energy, low + LEFT_TOP * whole, 0.0);
                    reach[o + 1u] = vec4<f32>(dir * ROLL_SPRAY_ON * sqrt(G * whole), reach[o + 1u].z, ROLL_HAZE * young * left);
                    reach[o + 3u] = vec4<f32>(fract((p + 0.5) / f32(blk)) - 0.5, vec2<f32>(0.0));
                }
            }
        }
    }
    if (clock >= CLOCK_BORE_S) { return; }
    let block = u32(params.more.x);
    let m = gn() / block;
    if (clock < lands_s) {
        reach[4u * ((u32(w.j) / block) * m + u32(w.i) / block)].y = 0.0;
    }
    if (to_foot * cell > LAND_FOOT_M) { return; }
    let hard = counts * smoothstep(LAND_FROM_M, LAND_FULL_M, whole);
    let since = clock - lands_s;
    if (since < 0.0 || since > LAND_SPRAY_S) { return; }
    let p = here + dir * (to_foot + LAND_AHEAD * hh / cell);
    let q = vec2<i32>(round(p));
    if (any(q < vec2<i32>(0)) || any(q >= vec2<i32>(i32(gn())))) { return; }
    let kq = at(q.x, q.y);
    if (water[kq].x < 0.05 || (u32(ground[kq].w) & 2u) != 0u) { return; }
    let energy = LAND_ENERGY * hard;
    let o = 4u * ((u32(q.y) / block) * m + u32(q.x) / block);
    if (energy < reach[o].y) { return; }
    let within = fract((p + 0.5) / f32(block)) - 0.5;
    // (It leaves the top of the white water the landing heaves up, not the trough under
    // it, and faster than the wave runs: slower, it fell back into the roll unseen.)
    reach[o] = vec4<f32>(reach[o].x, energy, water[kq].x + ground[kq].x + LAND_TOP * hh, LAND_WALL);
    // (The last of these tells the spray a landing from all other breaking.)
    reach[o + 1u] = vec4<f32>(dir * LAND_ON * sqrt(G * hh), reach[o + 1u].z, hard);
    reach[o + 3u] = vec4<f32>(within, vec2<f32>(0.0));
}

@compute @workgroup_size(16, 16)
fn front_spread(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>) {
    let w = work(wg.x, l.xy);
    let p = vec2<i32>(w.i, w.j);
    var a = vec4<f32>(0.0);
    var b = vec4<f32>(0.0);
    if (w.band) {
        let m = i32(gn()) - 1;
        for (var dj = -2; dj <= 2; dj++) {
            for (var di = -2; di <= 2; di++) {
                let q = vec2<i32>(w.i + di, w.j + dj);
                if (q.x < 0 || q.y < 0 || q.x > m || q.y > m) { continue; }
                let k = at(q.x, q.y);
                // (A tile out of the band is not looked over: what it held when it left stays.)
                if ((u32(ground[k].w) & 1u) == 0u) { continue; }
                let fb = fronts[3u * k + 1u];
                if (fb.w <= 0.0) { continue; }
                a += fronts[3u * k] * fb.w;
                // (How far behind the foot THIS cell lies, by that one's reckoning.)
                let behind = fb.z + dot(vec2<f32>(f32(di), f32(dj)), fb.xy) * params.grid.y;
                b += vec4<f32>(fb.xy, behind, 1.0) * fb.w;
            }
        }
    }
    textureStore(out_e, p, a / 25.0);
    textureStore(out_f, p, b / 25.0);
    // The clock, kept for the next frame.
    let own = 3u * w.k + 2u;
    fronts[own].y = fronts[own].x;
}

// Which square meters of the grid hold a front, or have one within a quarter of a meter and
// the cells `front_spread` spreads it over: the water shader draws its fine tiles (a meter
// wide, `FINE_TILE_M` in water.wgsl) only there, and asks once a tile here, not nine times a
// point of every tile.
const FRONT_TILE_M: f32 = 1.0;
@compute @workgroup_size(8, 8)
fn front_tiles(@builtin(global_invocation_id) id: vec3<u32>) {
    let cell = params.grid.y;
    let n = i32(gn());
    let at_tile = vec2<i32>(id.xy);
    if (any(at_tile >= vec2<i32>(textureDimensions(out_t)))) { return; }
    var live = 0.0;
    if (f32(min(at_tile.x, at_tile.y)) * FRONT_TILE_M < f32(n) * cell) {
        let margin = i32(ceil(0.25 * FRONT_TILE_M / cell)) + 3;
        let lo = max(vec2<i32>(floor(vec2<f32>(at_tile) * FRONT_TILE_M / cell)) - margin, vec2<i32>(0));
        let hi = min(vec2<i32>(ceil(vec2<f32>(at_tile + 1) * FRONT_TILE_M / cell)) + margin, vec2<i32>(n - 1));
        for (var j = lo.y; j <= hi.y && live == 0.0; j++) {
            for (var i = lo.x; i <= hi.x; i++) {
                let k = at(i, j);
                if ((u32(ground[k].w) & 1u) != 0u && fronts[3u * k + 1u].w > 0.0) {
                    live = 1.0;
                    break;
                }
            }
        }
    }
    textureStore(out_t, at_tile, vec4<f32>(live, 0.0, 0.0, 0.0));
}
