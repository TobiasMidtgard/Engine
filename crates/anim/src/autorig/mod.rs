//! Rigging models made by 3D generators (Tripo, Hunyuan3D and the like) so the engine's
//! humanoid drives them like any imported person ([`crate::character`]).
//!
//! A generated person comes one of two ways:
//! - **Rigged** by the generator (Tripo's auto-rig, Mixamo, VRM, Unreal or Unity bone sets):
//!   [`biped_names`] recognizes the body's bones by name, whatever the tool's spelling
//!   (`mixamorig:LeftForeArm`, `L_Forearm`, `lowerarm_l`, `J_Bip_L_LowerArm`,
//!   `leftLowerArm`), and renames them to the 3ds Max Biped names the character pipeline
//!   reads. The file's own skin weights are kept.
//! - **Unrigged**, one mesh (or several) and no skeleton: [`humanoid`] finds the joints from
//!   the shape of the body and binds the mesh to a Biped-named skeleton through it with
//!   *geodesic voxel binding* (Dionne and de Lasa 2013): the mesh is voxelized and filled
//!   solid, each bone's distance to every voxel is measured *inside* the body (so an arm
//!   resting on the hip doesn't take the hip's weight), and a vertex is weighted by its
//!   voxel's distances. Holes, separate pieces (eyes, a belt) and self-intersections, which
//!   generated meshes have, don't upset it: pieces the body's interior can't reach weigh by
//!   straight-line distance instead.
//!
//! [`facing`] says which way a model faces (generators differ: Tripo turns its models to
//! +X unless asked otherwise, glTF says +Z), so the loader can import it facing −Z.
//!
//! Joints come from the body in a T- or A-pose, as the generators' rigging asks for:
//! - the legs are followed up from the feet, slice by slice, to the crotch, where they join;
//!   hips, knees and ankles sit on the legs' centre lines at the human proportions;
//! - the neck is the narrowest slice between the shoulders and the head;
//! - each arm is followed in from its fingertip along its centre line; wrist, elbow and
//!   shoulder sit at the hand's, the forearm's and the upper arm's share of the arm's
//!   length (Drillis and Contini's segment lengths).

mod hand;
pub mod quadruped;
pub mod skirt;

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use engine_core::math::Vec3;

use crate::import::ImportedModel;
use crate::skeleton::{BoneDef, Skeleton};
use crate::skin::SkinnedMesh;
use crate::xform::Xf;

// ------------------------------------------------------------------------------- bone names

/// What a humanoid bone does, independent of any naming scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Role {
    Hips,
    Spine,
    Neck,
    Head,
    Clavicle,
    UpperArm,
    Forearm,
    Hand,
    Thigh,
    Calf,
    Foot,
    Toe,
    /// Finger (0 thumb .. 4 little) and joint (0 proximal .. 2 distal).
    Finger(u8, u8),
    /// Not a body bone (twist helpers, eyes, ends, props).
    Other,
}

/// Split a bone name into lower-case words: separators, camel case and digit runs.
fn words(name: &str) -> Vec<String> {
    // Drop a namespace or path: `mixamorig:Hips`, `Armature|Hips`.
    let name = name.rsplit([':', '|']).next().unwrap_or(name);
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut prev: Option<char> = None;
    for c in name.chars() {
        let split = match prev {
            _ if !c.is_alphanumeric() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                prev = None;
                continue;
            }
            Some(p) => {
                (p.is_lowercase() && c.is_uppercase())
                    || (p.is_alphabetic() && c.is_ascii_digit())
                    || (p.is_ascii_digit() && c.is_alphabetic())
            }
            None => false,
        };
        if split && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        cur.extend(c.to_lowercase());
        prev = Some(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Side and role of a bone by its name. `None` side: a centre bone, or a side bone whose
/// name doesn't say (decided by position).
fn classify(name: &str) -> (Option<usize>, Role) {
    let mut w = words(name);
    // Prefixes some tools put before every bone.
    w.retain(|x| {
        !matches!(
            x.as_str(),
            "j" | "bip" | "bip01" | "def" | "mixamorig" | "cc" | "base"
        )
    });
    let mut side = None;
    w.retain(|x| match x.as_str() {
        "l" | "left" | "lf" => {
            side = Some(0);
            false
        }
        "r" | "right" | "rt" => {
            side = Some(1);
            false
        }
        _ => true,
    });
    let has = |s: &str| w.iter().any(|x| x == s);
    let number = w.iter().find_map(|x| x.parse::<u8>().ok());
    let finger = ["thumb", "index", "middle", "ring", "pinky"]
        .iter()
        .position(|f| has(f))
        .or_else(|| has("little").then_some(4));
    if let Some(f) = finger {
        // Mixamo numbers 1..3 (4 is the end), Unreal 01..03, VRM names the joints.
        let joint = if has("metacarpal") || has("proximal") {
            0
        } else if has("intermediate") {
            1
        } else if has("distal") {
            2
        } else {
            match number {
                Some(n @ 1..=3) => n - 1,
                Some(0) => 0,
                _ => return (side, Role::Other),
            }
        };
        return (side, Role::Finger(f as u8, joint));
    }
    if has("end") || has("twist") || has("roll") || has("eye") || has("jaw") || has("top") {
        return (side, Role::Other);
    }
    let role = if has("hips") || has("hip") && side.is_none() || has("pelvis") {
        Role::Hips
    } else if has("spine") || has("waist") || has("chest") || has("torso") {
        Role::Spine
    } else if has("neck") {
        Role::Neck
    } else if has("head") {
        Role::Head
    } else if has("clavicle") || has("collar") || has("shoulder") {
        Role::Clavicle
    } else if has("forearm")
        || has("fore") && has("arm")
        || has("lowerarm")
        || has("lower") && has("arm")
        || has("elbow")
    {
        Role::Forearm
    } else if has("upperarm") || has("arm") || has("uparm") {
        Role::UpperArm
    } else if has("hand") || has("wrist") {
        Role::Hand
    } else if has("thigh")
        || has("upleg")
        || has("upperleg")
        || (has("up") || has("upper")) && has("leg")
    {
        Role::Thigh
    } else if has("calf") || has("shin") || has("lowerleg") || has("knee") || has("leg") {
        Role::Calf
    } else if has("foot") || has("ankle") {
        Role::Foot
    } else if has("toe") || has("toes") || has("toebase") || has("ball") {
        Role::Toe
    } else {
        Role::Other
    };
    (side, role)
}

fn biped_side(side: usize) -> &'static str {
    ["L", "R"][side]
}

fn biped_limb(role: Role) -> Option<&'static str> {
    Some(match role {
        Role::Clavicle => "Clavicle",
        Role::UpperArm => "UpperArm",
        Role::Forearm => "Forearm",
        Role::Hand => "Hand",
        Role::Thigh => "Thigh",
        Role::Calf => "Calf",
        Role::Foot => "Foot",
        Role::Toe => "Toe0",
        _ => return None,
    })
}

/// Rename a generated or standard humanoid rig's body bones (Mixamo, Tripo, VRM, Unreal,
/// Unity, Rigify-style) to the Biped names [`crate::character::from_biped`] reads, in the
/// skeleton, the mesh's joints and the clips. Sides come from the names, or from where the
/// bone stands when the name doesn't say (+X is the right, as the model faces −Z). Returns how
/// many bones were renamed, or why the rig isn't a recognizable humanoid. A Biped rig is left
/// as it is.
pub fn biped_names(model: &mut ImportedModel) -> Result<usize, String> {
    let s = &model.skeleton;
    if s.index_of("Bip01 Pelvis").is_some() && s.index_of("Bip01 L UpperArm").is_some() {
        return Ok(0);
    }
    let n = s.len();
    let roles: Vec<(Option<usize>, Role)> = s.names.iter().map(|b| classify(b)).collect();
    let side_of = |b: usize, named: Option<usize>| {
        named.unwrap_or(if s.rest_model[b].t.x < 0.0 { 0 } else { 1 })
    };
    let mut new: Vec<Option<String>> = vec![None; n];
    let mut taken: HashMap<String, usize> = HashMap::new();
    let mut claim = |b: usize, name: String, new: &mut Vec<Option<String>>| {
        if !taken.contains_key(&name) {
            taken.insert(name.clone(), b);
            new[b] = Some(name);
        }
    };
    // The hips: the topmost bone called hips or pelvis.
    let hips = (0..n)
        .find(|&b| roles[b].1 == Role::Hips)
        .ok_or("no hips or pelvis bone")?;
    claim(hips, "Bip01 Pelvis".into(), &mut new);
    // The spine: the chain of centre bones from the hips up to the neck. The first is the
    // Spine, the last (where the arms hang) Spine2, one between them Spine1.
    let neck = (0..n)
        .find(|&b| roles[b].1 == Role::Neck && is_below(s, b, hips))
        .ok_or("no neck bone")?;
    let mut chain = Vec::new();
    let mut b = s.parents[neck].map(usize::from);
    while let Some(x) = b {
        if x == hips {
            break;
        }
        chain.push(x);
        b = s.parents[x].map(usize::from);
    }
    chain.reverse();
    if chain.is_empty() {
        return Err("no spine bones between the hips and the neck".into());
    }
    claim(chain[0], "Bip01 Spine".into(), &mut new);
    if chain.len() > 2 {
        claim(chain[chain.len() / 2], "Bip01 Spine1".into(), &mut new);
    }
    if chain.len() > 1 {
        claim(
            *chain.last().expect("spine"),
            "Bip01 Spine2".into(),
            &mut new,
        );
    }
    claim(neck, "Bip01 Neck".into(), &mut new);
    if let Some(head) = (0..n).find(|&b| roles[b].1 == Role::Head && is_below(s, b, neck)) {
        claim(head, "Bip01 Head".into(), &mut new);
    }
    // Limbs and fingers: the first bone (parents first) of each role and side.
    for (b, &(named, role)) in roles.iter().enumerate() {
        if let Some(limb) = biped_limb(role) {
            let side = side_of(b, named);
            claim(b, format!("Bip01 {} {limb}", biped_side(side)), &mut new);
        } else if let Role::Finger(f, j) = role {
            let side = side_of(b, named);
            let k = ["", "1", "2"][j as usize];
            claim(
                b,
                format!("Bip01 {} Finger{f}{k}", biped_side(side)),
                &mut new,
            );
        }
    }
    for need in [
        "Bip01 L UpperArm",
        "Bip01 L Forearm",
        "Bip01 L Hand",
        "Bip01 L Thigh",
        "Bip01 L Calf",
        "Bip01 L Foot",
        "Bip01 R UpperArm",
        "Bip01 R Forearm",
        "Bip01 R Hand",
        "Bip01 R Thigh",
        "Bip01 R Calf",
        "Bip01 R Foot",
        "Bip01 Head",
    ] {
        if !taken.contains_key(need) {
            return Err(format!("no bone for {need}"));
        }
    }
    // A Biped root over the pelvis, as the character pipeline maps the hips to both: the
    // pelvis' parent if it is a free bone, else a new bone put in above the pelvis.
    let mut add_root = false;
    match s.parents[hips].map(usize::from) {
        Some(r) if new[r].is_none() && !s.names[r].starts_with("Bip01") => {
            new[r] = Some("Bip01".into());
        }
        _ => add_root = true,
    }
    // Every other bone keeps its name, unless it already is a Biped name.
    let renamed = new.iter().filter(|x| x.is_some()).count();
    let names: Vec<String> = (0..n)
        .map(|b| match &new[b] {
            Some(x) => x.clone(),
            None if s.names[b].starts_with("Bip01") => format!("_{}", s.names[b]),
            None => s.names[b].clone(),
        })
        .collect();
    rename(model, &names, add_root.then_some(hips));
    Ok(renamed)
}

/// Whether `b` is `ancestor` or below it.
fn is_below(s: &Skeleton, mut b: usize, ancestor: usize) -> bool {
    loop {
        if b == ancestor {
            return true;
        }
        match s.parents[b] {
            Some(p) => b = p as usize,
            None => return false,
        }
    }
}

/// Give the skeleton's bones `names` (in order), in the mesh's joints and the clips too, and
/// put a `Bip01` bone in above `root_above` (where it joins its parent, so nothing moves).
fn rename(model: &mut ImportedModel, names: &[String], root_above: Option<usize>) {
    let s = &model.skeleton;
    let map: HashMap<String, String> = s.names.iter().cloned().zip(names.iter().cloned()).collect();
    let mut bones: Vec<BoneDef> = (0..s.len())
        .map(|b| BoneDef {
            name: names[b].clone(),
            parent: s.parents[b].map(|p| names[p as usize].clone()),
            rest: s.rest[b],
        })
        .collect();
    if let Some(b) = root_above {
        let parent = bones[b].parent.replace("Bip01".into());
        bones.push(BoneDef {
            name: "Bip01".into(),
            parent,
            rest: Xf::IDENTITY,
        });
    }
    model.skeleton = Skeleton::new(&s.name, bones).expect("renamed skeleton");
    for j in &mut model.mesh.joints {
        if let Some(x) = map.get(j) {
            *j = x.clone();
        }
    }
    for clip in &mut model.clips {
        for t in &mut clip.tracks {
            if let Some(x) = map.get(&t.bone) {
                t.bone = x.clone();
            }
        }
    }
}

/// Move a model up or down so its lowest point is on the ground (y = 0): generators often
/// centre their models on the origin. Its skeleton and binds move with it.
pub fn stand_on_ground(model: &mut ImportedModel) {
    let lo = model
        .mesh
        .vertices
        .iter()
        .map(|v| v.position.y)
        .fold(f32::MAX, f32::min);
    if !lo.is_finite() || lo.abs() < 1e-4 {
        return;
    }
    let d = Vec3::new(0.0, -lo, 0.0);
    for v in &mut model.mesh.vertices {
        v.position += d;
    }
    let s = &model.skeleton;
    let rest: Vec<Xf> = (0..s.len())
        .map(|b| match s.parents[b] {
            None => Xf {
                t: s.rest[b].t + d,
                ..s.rest[b]
            },
            Some(_) => s.rest[b],
        })
        .collect();
    model.skeleton =
        Skeleton::from_parts(&s.name, s.names.to_vec(), s.parents.to_vec(), rest, None);
    let shift = engine_core::math::Mat4::from_translation(-d);
    for ib in &mut model.mesh.inverse_bind {
        *ib *= shift;
    }
}

// ----------------------------------------------------------------------------------- facing

/// The turn about +Y (degrees) that makes a person face −Z, from its shape: the arms spread
/// side to side (T- or A-pose) and the shoulders are wider than deep, which gives the side
/// axis; the toes reach forward of the ankles, which says which way along the other.
pub fn facing(positions: &[Vec3]) -> f32 {
    if positions.is_empty() {
        return 0.0;
    }
    let (lo, hi) = bounds(positions);
    let h = (hi.y - lo.y).max(1e-6);
    let band = |a: f32, b: f32| {
        positions
            .iter()
            .filter(move |p| p.y >= lo.y + a * h && p.y <= lo.y + b * h)
    };
    // The side axis: the main horizontal direction of the upper body's spread.
    let pts: Vec<Vec3> = band(0.55, 0.88).copied().collect();
    let c = pts.iter().copied().sum::<Vec3>() / pts.len().max(1) as f32;
    let (mut xx, mut xz, mut zz) = (0.0, 0.0, 0.0);
    for p in &pts {
        let d = *p - c;
        xx += d.x * d.x;
        xz += d.x * d.z;
        zz += d.z * d.z;
    }
    let angle = 0.5 * (2.0 * xz).atan2(xx - zz);
    let side = Vec3::new(angle.cos(), 0.0, angle.sin());
    let along = Vec3::Y.cross(side); // One of the two horizontal normals to the side axis.
    // Toes forward of the ankles.
    let mean = |a: f32, b: f32| {
        let (sum, n) = band(a, b).fold((0.0, 0), |(s, n), p| (s + p.dot(along), n + 1));
        sum / n.max(1) as f32
    };
    let toes = mean(0.0, 0.03) - mean(0.06, 0.12);
    let forward = if toes >= 0.0 { along } else { -along };
    // Turn `forward` to −Z.
    let yaw = (-forward.x).atan2(-forward.z);
    -yaw.to_degrees()
}

fn bounds(points: &[Vec3]) -> (Vec3, Vec3) {
    points.iter().fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}

// ----------------------------------------------------------------------------------- voxels

const EMPTY: u8 = 0;
const INSIDE: u8 = 1;
const SURFACE: u8 = 2;

/// A mesh voxelized and filled solid.
struct Solid {
    origin: Vec3,
    h: f32,
    n: [usize; 3],
    cells: Vec<u8>,
}

impl Solid {
    fn new(positions: &[Vec3], indices: &[u32], h: f32) -> Solid {
        let (lo, hi) = bounds(positions);
        let origin = lo - Vec3::splat(2.0 * h);
        let size = hi - lo + Vec3::splat(4.0 * h);
        let n = [
            (size.x / h).ceil() as usize + 1,
            (size.y / h).ceil() as usize + 1,
            (size.z / h).ceil() as usize + 1,
        ];
        let mut s = Solid {
            origin,
            h,
            n,
            cells: vec![EMPTY; n[0] * n[1] * n[2]],
        };
        // The surface: points over every triangle no further apart than half a cell.
        for t in indices.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|k| positions[t[k] as usize]);
            let longest = (b - a).length().max((c - a).length()).max((c - b).length());
            let steps = ((longest / (0.5 * h)).ceil() as usize).clamp(1, 512);
            for i in 0..=steps {
                for j in 0..=steps - i {
                    let p = a
                        + (b - a) * (i as f32 / steps as f32)
                        + (c - a) * (j as f32 / steps as f32);
                    if let Some(k) = s.index_at(p) {
                        s.cells[k] = SURFACE;
                    }
                }
            }
        }
        // Fill: everything the outside can't reach through gaps wider than a cell. The
        // surface is thickened by a cell for the flood (sealing small holes), then the
        // thickening is taken back off where it faces the outside.
        let thick = s.dilated();
        let mut outside = vec![false; s.cells.len()];
        let mut stack = vec![0usize];
        outside[0] = true;
        while let Some(k) = stack.pop() {
            for m in s.neighbors6(k) {
                if !outside[m] && !thick[m] {
                    outside[m] = true;
                    stack.push(m);
                }
            }
        }
        for k in 0..s.cells.len() {
            if s.cells[k] == EMPTY && !outside[k] {
                let faces_out = s.neighbors6(k).any(|m| outside[m]);
                if !faces_out {
                    s.cells[k] = INSIDE;
                }
            }
        }
        s
    }

    fn dilated(&self) -> Vec<bool> {
        let mut out: Vec<bool> = self.cells.iter().map(|&c| c != EMPTY).collect();
        for k in 0..self.cells.len() {
            if self.cells[k] == SURFACE {
                for m in self.neighbors26(k) {
                    out[m] = true;
                }
            }
        }
        out
    }

    fn coords(&self, k: usize) -> [usize; 3] {
        let x = k % self.n[0];
        let y = (k / self.n[0]) % self.n[1];
        let z = k / (self.n[0] * self.n[1]);
        [x, y, z]
    }

    fn index(&self, [x, y, z]: [usize; 3]) -> usize {
        x + self.n[0] * (y + self.n[1] * z)
    }

    fn index_at(&self, p: Vec3) -> Option<usize> {
        let c = (p - self.origin) / self.h;
        if c.x < 0.0 || c.y < 0.0 || c.z < 0.0 {
            return None;
        }
        let c = [c.x as usize, c.y as usize, c.z as usize];
        (c[0] < self.n[0] && c[1] < self.n[1] && c[2] < self.n[2]).then(|| self.index(c))
    }

    /// Whether the cell at `p` is surface or inside.
    fn filled(&self, p: Vec3) -> bool {
        self.index_at(p).is_some_and(|k| self.cells[k] != EMPTY)
    }

    fn center(&self, k: usize) -> Vec3 {
        let [x, y, z] = self.coords(k);
        self.origin + (Vec3::new(x as f32, y as f32, z as f32) + Vec3::splat(0.5)) * self.h
    }

    fn solid(&self, k: usize) -> bool {
        self.cells[k] != EMPTY
    }

    fn neighbors6(&self, k: usize) -> impl Iterator<Item = usize> + '_ {
        let c = self.coords(k);
        [(0, -1i32), (0, 1), (1, -1), (1, 1), (2, -1), (2, 1)]
            .into_iter()
            .filter_map(move |(axis, d)| {
                let v = c[axis] as i32 + d;
                (v >= 0 && (v as usize) < self.n[axis]).then(|| {
                    let mut c2 = c;
                    c2[axis] = v as usize;
                    self.index(c2)
                })
            })
    }

    fn neighbors26(&self, k: usize) -> impl Iterator<Item = usize> + '_ {
        self.steps26(k).map(|(m, _)| m)
    }

    /// The 26 neighbours with their distances in cells.
    fn steps26(&self, k: usize) -> impl Iterator<Item = (usize, f32)> + '_ {
        let c = self.coords(k).map(|v| v as i32);
        (-1i32..=1)
            .flat_map(|dz| (-1i32..=1).flat_map(move |dy| (-1i32..=1).map(move |dx| [dx, dy, dz])))
            .filter(|d| *d != [0, 0, 0])
            .filter_map(move |d| {
                let p = [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
                if (0..3).all(|a| p[a] >= 0 && (p[a] as usize) < self.n[a]) {
                    let len = ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) as f32).sqrt();
                    Some((self.index(p.map(|v| v as usize)), len))
                } else {
                    None
                }
            })
    }

    /// Solid cells of layer `y` (cell row), split into connected pieces (8-connected in XZ).
    fn layer(&self, y: usize) -> Vec<Piece> {
        let (nx, nz) = (self.n[0], self.n[2]);
        let mut seen = vec![false; nx * nz];
        let mut pieces = Vec::new();
        for z0 in 0..nz {
            for x0 in 0..nx {
                if seen[x0 + nx * z0] || !self.solid(self.index([x0, y, z0])) {
                    continue;
                }
                let mut piece = Piece::default();
                let mut stack = vec![(x0, z0)];
                seen[x0 + nx * z0] = true;
                while let Some((x, z)) = stack.pop() {
                    piece.add(self.center(self.index([x, y, z])));
                    for dz in -1i32..=1 {
                        for dx in -1i32..=1 {
                            let (a, b) = (x as i32 + dx, z as i32 + dz);
                            if a < 0 || b < 0 || a as usize >= nx || b as usize >= nz {
                                continue;
                            }
                            let (a, b) = (a as usize, b as usize);
                            if !seen[a + nx * b] && self.solid(self.index([a, y, b])) {
                                seen[a + nx * b] = true;
                                stack.push((a, b));
                            }
                        }
                    }
                }
                pieces.push(piece);
            }
        }
        pieces
    }

    fn row(&self, y: f32) -> usize {
        (((y - self.origin.y) / self.h) as usize).min(self.n[1] - 1)
    }

    /// Shortest distances inside the solid from `seeds` (m), unreachable cells infinite.
    fn geodesic(&self, seeds: &[usize]) -> Vec<f32> {
        let mut dist = vec![f32::INFINITY; self.cells.len()];
        let mut heap = BinaryHeap::new();
        for &s in seeds {
            dist[s] = 0.0;
            heap.push(Near(0.0, s));
        }
        while let Some(Near(d, k)) = heap.pop() {
            if d > dist[k] {
                continue;
            }
            for (m, len) in self.steps26(k) {
                if !self.solid(m) {
                    continue;
                }
                let nd = d + len * self.h;
                if nd < dist[m] {
                    dist[m] = nd;
                    heap.push(Near(nd, m));
                }
            }
        }
        dist
    }

    /// Solid cells along the segment `a → b` (the nearest solid cell when none is on it).
    fn cells_on(&self, a: Vec3, b: Vec3) -> Vec<usize> {
        let steps = (((b - a).length() / (0.5 * self.h)).ceil() as usize).max(1);
        let mut out: Vec<usize> = (0..=steps)
            .filter_map(|i| self.index_at(a.lerp(b, i as f32 / steps as f32)))
            .filter(|&k| self.solid(k))
            .collect();
        out.sort_unstable();
        out.dedup();
        if out.is_empty()
            && let Some(k) = self.nearest_solid(a.lerp(b, 0.5))
        {
            out.push(k);
        }
        out
    }

    fn nearest_solid(&self, p: Vec3) -> Option<usize> {
        let mut best: Option<(f32, usize)> = None;
        for k in 0..self.cells.len() {
            if self.solid(k) {
                let d = self.center(k).distance_squared(p);
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, k));
                }
            }
        }
        best.map(|(_, k)| k)
    }
}

/// A heap entry, nearest first.
#[derive(PartialEq)]
struct Near(f32, usize);
impl Eq for Near {}
impl PartialOrd for Near {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Near {
    fn cmp(&self, other: &Self) -> Ordering {
        other.0.total_cmp(&self.0).then(other.1.cmp(&self.1))
    }
}

/// A connected piece of a layer.
#[derive(Debug, Clone, Default)]
struct Piece {
    sum: Vec3,
    count: usize,
    lo: Vec3,
    hi: Vec3,
}

impl Piece {
    fn add(&mut self, p: Vec3) {
        if self.count == 0 {
            self.lo = p;
            self.hi = p;
        }
        self.sum += p;
        self.count += 1;
        self.lo = self.lo.min(p);
        self.hi = self.hi.max(p);
    }

    fn centroid(&self) -> Vec3 {
        self.sum / self.count.max(1) as f32
    }

    fn holds(&self, p: Vec3, margin: f32) -> bool {
        p.x >= self.lo.x - margin
            && p.x <= self.hi.x + margin
            && p.z >= self.lo.z - margin
            && p.z <= self.hi.z + margin
    }
}

// --------------------------------------------------------------------------------- joints

/// Where a person's joints are, found from the shape of its body (model space, facing −Z,
/// +X its right; index 0 the left side).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Joints {
    pub hips: Vec3,
    pub spine: Vec3,
    pub chest: Vec3,
    pub neck: Vec3,
    pub head: Vec3,
    pub top: Vec3,
    pub clavicle: [Vec3; 2],
    pub shoulder: [Vec3; 2],
    pub elbow: [Vec3; 2],
    pub wrist: [Vec3; 2],
    pub fingertip: [Vec3; 2],
    pub hip: [Vec3; 2],
    pub knee: [Vec3; 2],
    pub ankle: [Vec3; 2],
    pub ball: [Vec3; 2],
    pub toe_tip: [Vec3; 2],
}

/// Hand, forearm and upper arm as shares of standing height (Drillis and Contini).
const HAND: f32 = 0.108;
const FOREARM: f32 = 0.146;
const UPPER_ARM: f32 = 0.186;

fn find_joints(s: &Solid, height: f32, ground: f32) -> Joints {
    let h = height;
    let at = |f: f32| ground + f * h;
    // The legs, followed up from the feet until they join.
    let mut legs: [Vec<(f32, Vec3)>; 2] = [Vec::new(), Vec::new()];
    let mut crotch = at(0.47);
    let start = s.row(at(0.04));
    let first = s.layer(start);
    let mut track: [Option<Vec3>; 2] = [0, 1].map(|side| {
        first
            .iter()
            .filter(|p| (p.centroid().x < 0.0) == (side == 0))
            .max_by_key(|p| p.count)
            .map(Piece::centroid)
    });
    for row in start..s.row(at(0.62)) {
        let pieces = s.layer(row);
        let y = s.center(s.index([0, row, 0])).y;
        let found: [Option<usize>; 2] = [0, 1].map(|side| {
            let prev = track[side]?;
            pieces
                .iter()
                .enumerate()
                .filter(|(_, p)| p.holds(prev, 0.03 * h))
                .min_by(|a, b| {
                    a.1.centroid()
                        .distance(prev)
                        .total_cmp(&b.1.centroid().distance(prev))
                })
                .map(|(i, _)| i)
        });
        match found {
            [Some(a), Some(b)] if a != b => {
                for (side, i) in [(0, a), (1, b)] {
                    let c = pieces[i].centroid();
                    legs[side].push((y, c));
                    track[side] = Some(c);
                }
            }
            [Some(a), Some(_)] => {
                // Joined: the crotch (or a skirt; then the legs are the halves below).
                crotch = y;
                if y < at(0.36) {
                    crotch = at(0.47);
                    let _ = a;
                }
                break;
            }
            _ => break,
        }
    }
    let leg_at = |side: usize, y: f32| -> Vec3 {
        let l = &legs[side];
        let found = l
            .iter()
            .min_by(|a, b| (a.0 - y).abs().total_cmp(&(b.0 - y).abs()))
            .map(|x| x.1);
        let fallback = Vec3::new([-0.055, 0.055][side] * h, y, 0.0);
        let mut p = found.unwrap_or(fallback);
        if (p.y - y).abs() > 0.05 * h {
            // Past the tracked legs (a skirt): the side's half of the slice.
            p = half_slice(s, y, side).unwrap_or(fallback);
        }
        Vec3::new(p.x, y, p.z)
    };
    // Thighs that touch join below the crotch, so the hip joints sit at least at their usual
    // height (about half the standing height; 0.49 to 0.53 in our scans) and above where the legs joined.
    let hip_y = (crotch + 0.05 * h).clamp(at(0.51), at(0.58));
    let ankle_y = at(0.045);
    let knee_y = ankle_y + 0.5 * (hip_y - ankle_y);
    let mut hip = [Vec3::ZERO; 2];
    let mut knee = [Vec3::ZERO; 2];
    let mut ankle = [Vec3::ZERO; 2];
    let mut ball = [Vec3::ZERO; 2];
    let mut toe_tip = [Vec3::ZERO; 2];
    for side in 0..2 {
        let thigh = leg_at(side, crotch - 0.04 * h);
        hip[side] = Vec3::new(thigh.x, hip_y, thigh.z);
        knee[side] = leg_at(side, knee_y);
        let shin = leg_at(side, at(0.08));
        ankle[side] = Vec3::new(shin.x, ankle_y, shin.z);
        // The foot: its front at the sole, the ball a quarter of the way back.
        let sole = s.layer(s.row(at(0.012)));
        let foot = sole
            .iter()
            .filter(|p| p.holds(ankle[side], 0.06 * h))
            .max_by_key(|p| p.count);
        let (front, back) = foot
            .map_or((ankle[side].z - 0.08 * h, ankle[side].z + 0.03 * h), |p| {
                (p.lo.z, p.hi.z)
            });
        ball[side] = Vec3::new(ankle[side].x, at(0.015), front + 0.27 * (back - front));
        toe_tip[side] = Vec3::new(ankle[side].x, at(0.012), front);
    }
    let hips = Vec3::new(
        0.5 * (hip[0].x + hip[1].x),
        hip_y,
        0.5 * (hip[0].z + hip[1].z),
    );
    // The neck: the narrowest middle slice between the shoulders and the head.
    let column = |y: f32| -> (usize, Vec3) {
        let row = s.row(y);
        let (mut n, mut sum) = (0, Vec3::ZERO);
        for x in 0..s.n[0] {
            for z in 0..s.n[2] {
                let k = s.index([x, row, z]);
                let c = s.center(k);
                if s.solid(k) && (c.x - hips.x).abs() < 0.075 * h {
                    n += 1;
                    sum += c;
                }
            }
        }
        (n, if n > 0 { sum / n as f32 } else { hips })
    };
    let mut neck_y = at(0.86);
    let mut narrowest = usize::MAX;
    let mut y = at(0.8);
    while y < at(0.93) {
        let (n, _) = column(y);
        if n > 0 && n < narrowest {
            narrowest = n;
            neck_y = y;
        }
        y += s.h;
    }
    let mid = |y: f32| {
        let c = column(y).1;
        Vec3::new(hips.x, y, c.z)
    };
    let neck = mid(neck_y - 0.035 * h);
    let head = mid(neck_y + 0.02 * h);
    let top = Vec3::new(hips.x, ground + h, head.z);
    let spine = mid(hips.y + 0.23 * (neck.y - hips.y));
    let chest = mid(hips.y + 0.58 * (neck.y - hips.y));
    // The arms, followed in from the fingertips.
    let mut clavicle = [Vec3::ZERO; 2];
    let mut shoulder = [Vec3::ZERO; 2];
    let mut elbow = [Vec3::ZERO; 2];
    let mut wrist = [Vec3::ZERO; 2];
    let mut fingertip = [Vec3::ZERO; 2];
    for side in 0..2 {
        let sx = [-1.0, 1.0][side];
        let guess = Vec3::new(hips.x + sx * 0.12 * h, neck.y - 0.01 * h, chest.z);
        let tip = (0..s.cells.len())
            .filter(|&k| s.solid(k))
            .map(|k| s.center(k))
            .filter(|c| c.y > at(0.35) && (c.x - hips.x) * sx > 0.0)
            .max_by(|a, b| ((a.x - hips.x) * sx).total_cmp(&((b.x - hips.x) * sx)))
            .unwrap_or(guess + Vec3::new(sx * 0.3 * h, -0.2 * h, 0.0));
        let reach = (HAND + FOREARM + UPPER_ARM) * h;
        let mut path = follow_arm(s, tip, guess, reach);
        // The outermost point can be a knuckle or the thumb of a hand hanging curled: the
        // fingertip is the furthest point of the hand along its own line.
        let hand_dir = (tip - point_along(&path, HAND * h)).normalize_or(Vec3::NEG_Y);
        let tip = (0..s.cells.len())
            .filter(|&k| s.solid(k))
            .map(|k| s.center(k))
            .filter(|c| c.distance(tip) < 0.6 * HAND * h)
            .max_by(|a, b| {
                (*a - tip)
                    .dot(hand_dir)
                    .total_cmp(&(*b - tip).dot(hand_dir))
            })
            .unwrap_or(tip);
        if tip.distance(path[0]) > s.h {
            path = follow_arm(s, tip, guess, reach);
        }
        let along = |len: f32| point_along(&path, len);
        let at_wrist = wrist_along(s, &path, h);
        fingertip[side] = tip;
        wrist[side] = along(at_wrist);
        elbow[side] = along(at_wrist + FOREARM * h);
        let mut sh = along((HAND + FOREARM + UPPER_ARM) * h);
        // The path runs through the middle of the shoulder's flesh, which the trapezius and
        // deltoid lift above the joint.
        sh.y -= 0.025 * h;
        // Not inside the neck: at least a shoulder's width out.
        if (sh.x - hips.x) * sx < 0.08 * h {
            sh.x = hips.x + sx * 0.08 * h;
        }
        shoulder[side] = sh;
        clavicle[side] = Vec3::new(hips.x + sx * 0.015 * h, sh.y, chest.z);
    }
    Joints {
        hips,
        spine,
        chest,
        neck,
        head,
        top,
        clavicle,
        shoulder,
        elbow,
        wrist,
        fingertip,
        hip,
        knee,
        ankle,
        ball,
        toe_tip,
    }
}

/// The centre of the solid on one side's half of layer `y` (for legs inside a skirt).
fn half_slice(s: &Solid, y: f32, side: usize) -> Option<Vec3> {
    let pieces = s.layer(s.row(y));
    let body = pieces.iter().max_by_key(|p| p.count)?;
    let mid = body.centroid().x;
    let row = s.row(y);
    let (mut n, mut sum) = (0, Vec3::ZERO);
    for x in 0..s.n[0] {
        for z in 0..s.n[2] {
            let k = s.index([x, row, z]);
            let c = s.center(k);
            if s.solid(k) && (c.x < mid) == (side == 0) && body.holds(c, 0.0) {
                n += 1;
                sum += c;
            }
        }
    }
    (n > 0).then(|| sum / n as f32)
}

/// How far along the arm's centre line `path` (from the fingertip) the wrist is (m): where
/// the arm, measured across, first narrows from the palm and thumb to the wrist's width (the
/// narrowest between half a hand and one and a half hands from the tip). The hand's usual
/// length where the line doesn't show it.
fn wrist_along(s: &Solid, path: &[Vec3], h: f32) -> f32 {
    let mut out = Vec::new();
    let mut d = 0.0;
    for w in path.windows(2) {
        d += (w[1] - w[0]).length();
        if d > 1.5 * HAND * h {
            break;
        }
        if d < 0.6 * HAND * h {
            continue;
        }
        let dir = (w[1] - w[0]).normalize_or(Vec3::X);
        let r = (0.07 * h / s.h).ceil() as i32;
        let c = ((w[1] - s.origin) / s.h).as_ivec3();
        let mut extent = 0.0f32;
        for dz in -r..=r {
            for dy in -r..=r {
                for dx in -r..=r {
                    let q = c + engine_core::math::IVec3::new(dx, dy, dz);
                    if q.min_element() < 0
                        || q.x as usize >= s.n[0]
                        || q.y as usize >= s.n[1]
                        || q.z as usize >= s.n[2]
                    {
                        continue;
                    }
                    let k = s.index([q.x as usize, q.y as usize, q.z as usize]);
                    if !s.solid(k) {
                        continue;
                    }
                    let x = s.center(k) - w[1];
                    let a = x.dot(dir);
                    let across = (x - dir * a).length();
                    if a.abs() <= 0.75 * s.h && across <= 0.06 * h {
                        extent = extent.max(across);
                    }
                }
            }
        }
        out.push((d, extent));
    }
    let Some(narrowest) = out.iter().map(|e| e.1).reduce(f32::min) else {
        return HAND * h;
    };
    out.iter()
        .find(|e| e.1 <= narrowest * 1.15)
        .map_or(HAND * h, |e| e.0)
}

/// The arm's centre line from the fingertip `tip` toward `shoulder` (a guess), `length` long:
/// step by step, each point the centre of the solid in a disc across the arm.
fn follow_arm(s: &Solid, tip: Vec3, shoulder: Vec3, length: f32) -> Vec<Vec3> {
    let mut path = vec![tip];
    let mut p = tip;
    let mut dir = (shoulder - tip).normalize_or(Vec3::NEG_X);
    let step = s.h * 1.5;
    let radius = 0.045 * length / (HAND + FOREARM + UPPER_ARM);
    let mut travelled = 0.0;
    while travelled < length * 1.05 {
        let ahead = p + dir * step;
        // The solid cells in the slab across the arm at `ahead`.
        let r = (radius / s.h).ceil() as i32 + 1;
        let c = ((ahead - s.origin) / s.h).as_ivec3();
        let (mut n, mut sum) = (0, Vec3::ZERO);
        for dz in -r..=r {
            for dy in -r..=r {
                for dx in -r..=r {
                    let q = c + engine_core::math::IVec3::new(dx, dy, dz);
                    if q.min_element() < 0
                        || q.x as usize >= s.n[0]
                        || q.y as usize >= s.n[1]
                        || q.z as usize >= s.n[2]
                    {
                        continue;
                    }
                    let k = s.index([q.x as usize, q.y as usize, q.z as usize]);
                    if !s.solid(k) {
                        continue;
                    }
                    let x = s.center(k) - ahead;
                    let along = x.dot(dir);
                    if along.abs() <= 0.5 * step && (x - dir * along).length() <= radius {
                        n += 1;
                        sum += s.center(k);
                    }
                }
            }
        }
        let next = if n > 0 {
            let centre = sum / n as f32;
            // Keep it in the slab: only the sideways shift counts.
            ahead + (centre - ahead) - dir * (centre - ahead).dot(dir)
        } else {
            ahead
        };
        travelled += (next - p).length();
        let turn = (next - p).normalize_or(dir);
        // Turn toward the arm's line slowly, and keep heading for the shoulder.
        dir = (dir * 0.6 + turn * 0.25 + (shoulder - next).normalize_or(dir) * 0.15)
            .normalize_or(dir);
        p = next;
        path.push(p);
    }
    path
}

/// The point `len` along a polyline.
fn point_along(path: &[Vec3], len: f32) -> Vec3 {
    let mut left = len;
    for w in path.windows(2) {
        let d = (w[1] - w[0]).length();
        if d >= left {
            return w[0].lerp(w[1], left / d.max(1e-6));
        }
        left -= d;
    }
    *path.last().expect("a path")
}

// --------------------------------------------------------------------------------- rigging

/// The Biped skeleton the rig binds to: (name, parent, where it starts, where its weight
/// segment ends).
fn rig_bones(j: &Joints, hands: &[HandShape; 2]) -> Vec<(String, Option<String>, Vec3, Vec3)> {
    let spine1 = j.spine.lerp(j.chest, 0.5);
    let mut out = vec![
        ("Bip01".into(), None, j.hips, j.hips),
        ("Bip01 Pelvis".into(), Some("Bip01".into()), j.hips, j.spine),
        (
            "Bip01 Spine".into(),
            Some("Bip01 Pelvis".into()),
            j.spine,
            spine1,
        ),
        (
            "Bip01 Spine1".into(),
            Some("Bip01 Spine".into()),
            spine1,
            j.chest,
        ),
        (
            "Bip01 Spine2".into(),
            Some("Bip01 Spine1".into()),
            j.chest,
            j.neck,
        ),
        (
            "Bip01 Neck".into(),
            Some("Bip01 Spine2".into()),
            j.neck,
            j.head,
        ),
        (
            "Bip01 Head".into(),
            Some("Bip01 Neck".into()),
            j.head,
            j.top,
        ),
    ];
    for (side, hand) in hands.iter().enumerate() {
        let b = |x: &str| format!("Bip01 {} {x}", biped_side(side));
        out.extend([
            (
                b("Clavicle"),
                Some("Bip01 Spine2".into()),
                j.clavicle[side],
                j.shoulder[side],
            ),
            (
                b("UpperArm"),
                Some(b("Clavicle")),
                j.shoulder[side],
                j.elbow[side],
            ),
            (
                b("Forearm"),
                Some(b("UpperArm")),
                j.elbow[side],
                j.wrist[side],
            ),
            (
                b("Hand"),
                Some(b("Forearm")),
                j.wrist[side],
                hand_frame(j, side).knuckles,
            ),
            (
                b("Thigh"),
                Some("Bip01 Pelvis".into()),
                j.hip[side],
                j.knee[side],
            ),
            (b("Calf"), Some(b("Thigh")), j.knee[side], j.ankle[side]),
            (b("Foot"), Some(b("Calf")), j.ankle[side], j.ball[side]),
            (b("Toe0"), Some(b("Foot")), j.ball[side], j.toe_tip[side]),
        ]);
        out.extend(fingers(j, side, hand));
    }
    out
}

/// A hand at rest: wrist, the length to the fingertips, the directions along it (`along`),
/// across it to the thumb's side (`thumb`) and out of the palm (`palm`), and the knuckles'
/// middle.
#[derive(Clone, Copy)]
struct HandFrame {
    wrist: Vec3,
    length: f32,
    along: Vec3,
    thumb: Vec3,
    palm: Vec3,
    knuckles: Vec3,
}

/// Where the knuckles are, as a share of the hand's length from the wrist.
const KNUCKLES: f32 = 0.52;

fn hand_frame(j: &Joints, side: usize) -> HandFrame {
    let wrist = j.wrist[side];
    let span = j.fingertip[side] - wrist;
    let length = span.length().max(1e-3);
    let along = span / length;
    // Palms face down in a T-pose and in toward the body in an A-pose: down, square to the
    // arm; straight in where the arm hangs straight down.
    let down = Vec3::NEG_Y - along * along.dot(Vec3::NEG_Y);
    let medial = Vec3::new(if side == 0 { 1.0 } else { -1.0 }, 0.0, 0.0);
    let palm = if down.length() > 0.3 {
        down.normalize()
    } else {
        (medial - along * along.dot(medial)).normalize_or(medial)
    };
    // The thumb is on the front (−Z) of a hand at rest.
    let front = Vec3::NEG_Z - along * along.dot(Vec3::NEG_Z);
    let thumb = (front - palm * palm.dot(front)).normalize_or(palm.cross(along));
    HandFrame {
        wrist,
        length,
        along,
        thumb,
        palm,
        knuckles: wrist + along * KNUCKLES * length,
    }
}

/// A hand as its voxels show it: how wide across the knuckles (m), and where its four
/// fingers cross a slice three quarters of the way to the tips, index first (each as its
/// offsets toward the thumb and out of the palm, m), when they show apart.
struct HandShape {
    width: f32,
    fingers: Option<[(f32, f32); 4]>,
    /// The digits found on the hand's surface ([`hand::Hand`]).
    traced: Option<hand::Hand>,
}

fn hand_shape(
    solid: &Solid,
    positions: &[Vec3],
    indices: &[u32],
    rep: &[u32],
    j: &Joints,
    side: usize,
) -> HandShape {
    let h = hand_frame(j, side);
    HandShape {
        width: hand_width(solid, &h),
        fingers: finger_slices(solid, &h),
        traced: hand::Hand::find(positions, indices, rep, &h),
    }
}

/// The fingers' crossings of slices across the hand (between 70 and 85% of its length):
/// the first slice that cuts four pieces, sorted from the thumb's side.
fn finger_slices(solid: &Solid, h: &HandFrame) -> Option<[(f32, f32); 4]> {
    let step = 0.5 * solid.h;
    let reach = (0.4 * h.length / step).ceil() as i32;
    let size = (2 * reach + 1) as usize;
    for t in [0.75, 0.7, 0.8, 0.85] {
        let centre = h.wrist + h.along * t * h.length;
        let at = |u: i32, v: i32| centre + h.thumb * (u as f32 * step) + h.palm * (v as f32 * step);
        let filled: Vec<bool> = (0..size * size)
            .map(|k| {
                let (u, v) = ((k % size) as i32 - reach, (k / size) as i32 - reach);
                solid.index_at(at(u, v)).is_some_and(|c| solid.solid(c))
            })
            .collect();
        let mut seen = vec![false; filled.len()];
        let mut pieces: Vec<(f32, f32, usize)> = Vec::new();
        for start in 0..filled.len() {
            if !filled[start] || seen[start] {
                continue;
            }
            let (mut su, mut sv, mut n) = (0.0, 0.0, 0usize);
            let mut stack = vec![start];
            seen[start] = true;
            while let Some(k) = stack.pop() {
                let (u, v) = ((k % size) as i32, (k / size) as i32);
                su += (u - reach) as f32 * step;
                sv += (v - reach) as f32 * step;
                n += 1;
                for (du, dv) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (a, b) = (u + du, v + dv);
                    if a < 0 || b < 0 || a >= size as i32 || b >= size as i32 {
                        continue;
                    }
                    let m = a as usize + b as usize * size;
                    if filled[m] && !seen[m] {
                        seen[m] = true;
                        stack.push(m);
                    }
                }
            }
            pieces.push((su / n as f32, sv / n as f32, n));
        }
        // Specks (a ring, a stray voxel) aren't fingers.
        let biggest = pieces.iter().map(|p| p.2).max().unwrap_or(0);
        pieces.retain(|p| p.2 * 6 >= biggest);
        if pieces.len() == 4 {
            pieces.sort_by(|a, b| b.0.total_cmp(&a.0));
            return Some(std::array::from_fn(|i| (pieces[i].0, pieces[i].1)));
        }
    }
    None
}

/// How wide a hand is across its knuckles (m), measured through the body's voxels; a share
/// of its length when the voxels don't show it (a mitten, a hand in a sleeve).
fn hand_width(solid: &Solid, h: &HandFrame) -> f32 {
    let reach = |dir: Vec3| {
        (1..200)
            .take_while(|&k| {
                solid
                    .index_at(h.knuckles + dir * k as f32 * solid.h)
                    .is_some_and(|c| solid.solid(c))
            })
            .count() as f32
            * solid.h
    };
    let w = reach(h.thumb) + reach(-h.thumb) + solid.h;
    w.clamp(0.3 * h.length, 0.6 * h.length)
}

/// Finger bones for a hand found by shape (Biped names: `Finger0` the thumb's three, then
/// index to little finger, each `FingerN`, `FingerN1`, `FingerN2`): laid out by a hand's
/// usual proportions across the width measured, so a hand closes on a grip even where the
/// mesh's fingers are joined.
fn fingers(
    j: &Joints,
    side: usize,
    shape: &HandShape,
) -> Vec<(String, Option<String>, Vec3, Vec3)> {
    let h = hand_frame(j, side);
    let width = shape.width;
    let b = |x: String| format!("Bip01 {} {x}", biped_side(side));
    let l = h.length;
    if let Some(traced) = &shape.traced {
        let mut out = Vec::new();
        for (f, joints) in traced.joints.iter().enumerate() {
            let mut parent = b("Hand".into());
            for k in 0..3 {
                let name = b(format!("Finger{f}{}", ["", "1", "2"][k]));
                out.push((name.clone(), Some(parent), joints[k], joints[k + 1]));
                parent = name;
            }
        }
        return out;
    }
    // Index to little: across from the thumb's side, knuckle (as a share of length from the
    // wrist), finger length; phalanges 45, 30 and 25% of a finger.
    let rows = [
        (0.32, KNUCKLES, 0.43),
        (0.1, KNUCKLES + 0.01, 0.47),
        (-0.12, KNUCKLES, 0.44),
        (-0.33, KNUCKLES - 0.04, 0.37),
    ];
    let mut out = Vec::new();
    let mut chain = |f: usize, base: Vec3, dir: Vec3, lengths: [f32; 3]| {
        let mut at = base;
        let mut parent = b("Hand".into());
        for (k, len) in lengths.into_iter().enumerate() {
            let name = b(format!("Finger{f}{}", ["", "1", "2"][k]));
            let end = at + dir * len;
            out.push((name.clone(), Some(parent), at, end));
            parent = name;
            at = end;
        }
    };
    // The thumb: from low on the palm's thumb side, out and forward over the palm.
    let thumb_dir = (h.along * 0.55 + h.thumb * 0.6 + h.palm * 0.35).normalize();
    chain(
        0,
        h.wrist + h.along * 0.1 * l + h.thumb * 0.22 * width + h.palm * 0.1 * width,
        thumb_dir,
        [0.25 * l, 0.18 * l, 0.15 * l],
    );
    for (f, (across, knuckle, len)) in rows.into_iter().enumerate() {
        let mut base = h.wrist + h.along * knuckle * l + h.thumb * across * width;
        let mut dir = h.along;
        // Where the fingers show apart, each runs from its knuckle (across where the finger
        // is) through where it crosses the slice.
        if let Some(seen) = shape.fingers {
            let (u, v) = seen[f];
            base = h.wrist + h.along * knuckle * l + h.thumb * u;
            let through = h.wrist + h.along * 0.75 * l + h.thumb * u + h.palm * v;
            dir = (through - base).normalize_or(h.along);
        }
        chain(
            f + 1,
            base,
            dir,
            [0.45 * len * l, 0.3 * len * l, 0.25 * len * l],
        );
    }
    out
}

/// Rig an unrigged person (see the module docs): its skeleton becomes a Biped fitted to the
/// joints found in its body, its mesh bound to it by geodesic voxel binding. The model must
/// stand facing −Z ([`facing`]) in a T- or A-pose. Returns the joints found.
pub fn humanoid(model: &mut ImportedModel) -> Result<Joints, String> {
    let mesh = &model.mesh;
    let positions: Vec<Vec3> = mesh.vertices.iter().map(|v| v.position).collect();
    if positions.len() < 100 {
        return Err("too few vertices to rig".into());
    }
    let (lo, hi) = bounds(&positions);
    let height = hi.y - lo.y;
    // About 160 cells up the body.
    let solid = Solid::new(&positions, &mesh.indices, height / 160.0);
    let joints = find_joints(&solid, height, lo.y);
    let rep = weld(mesh, height);
    let hands =
        [0, 1].map(|side| hand_shape(&solid, &positions, &mesh.indices, &rep, &joints, side));
    let bones = rig_bones(&joints, &hands);
    let skeleton = Skeleton::new(
        &model.skeleton.name,
        bones
            .iter()
            .map(|(name, parent, at, _)| {
                let from = parent
                    .as_ref()
                    .and_then(|p| bones.iter().find(|b| &b.0 == p))
                    .map_or(Vec3::ZERO, |b| b.2);
                BoneDef {
                    name: name.clone(),
                    parent: parent.clone(),
                    rest: Xf {
                        t: *at - from,
                        ..Xf::IDENTITY
                    },
                }
            })
            .collect(),
    )?;
    // Every bone but the root carries weight.
    let weighted: Vec<(usize, Vec3, Vec3)> = bones
        .iter()
        .enumerate()
        .skip(1)
        .map(|(i, b)| (i, b.2, b.3))
        .collect();
    let mut weights = bind(&solid, mesh, &weighted, height);
    // Each traced hand's digits on their own bones, its palm on the hand.
    for (side, shape) in hands.iter().enumerate() {
        let Some(traced) = &shape.traced else {
            continue;
        };
        let side = biped_side(side);
        let index_of = |name: &str| bones.iter().position(|b| b.0 == name).map(|i| i as u16);
        let Some(hand_bone) = index_of(&format!("Bip01 {side} Hand")) else {
            continue;
        };
        let slot = |k: usize| -> Option<u16> {
            if k == 0 {
                Some(hand_bone)
            } else {
                let (d, p) = ((k - 1) / 3, (k - 1) % 3);
                index_of(&format!("Bip01 {side} Finger{d}{}", ["", "1", "2"][p]))
            }
        };
        let in_hand = |j: u16| {
            bones[j as usize].0 == format!("Bip01 {side} Hand")
                || bones[j as usize]
                    .0
                    .starts_with(&format!("Bip01 {side} Finger"))
        };
        let mut set: HashMap<u32, ([u16; 4], [f32; 4])> = HashMap::new();
        for (v, w) in traced.weights(&positions) {
            let (j0, w0) = weights[v as usize];
            let digit = w.iter().any(|x| x.0 != 0);
            let mut all: Vec<(u16, f32)> = Vec::new();
            if digit {
                for (k, x) in w {
                    if let Some(b) = slot(k) {
                        all.push((b, x));
                    }
                }
            } else {
                // The palm keeps its share of the forearm; the rest is the hand's.
                let share: f32 = (0..4).filter(|&k| in_hand(j0[k])).map(|k| w0[k]).sum();
                all.extend(
                    (0..4)
                        .filter(|&k| w0[k] > 0.0 && !in_hand(j0[k]))
                        .map(|k| (j0[k], w0[k])),
                );
                all.push((hand_bone, share));
            }
            all.sort_by(|a, b| b.1.total_cmp(&a.1));
            all.truncate(4);
            let total: f32 = all.iter().map(|x| x.1).sum::<f32>().max(1e-6);
            let mut joints = [hand_bone, 0, 0, 0];
            let mut ws = [0.0f32; 4];
            for (k, (b, x)) in all.into_iter().enumerate() {
                joints[k] = b;
                ws[k] = x / total;
            }
            set.insert(v, (joints, ws));
        }
        let finger = |j: u16| {
            bones[j as usize]
                .0
                .starts_with(&format!("Bip01 {side} Finger"))
        };
        for (i, w) in weights.iter_mut().enumerate() {
            if let Some(x) = set.get(&rep[i]) {
                *w = *x;
            } else {
                // Skin off the traced hand (the wrist, a cuff) follows the hand, not a finger
                // the voxels happened to reach.
                if !(0..4).any(|k| w.1[k] > 0.0 && finger(w.0[k])) {
                    continue;
                }
                let mut merged: Vec<(u16, f32)> = Vec::new();
                for k in 0..4 {
                    let j = if finger(w.0[k]) { hand_bone } else { w.0[k] };
                    match merged.iter_mut().find(|e| e.0 == j) {
                        Some(e) => e.1 += w.1[k],
                        None => merged.push((j, w.1[k])),
                    }
                }
                *w = ([hand_bone, 0, 0, 0], [0.0; 4]);
                for (k, (j, x)) in merged.into_iter().enumerate() {
                    w.0[k] = j;
                    w.1[k] = x;
                }
            }
        }
    }
    let mut mesh = std::mem::take(&mut model.mesh);
    mesh.joints = bones.iter().map(|b| b.0.clone()).collect();
    mesh.inverse_bind = skeleton
        .rest_model
        .iter()
        .map(|x| x.inverse().to_mat4())
        .collect();
    for (v, w) in mesh.vertices.iter_mut().zip(weights) {
        v.joints = w.0;
        v.weights = w.1;
    }
    model.mesh = mesh;
    model.skeleton = skeleton;
    model.clips.clear();
    model.clip_info.clear();
    Ok(joints)
}

/// Geodesic voxel binding: each vertex's four strongest bones and their weights.
fn bind(
    solid: &Solid,
    mesh: &SkinnedMesh,
    bones: &[(usize, Vec3, Vec3)],
    height: f32,
) -> Vec<([u16; 4], [f32; 4])> {
    let w = bind_dense(solid, mesh, bones, height);
    bind_finish(mesh, bones, height, w)
}

/// [`bind`]'s first half: every vertex's weight for every bone (`n × bones`, each vertex's
/// summing to one), before smoothing.
fn bind_dense(
    solid: &Solid,
    mesh: &SkinnedMesh,
    bones: &[(usize, Vec3, Vec3)],
    height: f32,
) -> Vec<f32> {
    let fields: Vec<Vec<f32>> = bones
        .iter()
        .map(|(_, a, b)| solid.geodesic(&solid.cells_on(*a, *b)))
        .collect();
    let n = mesh.vertices.len();
    let nb = bones.len();
    // Weight falloff on distance as a share of height (Dionne and de Lasa's, alpha 0.5).
    let falloff = |d: f32| {
        let d = d / height + 0.004;
        let x = 0.5 * d + 0.5 * d * d;
        1.0 / (x * x)
    };
    let mut w = vec![0.0f32; n * nb];
    for (i, v) in mesh.vertices.iter().enumerate() {
        let cell = solid
            .index_at(v.position)
            .filter(|&k| solid.solid(k))
            .or_else(|| {
                // A vertex just off the voxels: the nearest solid neighbour.
                let k = solid.index_at(v.position)?;
                solid.neighbors26(k).find(|&m| solid.solid(m))
            });
        let reach: Option<Vec<f32>> = cell.and_then(|k| {
            let d: Vec<f32> = fields.iter().map(|f| f[k]).collect();
            d.iter().any(|x| x.is_finite()).then_some(d)
        });
        let d = reach.unwrap_or_else(|| {
            // A separate piece: straight-line distance to each bone.
            bones
                .iter()
                .map(|(_, a, b)| segment_distance(v.position, *a, *b))
                .collect()
        });
        for (b, dist) in d.iter().enumerate() {
            w[i * nb + b] = if dist.is_finite() {
                falloff(*dist)
            } else {
                0.0
            };
        }
        let total: f32 = w[i * nb..(i + 1) * nb].iter().sum();
        if total > 0.0 {
            for x in &mut w[i * nb..(i + 1) * nb] {
                *x /= total;
            }
        }
    }
    w
}

/// [`bind`]'s second half: smooth dense weights over the mesh and keep each vertex's four
/// strongest bones.
fn bind_finish(
    mesh: &SkinnedMesh,
    bones: &[(usize, Vec3, Vec3)],
    height: f32,
    mut w: Vec<f32>,
) -> Vec<([u16; 4], [f32; 4])> {
    let n = mesh.vertices.len();
    let nb = bones.len();
    // Smooth across the mesh's edges twice. Vertices at the same place (split for a UV seam,
    // a hard edge or a flat-shaded face) are welded first, so they share one set of edges and
    // end with the same weights: else the surface tears open along every seam as it bends.
    let rep = weld(mesh, height);
    let mut neighbors: Vec<Vec<u32>> = vec![Vec::new(); n];
    for t in mesh.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (rep[t[k] as usize], rep[t[(k + 1) % 3] as usize]);
            if a != b {
                neighbors[a as usize].push(b);
                neighbors[b as usize].push(a);
            }
        }
    }
    for _ in 0..2 {
        let prev = w.clone();
        for i in 0..n {
            if neighbors[i].is_empty() {
                continue;
            }
            let k = neighbors[i].len() as f32;
            for b in 0..nb {
                let avg: f32 = neighbors[i]
                    .iter()
                    .map(|&j| prev[j as usize * nb + b])
                    .sum::<f32>()
                    / k;
                w[i * nb + b] = 0.5 * prev[i * nb + b] + 0.5 * avg;
            }
        }
    }
    for (i, &r) in rep.iter().enumerate() {
        let r = r as usize;
        if r != i {
            w.copy_within(r * nb..(r + 1) * nb, i * nb);
        }
    }
    (0..n)
        .map(|i| {
            let mut order: Vec<usize> = (0..nb).collect();
            order.sort_by(|&a, &b| w[i * nb + b].total_cmp(&w[i * nb + a]));
            let mut joints = [0u16; 4];
            let mut weights = [0.0f32; 4];
            for k in 0..4.min(nb) {
                joints[k] = bones[order[k]].0 as u16;
                weights[k] = w[i * nb + order[k]];
            }
            let total: f32 = weights.iter().sum();
            if total > 0.0 {
                for x in &mut weights {
                    *x /= total;
                }
            } else {
                joints = [bones[0].0 as u16, 0, 0, 0];
                weights = [1.0, 0.0, 0.0, 0.0];
            }
            (joints, weights)
        })
        .collect()
}

/// For each vertex, the first vertex at the same place (to a 100,000th of `height`).
fn weld(mesh: &SkinnedMesh, height: f32) -> Vec<u32> {
    let q = 1e5 / height.max(1e-6);
    let mut first = HashMap::new();
    mesh.vertices
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let key = (v.position * q).round().as_ivec3().to_array();
            *first.entry(key).or_insert(i as u32)
        })
        .collect()
}

fn segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bone_names_of_every_common_rig_read_as_the_same_body_parts() {
        for (name, side, role) in [
            ("mixamorig:LeftForeArm", Some(0), Role::Forearm),
            ("mixamorig1:RightUpLeg", Some(1), Role::Thigh),
            ("mixamorig:LeftLeg", Some(0), Role::Calf),
            ("mixamorig:LeftArm", Some(0), Role::UpperArm),
            ("mixamorig:LeftShoulder", Some(0), Role::Clavicle),
            ("mixamorig:LeftHandIndex2", Some(0), Role::Finger(1, 1)),
            ("mixamorig:LeftToeBase", Some(0), Role::Toe),
            ("L_Upperarm", Some(0), Role::UpperArm),
            ("L_Thigh", Some(0), Role::Thigh),
            ("L_Calf", Some(0), Role::Calf),
            ("Hip", None, Role::Hips),
            ("Waist", None, Role::Spine),
            ("Spine01", None, Role::Spine),
            ("upperarm_l", Some(0), Role::UpperArm),
            ("lowerarm_r", Some(1), Role::Forearm),
            ("thigh_r", Some(1), Role::Thigh),
            ("calf_l", Some(0), Role::Calf),
            ("ball_l", Some(0), Role::Toe),
            ("index_02_r", Some(1), Role::Finger(1, 1)),
            ("upperarm_twist_01_l", Some(0), Role::Other),
            ("J_Bip_L_LowerArm", Some(0), Role::Forearm),
            ("leftUpperLeg", Some(0), Role::Thigh),
            ("rightLittleDistal", Some(1), Role::Finger(4, 2)),
            ("UpperArm.L", Some(0), Role::UpperArm),
            ("Head", None, Role::Head),
            ("HeadTop_End", None, Role::Other),
            ("pelvis", None, Role::Hips),
        ] {
            assert_eq!(classify(name), (side, role), "{name}");
        }
    }

    /// Joints found on a body against its own rig's: (name, found, true) per joint.
    fn compare(j: &Joints, at: &dyn Fn(&str) -> Vec3) -> Vec<(String, Vec3, Vec3)> {
        let mut out = vec![
            ("hips".to_string(), j.hips, at("hips")),
            ("neck".into(), j.neck, at("neck")),
            ("head".into(), j.head, at("head")),
        ];
        for (side, s) in [(0, "l"), (1, "r")] {
            for (name, p) in [
                ("shoulder", j.shoulder[side]),
                ("elbow", j.elbow[side]),
                ("wrist", j.wrist[side]),
                ("hip", j.hip[side]),
                ("knee", j.knee[side]),
                ("ankle", j.ankle[side]),
            ] {
                let n = format!("{name}_{s}");
                out.push((n.clone(), p, at(&n)));
            }
        }
        out
    }

    fn model_of(mesh: SkinnedMesh) -> ImportedModel {
        ImportedModel {
            skeleton: Skeleton::new("body", vec![BoneDef::new("root", None, Vec3::ZERO)])
                .expect("skeleton"),
            mesh,
            materials: Vec::new(),
            images: Vec::new(),
            clips: Vec::new(),
            clip_info: Vec::new(),
            unit_scale: 1.0,
        }
    }

    fn report(what: &str, rows: &[(String, Vec3, Vec3)], height: f32) -> f32 {
        let mut worst = 0.0f32;
        for (name, found, truth) in rows {
            let e = found.distance(*truth) / height;
            worst = worst.max(e);
            println!(
                "{what} {name:>10}: found {found:6.3?} true {truth:6.3?}  off {:.1}% of height",
                e * 100.0
            );
        }
        worst
    }

    #[test]
    fn the_auto_rigger_finds_the_joints_of_the_generated_humanoid() {
        use crate::build::humanoid as h;
        let s = h::skeleton();
        let mesh = h::mesh(h::Outfit::Shirt);
        let height = {
            let (lo, hi) = bounds(&mesh.vertices.iter().map(|v| v.position).collect::<Vec<_>>());
            hi.y - lo.y
        };
        let mut model = model_of(mesh);
        let j = humanoid(&mut model).expect("rigged");
        let name = |n: &str| match n {
            "hips" => "hips".to_string(),
            "shoulder_l" => h::UPPER_ARM[0].into(),
            "shoulder_r" => h::UPPER_ARM[1].into(),
            "elbow_l" => h::LOWER_ARM[0].into(),
            "elbow_r" => h::LOWER_ARM[1].into(),
            "wrist_l" => h::HAND[0].into(),
            "wrist_r" => h::HAND[1].into(),
            "hip_l" => h::UPPER_LEG[0].into(),
            "hip_r" => h::UPPER_LEG[1].into(),
            "knee_l" => h::LOWER_LEG[0].into(),
            "knee_r" => h::LOWER_LEG[1].into(),
            "ankle_l" => h::FOOT[0].into(),
            "ankle_r" => h::FOOT[1].into(),
            n => n.into(),
        };
        let at = |n: &str| s.rest_model[s.bone(&name(n))].t;
        let worst = report("generated", &compare(&j, &at), height);
        assert!(
            worst < 0.05,
            "a joint is {:.1}% of the height off",
            worst * 100.0
        );
        // Every vertex is weighted, mostly to a bone near it.
        assert!(
            model
                .mesh
                .vertices
                .iter()
                .all(|v| (v.weights.iter().sum::<f32>() - 1.0).abs() < 1e-3)
        );
    }

    #[test]
    fn the_auto_rigger_finds_the_joints_of_the_scanned_people() {
        for person in ["athlete", "walker", "lifter", "reacher"] {
            let Some(path) = crate::demo::fetched_path(&format!("anim/characters/{person}.glb"))
            else {
                continue;
            };
            let bytes = std::fs::read(&path).expect("read");
            let base = std::path::Path::new(&path).parent();
            let truth =
                crate::import::import_gltf(&bytes, base, &crate::import::ImportOptions::default())
                    .expect("import");
            let s = truth.skeleton.clone();
            let height = {
                let p: Vec<Vec3> = truth.mesh.vertices.iter().map(|v| v.position).collect();
                let (lo, hi) = bounds(&p);
                hi.y - lo.y
            };
            let mut model = truth;
            let j = humanoid(&mut model).expect("rigged");
            let biped = |n: &str| -> String {
                let (base, side) = match n.rsplit_once('_') {
                    Some((b, "l")) => (b, "L "),
                    Some((b, "r")) => (b, "R "),
                    _ => (n, ""),
                };
                let bone = match base {
                    "hips" => "Pelvis",
                    "neck" => "Neck",
                    "head" => "Head",
                    "shoulder" => "UpperArm",
                    "elbow" => "Forearm",
                    "wrist" => "Hand",
                    "hip" => "Thigh",
                    "knee" => "Calf",
                    "ankle" => "Foot",
                    b => b,
                };
                format!("Bip01 {side}{bone}")
            };
            let at = |n: &str| s.rest_model[s.bone(&biped(n))].t;
            let worst = report(person, &compare(&j, &at), height);
            assert!(
                worst < 0.05,
                "{person}: a joint is {:.1}% of the height off",
                worst * 100.0
            );
        }
    }

    /// A rig to write into a test file: bones (name, parent, local translation and rotation),
    /// inverse binds and per-vertex joints and weights.
    struct FileRig {
        names: Vec<String>,
        parents: Vec<Option<usize>>,
        rest: Vec<(Vec3, engine_core::math::Quat)>,
        inverse_bind: Vec<engine_core::math::Mat4>,
        joints: Vec<[u16; 4]>,
        weights: Vec<[f32; 4]>,
    }

    /// A minimal GLB: one mesh, skinned to `rig` if given.
    fn glb(positions: &[Vec3], indices: &[u32], rig: Option<&FileRig>) -> Vec<u8> {
        use serde_json::{Value, json};
        let mut bin: Vec<u8> = Vec::new();
        let mut views: Vec<Value> = Vec::new();
        let mut accessors: Vec<Value> = Vec::new();
        let mut add = |bytes: &[u8], accessor: Value, bin: &mut Vec<u8>| -> usize {
            while !bin.len().is_multiple_of(4) {
                bin.push(0);
            }
            views.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len()}));
            bin.extend_from_slice(bytes);
            let mut a = accessor;
            a["bufferView"] = json!(views.len() - 1);
            accessors.push(a);
            accessors.len() - 1
        };
        let f32s = |v: &[f32]| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() };
        let (lo, hi) = bounds(positions);
        let flat: Vec<f32> = positions.iter().flat_map(|p| p.to_array()).collect();
        let pos = add(
            &f32s(&flat),
            json!({"componentType": 5126, "count": positions.len(), "type": "VEC3",
                   "min": lo.to_array(), "max": hi.to_array()}),
            &mut bin,
        );
        let idx_bytes: Vec<u8> = indices.iter().flat_map(|x| x.to_le_bytes()).collect();
        let idx = add(
            &idx_bytes,
            json!({"componentType": 5125, "count": indices.len(), "type": "SCALAR"}),
            &mut bin,
        );
        let mut attributes = json!({"POSITION": pos});
        let mut nodes: Vec<Value> = Vec::new();
        let mut skins: Vec<Value> = Vec::new();
        let mut roots: Vec<usize> = Vec::new();
        if let Some(r) = rig {
            let j: Vec<u8> = r
                .joints
                .iter()
                .flat_map(|x| x.iter().flat_map(|k| k.to_le_bytes()))
                .collect();
            attributes["JOINTS_0"] = json!(add(
                &j,
                json!({"componentType": 5123, "count": r.joints.len(), "type": "VEC4"}),
                &mut bin
            ));
            let w: Vec<f32> = r.weights.iter().flat_map(|x| *x).collect();
            attributes["WEIGHTS_0"] = json!(add(
                &f32s(&w),
                json!({"componentType": 5126, "count": r.weights.len(), "type": "VEC4"}),
                &mut bin
            ));
            let m: Vec<f32> = r
                .inverse_bind
                .iter()
                .flat_map(|m| m.to_cols_array())
                .collect();
            let ibm = add(
                &f32s(&m),
                json!({"componentType": 5126, "count": r.inverse_bind.len(), "type": "MAT4"}),
                &mut bin,
            );
            for (b, name) in r.names.iter().enumerate() {
                let (t, q) = r.rest[b];
                let children: Vec<usize> = (0..r.names.len())
                    .filter(|&c| r.parents[c] == Some(b))
                    .collect();
                let mut node = json!({"name": name, "translation": t.to_array(),
                                      "rotation": q.to_array()});
                if !children.is_empty() {
                    node["children"] = json!(children);
                }
                nodes.push(node);
                if r.parents[b].is_none() {
                    roots.push(b);
                }
            }
            skins.push(json!({"joints": (0..r.names.len()).collect::<Vec<_>>(),
                              "inverseBindMatrices": ibm}));
        }
        let mut mesh_node = json!({"name": "body", "mesh": 0});
        if rig.is_some() {
            mesh_node["skin"] = json!(0);
        }
        nodes.push(mesh_node);
        roots.push(nodes.len() - 1);
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let mut doc = json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": roots}],
            "nodes": nodes,
            "meshes": [{"primitives": [{"attributes": attributes, "indices": idx}]}],
            "buffers": [{"byteLength": bin.len()}],
            "bufferViews": views,
            "accessors": accessors,
        });
        if !skins.is_empty() {
            doc["skins"] = json!(skins);
        }
        let mut text = serde_json::to_vec(&doc).expect("json");
        while !text.len().is_multiple_of(4) {
            text.push(b' ');
        }
        let total = 12 + 8 + text.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(text.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&text);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
        out
    }

    /// The vertices of a character's mesh, skinned with its logic skeleton in `pose` (local
    /// transforms of the logic bones).
    fn skinned(c: &crate::character::HumanCharacter, pose: &[Xf]) -> Vec<Vec3> {
        let r = crate::retarget::Retargeter::new(&c.logic, c.target.clone(), &c.map)
            .expect("retargeter");
        let mut model = Vec::new();
        c.logic.to_model(pose, &mut model);
        let mut target = Vec::new();
        r.apply(&model, &[], &mut target);
        let joint: Vec<engine_core::math::Mat4> = c
            .mesh
            .joints
            .iter()
            .zip(&c.mesh.inverse_bind)
            .map(|(name, ib)| target[c.target.bone(name)].to_mat4() * *ib)
            .collect();
        c.mesh
            .vertices
            .iter()
            .map(|v| {
                (0..4)
                    .map(|k| {
                        joint[v.joints[k] as usize].transform_point3(v.position) * v.weights[k]
                    })
                    .sum()
            })
            .collect()
    }

    /// Bend the left knee a right angle: the left foot swings back and up, the right stays.
    fn check_knee_bend(c: &crate::character::HumanCharacter, what: &str) {
        use crate::build::humanoid as h;
        let rest = c.logic.rest.to_vec();
        let mut bent = rest.clone();
        let knee = c.logic.bone(h::LOWER_LEG[0]);
        bent[knee].r = engine_core::math::Quat::from_rotation_x(90f32.to_radians()) * bent[knee].r;
        let (a, b) = (skinned(c, &rest), skinned(c, &bent));
        let height = {
            let (lo, hi) = bounds(&a);
            hi.y - lo.y
        };
        let feet = |side: f32| -> Vec<usize> {
            (0..a.len())
                .filter(|&i| a[i].y < 0.06 * height && a[i].x * side > 0.0)
                .collect()
        };
        let moved = |idx: &[usize]| {
            idx.iter().map(|&i| a[i].distance(b[i])).sum::<f32>() / idx.len().max(1) as f32
        };
        let (left, right) = (moved(&feet(-1.0)), moved(&feet(1.0)));
        println!("{what}: left foot moved {left:.3} m, right {right:.3} m");
        assert!(
            left > 0.25 * height * 0.5,
            "{what}: the left foot moved only {left} m"
        );
        assert!(
            right < 0.01 * height,
            "{what}: the right foot moved {right} m"
        );
    }

    #[test]
    fn an_unrigged_generated_person_turned_any_way_imports_rigged_facing_forward() {
        use crate::build::humanoid as h;
        let mesh = h::mesh(h::Outfit::Shirt);
        // As a generator might export it: no bones, facing +X (Tripo's default), 2.2 units.
        let turn = engine_core::math::Quat::from_rotation_y(-90f32.to_radians());
        let positions: Vec<Vec3> = mesh
            .vertices
            .iter()
            .map(|v| turn * v.position * 1.2)
            .collect();
        let bytes = glb(&positions, &mesh.indices, None);
        let (model, native) =
            crate::character::import_person(&bytes, None, "generated", None).expect("import");
        assert!(!native);
        let s = &model.skeleton;
        let at = |b: &str| s.rest_model[s.bone(b)].t;
        let p: Vec<Vec3> = model.mesh.vertices.iter().map(|v| v.position).collect();
        let (lo, hi) = bounds(&p);
        let tall = hi.y - lo.y;
        assert!(
            (tall - crate::character::GENERATED_HEIGHT).abs() < 0.12,
            "{tall} m tall"
        );
        assert!(at("Bip01 L UpperArm").x < -0.1, "left arm on the left");
        assert!(
            at("Bip01 L Toe0").z < at("Bip01 L Foot").z - 0.05,
            "facing -Z"
        );
        // Finger bones, found from the hand's shape, and both hands rigged.
        for side in ["L", "R"] {
            for f in ["0", "1", "2", "3", "4"] {
                for k in ["", "1", "2"] {
                    let b = format!("Bip01 {side} Finger{f}{k}");
                    assert!(s.index_of(&b).is_some(), "{b}");
                }
            }
            let hand = at(&format!("Bip01 {side} Hand"));
            let tip = at(&format!("Bip01 {side} Finger22"));
            assert!(
                (tip - hand).length() > 0.06 && (tip - hand).length() < 0.25,
                "{side} middle finger reaches {} m from the wrist",
                (tip - hand).length()
            );
        }
        let c = crate::character::from_biped("generated", model).expect("character");
        assert_eq!(c.map.hands.len(), 2, "both hands rigged");
        assert!(c.skirt.is_none(), "trousers are not a robe");
        check_knee_bend(&c, "unrigged");
    }

    /// A closed tube standing upright: `rings` of (height, radius) round `centre` (x, z).
    fn tube(positions: &mut Vec<Vec3>, indices: &mut Vec<u32>, centre: Vec3, rings: &[(f32, f32)]) {
        const N: u32 = 24;
        let first = positions.len() as u32;
        for &(y, r) in rings {
            for i in 0..N {
                let a = std::f32::consts::TAU * i as f32 / N as f32;
                positions.push(Vec3::new(centre.x + r * a.cos(), y, centre.z + r * a.sin()));
            }
        }
        let ring = |k: u32, i: u32| first + k * N + i % N;
        for k in 0..rings.len() as u32 - 1 {
            for i in 0..N {
                let (a, b, c, d) = (
                    ring(k, i),
                    ring(k, i + 1),
                    ring(k + 1, i),
                    ring(k + 1, i + 1),
                );
                indices.extend([a, c, b, b, c, d]);
            }
        }
        for (k, up) in [(0, false), (rings.len() as u32 - 1, true)] {
            let mid = positions.len() as u32;
            positions.push(Vec3::new(centre.x, rings[k as usize].0, centre.z));
            for i in 0..N {
                let (a, b) = (ring(k, i), ring(k, i + 1));
                indices.extend(if up { [mid, b, a] } else { [mid, a, b] });
            }
        }
    }

    #[test]
    fn a_robe_on_an_unrigged_person_hangs_on_bones_of_its_own() {
        use crate::build::humanoid as h;
        let mesh = h::mesh(h::Outfit::Shirt);
        let rig = h::skeleton();
        let at = |b: &str| rig.rest_model[rig.bone(b)].t;
        let (hip, knee, ankle) = (at("upper_leg_l"), at("lower_leg_l"), at("foot_l"));
        let mut positions: Vec<Vec3> = mesh.vertices.iter().map(|v| v.position).collect();
        let mut indices = mesh.indices.clone();
        let body = positions.len();
        // A robe flaring from the waist to mid-shin.
        let hem = 0.5 * (knee.y + ankle.y);
        let centre = Vec3::new(0.0, 0.0, hip.z);
        tube(
            &mut positions,
            &mut indices,
            centre,
            &[(hem, 0.36), (knee.y, 0.32), (hip.y + 0.08, 0.24)],
        );
        let bytes = glb(&positions, &indices, None);
        let (model, _) =
            crate::character::import_person(&bytes, None, "robed", None).expect("import");
        assert_eq!(model.mesh.vertices.len(), positions.len());
        let c = crate::character::from_biped("robed", model).expect("character");
        let r = c.skirt.as_ref().expect("the robe is found");
        assert_eq!(r.chains.len(), skirt::CHAINS);
        assert_eq!(r.colliders.len(), 4, "thigh and shin capsules per leg");
        for d in &r.chains {
            assert!(c.logic.index_of(&d.bones[0]).is_some(), "{}", d.bones[0]);
        }
        // The robe's hem moves with its own bones; the ankles under it keep the legs'.
        let on_skirt = |i: usize| -> f32 {
            let v = &c.mesh.vertices[i];
            (0..4)
                .filter(|&n| c.mesh.joints[v.joints[n] as usize].starts_with("skirt_"))
                .map(|n| v.weights[n])
                .sum()
        };
        let (lo, hi) = bounds(
            &c.mesh
                .vertices
                .iter()
                .map(|v| v.position)
                .collect::<Vec<_>>(),
        );
        let floor = lo.y;
        let tall = hi.y - lo.y;
        let hem_ring = body..body + 24;
        for i in hem_ring {
            assert!(
                on_skirt(i) > 0.9,
                "hem vertex {i}: {} on the robe",
                on_skirt(i)
            );
        }
        for (i, v) in c.mesh.vertices[..body].iter().enumerate() {
            if v.position.y < floor + 0.08 * tall {
                assert!(
                    on_skirt(i) < 1e-3,
                    "ankle vertex {i}: {} on the robe",
                    on_skirt(i)
                );
            }
        }
    }

    #[test]
    fn a_fitted_coat_over_trousers_is_a_robe_but_trousers_alone_are_not() {
        use crate::build::humanoid as h;
        let mesh = h::mesh(h::Outfit::Shirt);
        let rig = h::skeleton();
        let at = |b: &str| rig.rest_model[rig.bone(b)].t;
        let (hip, knee, ankle) = (at("upper_leg_l"), at("lower_leg_l"), at("foot_l"));
        let base: Vec<Vec3> = mesh.vertices.iter().map(|v| v.position).collect();
        let tall = {
            let (lo, hi) = bounds(&base);
            hi.y - lo.y
        };
        let legs: [skirt::Leg; 2] = ["l", "r"].map(|s| {
            [
                at(&format!("upper_leg_{s}")),
                at(&format!("lower_leg_{s}")),
                at(&format!("foot_{s}")),
            ]
        });
        assert!(
            skirt::find(&base, &mesh.indices, &legs, tall).is_none(),
            "trousers are not a robe"
        );
        // A coat hanging straight from the hips to mid-shin, a hand's breadth round the legs
        // (narrower than the flared robe a robe is found by).
        let spread = (at("upper_leg_r").x - hip.x).abs();
        let radius = 0.5 * (spread + 0.12 * tall);
        let mut positions = base.clone();
        let mut indices = mesh.indices.clone();
        tube(
            &mut positions,
            &mut indices,
            Vec3::new(0.0, 0.0, hip.z),
            &[
                (0.5 * (knee.y + ankle.y), radius),
                (knee.y, radius),
                (hip.y + 0.08, radius),
            ],
        );
        let coat = skirt::find(&positions, &indices, &legs, tall).expect("the coat is a robe");
        assert!(
            coat.hem < knee.y,
            "hem {} below the knees {}",
            coat.hem,
            knee.y
        );
    }

    #[test]
    fn a_mixamo_rigged_person_keeps_its_skin_and_reads_as_a_biped() {
        use crate::build::humanoid as h;
        let s = h::skeleton();
        let mesh = h::mesh(h::Outfit::Shirt);
        let mixamo = |n: &str| -> String {
            let (base, side) = match n.rsplit_once('_') {
                Some((b, "l")) => (b, "Left"),
                Some((b, "r")) => (b, "Right"),
                _ => (n, ""),
            };
            let bone = match base {
                "hips" => "Hips",
                "spine" => "Spine",
                "chest" => "Spine1",
                "neck" => "Neck",
                "head" => "Head",
                "clavicle" => "Shoulder",
                "upper_arm" => "Arm",
                "lower_arm" => "ForeArm",
                "hand" => "Hand",
                "upper_leg" => "UpLeg",
                "lower_leg" => "Leg",
                "foot" => "Foot",
                "toe" => "ToeBase",
                other => return format!("mixamorig:Hair_{other}"),
            };
            format!("mixamorig:{side}{bone}")
        };
        // glTF faces +Z: the whole rig turned half round, the hips its root.
        let turn = engine_core::math::Quat::from_rotation_y(std::f32::consts::PI);
        let turn_m = engine_core::math::Mat4::from_quat(turn);
        let keep: Vec<usize> = (0..s.len()).filter(|&b| s.names[b] != "root").collect();
        let index = |b: usize| keep.iter().position(|&k| k == b);
        let rig = FileRig {
            names: keep.iter().map(|&b| mixamo(&s.names[b])).collect(),
            parents: keep
                .iter()
                .map(|&b| s.parents[b].and_then(|p| index(p as usize)))
                .collect(),
            rest: keep
                .iter()
                .map(|&b| match s.parents[b].and_then(|p| index(p as usize)) {
                    Some(_) => (s.rest[b].t, s.rest[b].r),
                    None => (turn * s.rest_model[b].t, turn * s.rest_model[b].r),
                })
                .collect(),
            inverse_bind: keep
                .iter()
                .map(|&b| s.rest_model[b].to_mat4().inverse() * turn_m.inverse())
                .collect(),
            joints: mesh
                .vertices
                .iter()
                .map(|v| {
                    v.joints.map(|j| {
                        let b = s.bone(&mesh.joints[j as usize]);
                        index(b).unwrap_or(index(s.bone("hips")).expect("hips")) as u16
                    })
                })
                .collect(),
            weights: mesh.vertices.iter().map(|v| v.weights).collect(),
        };
        let positions: Vec<Vec3> = mesh.vertices.iter().map(|v| turn * v.position).collect();
        let bytes = glb(&positions, &mesh.indices, Some(&rig));
        let (model, native) =
            crate::character::import_person(&bytes, None, "mixamo", Some(1.8)).expect("import");
        assert!(!native);
        let t = &model.skeleton;
        for b in [
            "Bip01",
            "Bip01 Pelvis",
            "Bip01 Spine",
            "Bip01 Spine2",
            "Bip01 L Forearm",
        ] {
            assert!(t.index_of(b).is_some(), "{b}");
        }
        let at = |b: &str| t.rest_model[t.bone(b)].t;
        assert!(at("Bip01 L UpperArm").x < -0.1, "left arm on the left");
        assert!(at("Bip01 L Toe0").z < at("Bip01 L Foot").z, "facing -Z");
        let c = crate::character::from_biped("mixamo", model).expect("character");
        assert!(c.map.hands.is_empty(), "no fingers, no hand rigs");
        check_knee_bend(&c, "mixamo");
    }
}
