// The burning gas of a flame volume: a box of cells round a fire, each holding the gas's
// velocity and how hot, how rich in unburnt fuel, how short of oxygen and how sooty it is. A
// step moves the gas along itself, feeds fuel in where the fire burns (out of cracks that
// stay where they are: `jets`), folds air into it, burns it where it has air and is hot
// enough, lets the heat lift it, and keeps the flow from piling up or going through the
// wood (volume.rs runs the passes in that order). Requires lib_types.
//
// The gas solver is the usual one for smoke and fire on a grid (Stam's stable fluids with
// Fedkiw, Stam and Jensen's vorticity confinement, and Selle et al.'s corrected advection for
// what the gas carries); the burning follows the fire triangle: fuel, oxygen and heat, each
// of which can be what holds a flame back.

struct Sim {
    dims: vec4<u32>,      // cells along x, y, z; 1 when the box starts afresh
    shift_dt: vec4<f32>,  // cells the box moved since the last step (xyz), the step (s)
    voxel: vec4<f32>,     // cell size (m), box width (m), the feed's clock (s, slowed by `volume_pace`), seed
    wind: vec4<f32>,      // wind (m/s) xyz, the air's temperature (K)
    tune: vec4<f32>,      // sootiness of the fuel, buoyancy, swirl kept, gusting of the flames
};

@group(0) @binding(0) var<uniform> sim: Sim;

// Moving the gas, and burning it.
@group(1) @binding(0) var a_vel: texture_3d<f32>;
@group(1) @binding(1) var a_state: texture_3d<f32>;
@group(1) @binding(2) var a_curl: texture_3d<f32>;
@group(1) @binding(3) var samp: sampler;
@group(1) @binding(4) var out_vel: texture_storage_3d<rgba16float, write>;
@group(1) @binding(5) var out_state: texture_storage_3d<rgba16float, write>;
@group(1) @binding(6) var b_pred: texture_3d<f32>;
@group(1) @binding(7) var b_source: texture_2d<f32>;
// The passes that only read cells and their neighbours.
@group(1) @binding(8) var g_a: texture_3d<f32>;
@group(1) @binding(9) var g_b: texture_3d<f32>;
@group(1) @binding(10) var g_c: texture_3d<f32>;
@group(1) @binding(11) var g_out16: texture_storage_3d<rgba16float, write>;
@group(1) @binding(12) var g_out32: texture_storage_3d<r32float, write>;
// Burning only: where the flames over each column stand from, and how tall (cells).
@group(1) @binding(13) var b_span: texture_2d<f32>;
// The wood in the box (volume.rs `Slot::wood`), a texel a cell: x inside it, y how much gas
// its skin gives off here, z how far the nearest wood is (0 at it .. 1 free of it).
@group(1) @binding(14) var wood: texture_3d<f32>;

// What a cell carries (`state`): x how hot (thousands of kelvin above the air), y unburnt
// fuel gas, z oxygen used up (0 fresh air .. 1 none left), w soot. All zero is still, fresh air.

// Fuel gas needs this many times its own share of air to burn out: the richer the gas a fire
// gives off, the farther it rises before it has found its air, and the taller the flame.
const AIR_PER_FUEL: f32 = 3.0;
// Below this share of its oxygen, air smothers a flame.
const LEAST_AIR: f32 = 0.3;
// Fuel gas catches from here up (K), fully 250 K above.
const CATCH_K: f32 = 590.0;
// Wood gas burning in air gets no hotter than this (K).
const HOTTEST_K: f32 = 2090.0;
// The fire's bed holds the gas above it at least this hot (thousands of kelvin above the air).
const BED_HEAT: f32 = 0.78;
// The share of its oxygen the air in the fire's bed keeps.
const BED_AIR: f32 = 0.7;
// Cells on a side of an occupancy brick (flame_volume.wgsl BRICK).
const BRICK: i32 = 4;
// How many jets of fuel gas fit across a box (see `jets`).
const JETS_ACROSS: f32 = 9.0;
// How fast eddies smaller than a cell fold air into the gas of a flame a meter tall, a second
// (see cs_burn), and the share of that at the wood itself, where a flame is smooth.
const MIX: f32 = 1.8;
const MIX_AT_WOOD: f32 = 0.4;

fn cells() -> vec3<i32> { return vec3<i32>(sim.dims.xyz); }

fn in_box(c: vec3<i32>) -> bool {
    return all(c >= vec3<i32>(0)) && all(c < cells());
}

// Wood fills the cell: the gas goes round it.
fn is_wood(c: vec3<i32>) -> bool {
    return in_box(c) && textureLoad(wood, c, 0).x > 0.5;
}

// How free of the wood a place is, by how far off the nearest is (`wood`'s z): 0 at a
// flame's foot, which stays where its wood is, 1 a hand and more away.
fn free_of_wood(far: f32) -> f32 {
    return smoothstep(0.08, 0.8, far);
}

// A value kept within bounds, and `otherwise` when it isn't a number.
fn kept(x: f32, lo: f32, hi: f32, otherwise: f32) -> f32 {
    if (x >= lo && x <= hi) { return x; }
    if (x > hi) { return hi; }
    if (x < lo) { return lo; }
    return otherwise;
}

// Where the gas now in cell `src` of the box (as it stood last step) was a step ago, in cells:
// back along the velocity halfway there (the midpoint rule keeps eddies round).
fn came_from(src: vec3<i32>) -> vec3<f32> {
    let k = sim.shift_dt.w / sim.voxel.x;
    let x = vec3<f32>(src) + 0.5;
    let v0 = textureLoad(a_vel, src, 0).xyz;
    let mid = x - clamp(v0 * (0.5 * k), vec3<f32>(-3.0), vec3<f32>(3.0));
    let v1 = textureSampleLevel(a_vel, samp, mid / vec3<f32>(cells()), 0.0).xyz;
    var back = x - clamp(v1 * k, vec3<f32>(-6.0), vec3<f32>(6.0));
    // Nothing comes up through the ground.
    back.y = max(back.y, 0.5);
    return back;
}

// The air outside the box: the wind, along the ground.
fn outside_air() -> vec3<f32> {
    return vec3<f32>(sim.wind.x, 0.0, sim.wind.z);
}

// Pass 1: carry the velocity and what the gas holds along the flow (a first guess for the
// latter, which pass 2 corrects), then push the gas: heat lifts it, eddies are kept spinning,
// the wind leans on it.
@compute @workgroup_size(4, 4, 4)
fn cs_advect(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= sim.dims.xyz)) { return; }
    let c = vec3<i32>(id);
    let n = cells();
    let nf = vec3<f32>(n);
    let src = c + vec3<i32>(sim.shift_dt.xyz);
    if (!in_box(src) || sim.dims.w == 1u) {
        // The box moved over fresh air here.
        textureStore(out_vel, c, vec4<f32>(select(outside_air(), vec3<f32>(0.0), c.y == 0), 0.0));
        textureStore(out_state, c, vec4<f32>(0.0));
        return;
    }
    let dt = sim.shift_dt.w;
    let back = came_from(src);
    var v = outside_air();
    var s = vec4<f32>(0.0);
    if (all(back >= vec3<f32>(0.0)) && all(back <= nf)) {
        let uvw = back / nf;
        v = textureSampleLevel(a_vel, samp, uvw, 0.0).xyz;
        s = textureSampleLevel(a_state, samp, uvw, 0.0);
    }

    // Hot gas is light: it rises as its temperature stands above the air's. Soot that has
    // cooled weighs a little.
    let warm = s.x * 1000.0 / sim.wind.w;
    let cool = 1.0 - smoothstep(0.3, 0.9, s.x);
    v.y += (sim.tune.y * min(warm, 6.5) - 0.5 * s.w * cool) * dt;

    // Where the gas is hot or sooty, keep its eddies: the grid smears small swirls away, so
    // push each back up toward where the spinning is strongest (vorticity confinement).
    let plume = saturate(smoothstep(0.04, 0.33, s.x) + smoothstep(0.03, 0.3, s.w));
    let w = textureLoad(a_curl, src, 0);
    if (plume > 0.0 && w.w > 1e-3) {
        let hi = n - vec3<i32>(1);
        let g = vec3<f32>(
            textureLoad(a_curl, clamp(src + vec3<i32>(1, 0, 0), vec3<i32>(0), hi), 0).w
                - textureLoad(a_curl, clamp(src - vec3<i32>(1, 0, 0), vec3<i32>(0), hi), 0).w,
            textureLoad(a_curl, clamp(src + vec3<i32>(0, 1, 0), vec3<i32>(0), hi), 0).w
                - textureLoad(a_curl, clamp(src - vec3<i32>(0, 1, 0), vec3<i32>(0), hi), 0).w,
            textureLoad(a_curl, clamp(src + vec3<i32>(0, 0, 1), vec3<i32>(0), hi), 0).w
                - textureLoad(a_curl, clamp(src - vec3<i32>(0, 0, 1), vec3<i32>(0), hi), 0).w,
        );
        let gl = length(g);
        if (gl > 1e-4) {
            let f = cross(g / gl, w.xyz) * (sim.tune.z * sim.voxel.x * plume * dt);
            v += clamp(f, vec3<f32>(-2.0), vec3<f32>(2.0));
        }
    }

    // Flames dance: the air they draw in stumbles over itself and pushes the hot gas about,
    // in slow wide sways and in quicker ones a hand across, so a flame snakes as it rises.
    // (Not at a flame's foot: there the gas has only just left the wood, and the flame
    // stands where its wood is.)
    let here = textureLoad(wood, c, 0);
    let hot = saturate((s.x - 0.15) / 0.9) * free_of_wood(here.z);
    if (hot > 0.0) {
        let q = (vec3<f32>(src) + 0.5) * sim.voxel.x * (9.0 / sim.voxel.y) + vec3<f32>(sim.voxel.w);
        let t = sim.voxel.z;
        let p1 = 2.6 * q.x + 1.8 * q.z + 1.4 * q.y + 4.6 * t;
        let p2 = 2.8 * q.z - 1.9 * q.x + 1.2 * q.y - 5.3 * t;
        let p3 = 1.4 * q.x - 1.6 * q.z - 1.7 * q.y + 3.1 * t;
        let f1 = 6.1 * q.x - 4.3 * q.z + 5.2 * q.y - 11.0 * t;
        let f2 = 5.7 * q.z + 4.9 * q.x + 4.4 * q.y - 13.0 * t;
        let push = vec2<f32>(
            sin(p1) * cos(p2) + 0.45 * sin(p3) + 1.5 * sin(f1) * cos(f2 + 0.6),
            cos(p1) * sin(p2 + 1.3) + 0.45 * cos(p3 + 0.7) + 1.5 * cos(f1 + 2.1) * sin(f2),
        );
        let gust = push * (sim.tune.w * hot * sqrt(sim.voxel.y / 3.0) * dt);
        v.x += gust.x;
        v.z += gust.y;
    }

    // The wind carries the air in the box with it. Not the hot gas: a flame's column stands
    // in the wind like a post, and leans only as the air it draws in pushes it over.
    let lean = min(dt * 1.2, 0.5) * (1.0 - smoothstep(0.08, 0.4, s.x));
    v.x += (sim.wind.x - v.x) * lean;
    v.z += (sim.wind.z - v.z) * lean;
    v *= exp(-0.6 * dt);
    // The ground, and the burning thing itself under its skin of flames: the gas goes round
    // it and up its sides, not through it.
    let bed = textureLoad(b_source, c.xz, 0);
    if (c.y == 0 || here.x > 0.5 || (bed.x > 0.0 && bed.z > 0.0 && f32(c.y) + 1.5 < bed.y)) {
        v = vec3<f32>(0.0);
    }
    let speed = length(v);
    if (speed > 30.0) { v *= 30.0 / speed; }
    v = vec3<f32>(kept(v.x, -30.0, 30.0, 0.0), kept(v.y, -30.0, 30.0, 0.0), kept(v.z, -30.0, 30.0, 0.0));
    textureStore(out_vel, c, vec4<f32>(v, 0.0));
    textureStore(out_state, c, s);
}

// Fuel coming off the fire's bed in column (x, z) at height y (cells): how rich, and how tall
// the flame over it should stand (cells, 0 none).
struct Feed {
    rich: f32,
    tall: f32,
    from_y: f32,
};

// Three numbers 0..1 for a place on the bed and a turn of its jet.
fn jet_dice(cell: vec2<f32>, turn: f32) -> vec3<f32> {
    let k = cell + vec2<f32>(sim.voxel.w * 7.3, turn * 3.17);
    return vec3<f32>(hash12(k), hash12(k + vec2<f32>(41.7, 17.3)), hash12(k + vec2<f32>(-23.1, 59.9)));
}

// Wood doesn't give off its gas evenly: it comes out of cracks and along edges. So a wood
// fire is many flames, each a ribbon over the crack that feeds it, and no two alike. A crack
// stays where it is: a flame's foot doesn't wander over its log. How hard it blows comes and
// goes, each crack in its own time, and now and then one goes out for a while. How rich the
// gas is at `at` (in jets across; a jet is a short line) at height `up` (in jets): 0 between
// jets, up to 1 in the richest.
fn jets(at: vec2<f32>, up: f32, thin: f32) -> f32 {
    let home = floor(at);
    // A jet takes its time: slower in a bigger fire.
    let pace = sim.voxel.z / sqrt(max(sim.voxel.y, 0.3) / 1.5);
    var most = 0.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let cell = home + vec2<f32>(f32(i), f32(j));
            let dice = jet_dice(cell, 0.0);
            let more = jet_dice(cell + vec2<f32>(13.0, 5.0), 0.0);
            let beat = pace * (0.35 + 0.5 * dice.x) + more.x * 17.0;
            let turn = floor(beat);
            let life = beat - turn;
            let blow = mix(jet_dice(cell, turn + 1.0).x, jet_dice(cell, turn + 2.0).x,
                life * life * (3.0 - 2.0 * life));
            let burns = smoothstep(0.2, 0.45, blow) * (0.7 + 0.3 * blow);
            if (burns <= 0.0) { continue; }
            // The crack: a short line, any way round, leaning as it goes up through the bed.
            let angle = 6.2832 * dice.y + 0.35 * up;
            let along = vec2<f32>(cos(angle), sin(angle));
            let mid = cell + 0.5 + (vec2<f32>(dice.z, more.x) - 0.5) * 0.55 + along.yx * (0.12 * up);
            let d = at - mid;
            let reach = 0.3 + 0.3 * more.y;
            let a = dot(d, along) / reach;
            let b = dot(d, vec2<f32>(-along.y, along.x)) / thin;
            let shape = 1.0 - smoothstep(0.45, 1.0, sqrt(a * a + b * b));
            most = max(most, shape * burns * (0.35 + 0.65 * more.z));
        }
    }
    return most;
}

fn feed_at(c: vec3<i32>) -> Feed {
    // strength, from height (cells), to height (cells; less than none over the embers of a
    // fire of logs, which lie too low to stand in the gas's way), flame height (cells)
    let t = textureLoad(b_source, c.xz, 0);
    var f: Feed;
    let p = (vec3<f32>(vec3<i32>(c.x, 0, c.z)) + 0.5) * sim.voxel.x * (14.0 / sim.voxel.y);
    let span = textureLoad(b_span, c.xz, 0);
    f.tall = span.y;
    f.from_y = span.x;
    f.rich = 0.0;
    let y = f32(c.y) + 0.5;
    let skin = textureLoad(wood, c, 0);
    let bed = t.x > 0.0 && y >= t.y && y <= abs(t.z);
    let log = skin.y > 0.0 && skin.x < 0.5;
    if (bed || log) {
        // Jets stand a tenth of the box apart, and are no thinner than the grid can carry.
        let apart = max(sim.voxel.y / JETS_ACROSS, 5.0 * sim.voxel.x);
        let at = (vec2<f32>(c.xz) + 0.5) * sim.voxel.x / apart;
        let thin = max(0.24, 1.6 * sim.voxel.x / apart);
        let jet = jets(at, (y - select(t.y, 0.0, log)) * sim.voxel.x / apart, thin);
        // (Between the jets the wood only smoulders: a little gas, and small flames, which
        // come and go where they are.)
        let breath = sim.voxel.z * 0.7 / sqrt(sim.voxel.y / 3.0);
        let low = value_noise3(vec3<f32>(p.x * 1.9 + sim.voxel.w, breath, p.z * 1.9));
        let smoulder = 0.05 + 0.3 * smoothstep(0.55, 0.8, low);
        if (bed) {
            // Embers glow more than they flame: their jets are a tenth of a burning thing's.
            f.rich = t.x * (smoulder + select(4.5, 0.4, t.z < 0.0) * jet);
        }
        // (A log's gas comes out of its cracks, hard: between them it only chars.)
        if (log) { f.rich = max(f.rich, skin.y * (0.3 * smoulder + 6.0 * jet)); }
    }
    return f;
}

// Pass 2: correct the first guess of what the gas carries (the guess, carried back again,
// should give what was there: half the miss is added, within what the cells it came from
// held), then feed the fire and burn.
@compute @workgroup_size(4, 4, 4)
fn cs_burn(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= sim.dims.xyz)) { return; }
    let c = vec3<i32>(id);
    let n = cells();
    let nf = vec3<f32>(n);
    let dt = sim.shift_dt.w;
    let src = c + vec3<i32>(sim.shift_dt.xyz);
    var s = textureLoad(b_pred, c, 0);
    if (in_box(src) && sim.dims.w != 1u) {
        let back = came_from(src);
        if (all(back >= vec3<f32>(0.5)) && all(back <= nf - 0.5)) {
            let ahead = vec3<f32>(c) + 0.5 + (vec3<f32>(src) + 0.5 - back);
            let again = textureSampleLevel(b_pred, samp, ahead / nf, 0.0);
            let was = textureLoad(a_state, src, 0);
            let fixed = s + 0.5 * (was - again);
            let b0 = vec3<i32>(floor(back - 0.5));
            var lo = vec4<f32>(1e9);
            var hi = vec4<f32>(-1e9);
            for (var k = 0; k < 8; k++) {
                let o = vec3<i32>(k & 1, (k >> 1) & 1, (k >> 2) & 1);
                let t = textureLoad(a_state, clamp(b0 + o, vec3<i32>(0), n - vec3<i32>(1)), 0);
                lo = min(lo, t);
                hi = max(hi, t);
            }
            s = clamp(fixed, lo, hi);
        }
    }
    var heat = s.x;
    var fuel = s.y;
    var air = 1.0 - s.z;
    var soot = s.w;
    let amb = sim.wind.w;

    let feed = feed_at(c);
    // Eddies smaller than a cell fold fresh air into the gas, as it rises: the faster the
    // farther it has come from the wood (a flame is smooth at its foot and torn at its tip),
    // and the slower the bigger the fire, whose eddies are bigger. The air lets the fuel in
    // the gas burn, and cools what has none left: a tongue of flame lasts as long as its
    // fuel does, and ends where that runs out, not at a height.
    if (heat > 0.01 || fuel > 0.001) {
        // (Over a burning thing that has no wood drawn, a crate or a bale, the flame's foot
        // is the skin its gas comes off.)
        let bed = textureLoad(b_source, c.xz, 0);
        let above = select(1.0, smoothstep(0.0, 0.3 * feed.tall, f32(c.y) + 0.5 - bed.z), bed.x > 0.0 && bed.z > 0.0);
        let free = min(free_of_wood(textureLoad(wood, c, 0).z), above);
        let reach_m = max(feed.tall * sim.voxel.x, 0.2);
        let m = min(MIX * mix(MIX_AT_WOOD, 1.0, free) / sqrt(reach_m) * dt, 0.4);
        heat *= 1.0 - m;
        fuel *= 1.0 - m;
        soot *= 1.0 - 0.5 * m;
        air += (1.0 - air) * m;
    }
    if (feed.rich > 0.0) {
        fuel = max(fuel, feed.rich);
        // (The bed between two tongues is no hotter than its embers.)
        heat = max(heat, BED_HEAT * smoothstep(0.02, 0.3, feed.rich));
        // Air is drawn in through the bed (between the logs, the stems): the gas starts
        // out part mixed, and the heart of the flame burns too.
        air = max(air, BED_AIR);
    }

    // Burning: as fast as the scarcer of fuel and air allows, faster the hotter it is, and
    // not at all below the temperature fuel gas catches at or in air that is spent.
    var k = amb + heat * 1000.0;
    var burnt = 0.0;
    if (fuel > 1e-4 && air > LEAST_AIR && k > CATCH_K) {
        let hot_enough = smoothstep(CATCH_K, CATCH_K + 250.0, k);
        let air_enough = smoothstep(LEAST_AIR, LEAST_AIR + 0.35, air);
        // Arrhenius' law, as 1 at 1600 K.
        let quick = clamp(exp(-2600.0 / k) / exp(-2600.0 / 1600.0), 0.05, 3.2);
        let can = min(fuel, air / AIR_PER_FUEL);
        burnt = min(17.5 * can * hot_enough * air_enough * quick * dt, can * 0.9);
        // The heat takes the gas toward the hottest this fuel burns in air, slower as it nears.
        let room = pow(saturate((HOTTEST_K - k) / (HOTTEST_K - amb)), 0.55);
        heat += burnt * 7.2 * (0.14 + 0.86 * room);
        heat = min(heat, (HOTTEST_K - amb) / 1000.0 + 0.1);
        fuel -= burnt;
        air -= burnt * AIR_PER_FUEL;
        k = amb + heat * 1000.0;
    }
    let rate = burnt / max(dt, 1e-4);

    // Soot forms where hot gas has more fuel than its air can burn, burns away where it is
    // very hot and has air, and thins as it leaves (the smoke proper is the smoke module's).
    let rich = clamp(fuel * AIR_PER_FUEL / max(air, 1e-3), 0.0, 5.0);
    if (k > 740.0 && (fuel > 0.004 || rate > 0.04)) {
        soot += sim.tune.x * (1.3 * fuel + 0.16 * rate) * (0.3 + 1.25 * smoothstep(0.65, 1.85, rich))
            * smoothstep(740.0, 1280.0, k) * 2.2 * dt;
    }
    if (k > 1120.0) {
        soot -= soot * smoothstep(1120.0, 1800.0, k) * smoothstep(0.35, 2.1, air) * 2.1 * dt;
    }
    soot *= 1.0 - 0.45 * dt;

    // No flame stands much taller than its fire should: what gas is still burning half as
    // high again is put out, with what soot is left trailing off above it as smoke.
    if (feed.tall > 0.0) {
        let up = (f32(c.y) + 0.5 - feed.from_y) / feed.tall;
        let over = smoothstep(1.2, 1.7, up);
        fuel *= exp(-dt * 22.0 * over);
        heat *= exp(-dt * 15.0 * over);
        // (Most of a flame's soot burns up at its tip; a wisp gets away.)
        soot *= exp(-dt * 7.0 * over);
    }

    // Cooling: glowing soot radiates its heat away (as the fourth power of temperature), and
    // the air around takes the rest.
    let glow = clamp(0.14 + 0.72 * (0.28 + 0.85 * soot), 0.1, 1.45);
    let k4 = pow(min(k / 1520.0, 2.5), 4.0) - pow(amb / 1520.0, 4.0);
    heat -= (glow * max(k4, 0.0) * 420.0 + (k - amb) * 0.44) * dt / 1000.0;

    // Fresh air finds its way back into gas that isn't burning.
    if (rate < 0.01 && k < 560.0) { air += (1.0 - air) * min(2.6 * dt, 0.28); }

    // What reaches the box's top and sides leaves: it fades out there instead of piling up
    // against a wall that isn't in the world.
    let f = (vec3<f32>(c) + 0.5) / nf;
    let side = min(min(f.x, 1.0 - f.x), min(f.z, 1.0 - f.z));
    let leave = max(smoothstep(0.88, 1.0, f.y), 1.0 - smoothstep(0.0, 0.07, side));
    fuel *= 1.0 - min(12.0 * leave * dt, 1.0);
    soot *= 1.0 - min(7.0 * leave * dt, 1.0);
    heat *= 1.0 - min(5.0 * leave * dt, 1.0);
    air += (1.0 - air) * min(4.0 * leave * dt, 1.0);

    textureStore(out_state, c, vec4<f32>(
        kept(heat, 0.0, 3.0, 0.0),
        kept(fuel, 0.0, 2.0, 0.0),
        kept(1.0 - air, 0.0, 1.0, 0.0),
        kept(soot, 0.0, 4.0, 0.0),
    ));
}

// Velocity of the cell at `c` for the pressure passes: the ground stands still, and past the
// open sides and top the gas moves as the last cell inside does.
fn vel_at(c: vec3<i32>) -> vec3<f32> {
    if (c.y < 0 || is_wood(c)) { return vec3<f32>(0.0); }
    return textureLoad(g_a, clamp(c, vec3<i32>(0), cells() - vec3<i32>(1)), 0).xyz;
}

// Pass 3: how much the flow piles up in each cell (its divergence, times the cell's area),
// less the swelling burning gas is owed: gas that heats up takes more room.
// g_a: velocity after pass 1; g_b: what the gas carries after pass 2; g_c: before it burnt.
@compute @workgroup_size(4, 4, 4)
fn cs_divergence(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= sim.dims.xyz)) { return; }
    let c = vec3<i32>(id);
    let h = sim.voxel.x;
    let d = vel_at(c + vec3<i32>(1, 0, 0)).x - vel_at(c - vec3<i32>(1, 0, 0)).x
        + vel_at(c + vec3<i32>(0, 1, 0)).y - vel_at(c - vec3<i32>(0, 1, 0)).y
        + vel_at(c + vec3<i32>(0, 0, 1)).z - vel_at(c - vec3<i32>(0, 0, 1)).z;
    let now = textureLoad(g_b, c, 0).x;
    let before = textureLoad(g_c, c, 0).x;
    let k = sim.wind.w + now * 1000.0;
    let swell = min(0.75 * max(now - before, 0.0) * 1000.0 / k / max(sim.shift_dt.w, 1e-4), 14.0);
    textureStore(g_out32, c, vec4<f32>(h * h * (d * 0.5 / h - swell), 0.0, 0.0, 0.0));
}

// Pressure of the cell at `c`, seen from the cell `seen`: the ground and wood push back as
// hard as they are pushed, and the open air past the sides and top doesn't push at all.
fn pressure_at(c: vec3<i32>, seen: vec3<i32>) -> f32 {
    if (c.y < 0 || is_wood(c)) { return textureLoad(g_a, seen, 0).x; }
    if (!in_box(c)) { return 0.0; }
    return textureLoad(g_a, c, 0).x;
}

// Pass 4, run several times: relax the pressure toward the one that would undo the piling up
// (Jacobi's iteration; it starts from the last step's answer, which is nearly this one's).
// g_a: pressure; g_b: pass 3's result.
@compute @workgroup_size(4, 4, 4)
fn cs_pressure(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= sim.dims.xyz)) { return; }
    let c = vec3<i32>(id);
    if (sim.dims.w == 1u) {
        textureStore(g_out32, c, vec4<f32>(0.0));
        return;
    }
    let sum = pressure_at(c + vec3<i32>(1, 0, 0), c) + pressure_at(c - vec3<i32>(1, 0, 0), c)
        + pressure_at(c + vec3<i32>(0, 1, 0), c) + pressure_at(c - vec3<i32>(0, 1, 0), c)
        + pressure_at(c + vec3<i32>(0, 0, 1), c) + pressure_at(c - vec3<i32>(0, 0, 1), c);
    let p = (sum - textureLoad(g_b, c, 0).x) / 6.0;
    textureStore(g_out32, c, vec4<f32>(kept(p, -1e4, 1e4, 0.0), 0.0, 0.0, 0.0));
}

fn pressure_b(c: vec3<i32>, seen: vec3<i32>) -> f32 {
    if (c.y < 0 || is_wood(c)) { return textureLoad(g_b, seen, 0).x; }
    if (!in_box(c)) { return 0.0; }
    return textureLoad(g_b, c, 0).x;
}

// Pass 5: let the pressure push the gas out of where it piles up.
// g_a: velocity after pass 1; g_b: the pressure.
@compute @workgroup_size(4, 4, 4)
fn cs_project(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= sim.dims.xyz)) { return; }
    let c = vec3<i32>(id);
    var v = textureLoad(g_a, c, 0).xyz;
    let g = vec3<f32>(
        pressure_b(c + vec3<i32>(1, 0, 0), c) - pressure_b(c - vec3<i32>(1, 0, 0), c),
        pressure_b(c + vec3<i32>(0, 1, 0), c) - pressure_b(c - vec3<i32>(0, 1, 0), c),
        pressure_b(c + vec3<i32>(0, 0, 1), c) - pressure_b(c - vec3<i32>(0, 0, 1), c),
    );
    v -= g * (0.5 / sim.voxel.x);
    if (c.y == 0 || is_wood(c)) { v = vec3<f32>(0.0); }
    v = vec3<f32>(kept(v.x, -30.0, 30.0, 0.0), kept(v.y, -30.0, 30.0, 0.0), kept(v.z, -30.0, 30.0, 0.0));
    textureStore(g_out16, c, vec4<f32>(v, 0.0));
}

// Pass 6: how the gas spins in each cell (its curl, and the curl's length), for the next
// step's pass 1. g_a: the step's final velocity.
@compute @workgroup_size(4, 4, 4)
fn cs_curl(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= sim.dims.xyz)) { return; }
    let c = vec3<i32>(id);
    let xp = vel_at(c + vec3<i32>(1, 0, 0));
    let xm = vel_at(c - vec3<i32>(1, 0, 0));
    let yp = vel_at(c + vec3<i32>(0, 1, 0));
    let ym = vel_at(c - vec3<i32>(0, 1, 0));
    let zp = vel_at(c + vec3<i32>(0, 0, 1));
    let zm = vel_at(c - vec3<i32>(0, 0, 1));
    let w = vec3<f32>(
        (yp.z - ym.z) - (zp.y - zm.y),
        (zp.x - zm.x) - (xp.z - xm.z),
        (xp.y - xm.y) - (yp.x - ym.x),
    ) * (0.5 / sim.voxel.x);
    textureStore(g_out16, c, vec4<f32>(w, length(w)));
}

// Pass 7: which bricks of BRICK³ cells hold anything to draw (with a cell's margin, for the
// renderer's blending between cells and its ragged edges), so its march can leap the rest.
// g_a: what the gas carries. Runs over bricks, not cells.
@compute @workgroup_size(4, 4, 4)
fn cs_occupancy(@builtin(global_invocation_id) id: vec3<u32>) {
    let n = cells();
    let bricks = (n + vec3<i32>(BRICK - 1)) / BRICK;
    let b = vec3<i32>(id);
    if (any(b >= bricks)) { return; }
    var any_gas = 0.0;
    let lo = b * BRICK - vec3<i32>(1);
    for (var z = 0; z < BRICK + 2; z++) {
        for (var y = 0; y < BRICK + 2; y++) {
            for (var x = 0; x < BRICK + 2; x++) {
                let q = clamp(lo + vec3<i32>(x, y, z), vec3<i32>(0), n - vec3<i32>(1));
                let s = textureLoad(g_a, q, 0);
                if (s.x > 0.12 || s.w > 0.003) { any_gas = 1.0; }
            }
        }
    }
    textureStore(g_out32, b, vec4<f32>(any_gas, 0.0, 0.0, 0.0));
}

// Pass 8: which bricks the picture may find gas in. It looks a little aside into the volume
// for every place it draws (its folds, flame_volume.wgsl REACH), so that is every brick within
// two of one that holds any, and one above or below. g_a: pass 7's result. Runs over bricks.
@compute @workgroup_size(4, 4, 4)
fn cs_reach(@builtin(global_invocation_id) id: vec3<u32>) {
    let bricks = (cells() + vec3<i32>(BRICK - 1)) / BRICK;
    let b = vec3<i32>(id);
    if (any(b >= bricks)) { return; }
    var near = 0.0;
    for (var z = -2; z <= 2; z++) {
        for (var y = -1; y <= 1; y++) {
            for (var x = -2; x <= 2; x++) {
                let q = b + vec3<i32>(x, y, z);
                if (all(q >= vec3<i32>(0)) && all(q < bricks) && textureLoad(g_a, q, 0).x > 0.0) {
                    near = 1.0;
                }
            }
        }
    }
    textureStore(g_out32, b, vec4<f32>(near, 0.0, 0.0, 0.0));
}
