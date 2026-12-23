// ============================================================================
// Particles: shared types and helpers. Composed after lib_types (no frame bindings, so shadow
// passes can use them too).
// The structs match `crates/vfx/src/gpu.rs`.
// ============================================================================

struct Particle {
    pos: vec3<f32>,   // camera-relative (world-space emitters) or emitter-relative (local-space)
    age: f32,         // seconds; dead when age >= life (zeroed memory is dead)
    vel: vec3<f32>,
    life: f32,
    light: vec3<f32>, // scene light per unit albedo (cd/m^2), refreshed every few frames
    size: f32,        // diameter at birth (m)
    rot: f32,
    spin: f32,
    seed: f32,
    emitter: u32,     // index into this frame's emitter table
};

struct Emitter {
    origin: vec4<f32>,     // camera-relative position, w time step (s)
    prev: vec4<f32>,       // camera-relative position last frame, w 1 = local space
    rot: vec4<f32>,        // quaternion, local -> world
    velocity: vec4<f32>,   // emitter velocity, w inherited fraction
    forces: vec4<f32>,     // gravity + acceleration, w drag
    wind: vec4<f32>,       // air velocity, w turbulence (m/s^2)
    motion: vec4<f32>,     // turbulence scale, vortex, attract, orbit speed
    plane: vec4<f32>,      // collision plane normal, d
    collide: vec4<f32>,    // mode, restitution, friction, plane valid
    shape: vec4<f32>,      // code, a, b, c
    offset: vec4<f32>,     // local offset, w spread cosine
    direction: vec4<f32>,  // local direction, w debris piece (0 = sprite)
    extra_vel: vec4<f32>,  // local extra birth velocity, w air thickness (1 sea level)
    speed_life: vec4<f32>, // speed min/max, life min/max
    size_rot: vec4<f32>,   // size min/max, rotation min/max
    spin_look: vec4<f32>,  // spin min/max, sprite, facing
    shade: vec4<f32>,      // emissive (cd/m^2), lit, additive, soft (m)
    look: vec4<f32>,       // stretch, translucency, size mult, opacity mult
    sub_target: vec4<u32>, // layer fed on hit, death, flight (table index + 1, 0 none)
    sub_count: vec4<f32>,  // particles per hit, per death, per second of flight; w erosion
    sub_chance: vec4<f32>, // chance per hit, death, trail; w eroding edge glow (cd/m^2)
    sub_keep: vec4<f32>,   // velocity kept per hit, death, trail; w self-shadow strength
    ring: vec4<u32>,       // first slot, size, GPU spawn cursor (0xffffffff none), unused
    color: array<vec4<f32>, 16>,
    size_curve: array<vec4<f32>, 4>,
};

fn is_local(e: Emitter) -> bool { return e.prev.w > 0.5; }

// v rotated by the unit quaternion q.
fn quat_rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

// Color over life (16 samples, linear interpolation).
fn sample_color(e: Emitter, t: f32) -> vec4<f32> {
    let x = saturate(t) * 15.0;
    let i = u32(floor(x));
    let j = min(i + 1u, 15u);
    return mix(e.color[i], e.color[j], x - f32(i));
}

// Size multiplier over life (16 samples packed in 4 vec4s).
fn size_sample(e: Emitter, i: u32) -> f32 {
    return e.size_curve[i / 4u][i % 4u];
}

fn sample_size(e: Emitter, t: f32) -> f32 {
    let x = saturate(t) * 15.0;
    let i = u32(floor(x));
    let j = min(i + 1u, 15u);
    return mix(size_sample(e, i), size_sample(e, j), x - f32(i));
}

// Where a particle is relative to the camera.
fn particle_rel(p: Particle, e: Emitter) -> vec3<f32> {
    return select(p.pos, p.pos + e.origin.xyz, is_local(e));
}

// ---------------------------------------------------------------- streaming fire
// Fire streaming from its root (s = 0) to where it tears apart (s = 1): `x` across it (-1..1)
// and `u` along it in the same units, `flow` how far the fire has streamed toward the end
// (same units; grows with time). Slow eddies bend the stream more the farther out, fine ones
// bite its edge into tongues, and it cools along its length and outward. Returns the heat
// (0 clear .. 1 white hot) and the coverage. Used by the flame jet sprite and flame ribbons.
fn flame_stream(x: f32, s: f32, u: f32, flow: f32, seed: f32) -> vec2<f32> {
    let q = vec2<f32>(u - flow, x);
    let k = vec2<f32>(seed * 17.3, seed * 5.9);
    let warp = fbm2(q * vec2<f32>(0.3, 0.55) + k, 3) - 0.44;
    let xs = x + warp * (0.3 + 1.3 * s);
    // Streaks drawn out along the flow, and finer flicker on top.
    let n = fbm2(vec2<f32>(q.x * 0.7, xs * 1.7) + k.yx + vec2<f32>(3.7, 0.0), 4);
    let fine = fbm2(vec2<f32>(q.x * 1.9, xs * 4.2) + k, 3);
    let body = saturate(1.0 - abs(xs));
    // Noise only roughens the stream and a margin round it: no flame stands off on its own.
    let near = smoothstep(0.0, 0.3, 1.2 - abs(xs));
    let bite = (0.45 + 1.2 * s) * near;
    let heat = saturate(body * (1.08 - 0.3 * s)
        + ((n - 0.47) * 1.6 + (fine - 0.44) * 0.6) * bite - s * s * 0.8);
    let a = smoothstep(0.1, 0.22, heat) * smoothstep(1.0, 0.88, s);
    return vec2<f32>(heat, a);
}

// A flame's color by its heat: a deep, dark red where it is coolest (the edge that shows
// against a bright sky), `rgb` in the body and yellow-white only in the hottest heart.
fn flame_ramp(rgb: vec3<f32>, heat: f32) -> vec3<f32> {
    let deep = rgb * vec3<f32>(0.85, 0.3, 0.1) * 0.5;
    let hot = mix(rgb, vec3<f32>(1.0, 0.8, 0.42), 0.65) * 1.2;
    return mix(mix(deep, rgb, smoothstep(0.1, 0.5, heat)), hot, smoothstep(0.72, 1.0, heat));
}

// A stream of mist blown from a nozzle (frost breath, a steam jet, a belch of gas): `x` across
// it (-1..1 the room it may fill), `s` along it (0 the nozzle, 1 its end), `u` along it
// measured in widths, `flow` how far it has streamed. Slow eddies sway it, its edge rolls in
// and out in lumps carried downstream, billows thicken and thin it inside and, with `fine`,
// streaks are drawn out along the flow; it thins as it spreads and its front is ragged.
// Returns how much mist there is at the point (cover starts near 0.2).
fn vapor_density(x: f32, s: f32, u: f32, flow: f32, seed: f32, fine: bool) -> f32 {
    let q = vec2<f32>(u - flow, x);
    let k = vec2<f32>(seed * 13.7, seed * 7.1);
    let sway = fbm2(q * vec2<f32>(0.22, 0.4) + k, 2) - 0.45;
    let xs = x + sway * (0.1 + 0.7 * s);
    // Each flank has its own lumps.
    let lump = fbm2(vec2<f32>(q.x * 0.42 + step(0.0, xs) * 31.7, seed * 3.1) + k, 3);
    let half = clamp(0.3 + 0.75 * lump, 0.3, 1.0);
    let across = 1.0 - smoothstep(half * 0.3, half, abs(xs));
    // Billows: round puffs with creases between them (the folds of a cauliflower).
    let billow = fbm2(vec2<f32>(q.x * 0.6, xs * 1.3) + k.yx, 4);
    let puff = saturate(abs(billow * 2.0 - 1.0) * 2.6);
    var inside = 0.5 + puff * 0.75;
    if (fine) {
        inside += (fbm2(vec2<f32>(q.x * 0.18, xs * 3.4) + k + vec2<f32>(9.1, 0.0), 3) - 0.45) * 0.5;
    }
    let front = smoothstep(1.0, 0.55, s + (fbm2(vec2<f32>(xs * 1.2, q.x * 0.3) + k, 2) - 0.45) * 0.4);
    return across * inside * mix(1.15, 0.75, s) * front;
}

// The stream's cover (x) and how brightly the point is lit (y, about 0.7..1.45): `sun` points
// toward the sun in the stream's plane (x across, y along; zero when unlit), and a point with
// less mist on its sun side than it holds itself catches the light, so billows get a bright
// and a shaded flank.
fn vapor_stream(x: f32, s: f32, u: f32, flow: f32, seed: f32, sun: vec2<f32>) -> vec2<f32> {
    let d = vapor_density(x, s, u, flow, seed, true);
    let a = smoothstep(0.2, 0.55, d);
    var lit = 1.0;
    if (dot(sun, sun) > 1e-4 && a > 0.0) {
        let toward = vapor_density(x + sun.x * 0.3, s, u + sun.y * 0.3, flow, seed, false);
        lit = clamp(1.05 + (d - toward) * 1.3, 0.6, 1.5);
    }
    return vec2<f32>(a, lit);
}
