// Lamp glare: the halo the eye's optics scatter round a small bright light (a lantern, a candle,
// a torch), most of all at night when the eye has opened up for the dark round it. A lamp's
// flame is a few pixels across, and what it writes to the image is capped, so bloom alone
// leaves it a dull dot; this draws the halo from the light the lamp actually sends to the eye.
//
// The shape is the halo of Spencer et al.'s glare point spread function for the eye (SIGGRAPH
// 1995, "Physically-Based Glare Effects for Digital Images"), as post.wgsl's `sun_glare`
// draws it round the sun: the luminance at θ degrees from a source is its illuminance at the
// eye times P(θ) = 0.478 f1 + 0.138 f2 per steradian, scaled by the setting (1: the eye's full
// glare). Each lamp is a quad round its place in the image, drawn additively into the HDR image
// before bloom; its vertex shader looks the lamp up in the depth buffer (five taps round it),
// so a lamp behind a wall, a shutter or a person has no halo, and one half hidden half of one.

struct Lamp {
    // xy: where the lamp is in the image (NDC), z: the reverse-Z depth a surface needs to be
    // under (farther) for the lamp to show (a little in front of the lamp), w: the halo's
    // reach (tan of its angle)
    at: vec4<f32>,
    // rgb: illuminance at the eye times the setting, pre-exposed; w: the source's angular
    // radius, degrees (the halo is flat inside it)
    light: vec4<f32>,
};

struct Glare {
    // x: aspect (width / height), y: tan(vertical fov / 2), zw: the depth buffer's size
    view: vec4<f32>,
    lamps: array<Lamp, 32>,
};

@group(0) @binding(0) var<uniform> glare: Glare;
@group(0) @binding(1) var scene_depth: texture_depth_2d;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    // Offset from the lamp in tan units (x scaled by the aspect).
    @location(0) offset: vec2<f32>,
    @location(1) @interpolate(flat) light: vec4<f32>,
    @location(2) @interpolate(flat) reach: f32,
};

// How much of the lamp shows: five depth taps at and round its place.
fn shown(at: vec4<f32>) -> f32 {
    let size = vec2<i32>(glare.view.zw);
    let px = vec2<i32>((vec2<f32>(at.x, -at.y) * 0.5 + 0.5) * glare.view.zw);
    var n = 0.0;
    for (var k = 0; k < 5; k++) {
        var o = vec2<i32>(0, 0);
        if (k == 1) { o = vec2<i32>(2, 0); }
        if (k == 2) { o = vec2<i32>(-2, 0); }
        if (k == 3) { o = vec2<i32>(0, 2); }
        if (k == 4) { o = vec2<i32>(0, -2); }
        let p = px + o;
        if (any(p < vec2<i32>(0)) || any(p >= size)) { continue; }
        // Reverse Z: a surface nearer than the lamp has the greater depth.
        if (textureLoad(scene_depth, p, 0) <= at.z) { n += 1.0; }
    }
    return n / 5.0;
}

@vertex
fn vs_glare(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VsOut {
    var out: VsOut;
    let lamp = glare.lamps[ii];
    let vis = shown(lamp.at);
    // Two triangles round the lamp.
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    let c = corners[vi];
    let reach = lamp.at.w;
    // Tan units to NDC: y over tan(fov / 2), x also over the aspect.
    let ndc = lamp.at.xy + c * reach / glare.view.y * vec2<f32>(1.0 / glare.view.x, 1.0);
    // A hidden lamp draws nothing (a degenerate quad).
    out.clip = select(vec4<f32>(2.0, 2.0, 0.0, 1.0), vec4<f32>(ndc, 0.0, 1.0), vis > 0.0);
    out.offset = c * reach;
    out.light = vec4<f32>(lamp.light.rgb * vis, lamp.light.w);
    out.reach = reach;
    return out;
}

@fragment
fn fs_glare(in: VsOut) -> @location(0) vec4<f32> {
    let r = length(in.offset);
    let theta = max(degrees(atan(r)), in.light.w);
    let t = theta + 0.02;
    let psf = 0.478 * 20.91 / (t * t * t) + 0.138 * 72.37 / (t * t);
    // Faded out toward the quad's edge, where the halo is already below what shows.
    let edge = saturate(1.0 - r / in.reach);
    return vec4<f32>(in.light.rgb * psf * edge * edge, 0.0);
}
