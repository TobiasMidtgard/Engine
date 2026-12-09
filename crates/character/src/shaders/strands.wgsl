// Hair strands (scalp hair, brows, lashes, beard). Requires lib_types + lib_frame + common.wgsl
// + strand_data.wgsl.
//
// Every hair is a polyline of `points_per` points; instance i draws hair i as a ribbon that
// faces the camera. Real hairs are far thinner than a pixel, so a ribbon is drawn at least
// about a pixel wide and keeps only the share of its pixels the true width would cover
// (random per pixel, hair and frame); temporal anti-aliasing averages that into soft,
// correctly thin hair.
//
// Shading is Marschner's fiber model in Karis's fit ("Physically Based Hair Shading in
// Unreal", 2016): a white highlight reflected off the cuticle (R, shifted toward the root by the
// tilted scales), a colored one from light that crossed the fiber twice (TRT, shifted toward the
// tip, with glints), light passing straight through when backlit (TT), and an approximation of
// the light scattered between many fibers, which gives hair its depth and saturated color.
// Each point's occlusion (how deep inside the hair it sits) darkens its sky light, and each
// light is dimmed by the hair and body between it and the point (its optical depth along six
// directions, blended by the light's): a hairdo lit from one side falls into shade toward the
// other, and light that crossed more hair picks up more of its color.

@vertex
fn vs_strand(@builtin(vertex_index) vertex: u32, @builtin(instance_index) hair: u32) -> StrandOut {
    let rp = ribbon_point(hair, vertex);
    let dist = max(length(rp.rel), 1e-3);
    // One pixel at this distance, m.
    let pixel = dist * 2.0 / (frame.proj[1][1] * frame.viewport.y);
    let to_cam = -rp.rel / dist;
    let side = normalize(cross(rp.tangent, to_cam) + vec3<f32>(1e-6, 0.0, 0.0));
    let width = ribbon_width(rp, side);
    let half_width = max(width.x, pixel * 0.55);
    let rel = rp.rel + side * (half_width * ribbon_side(vertex % 6u));
    var out: StrandOut;
    out.rel = rel;
    out.tangent = rp.tangent;
    out.attrs = unpack2x16unorm(strand_attrs[rp.index]);
    out.coverage = saturate(width.x / half_width) * strand_params.lod.z;
    out.lock = select(vec2<f32>(0.0), lock_varying(width, half_width, vertex % 6u), is_locks());
    out.hair = hair;
    out.clip = frame.view_proj * vec4<f32>(rel, 1.0);
    out.clip_now = motion_clip(rel);
    out.clip_prev = prev_motion_clip(prev_model_point(rp.prev_model) + side * (half_width * ribbon_side(vertex % 6u)));
    out.rest = rp.rest;
    out.axis_x = rp.axes[0];
    out.axis_y = rp.axes[1];
    out.axis_z = rp.axes[2];
    return out;
}

// Optical depth of the hair and body between the point and a light in direction `l` (world).
fn strand_depth_toward(in: StrandOut, l: vec3<f32>) -> f32 {
    let dir = vec3<f32>(dot(l, in.axis_x), dot(l, in.axis_y), dot(l, in.axis_z));
    let jitter = hash13(vec3<f32>(in.clip.xy, frame.time.w * 0.37));
    return hair_shadow_depth(in.rest, dir, jitter, 1.0);
}

fn strand_keep(in: StrandOut) -> bool {
    let h = hash13(vec3<f32>(in.clip.xy, frame.time.w * 0.618 + f32(in.hair % 4096u) * 0.37));
    return h < lock_coverage(in.lock, in.coverage);
}

// `hair_color` as the strand renderer colors the near hair (`hair_draw::absorption`): its
// eumelanin absorbs more evenly across the spectrum, (0.53, 0.72, 1.16) to `hair_absorption`'s
// (0.419, 0.697, 1.37), so dark brown hair is brown and not auburn. Grey hairs stay white.
fn strand_hair_color(eumelanin: f32, red: f32, grey: f32, random: f32) -> vec3<f32> {
    let c = hair_color(eumelanin, red, grey, random);
    let e = eumelanin * (0.85 + 0.3 * random);
    let eu = 7.0 * pow(max(e, 0.0), 2.2) + 0.4 * e;
    let neutral = vec3<f32>(0.012, 0.0115, 0.011);
    let even = (c - neutral) * exp(-1.6 * eu * vec3<f32>(0.111, 0.023, -0.21)) + neutral;
    return select(even, c, fract(random * 7.31) < grey * 0.85);
}

fn strand_base_color(kind: u32, random: f32) -> vec3<f32> {
    var pig = character.hair;
    if (kind == 1u || kind == 2u) {
        pig = character.brows;
    } else if (kind == 3u) {
        pig = character.beard;
    }
    var c = strand_hair_color(pig.x, pig.y, pig.z, random);
    // Lashes are much darker than the brows and hair (even fair people's lashes are brown).
    if (kind == 2u) {
        c = strand_hair_color(max(pig.x + 0.45, 0.85), pig.y * 0.3, 0.0, random) * 0.6;
    }
    // Wet hair is darker and deeper in color, as the strand renderer's (`hair_draw::wet_groom`).
    let wet = saturate(pose.wear.w);
    return pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 + wet)) * (1.0 - 0.25 * wet);
}

const HAIR_F0: f32 = 0.04654; // cuticle, index 1.55

fn hair_fresnel(cos_theta: f32) -> f32 {
    return HAIR_F0 + (1.0 - HAIR_F0) * pow(1.0 - saturate(cos_theta), 5.0);
}

fn hair_gauss(b: f32, x: f32) -> f32 {
    return exp(-0.5 * x * x / (b * b)) / (2.5066283 * b);
}

// Light from `l` scattered toward `v` by a fiber along `t` of color `base` (per unit of
// incoming light; includes the fiber's projected width). `rough` is the cuticle's longitudinal
// roughness; per fiber, `glint.x` scales the TRT lobe and `glint.y` the tilt of its cuticle
// scales; `glint.z` scales the R highlight, and `sheen` is its color and (w) its shoulder (as
// the strand renderer's `hair_bsdf` and `hair_sheen`).
fn hair_bsdf(t: vec3<f32>, v: vec3<f32>, l: vec3<f32>, base: vec3<f32>, rough: f32, glint: vec3<f32>, sheen: vec4<f32>) -> vec3<f32> {
    let sin_v = clamp(dot(t, v), -1.0, 1.0);
    let sin_l = clamp(dot(t, l), -1.0, 1.0);
    let cos_theta_d = max(cos(0.5 * abs(asin(sin_v) - asin(sin_l))), 0.05);
    let lp = l - sin_l * t;
    let vp = v - sin_v * t;
    let cos_phi = dot(lp, vp) * inverseSqrt(dot(lp, lp) * dot(vp, vp) + 1e-4);
    let cos_half_phi = sqrt(saturate(0.5 + 0.5 * cos_phi));
    let n_prime = 1.19 / cos_theta_d + 0.36 * cos_theta_d;
    // The cuticle scales tilt the highlights toward the root, about 2-4 degrees (Marschner et al.
    // 2003), differently on each fiber: with one tilt for all, every fiber in a lock lights up at
    // the same place and the highlights read as smooth patches on a wig's shell, not as the
    // streaks real hair shows.
    let shift = 0.035 * glint.y;
    let b = rough * rough;
    let s = sin_l + sin_v;
    let vol = dot(v, l);
    var out = vec3<f32>(0.0);
    // R: off the cuticle.
    let mr = hair_gauss(b * 1.4142 * cos_theta_d, s + shift * 2.0);
    let r = mr * 0.4 * glint.z;
    out += sheen.rgb * (r / (1.0 + sheen.w * r) * cos_half_phi * hair_fresnel(sqrt(saturate(0.5 + 0.5 * vol))));
    // TT: through the fiber.
    let mtt = hair_gauss(b * 0.5, s - shift);
    let a = 1.0 / n_prime;
    let h = cos_half_phi * (1.0 + a * (0.6 - 0.8 * cos_phi));
    let ftt = hair_fresnel(cos_theta_d * sqrt(saturate(1.0 - h * h)));
    let ttt = pow(base, vec3<f32>(0.5 * sqrt(saturate(1.0 - h * h * a * a)) / cos_theta_d));
    out += mtt * exp(-3.65 * cos_phi - 3.98) * sq(1.0 - ftt) * ttt;
    // TRT: in, off the back wall, out.
    let mtrt = hair_gauss(b * 2.0, s - shift * 4.0);
    let ftrt = hair_fresnel(cos_theta_d * 0.5);
    let ttrt = pow(base, vec3<f32>(0.8 / cos_theta_d));
    out += mtrt * exp(17.0 * cos_phi - 16.78) * sq(1.0 - ftrt) * ftrt * ttrt * glint.x;
    return out;
}

// Light scattered between many fibers (Karis's approximation): soft, wrapped, and more
// saturated where the hair shadows itself.
fn hair_multiple(t: vec3<f32>, v: vec3<f32>, l: vec3<f32>, base: vec3<f32>, shadow: f32, scatter: f32) -> vec3<f32> {
    let kajiya = 1.0 - abs(dot(t, l));
    let nf = normalize(v - t * dot(v, t) + vec3<f32>(0.0, 1e-5, 0.0));
    let nl = saturate((dot(nf, l) + 1.0) * 0.25);
    let diffuse = INV_PI * mix(nl * 2.0, kajiya, 0.33) * scatter;
    // Light that wandered through many fibers picks up more of their color.
    let luma = max(dot(base, vec3<f32>(0.2126, 0.7152, 0.0722)), 1e-4);
    let tint = pow(base / luma, vec3<f32>(0.3 * (1.0 - shadow)));
    return base * diffuse * tint;
}

// `shadow` is the shadow map's, `depth` the optical depth of the hair in the way. Light scattered
// between fibers gets through deeper (it goes around them), and takes on their color.
fn hair_light(t: vec3<f32>, v: vec3<f32>, l: vec3<f32>, base: vec3<f32>, rough: f32, glint: vec3<f32>, sheen: vec4<f32>, shadow: f32, depth: f32, scatter: f32) -> vec3<f32> {
    // Fair fibers let more light through than dark ones, but only to the light scattered
    // between them: the hair in the way blocks light singly scattered toward the eye by its
    // cover alone, whatever its color (Zinke et al. 2008, dual scattering). Thinned for fair
    // hair too, every fiber of a light head lit alike and it read as cotton wool.
    let fair = saturate(dot(base, vec3<f32>(0.3, 0.5, 0.2)) * 2.0);
    let tau = depth * mix(1.0, 0.45, fair);
    // The shadow map holds the hair too, so the darker of the two counts, not both.
    let single = min(shadow, exp(-depth));
    // Light that went around many fibers is deeper in their color (its brightest channel kept).
    let tint = pow(base / max(max(base.r, base.g), max(base.b, 1e-4)), vec3<f32>(0.12 * tau));
    let through = min(shadow, exp(-0.3 * tau)) * tint;
    return hair_bsdf(t, v, l, base, rough, glint, sheen) * single
        + hair_multiple(t, v, l, base, single, scatter) * through;
}

// The surroundings mirrored off a fiber along `t` toward `v`: from the cone of directions a
// fiber mirrors toward the eye, five of them (as the strand renderer's `hair_mirror`).
fn hair_mirror(t: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let sin_v = clamp(dot(t, v), -1.0, 1.0);
    let cos_v = sqrt(max(1.0 - sin_v * sin_v, 0.0));
    let n = normalize(v - t * sin_v + vec3<f32>(0.0, 1e-5, 0.0));
    let b = cross(t, n);
    var sum = vec3<f32>(0.0);
    var weights = 0.0;
    for (var k = -2; k <= 2; k++) {
        let phi = f32(k) * 1.0472;
        let l = cos_v * (cos(phi) * n + sin(phi) * b) - sin_v * t;
        let w = cos(0.5 * phi);
        sum += sample_env_rough(l, 0.4) * (w * hair_fresnel(sqrt(saturate(0.5 + 0.5 * dot(v, l)))));
        weights += w;
    }
    return sum / weights;
}

@fragment
fn fs_strand(in: StrandOut) -> @location(0) vec4<f32> {
    if (!strand_keep(in)) {
        discard;
    }
    return vec4<f32>(strand_shade(in), 1.0);
}

// The fringe pass (transparent phase, close-ups): every hair again, blended by its coverage
// where nothing opaque is in front (the hairs the opaque pass kept are, so they don't count
// twice). Over the background a stray hair is in only a few of its pixels each frame, and
// temporal anti-aliasing clips the history of those to the background around them, which leaves
// thin hairs dotted; blended, it covers each of its pixels by its share every frame ("phone-wire
// anti-aliasing", Persson 2011; the two-pass hair of Scheuermann 2004).
@fragment
fn fs_strand_fringe(in: StrandOut) -> @location(0) vec4<f32> {
    return vec4<f32>(strand_shade(in), lock_coverage(in.lock, in.coverage) * FRINGE_ALPHA);
}

const FRINGE_ALPHA: f32 = 0.7;
const HUMAN_SHINE: f32 = 1.5;

fn strand_shade(in: StrandOut) -> vec3<f32> {
    let kind = strand_params.info.y;
    let t = normalize(in.tangent);
    let v = normalize(-in.rel);
    // A normal facing the camera across the fiber.
    let nc = normalize(v - t * dot(v, t) + vec3<f32>(0.0, 1e-5, 0.0));
    // A lock's fibers differ across it, a few bands of its own.
    let band = select(0.0, floor((in.lock.x + 1.0) * 4.0) * 0.618, in.lock.y > 0.0);
    let random = fract(in.attrs.y + band);
    let base = strand_base_color(kind, random);
    let occ = in.attrs.x;
    // Glints: fibers differ in how they catch the light.
    // Head hair's R highlight is brighter than the brows' and beard's, as the strand
    // renderer's (`HUMAN_SHINE`), so the far locks keep the near hair's sheen.
    let glint = vec3<f32>(0.6 + 0.8 * fract(random * 91.7), 0.4 + 1.2 * fract(random * 53.1),
        select(1.0, HUMAN_SHINE, kind == 0u) * (0.66 + 0.68 * fract(random * 17.9)));
    // The highlight's warmth and its shoulder (the strand renderer's `hair_sheen`).
    let hue = base / max(max(base.r, base.g), max(base.b, 1e-4));
    let sheen = vec4<f32>(mix(vec3<f32>(1.0, 0.94, 0.86), hue, 0.22), 0.68);
    // Scalp hair is smoother than brows and beard; fair hair scatters more light between
    // fibers than dark.
    let rough = select(0.42, 0.33, kind == 0u) * (0.85 + 0.3 * fract(random * 37.3))
        * (1.0 - 0.45 * saturate(pose.wear.w));
    // No fiber runs quite straight: each wavers a few degrees every few millimetres and leans
    // its own way, and its highlight moves with it (Unreal's photoreal character jitters the
    // shading tangent per strand; Scheuermann 2004 shifts it by noise). With every fiber of a
    // lock along the same tangent, the highlight is one smooth band, the sheen of a wig.
    let b = normalize(cross(t, nc));
    let w1 = sin(dot(in.rest, vec3<f32>(631.0, 797.0, 563.0)) + random * 61.0);
    let w2 = sin(dot(in.rest, vec3<f32>(-487.0, 913.0, 701.0)) + random * 43.0);
    let lean = vec2<f32>(fract(random * 23.7), fract(random * 71.3)) - 0.5;
    let ts = normalize(t + nc * (0.06 * w1 + 0.1 * lean.x) + b * (0.04 * w2 + 0.06 * lean.y));
    // Brows and lashes lie one or two fibers deep on the skin, so there is next to no light
    // scattered between fibers behind them (in dual scattering the back-scatter comes from the
    // hair behind, Zinke et al. 2008). With a full head's worth, fair brows glow orange.
    let layer = select(1.0, 0.4, kind == 1u || kind == 2u);
    let scatter = mix(0.8, 1.15, saturate(dot(base, vec3<f32>(0.3, 0.5, 0.2)) * 2.5)) * layer;
    // The hair in the way of each light shades it (below); occlusion keeps the gaps between
    // locks and the roots darker.
    let lit = mix(occ, 1.0, 0.6);
    // Head hair: the sky light reaching into it passes fibres on the way and takes their color,
    // by how deep the point sits toward the sky and from the side facing the eye, as the strand
    // renderer shades the near hair (without it the far locks read pale). Its darkening too
    // left the locks a good deal darker than the near hair: their baked occlusion holds it.
    var sky_tint = vec3<f32>(1.0);
    if (kind == 0u) {
        let tau_sky = 0.5 * (strand_depth_toward(in, normalize(vec3<f32>(0.0, 1.0, 0.0) + 0.99 * nc)) + strand_depth_toward(in, nc));
        sky_tint = pow(base / max(max(base.r, base.g), max(base.b, 1e-4)), vec3<f32>(min(0.6 * tau_sky, 3.0)));
    }
    var color = vec3<f32>(0.0);

    // People's capsules: the sun (x) and sky (y) their limbs hide.
    let caps = capsule_occlusion(in.rel, nc);
    let l = frame.sun_dir.xyz;
    let sun = frame.sun_color.rgb * sun_transmittance(in.rel) * cloud_shadow(in.rel);
    if (dot(sun, sun) > 0.0) {
        let shadow = min(shadow_factor(in.rel, nc), caps.x);
        let depth = strand_depth_toward(in, l);
        color += hair_light(ts, v, l, base, rough, glint, sheen, shadow, depth, scatter) * sun * lit;
    }
    let count = frame.counts.x;
    for (var i = 0u; i < count; i++) {
        let light = point_lights[i];
        let to_light = light.position_range.xyz - in.rel;
        let dist2 = dot(to_light, to_light);
        let range = light.position_range.w;
        if (dist2 > range * range) { continue; }
        let pl = to_light * inverseSqrt(max(dist2, 1e-8));
        let falloff = sq(saturate(1.0 - sq(dist2 / (range * range)))) / max(dist2, sq(light.color_radius.w));
        let depth = strand_depth_toward(in, pl);
        color += hair_light(ts, v, pl, base, rough, glint, sheen, 1.0, depth, scatter) * light.color_radius.rgb * falloff * lit;
    }
    let sky_vis = sky_visibility(in.rel, nc);
    // The night fill comes into rooms through their openings (lib_frame `ambient_fill`).
    let fill = ambient_fill(in.rel + nc * 0.2);
    let sky =(sky_ambient_covered(nc, sky_vis) - fill) * sky_vis + fill;
    let ao = min(occ, screen_ao(in.rel)) * caps.y;
    color += base * sky * ao * sky_tint * (0.4 + 0.5 * scatter);
    // The sky's sheen along the fibers.
    let env = hair_mirror(ts, v) * sky_vis + fill * HAIR_F0;
    color += env * sheen.rgb * (glint.z * ao);
    return apply_fog(pre_expose(color), in.rel);
}

@fragment
fn fs_strand_prepass(in: StrandOut) -> PrepassOutput {
    if (!strand_keep(in)) {
        discard;
    }
    let v = normalize(-in.rel);
    let t = normalize(in.tangent);
    let nc = normalize(v - t * dot(v, t) + vec3<f32>(0.0, 1e-5, 0.0));
    return prepass_output(nc, 0.6, in.clip_now, in.clip_prev);
}
