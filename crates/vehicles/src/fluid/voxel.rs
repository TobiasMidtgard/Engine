//! Triangle meshes to solid cells.
//!
//! A craft's mesh is many overlapping pieces, some of them open shells (a blade, a canopy
//! frame). Ray parity would get those wrong, so this marks every cell a triangle passes
//! through as solid (the shell), floods the outside in from the grid's faces, and fills
//! whatever the flood could not reach (the inside of closed bodies).

use engine_core::math::Vec3;

/// A solid/fluid grid.
#[derive(Debug, Clone)]
pub struct Voxels {
    /// Cells along x, y, z.
    pub size: [usize; 3],
    /// World position of cell (0, 0, 0)'s center, meters.
    pub origin: Vec3,
    /// Cell size, meters.
    pub cell: f32,
    /// One flag per cell (x fastest, then y, then z).
    pub solid: Vec<bool>,
}

impl Voxels {
    /// Is cell (x, y, z) solid?
    pub fn at(&self, x: usize, y: usize, z: usize) -> bool {
        let [nx, ny, _] = self.size;
        self.solid[x + nx * (y + ny * z)]
    }

    /// Cell coordinates (fractional) of a world point.
    pub fn to_cell(&self, p: Vec3) -> Vec3 {
        (p - self.origin) / self.cell
    }

    /// World point of a cell coordinate.
    pub fn to_world(&self, c: Vec3) -> Vec3 {
        self.origin + c * self.cell
    }

    /// Number of solid cells.
    pub fn count(&self) -> usize {
        self.solid.iter().filter(|s| **s).count()
    }

    /// Area the solid cells show looking along an axis (0 = x, 1 = y, 2 = z), m².
    pub fn frontal_area(&self, axis: usize) -> f32 {
        let [nx, ny, nz] = self.size;
        let (a, b) = match axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let dims = [nx, ny, nz];
        let mut n = 0;
        for i in 0..dims[a] {
            for j in 0..dims[b] {
                let hit = (0..dims[axis]).any(|k| {
                    let mut c = [0; 3];
                    c[axis] = k;
                    c[a] = i;
                    c[b] = j;
                    self.at(c[0], c[1], c[2])
                });
                if hit {
                    n += 1;
                }
            }
        }
        n as f32 * self.cell * self.cell
    }
}

/// Closest point on triangle (a, b, c) to p (Ericson, Real-Time Collision Detection 5.1.5).
fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

/// Voxelize triangles (world positions, three per triangle) into a grid of `size` cells of
/// `cell` meters whose cell (0, 0, 0) is centered at `origin`.
pub fn voxelize(triangles: &[[Vec3; 3]], origin: Vec3, cell: f32, size: [usize; 3]) -> Voxels {
    let [nx, ny, nz] = size;
    let mut shell = vec![false; nx * ny * nz];
    // Per shell cell: distance to the nearest triangle and whether the cell's centre lies on
    // that triangle's outer side (by its winding).
    let mut nearest = vec![f32::MAX; nx * ny * nz];
    let mut out_side = vec![false; nx * ny * nz];
    // A cell is shell if a triangle passes within ~half a cell diagonal of its center.
    let reach = cell * 0.62;
    for t in triangles {
        let normal = (t[1] - t[0]).cross(t[2] - t[0]);
        let lo = t[0].min(t[1]).min(t[2]);
        let hi = t[0].max(t[1]).max(t[2]);
        let c0 = ((lo - origin) / cell - Vec3::splat(0.5)).floor();
        let c1 = ((hi - origin) / cell + Vec3::splat(0.5)).ceil();
        let x0 = c0.x.max(0.0) as usize;
        let y0 = c0.y.max(0.0) as usize;
        let z0 = c0.z.max(0.0) as usize;
        let x1 = (c1.x.max(0.0) as usize).min(nx.saturating_sub(1));
        let y1 = (c1.y.max(0.0) as usize).min(ny.saturating_sub(1));
        let z1 = (c1.z.max(0.0) as usize).min(nz.saturating_sub(1));
        if c1.x < 0.0 || c1.y < 0.0 || c1.z < 0.0 || x0 >= nx || y0 >= ny || z0 >= nz {
            continue;
        }
        for z in z0..=z1 {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let i = x + nx * (y + ny * z);
                    let p = origin + Vec3::new(x as f32, y as f32, z as f32) * cell;
                    let q = closest_on_triangle(p, t[0], t[1], t[2]);
                    let d = (q - p).length();
                    if d <= reach {
                        shell[i] = true;
                        if d < nearest[i] {
                            nearest[i] = d;
                            out_side[i] = (p - q).dot(normal) > 0.0;
                        }
                    }
                }
            }
        }
    }
    // Flood the outside from every face cell that is not shell.
    let mut outside = vec![false; nx * ny * nz];
    let mut stack = Vec::new();
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                let face = x == 0 || y == 0 || z == 0 || x == nx - 1 || y == ny - 1 || z == nz - 1;
                let i = x + nx * (y + ny * z);
                if face && !shell[i] {
                    outside[i] = true;
                    stack.push((x, y, z));
                }
            }
        }
    }
    while let Some((x, y, z)) = stack.pop() {
        let mut push = |x: usize, y: usize, z: usize| {
            let i = x + nx * (y + ny * z);
            if !outside[i] && !shell[i] {
                outside[i] = true;
                stack.push((x, y, z));
            }
        };
        if x > 0 {
            push(x - 1, y, z);
        }
        if x + 1 < nx {
            push(x + 1, y, z);
        }
        if y > 0 {
            push(x, y - 1, z);
        }
        if y + 1 < ny {
            push(x, y + 1, z);
        }
        if z > 0 {
            push(x, y, z - 1);
        }
        if z + 1 < nz {
            push(x, y, z + 1);
        }
    }
    // Sharpen: a shell cell whose centre is outside the surface, between the outside and
    // the inside of a closed body, is fluid (so a car's underbody gap or a wing's thickness
    // keeps its size). Thin sheets (blades, fins thinner than a cell) have no inside and stay.
    let interior = |i: usize| !outside[i] && (!shell[i] || !out_side[i]);
    let mut solid: Vec<bool> = outside.iter().map(|o| !o).collect();
    for z in 1..nz.saturating_sub(1) {
        for y in 1..ny.saturating_sub(1) {
            for x in 1..nx.saturating_sub(1) {
                let i = x + nx * (y + ny * z);
                if !shell[i] || !out_side[i] {
                    continue;
                }
                let nb = [i - 1, i + 1, i - nx, i + nx, i - nx * ny, i + nx * ny];
                let touches_out = nb.iter().any(|&j| outside[j]);
                let touches_in = nb.iter().any(|&j| interior(j));
                if touches_out && touches_in {
                    solid[i] = false;
                }
            }
        }
    }
    Voxels {
        size,
        origin,
        cell,
        solid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A closed cube's mesh fills solid; its inside is reached only through the fill.
    #[test]
    fn a_cube_mesh_fills_solid() {
        let h = 1.0;
        let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z) * h;
        let corners = [
            v(-1., -1., -1.),
            v(1., -1., -1.),
            v(1., 1., -1.),
            v(-1., 1., -1.),
            v(-1., -1., 1.),
            v(1., -1., 1.),
            v(1., 1., 1.),
            v(-1., 1., 1.),
        ];
        let faces = [
            [0, 1, 2, 3],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 3, 7, 4],
            [1, 2, 6, 5],
        ];
        let mut tris = Vec::new();
        for f in faces {
            for t in [
                [corners[f[0]], corners[f[1]], corners[f[2]]],
                [corners[f[0]], corners[f[2]], corners[f[3]]],
            ] {
                // Wind outward, as the craft meshes are.
                let n = (t[1] - t[0]).cross(t[2] - t[0]);
                let c = (t[0] + t[1] + t[2]) / 3.0;
                tris.push(if n.dot(c) > 0.0 {
                    t
                } else {
                    [t[0], t[2], t[1]]
                });
            }
        }
        let vox = voxelize(&tris, Vec3::splat(-1.95), 0.1, [40, 40, 40]);
        // Cube of side 2 m = 8 m³ ≈ 8000 cells of 1 L.
        let vol = vox.count() as f32 * 0.001;
        assert!((7.6..8.8).contains(&vol), "{vol}");
        assert!(vox.at(19, 19, 19));
        assert!(!vox.at(2, 2, 2));
        let a = vox.frontal_area(2);
        assert!((3.8..4.5).contains(&a), "{a}");
    }
}
