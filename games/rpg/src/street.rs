//! Street life on the West End lane: its young folk play for coins, its baker cries hot pies at
//! dinner and supper, and the milk comes round at first light.
//!
//! * **The places.** NPC AI's street players want a pitch (its `pitch` spot) and its hawkers
//!   their stops (`hawk` spots, before the houses, facing the doors), and the lane had neither:
//!   nobody in the Valley ever played for coins or went round crying wares. [`build`] marks
//!   two pitches, one on the north verge between the potter's and the smith's houses and one
//!   before the Saddlers' door, and six stops along the lane, each before a house.
//! * **Who.** Pell Wainer works glove puppets in a striped booth and Wat Saddler juggles
//!   (people.json gives them NPC AI's busker trade: on working days they leave their work for
//!   a set at ten, half past eleven, half past one, three and half past four, Wat a little
//!   after Pell). Rolf Brisk carries his pies round the lane in a crate before dinner and
//!   supper, and Lark Marsh brings the milk round in two pails on a yoke before the day's work;
//!   whoever is home comes out to buy.
//! * **The hero.** While a hat lies before a player, "Toss a coin in the hat" ([`toss`]: a chit
//!   flicked in from where the crowd's givers stand; the player thanks them). Beside Rolf while
//!   he cries, "Buy a hot pie" ([`buy`]: the hero counts out two chits from the purse while he
//!   takes one from the crate and hands it over).
//!
//! As the street players and the street cries of the old towns: the glove-puppet booth with the
//! children crowding in front, the juggler's cascade and the hat passed round; "Hot pies,
//! hot!" at the dinner hour and "Milk below, maids!" at the area doors.

use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::animation::AnimationTrigger;
use engine::world::interact::{Interact, Interactable};
use engine::world::{LineKind, MoveIntent, SpokenLine, SpotKind, StoryEvent, UseSpot};
use engine_anim::build::humanoid as clip;
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_npc::busker::{Busking, COIN_AT_S, PITCH_KIND, TOSS_S, TOSS_STAND_M};
use engine_npc::hawker::{BuyStage, Hawkers, STOP_KIND, Ware};
use serde_json::json;

use crate::flow::hero;
use crate::stage::Site;
use crate::village::{LANE, LANE_YAW, lane};

/// The street players' pitches (the lane's frame: x up the lane, z across it toward the
/// green), the way each faces its crowd. The puppets' first: NPC AI gives the first player
/// by id (Pell) the first pitch.
pub const PITCHES: [([f64; 2], [f32; 2]); 2] =
    [([6.35, -4.55], [0.0, 1.0]), ([10.0, 4.3], [0.0, -1.0])];
/// The hawking stops, each before a house's door and facing it: the bakery, the smith's, the
/// potter's, the reeve's, the Marshes', and the Brands' and the Vells' at the lane's end.
pub const STOPS: [([f64; 2], [f32; 2]); 6] = [
    ([21.0, 3.6], [0.0, 1.0]),
    ([11.5, -3.6], [0.0, -1.0]),
    ([1.5, -3.6], [0.0, -1.0]),
    ([-9.0, 3.6], [0.0, 1.0]),
    ([-18.5, -3.6], [0.0, -1.0]),
    ([-25.8, 0.0], [-1.0, 0.0]),
];
pub const PITCH_NAME: &str = "westend pitch";
pub const STOP_NAME: &str = "westend hawking stop";
/// What a hot pie is, and costs (chits).
pub const PIE: &str = "hot_pie";
pub const PIE_PRICE: u64 = 2;
/// The hero tosses from within this of the hat, and buys from within this of the hawker (m).
const TOSS_M: f64 = 3.0;
const BUY_M: f64 = 3.0;
/// The hero is let go this long after the pie is in their hand (s).
const BUY_AFTER: f32 = 0.5;
const TOSS_PROMPT: &str = "Toss a coin in the hat";
const BUY_PROMPT: &str = "Buy a hot pie (2 chits)";
const THANKS: [&str; 3] = ["Thank ye kindly!", "Bless you, friend!", "Much obliged!"];
const SERVED: [&str; 2] = ["There you are, hot from the oven.", "Mind, it's hot."];

/// A hat lying before a street player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hat {
    pub player: Entity,
    pub at: DVec3,
    /// The way the player faces its crowd.
    pub facing: DVec3,
}

impl Hat {
    /// Where a giver stands to toss (the crowd's side).
    pub fn stand(&self) -> DVec3 {
        self.at + self.facing * TOSS_STAND_M
    }
}

/// A hawker crying at a stop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seller {
    pub who: Entity,
    pub at: DVec3,
    /// The way it faces (the doors).
    pub facing: DVec3,
    pub ware: Ware,
}

impl Seller {
    /// Where a buyer stands, before it.
    pub fn front(&self) -> DVec3 {
        self.at + self.facing * f64::from(clip::BUYER_AHEAD)
    }
}

/// What the hero does in the lane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    Toss(Hat),
    Buy(Seller),
}

/// The hero at it (held still while it plays).
#[derive(Resource, Debug, Clone, Copy)]
pub struct AtStreet {
    pub act: Act,
    pub t: f32,
    done: bool,
}

/// The hero's coins and pies, for the log.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct Given {
    pub coins: u32,
    pub pies: u32,
}

/// The hero's use point in the lane: on a hat or on a hawker.
#[derive(Component, Debug, Clone, Copy, Default)]
struct Aim {
    pick: Option<Act>,
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn says(world: &mut World, who: Entity, to: Entity, line: &str) {
    let name = name_of(world, who);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(to),
        ..SpokenLine::new(who, name, line)
    });
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// A point of the lane's frame on the ground, world.
pub fn lane_point(site: &Site, at: [f64; 2]) -> DVec3 {
    site.at(lane(at[0], at[1]))
}

/// A direction of the lane's frame, world.
pub fn lane_dir(d: [f32; 2]) -> Vec3 {
    Quat::from_rotation_y(LANE_YAW.to_radians()) * Vec3::new(d[0], 0.0, d[1])
}

/// A spot facing `facing` (its −Z, as NPC AI reads spots).
fn spot_turn(facing: Vec3) -> Quat {
    Quat::from_rotation_y((-facing.x).atan2(-facing.z))
}

/// The pitches and the hawking stops along the lane (world frame, after the West End).
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let spots = PITCHES
        .iter()
        .enumerate()
        .map(|(k, (at, f))| (format!("{PITCH_NAME} {}", k + 1), *at, *f, PITCH_KIND))
        .chain(
            STOPS
                .iter()
                .enumerate()
                .map(|(k, (at, f))| (format!("{STOP_NAME} {}", k + 1), *at, *f, STOP_KIND)),
        );
    for (name, at, f, kind) in spots {
        world.spawn((
            Name::new(name),
            Transform::from_translation(lane_point(&site, at))
                .with_rotation(spot_turn(lane_dir(f))),
            UseSpot {
                kind: SpotKind::Other(kind.into()),
                owner: String::new(),
                hours: [0.0, 0.0],
                action: String::new(),
                room: LANE.into(),
            },
        ));
    }
}

/// The hats lying before the street players now.
pub fn hats(world: &World) -> Vec<Hat> {
    use engine_npc::busker::Stage;
    world
        .get_resource::<Busking>()
        .map(|b| {
            b.shows
                .iter()
                .filter(|s| !matches!(s.stage, Stage::Going { .. } | Stage::Gather { .. }))
                .map(|s| Hat {
                    player: s.player,
                    at: s.hat(),
                    facing: s.pitch.facing,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The hawkers crying hot pies at a stop now, with nobody of the street at them.
pub fn sellers(world: &World) -> Vec<Seller> {
    world
        .get_resource::<Hawkers>()
        .map(|h| {
            h.rounds
                .iter()
                .filter(|r| r.crying() && r.ware == Ware::Pies)
                .filter(|r| {
                    !h.buyers
                        .iter()
                        .any(|b| b.of == r.who && !matches!(b.stage, BuyStage::Back { .. }))
                })
                .map(|r| Seller {
                    who: r.who,
                    at: r.place,
                    facing: r.face,
                    ware: r.ware,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn busy(world: &World, h: Entity) -> bool {
    crate::dining::seated(world, h)
        || crate::beds::abed(world, h)
        || crate::woodcut::at_it(world)
        || crate::wells::at_it(world)
        || crate::stocks::at_it(world)
        || crate::dancing::at_it(world)
        || crate::chapel::at_it(world)
        || crate::wedding::at_it(world)
        || crate::firepit::at_it(world)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::reactions::holding(world)
        || crate::rest::fight_on(world)
        || world.get::<crate::riding::Mounted>(h).is_some()
}

/// Whether the hero is tossing a coin or buying a pie.
pub fn at_it(world: &World) -> bool {
    world.contains_resource::<AtStreet>()
}

fn chits(world: &World, h: Entity) -> u64 {
    world
        .get::<engine_rpg::Belongings>(h)
        .map_or(0, |b| b.chits)
}

fn hold_still(world: &mut World, h: Entity) {
    if world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out)
    {
        let _ = call_api(world, "rpg.arms", json!({"out": false}));
    }
    let mut ent = world.entity_mut(h);
    ent.remove::<PlayerControlled>();
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = true;
        m.reset_motion();
    }
    if let Some(mut i) = ent.get_mut::<MoveIntent>() {
        *i = MoveIntent::default();
    }
}

fn let_go(world: &mut World, h: Entity) {
    let mut ent = world.entity_mut(h);
    ent.insert(PlayerControlled::default());
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = false;
        m.reset_motion();
    }
}

fn feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

/// The hero steps up to `hat` where the crowd's givers stand and flicks a chit in. False if
/// busy, at it already, too far, or without a chit.
pub fn toss(world: &mut World, h: Entity, hat: Hat) -> bool {
    if at_it(world) || busy(world, h) || chits(world, h) < 1 {
        return false;
    }
    let Some(me) = feet(world, h) else {
        return false;
    };
    if flat(me, hat.at) > TOSS_M {
        return false;
    }
    hold_still(world, h);
    crate::flow::place_hero(world, h, hat.stand(), (-hat.facing).as_vec3());
    trigger(world, h, "toss_coin");
    world.insert_resource(AtStreet {
        act: Act::Toss(hat),
        t: 0.0,
        done: false,
    });
    true
}

/// The hero steps up before `s` and buys a hot pie: the purse out and two chits counted into
/// the hand while the pie comes out of the crate. False if busy, at it, too far, short of
/// money, or for the milk.
pub fn buy(world: &mut World, h: Entity, s: Seller) -> bool {
    if s.ware != Ware::Pies || at_it(world) || busy(world, h) || chits(world, h) < PIE_PRICE {
        return false;
    }
    let Some(me) = feet(world, h) else {
        return false;
    };
    if flat(me, s.at) > BUY_M {
        return false;
    }
    hold_still(world, h);
    crate::flow::place_hero(world, h, s.front(), (-s.facing).as_vec3());
    trigger(world, h, "pay");
    trigger(world, s.who, "serve_wares");
    world.insert_resource(AtStreet {
        act: Act::Buy(s),
        t: 0.0,
        done: false,
    });
    true
}

/// The chit lands in the hat: one more in it (NPC AI's count, drawn there), the hero a chit
/// poorer, the player's thanks.
fn coin_in(world: &mut World, h: Entity, hat: Hat) {
    if let Some(mut b) = world.get_resource_mut::<Busking>()
        && let Some(s) = b.shows.iter_mut().find(|s| s.player == hat.player)
    {
        s.coins += 1;
    }
    let _ = call_api(world, "rpg.pay", json!({"who": h.to_bits(), "amount": 1}));
    let n = {
        let mut g = world.get_resource_or_insert_with(Given::default);
        g.coins += 1;
        g.coins
    };
    world.write_message(StoryEvent {
        kind: "toss_coin".into(),
        actor: Some(h),
        target: Some(hat.player),
        item: "chit".into(),
        place: String::new(),
        amount: 1.0,
    });
    says(
        world,
        hat.player,
        h,
        THANKS[(n as usize - 1) % THANKS.len()],
    );
}

/// The pie in the hero's hand: two chits paid, the pie in the pack, the baker's word.
fn pie_handed(world: &mut World, h: Entity, s: Seller) {
    let _ = call_api(
        world,
        "rpg.pay",
        json!({"who": h.to_bits(), "amount": PIE_PRICE}),
    );
    let _ = call_api(
        world,
        "rpg.give",
        json!({"who": h.to_bits(), "item": PIE, "count": 1}),
    );
    let n = {
        let mut g = world.get_resource_or_insert_with(Given::default);
        g.pies += 1;
        g.pies
    };
    world.write_message(StoryEvent {
        kind: "buy".into(),
        actor: Some(h),
        target: Some(s.who),
        item: PIE.into(),
        place: String::new(),
        amount: PIE_PRICE as f64,
    });
    says(world, s.who, h, SERVED[(n as usize - 1) % SERVED.len()]);
}

/// The hero's act in the lane: the coin in at the toss's moment, the pie handed at the serve's,
/// the keys given back after (`Update`).
fn acting(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(mut a) = world.get_resource::<AtStreet>().copied() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<AtStreet>();
        return;
    };
    a.t += dt;
    let (at, end) = match a.act {
        Act::Toss(_) => (COIN_AT_S as f32, TOSS_S as f32),
        Act::Buy(_) => (clip::WARE_HANDED, clip::WARE_HANDED + BUY_AFTER),
    };
    if !a.done && a.t >= at {
        a.done = true;
        match a.act {
            Act::Toss(hat) => coin_in(world, h, hat),
            Act::Buy(s) => pie_handed(world, h, s),
        }
    }
    if a.t >= end {
        world.remove_resource::<AtStreet>();
        let_go(world, h);
        return;
    }
    world.insert_resource(a);
}

/// The use point on the nearest hat within reach (a chit in hand), else on the nearest pie
/// hawker crying (`Update`).
fn prompts(world: &mut World) {
    let h = hero(world);
    let me = h.and_then(|h| feet(world, h));
    let free = h.is_some_and(|h| !busy(world, h)) && !at_it(world);
    let money = h.map_or(0, |h| chits(world, h));
    let pick = match me {
        Some(me) if free => {
            let hat = hats(world)
                .into_iter()
                .filter(|t| money >= 1 && flat(me, t.at) < TOSS_M)
                .min_by(|a, b| flat(me, a.at).total_cmp(&flat(me, b.at)))
                .map(Act::Toss);
            hat.or_else(|| {
                sellers(world)
                    .into_iter()
                    .filter(|s| money >= PIE_PRICE && flat(me, s.at) < BUY_M)
                    .min_by(|a, b| flat(me, a.at).total_cmp(&flat(me, b.at)))
                    .map(Act::Buy)
            })
        }
        _ => None,
    };
    let aim = world
        .query_filtered::<Entity, With<Aim>>()
        .iter(world)
        .next();
    let aim = match (aim, pick) {
        (Some(a), _) => a,
        (None, Some(_)) => world
            .spawn((
                Name::new("in the lane"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                Aim::default(),
                Interactable {
                    enabled: false,
                    ..Interactable::new(TOSS_PROMPT).reach(TOSS_M as f32)
                },
            ))
            .id(),
        (None, None) => return,
    };
    let (point, verb) = match pick {
        Some(Act::Toss(t)) => (Some(t.at + DVec3::Y * 0.15), TOSS_PROMPT),
        Some(Act::Buy(s)) => (Some(s.at + DVec3::Y * 1.2), BUY_PROMPT),
        None => (None, TOSS_PROMPT),
    };
    if let Some(p) = point {
        let t = Transform::from_translation(p);
        world.entity_mut(aim).insert((t, GlobalTransform::from(t)));
    }
    if let Some(mut a) = world.get_mut::<Aim>(aim) {
        a.pick = pick;
    }
    if let Some(mut i) = world.get_mut::<Interactable>(aim) {
        if i.enabled != pick.is_some() {
            i.enabled = pick.is_some();
        }
        if i.verb != verb {
            i.verb = verb.to_string();
        }
    }
}

/// The use key in the lane (`Update`).
fn use_street(mut commands: Commands, mut used: MessageReader<Interact>, aims: Query<&Aim>) {
    for u in used.read() {
        let Ok(a) = aims.get(u.target) else { continue };
        let Some(pick) = a.pick else { continue };
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if hero(world) != Some(actor) {
                return;
            }
            match pick {
                Act::Toss(hat) => toss(world, actor, hat),
                Act::Buy(s) => buy(world, actor, s),
            };
        });
    }
}

/// The players, the hawkers, the buyers and the hero, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let shows: Vec<String> = world
        .get_resource::<Busking>()
        .map(|b| {
            b.shows
                .iter()
                .map(|s| {
                    format!(
                        "{} {} {:?} crowd {} givers {} coins {}",
                        name_of(world, s.player),
                        s.act.name(),
                        s.stage,
                        s.crowd.len(),
                        s.givers.len(),
                        s.coins
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let booths = world.get_resource::<Busking>().map(|b| b.booths.len());
    let rounds: Vec<String> = world
        .get_resource::<Hawkers>()
        .map(|h| {
            h.rounds
                .iter()
                .map(|r| {
                    format!(
                        "{} {} {:?} sold {} stops left {}",
                        name_of(world, r.who),
                        r.ware.name(),
                        r.stage,
                        r.sold,
                        r.stops.len()
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let buyers: Vec<String> = world
        .get_resource::<Hawkers>()
        .map(|h| {
            h.buyers
                .iter()
                .map(|b| format!("{} {:?}", name_of(world, b.who), b.stage))
                .collect()
        })
        .unwrap_or_default();
    let given = world.get_resource::<Given>().copied().unwrap_or_default();
    let act = world.get_resource::<AtStreet>().map(|a| (a.act, a.t));
    let prompt = world
        .query::<(&Aim, &Interactable)>()
        .iter(world)
        .next()
        .map(|(_, i)| (i.enabled, i.verb.clone()));
    let spots = world
        .query::<&UseSpot>()
        .iter(world)
        .filter(|s| matches!(&s.kind, SpotKind::Other(k) if k == PITCH_KIND || k == STOP_KIND))
        .count();
    format!(
        "shows {shows:?} booths {booths:?}; rounds {rounds:?} buyers {buyers:?}; hero coins {} \
         pies {} act {act:?} prompt {prompt:?}; spots {spots}",
        given.coins, given.pies
    )
}

/// The lane's systems.
pub fn register(app: &mut App) {
    app.init_resource::<Given>();
    app.add_systems(Update, (prompts, use_street, acting).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::message::{MessageCursor, Messages};
    use engine::core::time::TimeSource;
    use engine_npc::hawker::{Round, Stage};
    use engine_rpg::RpgRecords;

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        app.add_message::<AnimationTrigger>()
            .add_message::<SpokenLine>()
            .add_message::<StoryEvent>();
        app.init_resource::<Busking>().init_resource::<Hawkers>();
        register(&mut app);
        app
    }

    fn run(app: &mut App, secs: f32, cursor: &mut MessageCursor<AnimationTrigger>) -> Vec<String> {
        let mut out = Vec::new();
        for _ in 0..(secs * 20.0).round() as usize {
            app.update();
            let m = app.world.resource::<Messages<AnimationTrigger>>();
            out.extend(cursor.read(m).map(|t| t.name.clone()));
        }
        out
    }

    fn the_hero(app: &mut App, feet: DVec3) -> Entity {
        let t = Transform::from_translation(feet + DVec3::Y * 0.95);
        let mut bag = engine_rpg::Belongings::default();
        bag.chits += 5;
        app.world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                PlayerControlled::default(),
                Mover::default(),
                bag,
                t,
                GlobalTransform::from(t),
            ))
            .id()
    }

    /// The lane gets its two pitches and its six stops, each facing as laid out.
    #[test]
    fn the_lane_gets_its_pitches_and_its_stops() {
        let mut app = app();
        app.world.insert_resource(Site::default());
        build(&mut app.world);
        let site = Site::default();
        let mut q = app.world.query::<(&UseSpot, &Transform)>();
        let spots: Vec<(UseSpot, Transform)> =
            q.iter(&app.world).map(|(s, t)| (s.clone(), *t)).collect();
        let of = |kind: &str| {
            spots
                .iter()
                .filter(|(s, _)| s.kind == SpotKind::Other(kind.into()))
                .collect::<Vec<_>>()
        };
        assert_eq!(of(PITCH_KIND).len(), 2);
        assert_eq!(of(STOP_KIND).len(), 6);
        for (at, f) in PITCHES.iter().chain(STOPS.iter()) {
            let p = lane_point(&site, *at);
            let (_, t) = spots
                .iter()
                .find(|(_, t)| (t.translation - p).length() < 1e-6)
                .expect("a spot there");
            let facing = t.rotation * Vec3::NEG_Z;
            assert!(facing.dot(lane_dir(*f)) > 0.999, "{facing}");
        }
    }

    /// A chit tossed at a hat: the toss played, a chit gone, the player's thanks, the keys back.
    /// A pie bought from a hawker crying: the purse out, the serve played on the hawker, two
    /// chits paid and the pie in the pack. Not from one serving someone else.
    #[test]
    fn a_coin_in_the_hat_and_a_pie_from_the_crate() {
        let mut app = app();
        let player = app.world.spawn(Name::new("Pell Wainer")).id();
        let hat = Hat {
            player,
            at: DVec3::new(0.0, 0.0, 1.25),
            facing: DVec3::Z,
        };
        let h = the_hero(&mut app, DVec3::new(0.4, 0.0, 3.0));
        let mut cursor = MessageCursor::<AnimationTrigger>::default();
        app.update();
        assert!(toss(&mut app.world, h, hat));
        assert!(!toss(&mut app.world, h, hat), "once at a time");
        let stood = feet(&app.world, h).unwrap();
        assert!(
            (stood - hat.stand()).length() < 1e-4,
            "at the givers' place: {stood}"
        );
        let fired = run(&mut app, TOSS_S as f32 + 0.1, &mut cursor);
        assert!(fired.iter().any(|n| n == "toss_coin"), "{fired:?}");
        assert_eq!(app.world.get::<engine_rpg::Belongings>(h).unwrap().chits, 4);
        assert_eq!(app.world.resource::<Given>().coins, 1);
        assert!(!at_it(&app.world));
        assert!(
            app.world.get::<PlayerControlled>(h).is_some(),
            "the keys back"
        );

        let rolf = app.world.spawn(Name::new("Rolf Brisk")).id();
        let round = |at: DVec3| Round {
            who: rolf,
            ware: Ware::Pies,
            window: 0,
            stops: Vec::new(),
            stage: Stage::Crying {
                since: 0.0,
                cries: 1,
            },
            place: at,
            face: DVec3::NEG_Z,
            sold: 0,
        };
        let at = DVec3::new(1.0, 0.0, 4.5);
        app.world.resource_mut::<Hawkers>().rounds.push(round(at));
        let sellers = sellers(&app.world);
        assert_eq!(sellers.len(), 1);
        let s = sellers[0];
        assert!(buy(&mut app.world, h, s));
        let stood = feet(&app.world, h).unwrap();
        assert!((stood - s.front()).length() < 1e-4, "before him: {stood}");
        let fired = run(&mut app, clip::WARE_HANDED + BUY_AFTER + 0.1, &mut cursor);
        assert!(fired.iter().any(|n| n == "pay"), "{fired:?}");
        assert!(fired.iter().any(|n| n == "serve_wares"), "{fired:?}");
        let bag = app.world.get::<engine_rpg::Belongings>(h).unwrap();
        assert_eq!(bag.chits, 2);
        assert_eq!(bag.count(PIE), 1);
        assert!(app.world.get::<PlayerControlled>(h).is_some());
        // The milk isn't for the hero.
        let milk = Seller {
            ware: Ware::Milk,
            ..s
        };
        assert!(!buy(&mut app.world, h, milk));
    }
}
