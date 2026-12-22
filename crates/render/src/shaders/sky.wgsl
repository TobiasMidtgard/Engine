// Sky: physically based atmosphere (lib_atmosphere: multiple scattering from look-up tables),
// sun disc, a simple cloud layer and stars, behind the volumetric fog. Also renders the
// equirectangular environment map used for ambient light and reflections. Requires lib_types +
// lib_frame + lib_atmosphere.

fn star_field(dir: vec3<f32>) -> vec3<f32> {
    let p = dir * 400.0;
    let cell = floor(p);
    let h = hash13(cell);
    if (h < 0.996) { return vec3(0.0); }
    let f = fract(p) - 0.5;
    let d = length(f);
    let brightness = (h - 0.996) / 0.004;
    let twinkle = 0.7 + 0.3 * sin(frame.time.y * (2.0 + h * 5.0) + h * 100.0);
    return vec3(0.8, 0.85, 1.0) * smoothstep(0.25, 0.0, d) * brightness * twinkle * 0.05;
}

// Cheap 2D cloud layer on a spherical shell. Returns (radiance, coverage alpha). Off with
// `RenderSettings::sky_cloud_layer` (frame.sky.x), for features that draw their own clouds.
fn cloud_layer(dir: vec3<f32>, sky: vec3<f32>) -> vec4<f32> {
    let cover = frame.weather.z;
    if (frame.sky.x < 0.5 || cover <= 0.01 || frame.planet.w <= 0.0) { return vec4(0.0); }
    let base_alt = 1500.0;
    let hit = ray_shell(vec3(0.0), frame.camera_world.w, dir, base_alt);
    var t = hit.y;
    if (hit.x > 0.0) { t = hit.x; }
    if (t <= 0.0 || t > 60000.0) { return vec4(0.0); }
    let p = dir * t + frame.camera_world_frac.xyz;
    let drift = frame.wind.xz * frame.time.x * 1.0;
    let uv = (p.xz + drift) / 2200.0;
    let n = fbm2(uv, 6);
    let detail = fbm2(uv * 4.0 + vec2(3.1, 7.7), 4);
    let shape = n * 0.75 + detail * 0.25;
    let density = smoothstep(1.0 - cover * 0.95, 1.05 - cover * 0.5, shape);
    if (density <= 0.0) { return vec4(0.0); }
    let thickness = density * mix(0.6, 1.0, cover);
    // Light: forward-scattered sun through the cloud plus ambient sky.
    let sun = frame.sun_dir.xyz;
    let sun_col = frame.sun_color.rgb * sun_transmittance(dir * min(t, 20000.0));
    let silver = pow(saturate(dot(dir, sun)), 6.0) * 0.6;
    let self_shadow = exp(-thickness * 2.5 * (1.0 + frame.weather.w * 0.2));
    let lit = sun_col * INV_PI * (0.25 * self_shadow + silver * self_shadow) * 0.9;
    let ambient = sky * 0.6 + frame.ambient.rgb * 0.4;
    var col = lit + ambient * (0.6 + 0.4 * (1.0 - thickness));
    // Storm clouds are darker.
    col *= mix(1.0, 0.35, saturate(frame.weather.w / 20.0));
    // Fade toward the horizon (haze).
    let horizon = saturate(t / 60000.0);
    let alpha = density * (1.0 - horizon * horizon);
    return vec4(col, alpha);
}

// The planet's surface far away (beyond the terrain): lit by the sun and sky, seen through air.
fn planet_ground(dir: vec3<f32>, t: f32) -> vec3<f32> {
    let p = dir * t;
    let n = normalize(p - frame.planet.xyz);
    let sun = frame.sun_dir.xyz;
    let n_dot_l = dot(n, sun);
    let sun_light = frame.sun_color.rgb * sun_transmittance(p + n * 10.0) * cloud_shadow(p) * saturate(n_dot_l);
    var sky_light = frame.sun_color.rgb * 0.12 * smoothstep(-0.15, 0.3, n_dot_l);
    // Seen from high above, the sky that lights it is the air's over the ground, as for terrain.
    let own_sky = atmosphere_sky_ambient_weight(p);
    if (own_sky > 0.0) {
        sky_light = mix(sky_light, atmosphere_sky_ambient(p, n) * frame.sun_color.rgb * PI, own_sky);
    }
    let albedo = frame.ground.rgb;
    return albedo * (sun_light + sky_light) * INV_PI + frame.ambient.rgb * albedo;
}

fn sky_radiance(dir: vec3<f32>, with_sun: bool) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    // Transmittance toward space along `dir` (sun disc, stars).
    var to_space = vec3<f32>(1.0);
    if (frame.planet.w > 0.0) {
        // Below the planet's mean surface (a canyon floor, a basin) the ground below the
        // horizon is still there: the sky is as seen from just above the surface.
        let h0 = max(frame.camera_world.w, 1.0);
        let mu = dot(dir, normalize(-frame.planet.xyz));
        if (sky_view_valid()) {
            c = sky_view_radiance(dir) * frame.sun_color.rgb;
            let ground = ray_shell_mu(h0, mu, 0.0);
            if (ground.x > 0.0) {
                // Below the horizon: the planet, seen through the air.
                return c + planet_ground(dir, ground.x) * ground_transmittance(h0, mu, ground.x);
            }
            to_space = transmittance_to_top(h0, mu);
        } else {
            // Above the atmosphere: integrate per pixel.
            let a = atmosphere(vec3(0.0), dir, 1e12, 32);
            c = a.radiance * frame.sun_color.rgb;
            if (a.ground_t > 0.0) {
                return c + planet_ground(dir, a.ground_t) * a.transmittance;
            }
            to_space = a.transmittance;
        }
    }
    // Night sky floor and stars. Night follows the main light's elevation and its illuminance at
    // the camera (frame.sky.y, see `sky_night` in frame.rs): under a moon that is the brightest light the
    // stars show, as they do with the sun below the horizon.
    let night = frame.sky.y;
    c += vec3(0.002, 0.003, 0.006) * night;
    c += star_field(dir) * night * to_space;
    // A stand-in moon's glow opposite a sun below the horizon (frame.sky.z). When the light is
    // the moon itself, its disc is drawn below as the light's.
    let moon_dir = -frame.sun_dir.xyz;
    let moon = smoothstep(0.9997, 0.99985, dot(dir, moon_dir)) * frame.sky.z * 0.5;
    c += vec3(moon);
    if (with_sun) {
        // The haze's forward peak around the sun (Mars' dust), drawn with the sun's disc.
        c += atmosphere_aureole(dir) * frame.sun_color.rgb;
        let cos_r = cos(frame.sun_dir.w);
        let cd = dot(dir, frame.sun_dir.xyz);
        if (cd > cos_r) {
            let solid_angle = PI * frame.sun_dir.w * frame.sun_dir.w;
            let mu = saturate((cd - cos_r) / (1.0 - cos_r));
            let limb = 0.4 + 0.6 * sqrt(mu);
            c += frame.sun_color.rgb / solid_angle * to_space * limb;
        }
    }
    let cl = cloud_layer(dir, c);
    c = mix(c, cl.rgb, cl.a);
    return c;
}

fn view_dir(uv: vec2<f32>) -> vec3<f32> {
    if (frame.exposure.w > 0.5) {
        return normalize(-frame.inv_view[2].xyz);
    }
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1.0, 1.0);
    let p = frame.inv_view_proj * ndc;
    return normalize(p.xyz / p.w);
}

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> FullscreenOut {
    return fullscreen_vertex(i, 0.0);
}

@fragment
fn fs_sky(in: FullscreenOut) -> @location(0) vec4<f32> {
    let dir = view_dir(in.uv);
    // Fog in front of the sky: sunbeams against the sky, the sun's disc dimmed by mist, and the
    // height fog out to the horizon, as over distant ground.
    let c = apply_full_sky_fog(pre_expose(sky_radiance(dir, true)), dir, in.position.xy);
    return vec4<f32>(min(c, vec3(60000.0)), 1.0);
}

// How bright the night sky is shown at least, pre-exposed, at the zenith (twice that at the
// horizon): a deep blue that roofs, trees and hills stand black against.
const NIGHT_SKY_SEEN: f32 = 0.02;

// The night sky as the eye sees it (`NightSkyFeature`, drawn over every sky pixel after the
// sky and the weather's clouds, with the larger of the two kept in each channel). Exposed for
// lamps or a fire, the sky's own light (a few thousandths of a candela a square meter) is ten
// stops under and shows pure black, as a camera shows it; the eye looking up adapts to the sky
// and sees a deep blue, brighter toward the horizon. A sky already brighter (moonlit with no
// lamps about, dusk, day) is left as it is. Clouds hide the blue (`frame.weather.z`, the cloud
// cover): an overcast night is a dark grey vault, OVERCAST_NIGHT_SHARE as bright, and a storm's
// clouds lit by a flash are brighter than that and show as they are.
@fragment
fn fs_night_sky(in: FullscreenOut) -> @location(0) vec4<f32> {
    let night = frame.sky.y;
    // No air, no blue: with the atmosphere off (a void, a test box, space) the sky stays black.
    if (night <= 0.0 || frame.planet.w <= 0.0) { return vec4<f32>(0.0); }
    // Above the air there is no airglow to adapt to: from orbit and beyond, on the night side
    // (out toward the Sun-Earth L2 point the Sun is straight "below"), space is black. The
    // floor fades out from the top of the atmosphere to twice that height.
    let height = length(frame.planet.xyz) - frame.planet.w;
    let in_air = 1.0 - smoothstep(frame.atmosphere.x, 2.0 * frame.atmosphere.x, height);
    if (in_air <= 0.0) { return vec4<f32>(0.0); }
    let up = saturate(dot(view_dir(in.uv), fog_up(vec3<f32>(0.0))));
    let seen = NIGHT_SKY_SEEN * (0.6 + 1.4 * pow(1.0 - up, 4.0)) * night * in_air;
    let clear = 1.0 - smoothstep(0.4, 0.95, saturate(frame.weather.z));
    // Deep blue under a clear sky, blue-grey under cloud; luminance 1 each.
    let blue = vec3<f32>(0.42, 0.55, 1.0) / 0.5554;
    let grey = vec3<f32>(0.78, 0.8, 0.88) / 0.8024;
    let shade = mix(grey * OVERCAST_NIGHT_SHARE, blue, clear);
    return vec4<f32>(shade * seen, 0.0);
}

// How bright the night sky shows under a full overcast, against a clear one: clouds hold back
// the starlight and airglow but give back some of the lamps' light below them, so hills and
// roofs still stand against a grey vault.
const OVERCAST_NIGHT_SHARE: f32 = 0.6;

@vertex
fn vs_env(@builtin(vertex_index) i: u32) -> FullscreenOut {
    return fullscreen_vertex(i, 0.5);
}

// Environment map: not pre-exposed, no sun disc (lit analytically). Without a planet the
// ground below the horizon is a plane lit by the sky and sun, so reflections and diffuse light
// from below aren't black.
@fragment
fn fs_env(in: FullscreenOut) -> @location(0) vec4<f32> {
    let dir = equirect_to_dir(in.uv);
    var c = sky_radiance(dir, false);
    if (frame.planet.w <= 0.0) {
        c = mix(c, ground_radiance(), smoothstep(0.0, -0.05, dir.y));
    } else if (frame.ground_seen.w > 0.0) {
        // Below the horizon on a planet: the ground the view sees (`frame.ground_seen`) in
        // place of the planet's albedo, so what lights walls from below is the street, the
        // water or the sand round them.
        let below = smoothstep(0.0, -0.05, dot(dir, normalize(-frame.planet.xyz)));
        c = mix(c, frame.ground_seen.rgb * frame.ground.w, saturate(frame.ground_seen.w) * below);
    }
    return vec4<f32>(min(c, vec3(60000.0)), 1.0);
}
