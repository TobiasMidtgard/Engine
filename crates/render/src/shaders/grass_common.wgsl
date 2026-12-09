// Grass blades: what the cull pass (grass_cull.wgsl) and the passes that draw its records
// (grass.wgsl for the scene and the depth prepass, grass_shadow.wgsl for the sun's cascades)
// share. Requires lib_types.
//
// The cull pass grows every blade once a frame from its tile's grid coordinates and its index
// (so the same blade grows in the same spot every frame and nothing per blade is kept between
// frames) and writes what a vertex needs of it in one `GrassRecord`; `grass_vertex` places a
// blade's vertices along its curve. A blade is a cubic Bezier from the root (on the field's
// height map) rising straight, arching over toward its tip and drooping under its own weight;
// a ripple runs up it in the wind. It is shaded as if rounded across its width, and widened in
// view when seen edge-on so a field stays full instead of breaking into slivers.
//
// A field can grow leaves instead of blades (`lush.w`, the leaf amount): each instance is then
// a leaf on a stalk (`tip.w` of its length), narrow at the stalk and ovate past it, folded a
// little along its midrib; a tight clump of them is a rosette (wood sorrel, clover, wild
// strawberry). Leaves can also lie on the ground (`lod.z`, how flat): fallen leaves, curling up
// a little at the tips.

struct GrassField {
    origin: vec4<f32>,  // camera-relative position of the field's -x -z corner (xyz), w: share of dead blades
    axis_x: vec4<f32>,  // field x axis (unit, world), w: size along x (m)
    axis_y: vec4<f32>,  // field up, w: size along z (m)
    axis_z: vec4<f32>,  // field z axis, w: seed head length (fraction of the stem, 0 round heads; below 0: round heads' stems, -share of the plant's height)
    grid: vec4<u32>,    // map points along x and z, unused, seed
    shape: vec4<f32>,   // blade height (m), height variation, root width (m), bend
    lush: vec4<f32>,    // fresh albedo (linear), w: leaf amount (0 blades .. 1 leaves)
    dry: vec4<f32>,     // dry albedo (linear), wind response
    lod: vec4<f32>,     // full-density distance (m), draw distance (m), lying flat (0..1), shadow distance (m)
    clump: vec4<f32>,   // clump size (m, 0 = none), pull to center, fan out, height spread
    look: vec4<f32>,    // clump color spread, droop, gloss, snow depth by the camera (m)
    tip: vec4<f32>,     // tip tint (rgb, x the blade's color), w: a leaf's stalk (fraction of its length)
    wear: vec4<f32>,    // worn-ground map: first point (field-local m, xz), points per m, 1 = present
    gust: vec4<f32>,    // steady wind (m/s, xyz), w: the wind's run (m) less speed x time
    bloom: vec4<f32>,   // flower heads' albedo (linear), w: share of blades flowering (fraction) + a raceme's flowers (whole)
    kind: vec4<f32>,    // flower head width (m; a flowering stem's record width is its head's), this kind's blades as a share of the field's most, pinnae pairs (or -(leaflets + stalk) for a compound leaf, or 100 + alternate leaves for a shrub's twig), leaf rise (0..1)
};
// A field growing several kinds of grass has one entry for each, one after the other: the
// same placement, distances and wind, each kind's look (`grid.z` of the first: how many). A
// blade's record names its kind's entry.


@group(1) @binding(1) var<storage, read> grass_fields: array<GrassField>;

struct Blade {
    rel: vec3<f32>,     // camera-relative position of this vertex
    normal: vec3<f32>,  // front-side normal (world, unit)
    along: f32,         // 0 at the root, 1 at the tip
    across: f32,        // -1 .. 1 from edge to edge
    albedo: vec3<f32>,
    gloss: f32,         // 0 matte .. 1 glossy along the blade's middle
    shade: f32,         // how much light reaches this point under the meadow (0..1)
    glow: f32,          // how much sun shines through here from behind (0..1)
    visible: bool,
};


// What a vertex needs of its blade (a `BladeSeed` with the tip directions worked out). The
// compute pass (grass_cull.wgsl) packs it into a `GrassRecord` once per blade a frame.
struct BladeShape {
    field: u32,
    segments: u32,
    root: vec3<f32>,
    face2: vec2<f32>,
    height: f32,
    width: f32,
    tip: vec3<f32>,      // tip direction now
    tip_prev: vec3<f32>, // and at the previous frame (motion vectors)
    ripple: f32,
    rise: f32,
    snowed: f32,
    albedo: vec3<f32>,
    clump: vec2<f32>,
    flower: f32,         // 1: a flowering stem with a head at its top
    vary: f32,           // a blade's own number (0..1; below 0: not a plain blade)
    tuft: f32,           // 1: a tuft of the thatch, a fan of short blades cut out of one card
};

// One blade packed in 64 bytes: the root in full (camera-relative, so precise near the
// camera), the rest in halves.
struct GrassRecord {
    root: vec4<u32>,  // root xyz (f32 bits), field
    tips: vec4<u32>,  // tip xy, tip z + prev x, prev yz, facing
    look: vec4<u32>,  // height + width, albedo rg, albedo b + snowed, clump (unorm)
    more: vec4<u32>,  // ripple + rise (unorm), segments, flowering (1), the blade's own number + 1 (unorm; 0: none)
};

fn grass_pack(s: BladeShape) -> GrassRecord {
    var r: GrassRecord;
    r.root = vec4<u32>(bitcast<vec3<u32>>(s.root), s.field);
    r.tips = vec4<u32>(
        pack2x16float(s.tip.xy),
        pack2x16float(vec2<f32>(s.tip.z, s.tip_prev.x)),
        pack2x16float(s.tip_prev.yz),
        pack2x16float(s.face2),
    );
    r.look = vec4<u32>(
        pack2x16float(vec2<f32>(s.height, s.width)),
        pack2x16float(s.albedo.rg),
        pack2x16float(vec2<f32>(s.albedo.b, s.snowed)),
        pack2x16unorm(s.clump),
    );
    let vary = select(0u, 1u + u32(saturate(s.vary) * 65534.0), s.vary >= 0.0);
    let what = u32(s.flower > 0.5) | (u32(s.tuft > 0.5) << 1u);
    r.more = vec4<u32>(pack2x16unorm(vec2<f32>(s.ripple, s.rise)), s.segments, what, vary);
    return r;
}

fn grass_unpack(r: GrassRecord) -> BladeShape {
    var s: BladeShape;
    s.root = bitcast<vec3<f32>>(r.root.xyz);
    s.field = r.root.w;
    let t0 = unpack2x16float(r.tips.x);
    let t1 = unpack2x16float(r.tips.y);
    let t2 = unpack2x16float(r.tips.z);
    s.tip = vec3<f32>(t0, t1.x);
    s.tip_prev = vec3<f32>(t1.y, t2);
    s.face2 = unpack2x16float(r.tips.w);
    let hw = unpack2x16float(r.look.x);
    s.height = hw.x;
    s.width = hw.y;
    let rg = unpack2x16float(r.look.y);
    let bs = unpack2x16float(r.look.z);
    s.albedo = vec3<f32>(rg, bs.x);
    s.snowed = bs.y;
    s.clump = unpack2x16unorm(r.look.w);
    let rr = unpack2x16unorm(r.more.x);
    s.ripple = rr.x;
    s.rise = rr.y;
    s.segments = r.more.y;
    s.flower = f32(r.more.z & 1u);
    s.tuft = f32((r.more.z >> 1u) & 1u);
    s.vary = select(-1.0, f32(r.more.w - 1u) / 65534.0, r.more.w > 0u);
    return s;
}


// Out to here a raceme's flowers are cut apart (`grass_raceme`); further out a flower is a pixel
// or less and the head is drawn whole, its buds, flowers and pods still coloured in bands.
const RACEME_CUT_M: f32 = 28.0;

// A flowering stem's raceme code (`GrassStyle::florets`, read by `grass_raceme`): 300 + its
// flowers + the head's length (a fraction of the stem), or 0 if it is drawn whole: too far
// off, too few rows to shape it, or not a raceme.
fn grass_raceme_code(f: GrassField, s: BladeShape) -> f32 {
    let florets = floor(f.bloom.w);
    let near = s.flower > 0.5 && florets > 0.5 && f.axis_z.w > 0.0 && s.segments >= 4u
        && length(s.root) < RACEME_CUT_M;
    return select(0.0, 300.0 + florets + min(f.axis_z.w, 0.5), near);
}

// A raceme's colour at `h` up its head (0..1), as a share of its open flowers' colour: thin
// seed pods, dark red, at the bottom; the open flowers; nodding buds, deeper purple, at the top.
fn grass_raceme_tone(h: f32) -> vec3<f32> {
    let pods = vec3<f32>(0.45, 0.3, 0.28);
    let buds = vec3<f32>(0.62, 0.4, 0.55);
    return mix(mix(pods, vec3<f32>(1.0), smoothstep(0.14, 0.26, h)), buds, smoothstep(0.74, 0.86, h));
}

// Vertex `vertex` of a blade at time `t`, its tip along `tip_dir` at that time. Two vertices a
// row, then the tip.
fn grass_vertex(s: BladeShape, vertex: u32, t: f32, tip_dir: vec3<f32>) -> Blade {
    var out: Blade;
    let f = grass_fields[s.field];
    let up = f.axis_y.xyz;
    let facing = f.axis_x.xyz * s.face2.x + f.axis_z.xyz * s.face2.y;
    let side0 = cross(up, facing);
    let root = s.root;
    let height = s.height;
    let d = length(root);
    // A herb's flowering stem rises straight to its head, not spread like its leaves.
    let leaf = select(f.lush.w, 0.0, s.flower > 0.5);
    // (The thatch lies pressed down, most of it: its tufts carry the upper half of the numbers.)
    let thatch = select(0.0, 1.0, s.tuft > 0.5 && s.vary >= 0.5);
    let lying = max(f.lod.z, thatch * (0.55 + 0.4 * fract(s.vary * 29.0)));
    // Cubic Bezier: rising straight from the root, arching over toward the tip, which droops
    // under its weight the further the blade leans.
    let over = tip_dir - up * dot(tip_dir, up);
    let leaning = length(over);
    // A plain blade's own number: no two bend alike. Some start to lean from the foot, some
    // stand to half their height and fold over there; some tips hang, some hold out straight.
    let own = max(s.vary, 0.0);
    let plain = select(0.0, 1.0, s.vary >= 0.0 && s.tuft < 0.5);
    let own2 = fract(own * 13.7);
    var p0 = root;
    var p1 = root + up * (height * 0.38) + over * (height * 0.22 * own2 * plain);
    var p2 = root + up * (height * mix(0.74, 0.6 + 0.24 * own, plain)) + over * (height * 0.5);
    // (A seed head nods a little, not over: its stem is stiffer than a blade.)
    let droop = f.look.y * select(1.0, 0.35, s.flower > 0.5 && f.axis_z.w > 0.0)
        * mix(1.0, 0.4 + 2.0 * own2 * own2, plain) * mix(1.0, 0.4 + 0.8 * own2, s.tuft);
    var p3 = root + tip_dir * (height * (1.0 - 0.12 * leaning)) - up * (height * droop * leaning * 0.8);
    if (leaf > 0.0 && lying < 1.0) {
        // A leaf on a stalk: the stalk rises, the blade spreads out flat from its top (leaning
        // with the wind and away from benders) and droops a little at the tip.
        let spread = normalize(facing + over * 0.8);
        let upright = f.kind.w;
        let rise = height * mix(0.25 + 0.25 * s.rise, 0.5 + 0.25 * s.rise, upright);
        let reach = height * (0.75 - 0.2 * upright);
        p1 = mix(p1, root + up * rise, leaf);
        p2 = mix(p2, root + up * (rise * 1.15) + spread * (reach * 0.45), leaf);
        p3 = mix(p3, root + up * (rise * (1.0 - 0.6 * f.look.y)) + spread * reach, leaf);
    }
    if (lying > 0.0) {
        // Lying on the ground along its own direction, just above it, some curling up at the
        // tip and a few cupped up along their length.
        let base = root + up * 0.004;
        // Stiff things (twigs: `bend` near 1) lie straight; leaves curl up.
        let curl = height * (0.04 + 0.3 * s.rise * s.rise) * (1.0 - min(f.shape.w, 1.0));
        p0 = mix(p0, base, lying);
        p1 = mix(p1, base + facing * (height * 0.33) + up * (curl * 0.35), lying);
        p2 = mix(p2, base + facing * (height * 0.66) + up * (curl * 0.6), lying);
        p3 = mix(p3, base + facing * (height * 0.97) + up * curl, lying);
    }

    // Vertex: two per row, then the tip; rows closer together toward the tip, where it bends.
    let segments = max(s.segments, 1u);
    var sgn = f32(vertex & 1u) * 2.0 - 1.0;
    let flower = s.flower > 0.5;
    let row = f32(vertex / 2u);
    var u = row / f32(segments);
    // A flowering stem's rows run evenly up its stalk to just under the head, the last one
    // across the head (its widest part), so the head stays a short round dot, not a spike.
    let last = f32(segments - 1u);
    let flower_u = select(0.9 * row / max(last - 1.0, 1.0), 0.95, row >= last && segments > 1u);
    u = select(1.0 - pow(1.0 - u, 1.35), flower_u, flower);
    // A grass's seed head (`bloom_length`): a spike or plume the top part of the stem long.
    // The root row, one up the stem (given three rows or more, so the stem bends smoothly
    // into its head), then every other row inside the head, so even two segments show it.
    let head_length = f.axis_z.w;
    let spike = flower && head_length > 0.0;
    if (spike) {
        let first = select(1.0, 2.0, last >= 2.0);
        let a = (row - first + 1.0) / (last - first + 2.0);
        u = 1.0 - head_length * (1.0 - a);
        u = select(u, 0.6 * (1.0 - head_length), row > 0.5 && row < first - 0.5);
        u = select(u, 0.0, row < 0.5);
    }
    // A raceme cut apart (`grass_raceme`): the stem straight up to just under the head, then
    // the head's rows from its base, the tip above its last one, so the pods at its foot get
    // their full width.
    let raceme = grass_raceme_code(f, s) > 0.0;
    if (raceme) {
        u = select(1.0 - head_length - 0.02, 0.0, row < 0.5);
        u = select(u, 1.0 - head_length * (1.0 - (row - 2.0) / (last - 1.0)), row > 1.5);
    }
    if (vertex >= 2u * segments) {
        u = 1.0;
        sgn = 0.0;
    }
    let q = 1.0 - u;
    var pos = q * q * q * p0 + 3.0 * q * q * u * p1 + 3.0 * q * u * u * p2 + u * u * u * p3;
    let tangent = normalize(3.0 * q * q * (p1 - p0) + 6.0 * q * u * (p2 - p1) + 3.0 * u * u * (p3 - p2) + up * 1e-4);
    // A ripple runs up the blade, strongest at the tip (barely at all in still air).
    let wind = f.gust.xyz;
    let speed = length(wind);
    let run = f.gust.w + speed * t;
    let wind_dir = select(facing, wind / max(speed, 1e-3), speed > 0.01);
    let ripple = sin(t * 2.6 + run * 0.2 + s.ripple * TAU - u * 2.2) * u * u;
    pos += wind_dir * (ripple * height * (0.003 + 0.06 * min(speed / 8.0, 1.5)) * f.dry.w);
    // A leaf: a thin stalk, then an ovate blade, widest a little before its middle.
    let stalk = f.tip.w;
    let x = saturate((u - stalk) / max(1.0 - stalk, 0.05));
    // A compound leaf's blade is drawn whole, its leaflets cut out of it (`grass_cut`).
    let whole = select(max(pow(sin(PI * pow(x, 0.8)), 0.7), 0.1), 1.0, f.kind.z < 0.0);
    let leaf_shape = select(select(0.1, 0.04, f.kind.z < 0.0), whole, u > stalk);
    // A blade tapers to its tip; a stick lying on the ground (no leaf) only a little.
    var taper = mix(pow(q, 0.6), 1.0 - 0.55 * u, lying * (1.0 - leaf));
    // A shrub's twig keeps its leaves full size most of the way up, the youngest at the tip
    // smaller (`grass_twig_cut`).
    taper = select(taper, 1.0 - 0.5 * u * u, f.kind.z > 99.5);
    var half_width = 0.5 * s.width * mix(taper, leaf_shape, leaf);
    // A tuft of the thatch: a fan, narrow at its foot and spreading (its blades are cut out
    // of it, `grass_tuft`).
    half_width = select(half_width, 0.5 * s.width * mix(0.22, 1.0, sqrt(u)), s.tuft > 0.5);
    // A flowering stem: thin, then its head (a disc seen edge-on is still a few petals wide).
    var head = smoothstep(0.91, 0.94, u);
    if (spike) {
        // Spindle-shaped, widest a third of the way up, tapering to the tip.
        let a = saturate((u - (1.0 - head_length)) / head_length);
        head = smoothstep(0.0, 0.12, a);
        half_width = 0.5 * s.width * max(pow(sin(PI * pow(a, 0.75)), 0.7), 0.06);
        if (raceme) {
            // Full width from its foot (the pods spread there), narrowing over the buds.
            head = select(0.0, 1.0, u >= 1.0 - head_length - 1e-4);
            let full = mix(0.85, 1.0, smoothstep(0.0, 0.3, a)) * (1.0 - 0.65 * smoothstep(0.55, 1.0, a));
            half_width = 0.5 * s.width * select(0.12, full, head > 0.5);
        }
    } else if (flower) {
        half_width = mix(0.05 * s.width, 0.5 * s.width, head);
    }
    // Seen edge-on a blade is widened across the view, so the field keeps its cover (from a
    // few meters out: close up it would read as a broad ribbon). Leaves aren't: they lie open.
    let v = normalize(-pos);
    // A blade twists along its length, a quarter turn or so one way or the other by its tip,
    // so its face catches the light in a stretch and loses it again.
    let twist = (own - 0.5) * 3.4 * u * plain * (1.0 - lying);
    let side = side0 * cos(twist) + cross(tangent, side0) * sin(twist);
    let face_n = normalize(cross(side, tangent));
    let edge = 1.0 - abs(dot(face_n, v));
    var across_view = cross(tangent, v);
    across_view = select(side, normalize(across_view), dot(across_view, across_view) > 1e-8);
    across_view *= sign(dot(across_view, side) + 1e-6);
    let widen = 1.2 * smoothstep(1.5, 6.0, d) * (1.0 - leaf) * (1.0 - s.tuft);
    out.rel = pos + side * (sgn * half_width) + across_view * (sgn * half_width * edge * edge * widen);
    // Rounded across the blade (a leaf only folds a little along its midrib); far away, shaded
    // like its clump (one rounded mound), on the leaf's own side.
    var n = normalize(face_n + side * (sgn * mix(0.45, 0.2, leaf)));
    var clump_n = normalize(up + (f.axis_x.xyz * (s.clump.x - 0.5) + f.axis_z.xyz * (s.clump.y - 0.5)) * 0.5);
    clump_n = select(clump_n, -clump_n, leaf > 0.5 && dot(n, clump_n) < 0.0);
    n = normalize(mix(n, clump_n, smoothstep(0.15, 1.0, d / f.lod.y) * 0.7));
    out.normal = n;
    out.along = u;
    out.across = sgn;
    // Lower parts of a meadow sit in the shade of the blades around them; a rosette's leaves
    // less so, and fallen leaves only a little. Sun shines through toward the tips, but not
    // through a leaf lying on the ground.
    // (Short turf stands in little shade of its own: the sun reaches its foot.)
    let foot = mix(0.7, 0.3, smoothstep(0.08, 0.3, f.shape.x));
    out.shade = mix(mix(foot, 1.0, sqrt(u)), mix(0.55, 1.0, u), leaf);
    out.shade = mix(out.shade, 0.85 + 0.15 * u, lying);
    out.shade = mix(out.shade, mix(0.5, 1.0, sqrt(u)), s.tuft);
    // (The thatch lies under all of it.)
    out.shade = mix(out.shade, mix(mix(0.3, 0.55, u), mix(0.55, 0.95, u), step(f.shape.x, 0.14)), thatch);
    // Wind sheen, as in a striped lawn: a blade laid away from the eye shows its lit upper
    // face, one laid toward it its shaded underside and the dark gaps at its foot. So where a
    // gust front lays the grass over, the meadow pales (looking downwind) or darkens (upwind)
    // in a band that rolls across it (the honami of a wheat field, which Py et al. 2006
    // tracked by exactly this change of brightness), and the turned-up faces catch the sky's
    // sheen far across the field.
    let to_blade = root - up * dot(root, up);
    let away = dot(over, to_blade / max(length(to_blade), 1e-3));
    let blade_kind = (1.0 - lying) * (1.0 - leaf);
    let laid = smoothstep(0.15, 0.8, away) * blade_kind;
    let toward = smoothstep(0.15, 0.8, -away) * blade_kind;
    out.shade = mix(out.shade, 0.85 + 0.15 * u, laid * 0.85) * (1.0 - 0.3 * toward);
    out.glow = u * u * (1.0 - lying);

    // Color: tips tinted, snow caught on the blades (most on their arched upper parts).
    var albedo = mix(s.albedo, s.albedo * f.tip.rgb, u * u);
    if (flower) {
        // A raceme drawn whole is coloured in bands (cut apart, `grass_surface` colours each
        // flower, pod and bud).
        var bloom = f.bloom.rgb;
        if (spike && f.bloom.w >= 1.0 && !raceme) {
            bloom *= grass_raceme_tone(saturate((u - (1.0 - head_length)) / head_length));
        }
        albedo = mix(albedo, bloom, head);
    }
    albedo = mix(albedo, vec3<f32>(0.82, 0.85, 0.88), s.snowed * (0.25 + 0.45 * u));
    // Darker low down, as the shade (`out.shade`) is darker there.
    let low = mix(mix(mix(0.7, 1.0, u), mix(0.8, 1.0, u), leaf), 0.95 + 0.05 * u, lying);
    out.albedo = albedo * mix(low, 0.95 + 0.1 * u, laid * 0.85) * (1.0 - 0.2 * toward);
    // Glossy up close; far off the sheen would only sparkle.
    out.gloss = f.look.z * (1.0 - smoothstep(8.0, 35.0, d) * (1.0 - 0.7 * laid));
    out.visible = true;
    return out;
}

