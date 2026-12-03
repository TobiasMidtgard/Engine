// The lattice Boltzmann step on the GPU: the same D3Q19 pull scheme, TRT collision with a
// Smagorinsky eddy viscosity, bounce-back walls, moving floor, far field and sponge as the CPU
// step in lbm.rs, one thread per cell. Populations are stored direction-major
// (f[q * n + cell]) so neighbouring threads read neighbouring words.

struct Params {
    nx: u32,
    ny: u32,
    nz: u32,
    n: u32,
    links: u32,
    average: u32,
    row: u32,
    _pad: u32,
    // xyz: free stream (lattice units), w: tau0.
    u_inf: vec4<f32>,
    // x, y: the floor's velocity along x and z; z: Smagorinsky constant squared; w: TRT lambda.
    misc: vec4<f32>,
    // xyz: the point moments are about (cells).
    about: vec4<f32>,
};

@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var<storage, read> src: array<f32>;
@group(0) @binding(2) var<storage, read_write> dst: array<f32>;
@group(0) @binding(3) var<storage, read> cells: array<u32>;
@group(0) @binding(4) var<storage, read> far_src: array<u32>;
@group(0) @binding(5) var<storage, read> sponge: array<f32>;

var<private> CX: array<i32, 19> = array<i32, 19>(0, 1, -1, 0, 0, 0, 0, 1, -1, 1, -1, 0, 0, 1, -1, 1, -1, 0, 0);
var<private> CY: array<i32, 19> = array<i32, 19>(0, 0, 0, 1, -1, 0, 0, 1, -1, 0, 0, 1, -1, -1, 1, 0, 0, 1, -1);
var<private> CZ: array<i32, 19> = array<i32, 19>(0, 0, 0, 0, 0, 1, -1, 0, 0, 1, -1, 1, -1, 0, 0, -1, 1, -1, 1);
var<private> W: array<f32, 19> = array<f32, 19>(
    0.33333334,
    0.055555556, 0.055555556, 0.055555556, 0.055555556, 0.055555556, 0.055555556,
    0.027777778, 0.027777778, 0.027777778, 0.027777778, 0.027777778, 0.027777778,
    0.027777778, 0.027777778, 0.027777778, 0.027777778, 0.027777778, 0.027777778,
);

const FLUID: u32 = 0u;
const SOLID: u32 = 1u;
const FAR: u32 = 2u;
const FLOOR: u32 = 3u;

fn opp(q: u32) -> u32 {
    if q == 0u {
        return 0u;
    }
    if (q & 1u) == 1u {
        return q + 1u;
    }
    return q - 1u;
}

fn cvec(q: u32) -> vec3<f32> {
    return vec3<f32>(f32(CX[q]), f32(CY[q]), f32(CZ[q]));
}

fn feq(q: u32, rho: f32, u: vec3<f32>) -> f32 {
    let cu = 3.0 * dot(cvec(q), u);
    return W[q] * rho * (1.0 + cu + 0.5 * cu * cu - 1.5 * dot(u, u));
}

@compute @workgroup_size(64)
fn cs_step(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x + gid.y * P.row;
    let n = P.n;
    if i >= n {
        return;
    }
    let kind = cells[i];
    if kind == FAR {
        let j = far_src[i];
        if j == 0xffffffffu {
            for (var q = 0u; q < 19u; q++) {
                dst[q * n + i] = feq(q, 1.0, P.u_inf.xyz);
            }
        } else {
            for (var q = 0u; q < 19u; q++) {
                dst[q * n + i] = src[q * n + j];
            }
        }
        return;
    }
    if kind != FLUID {
        for (var q = 0u; q < 19u; q++) {
            dst[q * n + i] = src[q * n + i];
        }
        return;
    }
    let nx = i32(P.nx);
    let nxy = i32(P.nx * P.ny);
    var fin: array<f32, 19>;
    var rho = 0.0;
    var m = vec3<f32>(0.0);
    for (var q = 0u; q < 19u; q++) {
        let j = u32(i32(i) - CX[q] - CY[q] * nx - CZ[q] * nxy);
        let k = cells[j];
        var v: f32;
        if k == SOLID {
            v = src[opp(q) * n + i];
        } else if k == FLOOR {
            let cu = f32(CX[q]) * P.misc.x + f32(CZ[q]) * P.misc.y;
            v = src[opp(q) * n + i] + 6.0 * W[q] * cu;
        } else {
            v = src[q * n + j];
        }
        fin[q] = v;
        rho += v;
        m += cvec(q) * v;
    }
    rho = max(rho, 0.05);
    let u = m / rho;
    // Non-equilibrium stress for the eddy viscosity.
    var pxx = 0.0;
    var pyy = 0.0;
    var pzz = 0.0;
    var pxy = 0.0;
    var pxz = 0.0;
    var pyz = 0.0;
    for (var q = 1u; q < 19u; q++) {
        let d = fin[q] - feq(q, rho, u);
        let c = cvec(q);
        pxx += c.x * c.x * d;
        pyy += c.y * c.y * d;
        pzz += c.z * c.z * d;
        pxy += c.x * c.y * d;
        pxz += c.x * c.z * d;
        pyz += c.y * c.z * d;
    }
    let qq = sqrt(pxx * pxx + pyy * pyy + pzz * pzz + 2.0 * (pxy * pxy + pxz * pxz + pyz * pyz));
    let tau0 = P.u_inf.w;
    let tau = 0.5 * (tau0 + sqrt(tau0 * tau0 + 18.0 * 1.4142135 * P.misc.z * qq / rho));
    let w_plus = 1.0 / tau;
    let w_minus = 1.0 / (P.misc.w / (tau - 0.5) + 0.5);
    let s = sponge[i];
    for (var q = 0u; q < 19u; q++) {
        let o = opp(q);
        let eq = feq(q, rho, u);
        let eo = feq(o, rho, u);
        let fp = 0.5 * (fin[q] + fin[o]);
        let fm = 0.5 * (fin[q] - fin[o]);
        let ep = 0.5 * (eq + eo);
        let em = 0.5 * (eq - eo);
        let post = fin[q] - w_plus * (fp - ep) - w_minus * (fm - em);
        dst[q * n + i] = post + s * (feq(q, 1.0, P.u_inf.xyz) - post);
    }
}

// The load: momentum exchange over the surface links, one workgroup summing them all, so the
// running mean needs no float atomics. acc[0..6] is the running sum of force and moment,
// acc[8..14] the last step's.
@group(0) @binding(6) var<storage, read> links: array<u32>;
@group(0) @binding(7) var<storage, read_write> acc: array<f32>;

var<workgroup> part: array<array<f32, 6>, 256>;

@compute @workgroup_size(256)
fn cs_force(@builtin(local_invocation_index) t: u32) {
    let n = P.n;
    var f = vec3<f32>(0.0);
    var mo = vec3<f32>(0.0);
    for (var l = t; l < P.links; l += 256u) {
        let packed = links[l];
        let i = packed >> 5u;
        let q = packed & 31u;
        let c = cvec(q);
        // `src` holds the step just taken (bound that way for this pass).
        let df = c * (2.0 * src[q * n + i]);
        f += df;
        let x = f32(i % P.nx);
        let y = f32((i / P.nx) % P.ny);
        let z = f32(i / (P.nx * P.ny));
        let at = vec3<f32>(x, y, z) + c * 0.5;
        mo += cross(at - P.about.xyz, df);
    }
    part[t] = array<f32, 6>(f.x, f.y, f.z, mo.x, mo.y, mo.z);
    workgroupBarrier();
    for (var s = 128u; s > 0u; s >>= 1u) {
        if t < s {
            for (var k = 0u; k < 6u; k++) {
                part[t][k] += part[t + s][k];
            }
        }
        workgroupBarrier();
    }
    if t == 0u {
        for (var k = 0u; k < 6u; k++) {
            acc[8u + k] = part[0][k];
            if P.average == 1u {
                acc[k] += part[0][k];
            }
        }
    }
}
