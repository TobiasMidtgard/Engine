//! The Build tool's whole house out of ready-made parts (`engine_kit::house`): how wide, high
//! and deep it is, what is on its front, which town's parts it is made of. Every house put down
//! is another roll of the dice, so a row of clicks is a row of different houses. Next to a house
//! that stands, the one in hand moves up against its wall, and the two share it. With "A whole
//! row" two clicks draw a street's side: houses wall to wall as far as the line goes.

use std::collections::HashMap;
use std::path::Path;

use engine::core::math::{DVec2, DVec3, Vec3};
use engine::core::prelude::*;
use engine_kit::house::{self, BALCONY, FLAT, HIPPED, PARTY_LEFT, PARTY_RIGHT, SHOP, Space};
use engine_kit::pieces::footing;
use engine_kit::{Cover, KitPiece, Style};

use crate::scene_ops::InScene;
use crate::town_dress::Drawn;
use crate::town_settle::{self, Rect, made};
use crate::undo::Command;
use crate::{theme, vantress_houses};

/// The width of a bay and the height of a storey, meters.
const BAY: f32 = 2.0;
pub const STOREY: f32 = 2.8;
/// How near its place beside another house one has to point, meters.
const REACH: f32 = 2.5;

/// The roof asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Top {
    /// As its town builds them.
    Any,
    Hipped,
    Flat,
}

/// The house in hand.
#[derive(Debug, Clone)]
pub struct HouseMade {
    /// Whose parts: the name of a file in `fetched/city/house`; empty where there is none.
    pub look: String,
    /// The looks this machine has.
    pub looks: Option<Vec<String>>,
    pub bays: u32,
    pub floors: u32,
    pub deep: u32,
    pub shop: bool,
    pub balcony: bool,
    /// A neighbour stands against its left and its right wall.
    pub party: [bool; 2],
    pub top: Top,
    /// Two clicks draw a row of houses instead of one click putting one down.
    pub row: bool,
    /// A row is made of a few sorts of house, so that a whole quarter of them is light.
    pub few: bool,
    /// Where one looks from: a row's fronts are turned that way.
    pub eye: DVec3,
    /// Its people have hung their washing out: things on its walls and its roof, now and then a
    /// gallery on its front ([`dressed`]).
    pub lived: bool,
    /// The roll of the dice that decides the rest.
    pub roll: u32,
}

impl Default for HouseMade {
    fn default() -> Self {
        Self {
            look: "oak".into(),
            looks: None,
            bays: 3,
            floors: 3,
            deep: 4,
            shop: false,
            balcony: false,
            party: [false; 2],
            top: Top::Any,
            row: false,
            few: false,
            eye: DVec3::ZERO,
            lived: true,
            roll: 1,
        }
    }
}

/// What a look is called.
fn label(look: &str) -> String {
    match look {
        "oak" => "Vantress, dark oak".into(),
        "orath" => "Orath, pale stone".into(),
        "arena" => "Arena City, white marble".into(),
        "" => "Plain".into(),
        other => other.replace('_', " "),
    }
}

impl HouseMade {
    /// The house in hand as a piece.
    pub fn piece(&self, style: Style) -> KitPiece {
        let mut flags = 0;
        for (on, flag) in [
            (self.shop, SHOP),
            (self.balcony, BALCONY),
            (self.party[0], PARTY_LEFT),
            (self.party[1], PARTY_RIGHT),
            (self.top == Top::Hipped, HIPPED),
            (self.top == Top::Flat, FLAT),
        ] {
            if on {
                flags |= flag;
            }
        }
        KitPiece::new("house", style)
            .cover(style.cover())
            .look(&self.look)
            .sized([
                self.bays as f32 * BAY,
                self.floors as f32 * STOREY,
                self.deep as f32 * BAY,
            ])
            .seed(self.roll)
            .flags(flags)
    }

    /// A row of houses wall to wall from `a` to `b`, their fronts on that line and toward
    /// `eye`: about as high and as deep as the house in hand, no two alike. Empty where the
    /// line is too short for one.
    pub fn row_of(
        &self,
        style: Style,
        a: DVec3,
        b: DVec3,
        eye: DVec3,
    ) -> Vec<(KitPiece, Transform)> {
        let run = (b - a).with_y(0.0);
        let len = run.length();
        let bays = (len / BAY as f64).round() as u32;
        if bays < 2 {
            return Vec::new();
        }
        let along = run / len;
        let mut out = DVec3::new(-along.z, 0.0, along.x);
        if out.dot(eye - (a + b) * 0.5) < 0.0 {
            out = -out;
        }
        let turn = Quat::from_rotation_y((out.x as f32).atan2(out.z as f32));
        // From its left end to its right, as the houses themselves count.
        let right = (turn * Vec3::X).as_dvec3();
        let (from, to) = if right.dot(run) > 0.0 { (a, b) } else { (b, a) };
        let bay = len / bays as f64;
        let roll = |k: u32| {
            let n = self
                .roll
                .wrapping_mul(7919)
                .wrapping_add(k.wrapping_mul(104_729));
            (n ^ (n >> 7)).wrapping_mul(2_654_435_761) >> 5
        };
        let widths = vantress_houses::split(bays, roll);
        let mut left = 0.0;
        let last = widths.len() - 1;
        let mut row = Vec::new();
        for (k, &n) in widths.iter().enumerate() {
            let ask = |q: u32| roll(k as u32 * 16 + q + 100);
            let mut one = self.clone();
            one.bays = n;
            one.floors = match ask(0) % 6 {
                0 | 1 if self.floors > 1 => self.floors - 1,
                2 => self.floors + 1,
                _ => self.floors,
            }
            .min(n + 1);
            one.deep = if !self.few && ask(1) % 3 == 0 && self.deep > 3 {
                self.deep - 1
            } else {
                self.deep
            };
            one.shop = self.shop && n > 2 && ask(2) % 100 < 62;
            one.balcony =
                !one.shop && one.floors > 1 && ask(3) % 100 < if self.balcony { 60 } else { 18 };
            one.party = [k > 0 || self.party[0], k < last || self.party[1]];
            one.roll = 1 + ask(4) % if self.few { 4 } else { 97 };
            let wide = n as f64 * bay;
            let mut piece = one.piece(style);
            piece.size[0] = wide as f32;
            let t = (left + wide * 0.5) / len;
            let front = from.lerp(to, t);
            let at = front - out * (one.deep as f64 * BAY as f64 * 0.5);
            row.push((piece, Transform::from_translation(at).with_rotation(turn)));
            left += wide;
        }
        row
    }

    /// The next house: another roll.
    pub fn next(&mut self) {
        self.roll = self.roll % 997 + 1;
    }

    /// The names of the looks there are files for.
    fn looks(&mut self, assets: &Path) -> &[String] {
        self.looks.get_or_insert_with(|| {
            let mut all: Vec<String> = std::fs::read_dir(assets.join(house::look::FOLDER))
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|f| {
                    let name = f.file_name().into_string().ok()?;
                    Some(name.strip_suffix(".glb")?.to_string())
                })
                .collect();
            all.sort();
            all
        })
    }
}

/// Where the house `made` goes when it is held at `at`: against the side of a house that stands
/// there, front to front, both told that they share the wall; else where it is held.
pub fn beside(world: &mut World, made: KitPiece, at: Transform) -> (KitPiece, Transform) {
    let mine = made.size();
    let mut q =
        world.query_filtered::<(&KitPiece, &Transform), (With<InScene>, Without<ChildOf>)>();
    let mut best: Option<(f32, Transform, u32)> = None;
    for (piece, t) in q.iter(world) {
        if piece.piece != "house" {
            continue;
        }
        let size = piece.size();
        for (side, flag) in [(1.0, PARTY_LEFT), (-1.0, PARTY_RIGHT)] {
            let off = Vec3::new(side * (size.x + mine.x) * 0.5, 0.0, (size.z - mine.z) * 0.5);
            let to = t.translation + (t.rotation * off).as_dvec3();
            let far = (to - at.translation).as_vec3();
            let along = Vec3::new(far.x, 0.0, far.z).length();
            if along < REACH && far.y.abs() < 2.0 && best.is_none_or(|(d, ..)| along < d) {
                best = Some((
                    along,
                    Transform {
                        translation: to,
                        ..*t
                    },
                    flag,
                ));
            }
        }
    }
    let Some((_, at, flag)) = best else {
        return (made, at);
    };
    let flags = made.flags | flag;
    (made.flags(flags), at)
}

/// The houses whose side the house `made` at `at` stands against are told so: their wall there
/// has no windows from now on. Those of them that are lived in are given back undressed, for
/// [`dress`] once the new house stands.
fn share(world: &mut World, made: &KitPiece, at: &Transform) -> (Vec<Command>, Vec<Entity>) {
    let mine = made.size();
    let mut q = world
        .query_filtered::<(Entity, &KitPiece, &Transform), (With<InScene>, Without<ChildOf>)>();
    let mut told = Vec::new();
    for (e, piece, t) in q.iter(world) {
        if piece.piece != "house" || t.rotation.dot(at.rotation).abs() < 0.999 {
            continue;
        }
        let size = piece.size();
        let off = t.rotation.inverse() * (at.translation - t.translation).as_vec3();
        if (off.x.abs() - (size.x + mine.x) * 0.5).abs() > 0.1
            || off.y.abs() > 2.0
            || off.z.abs() > (size.z + mine.z) * 0.4
        {
            continue;
        }
        let flag = if off.x > 0.0 { PARTY_RIGHT } else { PARTY_LEFT };
        if piece.flags & flag == 0 {
            told.push((e, piece.clone().flags(piece.flags | flag), *t));
        }
    }
    let (mut commands, mut undressed) = (Vec::new(), Vec::new());
    for (e, piece, t) in told {
        let lived = !dressing(world, e).is_empty();
        commands.push(crate::town::despawn_piece(world, e));
        let (e, cmd) = crate::town::spawn_kit(world, &piece, t, None);
        commands.push(cmd);
        if lived {
            undressed.push(e);
        }
    }
    (commands, undressed)
}

/// What stands on a house, hangs on it and stands along its walls, by the names of the pieces.
const DRESSING: [&str; 15] = [
    "wall_things",
    "roof_things",
    "long_gallery",
    "outside_stair",
    "stoop",
    "door_pots",
    "shop_goods",
    "flower_border",
    "woodpile",
    "wash_tub",
    "barrel",
    "crate",
    "timber_stack",
    "cart",
    "rain_barrel",
];

/// Where a thing in the frame of the house at `at` is.
pub fn there(at: &Transform, own: &Transform) -> Transform {
    Transform {
        translation: at.translation + at.rotation.as_dquat() * own.translation,
        rotation: at.rotation * own.rotation,
        ..*at
    }
}

/// What the people of the house at `at` have put on it, each thing in the house's own frame: a
/// gallery on its front where the dice want one, washing, ladders, nets and ivy on its bare
/// walls, on its roof what they keep up there, and along the foot of its walls benches, flowers,
/// firewood and tubs. How much of it depends on whose parts the house is made of. `roof` covers
/// the gallery; `salt` are the dice. `fits` says whether there is room for something that takes
/// these spaces, and how far over the foot of the house the ground under it is at its lowest and
/// highest. Given back too are the spaces of the gallery and of what stands on the ground.
pub fn dressed(
    piece: &KitPiece,
    at: &Transform,
    roof: Cover,
    salt: u32,
    mut fits: impl FnMut(&[Space]) -> Option<[f64; 2]>,
) -> (Vec<(KitPiece, Transform)>, Vec<Space>) {
    // Out of a hundred: fronts with a gallery, ridges with something on them, stretches of the
    // front with something at their foot.
    let (fronts, ridges, steps) = match piece.look.as_str() {
        "oak" => (60, 56, 88),
        "orath" => (34, 36, 80),
        // (Nobody nails timber to marble.)
        "arena" => (0, 0, 72),
        _ => (25, 36, 78),
    };
    let plan = house::plan(piece, &house::traits(&piece.look));
    let dice = |k: u32| {
        let h = (salt ^ k.wrapping_mul(0x9e37_79b9)).wrapping_mul(0x85eb_ca6b);
        (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35) >> 8
    };
    let gallery = (dice(900) % 100 < fronts)
        .then(|| {
            house::galleries(&plan, roof, |k| dice(901 + k))
                .into_iter()
                .find(|g| {
                    fits(&g.spaces(at.translation, made::yaw(at)))
                        .is_some_and(|[low, high]| low > -0.3 && high < 0.12)
                })
        })
        .flatten();
    let mut spaces: Vec<Space> = gallery
        .iter()
        .flat_map(|g| g.spaces(at.translation, made::yaw(at)))
        .collect();
    let mut all: Vec<_> = gallery.iter().flat_map(|g| g.pieces.clone()).collect();
    let mut hung = house::hangings(&plan, 45, dice);
    hung.retain(|(_, own)| gallery.as_ref().is_none_or(|g| !g.hides(own)));
    let fine = piece.look == "arena";
    for (thing, mut own) in house::doorsteps(&plan, steps, fine, &hung, |k| dice(3000 + k)) {
        let mut takes = made::space(&(thing.clone(), there(at, &own)));
        if spaces.iter().any(|s| s.meets(&takes)) {
            continue;
        }
        // On the ground, lower than the house where that stands on a footing. (On a slope it is
        // dug in a little.)
        let Some([low, high]) = fits(&[takes]).filter(|[low, high]| high - low < 0.24) else {
            continue;
        };
        let up = low + (high - low) * 0.4;
        own.translation.y += up;
        takes.at.y += up;
        if up > -4.0 && fits(&[takes]).is_some() {
            spaces.push(takes);
            all.push((thing, own));
        }
    }
    all.extend(hung);
    all.extend(house::toppings(&plan, ridges, |k| dice(2000 + k)));
    (all, spaces)
}

/// What stands on the house `e` and hangs on it.
fn dressing(world: &World, e: Entity) -> Vec<Entity> {
    let on = world.get::<Children>(e).into_iter().flat_map(|c| c.iter());
    on.filter(|&c| {
        world
            .get::<KitPiece>(c)
            .is_some_and(|p| DRESSING.contains(&p.piece.as_str()))
    })
    .collect()
}

/// Puts on the house `e` what its people have there, as parts of it that go where it goes. The
/// same house on the same spot gets the same things.
pub fn dress(world: &mut World, e: Entity) -> Vec<Command> {
    dress_all(world, &[e])
}

/// [`dress`] for all of `houses`. (The scene is measured for them once: a city takes a while.)
fn dress_all(world: &mut World, houses: &[Entity]) -> Vec<Command> {
    if houses.is_empty() {
        return Vec::new();
    }
    let ground = town_settle::but_houses(world);
    houses
        .iter()
        .flat_map(|&e| dress_on(world, e, &ground))
        .collect()
}

fn dress_on(world: &mut World, e: Entity, all: &[Drawn]) -> Vec<Command> {
    let Some((piece, at)) = world
        .get::<KitPiece>(e)
        .cloned()
        .zip(world.get::<Transform>(e).copied())
    else {
        return Vec::new();
    };
    // What stands about it, and what stands on that.
    let mut q =
        world.query_filtered::<(Entity, &KitPiece, &Transform, Option<&ChildOf>), With<InScene>>();
    let near: Vec<Space> = q
        .iter(world)
        .filter(|(other, _, _, of)| *other != e && of.is_none_or(|of| of.parent() != e))
        .filter_map(|(_, p, t, of)| {
            let t = match of {
                Some(of) => there(world.get::<Transform>(of.parent())?, t),
                None => *t,
            };
            let near = t.translation.distance(at.translation) < 30.0;
            (near && p.size().y > made::FLAT).then(|| made::space(&(p.clone(), t)))
        })
        .collect();
    let mut felt = HashMap::new();
    let mut ground = town_settle::felt_beside(world, all, &mut felt, at.translation);
    let spot = at.translation * 4.0;
    let salt = piece_salt(piece.seed, spot.x.round() as i64, spot.z.round() as i64);
    let (all, _) = dressed(&piece, &at, piece.cover, salt, |spaces| {
        let free = !spaces.iter().any(|s| near.iter().any(|t| t.meets(s)));
        free.then(|| {
            made::footing(spaces, at.translation.y, |foot| {
                town_settle::lie(&mut ground, foot)
            })
        })?
    });
    drop(ground);
    all.iter()
        .map(|(thing, own)| crate::town::spawn_kit(world, thing, *own, Some(e)).1)
        .collect()
}

fn piece_salt(seed: u32, x: i64, z: i64) -> u32 {
    let mut h = seed.wrapping_mul(7919);
    for k in [x, z] {
        h = (h ^ k as u32).wrapping_mul(0x9e37_79b1);
        h ^= h >> 15;
    }
    h
}

/// The houses that have something of theirs, firewood or a stair, where the new house `piece` at
/// `at` stands.
fn ousted(world: &mut World, piece: &KitPiece, at: &Transform) -> Vec<Entity> {
    let mut new = made::space(&(piece.clone(), *at));
    new.half = new.half.map(|h| h - 0.05);
    let mut q = world.query::<(&KitPiece, &Transform, &ChildOf)>();
    let mut out: Vec<Entity> = q
        .iter(world)
        .filter(|(p, ..)| DRESSING.contains(&p.piece.as_str()))
        .filter_map(|(p, own, of)| {
            let house = of.parent();
            let theirs = world.get::<KitPiece>(house)?.piece == "house";
            let stands = there(world.get::<Transform>(house)?, own);
            (theirs && made::space(&(p.clone(), stands)).meets(&new)).then_some(house)
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Dresses the house `e` anew after a change of its walls, if it was dressed: nothing hangs
/// over a new window.
pub fn dress_again(world: &mut World, e: Entity) -> Vec<Command> {
    let old = dressing(world, e);
    if old.is_empty() {
        return Vec::new();
    }
    let mut commands: Vec<Command> = old
        .into_iter()
        .map(|c| crate::town::despawn_piece(world, c))
        .collect();
    commands.extend(dress(world, e));
    commands
}

/// Sits a house down on uneven ground: level with the highest of what is under it, a stone
/// footing below the rest and steps to its door. As it is where the ground is level enough, on
/// a deck, or over water.
fn sit(
    world: &mut World,
    piece: &KitPiece,
    at: Transform,
) -> (Transform, Vec<(KitPiece, Transform)>) {
    let mut felt = HashMap::new();
    let mut ground = town_settle::felt_ground(world, &mut felt, at.translation.y);
    seated(piece, at, &mut ground).unwrap_or((at, Vec::new()))
}

/// Where a house held at `at` sits on uneven ground, with its footing and its door's steps.
/// `None` where it stands as it is.
pub fn seated(
    piece: &KitPiece,
    at: Transform,
    ground: &mut dyn FnMut(DVec2) -> Option<f64>,
) -> Option<(Transform, Vec<(KitPiece, Transform)>)> {
    let size = piece.size();
    let front = (at.rotation * Vec3::Z).as_dvec3();
    let yaw = front.x.atan2(front.z);
    let mid = DVec2::new(at.translation.x, at.translation.z);
    // (Not the ground by its walls: a neighbour stands on that.)
    let half = DVec2::new(size.x as f64 * 0.5 - 0.4, size.z as f64 * 0.5 - 0.4);
    let (low, high) = town_settle::lie(ground, &Rect { mid, half, yaw })?;
    let uneven = high - low;
    if !(town_settle::LEVEL_ENOUGH..7.0).contains(&uneven)
        || at.translation.y < low - 1.5
        || at.translation.y > high + 1.5
    {
        return None;
    }
    let sits = Transform {
        translation: at.translation.with_y(high),
        ..at
    };
    let on = |p: Vec3| Transform {
        translation: sits.translation + (at.rotation * p).as_dvec3(),
        ..at
    };
    let stone = [size.x, uneven as f32 + 0.35, size.z];
    let mut under = vec![(
        KitPiece::new("footing", Style::Stone).sized(stone),
        on(Vec3::Y * -0.02),
    )];
    let plan = house::plan(piece, &house::traits(&piece.look));
    if let Some(door) = plan.parts.iter().find(|p| p.part == "door") {
        let step = Vec3::new(door.at.x, 0.0, size.z * 0.5 + 0.12);
        let foot = |out: f32, ground: &mut dyn FnMut(DVec2) -> Option<f64>| {
            let p = on(step + Vec3::Z * out).translation;
            ground(DVec2::new(p.x, p.z))
        };
        if let Some(before) = foot(1.4, ground)
            && high - before > town_settle::DOORSTEP
        {
            let rise = high - before;
            let reach = footing::steps_reach(rise as f32) + 0.2;
            let rise = foot(reach, ground).map_or(rise, |y| rise.max(high - y));
            let rail = if rise > 0.75 { footing::STEPS_RAIL } else { 0 };
            let size = [town_settle::FLIGHT as f32, rise as f32, 0.0];
            let steps = KitPiece::new("door_steps", Style::Stone)
                .sized(size)
                .flags(rail);
            under.push((steps, on(step)));
        }
    }
    Some((sits, under))
}

/// Puts houses up, each on its footing, and what stands beside them told of the walls they
/// share; `lived` in, if they are. The first of them, and what takes them all back.
pub fn put_up(
    world: &mut World,
    houses: &[(KitPiece, Transform)],
    lived: bool,
) -> (Option<Entity>, Vec<Command>) {
    let mut commands = Vec::new();
    let (mut first, mut bare) = (None, Vec::new());
    for (piece, at) in houses {
        let (told, undressed) = share(world, piece, at);
        commands.extend(told);
        bare.extend(undressed);
        let (at, under) = sit(world, piece, *at);
        for e in ousted(world, piece, &at) {
            let old = dressing(world, e).into_iter();
            commands.extend(old.map(|c| crate::town::despawn_piece(world, c)));
            bare.push(e);
        }
        let (e, cmd) = crate::town::spawn_kit(world, piece, at, None);
        commands.push(cmd);
        first = first.or(Some(e));
        if lived {
            bare.push(e);
        }
        for (piece, at) in under {
            commands.push(crate::town::spawn_kit(world, &piece, at, None).1);
        }
    }
    // (Once all of them stand: a gallery goes round no neighbour.)
    commands.extend(dress_all(world, &bare));
    (first, commands)
}

/// Whose parts houses are made of, and a button for another roll: whether that was pressed.
pub fn parts(ui: &mut egui::Ui, assets: &Path, made: &mut HouseMade) -> bool {
    let looks = made.looks(assets).to_vec();
    ui.horizontal(|ui| {
        ui.label(theme::dim("Parts"));
        egui::ComboBox::from_id_salt("house look")
            .selected_text(label(&made.look))
            .width(150.0)
            .show_ui(ui, |ui| {
                for look in looks.iter().map(String::as_str).chain([""]) {
                    ui.selectable_value(&mut made.look, look.into(), label(look));
                }
            })
            .response
            .on_hover_text("Whose walls, windows, roofs and gutters it is put together from");
        ui.button("🎲")
            .on_hover_text("Another roll of the dice")
            .clicked()
    })
    .inner
}

/// The settings of the house in hand.
pub fn rows(ui: &mut egui::Ui, assets: &Path, made: &mut HouseMade) {
    if parts(ui, assets, made) {
        made.next();
    }
    for (name, value, range, tip) in [
        ("Wide", &mut made.bays, 2..=8, "Bays of two meters"),
        ("High", &mut made.floors, 1..=6, "Storeys"),
        ("Deep", &mut made.deep, 2..=8, "Bays of two meters"),
    ] {
        ui.horizontal(|ui| {
            ui.label(theme::dim(name));
            ui.add(egui::Slider::new(value, range)).on_hover_text(tip);
        });
    }
    ui.horizontal(|ui| {
        ui.checkbox(&mut made.shop, "Shop")
            .on_hover_text("Shop fronts on the ground floor");
        ui.checkbox(&mut made.balcony, "Balcony");
        ui.selectable_value(&mut made.top, Top::Any, "Gable")
            .on_hover_text("The roof its town builds");
        ui.selectable_value(&mut made.top, Top::Hipped, "Hipped")
            .on_hover_text("The roof slopes on all four sides");
        ui.selectable_value(&mut made.top, Top::Flat, "Flat");
    });
    ui.checkbox(&mut made.lived, "Lived in").on_hover_text(
        "Washing, ladders and ivy on its walls, a gallery on some fronts, and on the roof what \
         people keep there: pigeon lofts, rain casks, a terrace, a weather vane. It belongs to \
         the house and moves with it",
    );
    ui.checkbox(&mut made.row, "A whole row").on_hover_text(
        "Two clicks: where the row starts and where it ends. Houses of about this size fill it \
         wall to wall, their fronts toward you, no two alike",
    );
    if made.row {
        return;
    }
    ui.horizontal(|ui| {
        ui.label(theme::dim("Shares a wall"));
        ui.checkbox(&mut made.party[0], "left")
            .on_hover_text("Against the house to its left, as one looks at its front");
        ui.checkbox(&mut made.party[1], "right");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_house_in_hand_is_as_big_as_it_says() {
        let mut made = HouseMade {
            bays: 4,
            floors: 2,
            deep: 3,
            shop: true,
            top: Top::Hipped,
            ..Default::default()
        };
        let piece = made.piece(Style::Timber);
        assert_eq!(piece.size, [8.0, 5.6, 6.0]);
        assert_eq!(piece.flags, SHOP | HIPPED);
        made.next();
        assert_ne!(made.piece(Style::Timber).seed, piece.seed);
    }

    #[test]
    fn a_row_fills_the_line_it_is_drawn_along() {
        let made = HouseMade {
            shop: true,
            ..Default::default()
        };
        let (a, b) = (DVec3::new(3.0, 0.0, 5.0), DVec3::new(33.0, 0.0, 20.0));
        for eye in [DVec3::new(20.0, 8.0, 40.0), DVec3::new(20.0, 8.0, -20.0)] {
            let row = made.row_of(Style::Timber, a, b, eye);
            assert!(row.len() > 5);
            let wide: f64 = row.iter().map(|(p, _)| p.size[0] as f64).sum();
            assert!((wide - a.distance(b)).abs() < 0.01, "{wide}");
            for (k, (piece, at)) in row.iter().enumerate() {
                let out = (at.rotation * Vec3::Z).as_dvec3();
                assert!(
                    out.dot(eye - at.translation) > 0.0,
                    "it faces the one who draws"
                );
                assert_eq!(piece.flags & PARTY_LEFT != 0, k > 0);
                assert_eq!(piece.flags & PARTY_RIGHT != 0, k + 1 < row.len());
                // Its front is on the line.
                let front = at.translation + out * piece.size[2] as f64 * 0.5;
                let off = (front - a).cross((b - a).normalize()).length();
                assert!(off < 1e-3, "{off}");
                // Its right wall is the next one's left.
                if let Some((next, there)) = row.get(k + 1) {
                    let right = (at.rotation * Vec3::X).as_dvec3();
                    let gap = (there.translation - at.translation).dot(right)
                        - (piece.size[0] + next.size[0]) as f64 * 0.5;
                    assert!(gap.abs() < 1e-3, "{gap}");
                }
            }
            let kinds: std::collections::HashSet<u64> = row.iter().map(|(p, _)| p.key()).collect();
            assert!(kinds.len() + 1 >= row.len(), "hardly two of them are alike");
        }
        assert!(made.row_of(Style::Timber, a, a + DVec3::X, b).is_empty());
    }

    #[test]
    fn a_house_moves_up_to_its_neighbour_and_shares_the_wall() {
        let mut world = World::new();
        let made = HouseMade::default();
        let turn = Quat::from_rotation_y(0.7);
        let stands = Transform::from_translation(DVec3::new(40.0, 2.0, -8.0)).with_rotation(turn);
        let first = made.piece(Style::Timber);
        world.spawn((first, stands, InScene));
        // Held a little off the place to its right.
        let near = stands.translation + (turn * Vec3::new(7.1, 0.0, 0.9)).as_dvec3();
        let (second, at) = beside(
            &mut world,
            made.piece(Style::Timber),
            Transform::from_translation(near),
        );
        assert_eq!(second.flags, PARTY_LEFT);
        let off = turn.inverse() * (at.translation - stands.translation).as_vec3();
        assert!((off - Vec3::new(6.0, 0.0, 0.0)).length() < 1e-3, "{off}");
        // Far from any house it stays where it is held.
        let (alone, there) = beside(
            &mut world,
            made.piece(Style::Timber),
            Transform::from_translation(near + DVec3::X * 30.0),
        );
        assert_eq!(alone.flags, 0);
        assert_eq!(there.translation, near + DVec3::X * 30.0);
    }

    /// A house that is lived in wears its things as parts of itself: they go when it goes, a
    /// neighbour that moves up to it hangs nothing on the wall they share, and the same house on
    /// the same spot gets the same things.
    #[test]
    fn a_house_is_lived_in_and_its_things_belong_to_it() {
        let mut app = App::new();
        app.register_component::<KitPiece>("A piece of the building kit");
        let world = &mut app.world;
        let on = |world: &World, e: Entity| -> Vec<(KitPiece, Transform)> {
            let kids = dressing(world, e).into_iter();
            kids.map(|c| {
                let piece = world.get::<KitPiece>(c).unwrap().clone();
                (piece, *world.get::<Transform>(c).unwrap())
            })
            .collect()
        };
        let (mut worn, mut afoot) = (0, 0);
        for roll in 1..9 {
            let made = HouseMade {
                roll,
                ..Default::default()
            };
            let at = Transform::from_translation(DVec3::new(40.0 * roll as f64, 0.0, 0.0));
            let house = (made.piece(Style::Timber), at);
            let (e, commands) = put_up(world, std::slice::from_ref(&house), true);
            let e = e.unwrap();
            let things = on(world, e);
            worn += things.len();
            assert_eq!(commands.len(), 1 + things.len());
            // (Dressed again it wears the same.)
            dress_again(world, e);
            assert_eq!(on(world, e), things, "roll {roll}");
            // A neighbour to its right: nothing is left on that wall.
            let next = HouseMade {
                roll: roll + 100,
                ..Default::default()
            };
            let near = Transform::from_translation(at.translation + DVec3::X * 6.3);
            let next = beside(world, next.piece(Style::Timber), near);
            put_up(world, &[next], true);
            let mut q = world.query::<(Entity, &KitPiece, &Transform)>();
            let first = q
                .iter(world)
                .find(|(_, p, t)| p.piece == "house" && t.translation == at.translation)
                .map(|(e, p, _)| (e, p.flags));
            let (e, flags) = first.unwrap();
            assert_eq!(flags & PARTY_RIGHT, PARTY_RIGHT);
            for (piece, own) in on(world, e) {
                let shared = piece.piece != "roof_things" && own.translation.x > 2.9;
                assert!(!shared, "{piece:?} at {own:?}");
                afoot += usize::from(own.translation.y == 0.0);
            }
            world.despawn(e);
        }
        assert!(worn > 16, "only {worn} things on eight houses");
        // A house set down close beside another that shares no wall with it: what stood there is
        // gone.
        for roll in 1..9 {
            let made = |roll| HouseMade {
                roll,
                ..Default::default()
            };
            let at = DVec3::new(40.0 * roll as f64, 0.0, 90.0);
            let house = (
                made(roll).piece(Style::Timber),
                Transform::from_translation(at),
            );
            let (old, _) = put_up(world, &[house], true);
            let next = (
                made(roll + 50).piece(Style::Timber),
                Transform::from_translation(at + DVec3::X * 6.9),
            );
            put_up(world, std::slice::from_ref(&next), true);
            let new = made::space(&next);
            let old_at = Transform::from_translation(at);
            for (piece, own) in on(world, old.unwrap()) {
                let it = made::space(&(piece, there(&old_at, &own)));
                assert!(!it.meets(&new), "roll {roll}: {it:?} in the new house");
            }
        }
        assert!(afoot > 8, "only {afoot} things stand at their feet");
        let bare = HouseMade::default().piece(Style::Timber);
        let (e, _) = put_up(world, &[(bare, Transform::default())], false);
        assert!(on(world, e.unwrap()).is_empty());
    }
}
