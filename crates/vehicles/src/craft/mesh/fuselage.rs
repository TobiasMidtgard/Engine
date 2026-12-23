//! A shaped fuselage's skin ([`Loft`]): painted panels, glazed panels with frames round
//! them, open panels with a coaming and the inside of the skin showing through, end caps,
//! and seats and an instrument panel under the glass when it carries a crew.

use engine_core::math::{Vec2, Vec3};
use engine_render::{Mesh, Vertex};

use super::materials::Mat;
use super::parts::{Drawn, Paint, add};
use super::shapes::{orient, pipe, rbox, rbox_rot};
use crate::craft::Params;
use crate::craft::loft::{Loft, POINTS, Sampled, Skin};
use crate::models::aircraft::toolkit;

/// Rows per station gap and samples per point gap of the drawn skin.
const PER_LEN: usize = 10;
const PER_AROUND: usize = 6;

/// Grid normals from central differences, pointing away from each row's centre line.
fn normals(g: &Sampled) -> Vec<Vec<Vec3>> {
    let n = g.rows.len();
    let m = g.ring_len();
    let centre = |i: usize| {
        let row = &g.rows[i];
        let top = row[0];
        let bottom = row[(POINTS - 1) * g.per_around];
        (top + bottom) * 0.5
    };
    (0..n)
        .map(|i| {
            let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
            (0..m)
                .map(|r| {
                    let du = g.rows[i][(r + 1) % m] - g.rows[i][(r + m - 1) % m];
                    let dv = g.rows[b][r] - g.rows[a][r];
                    let c = centre(i);
                    let out = g.rows[i][r] - c;
                    let mut nrm = du.cross(dv);
                    if nrm.length_squared() < 1e-12 || du.length_squared() < 1e-10 {
                        // A pinched end: the normal runs out along the axis.
                        let along = if i == 0 {
                            centre(0) - centre(1.min(n - 1))
                        } else {
                            centre(i) - centre(i - 1)
                        };
                        nrm = along;
                    } else if nrm.dot(out) < 0.0 {
                        nrm = -nrm;
                    }
                    nrm.normalize_or(Vec3::Y)
                })
                .collect()
        })
        .collect()
}

/// The skin's quads of one kind as a mesh (`inset` moves it inward along the normals and
/// turns it to face in: the inside of the skin).
fn skin_mesh(
    g: &Sampled,
    nrm: &[Vec<Vec3>],
    loft: &Loft,
    want: impl Fn(Skin) -> bool,
    inset: f32,
) -> Mesh {
    let m = g.ring_len();
    let mut mesh = Mesh::default();
    // Arc length round each row for U.
    let arc: Vec<Vec<f32>> = g
        .rows
        .iter()
        .map(|row| {
            let mut a = vec![0.0f32; m + 1];
            for r in 0..m {
                a[r + 1] = a[r] + row[r].distance(row[(r + 1) % m]);
            }
            a
        })
        .collect();
    let vert = |i: usize, r: usize, wrap: bool| {
        let rr = r % m;
        let n = nrm[i][rr];
        let p = g.rows[i][rr] - n * inset;
        let n = if inset > 0.0 { -n } else { n };
        let u = if wrap { arc[i][m] } else { arc[i][rr] };
        Vertex::new(p, n, Vec2::new(u, g.rows[i][rr].y))
    };
    for i in 0..g.rows.len().saturating_sub(1) {
        for r in 0..m {
            if !want(loft.skin(g.segment[i], g.edge(r))) {
                continue;
            }
            let wrap = r + 1 == m;
            let base = mesh.vertices.len() as u32;
            mesh.vertices.push(vert(i, r, false));
            mesh.vertices.push(vert(i, r + 1, wrap));
            mesh.vertices.push(vert(i + 1, r + 1, wrap));
            mesh.vertices.push(vert(i + 1, r, false));
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    weld(&mut mesh);
    let centre_of = |p: Vec3| {
        let (s, t) = loft.locate(p.y);
        let (_, half) = loft.section_at(s, t);
        Vec3::new(0.0, p.y, (half[0].y + half[POINTS - 1].y) * 0.5)
    };
    if inset > 0.0 {
        orient(&mut mesh, |p| centre_of(p) - p);
    } else {
        orient(&mut mesh, |p| p - centre_of(p));
    }
    mesh
}

/// Merge vertices that sit together with the same normal (the quads were built apart).
fn weld(mesh: &mut Mesh) {
    use std::collections::HashMap;
    let mut map: HashMap<[u32; 6], u32> = HashMap::new();
    let mut out: Vec<Vertex> = Vec::with_capacity(mesh.vertices.len() / 3);
    let mut remap = vec![0u32; mesh.vertices.len()];
    for (i, v) in mesh.vertices.iter().enumerate() {
        let q = |f: f32| (f * 4096.0).round() as i32 as u32;
        let key = [
            q(v.position[0]),
            q(v.position[1]),
            q(v.position[2]),
            q(v.uv[0]),
            (v.normal[0] * 64.0).round() as i32 as u32,
            (v.normal[2] * 64.0).round() as i32 as u32,
        ];
        let id = *map.entry(key).or_insert_with(|| {
            out.push(*v);
            out.len() as u32 - 1
        });
        remap[i] = id;
    }
    for ix in &mut mesh.indices {
        *ix = remap[*ix as usize];
    }
    mesh.vertices = out;
}

/// A flat cap over an end section when it is not pinched to a point.
fn cap(g: &Sampled, row: usize, outward: Vec3) -> Mesh {
    let ring = &g.rows[row];
    let c = ring.iter().copied().sum::<Vec3>() / ring.len().max(1) as f32;
    let span = ring.iter().map(|p| p.distance(c)).fold(0.0, f32::max);
    if span < 0.03 {
        return Mesh::default();
    }
    let mut mesh = Mesh::default();
    mesh.vertices
        .push(Vertex::new(c, outward, Vec2::new(c.x, c.z)));
    for p in ring {
        mesh.vertices
            .push(Vertex::new(*p, outward, Vec2::new(p.x, p.z)));
    }
    let m = ring.len() as u32;
    for r in 0..m {
        mesh.indices.extend_from_slice(&[0, 1 + r, 1 + (r + 1) % m]);
    }
    orient(&mut mesh, |_| outward);
    mesh
}

/// The border lines of a panel (both sides): the rows at its two stations and the lines at
/// its two point boundaries, as polylines on the skin pushed out by `lift`.
fn panel_borders(
    g: &Sampled,
    nrm: &[Vec<Vec3>],
    seg: usize,
    edge: usize,
    lift: f32,
) -> Vec<Vec<Vec3>> {
    let m = g.ring_len();
    let pa = g.per_around;
    let half = (POINTS - 1) * pa;
    let rows: Vec<usize> = (0..g.rows.len()).filter(|&i| g.segment[i] == seg).collect();
    let (Some(&i0), Some(&i1)) = (rows.first(), rows.last()) else {
        return Vec::new();
    };
    let i1 = (i1 + 1).min(g.rows.len() - 1);
    let at = |i: usize, r: usize| g.rows[i][r % m] + nrm[i][r % m] * lift;
    let mut out = Vec::new();
    for side in [false, true] {
        // Ring indices of the panel's two point boundaries on this side.
        let (r0, r1) = if side {
            (2 * half - (edge + 1) * pa, 2 * half - edge * pa)
        } else {
            (edge * pa, (edge + 1) * pa)
        };
        for i in [i0, i1] {
            out.push((r0..=r1).map(|r| at(i, r)).collect());
        }
        for r in [r0, r1] {
            out.push((i0..=i1).map(|i| at(i, r)).collect());
        }
    }
    out
}

/// Draw a shaped fuselage.
pub fn draw(d: &mut Drawn, p: &Params, paint: Paint) {
    let loft = p.loft();
    let g = loft.sample(PER_LEN, PER_AROUND);
    if g.rows.len() < 2 {
        return;
    }
    let nrm = normals(&g);
    let skin = match p.choice("material") {
        1 => Mat::Carbon,
        2 => Mat::Stainless,
        3 => Mat::Satin(paint.own),
        _ => Mat::Panels(paint.own),
    };
    let fighter = p.choice("intakes") == 1;
    let paint_skin = skin_mesh(&g, &nrm, &loft, |s| s == Skin::Paint, 0.0);
    if fighter {
        // A fighter's nose is a radome in a darker, flatter grey than the paint.
        let (lo, hi) = loft.bounds();
        let cut = hi.y - ((hi.y - lo.y) * 0.13).min(2.4);
        let (body, nose) = split_at_y(&paint_skin, cut);
        add(d, skin, body);
        add(d, Mat::Satin(0x5a6168), nose);
    } else {
        add(d, skin, paint_skin);
    }
    if loft.has(Skin::Glass) {
        add(
            d,
            Mat::Glass,
            skin_mesh(&g, &nrm, &loft, |s| s == Skin::Glass, 0.0),
        );
    }
    // Where the skin is open, its inside shows.
    if loft.has(Skin::Open) {
        add(
            d,
            Mat::Satin(0x3a3d42),
            skin_mesh(&g, &nrm, &loft, |s| s != Skin::Open, 0.012),
        );
    }
    // End caps where a section is cut off rather than closed to a point.
    let last = g.rows.len() - 1;
    add(d, skin, cap(&g, 0, Vec3::NEG_Y));
    add(d, skin, cap(&g, last, Vec3::Y));
    // Frames round the glazing, a coaming round openings.
    let size = loft.bounds();
    let scale = (size.1 - size.0).max_element().max(0.5);
    let frame_r = (0.006 + scale * 0.0012).min(0.03);
    for (s, segs) in [(Skin::Glass, frame_r), (Skin::Open, frame_r * 1.8)] {
        for m in loft.skins.iter().filter(|m| m.skin == s) {
            let mat = if s == Skin::Glass {
                Mat::Satin(paint.trim)
            } else {
                Mat::Trim
            };
            for line in panel_borders(&g, &nrm, m.segment as usize, m.edge as usize, segs * 0.3) {
                add(d, mat, pipe(&line, segs, 6));
            }
        }
    }
    // Cheek air intakes: a duct along each side ahead of the wing, its square lip open on a
    // dark throat, fading into the body behind.
    if fighter {
        intakes(d, &loft, skin);
        fighter_details(d, &loft);
    }
    // A crew under the glass: seats facing the nose (+Y) and an instrument panel.
    if p.choice("cabin") == 1
        && let Some(seat_y) = crew_station(&loft)
    {
        let (s, t) = loft.locate(seat_y);
        let (_, half) = loft.section_at(s, t);
        let top = half[0].y;
        let bottom = half[POINTS - 1].y;
        let h = top - bottom;
        let w = half.iter().map(|q| q.x).fold(0.0, f32::max);
        let floor = bottom + h * 0.22;
        let seats: Vec<f32> = if w > 0.55 {
            vec![-w * 0.42, w * 0.42]
        } else {
            vec![0.0]
        };
        let sw = (w * if seats.len() > 1 { 0.32 } else { 0.55 }).min(0.28);
        for x in seats {
            add(
                d,
                Mat::Satin(0x2a2c30),
                rbox(
                    Vec3::new(x, seat_y, floor + 0.07),
                    Vec3::new(sw, 0.25, 0.06),
                    0.04,
                ),
            );
            add(
                d,
                Mat::Satin(0x2a2c30),
                rbox_rot(
                    Vec3::new(x, seat_y - 0.3, floor + 0.38),
                    Vec3::new(sw, 0.06, 0.32),
                    0.04,
                    engine_core::math::Quat::from_rotation_x(-0.25),
                ),
            );
        }
        // The panel ahead, under the glass's front edge.
        let ahead = seat_y + 0.85;
        let (s2, t2) = loft.locate(ahead);
        let (_, h2) = loft.section_at(s2, t2);
        let w2 = h2.iter().map(|q| q.x).fold(0.0, f32::max) * 0.85;
        let top2 = h2[0].y;
        add(
            d,
            Mat::Trim,
            rbox(
                Vec3::new(0.0, ahead, top2 - 0.16 * h),
                Vec3::new(w2.max(0.1), 0.05, 0.1 * h),
                0.02,
            ),
        );
    }
}

/// Split a mesh by its triangles' centres: those behind `y` and those ahead of it.
fn split_at_y(mesh: &Mesh, y: f32) -> (Mesh, Mesh) {
    let mut out = (Mesh::default(), Mesh::default());
    let mut maps = (
        std::collections::HashMap::new(),
        std::collections::HashMap::new(),
    );
    for t in mesh.indices.as_chunks::<3>().0 {
        let c = t
            .iter()
            .map(|&i| Vec3::from(mesh.vertices[i as usize].position).y)
            .sum::<f32>()
            / 3.0;
        let (m, map) = if c < y {
            (&mut out.0, &mut maps.0)
        } else {
            (&mut out.1, &mut maps.1)
        };
        for &i in t {
            let j = *map.entry(i).or_insert_with(|| {
                m.vertices.push(mesh.vertices[i as usize]);
                (m.vertices.len() - 1) as u32
            });
            m.indices.push(j);
        }
    }
    out
}

/// A fighter's small fittings: a pitot boom off the radome, blade aerials on the spine
/// and belly, pale formation light strips down the flanks and a gun port's dark slot.
fn fighter_details(d: &mut Drawn, loft: &Loft) {
    let (lo, hi) = loft.bounds();
    let len = hi.y - lo.y;
    // The section's top, bottom, widest point and centre height at station `y`.
    let at = |y: f32| {
        let (s, t) = loft.locate(y);
        let (_, half) = loft.section_at(s, t);
        let top = half[0].y;
        let bottom = half[POINTS - 1].y;
        let (w, wz) = half.iter().fold(
            (0.0f32, 0.0f32),
            |a, q| if q.x > a.0 { (q.x, q.y) } else { a },
        );
        (top, bottom, w, wz)
    };
    // The skin's half-width at height `z` of station `y` (the section's points run from the
    // top down its side to the bottom).
    let side_x = |y: f32, z: f32| {
        let (s, t) = loft.locate(y);
        let (_, half) = loft.section_at(s, t);
        half.windows(2)
            .find(|w| (w[0].y - z) * (w[1].y - z) <= 0.0)
            .map_or(0.0, |w| {
                let k =
                    (z - w[0].y) / (w[1].y - w[0].y).abs().max(1e-5) * (w[1].y - w[0].y).signum();
                w[0].x + (w[1].x - w[0].x) * k.clamp(0.0, 1.0)
            })
    };
    // Pitot boom from the radome's tip.
    let tip = hi.y - 0.02;
    let (t0, b0, _, _) = at(tip - 0.05);
    let zc = (t0 + b0) * 0.5;
    let boom = (len * 0.06).clamp(0.4, 1.1);
    add(
        d,
        Mat::Gunmetal,
        pipe(
            &[
                Vec3::new(0.0, tip - 0.1, zc),
                Vec3::new(0.0, tip + boom * 0.4, zc),
            ],
            0.022,
            10,
        ),
    );
    add(
        d,
        Mat::Chrome,
        pipe(
            &[
                Vec3::new(0.0, tip + boom * 0.4, zc),
                Vec3::new(0.0, tip + boom, zc),
            ],
            0.009,
            8,
        ),
    );
    // Blade aerials: one on the spine behind the canopy, one under the belly.
    for (f, up) in [(0.42f32, true), (0.62, false)] {
        let y = lo.y + len * f;
        let (top, bottom, _, _) = at(y);
        let z = if up { top + 0.07 } else { bottom - 0.07 };
        add(
            d,
            Mat::Satin(0x3a3f45),
            rbox_rot(
                Vec3::new(0.0, y, z),
                Vec3::new(0.008, 0.09, 0.075),
                0.006,
                engine_core::math::Quat::from_rotation_x(if up { 0.35 } else { -0.35 }),
            ),
        );
    }
    // Formation light strips: pale green panels down each flank, three along the body.
    for f in [0.2f32, 0.5, 0.74] {
        let y0 = lo.y + len * f;
        let y1 = y0 + (len * 0.07).min(0.9);
        for sx in [-1.0f32, 1.0] {
            let path: Vec<Vec3> = (0..=6)
                .map(|k| {
                    let y = y0 + (y1 - y0) * k as f32 / 6.0;
                    let (top, _, _, wz) = at(y);
                    let z = wz + (top - wz) * 0.3;
                    Vec3::new(sx * (side_x(y, z) + 0.01), y, z)
                })
                .collect();
            add(d, Mat::Glow(0xb9e08a), pipe(&path, 0.016, 6));
        }
    }
    // Gun port: a dark slot on the left side ahead of the intake.
    let yg = lo.y + len * 0.68;
    let (top, _, _, wz) = at(yg);
    let z = wz + (top - wz) * 0.4;
    add(
        d,
        Mat::Satin(0x15171a),
        rbox(
            Vec3::new(-(side_x(yg, z) - 0.008), yg, z),
            Vec3::new(0.02, 0.22, 0.035),
            0.012,
        ),
    );
}

/// Cheek intakes on `loft`: from a lip 56 % of the way from tail to nose back to 27 %.
fn intakes(d: &mut Drawn, loft: &Loft, skin: Mat) {
    let (y_tail, y_nose) = (
        loft.stations.first().map_or(0.0, |s| s.y),
        loft.stations.last().map_or(0.0, |s| s.y),
    );
    let len = y_nose - y_tail;
    let (y_lip, y_end) = (y_tail + len * 0.565, y_tail + len * 0.27);
    // The widest point of the section at `y` (half width, height).
    let side = |y: f32| {
        let (s, t) = loft.locate(y);
        let (_, half) = loft.section_at(s, t);
        half.iter()
            .copied()
            .fold(Vec2::ZERO, |a, q| if q.x > a.x { q } else { a })
    };
    let lip_side = side(y_lip);
    let (hw0, hh) = (lip_side.x * 0.36, lip_side.x * 0.5);
    let ring_n = 20;
    let ring = |c: Vec3, hw: f32, hh: f32, k: f32| -> Vec<Vec3> {
        // A rounded rectangle in the X-Z plane, `k` scaling it in.
        (0..ring_n)
            .map(|i| {
                let a = i as f32 / ring_n as f32 * std::f32::consts::TAU;
                let (s, co) = a.sin_cos();
                // Superellipse: squarish with round corners.
                let e = 0.35;
                let x = co.signum() * co.abs().powf(e) * hw * k;
                let z = s.signum() * s.abs().powf(e) * hh * k;
                c + Vec3::new(x, 0.0, z)
            })
            .collect()
    };
    for sx in [-1.0f32, 1.0] {
        let steps = 10;
        let rows: Vec<Vec<Vec3>> = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let y = y_lip + (y_end - y_lip) * t;
                let sd = side(y);
                let fade = 1.0 - (t * t * (3.0 - 2.0 * t)).powf(2.0);
                let hw = hw0 * (0.15 + 0.85 * fade);
                let c = Vec3::new(sx * (sd.x + hw * 0.2), y, sd.y - hh * 0.25);
                ring(c, hw, hh * (0.4 + 0.6 * fade), 1.0)
            })
            .collect();
        let mut duct = toolkit::grid(&rows, true, false, |i, j| {
            Vec2::new(j as f32 / ring_n as f32, i as f32 / steps as f32)
        });
        let axis_c = rows[steps / 2][0] * 0.5 + rows[steps / 2][ring_n / 2] * 0.5;
        orient(&mut duct, |q| {
            Vec3::new(q.x - axis_c.x, 0.0, q.z - axis_c.z)
        });
        add(d, skin, duct);
        // The lip: a band from the outer ring in to the throat, then the dark throat.
        let c0 = Vec3::new(sx * (lip_side.x + hw0 * 0.2), y_lip, lip_side.y - hh * 0.25);
        let outer = ring(c0, hw0, hh, 1.0);
        let inner = ring(c0 - Vec3::Y * 0.04, hw0, hh, 0.84);
        let mut v = Vec::new();
        let mut idx = Vec::new();
        for i in 0..ring_n {
            let j = (i + 1) % ring_n;
            let base = v.len() as u32;
            for q in [outer[i], outer[j], inner[j], inner[i]] {
                v.push(Vertex::new(q, Vec3::Y, Vec2::ZERO));
            }
            idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        add(d, Mat::Satin(0x9aa0a6), facing_forward(v, idx));
        let throat: Vec<Vec3> = ring(c0 - Vec3::Y * 0.3, hw0, hh, 0.84);
        let mut v = Vec::new();
        let mut idx = Vec::new();
        let base_c = c0 - Vec3::Y * 0.3;
        v.push(Vertex::new(base_c, Vec3::Y, Vec2::ZERO));
        for q in &throat {
            v.push(Vertex::new(*q, Vec3::Y, Vec2::ZERO));
        }
        for i in 0..ring_n as u32 {
            idx.extend([0, 1 + i, 1 + (i + 1) % ring_n as u32]);
        }
        add(d, Mat::Soot, facing_forward(v, idx));
        // The duct's inner walls from the lip back to the throat.
        let walls = toolkit::grid(&[inner.clone(), throat.clone()], true, false, |i, j| {
            Vec2::new(j as f32, i as f32)
        });
        let mut walls = walls;
        orient(&mut walls, |q| c0 - q);
        add(d, Mat::Satin(0x4a4f55), walls);
    }
}

/// A flat-ish mesh wound to face +Y (forward), whichever way its triangles came.
fn facing_forward(v: Vec<Vertex>, mut idx: Vec<u32>) -> Mesh {
    for t in idx.chunks_mut(3) {
        let p = |k: u32| Vec3::from(v[k as usize].position);
        let n = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]));
        if n.y < 0.0 {
            t.swap(1, 2);
        }
    }
    Mesh::new(v, idx)
}

/// Where a crew sits: under the rear half of the glazing or opening (the most rearward
/// glass or open panel on top), `None` without any.
fn crew_station(loft: &Loft) -> Option<f32> {
    let top = loft
        .skins
        .iter()
        .filter(|m| m.skin != Skin::Paint && (m.edge as usize) < 3)
        .map(|m| m.segment as usize)
        .collect::<Vec<_>>();
    let (lo, hi) = (*top.iter().min()?, *top.iter().max()?);
    let y0 = loft.stations[lo].y;
    let y1 = loft.stations[(hi + 1).min(loft.stations.len() - 1)].y;
    Some(y0 + (y1 - y0) * 0.35)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;
    use crate::craft::catalog::PartKind;

    fn paint() -> Paint {
        Paint {
            own: 0xdddddd,
            primary: 0xdddddd,
            secondary: 0x223344,
            accent: 0xcc3322,
            trim: 0x333333,
        }
    }

    #[test]
    fn a_fuselage_draws_its_skin_glass_and_frames() {
        let mut part = Part::new(PartKind::Fuselage);
        let mut loft = Loft::default();
        for e in 0..3 {
            loft.set_skin(4, e, Skin::Glass);
        }
        loft.set_skin(3, 0, Skin::Open);
        part.shape = Some(loft);
        let mut d = Drawn::default();
        draw(&mut d, &part.all_params(), paint());
        let tris = |m: Mat| {
            d.fixed
                .iter()
                .filter(|p| p.mat == m)
                .map(|p| p.mesh.indices.len() / 3)
                .sum::<usize>()
        };
        assert!(tris(Mat::Panels(0xdddddd)) > 2000);
        assert!(tris(Mat::Glass) > 100);
        assert!(tris(Mat::Satin(0x333333)) > 50, "no canopy frames");
        assert!(tris(Mat::Satin(0x3a3d42)) > 100, "no inside showing");
        // Outward normals on the skin.
        for piece in d.fixed.iter().filter(|p| p.mat == Mat::Panels(0xdddddd)) {
            let mut bad = 0;
            for v in &piece.mesh.vertices {
                let p = Vec3::from(v.position);
                let n = Vec3::from(v.normal);
                if Vec2::new(p.x, p.z).length() > 0.2 && n.dot(Vec3::new(p.x, 0.0, p.z)) < 0.0 {
                    bad += 1;
                }
            }
            assert!(bad * 50 < piece.mesh.vertices.len(), "{bad} inward normals");
        }
    }
}
