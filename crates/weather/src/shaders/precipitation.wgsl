// Falling rain and snow around the camera, splashes where drops land, and lightning bolts.
// Everything is generated from the instance index: no particle buffers. Drops are anchored in
// the world (they don't move with the camera) and wrap around a box centered on it. Drops
// under a roof, a tree or an overhang are removed using the renderer's top-down sky
// occlusion map. Requires lib_types + lib_frame.
//
// Past the box the rain is drawn as sheets: upright panels in rings around the camera, a ring
// for each depth of rain, each showing the streaks and the spray of the rain around it. They
// carry the rain from the last drops (about 13 m) to where the clouds' veil takes it over
// (`cloud_composite.wgsl`), are cut by roofs like the drops, thicken where a gust front passes
// (`engine_world::gusts`), and glow around lamps. Water gathered by roofs falls from their
// edges as strings of drops.

struct Precip {
    area: vec4<f32>,         // box size xyz (m), streak shutter time (s)
    wrap: array<vec4<f32>, 3>, // per speed class: (fall offset - camera) wrapped into the box xyz, speed factor
    velocity: vec4<f32>,     // fall velocity incl. wind xyz (m/s), drop width (m)
    look: vec4<f32>,         // rain alpha, snow alpha, splash life (s), time (s, wrapped)
    splash: vec4<f32>,       // splash radius around the camera (m), splash size (m), snow flake size (m), water level (camera-relative y, m; very low = none)
    bolt: vec4<f32>,         // bolt color × luminance (cd/m²) rgb, cloud base altitude (m)
    sheet: vec4<f32>,        // far rain: streak opacity, spray opacity per meter (1/m), first ring's radius (m), streak length (m)
    sheet_fall: vec4<f32>,   // how far the sheets' rain has fallen (m, wrapped), how much gust fronts thicken it, how wet the air is for the lamps' halos 0..1, the cloud base above the camera (m)
    drip: vec4<f32>,         // roof run-off: how hard it runs 0..1, radius around the camera (m), cell size (m); the sheets' ring count
    falls: vec4<f32>,        // streams off high edges: how hard they run 0..1, radius around the camera (m), cell size (m), least fall (m)
    flash: vec4<f32>,        // a lightning flash: its channel's upper end, camera-relative (m), intensity (cd; 0 = none)
    flash_to: vec4<f32>,     // the channel's lower end, camera-relative (m)
};

@group(1) @binding(0) var<uniform> precip: Precip;
// Bolt segments as pairs: (a.xyz camera-relative, width m), (b.xyz, brightness).
@group(1) @binding(1) var<storage, read> segments: array<vec4<f32>>;

const SPEED_CLASSES: u32 = 3u;
// Half-width of a bolt's quad in core widths (the rest is glow).
const BOLT_HALO: f32 = 6.0;
// Share of the light behind a snowflake that it blocks (the rest passes through its lace).
const FLAKE_COVER: f32 = 0.6;
// Share of the light behind a raindrop that it blocks: a drop is a clear lens, so it shows the
// lit air behind it about as much as its own light. When it blocked it all, rain in a
// lightning flash drew as dark scratches across the glowing air.
const DROP_COVER: f32 = 0.5;

fn pcg3(v0: vec3<u32>) -> vec3<f32> {
    var v = v0 * 1664525u + vec3<u32>(1013904223u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v = v ^ (v >> vec3<u32>(16u));
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3<f32>(v) * (1.0 / 4294967296.0);
}

// True when something solid is above `rel` (roof, canopy, overhang) in the sky occlusion map.
fn covered(rel: vec3<f32>) -> bool {
    // Inside a room under its ceiling (the renderer's indoor volumes, from engine_world's
    // Indoors): no drop falls there, roof collider or not; a hatch open upward still lets them.
    let room = sky_volume_at(rel);
    if (room != 0u && sky_volume_wall_of(room - 1u, rel, vec3<f32>(0.0, 1.0, 0.0), 1e4, SKY_VOLUME_NO_WALL) < 1e4) {
        return true;
    }
    return roofed(rel);
}

// True when the sky occlusion map has something solid above `rel`.
fn roofed(rel: vec3<f32>) -> bool {
    if (frame.sky_occlusion_params.x < 0.5) { return false; }
    let c = frame.sky_occlusion * vec4<f32>(rel, 1.0);
    if (max(abs(c.x), abs(c.y)) >= 1.0 || c.z <= 0.0 || c.z >= 1.0) { return false; }
    let uv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let size = vec2<f32>(textureDimensions(sky_occlusion_map));
    let top = textureLoad(sky_occlusion_map, vec2<i32>(uv * size), 0);
    return (c.z - top) * frame.sky_occlusion_params.w > 0.15;
}

// Height (camera-relative y) of the highest surface at camera-relative x/z, if known.
fn surface_height(xz: vec2<f32>) -> vec2<f32> {
    if (frame.sky_occlusion_params.x < 0.5) {
        return vec2<f32>(-frame.camera_world.y, 1.0);
    }
    let c = frame.sky_occlusion * vec4<f32>(xz.x, 0.0, xz.y, 1.0);
    if (max(abs(c.x), abs(c.y)) >= 0.95) { return vec2<f32>(0.0, 0.0); }
    let uv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
    let size = vec2<f32>(textureDimensions(sky_occlusion_map));
    let top = textureLoad(sky_occlusion_map, vec2<i32>(uv * size), 0);
    if (top >= 1.0) { return vec2<f32>(0.0, 0.0); }
    // Open water isn't in the map: over a canal the highest surface is its bed, and a drop
    // lands on the water above it.
    return vec2<f32>(max((c.z - top) * frame.sky_occlusion_params.w, precip.splash.w), 1.0);
}

// One pixel's angular size (radians) at the screen center.
fn pixel_angle() -> f32 {
    return 2.0 / (frame.proj[1][1] * frame.viewport.y);
}

fn corner(v: u32) -> vec2<f32> {
    // Two triangles: (0,0) (1,0) (0,1) / (0,1) (1,0) (1,1); x in -1..1, y in 0..1.
    var c = array<vec2<f32>, 6>(
        vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(-1.0, 1.0),
        vec2(-1.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
    );
    return c[v % 6u];
}

struct PrecipOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,   // pre-exposed radiance, alpha
    @location(2) misc: vec4<f32>,    // splash: phase
};

fn culled() -> PrecipOut {
    var out: PrecipOut;
    out.position = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    out.uv = vec2(0.0);
    out.color = vec4(0.0);
    out.misc = vec4(0.0);
    return out;
}

fn drop_position(i: u32, h: vec3<f32>) -> vec3<f32> {
    let w = precip.wrap[i % SPEED_CLASSES];
    let size = precip.area.xyz;
    return (fract(h + w.xyz / size) - 0.5) * size;
}

// Fade out near the eye and toward the sides of the box.
fn box_fade(rel: vec3<f32>) -> f32 {
    let half = precip.area.xyz * 0.5;
    let edge = max(abs(rel.x) / half.x, abs(rel.z) / half.z);
    let vertical = abs(rel.y) / half.y;
    return smoothstep(0.25, 0.6, length(rel)) * (1.0 - smoothstep(0.7, 1.0, max(edge, vertical)));
}

// The lamps (and a lightning flash) on rain or snow at camera-relative `rel` seen along `view`:
// their light at the drop times `side` scattered every way plus `forward` more toward the eye
// when the lamp stands behind the drop, in a lobe `tight` narrow. Lamps come from the screen
// tile the drop is in, so each lantern of a street lights its own rain; a lamp indoors lights
// none. Without tiles (too many lamps, or off screen) the first sixteen do.
fn lamps_on_rain(rel: vec3<f32>, view: vec3<f32>, side: f32, forward: f32, tight: f32) -> vec3<f32> {
    let count = frame.counts.x;
    if (count == 0u) { return vec3<f32>(0.0); }
    let lamps = lamp_mask(rel, count);
    let n = select(min(count, 16u), count, lamps.tiled);
    var c = vec3<f32>(0.0);
    for (var w = 0u; w * 32u < n; w++) {
        var bits = lamp_word(lamps, w, n);
        loop {
            if (bits == 0u) { break; }
            let i = w * 32u + firstTrailingBit(bits);
            bits &= bits - 1u;
            let l = point_lights[i];
            if (lamp_room(l) != 0u) { continue; }
            let d = l.position_range.xyz - rel;
            let d2 = dot(d, d);
            let range = l.position_range.w;
            if (d2 >= range * range) { continue; }
            let phase = side + forward * pow(saturate(dot(view, d * inverseSqrt(d2))), tight);
            let falloff = sq(saturate(1.0 - sq(d2 / (range * range))));
            // A flash is thousands of times a lantern: at its full strength every drop near
            // the eye turned into a white bar and the picture into a blizzard.
            let gain = select(1.0, FLASH_ON_DROPS, range > 500.0);
            c += l.color_radius.rgb * (phase * falloff * gain / max(d2, 0.25));
        }
    }
    return c * INV_PI;
}

// The sky a raindrop shows: a drop is a lens that gathers most of the sky and the land around
// it, so it is about as bright as a white card held up in the rain, and stands out against
// anything darker. Taken from the sky's light blurred over half the world (its irradiance),
// above and toward where the view looks: the sharp environment gave drops the dark cloud
// base's color straight up, and sheets of them stood as dark pillars before a brighter sky.
fn rain_air(view: vec3<f32>) -> vec3<f32> {
    let flat_view = normalize(vec3<f32>(view.x, 0.0, view.z) + vec3<f32>(0.0, 1e-4, 0.0));
    let c = sky_ambient(vec3<f32>(0.0, 1.0, 0.0)) * 0.4 + sky_ambient(flat_view) * 0.6;
    // Rain is colorless water: it shows the light around it paler than the sky itself.
    let grey = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    return mix(c, vec3<f32>(grey), RAIN_PALE) * INV_PI;
}

fn drop_sky(view: vec3<f32>) -> vec3<f32> {
    var c = rain_air(view) * DROP_GAIN;
    c += frame.sun_camera.rgb * INV_PI * 0.05 * pow(saturate(dot(view, frame.sun_dir.xyz)), 16.0);
    return c;
}

// Light a raindrop sees: mostly the sky and surroundings it refracts, glints of lamps. Drops
// glow strongly when looking toward a lamp through them, and scatter it sideways too: rain
// shows as bright streaks in a lamp's cone or a flash.
fn drop_light(rel: vec3<f32>, view: vec3<f32>) -> vec3<f32> {
    return drop_sky(view) + lamps_on_rain(rel, view, 2.0, 2.5, 8.0) * 0.4;
}

// Light falling on a flake from lamps and lightning flashes: a thin white scrap lit from
// either side, so it shows bright in a lamp's cone or a flash instead of a black speck
// against the lit air behind it. Ice lace scatters forward too: a flake between the eye and
// a flash glows instead of showing as a dark speck against the flash-lit air.
fn flake_point_light(rel: vec3<f32>, view: vec3<f32>) -> vec3<f32> {
    return lamps_on_rain(rel, view, 0.75, 3.0, 6.0);
}

// How much a gust front thickens the rain at camera-relative `rel` (1 between fronts): the
// wind herds the drops, and a front shows as a curtain crossing the street.
fn gust_rain(rel: vec3<f32>) -> f32 {
    return 1.0 + precip.sheet_fall.y * gust_waves(frame.gusts, rel.xz + frame.gust_offset.xy);
}

@vertex
fn vs_rain(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> PrecipOut {
    let h = pcg3(vec3<u32>(i, i * 7u + 3u, 911u));
    let rel = drop_position(i, h);
    let fade = box_fade(rel);
    // Under tree crowns only the drops that find a gap get through (canopy map, exp(-LAI/2)).
    let gap = pcg3(vec3<u32>(i, 29u, 401u)).x;
    if (fade <= 0.0 || covered(rel) || gap > canopy_rain_through(rel)) { return culled(); }
    let speed = precip.wrap[i % SPEED_CLASSES].w;
    let vel = precip.velocity.xyz * vec3<f32>(1.0, speed, 1.0);
    let len = length(vel) * precip.area.w + precip.velocity.w;
    let axis = normalize(vel);
    let dist = length(rel);
    let to_eye = -rel / max(dist, 1e-3);
    var side = cross(axis, to_eye);
    let side_len = length(side);
    if (side_len < 1e-3) { return culled(); }
    side /= side_len;
    // At least ~1.2 pixels wide; thinner drops become more transparent instead.
    let width = max(precip.velocity.w, dist * pixel_angle() * 1.2);
    let coverage = sqrt(precip.velocity.w / width);
    let c = corner(v);
    let p = rel - axis * len * c.y + side * width * 0.5 * c.x;
    var out: PrecipOut;
    out.misc = vec4(0.0);
    out.position = frame.view_proj * vec4<f32>(p, 1.0);
    out.uv = c;
    let light = drop_light(rel, -to_eye);
    out.color = vec4<f32>(pre_expose(light), precip.look.x * fade * coverage * (0.6 + 0.8 * h.y) * gust_rain(rel));
    return out;
}

@fragment
fn fs_rain(in: PrecipOut) -> @location(0) vec4<f32> {
    let across = 1.0 - in.uv.x * in.uv.x;
    let along = smoothstep(0.0, 0.25, in.uv.y) * smoothstep(1.0, 0.6, in.uv.y);
    let a = saturate(in.color.a * across * along);
    return vec4<f32>(min(in.color.rgb, vec3(60000.0)) * a, a * DROP_COVER);
}

@vertex
fn vs_snow(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> PrecipOut {
    let h = pcg3(vec3<u32>(i, i * 13u + 5u, 577u));
    var rel = drop_position(i, h);
    // Flakes flutter as they fall.
    let t = precip.look.w;
    rel += vec3<f32>(sin(t * (1.1 + h.x) + h.y * TAU), 0.0, cos(t * (0.9 + h.z) + h.x * TAU)) * 0.22;
    let fade = box_fade(rel);
    let gap = pcg3(vec3<u32>(i, 31u, 409u)).x;
    if (fade <= 0.0 || covered(rel) || gap > canopy_rain_through(rel)) { return culled(); }
    let dist = length(rel);
    let to_eye = -rel / max(dist, 1e-3);
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), to_eye) + vec3(1e-4, 0.0, 0.0));
    let up = cross(to_eye, right);
    let size = precip.splash.z * (0.6 + 0.8 * h.y);
    // At least ~1.2 pixels wide; flakes smaller than that fade instead of shimmering.
    let width = max(size, dist * pixel_angle() * 1.2);
    let coverage = size / width;
    let c = corner(v);
    let p = rel + (right * c.x + up * (c.y * 2.0 - 1.0)) * width * 0.5;
    var out: PrecipOut;
    out.misc = vec4(0.0);
    out.position = frame.view_proj * vec4<f32>(p, 1.0);
    out.uv = vec2<f32>(c.x, c.y * 2.0 - 1.0);
    // White, lit by sky, sun (with shadows), lamps and flashes like any rough surface.
    let n = normalize(to_eye + vec3<f32>(0.0, 0.6, 0.0));
    let sun = frame.sun_camera.rgb * saturate(dot(n, frame.sun_dir.xyz) * 0.5 + 0.5) * shadow_factor(rel, n) * INV_PI;
    let light = (sky_ambient(n) + sun + flake_point_light(rel, -to_eye)) * 0.9 * 0.65;
    out.color = vec4<f32>(pre_expose(light), precip.look.y * fade * coverage);
    return out;
}

@fragment
fn fs_snow(in: PrecipOut) -> @location(0) vec4<f32> {
    let r = length(in.uv);
    let a = saturate(in.color.a * smoothstep(1.0, 0.35, r));
    // The background shows through the lace, so against a bright overcast or the air lit by
    // a flash flakes read as soft specks, not as dark ash.
    return vec4<f32>(min(in.color.rgb, vec3(60000.0)) * a, a * FLAKE_COVER);
}

// Splashes: little crowns of droplets where rain lands, on the ground and on roofs.
@vertex
fn vs_splash(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> PrecipOut {
    let h0 = pcg3(vec3<u32>(i, 71u, 3u));
    let life = precip.look.z;
    let t = precip.look.w / life + h0.x;
    let cycle = u32(floor(t));
    let phase = fract(t);
    let h = pcg3(vec3<u32>(i, cycle, 19u));
    let radius = precip.splash.x;
    let xz = (h.xy * 2.0 - 1.0) * radius;
    let ground = surface_height(xz);
    if (ground.y < 0.5) { return culled(); }
    let rel = vec3<f32>(xz.x, ground.x + 0.01, xz.y);
    let dist = length(rel);
    if (dist > radius) { return culled(); }
    // On the floor under crowns, splash only where drops get through the leaves.
    if (fract(h0.y + h.z * 7.31) > canopy_rain_through(vec3<f32>(xz.x, ground.x, xz.y))) {
        return culled();
    }
    let to_eye = -rel / max(dist, 1e-3);
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), to_eye) + vec3(1e-4, 0.0, 0.0));
    let size = precip.splash.y * (0.7 + 0.6 * h.z);
    let c = corner(v);
    let p = rel + right * c.x * size + vec3<f32>(0.0, c.y * size, 0.0);
    var out: PrecipOut;
    out.misc = vec4(0.0);
    out.position = frame.view_proj * vec4<f32>(p, 1.0);
    out.uv = vec2<f32>(c.x, c.y);
    let light = drop_light(rel, -to_eye);
    let fade = smoothstep(radius, radius * 0.6, dist) * smoothstep(0.3, 1.0, dist);
    out.color = vec4<f32>(pre_expose(light) * 0.9, precip.look.x * fade * 1.2);
    out.misc = vec4<f32>(phase, 0.0, 0.0, 0.0);
    return out;
}

@fragment
fn fs_splash(in: PrecipOut) -> @location(0) vec4<f32> {
    let phase = in.misc.x;
    let y = in.uv.y;
    var a = 0.0;
    // Five droplets thrown up and out on parabolas.
    for (var k = 0; k < 5; k++) {
        let s = (f32(k) - 2.0) / 2.0;
        let dx = s * 0.8 * phase;
        let dy = 3.2 * phase * (1.0 - phase) * (1.0 - 0.5 * abs(s));
        let d = length(vec2<f32>(in.uv.x - dx, (y - dy) * 2.0));
        a += smoothstep(0.16, 0.04, d);
    }
    // A flat ring at the start.
    let ring = smoothstep(0.12, 0.0, abs(length(vec2<f32>(in.uv.x, y * 4.0)) - phase * 1.2)) * (1.0 - phase);
    a = saturate((a + ring) * in.color.a * (1.0 - phase));
    return vec4<f32>(min(in.color.rgb, vec3(60000.0)) * a, a);
}

// ---------------------------------------------------------------- rain sheets

// How much of the sky's color rain loses (it is colorless water lit from all around).
const RAIN_PALE: f32 = 0.45;
// A near drop against the white card of `rain_air`: its lens shows the brighter half of the sky.
const DROP_GAIN: f32 = 1.6;
// How strongly the lamps light the rain in the air around them (halos), against what the
// rain's true thinness gives: games and films show them far stronger, and so do wet lenses.
const HALO_GAIN: f32 = 5.0;
// The fine mist a street holds in rain whatever falls, as opacity per meter, for the halos.
const HALO_MIST: f32 = 0.004;
// How much of a lightning flash's light the drops near the eye show, the far streaks, and
// the rain in the air round the channel (its glow).
const FLASH_ON_DROPS: f32 = 0.12;
const FLASH_ON_SHEETS: f32 = 0.5;
const FLASH_IN_RAIN: f32 = 0.14;
// How far the flash's glow in the rain is looked through, m, and how wide the glow's bright
// core is round the channel, m: the drawn channel wanders tens of meters off the straight
// line the glow is taken from, and a narrow core stood beside it as a tube of light.
const FLASH_REACH: f32 = 2500.0;
const FLASH_CORE_M: f32 = 40.0;
// How much of the far rain's spray shows before the open sky: the sky's own picture already
// has its rain in it from 400 m out, and the full spray on top hid the clouds behind one grey.
const SPRAY_ON_SKY: f32 = 0.4;
// How far the halos' rain is looked through, m.
const HALO_REACH: f32 = 100.0;

// Sides of a ring of sheets.
const SHEET_PANELS: u32 = 16u;
// Each ring's radius over the one inside it. A ring shows the rain from itself out to the next.
const SHEET_STEP: f32 = 1.8;
// A ring's half height over its radius: the view up to about 65 degrees.
const SHEET_RISE: f32 = 2.2;
// Width of the water a far streak stands for, m. A streak can't be drawn thinner than a pixel,
// so far ones are drawn wider and fainter.
const SHEET_DROP_M: f32 = 0.004;

struct SheetOut {
    @builtin(position) position: vec4<f32>,
    @location(0) rel: vec3<f32>,
    // Along the panel (m; anchored in the world and leaning with the wind, so a streak keeps
    // one value down its length), world height (m), the ring's radius (m), the ring.
    @location(1) coord: vec4<f32>,
    @location(2) sky: vec3<f32>,
    // Distance along the view axis, m.
    @location(3) view_depth: f32,
};

@vertex
fn vs_sheet(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> SheetOut {
    let panel = v / 6u;
    let c = corner(v);
    // The instance after the last ring is the halo layer: a small ring close round the eye,
    // through which the lamps' light in the rainy air is seen all the way to the scene.
    let halo = i >= u32(precip.drip.w);
    let r = select(precip.sheet.z * pow(SHEET_STEP, f32(i)), 0.6, halo);
    let step = TAU / f32(SHEET_PANELS);
    // Each ring is turned a little from the last, so their corners don't line up.
    let a0 = (f32(panel) + 0.37 * f32(i)) * step;
    let rc = r / cos(0.5 * step);
    let e0 = vec2<f32>(cos(a0), sin(a0)) * rc;
    let e1 = vec2<f32>(cos(a0 + step), sin(a0 + step)) * rc;
    let xz = mix(e0, e1, c.x * 0.5 + 0.5);
    let y = (c.y * 2.0 - 1.0) * r * SHEET_RISE;
    let rel = vec3<f32>(xz.x, y, xz.y);
    let t = normalize(e1 - e0);
    let fall = max(-precip.velocity.y, 1.0);
    // The panel moves with the camera, its rain stays where it is in the world: walking
    // sideways slides the streaks across it as it would the real ones.
    let along = dot(xz + frame.camera_world_frac.xz, t) + f32(i) * 37.7 + f32(panel) * 11.3;
    let height = y + frame.camera_world_frac.y;
    var out: SheetOut;
    out.position = frame.view_proj * vec4<f32>(rel, 1.0);
    out.view_depth = out.position.w;
    // The rain between the eye and the near plane veils the scene like the rest: a sheet
    // nearer than the near plane is drawn on it, not cut by it. (A picture of a city from
    // the air, taken with the near plane 200 m off, showed the one ring left as a pane of
    // glass standing in the sky.)
    out.position.z = min(out.position.z, out.position.w);
    out.rel = rel;
    out.coord = vec4<f32>(along + height * dot(precip.velocity.xz, t) / fall, height, r, select(f32(i), -1.0, halo));
    out.sky = rain_air(normalize(rel));
    return out;
}

// One family of streaks on a sheet: lines `half_width` m wide and about `len` m long, in
// columns `spacing` m apart, `fill` of each column's height taken by them. 0..about 1.
fn sheet_streaks(x: f32, y: f32, spacing: f32, half_width: f32, len: f32, fill: f32, seed: u32) -> f32 {
    let u = x / spacing;
    let col = floor(u);
    let h = pcg3(vec3<u32>(bitcast<u32>(i32(col)), seed, 173u));
    let center = 0.2 + 0.6 * h.x;
    let across = 1.0 - smoothstep(0.4, 1.0, abs(u - col - center) * spacing / half_width);
    if (across <= 0.0) { return 0.0; }
    // Down a column the streaks follow each other, each column falling at its own speed.
    let period = len / fill;
    let v = (y + precip.sheet_fall.x * (0.8 + 0.45 * h.y)) / period + h.z * 16.0;
    let row = floor(v);
    let hr = pcg3(vec3<u32>(bitcast<u32>(i32(col)), bitcast<u32>(i32(row)), seed + 7u));
    let l = fill * (0.5 + hr.x);
    let fv = v - row;
    let along = smoothstep(0.0, 0.2 * l, fv) * (1.0 - smoothstep(0.5 * l, l, fv));
    return across * along * (0.4 + 1.2 * hr.y);
}

// The lamps' light scattered toward the eye by rain along the view ray `view` between `near`
// and `far` meters, per unit of the rain's opacity per meter: for each lamp the integral of
// its 1/d² light along that stretch of the ray (the airlight integral), so a lantern stands in
// a halo of lit rain whichever ring's rain it is in, and the halo is the same from any side.
fn lamps_through_rain(view: vec3<f32>, near: f32, far: f32) -> vec3<f32> {
    let count = frame.counts.x;
    if (count == 0u || far <= near) { return vec3<f32>(0.0); }
    let lamps = lamp_mask(view * max(near, 1.0), count);
    let n = select(min(count, 16u), count, lamps.tiled);
    var c = vec3<f32>(0.0);
    for (var w = 0u; w * 32u < n; w++) {
        var bits = lamp_word(lamps, w, n);
        loop {
            if (bits == 0u) { break; }
            let i = w * 32u + firstTrailingBit(bits);
            bits &= bits - 1u;
            let l = point_lights[i];
            if (lamp_room(l) != 0u) { continue; }
            let at = l.position_range.xyz;
            let range = l.position_range.w;
            // A lightning flash is no lantern: its light on the rain comes with the clouds'.
            if (range > 500.0) { continue; }
            // Closest approach of the ray to the lamp, and the stretch of it inside its reach.
            let s0 = dot(at, view);
            let h2 = max(dot(at, at) - s0 * s0, 0.0);
            if (h2 >= range * range) { continue; }
            let chord = sqrt(range * range - h2);
            let lo = max(near, s0 - chord);
            let hi = min(far, s0 + chord);
            if (hi <= lo) { continue; }
            let h = sqrt(max(h2, 0.01));
            let j = (atan((hi - s0) / h) - atan((lo - s0) / h)) / h;
            // The lamp's fade toward the end of its reach, taken where the stretch is nearest it.
            let sc = clamp(s0, lo, hi);
            let dc2 = h2 + sq(sc - s0);
            let window = sq(saturate(1.0 - sq(dc2 / (range * range))));
            // Drops throw nearly all their light on past them: the rain between the eye and a
            // lamp glows, in a halo round the lamp as the eye sees it, and rain off to its side
            // hardly at all (lit evenly every way, a lane of lanterns filled with one fog).
            let to_lamp = normalize(at - view * lo);
            let phase = 0.3 + 3.5 * pow(saturate(dot(view, to_lamp)), 16.0);
            c += l.color_radius.rgb * (phase * window * j);
        }
    }
    return c * INV_PI * 0.15;
}

// A lightning channel's light scattered toward the eye by the rain along the view ray `view`
// out to `far` meters, per candela and per unit of the rain's opacity per meter (1/m²): the
// airlight integral of 1/d² along the ray, taken from the point of the channel the ray passes
// nearest.
fn flash_through_rain(view: vec3<f32>, far: f32) -> f32 {
    let a = precip.flash.xyz;
    let ab = precip.flash_to.xyz - a;
    // Closest points of the ray (from the eye along `view`) and the channel's segment.
    let ab2 = max(dot(ab, ab), 1.0);
    let b = dot(view, ab);
    let denom = ab2 - b * b;
    var t = 0.5;
    if (denom > 1e-3 * ab2) { t = saturate((dot(a, view) * b - dot(a, ab)) / denom); }
    let at = a + ab * t;
    let s0 = dot(at, view);
    let h = sqrt(max(dot(at, at) - s0 * s0, 0.0) + FLASH_CORE_M * FLASH_CORE_M);
    return max(atan((far - s0) / h) - atan(-s0 / h), 0.0) / h * (1.0 / (4.0 * PI));
}

@fragment
fn fs_sheet(in: SheetOut) -> @location(0) vec4<f32> {
    let rel = in.rel;
    let dist = length(rel);
    let view = rel / dist;
    let r = in.coord.z;
    let near_plane = frame.exposure.z;
    let scene = textureLoad(prepass_depth, vec2<i32>(in.position.xy), 0);
    let view_depth = in.view_depth;
    if (in.coord.w < -0.5) {
        // The halo layer: every lamp's light scattered by the rain and mist between the eye
        // and the scene behind, added to the picture.
        let reach = min(near_plane / max(scene, 1e-7) * dist / max(view_depth, 1e-3), HALO_REACH);
        let thick = precip.sheet.y + HALO_MIST * precip.sheet_fall.z;
        var halo = lamps_through_rain(view, 0.0, reach) * thick * HALO_GAIN;
        // A lightning channel stands in its own glow: the rain round it scatters its light,
        // brightest where the eye looks close past it and fading out to the sides.
        if (precip.flash.w > 0.0) {
            let far = min(near_plane / max(scene, 1e-7) * dist / max(view_depth, 1e-3), FLASH_REACH);
            halo += vec3<f32>(0.75, 0.82, 1.0)
                * (precip.flash.w * flash_through_rain(view, far) * precip.sheet.y * FLASH_IN_RAIN);
        }
        return vec4<f32>(min(pre_expose(halo), vec3<f32>(60000.0)), 0.0);
    }
    let ring = u32(in.coord.w + 0.5);
    // The sheet shows the rain from itself to the next ring out, or to the wall behind it if
    // that is nearer: a sheet against a house front shows only the rain before the house.
    let room = (near_plane / max(scene, 1e-7) - view_depth) * dist / max(view_depth, 1e-3);
    let depth = clamp(room, 0.0, dist * (SHEET_STEP - 1.0));
    var fade = 1.0 - smoothstep(0.55, 1.0, abs(rel.y) / (r * SHEET_RISE));
    // Rain falls from the cloud base, not from above it.
    fade *= 1.0 - smoothstep(0.7, 1.0, rel.y / max(precip.sheet_fall.w, 1.0));
    // No rain under a roof, and under crowns only what gets through the leaves.
    fade *= select(1.0, 0.0, roofed(rel)) * canopy_rain_through(rel);
    // Rain is uneven: gust fronts herd it into curtains, and it thins and thickens in drifts
    // the wind carries along.
    // Both are looked up where this rain will land, so a curtain leans with the wind as its
    // streaks do (looked up straight below, curtains stood as upright pillars in the sky).
    let lean = precip.velocity.xz * (rel.y / max(-precip.velocity.y, 1.0));
    let lands = rel + vec3<f32>(lean.x, 0.0, lean.y);
    let world = lands.xz + frame.camera_world_frac.xz - precip.velocity.xz * precip.look.w * 0.6;
    let drift = value_noise2(world * 0.035) * 0.65 + value_noise2(world * 0.011 + 7.3) * 0.35;
    let curtain = (1.0 + precip.sheet_fall.y * gust_waves(frame.gusts, lands.xz + frame.gust_offset.xy))
        * (0.6 + 0.8 * drift);

    // Thin lines on the inner rings, fine dashes further out.
    let px = dist * pixel_angle();
    let hw = max(0.5 * SHEET_DROP_M, 0.7 * px);
    let thin = sqrt(0.5 * SHEET_DROP_M / hw);
    let len = max(precip.sheet.w, 8.0 * px);
    let spacing = max(0.11 * sqrt(r / precip.sheet.z), 6.0 * hw);
    let lines = sheet_streaks(in.coord.x, in.coord.y, spacing, hw, len, 0.22, ring * 2u + 1u)
        + 0.7 * sheet_streaks(in.coord.x + 3.3, in.coord.y, spacing * 1.6, hw, len * 1.5, 0.2, ring * 2u + 2u);
    let part = depth / (dist * (SHEET_STEP - 1.0));
    let streaks = saturate(precip.sheet.x * thin * lines * curtain * fade * part);
    // The spray of the drops too fine and too many to see one by one, which greys the far
    // side of a street in a downpour.
    // (Fading over the distance where that rain comes in, so the far shore and the sky over
    // it are veiled alike.)
    let scene_dist = near_plane / max(scene, 1e-7) * dist / max(view_depth, 1e-3);
    let before_sky = mix(1.0, SPRAY_ON_SKY, smoothstep(300.0, 1500.0, scene_dist));
    let spray = (1.0 - exp(-precip.sheet.y * curtain * depth * before_sky)) * fade;

    let seen = streaks + spray;
    // Streaks near a lamp catch its light (the nearer rings only: further out it is too faint
    // to pay for).
    var glow = vec3<f32>(0.0);
    if (ring < 3u && streaks > 0.002) {
        glow = lamps_through_rain(view, dist, dist + max(depth, 0.5)) * precip.sheet_fall.z
            * streaks / max(depth, 0.5) * HALO_GAIN;
    }
    // A lightning flash lights the streaks round its channel.
    if (precip.flash.w > 0.0 && streaks > 0.002) {
        let ab = precip.flash_to.xyz - precip.flash.xyz;
        let t = saturate(dot(rel - precip.flash.xyz, ab) / max(dot(ab, ab), 1.0));
        let to_flash = precip.flash.xyz + ab * t - rel;
        glow += vec3<f32>(0.75, 0.82, 1.0)
            * (precip.flash.w / max(dot(to_flash, to_flash), 2500.0) * INV_PI * FLASH_ON_SHEETS * streaks);
    }
    let color = pre_expose(in.sky * seen + glow);
    return vec4<f32>(min(color, vec3<f32>(60000.0)), saturate(streaks * DROP_COVER + spray));
}

// ---------------------------------------------------------------- roof run-off

// How far from a spot on a roof its edge is looked for, m.
const DRIP_REACH: f32 = 0.6;
// Strings of drops from one spot of an edge, and the drops in the air in each.
const DRIP_STRINGS: u32 = 2u;
const DRIP_DROPS: u32 = 4u;
// The least a roof stands over what lies beside it for its edge to drip, m.
const DRIP_MIN_FALL: f32 = 1.2;
const DRIP_GRAVITY: f32 = 9.81;

struct DripSite {
    top: vec3<f32>,     // where the water leaves the edge, camera-relative
    fall: f32,          // how far it falls, m
    along: vec2<f32>,   // along the edge (unit, x/z)
    rate: f32,          // how hard it runs here, 0..1 (0: no edge here)
    seed: vec3<f32>,
};

// The spot of a roof's edge in cell `site` of the square of cells around the camera, if an
// edge runs through it. The cells are the world's, so an edge drips at the same places
// whichever way the camera turns or walks. Read from the sky occlusion map: a spot whose
// neighbor a short way off lies much lower is a roof beside its drop.
fn drip_site(site: u32) -> DripSite {
    var out: DripSite;
    out.rate = 0.0;
    let cell = precip.drip.z;
    let n = u32(round(2.0 * precip.drip.y / cell));
    let grid = vec2<i32>(i32(site % n), i32(site / n)) - vec2<i32>(i32(n / 2u));
    let world = vec2<i32>(floor(frame.camera_world_frac.xz / cell)) + grid;
    let h = pcg3(vec3<u32>(bitcast<u32>(world.x), bitcast<u32>(world.y), 77u));
    out.seed = h;
    let p = (vec2<f32>(world) + h.xy) * cell - frame.camera_world_frac.xz;
    let far = length(p) / precip.drip.y;
    if (far >= 1.0) { return out; }
    let here = surface_height(p);
    if (here.y < 0.5) { return out; }
    // The lowest of four neighbors, the four turned differently at each spot.
    let turn = h.z * TAU;
    let d0 = vec2<f32>(cos(turn), sin(turn));
    var low = here.x;
    var dir = vec2<f32>(0.0);
    for (var k = 0; k < 4; k++) {
        let d = select(select(d0, vec2<f32>(-d0.y, d0.x), k == 1), select(-d0, vec2<f32>(d0.y, -d0.x), k == 3), k >= 2);
        let s = surface_height(p + d * DRIP_REACH);
        if (s.y > 0.5 && s.x < low) {
            low = s.x;
            dir = d;
        }
    }
    let fall = here.x - low;
    if (fall < DRIP_MIN_FALL) { return out; }
    // Close in on the edge between the spot and that neighbor.
    var a = 0.0;
    var b = DRIP_REACH;
    var lip = here.x;
    for (var k = 0; k < 3; k++) {
        let m = 0.5 * (a + b);
        let s = surface_height(p + dir * m);
        if (s.x > here.x - 0.5 * fall) {
            a = m;
            lip = s.x;
        } else {
            b = m;
        }
    }
    // A roof that slopes down to this edge sheds its water here; a gable end or a flat top
    // only what falls on its rim.
    let back = surface_height(p - dir * DRIP_REACH);
    let slope = select(0.0, (back.x - here.x) / DRIP_REACH, back.y > 0.5);
    let shed = saturate(0.35 + 1.6 * slope);
    let edge = p + dir * (b + 0.03);
    out.top = vec3<f32>(edge.x, lip, edge.y);
    out.fall = lip - low;
    out.along = vec2<f32>(-dir.y, dir.x);
    out.rate = precip.drip.x * shed * (1.0 - smoothstep(0.7, 1.0, far));
    return out;
}

// Where string `string` of a site hangs along the edge, m from the site, and its own clock
// offset 0..1.
fn drip_string(site: DripSite, string: u32) -> vec2<f32> {
    let h = pcg3(vec3<u32>(u32(site.seed.x * 65536.0), string, 311u));
    return vec2<f32>((f32(string) + h.x - 0.5 * f32(DRIP_STRINGS)) * precip.drip.z / f32(DRIP_STRINGS), h.y);
}

// Water running off roof edges: strings of drops, each falling faster the further it has
// fallen, from the edge to whatever lies under it.
@vertex
fn vs_drip(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> PrecipOut {
    let per_site = DRIP_STRINGS * DRIP_DROPS;
    let site = drip_site(i / per_site);
    let k = i % per_site;
    let string = k / DRIP_DROPS;
    let place = drip_string(site, string);
    // In lighter rain fewer strings run, and fewer drops follow each other down them.
    let pick = pcg3(vec3<u32>(u32(site.seed.y * 65536.0), k, 419u));
    if (site.rate <= 0.0 || pick.x > site.rate * 1.5) { return culled(); }
    let time = sqrt(2.0 * site.fall / DRIP_GRAVITY);
    let age = fract(precip.look.w / time + f32(k % DRIP_DROPS) / f32(DRIP_DROPS) + place.y) * time;
    let speed = 0.3 + DRIP_GRAVITY * age;
    let fallen = 0.3 * age + 0.5 * DRIP_GRAVITY * age * age;
    // The wind carries a falling drop a little way with it.
    let blown = precip.velocity.xz * 0.12 * age;
    let rel = site.top + vec3<f32>(site.along.x * place.x + blown.x, -fallen, site.along.y * place.x + blown.y);
    let dist = length(rel);
    let to_eye = -rel / max(dist, 1e-3);
    let axis = normalize(vec3<f32>(precip.velocity.x * 0.12, -speed, precip.velocity.z * 0.12));
    var side = cross(axis, to_eye);
    let side_len = length(side);
    if (side_len < 1e-3 || dist < 0.4) { return culled(); }
    side /= side_len;
    // A gathered drop is a good deal bigger than a raindrop.
    let size = precip.velocity.w * 2.2;
    let len = speed * precip.area.w + size;
    let width = max(size, dist * pixel_angle() * 1.3);
    let coverage = sqrt(size / width);
    let c = corner(v);
    let p = rel - axis * len * c.y + side * width * 0.5 * c.x;
    var out: PrecipOut;
    out.misc = vec4(0.0);
    out.position = frame.view_proj * vec4<f32>(p, 1.0);
    out.uv = c;
    let light = drop_light(rel, -to_eye);
    out.color = vec4<f32>(pre_expose(light) * 1.2, 2.4 * precip.look.x * coverage * (0.6 + 0.4 * pick.y));
    return out;
}

// The splash where each string of run-off lands, thrown up as its drops arrive.
@vertex
fn vs_drip_splash(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> PrecipOut {
    let site = drip_site(i / DRIP_STRINGS);
    let string = i % DRIP_STRINGS;
    if (site.rate <= 0.0) { return culled(); }
    let place = drip_string(site, string);
    let time = sqrt(2.0 * site.fall / DRIP_GRAVITY);
    let phase = fract((precip.look.w / time + place.y) * f32(DRIP_DROPS));
    let blown = precip.velocity.xz * 0.12 * time;
    let rel = site.top + vec3<f32>(site.along.x * place.x + blown.x, 0.01 - site.fall, site.along.y * place.x + blown.y);
    let dist = length(rel);
    if (dist < 0.4) { return culled(); }
    let to_eye = -rel / dist;
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), to_eye) + vec3(1e-4, 0.0, 0.0));
    let size = precip.splash.y * 1.5;
    let c = corner(v);
    let p = rel + right * c.x * size + vec3<f32>(0.0, c.y * size, 0.0);
    var out: PrecipOut;
    out.position = frame.view_proj * vec4<f32>(p, 1.0);
    out.uv = vec2<f32>(c.x, c.y);
    out.color = vec4<f32>(pre_expose(drop_light(rel, -to_eye)), 2.0 * precip.look.x * saturate(site.rate * 1.5));
    out.misc = vec4<f32>(phase, 0.0, 0.0, 0.0);
    return out;
}

// ---------------------------------------------------------------- streams off high edges

// The water of a ledge, a cliff top or a wall walk does not come off its lip evenly: at a
// tenth of a liter a second for each meter of lip it only drips (the run-off above). It
// gathers at the lip's low spots, one every dozen strides or so, and falls from each as a
// stream: a clear rope for the first hand to a few meters by how much it carries, then torn
// into strings of drops that stretch as they fall and widen into spray. Fifteen meters take
// about two seconds; drops top out near 9 m/s where a thick stream keeps gaining.
// (Numbers: game-engine-research/weather/wet-rock-quarry-rain-2026-12-23.md.)

// Pieces a stream is drawn in, top to foot (its path bends out from the lip and downwind).
const FALL_PIECES: u32 = 8u;
// Of the spots an edge is found at, one in this many gathers a stream.
const FALL_ONE_IN: f32 = 4.0;

struct FallSite {
    top: vec3<f32>,     // where the water leaves the lip, camera-relative
    fall: f32,          // how far it falls, m
    away: vec2<f32>,    // out from the face (unit, x/z)
    flow: f32,          // how much it carries, 0..1 and a little over (0: no stream here)
    seed: vec3<f32>,
};

// How long water that leaves a lip at rest takes to fall `m` meters when it tops out at
// `top_speed`, s.
fn fall_time(m: f32, top_speed: f32) -> f32 {
    let t_c = top_speed / DRIP_GRAVITY;
    let m_c = 0.5 * top_speed * t_c;
    if (m <= m_c) { return sqrt(2.0 * m / DRIP_GRAVITY); }
    return t_c + (m - m_c) / top_speed;
}

// And how far it has fallen after `t` seconds, m.
fn fallen_after(t: f32, top_speed: f32) -> f32 {
    let t_c = top_speed / DRIP_GRAVITY;
    if (t <= t_c) { return 0.5 * DRIP_GRAVITY * t * t; }
    return 0.5 * top_speed * t_c + (t - t_c) * top_speed;
}

// The stream of cell `site` of the square of cells around the camera, if a high edge runs
// through it and gathers one there. World cells, as the run-off's.
fn fall_site(site: u32) -> FallSite {
    var out: FallSite;
    out.flow = 0.0;
    let cell = precip.falls.z;
    let n = u32(round(2.0 * precip.falls.y / cell));
    let grid = vec2<i32>(i32(site % n), i32(site / n)) - vec2<i32>(i32(n / 2u));
    let world = vec2<i32>(floor(frame.camera_world_frac.xz / cell)) + grid;
    let h = pcg3(vec3<u32>(bitcast<u32>(world.x), bitcast<u32>(world.y), 131u));
    let pick = pcg3(vec3<u32>(bitcast<u32>(world.y), bitcast<u32>(world.x), 733u));
    out.seed = h;
    if (pick.x * FALL_ONE_IN > 1.0) { return out; }
    let p = (vec2<f32>(world) + h.xy) * cell - frame.camera_world_frac.xz;
    let far = length(p) / precip.falls.y;
    if (far >= 1.0) { return out; }
    let here = surface_height(p);
    if (here.y < 0.5) { return out; }
    // The lowest of eight spots round it, the ring turned differently at each.
    let reach = 0.75 * cell;
    let turn = h.z * TAU;
    var low = here.x;
    var dir = vec2<f32>(0.0);
    for (var k = 0; k < 8; k++) {
        let a = turn + f32(k) * (TAU / 8.0);
        let d = vec2<f32>(cos(a), sin(a));
        let s = surface_height(p + d * reach);
        if (s.y > 0.5 && s.x < low) {
            low = s.x;
            dir = d;
        }
    }
    if (here.x - low < precip.falls.w) { return out; }
    // Close in on the lip between the spot and that neighbor.
    var a = 0.0;
    var b = reach;
    var lip = here.x;
    for (var k = 0; k < 5; k++) {
        let m = 0.5 * (a + b);
        let s = surface_height(p + dir * m);
        if (s.x > here.x - 0.5 * (here.x - low)) {
            a = m;
            lip = s.x;
        } else {
            b = m;
        }
    }
    // Water gathers on a level top: a bench, a cliff top, a wall walk, a flat roof. A pitched
    // roof sheds evenly along its eaves (the run-off), and a thin wall has nothing to shed.
    let back = surface_height(p + dir * (b - 3.0));
    if (back.y < 0.5 || abs(back.x - lip) > 1.5) { return out; }
    // What it falls onto, a little way out (not the face's own foot ledge of rubble).
    let landing = surface_height(p + dir * (b + 0.8));
    let floor_y = select(low, min(low, landing.x), landing.y > 0.5);
    let fall = lip - floor_y;
    if (fall < precip.falls.w) { return out; }
    // More comes to a lip that higher ground behind it sheds onto: in a stepped pit the
    // lips grow heavier bench by bench on the way down.
    let behind = surface_height(p - dir * 16.0);
    let further = surface_height(p - dir * 34.0);
    let rise = max(select(0.0, behind.x - here.x, behind.y > 0.5), select(0.0, further.x - here.x, further.y > 0.5));
    let edge = p + dir * (b + 0.05);
    out.top = vec3<f32>(edge.x, lip, edge.y);
    out.fall = fall;
    out.away = dir;
    out.flow = precip.falls.x * (0.3 + 0.7 * pick.y) * (0.65 + 0.7 * saturate(rise / 24.0))
        * (1.0 - smoothstep(0.8, 1.0, far));
    return out;
}

// How fast a stream's water ends up falling, m/s: drops, or a rope of water that holds
// together and keeps gaining.
fn fall_top_speed(flow: f32) -> f32 {
    return mix(9.0, 15.0, saturate(flow));
}

@vertex
fn vs_fall(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> PrecipOut {
    let site = fall_site(i);
    if (site.flow <= 0.02) { return culled(); }
    let piece = v / 6u;
    let c = corner(v % 6u);
    let top_speed = fall_top_speed(site.flow);
    let time = fall_time(site.fall, top_speed);
    // Even steps down the fall (the pieces near the lip are short in time).
    let part = (f32(piece) + c.y) / f32(FALL_PIECES);
    let t = fall_time(site.fall * part, top_speed);
    let fallen = site.fall * part;
    // It leaves the lip with a little speed outward, and the wind leans it.
    let out_speed = 0.35 + 0.9 * site.flow;
    let drift = site.away * out_speed * t + precip.velocity.xz * 0.1 * t * t / max(time, 0.3);
    let rel = site.top + vec3<f32>(drift.x, -fallen, drift.y);
    let dist = length(rel);
    if (dist < 0.6) { return culled(); }
    let to_eye = -rel / dist;
    var side = cross(vec3<f32>(0.0, 1.0, 0.0), to_eye);
    let side_len = length(side);
    if (side_len < 1e-3) { return culled(); }
    side /= side_len;
    // A finger to a hand wide at the lip, spreading into strings of drops on the way down.
    let real = (0.03 + 0.09 * site.flow) * (1.0 + 0.22 * fallen);
    let width = max(real, dist * pixel_angle() * 1.4);
    let p = rel + side * width * 0.5 * c.x;
    var out: PrecipOut;
    out.position = frame.view_proj * vec4<f32>(p, 1.0);
    out.uv = vec2<f32>(c.x, fallen);
    let light = drop_light(rel, -to_eye);
    // Thinner than a pixel, it covers less of it.
    // And as it spreads the same water covers less of what is behind it.
    out.color = vec4<f32>(pre_expose(light) * 1.25, sqrt(real / width) * saturate(0.4 + 0.45 * site.flow) / (1.0 + 0.07 * fallen));
    out.misc = vec4<f32>(t, site.flow, site.seed.x * 61.0, site.fall);
    return out;
}

@fragment
fn fs_fall(in: PrecipOut) -> @location(0) vec4<f32> {
    let fallen = in.uv.y;
    let flow = in.misc.y;
    // When this water left the lip: a clot of it keeps that moment all the way down, so the
    // pattern falls with the water and stretches as it gains speed.
    let left = precip.look.w - in.misc.x;
    let across = exp(-3.2 * in.uv.x * in.uv.x) * (1.0 - smoothstep(0.75, 1.0, abs(in.uv.x)));
    // A whole rope near the lip, strings of drops below it.
    let rope = 0.15 + 1.2 * flow * flow;
    let torn = saturate((fallen - rope) / 2.0);
    let clots = value_noise2(vec2<f32>(left * (5.0 + 4.0 * hash12(vec2<f32>(in.misc.z, 3.0))) + in.misc.z, in.uv.x * 1.3 + in.misc.z));
    let fine = value_noise2(vec2<f32>(left * 17.0 + in.misc.z * 3.0, in.uv.x * 3.0));
    let strings = smoothstep(0.3 * torn, 0.3 * torn + 0.3, clots * 0.7 + fine * 0.3 + 0.25 * (1.0 - torn));
    // It lands in its own spray.
    let foot = 1.0 - 0.5 * smoothstep(in.misc.w - 0.8, in.misc.w, fallen);
    let a = saturate(in.color.a * across * mix(1.0, strings, torn) * mix(1.0, 0.7, torn) * foot);
    return vec4<f32>(min(in.color.rgb, vec3(60000.0)) * a, a);
}

// Where a stream lands: a boil of spray thrown up from the floor.
@vertex
fn vs_fall_foot(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> PrecipOut {
    let site = fall_site(i);
    if (site.flow <= 0.02) { return culled(); }
    let top_speed = fall_top_speed(site.flow);
    let time = fall_time(site.fall, top_speed);
    let drift = site.away * (0.35 + 0.9 * site.flow) * time + precip.velocity.xz * 0.1 * time;
    let size = 0.3 + 0.6 * site.flow;
    let rel = site.top + vec3<f32>(drift.x, 0.02 - site.fall, drift.y);
    let dist = length(rel);
    if (dist < 0.6) { return culled(); }
    let to_eye = -rel / dist;
    let right = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), to_eye) + vec3(1e-4, 0.0, 0.0));
    let c = corner(v);
    let p = rel + right * c.x * size + vec3<f32>(0.0, c.y * size * 0.8, 0.0);
    var out: PrecipOut;
    out.position = frame.view_proj * vec4<f32>(p, 1.0);
    out.uv = c;
    out.color = vec4<f32>(pre_expose(drop_light(rel, -to_eye)), saturate(0.25 + 0.35 * site.flow));
    out.misc = vec4<f32>(precip.look.w * (1.6 + site.seed.y) + site.seed.x * 9.0, site.flow, site.seed.x * 61.0, 0.0);
    return out;
}

@fragment
fn fs_fall_foot(in: PrecipOut) -> @location(0) vec4<f32> {
    // A low dome of spray that boils: thickest at the floor in the middle.
    let x = in.uv.x;
    let y = in.uv.y;
    let boil = value_noise2(vec2<f32>(x * 3.0 + in.misc.z, y * 4.0 - in.misc.x * 1.7))
        * value_noise2(vec2<f32>(x * 7.0 - in.misc.x, y * 6.0 - in.misc.x * 2.6 + in.misc.z));
    let dome = saturate(1.0 - x * x - y * y * 0.9) * (1.0 - smoothstep(0.0, 1.0, y) * 0.6);
    let a = saturate(in.color.a * dome * (0.35 + 2.4 * boil));
    return vec4<f32>(min(in.color.rgb, vec3(60000.0)) * a, a);
}

// Lightning: blinding channel with a soft halo, fading inside the cloud.
@vertex
fn vs_bolt(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> PrecipOut {
    // Per segment: start and core width (m), end and the flash's brightness, the segment's
    // share of it (1 on the main channel, less on branches).
    let a = segments[i * 3u];
    let b = segments[i * 3u + 1u];
    let share = segments[i * 3u + 2u].x;
    let c = corner(v);
    let p0 = a.xyz;
    let p1 = b.xyz;
    let mid = mix(p0, p1, c.y);
    let dist = length(mid);
    let axis = normalize(p1 - p0 + vec3(1e-5));
    let side = normalize(cross(axis, -mid / max(dist, 1e-3)) + vec3(1e-5));
    let core = max(a.w, dist * pixel_angle() * 1.5);
    // The quad reaches well past the core for the glow of the air and rain around it.
    let p = mid + side * core * c.x * BOLT_HALO;
    var out: PrecipOut;
    out.misc = vec4(0.0);
    out.position = frame.view_proj * vec4<f32>(p, 1.0);
    out.uv = c;
    let altitude = frame.camera_world.w + mid.y;
    let in_cloud = exp(-max(altitude - precip.bolt.w, 0.0) / 250.0);
    let haze = exp(-dist / 30000.0);
    // Display-referred cap: blinding white, but bloom stays a glow instead of a wall of light.
    // Branches take their share after the cap, so they stay dimmer than the channel.
    out.color = vec4<f32>(min(pre_expose(precip.bolt.rgb * b.w * in_cloud * haze), vec3(40.0)) * share, 1.0);
    return out;
}

@fragment
fn fs_bolt(in: PrecipOut) -> @location(0) vec4<f32> {
    // A hot core with soft edges, and a faint glow in the air and rain around it that
    // the renderer's bloom (which only spreads what is bright) doesn't give a thin channel.
    let x = abs(in.uv.x) * BOLT_HALO;
    let core = smoothstep(1.0, 0.2, x);
    let glow = 0.06 * exp(-1.2 * x) * (1.0 - smoothstep(0.6, 1.0, abs(in.uv.x)));
    return vec4<f32>(min(in.color.rgb, vec3(60000.0)) * (core + glow), 0.0);
}
