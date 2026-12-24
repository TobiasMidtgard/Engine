//! Renders people made by 3D generators walking and crouching on the engine's rigs,
//! offscreen, beside a person on its own hand-made rig.
//!
//! ```text
//! cargo run -p engine_anim --example generated_shots --release -- <lineup|film|greet|jobs|merry|inn|probe|animals|animal_probe|animal_dump|animal_film|robe|hands|finger_probe|animal_gaits> <models_dir> [out_dir] [width] [height]
//! ```
//!
//! `models_dir` holds generator-style files (any of them may be missing):
//! * `wizard.glb`: a Tripo model rigged with Mixamo bones;
//! * `athlete_unrigged.glb`: a body with no bones (as Hunyuan3D exports, or Tripo without
//!   rigging), turned to face +X;
//! * `walker_mixamo.glb`: a body rigged with Mixamo bone names (as Tripo's rigging exports
//!   with the Mixamo spec), turned to face +X;
//! * `walker_unrigged.glb`: the same body with no bones.
//!
//! * `lineup`: the people standing, walking (three frames) and crouched, from ahead and
//!   behind, the hand-rigged athlete first.
//! * `film`: frames at 30 fps (`film_000.png`..) of the first person (the wizard) standing,
//!   walking, stopping, crouching, standing up and running, the camera alongside.
//! * `greet`: frames at 30 fps of the wizard walking up waving, then kneeling by the dead
//!   with a hand on them (`GREET_OFF`: no wave, kneeling in prayer).
//! * `jobs`: the wizard at each villager's work (hammer, hoe, cook, ... mourn, surrender);
//!   `JOB_ONLY=sit,pray` picks jobs, `JOB_CAM=x,y,z` moves the camera, `JOB_MODEL=<file>` and
//!   `JOB_HEIGHT` film another person. Prints each one's most stretched triangles.
//! * `probe`: load each file and print what the importer made of it.
//! * `animals`: generated-style animals on the engine's rigs beside the engine's own
//!   (`fox_khronos.glb`, a rigged fox; `horse_unrigged/horse_unrigged.gltf`, a horse with no
//!   bones on the deer's rig): standing, walking, grazing and lying, from the side.
//! * `animal_probe`: rig each animal file and print where its landmarks are.
//! * `animal_dump`: each animal file's fitted bones and some of its vertices, as JSON.
//! * `hands`: each person's right hand close up, open and closed.
//! * `animal_gaits`: one animal (`GAIT_ANIMAL`) walking, trotting and turning, followed.
//! * `finger_probe`: rig the scans with their bones stripped and print how far each traced
//!   finger joint lands from the joint in the same scan's own rig.
//! * `robe`: frames at 30 fps close on the first person's legs from the side, walking then
//!   running (a robe swinging).
//! * `animal_film`: frames at 30 fps of the horse walking, grazing and lying down.
//! * `merry`: a rest day on the green: eight people dance a branle ring round a piper, three
//!   look on clapping and a child counts at a tree (Rocketbox people in `models_dir`, see
//!   [`merry_people`]). Stills at `MERRY_AT` seconds (`wide`, `hands`, `piper`, `clap`,
//!   `count`), or with `MERRY_FILM=1` frames at 30 fps circling the ring; `MERRY_OFF=1` leaves
//!   the merrymaking parameters down (as before the module played them).
//! * `inn`: an evening at the inn with the same people: two sing at a table and toast, a
//!   drunk weaves past, two brawl in a ring of three cheering until one is knocked down.
//!   Stills (`wide`, `table`, `drunk`, `brawl`, `cheer`, `down`) at their own moments, or with
//!   `INN_FILM=1` frames at 30 fps; `INN_OFF=1` sets no parameters and sends no punches (as
//!   before the module played them).
//! * `water`: by the water with the same people: one fishes from the bank, one sits on its
//!   edge, a child skips stones, one rows a boat, one fishes from another, one hauls a rope
//!   ferry across. Stills at their own moments, or with `WATER_FILM=1` frames at 30 fps;
//!   `WATER_OFF=1` sets no parameters and sends no triggers (as before the module played
//!   them).
//! * `market`: market day and the stocks with the same people: two stalls with shoppers who
//!   pay and stallholders who hand their wares over, one in the stocks locked in by a guard,
//!   jeered and pelted by the crowd, and given water by kin. Stills at their own moments, or
//!   with `MARKET_FILM=1` frames at 30 fps; `MARKET_OFF=1` sets no parameters and sends no
//!   triggers (as before the module played them).
//! * `rites`: a wedding at a church door and a funeral going by with the same people: the
//!   couple hold hands, a ring is given, the guests cheer, the two walk out arm in arm through
//!   grain thrown over them and the guests drink their health; four bearers lift a coffin off
//!   its trestles, carry it past a boy who bows, set it down over the grave and lower it.
//!   Stills at their own moments (`RITES_ONLY=a,b` for some), or with `RITES_FILM=1` frames at
//!   30 fps; `RITES_OFF=1` sets no parameters and sends no triggers (as before the module
//!   played them).
//! * `town`: wash day at a cottage and the crier in the square with the same people: the
//!   washer carries the washing out on the hip, kneels at the tub to wash and beat it, pegs
//!   two pieces out on the line and takes one in; the crier rings the bell, unrolls the
//!   proclamation, reads it out and rolls it up. Stills at their own moments (`TOWN_ONLY=a,b`
//!   for some), or with `TOWN_FILM=1` frames at 30 fps; `TOWN_OFF=1` sets only the game's
//!   `basket` (as before the module played the rest).
//! * `fields`: the farming year and fetching water: two reapers cutting into the standing
//!   corn with sickles and stepping on, a binder behind them tying sheaves and laying them
//!   down, a sower broadcasting seed from the seed-lip as he walks the land, a hoer weeding the
//!   bean rows a step at a time; one winding the bucket up the well on the windlass and
//!   carrying the pails home to set them down at the door, one dipping pails at the pond.
//!   Stills at their own moments (`FIELDS_ONLY=a,b` for some), or with `FIELDS_FILM=1` frames
//!   at 30 fps; `FIELDS_OFF=1` sets only the chores' `hoe` (as before the module played the
//!   rest).
//! * `haul`: three porters in a warehouse yard lift a crate, a sack and a barrel, carry them
//!   across and set them down at a shop's doorsteps. Stills at their own moments
//!   (`HAUL_ONLY=a,b` for some), or with `HAUL_FILM=1` frames at 30 fps; `HAUL_OFF=1` sends no
//!   triggers and draws the goods fixed to the body as the game did (`HAUL_NPC_PIECE=1` that
//!   alone).
//! * `lamps`: a street at dusk, the lamplighter going down one side lighting the lamps with
//!   its pole and another down the other side putting them out. Stills at their own moments
//!   (`LAMPS_ONLY=a,b` for some, though a run without it draws every prop), or with
//!   `LAMPS_FILM=1` frames at 30 fps; `LAMPS_OFF=1` sets no parameters and sends no triggers
//!   (as before the module played them).
//! * `busker`: street players in a market square, a juggler keeping three balls going before
//!   its ring of onlookers and a puppeteer working two glove puppets in its striped booth; the
//!   hat laid down, gasps and laughs, the bow to the clapping, two givers tossing coins in, the
//!   hat picked up. Stills at their own moments (`BUSK_ONLY=a,b` for some), or with
//!   `BUSK_FILM=1` frames at 30 fps; `BUSK_OFF=1` sets no parameters and sends no triggers, and
//!   draws the balls and the puppets on their own as the game did.
//! * `cutpurse`: a crowd round a juggler, a cutpurse slipping in behind one of them and
//!   cutting the purse from its belt, away with it till the watchman steps out and its hands
//!   go up, and the one robbed patting for the purse that is gone. Stills at their own moments
//!   (`NIP_ONLY=a,b` for some), or with `NIP_FILM=1` frames at 30 fps; `NIP_OFF=1` sets no
//!   parameters and sends no triggers (the purse just gone at the cut, as the game had it).
//! * `inn_dog`: the inn's yard, its dog trotting up to the cook to beg, the scrap tossed and
//!   snapped out of the air, wagging; then over to a guest who crouches to pat it, a play bow
//!   and a bark. Stills at their own moments (`DOG_ONLY=a,b` for some), or with `DOG_FILM=1`
//!   frames at 30 fps; `DOG_OFF=1` sends no triggers (the scrap thrown to the ground, as the
//!   game had it).
//! * `yardwork`: chores at a house front: sweeping before the door with a besom, a neighbour
//!   coming by to wave and talk while the sweeper leans on the besom, a cloth shaken out at the
//!   window, and firewood split at a block, the pieces gathered up and carried in. Stills at
//!   their own moments (`YARD_ONLY=a,b` for some), or with `YARD_FILM=1` frames at 30 fps;
//!   `YARD_OFF=1` sets only the `lean` the game already had (a lean against no wall) and
//!   sends no triggers.
//! * `hawkers`: a street of hawkers: a pie-man with a crate of pies on his arms and a
//!   milk-woman who sets her pails down, each crying the wares down the street, then serving
//!   a buyer (a pie off the crate held out on the palm; milk dipped with a tin measure and
//!   poured into the buyer's jug on an upturned crate), the buyers paying. Stills at their own
//!   moments (`HAWK_ONLY=a,b` for some), or with `HAWK_FILM=1` frames at 30 fps; `HAWK_OFF=1`
//!   plays only what the game had (the carrying, setting the pails down, paying).
//! * `shower`: townsfolk caught in the street by a shower run for two doorways with a hand
//!   over the head, shake the wet off under the lintels and wait with their arms folded; when
//!   it stops they step out, a hand held out to feel for rain, and go. Stills at their own
//!   moments (`SHOWER_ONLY=a,b` for some), or with `SHOWER_FILM=1` frames at 30 fps;
//!   `SHOWER_OFF=1` plays only what the game had (the running and the folded arms).
//! * `delve`: a dungeon hall lit by torches: a delver walking it with a torch held up, a miner
//!   at a seam of ore, a lever hauled down to lift an iron gate, a lock picked on one knee (a
//!   pick snaps) and a chest opened and a purse taken out. Stills at their own moments
//!   (`DELVE_ONLY=a,b` for some), or with `DELVE_FILM=1` frames at 30 fps; `DELVE_OFF=1` sets
//!   no parameters and sends no triggers.
//! * `smithy`: a smithy and an alchemist's corner lit by the forge: iron hammered on the anvil
//!   with sparks and quenched with steam, the bellows pumped, herbs ground in a mortar and a
//!   potion poured into a vial. Stills at their own moments (`SMITHY_ONLY=a,b` for some), or
//!   with `SMITHY_FILM=1` frames at 30 fps; `SMITHY_OFF=1` sets no parameters and sends no
//!   triggers.
//! * `snow`: a snow day in a street: a snowball rolled up big, snow packed onto a snowman, a
//!   ball lifted onto a snowman's base, and a snowball fight. Stills at their own moments
//!   (`SNOW_ONLY=a,b` for some), or with `SNOW_FILM=1` frames at 30 fps; `SNOW_OFF=1` sets no
//!   parameters and sends no triggers.
//! * `takedowns`: stealth takedowns from behind in a castle yard at sundown: a guard choked
//!   out and laid on his side, one knocked out with a blow to the back of the head, and one
//!   silenced with a hand over the mouth and a dagger. Stills at their own moments
//!   (`TAKEDOWNS_ONLY=a,b` for some), or with `TAKEDOWNS_FILM=1` frames at 30 fps;
//!   `TAKEDOWNS_OFF=1` sends no triggers.
//! * `traps`: traps in a pine wood of an afternoon: a trap set and taken back, a clockwork
//!   decoy wound and let go, a man caught by the leg wrenching free, a woman in a cage.
//!   Stills at their own moments (`TRAPS_ONLY=a,b` for some), or with `TRAPS_FILM=1` frames
//!   at 30 fps; `TRAPS_OFF=1` sends no triggers and sets no params.
//! * `carry`: bodies carried off by night in a guardhouse yard: one hauled over a shoulder,
//!   carried across and laid down, one face down lifted and dumped onto a straw cart, a dead
//!   one lifted and laid on his other side. Stills at their own moments (`CARRY_ONLY=a,b` for
//!   some), or with `CARRY_FILM=1` frames at 30 fps; `CARRY_OFF=1` sends no carry triggers.
//! * `pikes`: a house raising: three neighbours heave a timber bent upright with pike poles,
//!   walking in under it as it rises. Stills at their own moments (`PIKES_ONLY=a,b` for some),
//!   or with `PIKES_FILM=1` frames at 30 fps; `PIKES_OFF=1` heaves with the boat-hook push.
//! * `missed`: takedowns gone wrong and on sleepers in a barracks by lamplight: a choke
//!   broken with an elbow, a knife twisted out of the hand, two sleepers smothered and
//!   stabbed. Stills at their own moments (`MISSED_ONLY=a,b` for some), or with
//!   `MISSED_FILM=1` frames at 30 fps; `MISSED_OFF=1` plays the takedowns that always work.
//! * `search`: guards searching a stable yard by night: listening, looking round, peeking
//!   round a wall's end, looking under a cot, prodding the hay, a wary walk, giving up.
//!   Stills at their own moments (`SEARCH_ONLY=a,b` for some), or with `SEARCH_FILM=1`
//!   frames at 30 fps; `SEARCH_OFF=1` has them stand and walk as before.
//! * `alarm`: raising the alarm in a barracks yard by night: a guard spots someone at the
//!   gate and points and shouts, one blows a horn with a torch in the other hand, one hauls
//!   on the bell's rope, a sleeper is shaken awake and another jolted awake by the bell and
//!   both get out of their cots, a watchman walks by with a lantern. Stills at their own
//!   moments (`ALARM_ONLY=a,b` for some), or with `ALARM_FILM=1` frames at 30 fps;
//!   `ALARM_OFF=1` plays what there was before (a call out, sleepers rising by `sleep`).
//! * `brigade`: a bucket chain from a well to a burning shed, each full bucket handed on from
//!   one to the next and thrown by the last, and one beating flames in the grass with a green
//!   bough. Stills at their own moments (`BRIGADE_ONLY=a,b` for some), or with
//!   `BRIGADE_FILM=1` frames at 30 fps; `BRIGADE_OFF=1` plays the chain as it was.
//! * `drops`: takedowns dropped from above in a castle yard at sundown: one steps off a wall
//!   onto a guard's back and rides him down to pin him, another drops with a dagger. Stills at
//!   their own moments (`DROPS_ONLY=a,b` for some), or with `DROPS_FILM=1` frames at 30 fps;
//!   `DROPS_OFF=1` plays what there was before (the knockout from behind from the landing).
//! * `drags`: two of the fallen pulled clear of a burning street by the armpits, each
//!   rescuer walking up, squatting at the head, hauling the chest up and walking backward
//!   bent low with it to the cart, then lowering it. Stills at their own moments
//!   (`DRAGS_ONLY=a,b` for some), or with `DRAGS_FILM=1` frames at 30 fps; `DRAGS_OFF=1`
//!   plays what there was before (the body's root slid along after a rescuer backing away).
//! * `supports`: two hurt men sitting slumped in a lane after a brawl, each helped up with an
//!   arm over a friend's shoulders and walked off leaning on him, limping. Stills at their own
//!   moments (`SUPPORTS_ONLY=a,b` for some), or with `SUPPORTS_FILM=1` frames at 30 fps;
//!   `SUPPORTS_OFF=1` plays what there was before (each gets up alone and limps beside his
//!   friend).
//! * `stretchers`: the wounded carried in on stretchers across an infirmary courtyard, two
//!   bearers to each, walking up to their ends, lifting together, carrying in step and
//!   setting it down. Stills at their own moments (`STRETCHERS_ONLY=a,b` for some), or with
//!   `STRETCHERS_FILM=1` frames at 30 fps; `STRETCHERS_OFF=1` plays what there was before (the
//!   stretcher slid along between bearers walking as usual).
//! * `fallen`: after a scuffle in a farmyard, a choked man rolled onto his face and dragged
//!   clear, a knifed one rolled over, one knocked flat coming round and sitting up holding
//!   his head, another coming round against a bale and helped home. Stills at their own
//!   moments (`FALLEN_ONLY=a,b` for some), or with `FALLEN_FILM=1` frames at 30 fps;
//!   `FALLEN_OFF=1` plays what there was before (no roll, so no drag; straight up when they
//!   come round).
//! * `wary`: a village lane of a morning, a guard who glances past a man stepping out from
//!   behind crates, looks again, leans in to peer, and backs away with his hands open as the
//!   man comes on with a knife out; a stallholder who looks twice at a shouting customer and
//!   talks him down, hands open. Stills at their own moments (`WARY_ONLY=a,b` for some), or
//!   with `WARY_FILM=1` frames at 30 fps; `WARY_OFF=1` plays what there was before (no second
//!   look; walking backward with the arms hanging).
//! * `loading`: outside a village gate, a man thrown from an overturned cart lies on his
//!   back; two bearers squat beside him, slide their hands under his shoulders and knees,
//!   lift him, step in and lay him on the stretcher, then go round to its ends and carry him
//!   off. Stills at their own moments (`LOADING_ONLY=a,b` for some), or with
//!   `LOADING_FILM=1` frames at 30 fps; `LOADING_OFF=1` plays what there was before (the body
//!   put on the stretcher in a blink).
//! * `cloak`: in an alley behind an inn of a late afternoon, a guard lies knocked out on his
//!   back on his red cloak; a thief kneels at his shoulder, lifts it, draws one arm out, rolls
//!   him away and tugs the cloak from under him, lays him back, draws the other arm out and
//!   goes off with the cloak bundled in his hand. Stills at their own moments
//!   (`CLOAK_ONLY=a,b` for some), or with `CLOAK_FILM=1` frames at 30 fps; `CLOAK_OFF=1` plays
//!   what there was before (the thief stands over him and the cloak jumps into his hand).
//! * `first_aid`: in the yard of a field hospital of a grey morning, two hurt men lie on
//!   their backs on blankets; a helper kneels at one, presses the wound on his thigh, lifts
//!   the knee and winds a bandage round it and ties it off, and another raises the other's
//!   head and gives him water from a flask. Stills at their own moments (`AID_ONLY=a,b` for
//!   some), or with `AID_FILM=1` frames at 30 fps; `AID_OFF=1` plays what there was before
//!   (the helpers stand over them and the bandage appears in a blink).
//! * `frisk`: on a forest road of an evening, a pedlar lies knocked down on his back by his
//!   tipped handcart; a footpad comes out of the trees, kneels at his hip, pats down his chest,
//!   slips a hand under his coat, pats his hips, finds the purse at his belt, tugs it free,
//!   weighs it and goes back into the wood. Stills at their own moments (`PURSE_ONLY=a,b`
//!   for some), or with `PURSE_FILM=1` frames at 30 fps; `PURSE_OFF=1` plays what there was
//!   before (the footpad stands over him and the purse jumps into his hand).
//! * `tie`: in a stable yard of a morning, a horse thief lies knocked down on his face; the
//!   stable hand comes out, kneels at his hip, draws his wrists up behind his back, winds a
//!   rope round them and knots it. Stills at their own moments (`TIE_ONLY=a,b` for some), or
//!   with `TIE_FILM=1` frames at 30 fps; `TIE_OFF=1` plays what there was before (she stands
//!   over him and the rope appears in a blink).
//! * `escort`: the same yard; the thief lies tied on his face; the stable hand takes him by
//!   the collar and the rope, hauls him onto his knees and up, turns him by the rope and
//!   marches him off, a fist round his arm. Stills at their own moments (`ESCORT_ONLY=a,b`
//!   for some), or with `ESCORT_FILM=1` frames at 30 fps; `ESCORT_OFF=1` plays what there was
//!   before (no way to get a tied man up: he is swapped for one standing free, who walks off
//!   swinging his arms beside her).
//! * `cut_free`: the stable yard at dusk; the thief stands tied by the stable; his accomplice
//!   slips up behind him, holds the rope and saws through it with a dagger; his arms spring
//!   free, he rubs his wrist and the two make off. Stills at their own moments
//!   (`FREE_ONLY=a,b` for some), or with `FREE_FILM=1` frames at 30 fps; `FREE_OFF=1` plays
//!   what there was before (the rope vanishes in a blink).
//! * `doors`: a town street of a morning; she walks up to her front door, knocks and listens,
//!   takes her key from her belt and unlocks it, pushes the door open and goes in. Stills at
//!   their own moments (`DOORS_ONLY=a,b` for some), or with `DOORS_FILM=1` frames at 30 fps;
//!   `DOORS_OFF=1` plays what there was before (the door swings open by itself).
//! * `aid_downed`: a village lane at noon; a carter faints in the road, a woman binds his
//!   thigh and gives him water where he lies, and he gets up. Stills at their own moments
//!   (`DOWNED_AID_ONLY=a,b` for some), or with `DOWNED_AID_FILM=1` frames at 30 fps;
//!   `DOWNED_AID_OFF=1` plays what there was before (the body slides into the flat-lying
//!   place first and back after).
//! * `meet`: a town square of an afternoon; two men meet and shake hands, two women run
//!   together and embrace. Stills at their own moments (`MEET_ONLY=a,b` for some), or with
//!   `MEET_FILM=1` frames at 30 fps; `MEET_OFF=1` plays what there was before (they stand
//!   face to face).
//!
//! Needs a GPU or a software Vulkan driver (lavapipe). Time runs in fixed 1/60 s steps.

use engine_anim::AnimationPlugin;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::prelude::*;
use engine_render::renderer::Renderer;
use engine_render::{RenderDisabled, capture_now};
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, BodyRequest};
use engine_world::locomotion::MoveIntent;

const STEP: f64 = 1.0 / 60.0;

struct Stage {
    app: App,
    camera: Entity,
    parked: Option<Renderer>,
    /// Render each view once (a film, where a mesh a frame behind doesn't show).
    once: bool,
}

fn stage(width: u32, height: u32) -> Stage {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = width;
        w.height = height;
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: STEP });
    app.add_plugins((WorldPlugin, RenderPlugin, AnimationPlugin));
    let w = &mut app.world;
    w.spawn((
        DirectionalLight {
            illuminance: 90_000.0,
            ..Default::default()
        },
        Transform::default().looking_at(DVec3::new(-0.45, -0.6, -0.65), Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [600.0, 600.0],
                subdivisions: 1,
            },
            StandardMaterial::hex(0x6b6250).with_roughness(0.95),
        ),
    ));
    let camera = w
        .spawn((
            Camera::perspective(32.0),
            Transform::from_xyz(0.0, 1.2, 5.0).looking_at(DVec3::new(0.0, 0.8, 0.0), Vec3::Y),
        ))
        .id();
    Stage {
        app,
        camera,
        parked: None,
        once: false,
    }
}

impl Stage {
    /// After everything is spawned: load the people's models, then park the renderer.
    fn ready(&mut self) {
        self.app.update();
        engine_anim::character::finish_loading(&mut self.app.world);
        for _ in 0..3 {
            self.app.update();
        }
        if let Some(d) = self.app.world.get_resource::<RenderDisabled>() {
            eprintln!("no GPU: {}", d.0);
            std::process::exit(1);
        }
        self.parked = self.app.world.remove_resource::<Renderer>();
        self.app
            .world
            .insert_resource(RenderDisabled("parked between shots".into()));
    }

    fn person(&mut self, at: DVec3, request: BodyRequest) -> Entity {
        let t = Transform::from_translation(at);
        self.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                request,
                AnimationParams::default(),
                MoveIntent::default(),
            ))
            .id()
    }

    fn run(&mut self, secs: f64) {
        for _ in 0..(secs / STEP).round() as usize {
            self.app.update();
        }
    }

    fn at(&self, e: Entity) -> DVec3 {
        self.app.world.get::<Transform>(e).unwrap().translation
    }

    /// Render from `eye` at `target` (world). The first view of a frame can show a mesh
    /// where it was last drawn, so each is taken twice.
    fn shoot(&mut self, path: &std::path::Path, eye: DVec3, target: DVec3) {
        let t = Transform::from_translation(eye).looking_at(target, Vec3::Y);
        let w = &mut self.app.world;
        w.entity_mut(self.camera)
            .insert((t, GlobalTransform::from(t)));
        w.remove_resource::<RenderDisabled>();
        if let Some(r) = self.parked.take() {
            w.insert_resource(r);
        }
        let takes = if self.once { 1 } else { 2 };
        for take in 0..takes {
            match capture_now(w, path) {
                Ok(_) if take + 1 == takes => println!("{}", path.display()),
                Ok(_) => {}
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        }
        self.parked = w.remove_resource::<Renderer>();
        w.insert_resource(RenderDisabled("parked between shots".into()));
    }
}

/// The people: (label, model file or a fetched person's name, height m).
fn people(models: &std::path::Path) -> Vec<(&'static str, String, f32)> {
    let file = |f: &str| models.join(f).to_string_lossy().into_owned();
    vec![
        ("wizard (Tripo, Mixamo bones)", file("wizard.glb"), 1.80),
        (
            "athlete, own rig",
            "anim/characters/athlete.glb".into(),
            1.73,
        ),
        ("athlete, no bones", file("athlete_unrigged.glb"), 1.73),
        ("walker, Mixamo bones", file("walker_mixamo.glb"), 1.80),
        ("walker, no bones", file("walker_unrigged.glb"), 1.80),
    ]
}

fn probe(models: &std::path::Path) {
    for (label, path, height) in people(models) {
        let path = engine_anim::demo::fetched_path(&path).unwrap_or(path);
        let started = std::time::Instant::now();
        match engine_anim::character::load_human_file_sized(&path, Some(height)) {
            Ok(c) => {
                let p: Vec<Vec3> = c.mesh.vertices.iter().map(|v| v.position).collect();
                let lo = p.iter().fold(f32::MAX, |m, v| m.min(v.y));
                let hi = p.iter().fold(f32::MIN, |m, v| m.max(v.y));
                let at = |b: &str| c.target.rest_model[c.target.bone(b)].t;
                println!(
                    "{label}: {} vertices, {} bones, {:.2} m tall, own clips {}, left hand at {:.2?}, \
                     left toe {:.2?}, hands rigged {}, robe chains {}, {:.1} s",
                    p.len(),
                    c.target.len(),
                    hi - lo,
                    c.rigged_like_clips,
                    at("Bip01 L Hand"),
                    at("Bip01 L Toe0"),
                    c.map.hands.len(),
                    c.skirt.as_ref().map_or(0, |r| r.chains.len()),
                    started.elapsed().as_secs_f32()
                );
            }
            Err(e) => println!("{label}: {e}"),
        }
    }
}

/// `animal_dump <models> <out>`: each loaded animal's fitted bones (rest, model space) and
/// every 5th vertex, as JSON, to check a fit by eye (scripts plot them side on).
fn animal_dump(models: &std::path::Path, out: &std::path::Path) {
    use engine_anim::build::wild;
    std::fs::create_dir_all(out).expect("output directory");
    for (i, (_, kind, path, withers)) in animal_list(models).into_iter().enumerate() {
        let Some(path) = path else { continue };
        let (skeleton, mesh) = match wild::Wild::of_kind(kind) {
            Some(k) => {
                let scale = wild::scale_for_height(k, withers);
                let Ok(a) = engine_anim::animal_model::load_animal(&path, k, scale) else {
                    continue;
                };
                (a.skeleton, a.mesh)
            }
            None => {
                let h = engine_anim::horse_model::HorseModel {
                    scale: withers / engine_anim::horse_model::FILE_WITHERS,
                    ..engine_anim::horse_model::HorseModel::new(path)
                };
                let Ok(c) = engine_anim::horse_model::load_horse(&h) else {
                    continue;
                };
                (c.logic, c.mesh)
            }
        };
        let bones: Vec<String> = skeleton
            .names
            .iter()
            .zip(&skeleton.rest_model)
            .map(|(n, t)| format!("[\"{n}\",{},{},{}]", t.t.x, t.t.y, t.t.z))
            .collect();
        let verts: Vec<String> = mesh
            .vertices
            .iter()
            .step_by(5)
            .map(|v| {
                format!(
                    "[{},{},{},{:?},{:?}]",
                    v.position[0], v.position[1], v.position[2], v.joints, v.weights
                )
            })
            .collect();
        let names: Vec<String> = mesh.joints.iter().map(|n| format!("\"{n}\"")).collect();
        let json = format!(
            "{{\"bones\":[{}],\"verts\":[{}],\"joints\":[{}]}}",
            bones.join(","),
            verts.join(","),
            names.join(",")
        );
        std::fs::write(out.join(format!("animal_{i}.json")), json).expect("write");
    }
}

/// Finger joints the auto-rig places on a boneless copy against the same model's own
/// finger bones (mm, each joint from the hand bone): walker (Mixamo bones), athlete (own rig).
fn finger_probe(models: &std::path::Path) {
    let list = people(models);
    for (rigged, bare) in [(3, 4), (1, 2)] {
        let load = |i: usize| {
            let (_, path, h) = &list[i];
            let path = engine_anim::demo::fetched_path(path).unwrap_or(path.clone());
            engine_anim::character::load_human_file_sized(&path, Some(*h)).expect("load")
        };
        let (a, b) = (load(rigged), load(bare));
        println!("{} against {}", list[bare].0, list[rigged].0);
        for side in ["L", "R"] {
            for bone in ["Forearm", "Hand"] {
                let name = format!("Bip01 {side} {bone}");
                let x = a.target.rest_model[a.target.bone(&name)].t;
                let y = b.target.rest_model[b.target.bone(&name)].t;
                println!(
                    "  {name}: {:.3?} vs {:.3?}, {:.1} mm",
                    x,
                    y,
                    (x - y).length() * 1000.0
                );
            }
            let tip = |c: &engine_anim::character::HumanCharacter, f: &str| {
                c.target.rest_model[c.target.bone(&format!("Bip01 {side} {f}"))].t
            };
            println!(
                "  middle knuckle: {:.3?} vs {:.3?}",
                tip(&a, "Finger2") - tip(&a, "Hand"),
                tip(&b, "Finger2") - tip(&b, "Hand")
            );
            let mut worst = 0.0f32;
            let mut sum = 0.0f32;
            let mut n = 0;
            for f in 0..5 {
                let mut row = String::new();
                for k in ["", "1", "2"] {
                    let name = format!("Bip01 {side} Finger{f}{k}");
                    let at = |c: &engine_anim::character::HumanCharacter| {
                        c.target.index_of(&name).map(|i| c.target.rest_model[i].t)
                    };
                    match (at(&a), at(&b)) {
                        (Some(x), Some(y)) => {
                            let e = (x - y).length() * 1000.0;
                            worst = worst.max(e);
                            sum += e;
                            n += 1;
                            row += &format!(" {e:5.1}");
                        }
                        _ => row += "     -",
                    }
                }
                println!("  {side} finger {f}:{row} mm");
            }
            println!(
                "  {side}: mean {:.1} mm, worst {:.1} mm",
                sum / n.max(1) as f32,
                worst
            );
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "lineup".into());
    let models = std::path::PathBuf::from(args.next().unwrap_or_else(|| "models".into()));
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "generated_shots".into()));
    let width = args.next().and_then(|a| a.parse().ok()).unwrap_or(2560);
    let height = args.next().and_then(|a| a.parse().ok()).unwrap_or(1440);
    if mode == "probe" {
        probe(&models);
        return;
    }
    if mode == "finger_probe" {
        finger_probe(&models);
        return;
    }
    if mode == "animal_probe" {
        animal_probe(&models);
        return;
    }
    if mode == "animal_dump" {
        animal_dump(&models, &out);
        return;
    }
    if mode == "animals" {
        animals(&models, &out, width, height);
        return;
    }
    if mode == "hands" {
        hands(&models, &out, width, height);
        return;
    }
    if mode == "robe" {
        robe(&models, &out, width, height);
        return;
    }
    if mode == "animal_gaits" {
        animal_gaits(&models, &out, width, height);
        return;
    }
    if mode == "horse_actions" {
        horse_actions(&models, &out, width, height);
        return;
    }
    if mode == "animal_film" {
        animal_film(&models, &out, width, height);
        return;
    }
    if mode == "film" {
        film(&models, &out, width, height);
        return;
    }
    if mode == "greet" {
        greet(&models, &out, width, height);
        return;
    }
    if mode == "jobs" {
        jobs(&models, &out, width, height);
        return;
    }
    if mode == "merry" {
        merry(&models, &out, width, height);
        return;
    }
    if mode == "inn" {
        inn(&models, &out, width, height);
        return;
    }
    if mode == "water" {
        water(&models, &out, width, height);
        return;
    }
    if mode == "market" {
        market(&models, &out, width, height);
        return;
    }
    if mode == "rites" {
        rites(&models, &out, width, height);
        return;
    }
    if mode == "town" {
        town(&models, &out, width, height);
        return;
    }
    if mode == "fields" {
        fields(&models, &out, width, height);
        return;
    }
    if mode == "haul" {
        haul(&models, &out, width, height);
        return;
    }
    if mode == "lamps" {
        lamps(&models, &out, width, height);
        return;
    }
    if mode == "busker" {
        busker(&models, &out, width, height);
        return;
    }
    if mode == "cutpurse" {
        cutpurse(&models, &out, width, height);
        return;
    }
    if mode == "inn_dog" {
        inn_dog(&models, &out, width, height);
        return;
    }
    if mode == "yardwork" {
        yardwork(&models, &out, width, height);
        return;
    }
    if mode == "hawkers" {
        hawkers(&models, &out, width, height);
        return;
    }
    if mode == "shower" {
        shower(&models, &out, width, height);
        return;
    }
    if mode == "shops" {
        shops(&models, &out, width, height);
        return;
    }
    if mode == "evening" {
        evening(&models, &out, width, height);
        return;
    }
    if mode == "riders" {
        riders(&models, &out, width, height);
        return;
    }
    if mode == "crafts" {
        crafts(&models, &out, width, height);
        return;
    }
    if mode == "limewash" {
        limewash(&models, &out, width, height);
        return;
    }
    if mode == "hunt" {
        hunt(&models, &out, width, height);
        return;
    }
    if mode == "tend" {
        tend(&models, &out, width, height);
        return;
    }
    if mode == "quay" {
        quay(&models, &out, width, height);
        return;
    }
    if mode == "delve" {
        delve(&models, &out, width, height);
        return;
    }
    if mode == "smithy" {
        smithy(&models, &out, width, height);
        return;
    }
    if mode == "snow" {
        snow(&models, &out, width, height);
        return;
    }
    if mode == "takedowns" {
        takedowns(&models, &out, width, height);
        return;
    }
    if mode == "traps" {
        traps(&models, &out, width, height);
        return;
    }
    if mode == "carry" {
        carry(&models, &out, width, height);
        return;
    }
    if mode == "pikes" {
        pikes(&models, &out, width, height);
        return;
    }
    if mode == "missed" {
        missed(&models, &out, width, height);
        return;
    }
    if mode == "search" {
        search(&models, &out, width, height);
        return;
    }
    if mode == "alarm" {
        alarm(&models, &out, width, height);
        return;
    }
    if mode == "brigade" {
        brigade(&models, &out, width, height);
        return;
    }
    if mode == "drops" {
        drops(&models, &out, width, height);
        return;
    }
    if mode == "drags" {
        drags(&models, &out, width, height);
        return;
    }
    if mode == "supports" {
        supports(&models, &out, width, height);
        return;
    }
    if mode == "stretchers" {
        stretchers(&models, &out, width, height);
        return;
    }
    if mode == "fallen" {
        fallen(&models, &out, width, height);
        return;
    }
    if mode == "wary" {
        wary(&models, &out, width, height);
        return;
    }
    if mode == "loading" {
        loading(&models, &out, width, height);
        return;
    }
    if mode == "cloak" {
        cloak(&models, &out, width, height);
        return;
    }
    if mode == "first_aid" {
        first_aid(&models, &out, width, height);
        return;
    }
    if mode == "frisk" {
        frisk(&models, &out, width, height);
        return;
    }
    if mode == "tie" {
        tie(&models, &out, width, height);
        return;
    }
    if mode == "escort" {
        escort(&models, &out, width, height);
        return;
    }
    if mode == "cut_free" {
        cut_free(&models, &out, width, height);
        return;
    }
    if mode == "meet" {
        meet(&models, &out, width, height);
        return;
    }
    if mode == "gestures" {
        gestures(&models, &out, width, height);
        return;
    }
    if mode == "meal" {
        meal(&models, &out, width, height);
        return;
    }
    if mode == "fidgets" {
        fidgets(&models, &out, width, height);
        return;
    }
    if mode == "camp" {
        camp(&models, &out, width, height);
        return;
    }
    if mode == "lead" {
        ford(
            &models, &out, width, height, true, false, false, false, false,
        );
        return;
    }
    if mode == "families" {
        ford(
            &models, &out, width, height, true, true, false, false, false,
        );
        return;
    }
    if mode == "shoulders" {
        ford(&models, &out, width, height, true, true, true, false, false);
        return;
    }
    if mode == "hip" {
        ford(&models, &out, width, height, true, true, true, true, true);
        return;
    }
    if mode == "piggyback" {
        ford(&models, &out, width, height, true, true, true, true, false);
        return;
    }
    if mode == "ford" {
        ford(
            &models, &out, width, height, false, false, false, false, false,
        );
        return;
    }
    if mode == "swing" {
        swing(&out, width, height, false);
        return;
    }
    if mode == "seesaw" {
        swing(&out, width, height, true);
        return;
    }
    if mode == "stream" {
        stream(&models, &out, width, height);
        return;
    }
    if mode == "alms" {
        alms(&models, &out, width, height);
        return;
    }
    if mode == "swim" {
        swim(&models, &out, width, height);
        return;
    }
    if mode == "aid_downed" {
        aid_downed(&models, &out, width, height);
        return;
    }
    if mode == "doors" {
        doors(&models, &out, width, height);
        return;
    }
    std::fs::create_dir_all(&out).expect("output directory");
    let mut s = stage(width, height);
    let gap = 1.25;
    let list = people(&models);
    let n = list.len() as f64;
    let ids: Vec<Entity> = list
        .iter()
        .enumerate()
        .map(|(i, (_, path, h))| {
            let x = (i as f64 - 0.5 * (n - 1.0)) * gap;
            let request = BodyRequest::human(31)
                .with_model(path.clone())
                .with_height(*h);
            s.person(DVec3::new(x, 0.0, 0.0), request)
        })
        .collect();
    s.ready();
    {
        let w = &s.app.world;
        let models = w.resource::<engine_anim::character::HumanModels>();
        for ((label, _, _), &e) in list.iter().zip(&ids) {
            match w.get::<engine_anim::character::HumanModel>(e) {
                Some(m) => match models.error(m) {
                    Some(err) => println!("{label}: not loaded: {err}"),
                    None if models.loaded(m).is_some() => println!("{label}: loaded"),
                    None => println!("{label}: still loading"),
                },
                None => println!("{label}: no model (a generated body stands in)"),
            }
        }
    }
    s.run(1.0);
    let mid = |s: &Stage| ids.iter().map(|&e| s.at(e)).sum::<DVec3>() / ids.len() as f64;
    // Ahead of them is -Z (they face it); behind, +Z.
    let ahead = |m: DVec3| {
        (
            m + DVec3::new(-1.6, 1.45, -6.4),
            m + DVec3::new(0.0, 0.85, 0.0),
        )
    };
    let behind = |m: DVec3| {
        (
            m + DVec3::new(1.6, 1.45, 6.4),
            m + DVec3::new(0.0, 0.85, 0.0),
        )
    };
    let shoot_both = |s: &mut Stage, name: &str| {
        let m = mid(s);
        for (view, (eye, target)) in [("ahead", ahead(m)), ("behind", behind(m))] {
            s.shoot(&out.join(format!("{name}_{view}.png")), eye, target);
        }
    };
    shoot_both(&mut s, "0_standing");
    // Walk ahead (-Z) at 1.4 m/s: settle into it, then three frames a third of a stride apart.
    let walk = |s: &mut Stage, secs: f64| {
        for _ in 0..(secs / STEP).round() as usize {
            for &e in &ids {
                s.app.world.get_mut::<Transform>(e).unwrap().translation.z -= 1.4 * STEP;
            }
            s.app.update();
        }
    };
    walk(&mut s, 2.5);
    for k in 0..3 {
        shoot_both(&mut s, &format!("1_walk_{k}"));
        walk(&mut s, 0.18);
    }
    walk(&mut s, 0.6);
    // Stop and crouch.
    s.run(1.2);
    for &e in &ids {
        s.app.world.get_mut::<MoveIntent>(e).unwrap().crouch = true;
    }
    s.run(1.5);
    shoot_both(&mut s, "2_crouched");
}

fn film(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    std::fs::create_dir_all(out).expect("output directory");
    let mut s = stage(width, height);
    let (_, path, h) = people(models).remove(0);
    let e = s.person(
        DVec3::ZERO,
        BodyRequest::human(31).with_model(path).with_height(h),
    );
    s.ready();
    s.once = true;
    s.run(0.5);
    // (from s, crouched, speed m/s) going ahead (-Z).
    let plan = [
        (0.0, false, 0.0),
        (1.0, false, 1.4),
        (5.0, false, 0.0),
        (6.0, true, 0.0),
        (7.6, false, 0.0),
        (8.6, false, 3.6),
        (11.0, false, 0.0),
    ];
    let frames = (12.2 / STEP) as usize;
    let mut cam = s.at(e);
    for f in 0..frames {
        let t = f as f64 * STEP;
        let &(_, crouched, speed) = plan.iter().rev().find(|p| p.0 <= t).unwrap();
        s.app.world.get_mut::<MoveIntent>(e).unwrap().crouch = crouched;
        s.app.world.get_mut::<Transform>(e).unwrap().translation.z -= speed * STEP;
        s.app.update();
        // The camera follows smoothly, ahead and to the side.
        cam += (s.at(e) - cam) * 0.06;
        if f % 2 == 0 {
            s.shoot(
                &out.join(format!("film_{:03}.png", f / 2)),
                cam + DVec3::new(3.0, 1.35, -4.4),
                cam + DVec3::new(0.0, 0.9, 0.0),
            );
        }
    }
}

/// Frames at 30 fps (`greet_000.png`..) of the first person (the wizard) walking up waving,
/// then kneeling by someone lying dead ahead with a hand on them, and getting up
/// (`GREET_OFF`: no wave, and kneeling in prayer, as villagers did before).
fn greet(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{MOURN, PRAY, WAVE};
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("GREET_OFF").is_ok();
    // GREET_ONLY=30,150: only those frames.
    let only: Option<Vec<usize>> = std::env::var("GREET_ONLY")
        .ok()
        .map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect());
    let mut s = stage(width, height);
    let (_, path, h) = people(models).remove(0);
    let e = s.person(
        DVec3::new(0.0, 0.0, 2.2),
        BodyRequest::human(31).with_model(path).with_height(h),
    );
    // Lying on their back across the way ahead, their chest under the kneeler's hand.
    let dead = s.person(DVec3::new(1.15, 0.0, -0.66), BodyRequest::human(63));
    s.app.world.get_mut::<Transform>(dead).unwrap().rotation =
        Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    s.ready();
    s.once = true;
    s.app
        .world
        .get_mut::<AnimationParams>(dead)
        .unwrap()
        .set("downed", 1.0);
    s.run(2.5);
    let frames = (11.5 / STEP) as usize;
    for f in 0..frames {
        let t = f as f64 * STEP;
        if t < 2.0 {
            s.app.world.get_mut::<Transform>(e).unwrap().translation.z -= 1.1 * STEP;
        }
        let ramp =
            |a: f64, b: f64| ((t - a) / 0.3).clamp(0.0, 1.0) * ((b - t) / 0.3).clamp(0.0, 1.0);
        let mut params = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        let wave = if off { 0.0 } else { ramp(0.2, 1.9) as f32 };
        if params.get(WAVE) != wave {
            params.set(WAVE, wave);
        }
        let kneel = if (2.5..9.0).contains(&t) { 1.0 } else { 0.0 };
        let pose = if off { PRAY } else { MOURN };
        if params.get(pose) != kneel {
            params.set(pose, kneel);
        }
        s.app.update();
        let wanted = only.as_ref().is_none_or(|o| o.contains(&(f / 2)));
        if f % 2 == 0 && wanted {
            s.shoot(
                &out.join(format!("greet_{:03}.png", f / 2)),
                DVec3::new(3.6, 1.9, 2.9),
                DVec3::new(0.0, 0.8, 0.0),
            );
        }
    }
}

/// The first person (the wizard) at each villager's work, one copy each in a row
/// (`job_{name}.png`, each from ahead and to its right after `JOB_SECS`, 4 by default).
fn jobs(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid as hu;
    std::fs::create_dir_all(out).expect("output directory");
    let list = [
        ("hammer", hu::HAMMER),
        ("hoe", hu::HOE),
        ("cook", hu::COOK),
        ("chop", hu::CHOP),
        ("serve", hu::SERVE),
        ("sell", hu::SELL),
        ("watch", hu::WATCH),
        ("sit", hu::SIT),
        ("sleep", hu::SLEEP),
        ("lean", hu::LEAN),
        ("pray", hu::PRAY),
        ("mourn", hu::MOURN),
        ("cower", hu::COWER),
        ("aghast", hu::AGHAST),
        ("lookout", hu::LOOKOUT),
        ("surrender", hu::SURRENDER),
    ];
    let secs: f64 = std::env::var("JOB_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4.0);
    let mut s = stage(width, height);
    // JOB_ONLY=sit,cower films only those; JOB_CAM=x,y,z moves the camera off each person;
    // JOB_MODEL=<file in models_dir> and JOB_HEIGHT pick another person than the first.
    let only = std::env::var("JOB_ONLY").ok();
    let list: Vec<_> = list
        .into_iter()
        .filter(|(n, _)| only.as_ref().is_none_or(|o| o.split(',').any(|w| w == *n)))
        .collect();
    let cam = std::env::var("JOB_CAM")
        .ok()
        .and_then(|v| {
            let c: Vec<f64> = v.split(',').filter_map(|x| x.parse().ok()).collect();
            (c.len() == 3).then(|| DVec3::new(c[0], c[1], c[2]))
        })
        .unwrap_or(DVec3::new(1.6, 1.4, -3.1));
    let (_, mut path, mut h) = people(models).remove(0);
    if let Ok(m) = std::env::var("JOB_MODEL") {
        path = models.join(m).to_string_lossy().into_owned();
    }
    if let Some(v) = std::env::var("JOB_HEIGHT")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        h = v;
    }
    let ids: Vec<Entity> = (0..list.len())
        .map(|i| {
            s.person(
                DVec3::new(i as f64 * 3.0, 0.0, 0.0),
                BodyRequest::human(31)
                    .with_model(path.clone())
                    .with_height(h),
            )
        })
        .collect();
    s.ready();
    s.once = true;
    s.run(0.5);
    for (&e, (_, param)) in ids.iter().zip(&list) {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(param, 1.0);
    }
    s.run(secs);
    for (&e, (name, _)) in ids.iter().zip(&list) {
        torn(&s, e, name);
        let at = s.at(e);
        s.shoot(
            &out.join(format!("job_{name}.png")),
            at + cam,
            at + DVec3::new(0.0, 0.7, 0.0),
        );
    }
}

/// Print the triangles of a person's skin stretched most from rest (a robe tearing), with
/// the bone each corner follows most.
fn torn(s: &Stage, e: Entity, name: &str) {
    let w = &s.app.world;
    let (Some(r), Some(pose)) = (
        w.get::<engine_anim::SkinnedMeshRenderer>(e),
        w.get::<engine_anim::SkinPose>(e),
    ) else {
        return;
    };
    let meshes = w.resource::<engine_assets::Assets<engine_anim::SkinnedMesh>>();
    let Some(mesh) = r.mesh.as_ref().and_then(|h| meshes.get(*h)) else {
        return;
    };
    let (p, _) = engine_anim::skin::skin_on_cpu(mesh, pose);
    let rest: Vec<Vec3> = mesh.vertices.iter().map(|v| v.position).collect();
    let mut worst: Vec<(f32, [u32; 3])> = mesh
        .indices
        .chunks(3)
        .filter(|t| t[0] != t[1])
        .map(|t| {
            let edge = |q: &[Vec3], a: u32, b: u32| q[a as usize].distance(q[b as usize]);
            let pairs = [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])];
            let stretch = pairs
                .iter()
                .map(|&(a, b)| edge(&p, a, b) / edge(&rest, a, b).max(0.004))
                .fold(0.0f32, f32::max);
            (stretch, [t[0], t[1], t[2]])
        })
        .collect();
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    let over = worst.iter().filter(|w| w.0 > 2.5).count();
    println!("{name}: {over} triangles stretched past 2.5x");
    for (k, t) in worst.iter().take(6) {
        let bones: Vec<String> = t
            .iter()
            .map(|&i| {
                let v = &mesh.vertices[i as usize];
                let (n, _) = (0..4)
                    .map(|n| (n, v.weights[n]))
                    .fold((0, -1.0), |a, b| if b.1 > a.1 { b } else { a });
                format!(
                    "{}:{:.2} rest y {:.2}",
                    mesh.joints[v.joints[n] as usize], v.weights[n], v.position.y
                )
            })
            .collect();
        println!("  {k:.1}x {}", bones.join(" | "));
    }
}

/// Close on each person's right hand, open and then closed in a fist (`h{i}_open.png`,
/// `h{i}_fist.png`).
fn hands(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    std::fs::create_dir_all(out).expect("output directory");
    let mut s = stage(width, height);
    let list = people(models);
    let ids: Vec<Entity> = list
        .iter()
        .enumerate()
        .map(|(i, (_, path, h))| {
            s.person(
                DVec3::new(i as f64 * 1.5, 0.0, 0.0),
                BodyRequest::human(31)
                    .with_model(path.clone())
                    .with_height(*h),
            )
        })
        .collect();
    s.ready();
    s.run(1.5);
    let hand = |s: &Stage, e: Entity| {
        let w = &s.app.world;
        let a = w.get::<engine_anim::Animator>(e).unwrap();
        let gt = w.get::<GlobalTransform>(e).unwrap();
        let b = a.skeleton.bone("hand_r");
        a.bone_world(gt, b).0
    };
    let shoot_all = |s: &mut Stage, what: &str| {
        for (i, &e) in ids.iter().enumerate() {
            // The middle of the hand hangs below the wrist.
            let at = hand(s, e) + DVec3::new(0.0, -0.07, 0.0);
            s.shoot(
                &out.join(format!("h{i}_{what}.png")),
                at + DVec3::new(0.3, 0.05, -0.27),
                at,
            );
        }
    };
    shoot_all(&mut s, "open");
    for &e in &ids {
        s.app.world.entity_mut(e).insert(engine_anim::HandGrip {
            left: 0.0,
            right: 1.0,
        });
    }
    s.run(1.0);
    shoot_all(&mut s, "fist");
}

/// Close on the first person's legs from the side (their lit right): walking, then running,
/// frames at 30 fps (`robe_000.png`..), to see a robe swing.
fn robe(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    std::fs::create_dir_all(out).expect("output directory");
    let mut s = stage(width, height);
    let (_, path, h) = people(models).remove(0);
    let e = s.person(
        DVec3::ZERO,
        BodyRequest::human(31).with_model(path).with_height(h),
    );
    s.ready();
    s.once = true;
    s.run(0.5);
    let plan = [(0.0, 0.0), (0.5, 1.4), (4.5, 3.6), (7.5, 0.0)];
    let frames = (8.5 / STEP) as usize;
    let mut cam = s.at(e);
    let front = std::env::var("ROBE_VIEW").is_ok_and(|v| v == "front");
    for f in 0..frames {
        let t = f as f64 * STEP;
        let &(_, speed) = plan.iter().rev().find(|p| p.0 <= t).unwrap();
        s.app.world.get_mut::<Transform>(e).unwrap().translation.z -= speed * STEP;
        s.app.update();
        cam += (s.at(e) - cam) * 0.08;
        if std::env::var("ROBE_TORN").is_ok() && f % 20 == 0 {
            torn(&s, e, &format!("frame {f}"));
        }
        // ROBE_VIEW=front: from ahead and to its left, every fourth frame.
        if front && f % 4 == 0 {
            s.shoot(
                &out.join(format!("front_{:03}.png", f / 4)),
                cam + DVec3::new(-1.3, 1.2, -3.8),
                cam + DVec3::new(0.0, 0.9, -0.4),
            );
        } else if !front && f % 2 == 0 {
            s.shoot(
                &out.join(format!("robe_{:03}.png", f / 2)),
                cam + DVec3::new(3.2, 1.0, -0.9),
                cam + DVec3::new(0.0, 0.85, -0.2),
            );
        }
    }
}

/// The horse (the deer's rig) standing, walking, stopping to graze, then lying down.
fn animal_film(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    std::fs::create_dir_all(out).expect("output directory");
    let mut s = stage(width, height);
    let (_, kind, path, h) = animal_list(models).remove(3);
    let mut request = BodyRequest::new(kind).with_height(h).with_seed(5);
    if let Some(p) = path {
        request = request.with_model(p);
    }
    let e = s.person(DVec3::ZERO, request);
    s.ready();
    engine_anim::animal_model::finish_loading(&mut s.app.world);
    engine_anim::horse_model::finish_loading(&mut s.app.world);
    s.once = true;
    s.run(0.5);
    // (from s, speed m/s ahead (-Z), graze, lie).
    let plan = [
        (0.0, 0.0, 0.0, 0.0),
        (0.8, 1.3, 0.0, 0.0),
        (5.0, 0.0, 0.0, 0.0),
        (5.6, 0.0, 1.0, 0.0),
        (9.0, 0.0, 0.0, 0.0),
        (10.0, 0.0, 0.0, 1.0),
    ];
    let frames = (14.5 / STEP) as usize;
    let mut cam = s.at(e);
    for f in 0..frames {
        let t = f as f64 * STEP;
        let &(_, speed, graze, lie) = plan.iter().rev().find(|p| p.0 <= t).unwrap();
        {
            let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
            p.set("graze", graze);
            p.set("lie", lie);
        }
        s.app.world.get_mut::<Transform>(e).unwrap().translation.z -= speed * STEP;
        s.app.update();
        cam += (s.at(e) - cam) * 0.05;
        if f % 2 == 0 {
            s.shoot(
                &out.join(format!("film_{:03}.png", f / 2)),
                cam + DVec3::new(4.6, 1.5, -3.2),
                cam + DVec3::new(0.0, 0.85, -0.3),
            );
        }
    }
}

/// The animals: (label, kind, model file if any, withers height m).
fn animal_list(models: &std::path::Path) -> Vec<(&'static str, &'static str, Option<String>, f32)> {
    // A missing file leaves the kind's own body in its place (as before this round).
    let file = |f: &str| {
        let p = models.join(f);
        p.exists().then(|| p.to_string_lossy().into_owned())
    };
    vec![
        ("our fox", "fox", None, 0.4),
        (
            "fox model on the fox rig",
            "fox",
            file("fox_khronos.glb"),
            0.4,
        ),
        ("our red deer", "deer", None, 1.2),
        (
            "horse with no bones on the deer rig",
            "deer",
            file("horse_unrigged/horse_unrigged.gltf"),
            1.5,
        ),
        (
            "horse with its own bones on the deer rig",
            "deer",
            file("horse_rigged/Horse.gltf"),
            1.5,
        ),
        (
            "horse remeshed as Hunyuan3D exports (one dense skin, no bones) on the deer rig",
            "deer",
            file("horse_hunyuan/animal.gltf"),
            1.5,
        ),
        (
            "horse with no bones on the horse rig",
            "horse",
            file("horse_unrigged/horse_unrigged.gltf"),
            1.5,
        ),
        (
            "horse remeshed as Hunyuan3D exports on the horse rig",
            "horse",
            file("horse_hunyuan/animal.gltf"),
            1.5,
        ),
    ]
}

/// One animal of [`animal_list`] (`GAIT_ANIMAL`, default the boneless horse) on a course:
/// standing, walking, a left turn at the walk, trotting, a right turn at the trot, stopping
/// and turning about on the spot. Frames at 30 fps (`gait_000.png`..), the camera following
/// from its right.
fn animal_gaits(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    std::fs::create_dir_all(out).expect("output directory");
    let mut s = stage(width, height);
    let pick: usize = std::env::var("GAIT_ANIMAL")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3);
    let (label, kind, path, withers) = animal_list(models).remove(pick);
    println!("{label}");
    let mut request = BodyRequest::new(kind).with_height(withers).with_seed(5);
    if let Some(p) = path {
        request = request.with_model(p);
    }
    let e = s.person(DVec3::ZERO, request);
    s.ready();
    engine_anim::animal_model::finish_loading(&mut s.app.world);
    engine_anim::horse_model::finish_loading(&mut s.app.world);
    s.once = true;
    s.run(0.5);
    // Speeds scale with the square root of size (walk 1.3 and trot 2.6 m/s for a 1.5 m
    // horse); (from s, speed, turn deg/s left).
    let k = (withers as f64 / 1.5).sqrt();
    let (walk, trot) = (1.3 * k, 2.6 * k);
    // GAIT_COURSE=fast: up through every gait the kind has (each held between its own
    // threshold and the next's), a wide turn at the gallop, and back down.
    let fast = std::env::var("GAIT_COURSE").is_ok_and(|v| v == "fast");
    let plan: Vec<(f64, f64, f64)> = if fast {
        use engine_anim::build::{horse, wild};
        let g = match wild::Wild::of_kind(kind) {
            Some(w) => wild::gait(w, wild::scale_for_height(w, withers)),
            None => horse::gait(),
        };
        let mins: Vec<f64> = g.stages.iter().map(|st| st.min_speed as f64).collect();
        println!(
            "stages {:?}",
            g.stages
                .iter()
                .map(|st| (st.name.clone(), st.min_speed))
                .collect::<Vec<_>>()
        );
        // Mid-band speed of each stage; the top one a quarter past its threshold.
        let at = |i: usize| match mins.get(i + 1) {
            Some(next) => 0.5 * (mins[i].max(0.4 * next) + next),
            None => mins[i] * 1.25,
        };
        let n = mins.len();
        let mut plan = vec![(0.0, 0.0, 0.0)];
        let mut t = 0.5;
        for i in 0..n {
            plan.push((t, at(i), 0.0));
            t += if i + 1 == n { 2.0 } else { 2.2 };
        }
        // A wide turn at the top speed, then back down through each.
        plan.push((t, at(n - 1), -24.0));
        t += 2.5;
        for i in (0..n - 1).rev() {
            plan.push((t, at(i), 0.0));
            t += 1.6;
        }
        plan.push((t, 0.0, 0.0));
        plan
    } else {
        vec![
            (0.0, 0.0, 0.0),
            (1.0, walk, 0.0),
            (3.5, walk, 30.0),
            (6.5, trot, 0.0),
            (8.5, trot, -36.0),
            (11.0, trot, 0.0),
            (12.5, 0.0, 0.0),
            (13.5, 0.0, 60.0),
            (16.5, 0.0, 0.0),
        ]
    };
    // At the gallop a small animal outruns a slow camera (it stands nearer).
    let follow = if fast {
        (0.15 / withers as f64).min(0.5)
    } else {
        0.04
    };
    let length: f64 = if fast {
        plan.last().map_or(18.0, |p| p.0 + 1.5)
    } else {
        18.0
    };
    let frames = (length / STEP) as usize;
    let (mut heading, mut speed, mut view) = (0.0f64, 0.0f64, 0.0f64);
    let only: Option<Vec<usize>> = std::env::var("GAIT_ONLY")
        .ok()
        .map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect());
    let zoom: f64 = std::env::var("GAIT_ZOOM")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0);
    let side = std::env::var("GAIT_SIDE").is_ok();
    let mut cam = s.at(e);
    let h = withers as f64;
    for f in 0..frames {
        let t = f as f64 * STEP;
        let &(_, want, turn) = plan.iter().rev().find(|p| p.0 <= t).unwrap();
        // Speed eases toward the plan's (half a second).
        speed += (want - speed) * (STEP / 0.5).min(1.0);
        heading += f64::to_radians(turn) * STEP;
        {
            let mut tr = s.app.world.get_mut::<Transform>(e).unwrap();
            tr.rotation = Quat::from_rotation_y(heading as f32);
            tr.translation += DVec3::new(-heading.sin(), 0.0, -heading.cos()) * speed * STEP;
        }
        s.app.update();
        cam += (s.at(e) - cam) * follow;
        // The camera swings round after the animal's turns, slowly, to stay off its right.
        view += (heading - view) * 0.012;
        // GAIT_ONLY=110,215: only those frames; GAIT_ZOOM=0.5: the camera that much nearer.
        let wanted = only.as_ref().is_none_or(|o| o.contains(&(f / 2)));
        if f % 2 == 0 && wanted {
            let d = (3.4 * h + 1.0) * zoom;
            let turn = |v: DVec3| {
                let (sin, cos) = view.sin_cos();
                DVec3::new(v.x * cos + v.z * sin, v.y, -v.x * sin + v.z * cos)
            };
            // GAIT_SIDE: square to the animal's right, at its own height, to judge legs.
            let (eye, look) = if side {
                let (sin, cos) = heading.sin_cos();
                let at = s.at(e) + DVec3::new(0.0, 0.5 * h, 0.0);
                (at + DVec3::new(cos, 0.0, -sin) * (1.6 * h + 0.6) * zoom, at)
            } else {
                (
                    cam + turn(DVec3::new(0.9 * d, 0.6 * h + 0.4, 0.25 * d)),
                    cam + turn(DVec3::new(0.0, 0.5 * h, -0.2 * h)),
                )
            };
            s.shoot(&out.join(format!("gait_{:03}.png", f / 2)), eye, look);
        }
    }
}

/// One animal (`GAIT_ANIMAL`, a generated horse by default) standing and asked, in turn, for
/// each of its actions (a horse grazes, drinks, rears, shakes its head and paws), filmed from
/// ahead and to its right (`GAIT_ONLY` and `GAIT_ZOOM` as for `animal_gaits`).
fn horse_actions(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::actions::AnimalActions;
    std::fs::create_dir_all(out).expect("output directory");
    let mut s = stage(width, height);
    let pick: usize = std::env::var("GAIT_ANIMAL")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6);
    let (label, kind, path, withers) = animal_list(models).remove(pick);
    println!("{label}");
    let mut request = BodyRequest::new(kind).with_height(withers).with_seed(5);
    if let Some(p) = path {
        request = request.with_model(p);
    }
    let e = s.person(DVec3::ZERO, request);
    s.ready();
    engine_anim::animal_model::finish_loading(&mut s.app.world);
    engine_anim::horse_model::finish_loading(&mut s.app.world);
    s.once = true;
    s.run(0.5);
    match s.app.world.get_mut::<AnimalActions>(e) {
        Some(mut a) => {
            // Nothing picked while standing: only what is asked for.
            a.idle_after = 0.0;
            for act in ["graze", "drink", "rear", "shake", "paw"] {
                a.request(act);
            }
            println!("asked for {:?}", a.queue);
        }
        None => println!("no actions for this body"),
    }
    let only: Option<Vec<usize>> = std::env::var("GAIT_ONLY")
        .ok()
        .map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect());
    let zoom: f64 = std::env::var("GAIT_ZOOM")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0);
    let length: f64 = std::env::var("ACT_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(23.0);
    let side = std::env::var("ACT_SIDE").is_ok();
    let h = withers as f64;
    let frames = (length / STEP) as usize;
    for f in 0..frames {
        s.app.update();
        let wanted = only.as_ref().is_none_or(|o| o.contains(&(f / 2)));
        if f % 2 == 0 && wanted {
            // Far enough to keep a rearing horse's head in the frame (`ACT_SIDE`: side on).
            let d = (3.3 * h + 1.0) * zoom;
            let at = s.at(e);
            let eye = if side {
                DVec3::new(d, 0.45 * h, -0.3 * h)
            } else {
                DVec3::new(0.82 * d, 0.5 * h + 0.3, -0.58 * d)
            };
            s.shoot(
                &out.join(format!("act_{:03}.png", f / 2)),
                at + eye,
                at + DVec3::new(0.0, 0.62 * h, -0.3 * h),
            );
        }
    }
}

fn animal_probe(models: &std::path::Path) {
    use engine_anim::build::wild;
    for (label, kind, path, withers) in animal_list(models) {
        let Some(path) = path else { continue };
        let Some(k) = wild::Wild::of_kind(kind) else {
            let started = std::time::Instant::now();
            let h = engine_anim::horse_model::HorseModel {
                scale: withers / engine_anim::horse_model::FILE_WITHERS,
                ..engine_anim::horse_model::HorseModel::new(path)
            };
            match engine_anim::horse_model::load_horse(&h) {
                Ok(c) => println!(
                    "{label}: {} vertices, {} bones, soles {:?}, {:.1} s",
                    c.mesh.vertices.len(),
                    c.logic.len(),
                    c.gait.legs.iter().map(|l| l.sole).collect::<Vec<_>>(),
                    started.elapsed().as_secs_f32()
                ),
                Err(e) => println!("{label}: {e}"),
            }
            continue;
        };
        let scale = wild::scale_for_height(k, withers);
        let started = std::time::Instant::now();
        match engine_anim::animal_model::load_animal(&path, k, scale) {
            Ok(a) => {
                let m = &a.landmarks;
                println!(
                    "{label}: {} vertices, withers {:.2?}, nose {:.2?}, rear {:.2?}, feet {:.2?}, legs {:?} tall, {:.1} s",
                    a.mesh.vertices.len(),
                    m.withers,
                    m.nose,
                    m.rear,
                    m.feet,
                    m.legs
                        .iter()
                        .map(|l| l.last().map(|p| (p.y * 100.0).round() / 100.0))
                        .collect::<Vec<_>>(),
                    started.elapsed().as_secs_f32()
                );
            }
            Err(e) => println!("{label}: {e}"),
        }
    }
}

fn animals(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    std::fs::create_dir_all(out).expect("output directory");
    let mut s = stage(width, height);
    let list = animal_list(models);
    // Pairs (ours and the file on the same rig) one behind the other along their way (-Z),
    // each pair well apart along X, so the camera off their right flank (the lit side) sees
    // the two side by side.
    let mut ids = Vec::new();
    let mut groups: Vec<(Vec<usize>, f64)> = Vec::new();
    for (i, (_, kind, path, withers)) in list.iter().enumerate() {
        let mut request = BodyRequest::new(*kind).with_height(*withers).with_seed(5);
        if let Some(p) = path {
            request = request.with_model(p.clone());
        }
        let h = *withers as f64;
        let new_group = i == 0 || list[i - 1].1 != *kind;
        if new_group {
            groups.push((Vec::new(), h));
        }
        let gi = groups.len() - 1;
        let g = &mut groups[gi];
        g.1 = g.1.max(h);
        let z = g.0.len() as f64 * 2.4 * g.1.max(h);
        g.0.push(i);
        // Each pair out of the others' views: 60 m behind the last.
        ids.push(s.person(DVec3::new(0.0, 0.0, z - 60.0 * gi as f64), request));
    }
    s.ready();
    engine_anim::animal_model::finish_loading(&mut s.app.world);
    engine_anim::horse_model::finish_loading(&mut s.app.world);
    {
        let w = &s.app.world;
        let models = w.get_resource::<engine_anim::animal_model::AnimalModels>();
        for ((label, _, _, _), &e) in list.iter().zip(&ids) {
            match w
                .get::<engine_anim::animal_model::AnimalModel>(e)
                .zip(models)
            {
                Some((m, models)) => match models.error(m) {
                    Some(err) => println!("{label}: not loaded: {err}"),
                    None if models.loaded(m).is_some() => println!("{label}: loaded"),
                    None => println!("{label}: still loading"),
                },
                None => println!("{label}: its own body"),
            }
        }
    }
    s.run(1.0);
    let shoot = |s: &mut Stage, name: &str| {
        for (members, h) in &groups {
            let mid = members.iter().map(|&i| s.at(ids[i])).sum::<DVec3>() / members.len() as f64;
            let d = 4.2 * h + 1.0;
            let eye = mid + DVec3::new(0.85 * d, 0.75 * h + 0.3, -0.5 * d);
            let target = mid + DVec3::new(0.0, 0.5 * h, 0.0);
            s.shoot(
                &out.join(format!("{name}_{}.png", list[members[0]].1)),
                eye,
                target,
            );
        }
    };
    shoot(&mut s, "a0_standing");
    let set = |s: &mut Stage, param: &str, v: f32| {
        for &e in &ids {
            s.app
                .world
                .get_mut::<AnimationParams>(e)
                .unwrap()
                .set(param, v);
        }
    };
    // Walk ahead (-Z): settle, then three frames.
    let walk = |s: &mut Stage, speed: f64, secs: f64| {
        for _ in 0..(secs / STEP).round() as usize {
            for &e in &ids {
                s.app.world.get_mut::<Transform>(e).unwrap().translation.z -= speed * STEP;
            }
            s.app.update();
        }
    };
    walk(&mut s, 1.2, 2.5);
    for k in 0..3 {
        shoot(&mut s, &format!("a1_walk_{k}"));
        walk(&mut s, 1.2, 0.2);
    }
    s.run(1.5);
    set(&mut s, "graze", 1.0);
    s.run(3.0);
    shoot(&mut s, "a2_graze");
    set(&mut s, "graze", 0.0);
    s.run(2.0);
    set(&mut s, "lie", 1.0);
    s.run(4.0);
    shoot(&mut s, "a3_lie");
}

/// The people of [`merry`]: (file in the models dir or fetched, height m).
fn merry_people(models: &std::path::Path) -> Vec<(String, f32)> {
    let file = |f: &str| {
        let p = models.join(f);
        if p.exists() {
            p.to_string_lossy().into_owned()
        } else {
            format!("anim/characters/{f}")
        }
    };
    [
        // The ring (eight, a girl among them).
        ("Female_Adult_01.glb", 1.66),
        ("Male_Adult_01.glb", 1.80),
        ("Female_Adult_05.glb", 1.70),
        ("Male_Adult_08.glb", 1.83),
        ("Female_Child_01.glb", 1.32),
        ("Male_Adult_05.glb", 1.78),
        ("walker.glb", 1.80),
        ("athlete.glb", 1.73),
        // The piper.
        ("lifter.glb", 1.76),
        // Onlookers clapping.
        ("chef.glb", 1.65),
        ("reacher.glb", 1.74),
        // The child counting.
        ("Male_Child_01.glb", 1.25),
    ]
    .into_iter()
    .map(|(f, h)| (file(f), h))
    .collect()
}

/// Ring radius, m, and the branle's beat, s.
const RING: f64 = 1.35;
const BEAT: f64 = 0.5;

/// How far round the ring (radians, positive to the dancers' left) after `t` seconds of a
/// branle: a double left (two beats, each a step and a close) and a single right (one beat),
/// each beat eased; and how far in toward the middle (m), the ring drawing in on the double.
fn branle(t: f64) -> (f64, f64) {
    let step = 0.3 / RING;
    let beats = t / BEAT;
    let cycle = (beats / 3.0).floor();
    let b = beats - cycle * 3.0;
    let ease = |x: f64| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    let round = cycle * step
        + if b < 2.0 {
            ease(b / 2.0) * 2.0 * step
        } else {
            2.0 * step - ease(b - 2.0) * step
        };
    let inward = 0.12 * (std::f64::consts::PI * b / 3.0).sin();
    (round, inward)
}

fn merry(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{CLAP, COUNT, DANCE, PIPE};
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("MERRY_OFF").is_ok();
    let film = std::env::var("MERRY_FILM").is_ok();
    let at: f64 = std::env::var("MERRY_AT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4.2);
    let secs: f64 = std::env::var("MERRY_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(9.0);
    let mut s = stage(width, height);
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(40 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    // Facing -Z at yaw 0: a yaw turns the face toward (-sin, -cos).
    let facing = |from: DVec3, to: DVec3| {
        let d = to - from;
        (-d.x).atan2(-d.z) as f32
    };
    let n = 8;
    let ring_at = |i: usize, t: f64| {
        let (round, inward) = branle(t);
        let a = i as f64 / n as f64 * std::f64::consts::TAU + round;
        let r = RING - inward;
        DVec3::new(a.cos() * r, 0.0, a.sin() * r)
    };
    let dancers: Vec<Entity> = (0..n)
        .map(|i| {
            let p = ring_at(i, 0.0);
            spawn(&mut s, i, p, facing(p, DVec3::ZERO))
        })
        .collect();
    let piper = spawn(&mut s, 8, DVec3::ZERO, 0.0);
    let clappers = [
        (DVec3::new(-2.45, 0.0, 0.7), 9),
        (DVec3::new(-0.6, 0.0, -3.0), 10),
    ]
    .map(|(p, i)| spawn(&mut s, i, p, facing(p, DVec3::ZERO)));
    // Its back to the ring, facing a tree.
    let counter_at = DVec3::new(2.7, 0.0, -1.5);
    let away = DVec3::new(counter_at.x, 0.0, counter_at.z).normalize();
    let tree_at = counter_at + away * 0.62;
    let counter = spawn(&mut s, 11, counter_at, facing(counter_at, tree_at));
    let trunk = Transform::from_translation(tree_at + DVec3::Y * 2.0);
    s.app.world.spawn((
        trunk,
        GlobalTransform::from(trunk),
        MeshRenderer::new(
            Shape::Cylinder {
                radius: 0.22,
                height: 4.0,
                segments: 20,
            },
            StandardMaterial::hex(0x5a4632).with_roughness(0.9),
        ),
    ));
    s.ready();
    s.once = true;
    if !off {
        let w = &mut s.app.world;
        for &e in &dancers {
            w.get_mut::<AnimationParams>(e).unwrap().set(DANCE, 1.0);
        }
        w.get_mut::<AnimationParams>(piper).unwrap().set(PIPE, 1.0);
        for &e in &clappers {
            w.get_mut::<AnimationParams>(e).unwrap().set(CLAP, 1.0);
        }
        w.get_mut::<AnimationParams>(counter)
            .unwrap()
            .set(COUNT, 1.0);
    }
    let frames = (secs / STEP).round() as usize;
    let shot_frame = (at / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        for (i, &e) in dancers.iter().enumerate() {
            let p = ring_at(i, t);
            // Facing the middle, turned a little the way the ring goes.
            let yaw = facing(p, DVec3::ZERO) - 0.12;
            let mut tf = s.app.world.get_mut::<Transform>(e).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
        }
        // The piper turns slowly.
        s.app.world.get_mut::<Transform>(piper).unwrap().rotation =
            Quat::from_rotation_y((t * 0.25) as f32);
        s.app.update();
        if film && f % 2 == 0 {
            let a = 0.35 + t * 0.12;
            let eye = DVec3::new(a.sin() * 5.2, 2.1, a.cos() * 5.2);
            s.shoot(
                &out.join(format!("merry_{:03}.png", f / 2)),
                eye,
                DVec3::new(0.0, 0.85, 0.0),
            );
        }
        if !film && f == shot_frame {
            let piper_face = s.app.world.get::<Transform>(piper).unwrap().rotation;
            let ahead = (piper_face * Vec3::NEG_Z).as_dvec3();
            let clap_at = s.at(clappers[0]);
            let views = [
                ("wide", DVec3::new(0.4, 2.5, 6.6), DVec3::new(0.3, 0.8, 0.0)),
                (
                    "hands",
                    DVec3::new(0.75, 1.4, 0.2),
                    DVec3::new(-0.3, 0.95, -1.15),
                ),
                (
                    "piper",
                    ahead * 0.75 + DVec3::new(0.0, 1.95, 0.0),
                    DVec3::new(0.0, 1.45, 0.0),
                ),
                (
                    "piper_side",
                    DVec3::new(ahead.z, 0.0, -ahead.x) * 0.9 + DVec3::new(0.0, 1.55, 0.0),
                    DVec3::new(0.0, 1.4, 0.0) + ahead * 0.15,
                ),
                (
                    "clap",
                    clap_at + DVec3::new(1.5, 1.4, 1.2),
                    clap_at + DVec3::new(0.0, 1.2, 0.0),
                ),
                (
                    "count",
                    counter_at
                        + away * 0.8
                        + DVec3::new(-away.z, 0.0, away.x) * 0.8
                        + DVec3::Y * 1.15,
                    counter_at + DVec3::Y * 1.0 + away * 0.1,
                ),
            ];
            for (name, eye, target) in views {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
            }
            break;
        }
    }
}

fn inn(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{BRAWL, CHEER, DRUNK, KNOCKED_DOWN, SING, TOAST};
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("INN_OFF").is_ok();
    let film = std::env::var("INN_FILM").is_ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let facing = |from: DVec3, to: DVec3| {
        let d = to - from;
        (-d.x).atan2(-d.z) as f32
    };
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(60 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    // A table with two singers and a third who toasts.
    let table = DVec3::new(-1.7, 0.0, -0.2);
    for (shape, at, colour) in [
        (
            Shape::Cuboid {
                size: [1.5, 0.07, 0.8],
            },
            table + DVec3::Y * 0.74,
            0x6a4a2e,
        ),
        (
            Shape::Cuboid {
                size: [1.2, 0.7, 0.5],
            },
            table + DVec3::Y * 0.35,
            0x4f3722,
        ),
    ] {
        let t = Transform::from_translation(at);
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, StandardMaterial::hex(colour).with_roughness(0.8)),
        ));
    }
    let drinkers: Vec<Entity> = [
        (DVec3::new(-2.25, 0.0, 0.45), 1),
        (DVec3::new(-1.15, 0.0, 0.45), 5),
        (DVec3::new(-1.7, 0.0, -0.85), 2),
    ]
    .iter()
    .map(|&(p, i)| spawn(&mut s, i, p, facing(p, table)))
    .collect();
    // A drunk weaving across the front.
    let drunk_path = |t: f64| {
        DVec3::new(
            2.2 - 0.55 * t,
            0.0,
            1.9 + 0.22 * (t * 1.7).sin() + 0.1 * (t * 0.6).sin(),
        )
    };
    let drunk = spawn(&mut s, 3, drunk_path(0.0), std::f32::consts::FRAC_PI_2);
    // A brawl, and a ring cheering it on.
    let ring = DVec3::new(1.7, 0.0, -0.6);
    let fighters = [0, 7].map(|i| spawn(&mut s, i, ring, 0.0));
    let cheering: Vec<Entity> = [(6, 0.6), (9, 2.3), (10, 4.2)]
        .iter()
        .map(|&(i, a): &(usize, f64)| {
            let p = ring + DVec3::new(a.cos() * 1.55, 0.0, a.sin() * 1.55);
            spawn(&mut s, i, p, facing(p, ring))
        })
        .collect();
    s.ready();
    s.once = true;
    let fighter_at = |k: usize, t: f64| {
        // Side-on to the brawl camera when a cross lands at 4.45 s.
        let a = 0.3 * t - 1.45 + std::f64::consts::PI * k as f64;
        ring + DVec3::new(a.cos() * 0.62, 0.0, a.sin() * 0.62)
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let down_at = 7.2;
    let secs = 9.2;
    // Stills: (name, seconds).
    let stills = [
        ("table", 1.7),
        ("cup", 1.75),
        ("brawl", 4.45),
        ("cheer", 3.4),
        ("drunk", 3.9),
        ("wide", 5.0),
        ("down", 8.9),
        ("drunk_side", 2.6),
        ("ko1", 7.32),
        ("ko2", 7.62),
        ("ko3", 7.98),
        ("ko4", 8.4),
    ];
    let frames = (secs / STEP).round() as usize;
    let mut next_swing = 0.6;
    let mut final_punch = false;
    let mut swings = 0usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        if !off {
            set(&mut s, drinkers[0], SING, 1.0);
            set(&mut s, drinkers[1], SING, 1.0);
            set(&mut s, drinkers[0], DRUNK, 0.5);
            set(&mut s, drinkers[1], DRUNK, 0.3);
            set(&mut s, drinkers[2], DRUNK, 0.2);
            let toast = (1.0..2.6).contains(&t) || (5.6..7.2).contains(&t);
            set(&mut s, drinkers[2], TOAST, if toast { 1.0 } else { 0.0 });
            set(&mut s, drunk, DRUNK, 1.0);
            let down = t >= down_at;
            for (k, &e) in fighters.iter().enumerate() {
                // The winner keeps the guard up a moment over the one going down.
                let up = if k == 0 { t < down_at + 0.9 } else { !down };
                set(&mut s, e, BRAWL, if up { 1.0 } else { 0.0 });
                if k == 1 {
                    set(&mut s, e, KNOCKED_DOWN, if down { 1.0 } else { 0.0 });
                }
            }
            for &e in &cheering {
                set(&mut s, e, CHEER, if t < down_at + 0.6 { 1.0 } else { 0.0 });
            }
            // The last punch, an uppercut by the first fighter, lands as the other goes down.
            if !final_punch && t >= down_at - 0.34 {
                final_punch = true;
                s.app.world.write_message(AnimationTrigger {
                    entity: fighters[0],
                    name: "punch".into(),
                });
            }
            if t >= next_swing && t < down_at - 1.0 {
                let k = swings % 2;
                for (entity, name) in [(fighters[k], "punch"), (fighters[1 - k], "flinch")] {
                    if name == "flinch" && swings % 3 == 2 {
                        continue;
                    }
                    s.app.world.write_message(AnimationTrigger {
                        entity,
                        name: name.into(),
                    });
                }
                swings += 1;
                next_swing += 0.95 + 0.25 * ((swings * 7) % 3) as f64;
            }
        }
        let p = drunk_path(t);
        let ahead = drunk_path(t + 0.2) - p;
        {
            let mut tf = s.app.world.get_mut::<Transform>(drunk).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y((-ahead.x).atan2(-ahead.z) as f32);
        }
        for (k, &fighter) in fighters.iter().enumerate() {
            // The one knocked down stays where it fell.
            if t >= down_at {
                continue;
            }
            let (me, them) = (fighter_at(k, t), fighter_at(1 - k, t));
            let mut tf = s.app.world.get_mut::<Transform>(fighter).unwrap();
            tf.translation = me;
            tf.rotation = Quat::from_rotation_y(facing(me, them));
        }
        s.app.update();
        if film && f % 2 == 0 {
            s.shoot(
                &out.join(format!("inn_{:03}.png", f / 2)),
                DVec3::new(0.3, 2.2, 6.4),
                DVec3::new(0.0, 0.9, 0.0),
            );
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if f != (at / STEP).round() as usize {
                continue;
            }
            let fa = s.at(fighters[0]);
            let fb = s.at(fighters[1]);
            let mid = (fa + fb) * 0.5;
            let gap = DVec3::new(1.45f64.cos(), 0.0, 1.45f64.sin());
            let dp = s.at(drunk);
            let (eye, target) = match name {
                "wide" => (DVec3::new(0.3, 2.3, 6.6), DVec3::new(0.0, 0.85, 0.0)),
                "table" => (
                    table + DVec3::new(0.2, 1.55, 2.5),
                    table + DVec3::new(0.0, 1.25, 0.0),
                ),
                // From the gap between the cheering onlookers.
                "brawl" => (mid + gap * 2.3 + DVec3::Y * 1.45, mid + DVec3::Y * 1.25),
                "cheer" => (
                    ring + DVec3::new(0.9, 1.6, 3.6),
                    ring + DVec3::new(0.5, 1.15, 0.0),
                ),
                "drunk" => (dp + DVec3::new(1.2, 1.4, 2.4), dp + DVec3::Y * 1.0),
                "drunk_side" => (dp + DVec3::new(0.3, 1.25, 3.2), dp + DVec3::Y * 0.9),
                // Centred where the loser falls (back, away from the winner).
                n if n.starts_with("ko") || n == "down" => {
                    let back = DVec3::new(1.2f64.cos(), 0.0, 1.2f64.sin());
                    let fall = fb + (fb - fa).normalize() * 0.35;
                    let low = if n == "down" { 0.4 } else { 0.8 };
                    (fall + back * 3.3 + DVec3::Y * 1.5, fall + DVec3::Y * low)
                }
                "cup" => {
                    let d = s.at(drinkers[2]);
                    (d + DVec3::new(0.6, 1.9, 1.2), d + DVec3::new(0.1, 1.7, 0.0))
                }
                _ => {
                    let back = DVec3::new(5.54f64.cos(), 0.0, 5.54f64.sin());
                    (
                        fb + back * 2.6 + DVec3::Y * 1.8,
                        fb + back * -0.4 + DVec3::Y * 0.2,
                    )
                }
            };
            // Framed for 16:9: back off for a narrower picture.
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A wedding at a church door and a funeral passing by (see the module docs, `rites`).
fn rites(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        ARM_IN_ARM, BOW, CARRY_COFFIN, COFFIN_HIGH, COFFIN_SIZE, GRAIN_RELEASE, HOLD_HANDS,
        LIFT_SECS, TRESTLE_HIGH, coffin_raised,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("RITES_OFF").is_ok();
    let film = std::env::var("RITES_FILM").is_ok();
    let only = std::env::var("RITES_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(100 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let yaw_to = |from: DVec3, to: DVec3| {
        let d = to - from;
        (-d.x).atan2(-d.z) as f32
    };
    let piece = |s: &mut Stage, size: [f32; 3], at: DVec3, colour: u32| {
        let t = Transform::from_translation(at);
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(
                    Shape::Cuboid { size },
                    StandardMaterial::hex(colour).with_roughness(0.85),
                ),
            ))
            .id()
    };
    // A churchyard: grass, the church's west wall with its door.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([30.0, 0.01, 22.0], DVec3::new(0.0, 0.005, -2.0), 0x62703f),
            ([10.0, 4.6, 0.7], DVec3::new(-3.0, 2.3, -6.4), 0x8f877a),
            ([1.4, 2.4, 0.06], DVec3::new(-3.0, 1.2, -6.03), 0x3b2a1c),
            ([1.8, 0.25, 0.1], DVec3::new(-3.0, 2.5, -6.0), 0x7a7266),
        ],
    );
    // The wedding before the door: the couple face to face, the priest in the doorway, the
    // guests in two rows along the way out.
    let mid = DVec3::new(-3.0, 0.0, -4.6);
    let bride_at = mid + DVec3::new(0.45, 0.0, 0.0);
    let groom_at = mid + DVec3::new(-0.45, 0.0, 0.0);
    let bride = spawn(&mut s, 0, bride_at, yaw_to(bride_at, groom_at));
    let groom = spawn(&mut s, 1, groom_at, yaw_to(groom_at, bride_at));
    let priest_at = mid + DVec3::new(0.0, 0.0, -1.1);
    let _priest = spawn(&mut s, 5, priest_at, std::f32::consts::PI);
    let guests: Vec<(Entity, DVec3)> = [
        (2, -1.4, 2.5),
        (10, 1.4, 2.5),
        (4, -1.4, 3.8),
        (9, 1.4, 3.8),
    ]
    .into_iter()
    .map(|(i, x, z)| {
        let at = mid + DVec3::new(x, 0.0, z);
        (spawn(&mut s, i, at, yaw_to(at, mid)), at)
    })
    .collect();
    // The funeral: the coffin on its trestles, four bearers round it, the grave further on
    // with its mound, a boy by the way.
    let k = [3usize, 6, 7, 8]
        .iter()
        .map(|&i| people[i].1 as f64)
        .sum::<f64>()
        / 4.0
        / 1.8;
    let start = DVec3::new(4.0, 0.0, -5.6);
    let walk = (3.4, 8.0, 0.5);
    let grave = start + DVec3::new(0.0, 0.0, (walk.1 - walk.0) * walk.2);
    let size = COFFIN_SIZE.to_array();
    let trestle_top = TRESTLE_HIGH as f64 - size[1] as f64 * 0.5;
    let trestles = |s: &mut Stage, at: DVec3| {
        [-0.62, 0.62].map(|dz| {
            piece(
                s,
                [0.75, trestle_top as f32, 0.12],
                at + DVec3::new(0.0, trestle_top * 0.5, dz),
                0x5c4430,
            )
        })
    };
    let _ = trestles(&mut s, start);
    let grave_trestles = trestles(&mut s, grave);
    piece(
        &mut s,
        [0.95, 0.012, 2.15],
        grave + DVec3::new(0.0, 0.007, 0.0),
        0x1e1712,
    );
    piece(
        &mut s,
        [0.8, 0.4, 2.0],
        grave + DVec3::new(-1.5, 0.2, 0.0),
        0x4f3b28,
    );
    let coffin = piece(
        &mut s,
        size,
        start + DVec3::Y * TRESTLE_HIGH as f64,
        0x4a3424,
    );
    let cross = [
        piece(&mut s, [0.07, 0.012, 0.7], DVec3::ZERO, 0xcfc6b0),
        piece(&mut s, [0.32, 0.012, 0.07], DVec3::ZERO, 0xcfc6b0),
    ];
    let corners = [
        (3usize, -1.0, 1.0),
        (6, 1.0, 1.0),
        (7, -1.0, -1.0),
        (8, 1.0, -1.0),
    ];
    let bearers: Vec<(Entity, DVec3)> = corners
        .iter()
        .map(|&(i, x, z)| {
            let off = DVec3::new(0.42 * x * k, 0.0, 0.8 * z * k);
            (spawn(&mut s, i, start + off, std::f32::consts::PI), off)
        })
        .collect();
    let boy_at = DVec3::new(5.8, 0.0, -4.6);
    let boy = spawn(&mut s, 11, boy_at, -std::f32::consts::FRAC_PI_2);
    // Grain: a few grains a handful, made up front (so they are drawn the first time they
    // fly) and kept out of sight below the ground until thrown.
    let hidden = DVec3::new(0.0, -5.0, 0.0);
    let grains: Vec<Entity> = (0..24)
        .map(|_| {
            let t = Transform::from_translation(hidden);
            s.app
                .world
                .spawn((
                    t,
                    GlobalTransform::from(t),
                    MeshRenderer::new(
                        Shape::Sphere {
                            radius: 0.03,
                            segments: 6,
                        },
                        StandardMaterial::hex(0xf2e2b0).with_roughness(0.8),
                    ),
                ))
                .id()
        })
        .collect();
    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let hand = |s: &Stage, e: Entity| {
        let w = &s.app.world;
        let a = w.get::<engine_anim::Animator>(e).unwrap();
        let gt = w.get::<GlobalTransform>(e).unwrap();
        a.bone_world(gt, a.skeleton.index_of("hand_r").unwrap()).0
    };
    // The timeline (s).
    let ring_at = 1.8;
    let cheer_at = 5.0;
    let out_at = (5.5, 5.9, 1.1);
    let lift_at = 0.5;
    let set_down_at = 8.3;
    let lower_at = 11.4;
    let toast_at = 10.6;
    let secs = 15.0;
    // Who throws grain, when: as the couple come up to each row.
    let throws = [(7.25, 0), (7.4, 1), (8.4, 2), (8.55, 3)];
    let flight = 0.7;
    let mut flying: Vec<(usize, DVec3, DVec3, f64)> = Vec::new();
    let stills = [
        ("vows", 1.2),
        ("lift", 1.4),
        ("warm_ring", 2.6),
        ("ring", 3.2),
        ("lifted", 3.3),
        ("cheer", 5.35),
        ("bow", 5.6),
        ("wide", 6.0),
        ("bearers", 6.5),
        ("arm", 7.0),
        ("grain", 8.05),
        ("set_down", 9.6),
        ("warm", 11.0),
        ("toast", 11.35),
        ("lower", 14.5),
    ];
    let frames = (secs / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        // The couple: face to face at the door, then turned and walking out side by side
        // (her on his left, her right hand through his crooked left arm).
        let (bp, gp, by, gy) = if t < out_at.0 {
            (
                bride_at,
                groom_at,
                yaw_to(bride_at, groom_at),
                yaw_to(groom_at, bride_at),
            )
        } else {
            let turn = ((t - out_at.0) / (out_at.1 - out_at.0)).clamp(0.0, 1.0);
            let along = (t - out_at.1).max(0.0) * out_at.2;
            let b = bride_at.lerp(mid + DVec3::new(0.25, 0.0, 0.0), turn);
            let g = groom_at.lerp(mid + DVec3::new(-0.25, 0.0, 0.0), turn);
            let pi = std::f32::consts::PI;
            let ease = |a: f32, b: f32| a + (b - a) * turn as f32;
            (
                b + DVec3::Z * along,
                g + DVec3::Z * along,
                ease(yaw_to(bride_at, groom_at), pi),
                ease(yaw_to(groom_at, bride_at), -pi),
            )
        };
        for (e, p, y) in [(bride, bp, by), (groom, gp, gy)] {
            let mut tf = s.app.world.get_mut::<Transform>(e).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(y);
        }
        // The coffin's middle: on the trestles, carried along, set down over the grave.
        let along = ((t - walk.0).clamp(0.0, walk.1 - walk.0)) * walk.2;
        let base = start + DVec3::Z * along;
        let up = if t < set_down_at {
            coffin_raised((t - lift_at) as f32)
        } else {
            coffin_raised((LIFT_SECS as f64 - (t - set_down_at)).max(0.0) as f32)
        };
        let up = if off { 0.0 } else { up as f64 };
        let mut y = TRESTLE_HIGH as f64 + (COFFIN_HIGH as f64 * k - TRESTLE_HIGH as f64) * up;
        if !off && t > lower_at + 0.6 {
            y -= ((t - lower_at - 0.6) / 2.6).clamp(0.0, 1.0) * 1.2;
        }
        let side = if t > lower_at - 0.3 { 0.78 } else { 0.42 };
        for &(e, off_xz) in &bearers {
            let off_xz = DVec3::new(off_xz.x.signum() * side * k, 0.0, off_xz.z);
            let p = base + off_xz;
            let mut tf = s.app.world.get_mut::<Transform>(e).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(if t > lower_at - 0.3 {
                yaw_to(p, base.with_z(p.z))
            } else {
                std::f32::consts::PI
            });
        }
        let lid = base + DVec3::Y * (y + size[1] as f64 * 0.5 + 0.006);
        let places = [
            (coffin, base + DVec3::Y * y),
            (cross[0], lid),
            (cross[1], lid + DVec3::Z * 0.15),
        ];
        for (e, p) in places {
            s.app.world.get_mut::<Transform>(e).unwrap().translation = p;
        }
        if now(lower_at - 0.3) {
            for e in grave_trestles {
                s.app.world.get_mut::<Transform>(e).unwrap().translation = hidden;
            }
        }
        if !off {
            set(
                &mut s,
                bride,
                HOLD_HANDS,
                if t < out_at.0 { 1.0 } else { 0.0 },
            );
            set(
                &mut s,
                groom,
                HOLD_HANDS,
                if t < out_at.0 { 1.0 } else { 0.0 },
            );
            let linked = if t > out_at.0 + 0.2 { 1.0 } else { 0.0 };
            set(&mut s, bride, ARM_IN_ARM, linked);
            set(&mut s, groom, ARM_IN_ARM, linked);
            let carrying = t > lift_at + LIFT_SECS as f64 - 0.3 && t < set_down_at;
            for &(e, _) in &bearers {
                set(&mut s, e, CARRY_COFFIN, if carrying { 1.0 } else { 0.0 });
                if now(lift_at) {
                    trigger(&mut s, e, "lift");
                }
                if now(set_down_at) {
                    trigger(&mut s, e, "set_down");
                }
                if now(lower_at) {
                    trigger(&mut s, e, "lower");
                }
            }
            let near = (s.at(boy) - base).length() < 3.2 && t > walk.0 - 0.5;
            set(&mut s, boy, BOW, if near { 1.0 } else { 0.0 });
            if now(ring_at) {
                trigger(&mut s, groom, "give_ring");
            }
            for &(g, _) in &guests {
                if now(cheer_at) {
                    trigger(&mut s, g, "cheer");
                }
            }
            for &(g, _) in &guests[..2] {
                if now(toast_at) {
                    trigger(&mut s, g, "toast");
                }
            }
            for &(at, who) in &throws {
                if now(at) {
                    trigger(&mut s, guests[who].0, "throw");
                }
                if now(at + GRAIN_RELEASE as f64) {
                    let from = hand(&s, guests[who].0);
                    let to = (bp + gp) * 0.5 + DVec3::new(0.0, 1.7, 0.6);
                    flying.push((who, from, to, t));
                }
            }
        }
        // Grain in the air: each handful spread, rising and falling over the couple.
        for (n, &g) in grains.iter().enumerate() {
            let handful = n / 6;
            let fly = flying.iter().find(|h| h.0 == handful && t - h.3 < flight);
            let p = match fly {
                Some(&(_, from, to, at)) => {
                    let u = (t - at) / flight;
                    let j = n as f64 * 2.399;
                    let spread = DVec3::new(j.cos(), 0.3 * (j * 1.7).sin(), j.sin()) * 0.45 * u;
                    from.lerp(to, u) + DVec3::Y * (4.0 * u * (1.0 - u) * 0.5) + spread
                }
                None => hidden,
            };
            s.app.world.get_mut::<Transform>(g).unwrap().translation = p;
        }
        s.app.update();
        // Most of the film watches both; the end of the day only the grave.
        if film && f % 2 == 0 && t <= 9.6 {
            s.shoot(
                &out.join(format!("rites_{:03}.png", f / 2)),
                DVec3::new(0.6, 3.4, 8.8),
                DVec3::new(0.6, 1.0, -3.8),
            );
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if f != (at / STEP).round() as usize {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let couple = (s.at(bride) + s.at(groom)) * 0.5;
            let (eye, target) = match name {
                "vows" => (
                    mid + DVec3::new(0.0, 1.55, 3.3),
                    mid + DVec3::new(0.0, 1.1, 0.0),
                ),
                "ring" => (
                    mid + DVec3::new(0.15, 1.35, 1.0),
                    mid + DVec3::new(0.0, 1.12, 0.15),
                ),
                "cheer" => (
                    mid + DVec3::new(0.0, 2.0, 7.2),
                    mid + DVec3::new(0.0, 1.2, 2.6),
                ),
                "arm" => (couple + DVec3::new(0.7, 1.4, 3.4), couple + DVec3::Y * 1.0),
                "grain" => {
                    let g = guests[0].1;
                    (
                        g + DVec3::new(3.6, 1.6, 2.8),
                        (g + couple) * 0.5 + DVec3::Y * 1.3,
                    )
                }
                "lift" | "set_down" => (base + DVec3::new(-2.7, 1.3, 2.6), base + DVec3::Y * 0.75),
                "lifted" => (base + DVec3::new(3.0, 1.8, 3.6), base + DVec3::Y * 1.15),
                "bearers" => (base + DVec3::new(0.9, 1.6, 4.0), base + DVec3::Y * 1.25),
                "bow" => (
                    boy_at + DVec3::new(1.7, 1.3, 2.7),
                    boy_at + DVec3::new(-1.0, 1.0, -0.4),
                ),
                "toast" => {
                    let m = (guests[0].1 + guests[1].1) * 0.5;
                    (m + DVec3::new(0.0, 1.6, 3.2), m + DVec3::Y * 1.4)
                }
                "lower" => (grave + DVec3::new(2.8, 1.7, 2.6), grave + DVec3::Y * 0.5),
                _ => (DVec3::new(0.6, 3.4, 8.8), DVec3::new(0.6, 1.0, -3.8)),
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Wash day at a house and the crier in the square (see the module docs, `town`).
fn town(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BASKET, BASKET_AT_FEET, BELL, HANG_LINEN, LAUNDRY, LINE_AHEAD, LINE_HIGH, READ,
        TAKE_IN_LINEN, WASH,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("TOWN_OFF").is_ok();
    let film = std::env::var("TOWN_FILM").is_ok();
    let only = std::env::var("TOWN_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(100 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let yaw_to = |from: DVec3, to: DVec3| {
        let d = to - from;
        (-d.x).atan2(-d.z) as f32
    };
    let piece = |s: &mut Stage, shape: Shape, at: DVec3, colour: u32| {
        let t = Transform::from_translation(at);
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, StandardMaterial::hex(colour).with_roughness(0.85)),
            ))
            .id()
    };
    let cuboid = |size: [f32; 3]| Shape::Cuboid { size };
    let pi = std::f32::consts::PI;
    let hidden = DVec3::new(0.0, -5.0, 0.0);
    // A cottage's front with its door, the washing line out from it on two posts, a tub
    // before the door on the other side; the square to the west, the crier's spot.
    let wall_z = -6.4;
    let door = DVec3::new(3.0, 0.0, wall_z + 0.4);
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([30.0, 0.01, 22.0], DVec3::new(0.0, 0.005, -2.0), 0x62703f),
            ([9.0, 3.4, 0.7], DVec3::new(5.0, 1.7, wall_z), 0xb8ab92),
            (
                [1.1, 2.1, 0.06],
                DVec3::new(3.0, 1.05, wall_z + 0.37),
                0x4a3424,
            ),
            ([6.0, 0.02, 4.0], DVec3::new(-4.0, 0.01, -2.8), 0x8a8172),
        ],
    );
    let line_z = wall_z + 0.35 + 2.6;
    let line = (4.8, 9.0);
    for x in [line.0, line.1] {
        piece(
            &mut s,
            cuboid([0.08, 1.9, 0.08]),
            DVec3::new(x, 0.95, line_z),
            0x6b5038,
        );
    }
    piece(
        &mut s,
        cuboid([line.1 as f32 - line.0 as f32, 0.008, 0.008]),
        DVec3::new((line.0 + line.1) * 0.5, LINE_HIGH as f64, line_z),
        0xd8d2c0,
    );
    let tub = DVec3::new(1.5, 0.0, wall_z + 0.35 + 1.7);
    piece(
        &mut s,
        Shape::Cylinder {
            radius: 0.36,
            height: 0.24,
            segments: 24,
        },
        tub + DVec3::Y * 0.12,
        0x7a5c3c,
    );
    piece(
        &mut s,
        Shape::Cylinder {
            radius: 0.32,
            height: 0.01,
            segments: 24,
        },
        tub + DVec3::Y * 0.235,
        0x5d7f8f,
    );
    piece(
        &mut s,
        cuboid([0.34, 0.02, 0.28]),
        tub + DVec3::new(0.0, 0.25, 0.12),
        0xeeeae0,
    );
    // The washer: out of the door with the washing on the hip.
    let washer = spawn(&mut s, 0, door, 0.0);
    let kneel_at = tub + DVec3::new(0.0, 0.0, 0.6);
    let peg_at = [
        DVec3::new(5.4, 0.0, line_z - LINE_AHEAD as f64),
        DVec3::new(6.2, 0.0, line_z - LINE_AHEAD as f64),
    ];
    // The basket set down on the ground (a wicker box, the washing heaped in it).
    let basket = [
        piece(&mut s, cuboid([0.36, 0.24, 0.54]), hidden, 0x7a5c36),
        piece(&mut s, cuboid([0.3, 0.08, 0.47]), hidden, 0xeeeae0),
    ];
    let put_basket = |s: &mut Stage, at: Option<DVec3>| {
        for (n, &e) in basket.iter().enumerate() {
            let y = if n == 0 { 0.12 } else { 0.26 };
            s.app.world.get_mut::<Transform>(e).unwrap().translation = match at {
                Some(at) => at + DVec3::Y * y,
                None => hidden,
            };
        }
    };
    // The washing on the line, made up front and kept out of sight until pegged.
    let sheets: Vec<Entity> = (0..2)
        .map(|_| piece(&mut s, cuboid([0.62, 0.72, 0.006]), hidden, 0xeeeae0))
        .collect();
    // The crier and the listeners round him.
    let crier_at = DVec3::new(-4.0, 0.0, -3.9);
    let crier = spawn(&mut s, 5, crier_at, pi);
    let _listeners: Vec<Entity> = [
        (2, -5.3, -1.9),
        (9, -4.2, -1.5),
        (10, -3.0, -2.0),
        (11, -4.8, -1.0),
    ]
    .into_iter()
    .map(|(i, x, z)| {
        let at = DVec3::new(x, 0.0, z);
        spawn(&mut s, i, at, yaw_to(at, crier_at))
    })
    .collect();
    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    // The timeline (s): the washer's walk out, washing, beats, walk to the line, two pieces
    // pegged out and one taken in again; the crier's bell, unrolling, reading, rolling up.
    let out_walk = (0.2, 2.8);
    let wash = (3.4, 9.0);
    let beats = [4.4, 6.2, 7.8];
    let to_line = (9.9, 13.1);
    let hangs = [13.8, 17.6];
    let step = (16.5, 17.3);
    let take_in = 20.5;
    let bell = (0.5, 5.5);
    let unroll = 5.6;
    let read = (6.6, 13.0);
    let roll_up = 13.1;
    let secs = 22.6;
    let stills = [
        ("warm_bell", 1.75),
        ("bell", 2.0),
        ("carry", 1.6),
        ("warm_bat", 3.9),
        ("wash", 5.3),
        ("beat", 6.5),
        ("warm_scroll", 6.3),
        ("unroll", 6.45),
        ("wide", 8.0),
        ("read", 9.4),
        ("crowd", 10.4),
        ("carry_line", 11.6),
        ("roll_up", 13.75),
        ("pick", 14.35),
        ("warm_linen", 14.6),
        ("hang", 15.25),
        ("line", 19.1),
        ("warm_take", 21.05),
        ("take_in", 21.25),
    ];
    let frames = (secs / STEP).round() as usize;
    let face = |s: &mut Stage, e: Entity, p: DVec3, yaw: f32| {
        let mut tf = s.app.world.get_mut::<Transform>(e).unwrap();
        tf.translation = p;
        tf.rotation = Quat::from_rotation_y(yaw);
    };
    let lerp_yaw = |a: f32, b: f32, u: f64| {
        let mut d = b - a;
        while d > pi {
            d -= 2.0 * pi;
        }
        while d < -pi {
            d += 2.0 * pi;
        }
        a + d * (u.clamp(0.0, 1.0) as f32)
    };
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        let span = |(a, b): (f64, f64)| ((t - a) / (b - a)).clamp(0.0, 1.0);
        // Where the washer is and which way it faces.
        let (p, yaw) = if t < out_walk.1 {
            let u = span(out_walk);
            (door.lerp(kneel_at, u), yaw_to(door, kneel_at))
        } else if t < to_line.0 {
            let u = span((out_walk.1, out_walk.1 + 0.4));
            (kneel_at, lerp_yaw(yaw_to(door, kneel_at), 0.0, u))
        } else if t < to_line.1 {
            let u = span(to_line);
            let turn = span((to_line.0, to_line.0 + 0.3));
            (
                kneel_at.lerp(peg_at[0], u),
                lerp_yaw(0.0, yaw_to(kneel_at, peg_at[0]), turn),
            )
        } else {
            let u = span(step);
            let turn = span((to_line.1, to_line.1 + 0.4));
            (
                peg_at[0].lerp(peg_at[1], u),
                lerp_yaw(yaw_to(kneel_at, peg_at[0]), pi, turn),
            )
        };
        face(&mut s, washer, p, yaw);
        // The basket: on the hip walking, down beside the tub, down at the feet by the line.
        let carrying = t < out_walk.1 + 0.2 || (t > to_line.0 - 0.1 && t < to_line.1 + 0.4);
        let down_at = if t < to_line.0 {
            kneel_at + DVec3::new(-0.55, 0.0, 0.15)
        } else {
            // At the left foot facing the line (+z): the body's left is +x.
            p + DVec3::new(-BASKET_AT_FEET.x as f64, 0.0, -BASKET_AT_FEET.z as f64)
        };
        put_basket(&mut s, (!carrying).then_some(down_at));
        // The washing on the line: up once pegged, the second down again once taken in.
        for (n, &e) in sheets.iter().enumerate() {
            let up = t > hangs[n] + HANG_LINEN.1 as f64
                && !(n == 1 && t > take_in + TAKE_IN_LINEN.0 as f64);
            let x = peg_at[n].x;
            s.app.world.get_mut::<Transform>(e).unwrap().translation = if up {
                DVec3::new(x, LINE_HIGH as f64 - 0.36, line_z)
            } else {
                hidden
            };
        }
        if !off {
            set(&mut s, washer, BASKET, if carrying { 1.0 } else { 0.0 });
            set(&mut s, washer, LAUNDRY, if carrying { 1.0 } else { 0.0 });
            let washing = t > wash.0 && t < wash.1;
            set(&mut s, washer, WASH, if washing { 1.0 } else { 0.0 });
            for &b in &beats {
                if now(b) {
                    trigger(&mut s, washer, "beat");
                }
            }
            for &h in &hangs {
                if now(h) {
                    trigger(&mut s, washer, "hang");
                }
            }
            if now(take_in) {
                trigger(&mut s, washer, "take_in");
            }
            let ringing = t > bell.0 && t < bell.1;
            set(&mut s, crier, BELL, if ringing { 1.0 } else { 0.0 });
            let reading = t > read.0 && t < read.1;
            set(&mut s, crier, READ, if reading { 1.0 } else { 0.0 });
            if now(unroll) {
                trigger(&mut s, crier, "unroll");
            }
            if now(roll_up) {
                trigger(&mut s, crier, "roll_up");
            }
        } else {
            // As before: the game's basket (a shopper's, on the arm, the old way).
            set(&mut s, washer, BASKET, if carrying { 1.0 } else { 0.0 });
        }
        s.app.update();
        if film && f % 2 == 0 && (3.0..=15.6).contains(&t) {
            // The crier's bell and unrolling, the washer beating at the tub, the crier
            // reading over the listeners' heads, the washer pegging out on the line: each
            // held, the camera gliding between them.
            let crier_view = (DVec3::new(-3.5, 2.6, -0.3), DVec3::new(-4.0, 1.25, -3.9));
            let tub_view = (DVec3::new(3.2, 1.6, -1.9), DVec3::new(1.5, 0.6, -4.0));
            let line_view = (DVec3::new(6.4, 1.8, -0.6), DVec3::new(5.8, 1.2, -3.8));
            let keys = [
                (3.0, crier_view),
                (6.9, crier_view),
                (7.6, tub_view),
                (9.3, tub_view),
                (10.0, crier_view),
                (11.6, crier_view),
                (13.0, line_view),
            ];
            let (mut eye, mut target) = keys[keys.len() - 1].1;
            for w in keys.windows(2) {
                if t >= w[0].0 && t < w[1].0 {
                    let u = span((w[0].0, w[1].0));
                    let u = u * u * (3.0 - 2.0 * u);
                    eye = w[0].1.0.lerp(w[1].1.0, u);
                    target = w[0].1.1.lerp(w[1].1.1, u);
                }
            }
            s.shoot(
                &out.join(format!("town_{:03}.png", (f - (3.0 / STEP) as usize) / 2)),
                eye,
                target,
            );
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if f != (at / STEP).round() as usize {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let w = s.at(washer);
            if std::env::var("TOWN_DEBUG").is_ok() {
                let a = s.app.world.get::<engine_anim::Animator>(washer).unwrap();
                let p = s.app.world.get::<AnimationParams>(washer).unwrap();
                eprintln!(
                    "{name}: overlay {:?} wash {} washing {}",
                    a.overlay().map(|o| (o.clip.name.clone(), o.time)),
                    p.get(WASH),
                    p.get("washing")
                );
            }
            let (eye, target) = match name {
                "carry" | "carry_line" => (w + DVec3::new(-2.2, 1.4, 2.0), w + DVec3::Y * 0.95),
                "wash" | "beat" | "warm_bat" => (
                    w + DVec3::new(1.5, 1.05, -0.35),
                    w + DVec3::new(0.0, 0.5, -0.4),
                ),
                "bell" | "warm_bell" => (
                    crier_at + DVec3::new(-0.4, 1.75, 1.7),
                    crier_at + DVec3::Y * 1.35,
                ),
                "unroll" | "read" | "roll_up" | "warm_scroll" => (
                    crier_at + DVec3::new(-0.2, 1.65, 1.5),
                    crier_at + DVec3::Y * 1.25,
                ),
                "crowd" => (
                    crier_at + DVec3::new(2.6, 2.0, 5.2),
                    crier_at + DVec3::new(-0.4, 1.1, 1.6),
                ),
                "pick" | "hang" | "warm_linen" | "take_in" | "warm_take" => (
                    w + DVec3::new(1.8, 1.5, 2.1),
                    w + DVec3::new(0.0, 1.15, 0.3),
                ),
                "line" => (
                    w + DVec3::new(1.4, 1.6, 3.4),
                    w + DVec3::new(0.4, 1.2, -0.2),
                ),
                _ => (DVec3::new(0.6, 3.2, 7.6), DVec3::new(0.6, 1.0, -4.0)),
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

fn fields(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BIND, BIND_SHEAF, CARRY_WATER, DIP, DIP_AHEAD, DIP_WATER_BELOW, DRAW, HOE, PAILS_LET_GO,
        REAP, SOW, WINDLASS,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("FIELDS_OFF").is_ok();
    let film = std::env::var("FIELDS_FILM").is_ok();
    let only = std::env::var("FIELDS_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(200 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let yaw_to = |from: DVec3, to: DVec3| {
        let d = to - from;
        (-d.x).atan2(-d.z) as f32
    };
    let piece_rot = |s: &mut Stage, shape: Shape, at: DVec3, rot: Quat, colour: u32| {
        let t = Transform::from_translation(at).with_rotation(rot);
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, StandardMaterial::hex(colour).with_roughness(0.9)),
            ))
            .id()
    };
    let piece = |s: &mut Stage, shape: Shape, at: DVec3, colour: u32| {
        piece_rot(s, shape, at, Quat::IDENTITY, colour)
    };
    let cyl = |radius: f32, height: f32| Shape::Cylinder {
        radius,
        height,
        segments: 10,
    };
    let cuboid = |size: [f32; 3]| Shape::Cuboid { size };
    let pi = std::f32::consts::PI;
    let hidden = DVec3::new(0.0, -5.0, 0.0);
    // A cheap scatter for the corn and the grains.
    let mut seed = 0x2545_f491_u64;
    let mut rand = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };

    // ---- The harvest field (x -8.5..-1.5): stubble behind the reapers, the standing corn
    // ahead of them, sheaves lying and stooks set up behind the binder.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([40.0, 0.01, 24.0], DVec3::new(3.0, 0.005, -2.0), 0x62703f),
            ([7.4, 0.012, 7.0], DVec3::new(-5.0, 0.006, 1.0), 0xb59a5a),
            ([7.4, 0.012, 5.0], DVec3::new(-5.0, 0.006, -5.0), 0x9c8445),
        ],
    );
    let reap_slots = [-6.0, -4.2];
    let reap_z0 = -2.0;
    let corn_from = -2.55;
    // The standing corn: close-set tufts narrowing to the ears (open on the right, so the
    // reapers can be seen from that side).
    let mut corn: Vec<(Entity, DVec3)> = Vec::new();
    let mut z = corn_from;
    while z > -7.0 {
        let mut x = -8.0;
        while x < -3.35 {
            let p = DVec3::new(x + (rand() - 0.5) * 0.08, 0.0, z + (rand() - 0.5) * 0.08);
            let k = (rand() * 3.0) as usize % 3;
            let tall = [0.88f32, 0.94, 1.0][k];
            let tuft = piece(
                &mut s,
                Shape::Cone {
                    radius: 0.07,
                    height: tall,
                    segments: 6,
                },
                p + DVec3::Y * (tall as f64 * 0.5),
                [0xcfae5a, 0xc29f4c, 0xd8bb6c][k],
            );
            corn.push((tuft, p));
            x += 0.15;
        }
        z -= 0.15;
    }
    // Cut corn lying in the swath to the left of each reaper.
    for &x in &reap_slots {
        for i in 0..3 {
            piece_rot(
                &mut s,
                cuboid([0.5, 0.05, 0.22]),
                DVec3::new(x - 0.55, 0.03, reap_z0 + 0.25 + i as f64 * 0.45),
                Quat::from_rotation_y(0.4 + 0.3 * i as f32),
                0xcaa756,
            );
        }
    }
    let sheaf = |s: &mut Stage, at: DVec3, rot: Quat| {
        // Lying: the straw along `rot`'s +Y, the ears at its head, a band round it.
        let axis = (rot * Vec3::Y).as_dvec3();
        piece_rot(s, cyl(0.075, 0.6), at, rot, 0xc9a24e);
        piece_rot(s, cyl(0.098, 0.18), at + axis * 0.36, rot, 0xb08a3c);
        piece_rot(
            s,
            Shape::Torus {
                radius: 0.078,
                tube: 0.012,
                segments: 16,
            },
            at - axis * 0.04,
            rot,
            0xa98a45,
        );
    };
    let binder_at = DVec3::new(-5.1, 0.0, reap_z0 + 2.2);
    for (i, dx) in [-0.9, 0.7, 1.6].into_iter().enumerate() {
        let rot = Quat::from_rotation_y(0.3 * i as f32 - 0.2) * Quat::from_rotation_z(pi * 0.5);
        sheaf(
            &mut s,
            binder_at + DVec3::new(dx, 0.1, 0.6 + 0.3 * i as f64),
            rot,
        );
    }
    for c in [DVec3::new(-6.4, 0.0, 3.4), DVec3::new(-3.6, 0.0, 3.8)] {
        // A stook: sheaves stood ears up, leaned in together.
        for k in 0..6 {
            let a = k as f32 / 6.0 * 2.0 * pi;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let rot = Quat::from_axis_angle(out.cross(Vec3::Y).normalize(), 0.22) * Quat::IDENTITY;
            let base = c + (out * 0.2).as_dvec3();
            let axis = (rot * Vec3::Y).as_dvec3();
            sheaf(&mut s, base + axis * 0.36, rot);
        }
    }

    // ---- The sown land (x 0.5..3.5, ploughed) and the bean rows being weeded (x 4..6).
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([3.2, 0.014, 14.0], DVec3::new(2.0, 0.007, -2.0), 0x5e4a33),
            ([2.4, 0.012, 9.0], DVec3::new(5.0, 0.006, -2.5), 0x6a5a3e),
        ],
    );
    for i in 0..9 {
        piece(
            &mut s,
            cuboid([0.05, 0.03, 14.0]),
            DVec3::new(0.6 + i as f64 * 0.35, 0.02, -2.0),
            0x4a3a28,
        );
    }
    for row in [4.4, 5.6] {
        let mut z = -6.8;
        while z < 1.6 {
            piece(
                &mut s,
                cuboid([0.16, 0.14, 0.12]),
                DVec3::new(row + (rand() - 0.5) * 0.04, 0.07, z),
                0x4f7a32,
            );
            z += 0.3;
        }
    }
    // Weeds between the rows ahead of the hoer.
    for i in 0..10 {
        piece(
            &mut s,
            cuboid([0.08, 0.06, 0.08]),
            DVec3::new(5.0 + (rand() - 0.5) * 0.5, 0.03, -2.4 - i as f64 * 0.4),
            0x6f8f3a,
        );
    }

    // ---- The well (x 10, z -2.5) with its windlass, and a cottage door to carry home to.
    let well = DVec3::new(10.0, 0.0, -2.5);
    piece(
        &mut s,
        Shape::Cylinder {
            radius: 0.56,
            height: 0.76,
            segments: 28,
        },
        well + DVec3::Y * 0.38,
        0x8d8679,
    );
    piece(
        &mut s,
        Shape::Cylinder {
            radius: 0.41,
            height: 0.01,
            segments: 28,
        },
        well + DVec3::Y * 0.765,
        0x16181a,
    );
    // The windlass runs along z from the winder over the well: posts, the drum, the rope.
    let axle = well
        + DVec3::new(
            WINDLASS.x as f64,
            WINDLASS.y as f64,
            0.95 + WINDLASS.z as f64,
        );
    for z in [0.32, -0.46] {
        piece(
            &mut s,
            cuboid([0.09, 0.42, 0.09]),
            DVec3::new(axle.x, 0.76 + 0.21 + 0.03, well.z + z),
            0x6b5038,
        );
    }
    piece_rot(
        &mut s,
        Shape::Cylinder {
            radius: 0.09,
            height: 0.7,
            segments: 16,
        },
        DVec3::new(axle.x, axle.y, well.z - 0.02),
        Quat::from_rotation_x(pi * 0.5),
        0x7a5a3a,
    );
    let rope_x = axle.x + 0.09;
    let rope = piece(&mut s, cyl(0.011, 1.0), hidden, 0xb9a77f);
    let bucket = piece(&mut s, cyl(0.12, 0.22), hidden, 0x6e5034);
    let draw_at = well + DVec3::new(0.0, 0.0, 0.95);
    // Two pails waiting by the winder's feet, and the pails stood down at the door after.
    let waiting: Vec<Entity> = [-0.45, -0.72]
        .into_iter()
        .map(|dx| {
            piece(
                &mut s,
                cyl(0.13, 0.24),
                draw_at + DVec3::new(dx, 0.12, 0.1),
                0x86663f,
            )
        })
        .collect();
    let wall_z = 5.6;
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([7.0, 3.2, 0.7], DVec3::new(10.0, 1.6, wall_z), 0xb8ab92),
            (
                [1.1, 2.1, 0.06],
                DVec3::new(10.0, 1.05, wall_z - 0.37),
                0x4a3424,
            ),
        ],
    );
    let door = DVec3::new(10.0, 0.0, wall_z - 0.95);
    let set_down_pails: Vec<(Entity, Entity)> = (0..2)
        .map(|_| {
            (
                piece(&mut s, cyl(0.13, 0.24), hidden, 0x86663f),
                piece(&mut s, cyl(0.118, 0.01), hidden, 0x3e5a66),
            )
        })
        .collect();

    // ---- The pond (x 14 on): its water a little below the bank.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[([12.0, 0.06, 24.0], DVec3::new(20.0, 0.0, -2.0), 0x3f5c66)],
    );
    // A raised bank along its edge to kneel on, the water `DIP_WATER_BELOW` under it.
    let bank = DIP_WATER_BELOW as f64 + 0.03;
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[(
            [2.4, bank as f32 * 2.0, 24.0],
            DVec3::new(12.8, 0.0, -2.0),
            0x5b6a3a,
        )],
    );
    let dip_at = DVec3::new(14.0 - DIP_AHEAD as f64 + 0.16, bank, -1.0);

    // ---- The people.
    let reapers: Vec<Entity> = [(1usize, reap_slots[0]), (3, reap_slots[1])]
        .into_iter()
        .map(|(i, x)| spawn(&mut s, i, DVec3::new(x, 0.0, reap_z0), 0.0))
        .collect();
    let binder = spawn(&mut s, 2, binder_at, 0.0);
    let sower_from = DVec3::new(2.0, 0.0, 3.2);
    let sower = spawn(&mut s, 5, sower_from, 0.0);
    let hoe_from = DVec3::new(5.0, 0.0, -1.6);
    let hoer = spawn(&mut s, 6, hoe_from, 0.0);
    let drawer = spawn(&mut s, 0, draw_at, 0.0);
    let dipper = spawn(&mut s, 10, dip_at, -pi * 0.5);
    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let place = |s: &mut Stage, e: Entity, p: DVec3, yaw: f32| {
        let mut tf = s.app.world.get_mut::<Transform>(e).unwrap();
        tf.translation = p;
        tf.rotation = Quat::from_rotation_y(yaw);
    };
    let move_to = |s: &mut Stage, e: Entity, p: DVec3| {
        s.app.world.get_mut::<Transform>(e).unwrap().translation = p;
    };

    // The timeline (s). Reapers and binder: a bout of work, then a 0.8 s step on (the
    // reapers 0.4 m, the binder too), each 6 s from 0.5; a sheaf bound each bout. The hoer:
    // 2.7 s of hoeing and a 0.8 s step of 0.45 m. The sower walks the land at 0.55 m/s. The
    // winder draws, then carries the pails home and sets them down at the door; the dipper
    // dips throughout.
    let work_from = 0.5;
    let reap_cycle = 6.0;
    let step_secs = 0.8;
    let binds = [2.2, 8.2, 14.2];
    let hoe_cycle = 3.5;
    let draw = (0.5, 12.0);
    let carry = (12.6, 19.4);
    let set_down = 19.6;
    let secs = 22.0;
    let stills = [
        ("warm_reap", 1.1),
        ("reap", 1.25),
        ("cut", 4.05),
        ("step", 6.1),
        ("warm_sheaf", 3.0),
        ("bind", 3.45),
        ("tie", 3.75),
        ("laid", 4.5),
        ("field", 7.0),
        ("warm_sow", 2.3),
        ("sow", 2.6),
        ("cast", 3.15),
        ("hoe", 2.0),
        ("hoe_step", 3.8),
        ("warm_draw", 1.6),
        ("draw", 2.0),
        ("draw_low", 2.8),
        ("warm_dip", 2.4),
        ("dip", 1.45),
        ("dip_left", 4.45),
        ("warm_carry", 13.3),
        ("carry", 15.0),
        ("set_down", set_down + 0.8),
        ("home", 21.4),
    ];
    let frames = (secs / STEP).round() as usize;
    // Grains in flight: (entity, position, velocity); landed ones stay where they fell.
    let mut grains: Vec<(Entity, DVec3, DVec3)> = Vec::new();
    let mut cast_events = 0;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        let span = |(a, b): (f64, f64)| ((t - a) / (b - a)).clamp(0.0, 1.0);
        // Bouts and steps: how far into the cycle, how many steps taken so far.
        let bout = |cycle: f64| -> (bool, f64) {
            if t < work_from {
                return (false, 0.0);
            }
            let k = (t - work_from) / cycle;
            let into = (k.fract()) * cycle;
            let stepping = into > cycle - step_secs;
            let done = k.floor()
                + if stepping {
                    (into - (cycle - step_secs)) / step_secs
                } else {
                    0.0
                };
            (stepping, done)
        };
        let (reap_step, reap_done) = bout(reap_cycle);
        for (n, &e) in reapers.iter().enumerate() {
            move_to(
                &mut s,
                e,
                DVec3::new(reap_slots[n], 0.0, reap_z0 - 0.4 * reap_done),
            );
        }
        move_to(&mut s, binder, binder_at - DVec3::Z * 0.4 * reap_done);
        // The corn falls to each reaper's sickle as the cut line moves on.
        for &(tuft, p) in &corn {
            let cut = reap_slots.iter().any(|&x| {
                (p.x - x).abs() < 0.9
                    && p.z > reap_z0 - 0.4 * reap_done - 0.62
                    && t > work_from + 0.8
            });
            if cut {
                let mut tf = s.app.world.get_mut::<Transform>(tuft).unwrap();
                if tf.translation.y > -1.0 {
                    tf.translation = hidden;
                }
            }
        }
        let (hoe_step, hoe_done) = bout(hoe_cycle);
        move_to(&mut s, hoer, hoe_from - DVec3::Z * 0.45 * hoe_done);
        let sow_t = (t - work_from).max(0.0);
        move_to(&mut s, sower, sower_from - DVec3::Z * 0.55 * sow_t);
        // The winder: at the well, then home with the pails.
        let home_yaw = yaw_to(draw_at, door);
        let (wp, wyaw) = if t < carry.0 {
            (
                draw_at,
                if t < draw.1 + 0.2 {
                    0.0
                } else {
                    lerp_angle(0.0, home_yaw, span((draw.1 + 0.2, carry.0)))
                },
            )
        } else {
            (draw_at.lerp(door, span(carry)), home_yaw)
        };
        place(&mut s, drawer, wp, wyaw);
        // The bucket comes up the shaft as the windlass turns, and the rope with it.
        let up = span(draw);
        let bucket_y = -2.6 + (0.88 + 2.6) * up;
        let bucket_at = DVec3::new(rope_x, bucket_y, well.z);
        move_to(
            &mut s,
            bucket,
            if t < draw.1 + 0.5 { bucket_at } else { hidden },
        );
        let rope_top = DVec3::new(rope_x, axle.y, well.z);
        let rope_low = bucket_at + DVec3::Y * 0.2;
        {
            let len = (rope_top.y - rope_low.y).max(0.05);
            let mut tf = s.app.world.get_mut::<Transform>(rope).unwrap();
            tf.translation = (rope_top + rope_low) * 0.5;
            tf.scale = Vec3::new(1.0, len as f32, 1.0);
        }
        for &e in &waiting {
            if t > carry.0 {
                move_to(&mut s, e, hidden);
            }
        }
        // The pails left standing at the door once let go.
        let down = t > set_down + PAILS_LET_GO as f64;
        for (n, &(pail, water)) in set_down_pails.iter().enumerate() {
            let side = if n == 0 { -1.0 } else { 1.0 };
            let r = Quat::from_rotation_y(home_yaw);
            let at = door + (r * Vec3::new(0.3 * side, 0.0, -0.08)).as_dvec3();
            move_to(
                &mut s,
                pail,
                if down { at + DVec3::Y * 0.12 } else { hidden },
            );
            move_to(
                &mut s,
                water,
                if down { at + DVec3::Y * 0.243 } else { hidden },
            );
        }
        if !off {
            let reaping = t > work_from && !reap_step;
            for &e in &reapers {
                set(&mut s, e, REAP, if reaping { 1.0 } else { 0.0 });
            }
            set(&mut s, binder, BIND, if reaping { 1.0 } else { 0.0 });
            for &b in &binds {
                if now(b) {
                    trigger(&mut s, binder, "bind");
                }
                if now(b + BIND_SHEAF.1 as f64) {
                    // The sheaf laid down ahead, across the binder.
                    let at = s.at(binder) + DVec3::new(0.0, 0.11, -0.58);
                    sheaf(&mut s, at, Quat::from_rotation_z(-pi * 0.5));
                }
            }
            set(
                &mut s,
                hoer,
                HOE,
                if t > work_from && !hoe_step { 1.0 } else { 0.0 },
            );
            set(&mut s, sower, SOW, if t > work_from { 1.0 } else { 0.0 });
            let drawing = t > draw.0 && t < draw.1;
            set(&mut s, drawer, DRAW, if drawing { 1.0 } else { 0.0 });
            if now(draw.0) {
                trigger(&mut s, drawer, "wind");
            }
            let carrying = t > carry.0 - 0.4 && t < set_down;
            set(
                &mut s,
                drawer,
                CARRY_WATER,
                if carrying { 1.0 } else { 0.0 },
            );
            if now(set_down) {
                trigger(&mut s, drawer, "set_down_pails");
            }
            set(&mut s, dipper, DIP, if t > work_from { 1.0 } else { 0.0 });
        } else {
            // As before: only the chores' hoeing (the game's `hoe`).
            set(
                &mut s,
                hoer,
                HOE,
                if t > work_from && !hoe_step { 1.0 } else { 0.0 },
            );
        }
        s.app.update();
        // A handful of seed flung at each cast, flying out to the sower's right.
        let casts = s
            .app
            .world
            .get::<engine_anim::Animator>(sower)
            .map_or(0, |a| {
                a.events.iter().filter(|e| e.name == "seed_cast").count()
            });
        cast_events += casts;
        if casts > 0 {
            let r = s.app.world.get::<Transform>(sower).unwrap().rotation;
            let from = s.at(sower) + (r * Vec3::new(0.45, 1.2, -0.42)).as_dvec3();
            for _ in 0..18 {
                let spread = (rand() - 0.5) * 1.4;
                let dir = r * Vec3::new(1.0, 0.0, -0.6 + spread as f32).normalize();
                let speed = 2.0 + rand() * 1.6;
                let v = dir.as_dvec3() * speed + DVec3::Y * (0.8 + rand() * 0.8);
                let e = piece(
                    &mut s,
                    Shape::Sphere {
                        radius: 0.016,
                        segments: 6,
                    },
                    from,
                    0xe0c27a,
                );
                grains.push((e, from, v));
            }
        }
        for (e, p, v) in grains.iter_mut() {
            if p.y <= 0.03 {
                continue;
            }
            v.y -= 9.81 * STEP;
            *p += *v * STEP;
            if p.y < 0.03 {
                p.y = 0.03;
            }
            s.app.world.get_mut::<Transform>(*e).unwrap().translation = *p;
        }
        if std::env::var("FIELDS_DEBUG").is_ok() && f % 60 == 0 {
            let p = s.app.world.get::<AnimationParams>(drawer).unwrap();
            eprintln!(
                "t {t:.1}: casts {cast_events} drawing {} carrying {} pails {}",
                p.get("drawing"),
                p.get("carrying_water"),
                p.get("holding_pails")
            );
        }
        // Views that keep with the one they watch: (who, eye offset, target offset).
        let view = |s: &Stage, e: Entity, eye: DVec3, target: DVec3| {
            let at = s.at(e);
            (at + eye, at + target)
        };
        let reap_view = view(
            &s,
            reapers[1],
            DVec3::new(2.6, 1.9, 2.4),
            DVec3::new(-0.9, 0.5, -0.4),
        );
        let bind_view = view(
            &s,
            binder,
            DVec3::new(2.4, 1.35, -0.2),
            DVec3::new(-0.3, 0.5, -0.5),
        );
        let sow_view = view(
            &s,
            sower,
            DVec3::new(2.4, 1.7, -2.6),
            DVec3::new(0.5, 0.95, -0.2),
        );
        let hoe_view = view(
            &s,
            hoer,
            DVec3::new(2.2, 1.5, -2.0),
            DVec3::new(0.0, 0.7, -0.4),
        );
        let draw_view = view(
            &s,
            drawer,
            DVec3::new(2.0, 1.6, 0.4),
            DVec3::new(0.0, 0.95, -0.6),
        );
        let dip_view = view(
            &s,
            dipper,
            DVec3::new(-0.6, 1.4, 2.3),
            DVec3::new(0.4, 0.35, -0.1),
        );
        let carry_view = (door + DVec3::new(2.6, 1.7, -3.4), wp + DVec3::Y * 0.85);
        if film && f % 2 == 0 && (0.8..=21.6).contains(&t) {
            let keys = [
                (0.8, reap_view),
                (3.0, reap_view),
                (3.6, bind_view),
                (5.6, bind_view),
                (6.3, sow_view),
                (8.6, sow_view),
                (9.3, hoe_view),
                (10.8, hoe_view),
                (11.5, draw_view),
                (12.9, draw_view),
                (13.6, dip_view),
                (15.4, dip_view),
                (16.2, carry_view),
            ];
            let (mut eye, mut target) = keys[keys.len() - 1].1;
            for w in keys.windows(2) {
                if t >= w[0].0 && t < w[1].0 {
                    let u = span((w[0].0, w[1].0));
                    let u = u * u * (3.0 - 2.0 * u);
                    eye = w[0].1.0.lerp(w[1].1.0, u);
                    target = w[0].1.1.lerp(w[1].1.1, u);
                }
            }
            s.shoot(
                &out.join(format!("fields_{:03}.png", (f - (0.8 / STEP) as usize) / 2)),
                eye,
                target,
            );
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if f != (at / STEP).round() as usize {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let near = |e: Entity, eye: DVec3, target: DVec3| view(&s, e, eye, target);
            let (eye, target) = match name {
                "warm_reap" | "reap" | "cut" => near(
                    reapers[1],
                    DVec3::new(1.7, 1.25, 0.9),
                    DVec3::new(-0.15, 0.5, -0.45),
                ),
                "step" => near(
                    reapers[1],
                    DVec3::new(2.3, 1.2, -0.4),
                    DVec3::new(0.0, 0.7, -0.2),
                ),
                "warm_sheaf" | "bind" | "tie" | "laid" => near(
                    binder,
                    DVec3::new(1.9, 1.2, -0.9),
                    DVec3::new(0.0, 0.55, -0.35),
                ),
                "field" => reap_view,
                "warm_sow" | "sow" | "cast" => near(
                    sower,
                    DVec3::new(1.6, 1.5, -2.2),
                    DVec3::new(0.35, 1.0, -0.2),
                ),
                "hoe" | "hoe_step" => hoe_view,
                "warm_draw" | "draw" | "draw_low" => near(
                    drawer,
                    DVec3::new(1.6, 1.5, 0.3),
                    DVec3::new(0.0, 0.95, -0.5),
                ),
                "warm_dip" | "dip" | "dip_left" => near(
                    dipper,
                    DVec3::new(-0.3, 1.2, 1.9),
                    DVec3::new(0.35, 0.35, -0.1),
                ),
                "warm_carry" | "carry" => {
                    let w = s.at(drawer);
                    let r = s.app.world.get::<Transform>(drawer).unwrap().rotation;
                    let side = (r * Vec3::new(-2.0, 0.0, -1.6)).as_dvec3();
                    (w + side + DVec3::Y * 1.4, w + DVec3::Y * 0.8)
                }
                _ => (
                    door + DVec3::new(1.6, 1.4, -2.2),
                    door + DVec3::new(0.0, 0.5, -0.2),
                ),
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

fn haul(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BARREL, CARRY_KINDS, CARRY_LOAD, CRATE, LIFT_LOAD_SECS, LOAD_AHEAD, LOAD_GRIPPED,
        LOAD_RELEASED, SACK, SET_DOWN_LOAD_SECS,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("HAUL_OFF").is_ok();
    let film = std::env::var("HAUL_FILM").is_ok();
    let only = std::env::var("HAUL_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3| {
        let (path, h) = &people[i];
        s.person(
            p,
            BodyRequest::human(300 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        )
    };
    let piece_rot = |s: &mut Stage, shape: Shape, at: DVec3, rot: Quat, colour: u32| {
        let t = Transform::from_translation(at).with_rotation(rot);
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, StandardMaterial::hex(colour).with_roughness(0.85)),
            ))
            .id()
    };
    let pi = std::f32::consts::PI;
    let hidden = DVec3::new(0.0, -5.0, 0.0);
    // One piece of goods standing or lying on the ground at `at` (its foot), as its parts.
    let goods = |s: &mut Stage, kind: usize, at: DVec3, yaw: f32| -> Vec<(Entity, DVec3)> {
        let r = Quat::from_rotation_y(yaw);
        match kind {
            0 => vec![(
                piece_rot(
                    s,
                    Shape::Cuboid {
                        size: CRATE.to_array(),
                    },
                    at + DVec3::Y * (CRATE.y as f64 * 0.5),
                    r,
                    0x8f6d43,
                ),
                DVec3::Y * (CRATE.y as f64 * 0.5),
            )],
            1 => vec![(
                piece_rot(
                    s,
                    Shape::Capsule {
                        radius: SACK.x,
                        height: SACK.y,
                        segments: 12,
                    },
                    at + DVec3::Y * SACK.x as f64,
                    r * Quat::from_rotation_z(pi * 0.5),
                    0x857049,
                ),
                DVec3::Y * SACK.x as f64,
            )],
            _ => {
                let mid = DVec3::Y * (BARREL.y as f64 * 0.5);
                let mut v = vec![(
                    piece_rot(
                        s,
                        Shape::Cylinder {
                            radius: BARREL.x,
                            height: BARREL.y,
                            segments: 16,
                        },
                        at + mid,
                        r,
                        0x6d4a2b,
                    ),
                    mid,
                )];
                for dy in [-0.22, 0.22] {
                    let o = mid + DVec3::Y * dy;
                    v.push((
                        piece_rot(
                            s,
                            Shape::Cylinder {
                                radius: BARREL.x + 0.012,
                                height: 0.05,
                                segments: 16,
                            },
                            at + o,
                            r,
                            0x3a3a38,
                        ),
                        o,
                    ));
                }
                v
            }
        }
    };
    let put = |s: &mut Stage, parts: &[(Entity, DVec3)], at: Option<DVec3>| {
        for &(e, o) in parts {
            s.app.world.get_mut::<Transform>(e).unwrap().translation = match at {
                Some(at) => at + o,
                None => hidden,
            };
        }
    };
    // A warehouse yard: the store's wall and its stacks behind the porters, a shop's front with
    // its doorsteps ahead of them across the yard.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([20.0, 0.01, 16.0], DVec3::new(0.0, 0.005, -2.0), 0x8a8478),
            ([12.0, 3.6, 0.7], DVec3::new(0.0, 1.8, 3.4), 0x9c8f78),
            ([3.0, 2.8, 0.06], DVec3::new(0.0, 1.4, 3.03), 0x4a3424),
            ([12.0, 3.2, 0.7], DVec3::new(0.0, 1.6, -6.6), 0xb8ab92),
            ([1.1, 2.1, 0.06], DVec3::new(-1.6, 1.05, -6.23), 0x4a3424),
            ([1.1, 2.1, 0.06], DVec3::new(1.6, 1.05, -6.23), 0x4a3424),
        ],
    );
    let lanes = [-2.4, 0.0, 2.4];
    for (n, &x) in [-4.6, -3.9, 3.9, 4.6].iter().enumerate() {
        for k in 0..3 {
            let kind = (n + k) % 3;
            goods(
                &mut s,
                kind,
                DVec3::new(x, 0.0, 1.6 + k as f64 * 0.62),
                0.2 * k as f32,
            );
        }
    }
    // The porters: a crate, a sack, a barrel, each lying ahead of its porter to start.
    let start_z = 0.4;
    let walk = 4.6;
    let porters: Vec<Entity> = [1usize, 3, 5]
        .iter()
        .zip(lanes)
        .map(|(&i, x)| spawn(&mut s, i, DVec3::new(x, 0.0, start_z)))
        .collect();
    let loads: Vec<Vec<(Entity, DVec3)>> = (0..3)
        .map(|k| {
            goods(
                &mut s,
                k,
                DVec3::new(lanes[k], 0.0, start_z - LOAD_AHEAD as f64),
                0.0,
            )
        })
        .collect();
    // As the game drew it before: the piece fixed before the chest (on the shoulder for the
    // sack) while carried.
    let npc_style = off || std::env::var("HAUL_NPC_PIECE").is_ok();
    let npc_at = [
        DVec3::new(0.0, 1.02, -0.34),
        DVec3::new(0.17, 1.6, 0.02),
        DVec3::new(0.0, 0.95, -0.36),
    ];
    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    // The timeline (s), each porter a little after the one before: lift, carry across the
    // yard, set down at the shop's doorstep.
    let lift_at = |k: usize| 0.5 + 0.45 * k as f64;
    let walk_span = |k: usize| {
        let a = lift_at(k) + LIFT_LOAD_SECS as f64 + 0.2;
        (a, a + walk / 0.95)
    };
    let set_down_at = |k: usize| walk_span(k).1 + 0.25;
    let secs = set_down_at(2) + SET_DOWN_LOAD_SECS as f64 + 0.8;
    let stills: Vec<(String, f64)> = (0..3)
        .flat_map(|k| {
            let name = ["crate", "sack", "barrel"][k];
            [
                (format!("warm_{name}"), lift_at(k) + 0.62),
                (format!("lift_{name}"), lift_at(k) + 0.75),
                (format!("up_{name}"), lift_at(k) + 1.25),
                (format!("carry_{name}"), walk_span(k).0 + 2.2),
                (format!("set_down_{name}"), set_down_at(k) + 0.7),
            ]
        })
        .chain([("yard".to_string(), walk_span(1).0 + 1.6)])
        .collect();
    let frames = (secs / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        for k in 0..3 {
            let e = porters[k];
            let (a, b) = walk_span(k);
            let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
            let u = u * u * (3.0 - 2.0 * u);
            let p = DVec3::new(lanes[k], 0.0, start_z - walk * u);
            s.app.world.get_mut::<Transform>(e).unwrap().translation = p;
            // The load: on the ground until gripped, in the hands, on the doorstep once let go.
            let lifted = t >= lift_at(k) + LOAD_GRIPPED as f64;
            let down = t >= set_down_at(k) + LOAD_RELEASED as f64;
            let doorstep = DVec3::new(lanes[k], 0.0, start_z - walk - LOAD_AHEAD as f64);
            if npc_style {
                // The game's way: on the ground until the lift is over, then fixed to the body.
                let held = t >= lift_at(k) + LIFT_LOAD_SECS as f64
                    && t < set_down_at(k) + SET_DOWN_LOAD_SECS as f64;
                let gone = t >= set_down_at(k) + SET_DOWN_LOAD_SECS as f64;
                let at = if held {
                    Some(p + npc_at[k] - loads[k][0].1)
                } else if gone {
                    Some(doorstep)
                } else {
                    Some(DVec3::new(lanes[k], 0.0, start_z - LOAD_AHEAD as f64))
                };
                put(&mut s, &loads[k], at);
                if !off {
                    let up = held;
                    set(&mut s, e, CARRY_LOAD, if up { 1.0 } else { 0.0 });
                    set(&mut s, e, CARRY_KINDS[k], if up { 1.0 } else { 0.0 });
                }
            } else {
                let at = if !lifted {
                    Some(DVec3::new(lanes[k], 0.0, start_z - LOAD_AHEAD as f64))
                } else if down {
                    Some(doorstep)
                } else {
                    None
                };
                put(&mut s, &loads[k], at);
                // The params up from the lift's start to the end of setting down.
                let up = t >= lift_at(k) && t < set_down_at(k) + SET_DOWN_LOAD_SECS as f64;
                set(&mut s, e, CARRY_LOAD, if up { 1.0 } else { 0.0 });
                set(&mut s, e, CARRY_KINDS[k], if up { 1.0 } else { 0.0 });
            }
            if !off {
                if now(lift_at(k)) {
                    trigger(&mut s, e, "lift_load");
                }
                if now(set_down_at(k)) {
                    trigger(&mut s, e, "set_down_load");
                }
            }
        }
        s.app.update();
        let mid = s.at(porters[1]);
        if film && f % 2 == 0 {
            // Alongside the three as they lift, cross the yard and set down.
            // Ahead of them on the right as they lift (they face it), drawing back alongside
            // as they come on, then behind and beside them at the doorsteps.
            let u = ((start_z - mid.z) / walk).clamp(0.0, 1.0);
            let u = u * u * (3.0 - 2.0 * u);
            let eye = DVec3::new(5.2, 2.8, mid.z - 2.4 + 4.4 * u);
            let target = DVec3::new(0.0, 0.8, mid.z - 0.3);
            s.shoot(&out.join(format!("haul_{:03}.png", f / 2)), eye, target);
            continue;
        }
        if film {
            continue;
        }
        for (name, at) in &stills {
            if f != (at / STEP).round() as usize {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let k = ["crate", "sack", "barrel"]
                .iter()
                .position(|n| name.ends_with(n))
                .unwrap_or(1);
            let p = s.at(porters[k]);
            let (eye, target) = if name == "yard" {
                (
                    DVec3::new(5.2, 2.4, mid.z + 3.0),
                    DVec3::new(0.0, 0.8, mid.z - 1.2),
                )
            } else {
                // From the open side: the crate's from the left, the barrel's from the right,
                // the sack's from ahead.
                let side = match k {
                    0 => DVec3::new(-1.3, 0.0, -0.9),
                    2 => DVec3::new(1.3, 0.0, -0.9),
                    // Walking, the sack's porter nears the shop: from behind on the right.
                    _ if name.starts_with("carry") => DVec3::new(0.9, 0.0, 1.3),
                    _ => DVec3::new(0.5, 0.0, -1.5),
                };
                if name.starts_with("carry") || name.starts_with("up") {
                    // Up and walking: the sack on the shoulder wants the camera back and up.
                    let (far, high) = if k == 1 { (1.95, 1.25) } else { (1.6, 1.0) };
                    (
                        p + side * far + DVec3::Y * (high + 0.45),
                        p + DVec3::new(0.0, high, -0.1),
                    )
                } else {
                    (
                        p + side * 1.5 + DVec3::Y * 1.3,
                        p + DVec3::new(0.0, 0.7, -0.4),
                    )
                }
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// `lamps`: a street at dusk, the lamplighter going along one side lighting the lamps and
/// another along the other side putting them out (the dawn round, shown in the same street).
fn lamps(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        LAMP_CHANGES, LAMP_POLE, LIGHT_LAMP, POLE_FLAME, TEND_SECS,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("LAMPS_OFF").is_ok();
    let film = std::env::var("LAMPS_FILM").is_ok();
    let only = std::env::var("LAMPS_ONLY").ok();
    let mut s = stage(width, height);
    // Dusk: the sun low and blue-grey, the lamps the warm light.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 900.0;
            l.color = [0.62, 0.7, 1.0];
            *t = Transform::default().looking_at(DVec3::new(0.7, -0.22, -0.68), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3| {
        let (path, h) = &people[i];
        s.person(
            p,
            BodyRequest::human(300 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        )
    };
    let hidden = DVec3::new(0.0, -50.0, 0.0);
    // A street: house fronts either side with their doors, the cobbles between.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([12.0, 0.01, 24.0], DVec3::new(0.0, 0.005, -3.0), 0x5f5a52),
            ([0.6, 4.2, 24.0], DVec3::new(-3.4, 2.1, -3.0), 0x8a7a64),
            ([0.6, 4.2, 24.0], DVec3::new(3.4, 2.1, -3.0), 0x7d6e5c),
            ([0.06, 2.1, 1.0], DVec3::new(-3.08, 1.05, -2.2), 0x3e2c1e),
            ([0.06, 2.1, 1.0], DVec3::new(-3.08, 1.05, -7.4), 0x3e2c1e),
            ([0.06, 2.1, 1.0], DVec3::new(3.08, 1.05, -0.4), 0x3e2c1e),
            ([0.06, 2.1, 1.0], DVec3::new(3.08, 1.05, -5.6), 0x3e2c1e),
        ],
    );
    // The lamps: a post, the lantern on it (its glass lit or dark), its flame and light.
    let stand = 0.65;
    let lantern = 2.75;
    let lamp = |s: &mut Stage, foot: DVec3| -> [Entity; 4] {
        boxes(
            s,
            foot,
            0.0,
            false,
            &[
                ([0.12, 0.3, 0.12], DVec3::new(0.0, 0.15, 0.0), 0x26282a),
                (
                    [0.08, lantern as f32 - 0.17, 0.08],
                    DVec3::new(0.0, (lantern - 0.17) / 2.0, 0.0),
                    0x2c2e30,
                ),
                (
                    [0.26, 0.03, 0.26],
                    DVec3::new(0.0, lantern - 0.17, 0.0),
                    0x26282a,
                ),
                (
                    [0.28, 0.05, 0.28],
                    DVec3::new(0.0, lantern + 0.18, 0.0),
                    0x26282a,
                ),
                (
                    [0.1, 0.08, 0.1],
                    DVec3::new(0.0, lantern + 0.24, 0.0),
                    0x26282a,
                ),
            ],
        );
        let glass = |s: &mut Stage, m: StandardMaterial| {
            let t = Transform::from_translation(hidden);
            s.app
                .world
                .spawn((
                    t,
                    GlobalTransform::from(t),
                    MeshRenderer::new(
                        Shape::Cuboid {
                            size: [0.22, 0.32, 0.22],
                        },
                        m,
                    ),
                ))
                .id()
        };
        let lit = glass(
            s,
            StandardMaterial::hex(0xffd9a0).with_emissive([1.0, 0.7, 0.35], 3.0),
        );
        let dark = glass(s, StandardMaterial::hex(0x2e3236).with_roughness(0.15));
        let t = Transform::from_translation(hidden);
        let flame = s
            .app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(
                    Shape::Sphere {
                        radius: 0.03,
                        segments: 8,
                    },
                    StandardMaterial::hex(0xffc36a).with_emissive([1.0, 0.6, 0.2], 20.0),
                ),
            ))
            .id();
        let light = s
            .app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                PointLight {
                    color: [1.0, 0.68, 0.36],
                    intensity_lm: 1500.0,
                    range: 15.0,
                    radius: 0.05,
                },
            ))
            .id();
        [lit, dark, flame, light]
    };
    // (post's foot, the side it is on: -1 left, +1 right).
    let posts = [
        (DVec3::new(-1.5, 0.0, 0.0), -1.0),
        (DVec3::new(-1.5, 0.0, -4.6), -1.0),
        (DVec3::new(1.5, 0.0, -3.0), 1.0),
        (DVec3::new(1.5, 0.0, -7.6), 1.0),
    ];
    let lamp_parts: Vec<(DVec3, [Entity; 4])> =
        posts.iter().map(|&(f, _)| (f, lamp(&mut s, f))).collect();
    let show = |s: &mut Stage, (foot, parts): &(DVec3, [Entity; 4]), on: bool| {
        let c = *foot + DVec3::Y * lantern;
        let place = [
            (parts[0], on, c),
            (parts[1], !on, c),
            (parts[2], on, c - DVec3::Y * 0.04),
            (parts[3], on, c),
        ];
        for (e, shown, at) in place {
            s.app.world.get_mut::<Transform>(e).unwrap().translation =
                if shown { at } else { hidden };
        }
    };
    // The lamplighters: the one lighting walks down the left side, the one putting them out
    // down the right; each stops at its lamps, turns to the post and reaches up.
    let lighter = spawn(&mut s, 1, DVec3::new(-1.5 + stand, 0.0, 1.6));
    // As the game drew it before: the pole fixed up and forward of the body (a flame on the
    // lighting round's), the arms not on it.
    let npc_pole = |s: &mut Stage, lit: bool| -> Vec<(Entity, DVec3, Quat)> {
        let pole_at = DVec3::new(0.22, 1.55, -0.32);
        let pole_rot = Quat::from_rotation_x(-0.42);
        let mut v = Vec::new();
        let t = Transform::from_translation(hidden);
        v.push((
            s.app
                .world
                .spawn((
                    t,
                    GlobalTransform::from(t),
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: 0.018,
                            height: 2.1,
                            segments: 6,
                        },
                        StandardMaterial::hex(0x5a4128).with_roughness(0.8),
                    ),
                ))
                .id(),
            pole_at,
            pole_rot,
        ));
        if lit {
            v.push((
                s.app
                    .world
                    .spawn((
                        t,
                        GlobalTransform::from(t),
                        MeshRenderer::new(
                            Shape::Sphere {
                                radius: 0.03,
                                segments: 6,
                            },
                            StandardMaterial::hex(0xffc36a).with_emissive([1.0, 0.6, 0.2], 14.0),
                        ),
                    ))
                    .id(),
                pole_at + (pole_rot * Vec3::Y * 1.07).as_dvec3(),
                pole_rot,
            ));
        }
        v
    };
    let snuffer = spawn(&mut s, 3, DVec3::new(1.5 - stand, 0.0, -1.0));
    let npc_poles = if off {
        vec![npc_pole(&mut s, true), npc_pole(&mut s, false)]
    } else {
        vec![Vec::new(), Vec::new()]
    };
    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    // Each lamplighter's round: (who, its side, its lamps, when it starts).
    let speed = 1.15;
    let turn = 0.45;
    let tend = TEND_SECS as f64;
    struct Round {
        who: Entity,
        side: f64,
        lamps: [usize; 2],
        start: f64,
        from_z: f64,
        lighting: bool,
    }
    let rounds = [
        Round {
            who: lighter,
            side: -1.0,
            lamps: [0, 1],
            start: 0.3,
            from_z: 1.6,
            lighting: true,
        },
        Round {
            who: snuffer,
            side: 1.0,
            lamps: [2, 3],
            start: 1.6,
            from_z: -1.0,
            lighting: false,
        },
    ];
    // The round's timeline: walking from `from_z` to each lamp's stand, turning in, tending,
    // turning back. (arrive, start tending) for each lamp.
    let plan = |r: &Round| -> Vec<(f64, f64, f64, f64)> {
        // (walk from, walk to, z from, z to) legs and the tending start of each lamp.
        let mut t = r.start;
        let mut z = r.from_z;
        let mut v = Vec::new();
        for &k in &r.lamps {
            let to = posts[k].0.z;
            let walk = (z - to).abs() / speed;
            let tend_at = t + walk + turn;
            v.push((t, t + walk, z, tend_at));
            t = tend_at + tend + turn;
            z = to;
        }
        v
    };
    let plans: Vec<_> = rounds.iter().map(plan).collect();
    let last = plans
        .iter()
        .map(|p| p.last().unwrap().3 + tend + turn + 0.8)
        .fold(0.0, f64::max);
    let lit_at = |r: usize, j: usize| plans[r][j].3 + LAMP_CHANGES as f64;
    let stills: Vec<(String, f64)> = vec![
        ("raise".to_string(), plans[0][0].3 + 1.2),
        ("light".to_string(), lit_at(0, 0) - 0.15),
        ("lit".to_string(), lit_at(0, 0) + 0.9),
        ("carry".to_string(), plans[0][1].0 + 1.6),
        ("light2".to_string(), lit_at(0, 1) - 0.15),
        ("snuff".to_string(), lit_at(1, 0) - 0.1),
        ("snuff2".to_string(), lit_at(1, 1) - 0.1),
        ("street".to_string(), lit_at(0, 1) + 1.0),
    ];
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        for (r, round) in rounds.iter().enumerate() {
            let e = round.who;
            let p = &plans[r];
            // Where it is: walking a leg or standing at a lamp.
            let mut z = round.from_z;
            let mut yaw = 0.0_f32;
            let mut tending = false;
            for &(a, b, z0, tend_at) in p.iter() {
                let to = z0 - speed * (b - a);
                if t < a {
                    break;
                }
                let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
                z = z0 + (to - z0) * u;
                let into = -(round.side as f32) * std::f32::consts::FRAC_PI_2;
                if t >= b {
                    let tin = ((t - b) / turn).clamp(0.0, 1.0);
                    let tout = ((t - tend_at - tend) / turn).clamp(0.0, 1.0);
                    yaw = lerp_angle(lerp_angle(0.0, into, tin), 0.0, tout);
                }
                tending |= t >= tend_at && t < tend_at + tend;
            }
            let x = posts[round.lamps[0]].0.x - round.side * stand;
            let tf = &mut *s.app.world.get_mut::<Transform>(e).unwrap();
            tf.translation = DVec3::new(x, 0.0, z);
            tf.rotation = Quat::from_rotation_y(yaw);
            let body = Quat::from_rotation_y(yaw);
            for &(part, o, rot) in &npc_poles[r] {
                let tp = &mut *s.app.world.get_mut::<Transform>(part).unwrap();
                tp.translation = DVec3::new(x, 0.0, z) + (body * o.as_vec3()).as_dvec3();
                tp.rotation = body * rot;
            }
            if !off {
                set(&mut s, e, LAMP_POLE, 1.0);
                set(&mut s, e, LIGHT_LAMP, if tending { 1.0 } else { 0.0 });
                set(
                    &mut s,
                    e,
                    POLE_FLAME,
                    if round.lighting { 1.0 } else { 0.0 },
                );
                for &(_, _, _, tend_at) in p.iter() {
                    if now(tend_at) {
                        trigger(
                            &mut s,
                            e,
                            if round.lighting {
                                "light_lamp"
                            } else {
                                "snuff_lamp"
                            },
                        );
                    }
                }
            }
            // The lamps change when the pole is in them.
            for (j, &k) in round.lamps.iter().enumerate() {
                let changed = t >= lit_at(r, j);
                let on = if round.lighting { changed } else { !changed };
                show(&mut s, &lamp_parts[k], on);
            }
        }
        s.app.update();
        if film && f % 2 == 0 {
            // Behind the lighter from the street's middle, the posts on its far side.
            let l = s.at(lighter);
            let eye = DVec3::new(0.4, 2.5, l.z + 3.2);
            let target = DVec3::new(-1.0, 1.8, l.z - 0.8);
            s.shoot(&out.join(format!("lamps_{:03}.png", f / 2)), eye, target);
            continue;
        }
        if film {
            continue;
        }
        for (name, at) in &stills {
            if f != (at / STEP).round() as usize {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let who = if name.starts_with("snuff") {
                snuffer
            } else {
                lighter
            };
            let p = s.at(who);
            let side = if who == snuffer { 1.0 } else { -1.0 };
            let (eye, target) = if name == "street" {
                (
                    DVec3::new(0.4, 2.0, p.z + 5.5),
                    DVec3::new(0.0, 1.4, p.z - 3.0),
                )
            } else if name == "carry" {
                (
                    p + DVec3::new(-1.0, 1.4, -3.0),
                    p + DVec3::new(0.0, 1.2, 0.0),
                )
            } else if who == lighter {
                // From behind it on the post's side: the lamplighter turned to the post, the
                // pole and the lantern over them (the other lamplighter is across the street).
                (
                    p + DVec3::new(-1.3, 1.8, 3.4),
                    p + DVec3::new(-0.4, 2.1, -0.2),
                )
            } else {
                // From the street's middle ahead of it.
                (
                    p + DVec3::new(-side * 1.9, 0.9, -2.0),
                    p + DVec3::new(side * 0.35, 1.85, 0.0),
                )
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// `busker`: street players in a market square. The juggler lays its hat down, juggles before
/// its ring (gasps, laughs), bows to the clapping, two givers toss coins in, and it picks the
/// hat up; beside it the puppeteer works its glove puppets in the booth all the while.
fn busker(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::BoneAttachment;
    use engine_anim::build::humanoid::{CLAP, COIN_LET_GO, HAT_UP, JUGGLE, PUPPETS};
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("BUSK_OFF").is_ok();
    let film = std::env::var("BUSK_FILM").is_ok();
    let only = std::env::var("BUSK_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let pi = std::f32::consts::PI;
    // Facing a point from `from` (forward is -Z).
    let facing = |from: DVec3, to: DVec3| -> f32 {
        let d = to - from;
        (-d.x as f32).atan2(-d.z as f32)
    };
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(500 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let hidden = DVec3::new(0.0, -50.0, 0.0);
    let mesh = |s: &mut Stage, shape: Shape, m: StandardMaterial| -> Entity {
        let t = Transform::from_translation(hidden);
        s.app
            .world
            .spawn((t, GlobalTransform::from(t), MeshRenderer::new(shape, m)))
            .id()
    };
    // The square: cobbles, house fronts at the back and the left, two stalls.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([16.0, 0.01, 16.0], DVec3::new(0.0, 0.005, -1.0), 0x6a645a),
            ([16.0, 5.0, 0.6], DVec3::new(0.0, 2.5, -8.0), 0x9a8a70),
            ([0.6, 5.0, 16.0], DVec3::new(-6.5, 2.5, -1.0), 0x86765e),
            ([0.06, 2.2, 1.1], DVec3::new(-6.18, 1.1, -3.5), 0x3e2c1e),
            ([1.1, 2.2, 0.06], DVec3::new(-2.5, 1.1, -7.68), 0x3e2c1e),
            ([1.1, 2.2, 0.06], DVec3::new(3.6, 1.1, -7.68), 0x3e2c1e),
            // A stall: its counter, its posts and its awning.
            ([2.0, 0.9, 0.8], DVec3::new(-4.2, 0.45, -6.4), 0x7a5a3a),
            ([2.2, 0.05, 1.2], DVec3::new(-4.2, 2.2, -6.3), 0xc8a060),
            ([0.06, 2.2, 0.06], DVec3::new(-5.2, 1.1, -5.8), 0x5a4128),
            ([0.06, 2.2, 0.06], DVec3::new(-3.2, 1.1, -5.8), 0x5a4128),
            ([2.0, 0.9, 0.8], DVec3::new(5.2, 0.45, -6.2), 0x7a5a3a),
            ([2.2, 0.05, 1.2], DVec3::new(5.2, 2.2, -6.1), 0x5f8a6a),
            ([0.06, 2.2, 0.06], DVec3::new(4.2, 1.1, -5.6), 0x5a4128),
            ([0.06, 2.2, 0.06], DVec3::new(6.2, 1.1, -5.6), 0x5a4128),
            // Barrels and crates by the stalls.
            ([0.5, 0.7, 0.5], DVec3::new(-2.6, 0.35, -6.8), 0x6e5030),
            ([0.6, 0.45, 0.6], DVec3::new(3.6, 0.225, -6.6), 0x8a6a45),
        ],
    );
    // The juggler's pitch, and the puppeteer in its booth, both facing the crowd (+Z).
    let jug = DVec3::new(-1.6, 0.0, -2.2);
    let booth = DVec3::new(2.3, 0.0, -3.2);
    let front = 0.5;
    let board = 1.75;
    let mut parts = vec![
        // The sides, back from the front, and the posts up to the header.
        (
            [0.04, board as f32, 0.9],
            DVec3::new(-0.8, board / 2.0, front - 0.45),
            0xa83a32,
        ),
        (
            [0.04, board as f32, 0.9],
            DVec3::new(0.8, board / 2.0, front - 0.45),
            0xa83a32,
        ),
        (
            [0.05, 0.85, 0.05],
            DVec3::new(-0.78, board + 0.42, front + 0.02),
            0x5a4128,
        ),
        (
            [0.05, 0.85, 0.05],
            DVec3::new(0.78, board + 0.42, front + 0.02),
            0x5a4128,
        ),
        (
            [1.66, 0.3, 0.05],
            DVec3::new(0.0, board + 0.7, front + 0.02),
            0xa83a32,
        ),
        (
            [1.66, 0.06, 0.06],
            DVec3::new(0.0, board + 0.53, front + 0.03),
            0xd8b030,
        ),
        // The playboard's ledge.
        (
            [1.64, 0.03, 0.12],
            DVec3::new(0.0, board + 0.015, front - 0.02),
            0x5a4128,
        ),
    ];
    // The front, in stripes.
    for k in 0..5 {
        let colour = if k % 2 == 0 { 0xa83a32 } else { 0xe8dcc0 };
        parts.push((
            [0.32, board as f32, 0.04],
            DVec3::new(-0.64 + 0.32 * k as f64, board / 2.0, front + 0.02),
            colour,
        ));
    }
    boxes(&mut s, booth, 0.0, false, &parts);

    // The people. The juggler and the puppeteer (the shorter, its head under the playboard).
    let juggler = spawn(&mut s, 1, jug, pi);
    let player = spawn(&mut s, 0, booth, pi);
    // The juggler's ring, the children in front; (who, angle round from straight ahead, how
    // far out).
    let ring: Vec<(usize, f64, f64)> = vec![
        (2, -1.0, 2.5),
        (3, -0.62, 2.8),
        (10, -0.25, 3.2),
        (7, 0.62, 2.8),
        (9, 1.0, 2.5),
        (4, -0.45, 1.7),
        (5, 0.7, 2.0),
    ];
    let place = |a: f64, r: f64| jug + DVec3::new(a.sin() * r, 0.0, a.cos() * r);
    let mut crowd = Vec::new();
    for &(i, a, r) in &ring {
        let p = place(a, r);
        crowd.push((i, spawn(&mut s, i, p, facing(p, jug))));
    }
    // Watching the puppets.
    let puppet_crowd = [
        (6, booth + DVec3::new(-0.9, 0.0, 2.6)),
        (8, booth + DVec3::new(0.9, 0.0, 2.8)),
        (11, booth + DVec3::new(0.35, 0.0, 1.9)),
    ];
    for &(i, p) in &puppet_crowd {
        crowd.push((i, spawn(&mut s, i, p, facing(p, booth + DVec3::Y * 1.9))));
    }
    let who = |i: usize| crowd.iter().find(|c| c.0 == i).unwrap().1;

    // The hat: upturned on the ground before the juggler, or held by its brim.
    let hat_parts = |s: &mut Stage| -> Vec<(Entity, Vec3)> {
        let felt = || StandardMaterial::hex(0x3a3028).with_roughness(0.95);
        let cyl = |radius: f32, height: f32| Shape::Cylinder {
            radius,
            height,
            segments: 18,
        };
        vec![
            (mesh(s, cyl(0.11, 0.1), felt()), Vec3::Y * -0.05),
            (mesh(s, cyl(0.18, 0.012), felt()), Vec3::ZERO),
            (
                mesh(
                    s,
                    cyl(0.096, 0.006),
                    StandardMaterial::hex(0x1c1510).with_roughness(1.0),
                ),
                Vec3::Y * 0.004,
            ),
        ]
    };
    let hat_spot = jug + DVec3::new(-0.07, 0.1, 0.66);
    let ground_hat = hat_parts(&mut s);
    let hand_hat = hat_parts(&mut s);
    if !off {
        // The brim in the right fist, the crown under it (the hand's +X up while the palm is
        // down), the hat out along the fingers.
        let brim = Vec3::new(0.0, -0.085 - 0.18, 0.0);
        for &(e, o) in &hand_hat {
            let up = Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2);
            s.app.world.entity_mut(e).insert(
                BoneAttachment::new(juggler, "hand_r")
                    .with_offset(brim + up * o, up)
                    .in_fist(),
            );
        }
    }
    // The coins: from the giver's hand into the hat.
    let coin = |s: &mut Stage| {
        mesh(
            s,
            Shape::Cylinder {
                radius: 0.012,
                height: 0.003,
                segments: 10,
            },
            StandardMaterial::hex(0xd8b450)
                .with_metallic(1.0)
                .with_roughness(0.3),
        )
    };
    let coins = [coin(&mut s), coin(&mut s)];
    // And each in its giver's fist till it is let go.
    let held_coins = [coin(&mut s), coin(&mut s)];
    for (k, &e) in held_coins.iter().enumerate() {
        let giver = who([4, 5][k]);
        s.app.world.entity_mut(e).insert(
            BoneAttachment::new(giver, "hand_r")
                .with_offset(Vec3::new(0.0, -0.1, 0.0), Quat::from_rotation_x(pi / 2.0))
                .in_fist(),
        );
    }
    let mut let_go: [Option<DVec3>; 2] = [None; 2];

    // As the game drew them before: the balls on their path before the juggler's body, the
    // puppets on the playboard (the hands down).
    let mut npc_props: Vec<(bool, u8, Entity)> = Vec::new();
    if off {
        for k in 0..3u8 {
            let colour = [0xc8402e, 0xe0b830, 0x3a7ac0][k as usize];
            npc_props.push((
                false,
                k,
                mesh(
                    &mut s,
                    Shape::Sphere {
                        radius: 0.04,
                        segments: 10,
                    },
                    StandardMaterial::hex(colour).with_roughness(0.55),
                ),
            ));
        }
        for k in 0..2u8 {
            let (robe, cap) = if k == 0 {
                (0xb0302a, 0xd8b030)
            } else {
                (0x2f5f9a, 0xece4d4)
            };
            let body = mesh(
                &mut s,
                Shape::Cone {
                    radius: 0.11,
                    height: 0.3,
                    segments: 10,
                },
                StandardMaterial::hex(robe).with_roughness(0.8),
            );
            npc_props.push((true, k, body));
            let head = mesh(
                &mut s,
                Shape::Sphere {
                    radius: 0.085,
                    segments: 10,
                },
                StandardMaterial::hex(0xe2b48a).with_roughness(0.6),
            );
            npc_props.push((true, 10 + k, head));
            let hat = mesh(
                &mut s,
                Shape::Cone {
                    radius: 0.07,
                    height: 0.17,
                    segments: 10,
                },
                StandardMaterial::hex(cap).with_roughness(0.7),
            );
            npc_props.push((true, 20 + k, hat));
        }
    }
    let npc_ball = |k: u8, t: f64| -> DVec3 {
        let u = (t / 0.23 + 2.0 * k as f64).rem_euclid(6.0);
        let (half, v) = if u < 3.0 { (1.0, u) } else { (-1.0, u - 3.0) };
        let (x, y) = if v < 2.0 {
            let s = v / 2.0;
            let (x0, x1) = (half * 0.1, -half * 0.24);
            (x0 + (x1 - x0) * s, 1.08 + 0.62 * 4.0 * s * (1.0 - s))
        } else {
            let s = v - 2.0;
            let (x0, x1) = (-half * 0.24, -half * 0.1);
            (
                x0 + (x1 - x0) * s,
                1.08 - 0.07 * (s * std::f64::consts::PI).sin(),
            )
        };
        DVec3::new(x, y, -0.32)
    };
    let npc_puppet = |k: u8, t: f64| -> (DVec3, f32) {
        let kf = k as f64;
        let sign = if k == 0 { -1.0 } else { 1.0 };
        let mut x = sign * 0.27 + 0.17 * (0.7 * t + kf * 2.1).sin();
        let mut y = 1.86 + 0.045 * (3.3 * t + kf).sin().abs();
        if k == 0 {
            let u = t.rem_euclid(5.0);
            if u < 0.7 {
                x += 0.18 * (u / 0.7 * std::f64::consts::PI).sin();
            }
        } else {
            let u = t.rem_euclid(9.0);
            if (6.0..7.6).contains(&u) {
                let s = ((u - 6.0) / 1.6 * std::f64::consts::PI).sin();
                y -= 0.5 * s.min(0.8) / 0.8;
            }
        }
        (
            DVec3::new(x, y, front - 0.08),
            0.12 * (1.9 * t + kf).sin() as f32,
        )
    };

    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let lay = 0.3;
    let juggle = (2.4, 12.4);
    let bow = 12.8;
    let clap = (12.7, 15.6);
    // (who, set off, toss at, back by): a giver walks up, tosses, walks back.
    let givers = [(4usize, 15.3, 16.6, 19.6), (5usize, 17.0, 18.4, 20.6)];
    let lift = 20.9;
    let last = lift + 2.8;
    let reacts = [
        (3usize, "gasp", 6.0),
        (10, "gasp", 6.05),
        (2, "laugh", 8.0),
        (7, "laugh", 8.1),
        (11, "laugh", 4.2),
        (6, "laugh", 4.3),
    ];
    let toss_spot = |k: usize| hat_spot + DVec3::new((k as f64 - 0.5) * 0.36, -0.1, 0.44);
    let home = |i: usize| {
        place(
            ring.iter().find(|r| r.0 == i).unwrap().1,
            ring.iter().find(|r| r.0 == i).unwrap().2,
        )
    };
    let stills: Vec<(&str, f64)> = vec![
        ("lay", lay + 0.95),
        ("puppets", 4.5),
        ("juggle", 5.2),
        ("gasp", 6.4),
        ("juggle_close", 7.13),
        ("laugh", 8.45),
        ("puppeteer", 9.3),
        ("square", 10.0),
        ("bow", bow + 1.15),
        ("coin", givers[0].2 + COIN_LET_GO as f64 + 0.04),
        ("lift", lift + HAT_UP as f64 + 0.05),
        ("collect", lift + 1.9),
    ];
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        // The juggler and the puppeteer.
        if !off {
            let juggling = t >= juggle.0 && t < juggle.1;
            set(&mut s, juggler, JUGGLE, if juggling { 1.0 } else { 0.0 });
            set(&mut s, player, PUPPETS, 1.0);
            if now(lay) {
                trigger(&mut s, juggler, "lay_hat");
            }
            if now(bow) {
                trigger(&mut s, juggler, "bow");
            }
            if now(lift) {
                trigger(&mut s, juggler, "lift_hat");
            }
            for &(i, name, at) in &reacts {
                if now(at) {
                    trigger(&mut s, who(i), name);
                }
            }
            for &(i, ..) in &ring {
                let clapping = t >= clap.0 && t < clap.1;
                set(&mut s, who(i), CLAP, if clapping { 1.0 } else { 0.0 });
            }
        }
        // The givers walk up to the hat, toss a coin in and walk back.
        for (k, &(i, go, toss, back)) in givers.iter().enumerate() {
            let e = who(i);
            let from = home(i);
            let to = toss_spot(k);
            let walk = from.distance(to) / 1.1;
            let (p, yaw) = if t < go {
                (from, facing(from, jug))
            } else if t < go + walk {
                let u = (t - go) / walk;
                (from.lerp(to, u), facing(from, to))
            } else if t < toss + 1.4 {
                (to, facing(to, hat_spot))
            } else if t < back {
                let u = ((t - toss - 1.4) / walk).min(1.0);
                (
                    to.lerp(from, u),
                    if u < 1.0 {
                        facing(to, from)
                    } else {
                        facing(from, jug)
                    },
                )
            } else {
                (from, facing(from, jug))
            };
            let tf = &mut *s.app.world.get_mut::<Transform>(e).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
            if !off && now(toss) {
                trigger(&mut s, e, "toss_coin");
            }
            // The coin: out of the hand at the let-go, into the hat a moment later, in it after.
            let out_at = toss + COIN_LET_GO as f64;
            let rot = Quat::from_rotation_y(yaw);
            let held = !off && t >= toss + 0.2 && t < out_at;
            {
                let r = &mut s.app.world.get_mut::<MeshRenderer>(held_coins[k]).unwrap();
                if r.visible != held {
                    r.visible = held;
                }
            }
            if held {
                let_go[k] = Some(
                    s.app
                        .world
                        .get::<GlobalTransform>(held_coins[k])
                        .unwrap()
                        .translation(),
                );
            }
            let hand =
                let_go[k].unwrap_or_else(|| to + (rot * Vec3::new(0.08, 0.84, -0.52)).as_dvec3());
            let rest = hat_spot + DVec3::new(0.03 * k as f64 - 0.015, -0.03, 0.02);
            let c = if t < out_at {
                hidden
            } else if t < out_at + 0.2 {
                let u = (t - out_at) / 0.2;
                hand.lerp(rest, u) + DVec3::Y * (0.12 * 4.0 * u * (1.0 - u))
            } else if t < lift + HAT_UP as f64 {
                rest
            } else {
                hidden
            };
            s.app
                .world
                .get_mut::<Transform>(coins[k])
                .unwrap()
                .translation = c;
        }
        // The hat on the ground from when it is laid till it is picked up (all the while, as
        // the game drew it), in the hand either side.
        let down = off || (t >= lay + 1.0 && t < lift + HAT_UP as f64);
        for &(e, o) in &ground_hat {
            s.app.world.get_mut::<Transform>(e).unwrap().translation = if down {
                hat_spot + o.as_dvec3()
            } else {
                hidden
            };
        }
        let in_hand = !off
            && ((t >= lay + 0.3 && t < lay + 1.0) || (t >= lift + HAT_UP as f64 && t < lift + 2.1));
        for &(e, _) in &hand_hat {
            let r = &mut s.app.world.get_mut::<MeshRenderer>(e).unwrap();
            if r.visible != in_hand {
                r.visible = in_hand;
            }
        }
        // The game's own balls and puppets.
        let jr = Quat::from_rotation_y(pi);
        for &(puppet, k, e) in &npc_props {
            let tf = &mut *s.app.world.get_mut::<Transform>(e).unwrap();
            if !puppet {
                let on = t >= juggle.0 && t < juggle.1;
                tf.translation = if on {
                    jug + (jr * npc_ball(k, t).as_vec3()).as_dvec3()
                } else {
                    hidden
                };
                continue;
            }
            let (at, lean) = npc_puppet(k % 10, t);
            let at = booth + (jr * Vec3::new(at.x as f32, at.y as f32, -(at.z as f32))).as_dvec3();
            let r = Quat::from_rotation_z(lean);
            let (o, rot) = match k / 10 {
                0 => (Vec3::ZERO, r),
                1 => (r * Vec3::Y * 0.21, Quat::IDENTITY),
                _ => (r * Vec3::Y * 0.33, r),
            };
            tf.translation = at + o.as_dvec3();
            tf.rotation = rot;
        }
        s.app.update();
        if film && f % 2 == 0 {
            // Cut by the set: the hat laid, the juggling (closing in), the booth, the bow,
            // the givers, the hat picked up.
            let ring = |a: f64, r: f64, y: f64| jug + DVec3::new(a.sin() * r, y, a.cos() * r);
            let ease = |a: f64, b: f64| ((t - a) / (b - a)).clamp(0.0, 1.0);
            let (eye, target) = if t < juggle.0 {
                (ring(0.12, 3.3, 1.6), jug + DVec3::new(0.0, 0.85, 0.3))
            } else if t < 8.0 {
                let u = ease(juggle.0, 8.0);
                (
                    ring(0.05 + 0.1 * u, 3.4 - 1.2 * u, 1.5),
                    jug + DVec3::new(0.0, 1.3, 0.0),
                )
            } else if t < juggle.1 {
                let u = ease(8.0, juggle.1);
                (
                    booth + DVec3::new(-0.6 + 0.5 * u, 1.75, 2.8 - 0.4 * u),
                    booth + DVec3::new(0.0, 1.9, 0.4),
                )
            } else if t < givers[0].1 {
                (ring(0.05, 3.6, 1.6), jug + DVec3::new(0.0, 1.0, 0.3))
            } else if t < lift {
                let p = toss_spot(0);
                let u = ease(givers[0].1, lift);
                (
                    p + DVec3::new(0.6 - 0.3 * u, 2.4, 2.2),
                    p + DVec3::new(0.0, 0.6, -0.4),
                )
            } else {
                (ring(0.1, 3.1, 1.6), jug + DVec3::new(0.0, 0.95, 0.3))
            };
            s.shoot(&out.join(format!("busk_{:03}.png", f / 2)), eye, target);
            continue;
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let j = jug;
            // Round the ring from straight ahead of the juggler, `a` radians, `r` out.
            let round = |a: f64, r: f64, y: f64| j + DVec3::new(a.sin() * r, y, a.cos() * r);
            // Looking at a face in the ring from in front of it, toward the juggler.
            let at_face = |p: DVec3| {
                let to = (jug - p).normalize();
                (p + to * 1.7 + DVec3::Y * 1.5, p + DVec3::Y * 1.38)
            };
            let (eye, target) = match name {
                "lay" | "lift" => (round(0.12, 2.4, 1.15), j + DVec3::new(0.0, 0.5, 0.35)),
                "collect" => (round(0.1, 2.3, 1.65), j + DVec3::new(0.0, 1.25, 0.2)),
                "juggle" => (round(0.05, 2.8, 1.45), j + DVec3::new(0.0, 1.3, 0.0)),
                "juggle_close" => (round(0.12, 1.9, 1.5), j + DVec3::new(0.0, 1.35, 0.1)),
                "bow" => (round(0.05, 3.1, 1.3), j + DVec3::new(0.0, 1.0, 0.0)),
                "gasp" => at_face(s.at(who(3))),
                "laugh" => at_face(s.at(who(2))),
                "puppets" => (
                    booth + DVec3::new(-0.25, 1.75, 2.4),
                    booth + DVec3::new(0.0, 1.95, 0.4),
                ),
                "puppeteer" => (
                    booth + DVec3::new(1.6, 2.4, -2.2),
                    booth + DVec3::new(0.0, 1.7, 0.2),
                ),
                "square" => (DVec3::new(3.5, 4.0, 6.5), DVec3::new(0.0, 1.2, -2.4)),
                _ => (
                    toss_spot(0) + DVec3::new(-1.6, 1.2, 0.2),
                    toss_spot(0) + DVec3::new(0.0, 0.55, -0.25),
                ),
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

fn cutpurse(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BELT_PURSE, CAUGHT_HANDS_UP, JUGGLE, PICK_SIDE, PURSE_AT, PURSE_CUT, PURSE_TUCKED,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("NIP_OFF").is_ok();
    let film = std::env::var("NIP_FILM").is_ok();
    let only = std::env::var("NIP_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let pi = std::f32::consts::PI;
    let facing = |from: DVec3, to: DVec3| -> f32 {
        let d = to - from;
        (-d.x as f32).atan2(-d.z as f32)
    };
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(600 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let hidden = DVec3::new(0.0, -50.0, 0.0);
    let mesh = |s: &mut Stage, shape: Shape, m: StandardMaterial| -> Entity {
        let t = Transform::from_translation(hidden);
        s.app
            .world
            .spawn((t, GlobalTransform::from(t), MeshRenderer::new(shape, m)))
            .id()
    };
    // The square, as the street players had it.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([18.0, 0.01, 18.0], DVec3::new(0.0, 0.005, -1.0), 0x6a645a),
            ([18.0, 5.0, 0.6], DVec3::new(0.0, 2.5, -8.0), 0x9a8a70),
            ([0.6, 5.0, 18.0], DVec3::new(-6.5, 2.5, -1.0), 0x86765e),
            ([0.06, 2.2, 1.1], DVec3::new(-6.18, 1.1, -3.5), 0x3e2c1e),
            ([1.1, 2.2, 0.06], DVec3::new(-2.5, 1.1, -7.68), 0x3e2c1e),
            ([1.1, 2.2, 0.06], DVec3::new(3.6, 1.1, -7.68), 0x3e2c1e),
            ([2.0, 0.9, 0.8], DVec3::new(-4.2, 0.45, -6.4), 0x7a5a3a),
            ([2.2, 0.05, 1.2], DVec3::new(-4.2, 2.2, -6.3), 0xc8a060),
            ([0.06, 2.2, 0.06], DVec3::new(-5.2, 1.1, -5.8), 0x5a4128),
            ([0.06, 2.2, 0.06], DVec3::new(-3.2, 1.1, -5.8), 0x5a4128),
            ([2.0, 0.9, 0.8], DVec3::new(5.2, 0.45, -6.2), 0x7a5a3a),
            ([2.2, 0.05, 1.2], DVec3::new(5.2, 2.2, -6.1), 0x5f8a6a),
            ([0.06, 2.2, 0.06], DVec3::new(4.2, 1.1, -5.6), 0x5a4128),
            ([0.06, 2.2, 0.06], DVec3::new(6.2, 1.1, -5.6), 0x5a4128),
            ([0.5, 0.7, 0.5], DVec3::new(-2.6, 0.35, -6.8), 0x6e5030),
            ([0.6, 0.45, 0.6], DVec3::new(3.6, 0.225, -6.6), 0x8a6a45),
        ],
    );
    // The juggler, the ring watching it; the mark on the ring's right, nobody close by on its
    // right or behind.
    let jug = DVec3::new(-1.0, 0.0, -3.0);
    let juggler = spawn(&mut s, 1, jug, pi);
    let place = |a: f64, r: f64| jug + DVec3::new(a.sin() * r, 0.0, a.cos() * r);
    let ring: Vec<(usize, f64, f64)> = vec![
        (2, -0.95, 2.4),
        (9, -0.5, 2.7),
        (4, -0.15, 2.0),
        (10, 0.2, 2.9),
        (0, 0.55, 2.6),
    ];
    for &(i, a, r) in &ring {
        let p = place(a, r);
        spawn(&mut s, i, p, facing(p, jug));
    }
    let mark_at = place(1.0, 2.6);
    let mark_yaw = facing(mark_at, jug);
    let mark_rot = Quat::from_rotation_y(mark_yaw);
    let mark = spawn(&mut s, 3, mark_at, mark_yaw);
    let in_mark = |v: Vec3| mark_at + (mark_rot * v).as_dvec3();
    // The purse on the mark's belt behind the right hip, clear of the arm; the cutpurse stands
    // where it is [`PURSE_AT`] ahead of it (its own height's), facing the same way.
    let nip_h = people[7].1 / 1.8;
    let purse_at = in_mark(Vec3::new(0.13, PURSE_AT.y * nip_h, 0.13));
    let spot = purse_at - (mark_rot * Vec3::new(PURSE_AT.x, 0.0, PURSE_AT.z) * nip_h).as_dvec3();
    let spot = DVec3::new(spot.x, 0.0, spot.z);
    let from = in_mark(Vec3::new(2.6, 0.0, 3.6));
    let nip = spawn(&mut s, 7, from, facing(from, spot));
    // Off toward the left houses, where the watchman steps out in its way.
    let away = DVec3::new(-1.6, 0.0, 1.9);
    let watch_from = DVec3::new(-4.4, 0.0, 3.9);
    let watch = spawn(&mut s, 5, watch_from, facing(watch_from, away));
    let leather = || StandardMaterial::hex(0x6b4a2e).with_roughness(0.85);
    let purse_parts = |s: &mut Stage| -> Vec<(Entity, Vec3)> {
        vec![
            (
                mesh(
                    s,
                    Shape::RoundedCuboid {
                        size: [0.055, 0.08, 0.07],
                        radius: 0.025,
                        segments: 0,
                    },
                    leather(),
                ),
                Vec3::ZERO,
            ),
            (
                mesh(
                    s,
                    Shape::Cylinder {
                        radius: 0.012,
                        height: 0.05,
                        segments: 10,
                    },
                    leather(),
                ),
                Vec3::Y * 0.06,
            ),
        ]
    };
    let on_mark = purse_parts(&mut s);
    let on_nip = purse_parts(&mut s);

    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let walk_in = (0.4, 0.4 + from.distance(spot) / 1.0);
    let cut = walk_in.1 + 0.9;
    let cut_at = cut + PURSE_CUT as f64;
    let tucked = cut + PURSE_TUCKED as f64;
    let leave = cut + 1.7;
    let leave_secs = spot.distance(away) / 1.2;
    let watch_to = away + (watch_from - away).normalize() * 0.95;
    let watch_secs = watch_from.distance(watch_to) / 1.6;
    let caught = leave + leave_secs;
    let watch_go = caught - watch_secs - 0.3;
    let pat = cut + 3.2;
    let last = caught + 3.4;
    let stills: Vec<(&str, f64)> = vec![
        ("approach", walk_in.1 - 0.4),
        ("reach", cut + 0.55),
        ("cut", cut_at + 0.1),
        ("square", tucked + 0.2),
        ("tucked", leave + 1.1),
        ("pat", pat + 0.75),
        ("caught", caught + 1.2),
    ];
    let frames = (last / STEP).round() as usize;
    let mut nip_p = from;
    let mut nip_yaw = facing(from, spot);
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        set(&mut s, juggler, JUGGLE, if off { 0.0 } else { 1.0 });
        // The cutpurse: in behind the mark, the lift, away toward the houses till stopped.
        if t < walk_in.0 {
        } else if t < walk_in.1 {
            let u = (t - walk_in.0) / (walk_in.1 - walk_in.0);
            nip_p = from.lerp(spot, u);
            nip_yaw = facing(from, spot);
        } else if t < leave {
            nip_p = spot;
            let u = ((t - walk_in.1) / 0.5).min(1.0);
            nip_yaw = lerp_angle(facing(from, spot), mark_yaw, u);
        } else if t < caught {
            let u = ((t - leave) / leave_secs).min(1.0);
            nip_p = spot.lerp(away, u);
            nip_yaw = lerp_angle(mark_yaw, facing(spot, away), ((t - leave) / 0.4).min(1.0));
        } else {
            let u = ((t - caught) / 0.4).min(1.0);
            nip_yaw = lerp_angle(facing(spot, away), facing(nip_p, watch_to), u);
        }
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(nip).unwrap();
            tf.translation = nip_p;
            tf.rotation = Quat::from_rotation_y(nip_yaw);
        }
        // The watchman steps out in its way.
        {
            let u = ((t - watch_go) / watch_secs).clamp(0.0, 1.0);
            let p = watch_from.lerp(watch_to, u);
            let yaw = if u < 1.0 {
                facing(watch_from, watch_to)
            } else {
                facing(p, nip_p)
            };
            let tf = &mut *s.app.world.get_mut::<Transform>(watch).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
        }
        if !off {
            set(&mut s, nip, PICK_SIDE, 1.0);
            if now(cut) {
                trigger(&mut s, nip, "cut_purse");
            }
            if now(pat) {
                trigger(&mut s, mark, "pat_purse");
            }
            set(
                &mut s,
                nip,
                CAUGHT_HANDS_UP,
                if t >= caught + 0.15 { 1.0 } else { 0.0 },
            );
            if now(caught + 0.15) {
                trigger(&mut s, nip, "give_up");
            }
            if now(caught + 0.4) {
                trigger(&mut s, mark, "gasp");
            }
        }
        // The purse on the mark's belt till the strings are cut; at the cutpurse's own belt
        // once tucked away (the game's: gone at the cut).
        let on_belt = t < cut_at;
        let r = Quat::from_rotation_y(nip_yaw);
        let nip_h = nip_h as f64;
        let belt = nip_p + (r * BELT_PURSE).as_dvec3() * nip_h;
        for &(e, o) in &on_mark {
            let tf = &mut *s.app.world.get_mut::<Transform>(e).unwrap();
            tf.translation = if on_belt {
                purse_at + o.as_dvec3()
            } else {
                hidden
            };
            tf.rotation = mark_rot;
        }
        for &(e, o) in &on_nip {
            let tf = &mut *s.app.world.get_mut::<Transform>(e).unwrap();
            tf.translation = if !off && t >= tucked {
                belt + o.as_dvec3()
            } else {
                hidden
            };
            tf.rotation = r;
        }
        s.app.update();
        // Over the cutpurse's right shoulder, from outside the ring.
        let side = |k: f64| {
            let r = mark_rot.as_dquat();
            (
                spot + r * DVec3::new(2.5 * k, 1.55, -0.45),
                purse_at + DVec3::new(0.0, 0.3, 0.0),
            )
        };
        let wide = (in_mark(Vec3::new(3.4, 2.4, 1.8)), mark_at + DVec3::Y * 1.0);
        let at_caught = {
            let mid = nip_p.lerp(s.at(watch), 0.5);
            // From the side that looks in toward the houses.
            let mut across = (s.at(watch) - nip_p).normalize().cross(DVec3::Y);
            if across.z < 0.0 {
                across = -across;
            }
            (mid + across * 3.0 + DVec3::Y * 1.5, mid + DVec3::Y * 1.2)
        };
        let at_pat = {
            let to = (jug - mark_at).normalize();
            (
                mark_at + to * 2.4 + DVec3::Y * 1.5 + (mark_rot * Vec3::X).as_dvec3() * 0.5,
                mark_at + DVec3::Y * 1.0,
            )
        };
        if film && f % 2 == 0 {
            let (eye, target) = if t < walk_in.1 - 0.5 {
                wide
            } else if t < leave + 0.3 {
                side(1.0)
            } else if t < pat - 0.2 {
                wide
            } else if t < caught - 0.6 {
                at_pat
            } else {
                at_caught
            };
            s.shoot(&out.join(format!("nip_{:03}.png", f / 2)), eye, target);
            continue;
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "approach" | "square" => wide,
                "reach" | "cut" => side(1.0),
                "tucked" => {
                    let ahead = (away - spot).normalize();
                    (
                        nip_p + ahead * 2.6 + DVec3::Y * 1.45 - ahead.cross(DVec3::Y) * 0.9,
                        nip_p + DVec3::Y * 1.05,
                    )
                }
                "pat" => at_pat,
                _ => at_caught,
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

fn inn_dog(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::dog::{CATCH_MOUTH, CATCH_SNAP};
    use engine_anim::build::humanoid::{SCRAP_FROM, SCRAP_LET_GO};
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("DOG_OFF").is_ok();
    let film = std::env::var("DOG_FILM").is_ok();
    let only = std::env::var("DOG_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let pi = std::f32::consts::PI;
    let facing = |from: DVec3, to: DVec3| -> f32 {
        let d = to - from;
        (-d.x as f32).atan2(-d.z as f32)
    };
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(700 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let hidden = DVec3::new(0.0, -50.0, 0.0);
    // The inn's yard: the front with its door and windows, a bench, barrels, the yard wall.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([18.0, 0.01, 16.0], DVec3::new(0.0, 0.005, 0.0), 0x6e6656),
            ([18.0, 4.6, 0.6], DVec3::new(0.0, 2.3, -5.2), 0x8c7a62),
            ([1.2, 2.3, 0.06], DVec3::new(-1.2, 1.15, -4.88), 0x3a2a1c),
            ([1.0, 0.9, 0.06], DVec3::new(1.6, 1.6, -4.88), 0x2c2a26),
            ([1.0, 0.9, 0.06], DVec3::new(-3.8, 1.6, -4.88), 0x2c2a26),
            ([0.6, 4.6, 16.0], DVec3::new(-6.4, 2.3, 0.0), 0x7e705c),
            // The bench by the door, and the barrels.
            ([1.8, 0.08, 0.4], DVec3::new(-3.6, 0.46, -4.5), 0x6a4a2c),
            ([0.08, 0.44, 0.36], DVec3::new(-4.4, 0.22, -4.5), 0x5a3e24),
            ([0.08, 0.44, 0.36], DVec3::new(-2.8, 0.22, -4.5), 0x5a3e24),
            ([0.55, 0.8, 0.55], DVec3::new(3.2, 0.4, -4.4), 0x6e5030),
            ([0.55, 0.8, 0.55], DVec3::new(3.9, 0.4, -4.3), 0x6e5030),
            // A hanging sign.
            ([0.9, 0.55, 0.04], DVec3::new(0.4, 3.0, -4.6), 0xb08a4a),
        ],
    );
    // The cook at the door and a guest out in the yard, both facing out (+Z).
    let cook_at = DVec3::new(-0.6, 0.0, -3.0);
    let guest_at = DVec3::new(2.4, 0.0, -1.6);
    let out_yaw = pi;
    let cook = spawn(&mut s, 9, cook_at, out_yaw);
    let guest = spawn(&mut s, 2, guest_at, out_yaw);
    let cook_h = (people[9].1 / 1.8) as f64;
    // The dog.
    let dog_from = DVec3::new(-3.4, 0.0, 2.6);
    let dog = s.person(dog_from, BodyRequest::new("dog").with_seed(3));
    // Where it stands: its mouth at the scrap's end 1.6 m before the cook, and 1.0 m before
    // the guest, facing each (its forward is -Z, so it faces them at yaw 0).
    let at_cook = cook_at + DVec3::new(0.0, 0.0, 1.6 * cook_h - CATCH_MOUTH.z as f64);
    let at_guest = guest_at + DVec3::new(0.0, 0.0, 1.3);
    let scrap = {
        let t = Transform::from_translation(hidden);
        let bone = s
            .app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(
                    Shape::Cylinder {
                        radius: 0.009,
                        height: 0.1,
                        segments: 8,
                    },
                    StandardMaterial::hex(0xe2d6bc).with_roughness(0.6),
                ),
            ))
            .id();
        let meat = s
            .app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(
                    Shape::RoundedCuboid {
                        size: [0.034, 0.05, 0.045],
                        radius: 0.014,
                        segments: 0,
                    },
                    StandardMaterial::hex(0x7c3b2a).with_roughness(0.7),
                ),
            ))
            .id();
        [bone, meat]
    };
    // A point in the cook's right fist, where the scrap is.
    let fist = {
        let t = Transform::from_translation(hidden);
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                engine_anim::BoneAttachment::new(cook, "hand_r")
                    .with_offset(Vec3::new(0.0, -0.1, 0.0), Quat::IDENTITY)
                    .in_fist(),
            ))
            .id()
    };

    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let trot = (0.6, 2.8);
    let beg = 3.2;
    let toss = 7.6;
    let let_go = toss + SCRAP_LET_GO as f64;
    let catch = toss + 0.6;
    let snap = catch + CATCH_SNAP as f64;
    let wag_1 = 9.8;
    let walk = (10.6, 12.6);
    let pat = 12.9;
    let wag_2 = 13.6;
    let bow = 16.6;
    let bark = 19.2;
    let last = 20.4;
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 5.4),
        ("beg", 5.6),
        ("toss", let_go + 0.06),
        ("catch", snap),
        ("chew", snap + 0.45),
        ("wag", wag_1 + 0.6),
        ("pat", pat + 1.15),
        ("pat_wag", wag_2 + 0.9),
        ("bow", bow + 1.0),
        ("bark", bark + 0.12),
    ];
    let frames = (last / STEP).round() as usize;
    let mut from_hand = None;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        // The dog: over to the cook, then to the guest.
        let (p, yaw) = if t < trot.0 {
            (dog_from, facing(dog_from, at_cook))
        } else if t < trot.1 {
            let u = (t - trot.0) / (trot.1 - trot.0);
            (dog_from.lerp(at_cook, u), facing(dog_from, at_cook))
        } else if t < walk.0 {
            let u = ((t - trot.1) / 0.5).min(1.0);
            (at_cook, lerp_angle(facing(dog_from, at_cook), 0.0, u))
        } else if t < walk.1 {
            let u = (t - walk.0) / (walk.1 - walk.0);
            // Out and round, to come at the guest from ahead.
            let bend = DVec3::new(0.0, 0.0, 1.2 * (u * std::f64::consts::PI).sin());
            let q = at_cook.lerp(at_guest, u) + bend;
            let ahead = (at_guest - at_cook).normalize();
            (q, facing(q, q + ahead + DVec3::Z * (1.0 - 2.0 * u) * 0.8))
        } else {
            let u = ((t - walk.1) / 0.5).min(1.0);
            (at_guest, lerp_angle(facing(at_cook, at_guest), 0.0, u))
        };
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(dog).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
        }
        if !off {
            for (at, who, name) in [
                (beg, dog, "beg"),
                (toss, cook, "toss_scrap"),
                (catch, dog, "catch"),
                (wag_1, dog, "wag"),
                (pat, guest, "pat_dog"),
                (wag_2, dog, "wag"),
                (wag_2 + 2.0, dog, "wag"),
                (bow, dog, "play_bow"),
                (bark, dog, "bark"),
            ] {
                if now(at) {
                    trigger(&mut s, who, name);
                }
            }
        }
        // The scrap: from the hand at the let-go into the open mouth at the snap (the game's
        // as it drew it: from before the cook's chest to the ground ahead).
        let rot = Quat::from_rotation_y(out_yaw);
        let hand = cook_at + (rot * SCRAP_FROM).as_dvec3() * cook_h;
        let mouth = at_cook + CATCH_MOUTH.as_dvec3();
        let (a, b, until) = if off {
            (hand, at_cook + DVec3::new(0.0, 0.02, -0.7), let_go + 0.5)
        } else {
            (from_hand.unwrap_or(hand), mouth, snap)
        };
        let c = if t >= let_go && t < until {
            let u = (t - let_go) / (until - let_go);
            a.lerp(b, u) + DVec3::Y * (0.3 * 4.0 * u * (1.0 - u))
        } else if off && t >= until && t < walk.0 {
            b
        } else if !off && t >= until && t < until + 0.25 {
            // In the jaws a moment, then gone down.
            b
        } else {
            hidden
        };
        for &e in &scrap {
            s.app.world.get_mut::<Transform>(e).unwrap().translation = c;
        }
        s.app.update();
        if !off && t < let_go && t > toss {
            // Where the hand has the scrap as it lets go.
            from_hand = Some(
                s.app
                    .world
                    .get::<GlobalTransform>(fist)
                    .unwrap()
                    .translation(),
            );
        }
        let side_of = |a: DVec3, b: DVec3, out: f64, up: f64, aim: f64| {
            let mid = a.lerp(b, 0.5);
            (
                mid + DVec3::X * out + DVec3::Y * up + DVec3::Z * 0.4,
                mid + DVec3::Y * aim,
            )
        };
        let dog_now = s.at(dog);
        let at_dog = |out: f64, up: f64| {
            (
                dog_now + DVec3::new(out, up, 0.9),
                dog_now + DVec3::new(0.0, 0.5, -0.15),
            )
        };
        let (eye, target) = if film {
            if t < trot.1 + 0.3 {
                (DVec3::new(3.6, 2.2, 4.8), DVec3::new(-1.0, 0.7, -0.6))
            } else if t < toss - 0.4 {
                at_dog(1.7, 0.6)
            } else if t < wag_1 + 0.6 {
                side_of(cook_at, at_cook, -3.4, 1.0, 0.85)
            } else if t < walk.1 + 0.2 {
                (DVec3::new(4.0, 2.4, 4.2), DVec3::new(0.8, 0.6, -0.8))
            } else if t < bow - 0.3 {
                side_of(guest_at, at_guest, 2.6, 0.9, 0.6)
            } else {
                at_dog(1.6, 0.5)
            }
        } else {
            (DVec3::ZERO, DVec3::ZERO)
        };
        if film && f % 2 == 0 {
            s.shoot(&out.join(format!("dog_{:03}.png", f / 2)), eye, target);
            continue;
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "yard" => (DVec3::new(3.6, 2.6, 4.6), DVec3::new(-0.4, 0.7, -1.2)),
                "beg" | "bow" | "bark" | "wag" => at_dog(1.5, 0.55),
                "toss" | "catch" | "chew" => side_of(cook_at, at_cook, -3.0, 1.0, 0.85),
                _ => side_of(guest_at, at_guest, 2.3, 0.9, 0.6),
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

fn yardwork(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        AXE, BLOCK_AHEAD, BLOCK_TOP, BROOM, CARRY_LOGS, CHOP_HIT, CLOTH, GATHER_FROM, GATHERED,
        SWEEP,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("YARD_OFF").is_ok();
    let film = std::env::var("YARD_FILM").is_ok();
    let only = std::env::var("YARD_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let pi = std::f32::consts::PI;
    let facing = |from: DVec3, to: DVec3| -> f32 {
        let d = to - from;
        (-d.x as f32).atan2(-d.z as f32)
    };
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(800 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let hidden = DVec3::new(0.0, -50.0, 0.0);
    // The house front: its door with a step, two windows (the cloth shaker's open), a bench,
    // and the woodpile against the wall by the chopping block.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([20.0, 0.01, 16.0], DVec3::new(0.0, 0.005, 0.0), 0x6c6452),
            ([20.0, 4.8, 0.6], DVec3::new(0.0, 2.4, -5.2), 0x9a8a6c),
            ([1.2, 2.3, 0.06], DVec3::new(-1.0, 1.15, -4.88), 0x3e2c1c),
            ([1.6, 0.12, 0.7], DVec3::new(-1.0, 0.06, -4.55), 0x8a8274),
            ([1.1, 1.0, 0.06], DVec3::new(-4.2, 1.6, -4.88), 0x2a2826),
            ([1.3, 0.08, 0.24], DVec3::new(-4.2, 1.06, -4.78), 0x6a4a2c),
            ([1.1, 1.0, 0.06], DVec3::new(1.4, 1.6, -4.88), 0x2a2826),
            ([0.6, 4.8, 16.0], DVec3::new(-7.6, 2.4, 0.0), 0x86765c),
        ],
    );
    let mesh = |s: &mut Stage, at: DVec3, rot: Quat, shape: Shape, colour: u32| -> Entity {
        let t = Transform::from_translation(at).with_rotation(rot);
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, StandardMaterial::hex(colour).with_roughness(0.9)),
            ))
            .id()
    };
    let log = |radius: f32, length: f32| Shape::Cylinder {
        radius,
        height: length,
        segments: 8,
    };
    // The woodpile: rounds end-on against the wall.
    for row in 0..4 {
        for k in 0..(6 - row) {
            let x = 3.6 + 0.16 * k as f64 + 0.08 * row as f64;
            let y = 0.08 + 0.14 * row as f64;
            mesh(
                &mut s,
                DVec3::new(x, y, -4.65),
                Quat::from_rotation_x(pi / 2.0),
                log(0.075, 0.42),
                [0x8e6c46, 0x9c7a50, 0x82623e][(row + k) % 3],
            );
        }
    }
    // The sweeper before the door, facing out; the neighbour comes by and stands before it.
    let sweeper_at = DVec3::new(-1.0, 0.0, -3.9);
    let neighbour_at = DVec3::new(-1.0, 0.0, -2.45);
    let neighbour_from = DVec3::new(-4.0, 0.0, 7.5);
    let sweeper = spawn(&mut s, 2, sweeper_at, pi);
    let neighbour = spawn(
        &mut s,
        5,
        neighbour_from,
        facing(neighbour_from, neighbour_at),
    );
    // The cloth shaken out at the window.
    let shaker_at = DVec3::new(-4.2, 0.0, -4.1);
    let shaker = spawn(&mut s, 0, shaker_at, pi);
    // The woodcutter at the block, facing along +X; the block [`BLOCK_AHEAD`] ahead.
    let chopper_at = DVec3::new(2.3, 0.0, -2.6);
    let chop_yaw = facing(chopper_at, chopper_at + DVec3::X);
    let chopper = spawn(&mut s, 3, chopper_at, chop_yaw);
    let chop_h = (people[3].1 / 1.8) as f64;
    let rot = Quat::from_rotation_y(chop_yaw);
    let world = |c: Vec3| chopper_at + (rot * c).as_dvec3() * chop_h;
    let block_at = world(Vec3::new(0.0, 0.0, -BLOCK_AHEAD));
    mesh(
        &mut s,
        DVec3::new(block_at.x, BLOCK_TOP as f64 * chop_h * 0.5, block_at.z),
        Quat::IDENTITY,
        Shape::Cylinder {
            radius: 0.25,
            height: BLOCK_TOP * chop_h as f32,
            segments: 18,
        },
        0x7a5a38,
    );
    // The split pieces either side of the block, where the hands pick them up.
    let pieces: Vec<(Entity, DVec3)> = GATHER_FROM
        .iter()
        .enumerate()
        .map(|(k, &c)| {
            let at = world(c) + DVec3::Y * 0.05;
            let turn = Quat::from_rotation_y(0.7 * k as f32) * Quat::from_rotation_z(pi / 2.0);
            let e = mesh(
                &mut s,
                at,
                turn,
                log(0.05, 0.36),
                [0xb08e60, 0xa4865d, 0xbb9a6a][k % 3],
            );
            (e, at)
        })
        .collect();
    let carry_to = DVec3::new(0.6, 0.0, -4.0);

    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let chops = [1.0, 2.9, 4.8, 6.7, 8.6, 10.5, 12.4, 14.3];
    let axe_down = 15.8;
    let gather = 16.2;
    let carry = 18.8;
    let carry_walk = (19.2, 21.4);
    let shakes = [7.4, 10.6];
    let arrive = (6.0, 11.2);
    let hello = 11.4;
    let lean = (12.0, 15.6);
    let bye = 15.0;
    let leave = (15.8, 17.8);
    let last = 22.4;
    let chop = chops[2];
    let stills: Vec<(&str, f64)> = vec![
        ("sweep", 2.2),
        ("chop_up", chop + 0.45),
        ("chop_hit", chop + CHOP_HIT as f64 + 0.04),
        ("yard", 6.0),
        ("shake_up", shakes[0] + 0.4),
        ("shake", shakes[0] + 0.58),
        ("wave", hello + 0.55),
        ("lean", 13.6),
        ("gather", gather + 0.9),
        ("gathered", gather + 1.75),
        ("carry", 20.4),
    ];
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        let within = |(a, b): (f64, f64)| t >= a && t < b;
        // The neighbour: up to the sweeper, and away again.
        let (p, yaw) = if t < arrive.0 {
            (neighbour_from, facing(neighbour_from, neighbour_at))
        } else if within(arrive) {
            let u = (t - arrive.0) / (arrive.1 - arrive.0);
            let u = u * u * (3.0 - 2.0 * u);
            (
                neighbour_from.lerp(neighbour_at, u),
                facing(neighbour_from, neighbour_at),
            )
        } else if t < leave.0 {
            let u = ((t - arrive.1) / 0.5).min(1.0);
            (
                neighbour_at,
                lerp_angle(facing(neighbour_from, neighbour_at), 0.0, u),
            )
        } else {
            let away = neighbour_from;
            let u = ((t - leave.0) / (leave.1 - leave.0)).min(1.0);
            let q = neighbour_at.lerp(away, u);
            let turn = ((t - leave.0) / 0.5).min(1.0);
            (q, lerp_angle(0.0, facing(neighbour_at, away), turn))
        };
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(neighbour).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
        }
        // The woodcutter carrying the armful over to the house.
        if t >= carry_walk.0 {
            let u = ((t - carry_walk.0) / (carry_walk.1 - carry_walk.0)).min(1.0);
            let u = u * u * (3.0 - 2.0 * u);
            let turn = ((t - carry_walk.0) / 0.6).min(1.0);
            let tf = &mut *s.app.world.get_mut::<Transform>(chopper).unwrap();
            tf.translation = chopper_at.lerp(carry_to, u);
            tf.rotation =
                Quat::from_rotation_y(lerp_angle(chop_yaw, facing(chopper_at, carry_to), turn));
        }
        // The game's parameters: the lean it already had; the rest are new.
        let leaning = within(lean);
        set(&mut s, sweeper, "lean", if leaning { 1.0 } else { 0.0 });
        if !off {
            set(&mut s, sweeper, BROOM, 1.0);
            set(
                &mut s,
                sweeper,
                SWEEP,
                if t > 0.3 && !(hello - 0.2..lean.1).contains(&t) {
                    1.0
                } else {
                    0.0
                },
            );
            set(&mut s, shaker, CLOTH, 1.0);
            set(&mut s, chopper, AXE, if t < axe_down { 1.0 } else { 0.0 });
            set(
                &mut s,
                chopper,
                CARRY_LOGS,
                if t >= carry { 1.0 } else { 0.0 },
            );
            let mut cues: Vec<(f64, Entity, &str)> =
                chops.iter().map(|&c| (c, chopper, "chop")).collect();
            cues.extend(shakes.iter().map(|&c| (c, shaker, "shake_cloth")));
            cues.extend([
                (gather, chopper, "gather_logs"),
                (hello, sweeper, "wave"),
                (hello + 0.15, neighbour, "wave"),
                (bye, neighbour, "wave"),
                (bye + 0.2, sweeper, "wave"),
            ]);
            for (at, who, name) in cues {
                if now(at) {
                    trigger(&mut s, who, name);
                }
            }
        }
        // The pieces go up into the arms as they are gathered.
        let gone = !off && t >= gather + GATHERED as f64;
        for &(e, at) in &pieces {
            s.app.world.get_mut::<Transform>(e).unwrap().translation =
                if gone { hidden } else { at };
        }
        s.app.update();
        let sweeper_view = (
            sweeper_at + DVec3::new(2.3, 1.15, 2.3),
            sweeper_at + DVec3::new(0.0, 0.7, 0.45),
        );
        let talk_view = {
            let mid = sweeper_at.lerp(neighbour_at, 0.5);
            (
                mid + DVec3::new(3.0, 1.0, 0.5),
                mid + DVec3::new(0.0, 0.95, 0.0),
            )
        };
        let shaker_view = (
            shaker_at + DVec3::new(1.5, 1.3, 2.7),
            shaker_at + DVec3::new(0.0, 1.05, 0.35),
        );
        let chop_view = (
            chopper_at + DVec3::new(0.45, 1.55, 4.4),
            chopper_at + DVec3::new(0.45, 1.3, 0.0),
        );
        let gather_view = (
            chopper_at + DVec3::new(0.2, 1.2, 2.6),
            chopper_at + DVec3::new(0.45, 0.6, 0.0),
        );
        let wide = (DVec3::new(1.4, 3.0, 6.4), DVec3::new(-0.6, 0.8, -3.0));
        let (eye, target) = if film {
            if t < 1.2 {
                wide
            } else if t < 3.4 {
                sweeper_view
            } else if t < 7.2 {
                chop_view
            } else if t < 10.6 {
                shaker_view
            } else if t < 15.8 {
                talk_view
            } else if t < 19.2 {
                gather_view
            } else {
                let c = s.at(chopper);
                (
                    c + DVec3::new(-3.2, 1.4, 2.6),
                    c + DVec3::new(0.0, 1.0, 0.0),
                )
            }
        } else {
            (DVec3::ZERO, DVec3::ZERO)
        };
        if film && f % 2 == 0 {
            s.shoot(&out.join(format!("yard_{:03}.png", f / 2)), eye, target);
            continue;
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "sweep" => sweeper_view,
                "chop_up" | "chop_hit" => chop_view,
                "shake_up" | "shake" => shaker_view,
                "wave" | "lean" => talk_view,
                "gather" => gather_view,
                "gathered" => (
                    chopper_at + DVec3::new(1.5, 1.0, 1.4),
                    chopper_at + DVec3::new(0.2, 0.55, 0.0),
                ),
                "carry" => {
                    let c = s.at(chopper);
                    (
                        c + DVec3::new(-3.2, 1.4, 2.6),
                        c + DVec3::new(0.0, 1.0, 0.0),
                    )
                }
                _ => wide,
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

fn hawkers(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BUYER_AHEAD, CARRY_CRATE, CARRY_LOAD, CARRY_WATER, CRATE, MILK_INTO, PAILS_LET_GO,
        WARE_HANDED,
    };
    use engine_anim::hawk::PIE_CRATE;
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("HAWK_OFF").is_ok();
    let film = std::env::var("HAWK_FILM").is_ok();
    let only = std::env::var("HAWK_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let facing = |from: DVec3, to: DVec3| -> f32 {
        let d = to - from;
        (-d.x as f32).atan2(-d.z as f32)
    };
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(900 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let hidden = DVec3::new(0.0, -50.0, 0.0);
    // The street: the house fronts behind, their doors and windows, a gutter.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([24.0, 0.01, 18.0], DVec3::new(0.0, 0.005, 0.0), 0x6e6656),
            ([24.0, 5.2, 0.6], DVec3::new(0.0, 2.6, -5.0), 0x8e7c62),
            ([0.08, 5.2, 0.7], DVec3::new(0.4, 2.6, -4.7), 0x5c4a36),
            ([1.1, 2.2, 0.06], DVec3::new(-3.6, 1.1, -4.68), 0x3e2c1c),
            ([1.1, 2.2, 0.06], DVec3::new(4.0, 1.1, -4.68), 0x40301e),
            ([1.0, 1.0, 0.06], DVec3::new(-1.2, 1.7, -4.68), 0x2a2826),
            ([1.0, 1.0, 0.06], DVec3::new(1.8, 1.7, -4.68), 0x2a2826),
            ([24.0, 0.03, 0.35], DVec3::new(0.0, 0.015, -3.9), 0x5a554c),
        ],
    );
    let mesh = |s: &mut Stage, at: DVec3, shape: Shape, colour: u32| -> Entity {
        let t = Transform::from_translation(at);
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, StandardMaterial::hex(colour).with_roughness(0.8)),
            ))
            .id()
    };
    let cyl = |radius: f32, height: f32| Shape::Cylinder {
        radius,
        height,
        segments: 16,
    };
    // The pie-man at his stand, facing out down the street; his buyer comes up to him.
    let pie_at = DVec3::new(-1.7, 0.0, -2.2);
    let pie_yaw = facing(pie_at, pie_at + DVec3::Z);
    let pieman = spawn(&mut s, 3, pie_at, pie_yaw);
    let pie_h = (people[3].1 / 1.8) as f64;
    let pie_world = |c: Vec3| pie_at + (Quat::from_rotation_y(pie_yaw) * c).as_dvec3() * pie_h;
    let buyer_a_at = pie_world(Vec3::new(0.0, 0.0, -BUYER_AHEAD));
    let buyer_a_from = DVec3::new(-6.5, 0.0, 6.0);
    let buyer_a = spawn(&mut s, 5, buyer_a_from, facing(buyer_a_from, buyer_a_at));
    // The milk-woman, her pails set down at her sides, the buyer's jug on a crate before her.
    let milk_at = DVec3::new(2.3, 0.0, -2.0);
    let milk_yaw = facing(milk_at, milk_at + DVec3::Z);
    let milkmaid = spawn(&mut s, 0, milk_at, milk_yaw);
    let milk_h = (people[0].1 / 1.8) as f64;
    let milk_world = |c: Vec3| milk_at + (Quat::from_rotation_y(milk_yaw) * c).as_dvec3() * milk_h;
    let stand = milk_world(Vec3::new(MILK_INTO.x, 0.0, MILK_INTO.z));
    let jug_y = (MILK_INTO.y as f64 - 0.12) * milk_h;
    mesh(
        &mut s,
        stand + DVec3::Y * jug_y * 0.5,
        Shape::Cuboid {
            size: [CRATE.x * 0.8, jug_y as f32, CRATE.z * 0.8],
        },
        0x7c5c38,
    );
    mesh(
        &mut s,
        stand + DVec3::Y * (jug_y + 0.06 * milk_h),
        cyl(0.065, 0.12 * milk_h as f32),
        0x9a6a4a,
    );
    let pails: Vec<(Entity, Entity, DVec3)> = [-1.0f32, 1.0]
        .iter()
        .map(|&side| {
            let at = milk_world(Vec3::new(0.3 * side, 0.0, -0.08));
            (
                mesh(&mut s, hidden, cyl(0.13, 0.24), 0x86663f),
                mesh(&mut s, hidden, cyl(0.118, 0.01), 0xeeeae0),
                at,
            )
        })
        .collect();
    let buyer_b_at = milk_world(Vec3::new(0.45, 0.0, -1.15));
    let buyer_b_from = DVec3::new(7.0, 0.0, 5.0);
    let buyer_b = spawn(&mut s, 2, buyer_b_from, facing(buyer_b_from, buyer_b_at));

    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let set_down = 0.8;
    let cries_pie = [2.6, 19.6];
    let cry_milk = 5.8;
    let arrive_a = (6.0, 8.6);
    let serve_pie = 8.9;
    let leave_a = (12.6, 15.6);
    let arrive_b = (10.8, 13.6);
    let serve_milk = 14.2;
    let leave_b = (19.2, 22.0);
    let last = 22.4;
    let wide = (DVec3::new(0.3, 2.9, 7.2), DVec3::new(0.3, 1.0, -2.0));
    let pie_view = (
        pie_world(Vec3::new(-2.2, 1.35, -1.6)),
        pie_world(Vec3::new(0.0, 1.15, -0.4)),
    );
    let cry_view = (
        pie_world(Vec3::new(-0.9, 1.6, -2.1)),
        pie_world(Vec3::new(0.0, 1.45, 0.0)),
    );
    let milk_cry_view = (
        milk_world(Vec3::new(1.0, 1.55, -2.2)),
        milk_world(Vec3::new(0.0, 1.4, 0.0)),
    );
    let milk_view = (
        milk_world(Vec3::new(-1.7, 1.35, -2.1)),
        milk_world(Vec3::new(-0.05, 0.75, -0.4)),
    );
    let stills: Vec<(&str, f64)> = vec![
        ("street", 4.2),
        ("cry_laden", cries_pie[0] + 0.9),
        ("cry", cry_milk + 1.0),
        ("pie_up", serve_pie + 1.5),
        ("pie_out", serve_pie + WARE_HANDED as f64),
        ("dip", serve_milk + 1.1),
        ("measure_up", serve_milk + 2.0),
        ("pour", serve_milk + WARE_HANDED as f64 + 0.15),
        ("pour_side", serve_milk + WARE_HANDED as f64 + 0.15),
    ];
    let walk = |t: f64, (a, b): (f64, f64), from: DVec3, to: DVec3| -> (DVec3, f32) {
        let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
        let u = u * u * (3.0 - 2.0 * u);
        (from.lerp(to, u), facing(from, to))
    };
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        // The buyers: up to the hawker, and away again once served.
        let (p, yaw) = if t < leave_a.0 {
            let (p, yaw) = walk(t, arrive_a, buyer_a_from, buyer_a_at);
            let u = ((t - arrive_a.1) / 0.5).clamp(0.0, 1.0);
            (p, lerp_angle(yaw, facing(buyer_a_at, pie_at), u))
        } else {
            let away = DVec3::new(4.0, 0.0, 7.5);
            let (p, yaw) = walk(t, leave_a, buyer_a_at, away);
            let u = ((t - leave_a.0) / 0.5).clamp(0.0, 1.0);
            (p, lerp_angle(facing(buyer_a_at, pie_at), yaw, u))
        };
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(buyer_a).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
        }
        let (p, yaw) = if t < leave_b.0 {
            let (p, yaw) = walk(t, arrive_b, buyer_b_from, buyer_b_at);
            let u = ((t - arrive_b.1) / 0.5).clamp(0.0, 1.0);
            (p, lerp_angle(yaw, facing(buyer_b_at, milk_at), u))
        } else {
            let away = DVec3::new(8.0, 0.0, 3.0);
            let (p, yaw) = walk(t, leave_b, buyer_b_at, away);
            let u = ((t - leave_b.0) / 0.5).clamp(0.0, 1.0);
            (p, lerp_angle(facing(buyer_b_at, milk_at), yaw, u))
        };
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(buyer_b).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
        }
        // The pails stood down once let go.
        let down = t > set_down + PAILS_LET_GO as f64;
        for &(pail, milk, at) in &pails {
            let tf = &mut *s.app.world.get_mut::<Transform>(pail).unwrap();
            tf.translation = if down { at + DVec3::Y * 0.12 } else { hidden };
            let tf = &mut *s.app.world.get_mut::<Transform>(milk).unwrap();
            tf.translation = if down { at + DVec3::Y * 0.22 } else { hidden };
        }
        // What the game already had: the crate carried, the pails carried and set down, the
        // buyers paying.
        set(&mut s, pieman, CARRY_LOAD, 1.0);
        set(&mut s, pieman, CARRY_CRATE, 1.0);
        set(
            &mut s,
            milkmaid,
            CARRY_WATER,
            if t < set_down { 1.0 } else { 0.0 },
        );
        let mut cues: Vec<(f64, Entity, &str)> = vec![
            (set_down, milkmaid, "set_down_pails"),
            (serve_pie + 0.6, buyer_a, "pay"),
            (serve_milk + 3.2, buyer_b, "pay"),
        ];
        if !off {
            set(&mut s, pieman, PIE_CRATE, 1.0);
            cues.extend(cries_pie.iter().map(|&c| (c, pieman, "cry_wares")));
            cues.extend([
                (cry_milk, milkmaid, "cry_wares"),
                (serve_pie, pieman, "serve_wares"),
                (serve_milk, milkmaid, "serve_wares"),
            ]);
        }
        for (at, who, name) in cues {
            if now(at) {
                trigger(&mut s, who, name);
            }
        }
        s.app.update();
        let (eye, target) = if film {
            if t < 2.2 {
                wide
            } else if t < 5.4 {
                cry_view
            } else if t < 8.6 {
                milk_cry_view
            } else if t < 13.8 {
                pie_view
            } else if t < 19.2 {
                milk_view
            } else if t < 21.4 {
                cry_view
            } else {
                wide
            }
        } else {
            (DVec3::ZERO, DVec3::ZERO)
        };
        if film && f % 2 == 0 {
            s.shoot(&out.join(format!("hawk_{:03}.png", f / 2)), eye, target);
            continue;
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "cry_laden" => cry_view,
                "cry" => milk_cry_view,
                "pie_up" | "pie_out" => pie_view,
                "dip" | "measure_up" | "pour" => milk_view,
                "pour_side" => (
                    milk_world(Vec3::new(-2.3, 0.95, -0.45)),
                    milk_world(Vec3::new(0.0, 0.75, -0.45)),
                ),
                _ => wide,
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            // The first picture taken can miss meshes spawned since the stage was ready.
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

fn shower(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::COVER_HEAD;
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("SHOWER_OFF").is_ok();
    let film = std::env::var("SHOWER_FILM").is_ok();
    let only = std::env::var("SHOWER_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let facing = |from: DVec3, to: DVec3| -> f32 {
        let d = to - from;
        (-d.x as f32).atan2(-d.z as f32)
    };
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(950 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let hidden = DVec3::new(0.0, -50.0, 0.0);
    // The street, the house fronts, and two doorways with a lintel and a little roof over
    // each on two posts.
    let mut parts: Vec<([f32; 3], DVec3, u32)> = Vec::new();
    parts.extend([
        ([24.0, 0.01, 18.0], DVec3::new(0.0, 0.005, 0.0), 0x5e5a50),
        ([24.0, 5.2, 0.6], DVec3::new(0.0, 2.6, -5.3), 0x857560),
        ([1.0, 1.0, 0.06], DVec3::new(0.2, 1.7, -4.98), 0x2a2826),
        ([1.0, 1.0, 0.06], DVec3::new(-4.4, 1.7, -4.98), 0x2a2826),
        ([24.0, 0.03, 0.35], DVec3::new(0.0, 0.015, -3.2), 0x4e4a42),
    ]);
    let doors = [DVec3::new(-1.7, 0.0, -5.0), DVec3::new(2.4, 0.0, -5.0)];
    for d in doors {
        parts.extend([
            // The door, the posts, the lintel and the roof over them.
            ([1.1, 2.2, 0.06], d + DVec3::new(0.0, 1.1, 0.02), 0x3e2c1c),
            ([0.14, 2.4, 0.14], d + DVec3::new(-0.85, 1.2, 1.1), 0x5a4128),
            ([0.14, 2.4, 0.14], d + DVec3::new(0.85, 1.2, 1.1), 0x5a4128),
            ([1.9, 0.18, 0.2], d + DVec3::new(0.0, 2.45, 1.1), 0x5a4128),
            ([2.2, 0.08, 1.5], d + DVec3::new(0.0, 2.6, 0.62), 0x6a3a2a),
            ([1.8, 0.12, 1.2], d + DVec3::new(0.0, 0.06, 0.6), 0x8a8274),
        ]);
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // The rain: streaks falling, wrapped round in a box over the street.
    let streak = || Shape::Cylinder {
        radius: 0.005,
        height: 0.42,
        segments: 4,
    };
    let rain: Vec<(Entity, f64, f64, f64)> = (0..320u32)
        .map(|k| {
            let h = |n: u32| {
                let x =
                    (k.wrapping_mul(2654435761) ^ n.wrapping_mul(40503)).wrapping_mul(2246822519);
                (x >> 8) as f64 / (1u32 << 24) as f64
            };
            let t = Transform::from_translation(hidden);
            let e = s
                .app
                .world
                .spawn((
                    t,
                    GlobalTransform::from(t),
                    MeshRenderer::new(
                        streak(),
                        StandardMaterial::hex(0xc6d2da).with_roughness(0.2),
                    ),
                ))
                .id();
            (e, -7.0 + 14.0 * h(1), -4.1 + 9.0 * h(2), 4.6 * h(3))
        })
        .collect();
    // Two chatting in the street and one walking by when it comes on.
    let a_at = DVec3::new(-1.2, 0.0, 0.6);
    let b_at = DVec3::new(-0.3, 0.0, 1.0);
    let c_from = DVec3::new(5.5, 0.0, 1.8);
    let c_at = DVec3::new(2.6, 0.0, 1.6);
    let a = spawn(&mut s, 0, a_at, facing(a_at, b_at));
    let b = spawn(&mut s, 1, b_at, facing(b_at, a_at));
    let c = spawn(&mut s, 5, c_from, facing(c_from, c_at));
    // Their places under the doorways' roofs, facing out.
    let a_cover = doors[0] + DVec3::new(-0.4, 0.0, 0.7);
    let b_cover = doors[0] + DVec3::new(0.38, 0.0, 0.62);
    let c_cover = doors[1] + DVec3::new(0.0, 0.0, 0.66);
    let c_out = c_cover + DVec3::new(0.2, 0.0, 1.0);
    // Facing out of the doorways, down the street (+Z).
    let out_yaw = facing(DVec3::ZERO, DVec3::Z);

    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let rain_on = (2.2, 11.0);
    let walk_c = (0.0, 2.2);
    let runs = [(2.6, 4.7), (2.75, 4.8), (2.5, 4.6)];
    let shakes = [5.1, 5.35, 4.95];
    let folds = [6.6, 9.9, 6.9];
    let c_step = (11.4, 12.2);
    let feel = [12.9, 12.3, 12.4];
    let leave = (14.2, 17.0);
    let last = 17.2;
    let stills: Vec<(&str, f64)> = vec![
        ("chat", 1.4),
        ("run", 3.5),
        ("run_c", 3.7),
        ("shake", shakes[0] + 0.45),
        ("shake_c", shakes[2] + 0.5),
        ("waiting", 9.0),
        ("feel", feel[2] + 1.2),
        ("feel_ab", feel[0] + 1.1),
    ];
    let whom = [a, b, c];
    let froms = [a_at, b_at, c_at];
    let covers = [a_cover, b_cover, c_cover];
    let aways = [
        DVec3::new(-6.5, 0.0, 3.5),
        DVec3::new(-5.5, 0.0, 5.0),
        DVec3::new(7.0, 0.0, 3.0),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        let ease = |u: f64| {
            let u = u.clamp(0.0, 1.0);
            u * u * (3.0 - 2.0 * u)
        };
        for k in 0..3 {
            let (p, yaw) = if k == 2 && t < walk_c.1 {
                let u = (t - walk_c.0) / (walk_c.1 - walk_c.0);
                (c_from.lerp(c_at, u.clamp(0.0, 1.0)), facing(c_from, c_at))
            } else if t < runs[k].0 {
                let yaw = if k == 0 {
                    facing(a_at, b_at)
                } else if k == 1 {
                    facing(b_at, a_at)
                } else {
                    facing(c_from, c_at)
                };
                (froms[k], yaw)
            } else if t < runs[k].1 {
                let u = (t - runs[k].0) / (runs[k].1 - runs[k].0);
                // Steady through the middle: the run's pace, easing only at its ends.
                let u = (u * 1.25 - 0.125).clamp(0.0, 1.0);
                (froms[k].lerp(covers[k], u), facing(froms[k], covers[k]))
            } else if k == 2 && t >= c_step.0 && t < leave.0 {
                let u = ease((t - c_step.0) / (c_step.1 - c_step.0));
                (c_cover.lerp(c_out, u), out_yaw)
            } else if t >= leave.0 {
                let from = if k == 2 { c_out } else { covers[k] };
                let u = ease((t - leave.0) / (leave.1 - leave.0));
                let turn = ((t - leave.0) / 0.5).min(1.0);
                (
                    from.lerp(aways[k], u),
                    lerp_angle(out_yaw, facing(from, aways[k]), turn),
                )
            } else {
                // Under the roof, turned to face out.
                let u = ((t - runs[k].1) / 0.6).min(1.0);
                (
                    covers[k],
                    lerp_angle(facing(froms[k], covers[k]), out_yaw, u),
                )
            };
            let tf = &mut *s.app.world.get_mut::<Transform>(whom[k]).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
        }
        // The rain.
        let raining = t >= rain_on.0 && t < rain_on.1;
        for &(e, x, z, y0) in &rain {
            let y = (y0 - 7.5 * t).rem_euclid(4.6) + 0.2;
            s.app.world.get_mut::<Transform>(e).unwrap().translation =
                if raining { DVec3::new(x, y, z) } else { hidden };
        }
        // What the game already had: the run and the folded arms; and now the hand over the
        // head while running, shaking off, feeling for rain.
        for k in 0..3 {
            let folded = t >= folds[k] && t < if k == 2 { c_step.0 } else { feel[k] - 0.3 };
            set(
                &mut s,
                whom[k],
                "arms_folded",
                if folded { 1.0 } else { 0.0 },
            );
            if !off {
                let running = t >= runs[k].0 - 0.15 && t < runs[k].1 - 0.1;
                set(&mut s, whom[k], COVER_HEAD, if running { 1.0 } else { 0.0 });
                if now(shakes[k]) {
                    trigger(&mut s, whom[k], "shake_off");
                }
                if now(feel[k]) {
                    trigger(&mut s, whom[k], "feel_rain");
                }
            }
        }
        s.app.update();
        let side_run = (DVec3::new(-5.0, 1.5, -0.6), DVec3::new(-1.2, 1.2, -1.8));
        let wide = (DVec3::new(0.6, 2.6, 7.0), DVec3::new(0.3, 1.2, -2.6));
        let a_door = (
            doors[0] + DVec3::new(1.0, 1.55, 3.4),
            doors[0] + DVec3::new(0.0, 1.25, 0.7),
        );
        let c_door = (
            doors[1] + DVec3::new(-0.9, 1.55, 3.0),
            doors[1] + DVec3::new(0.0, 1.3, 0.7),
        );
        let (eye, target) = if film {
            if t < 2.6 {
                wide
            } else if t < 4.8 {
                side_run
            } else if t < 6.6 {
                a_door
            } else if t < 8.4 {
                c_door
            } else if t < 11.2 {
                wide
            } else if t < 14.0 {
                let p = s.at(c);
                (
                    p + DVec3::new(-1.2, 1.5, 2.6),
                    p + DVec3::new(0.0, 1.3, 0.0),
                )
            } else {
                wide
            }
        } else {
            (DVec3::ZERO, DVec3::ZERO)
        };
        if film && f % 2 == 0 {
            s.shoot(&out.join(format!("shower_{:03}.png", f / 2)), eye, target);
            continue;
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "run" => side_run,
                "run_c" => {
                    let p = s.at(c);
                    (
                        p + DVec3::new(-1.0, 1.5, -2.6),
                        p + DVec3::new(0.0, 1.35, 0.0),
                    )
                }
                "shake" | "feel_ab" => a_door,
                "shake_c" => c_door,
                "feel" => {
                    let p = s.at(c);
                    (
                        p + DVec3::new(-1.2, 1.5, 2.6),
                        p + DVec3::new(0.0, 1.3, 0.0),
                    )
                }
                _ => wide,
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

fn shops(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BOARD_DEPTH, BOARD_FROM, BOARD_HANDED, BOARD_LENGTH, BOARD_PIECE_HELD, BOARD_SPOTS,
        BOARD_TOP, BUYER_OUT, CARRY_LOAF, CARRY_PARCEL, KEEPER_OUT, LAID, SHUTTER_DONE,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("SHOP_OFF").is_ok();
    let film = std::env::var("SHOP_FILM").is_ok();
    let only = std::env::var("SHOP_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let facing = |from: DVec3, to: DVec3| -> f32 {
        let d = to - from;
        (-d.x as f32).atan2(-d.z as f32)
    };
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(970 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let hidden = DVec3::new(0.0, -50.0, 0.0);
    // The baker's shop front: the wall's face at z = -4, the baker out from it facing the
    // street, the window board along the wall to his right (the street's -x).
    let wall = -4.0;
    let (keeper_i, buyer_i, passer_i) = (5, 2, 1);
    let kh = (people[keeper_i].1 / 1.8) as f64;
    let keeper_at = DVec3::new(1.2, 0.0, wall + KEEPER_OUT as f64 * kh);
    let keeper_yaw = facing(keeper_at, keeper_at + DVec3::Z);
    let kw = |c: Vec3| keeper_at + (Quat::from_rotation_y(keeper_yaw) * c).as_dvec3() * kh;
    let (len, depth, top) = (
        BOARD_LENGTH as f64 * kh,
        BOARD_DEPTH as f64 * kh,
        BOARD_TOP as f64 * kh,
    );
    let mid_x = kw(Vec3::new(BOARD_FROM + BOARD_LENGTH * 0.5, 0.0, 0.0)).x;
    // The window the board shuts over.
    let window_high = depth + 0.03;
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([24.0, 0.01, 18.0], DVec3::new(0.0, 0.005, 0.0), 0x6a6252),
            ([24.0, 5.2, 0.6], DVec3::new(0.0, 2.6, wall - 0.3), 0x8a7a64),
            // The window: dark inside, a sill, the frame, the pentice roof over it.
            (
                [len as f32, window_high as f32, 0.04],
                DVec3::new(mid_x, top + window_high * 0.5, wall + 0.005),
                0x1c1814,
            ),
            (
                [len as f32 + 0.2, 0.1, 0.1],
                DVec3::new(mid_x, top + window_high + 0.05, wall + 0.04),
                0x5a4128,
            ),
            (
                [0.1, window_high as f32 + 0.1, 0.1],
                DVec3::new(
                    mid_x - len * 0.5 - 0.05,
                    top + window_high * 0.5,
                    wall + 0.04,
                ),
                0x5a4128,
            ),
            (
                [0.1, window_high as f32 + 0.1, 0.1],
                DVec3::new(
                    mid_x + len * 0.5 + 0.05,
                    top + window_high * 0.5,
                    wall + 0.04,
                ),
                0x5a4128,
            ),
            (
                [len as f32 + 0.8, 0.07, 0.8],
                DVec3::new(mid_x, 2.35, wall + 0.4),
                0x6a3a2a,
            ),
            // The brackets the board rests on, and the shop door past the baker.
            (
                [0.05, 0.05, depth as f32 - 0.04],
                DVec3::new(mid_x - len * 0.35, top - 0.06, wall + depth * 0.5),
                0x3e2c1c,
            ),
            (
                [0.05, 0.05, depth as f32 - 0.04],
                DVec3::new(mid_x + len * 0.35, top - 0.06, wall + depth * 0.5),
                0x3e2c1c,
            ),
            (
                [1.0, 2.15, 0.06],
                DVec3::new(keeper_at.x + 1.1, 1.075, wall + 0.03),
                0x3e2c1c,
            ),
            // A sign over the door, and a gutter along the street.
            (
                [0.8, 0.4, 0.04],
                DVec3::new(keeper_at.x + 1.1, 2.6, wall + 0.05),
                0xb08a4a,
            ),
            (
                [24.0, 0.03, 0.35],
                DVec3::new(0.0, 0.015, wall + 1.6),
                0x56514a,
            ),
        ],
    );
    let mesh = |s: &mut Stage, shape: Shape, colour: u32| -> Entity {
        let t = Transform::from_translation(hidden);
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, StandardMaterial::hex(colour).with_roughness(0.75)),
            ))
            .id()
    };
    // The board, which is the shutter, turning on its hinge at the wall.
    let shutter = mesh(
        &mut s,
        Shape::Cuboid {
            size: [len as f32, 0.04, depth as f32],
        },
        0x7a5a36,
    );
    let hinge = DVec3::new(mid_x, top - 0.02, wall + 0.025);
    // The pieces laid out on the board.
    let pieces: Vec<Entity> = (0..3)
        .map(|_| {
            mesh(
                &mut s,
                Shape::RoundedCuboid {
                    size: [0.25, 0.085, 0.12],
                    radius: 0.035,
                    segments: 0,
                },
                0xa8642c,
            )
        })
        .collect();
    let keeper = spawn(&mut s, keeper_i, keeper_at, keeper_yaw);
    let buyer_at = kw(Vec3::new(0.62, 0.0, KEEPER_OUT - BUYER_OUT));
    let buyer_from = DVec3::new(-6.0, 0.0, 5.5);
    let buyer_away = DVec3::new(-6.5, 0.0, 6.5);
    let buyer_faces = kw(Vec3::new(0.44, 0.0, -0.3));
    let buyer = spawn(&mut s, buyer_i, buyer_from, facing(buyer_from, buyer_at));
    let passer_from = DVec3::new(-7.0, 0.0, 1.4);
    let passer_to = DVec3::new(7.5, 0.0, 2.4);
    let passer = spawn(
        &mut s,
        passer_i,
        passer_from,
        facing(passer_from, passer_to),
    );

    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let laid = LAID as f64;
    let open = 0.6;
    let lays = [2.4, 4.6, 6.8];
    let cry = 8.4;
    let arrive = (5.2, 8.3);
    let serve = 9.3;
    let handed = serve + BOARD_HANDED as f64;
    let leave = (handed + 0.9, handed + 4.6);
    let refill = 14.2;
    let takes = [16.8, 19.0, 21.2];
    let close = 23.4;
    let pass = (3.0, 13.0);
    let last = 25.0;
    // When each spot has its piece: the third sold, laid again, and all taken in.
    let on_board: [Vec<(f64, f64)>; 3] = [
        vec![(lays[0] + laid, takes[2] + laid)],
        vec![(lays[1] + laid, takes[1] + laid)],
        vec![
            (lays[2] + laid, serve + BOARD_PIECE_HELD.0 as f64),
            (refill + laid, takes[0] + laid),
        ],
    ];
    // The shutter's turn down from up against the wall, as the hand works it.
    let down_at = |t: f64| -> f64 {
        let span = |at: f64| ((t - at - 0.4) / (SHUTTER_DONE as f64 - 0.4)).clamp(0.0, 1.0);
        let u = if t < close {
            span(open)
        } else {
            1.0 - span(close)
        };
        u * u * (3.0 - 2.0 * u)
    };
    let walk = |t: f64, (a, b): (f64, f64), from: DVec3, to: DVec3| -> (DVec3, f32) {
        let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
        let u = u * u * (3.0 - 2.0 * u);
        (from.lerp(to, u), facing(from, to))
    };
    let wide = (
        DVec3::new(mid_x + 0.4, 2.3, 4.2),
        DVec3::new(mid_x + 0.4, 1.0, wall + 0.6),
    );
    let front = (
        kw(Vec3::new(-0.5, 1.5, -2.7)),
        kw(Vec3::new(0.55, 1.0, 0.15)),
    );
    let side = (kw(Vec3::new(2.9, 1.25, -0.6)), kw(Vec3::new(0.6, 1.0, 0.1)));
    // From the street past the board's far end, so the hand on the shutter shows.
    let shutter_view = (
        kw(Vec3::new(1.9, 1.5, -1.9)),
        kw(Vec3::new(0.35, 1.05, 0.25)),
    );
    let follow = |p: DVec3, toward: DVec3| {
        let ahead = (toward - p).normalize();
        let right = DVec3::Y.cross(ahead).normalize();
        (
            p + ahead * 2.6 + right * 0.9 + DVec3::Y * 1.45,
            p + DVec3::Y * 1.1,
        )
    };
    let stills: Vec<(&str, f64)> = vec![
        ("closed", 0.3),
        ("opening", open + 0.8),
        ("lay", lays[0] + laid),
        ("lay_far", lays[2] + laid),
        ("street", 7.6),
        ("cry", cry + 0.65),
        ("pick", serve + 1.0),
        ("handed", handed),
        ("handed_side", handed),
        ("loaf", leave.0 + 1.6),
        ("parcel", 8.2),
        ("take", takes[1] + laid),
        ("closing", close + 0.75),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        // The buyer: up to the board, and away home once served.
        let (p, yaw) = if t < leave.0 {
            let (p, yaw) = walk(t, arrive, buyer_from, buyer_at);
            let u = ((t - arrive.1) / 0.5).clamp(0.0, 1.0);
            (p, lerp_angle(yaw, facing(buyer_at, buyer_faces), u))
        } else {
            let (p, yaw) = walk(t, leave, buyer_at, buyer_away);
            let u = ((t - leave.0) / 0.5).clamp(0.0, 1.0);
            (p, lerp_angle(facing(buyer_at, buyer_faces), yaw, u))
        };
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(buyer).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
        }
        let (p, yaw) = walk(t, pass, passer_from, passer_to);
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(passer).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
        }
        // The board: up against the wall, or out on its brackets, and the pieces on it.
        let a = down_at(t) * std::f64::consts::FRAC_PI_2;
        let dir = DVec3::new(0.0, a.cos(), a.sin());
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(shutter).unwrap();
            tf.translation = hinge + dir * depth * 0.5;
            tf.rotation = Quat::from_rotation_x((a - std::f64::consts::FRAC_PI_2) as f32);
        }
        for k in 0..3 {
            let shown = on_board[k].iter().any(|&(a, b)| t >= a && t < b);
            let at = kw(BOARD_SPOTS[k]) + DVec3::Y * 0.045;
            s.app
                .world
                .get_mut::<Transform>(pieces[k])
                .unwrap()
                .translation = if shown { at } else { hidden };
        }
        // What the game already had: the buyer paying; and now the baker's work at the board
        // and the bread carried home.
        let mut cues: Vec<(f64, Entity, &str)> = vec![(handed - 0.7, buyer, "pay")];
        if !off {
            set(
                &mut s,
                buyer,
                CARRY_LOAF,
                if t > handed + 0.25 { 1.0 } else { 0.0 },
            );
            set(&mut s, passer, CARRY_PARCEL, 1.0);
            cues.extend([
                (open, keeper, "open_shutter"),
                (cry, keeper, "cry_wares"),
                (serve, keeper, "serve_board"),
                (refill, keeper, "lay_out"),
                (close, keeper, "close_shutter"),
            ]);
            cues.extend(lays.iter().map(|&at| (at, keeper, "lay_out")));
            cues.extend(takes.iter().map(|&at| (at, keeper, "take_in_ware")));
        }
        for (at, who, name) in cues {
            if now(at) {
                trigger(&mut s, who, name);
            }
        }
        s.app.update();
        let (eye, target) = if film {
            if t < 2.2 {
                shutter_view
            } else if t < 6.6 {
                front
            } else if t < 8.2 {
                side
            } else if t < 10.6 {
                front
            } else if t < 12.6 {
                side
            } else if t < 16.4 {
                follow(s.at(buyer), buyer_away)
            } else if t < 23.2 {
                front
            } else {
                shutter_view
            }
        } else {
            (DVec3::ZERO, DVec3::ZERO)
        };
        if film && f % 2 == 0 {
            s.shoot(&out.join(format!("shop_{:03}.png", f / 2)), eye, target);
            continue;
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "closed" | "opening" | "closing" => shutter_view,
                "lay_far" | "pick" | "handed_side" => side,
                "street" => wide,
                "loaf" => follow(s.at(buyer), buyer_away),
                "parcel" => follow(s.at(passer), passer_to),
                _ => front,
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            // The first picture taken can miss meshes spawned since the stage was ready.
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

fn evening(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{CARRY_STOOL, SEAT_BACK, STOOL_HEIGHT, STOOL_SEAT};
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("EVENING_OFF").is_ok();
    let film = std::env::var("EVENING_FILM").is_ok();
    let only = std::env::var("EVENING_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let facing = |from: DVec3, to: DVec3| -> f32 {
        let d = to - from;
        (-d.x as f32).atan2(-d.z as f32)
    };
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(990 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let hidden = DVec3::new(0.0, -50.0, 0.0);
    // A cottage front on a lane: the wall, its door and windows, a bench of a doorstep.
    let wall = -5.0;
    let door = DVec3::new(0.0, 0.0, wall);
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([30.0, 0.01, 20.0], DVec3::new(0.0, 0.005, 0.0), 0x5c5a48),
            ([16.0, 4.0, 0.6], DVec3::new(0.0, 2.0, wall - 0.3), 0x9a8a70),
            (
                [1.0, 2.1, 0.06],
                DVec3::new(0.0, 1.05, wall + 0.02),
                0x3a2a1a,
            ),
            (
                [0.9, 0.8, 0.06],
                DVec3::new(-2.2, 1.6, wall + 0.02),
                0x24221e,
            ),
            (
                [0.9, 0.8, 0.06],
                DVec3::new(2.2, 1.6, wall + 0.02),
                0x24221e,
            ),
            (
                [1.3, 0.12, 0.5],
                DVec3::new(0.0, 0.06, wall + 0.25),
                0x7a7264,
            ),
            ([30.0, 0.02, 2.4], DVec3::new(0.0, 0.01, 1.8), 0x6e6852),
        ],
    );
    // Stools: the seat and three splayed legs, laid at a seat's middle or hidden.
    let wood = || StandardMaterial::hex(0x7a5634).with_roughness(0.8);
    let stool = |s: &mut Stage| -> Vec<(Entity, Vec3, Quat, Vec3)> {
        let mut v = Vec::new();
        let seat_t = 0.035;
        let spawn = |s: &mut Stage, shape: Shape| {
            let t = Transform::from_translation(hidden);
            s.app
                .world
                .spawn((
                    t,
                    GlobalTransform::from(t),
                    MeshRenderer::new(shape, wood()),
                ))
                .id()
        };
        let e = spawn(
            s,
            Shape::Cylinder {
                radius: STOOL_SEAT,
                height: seat_t,
                segments: 20,
            },
        );
        v.push((
            e,
            Vec3::Y * (STOOL_HEIGHT - seat_t * 0.5),
            Quat::IDENTITY,
            Vec3::ONE,
        ));
        for k in 0..3 {
            let a = 0.6 + std::f32::consts::TAU * (k as f32 / 3.0);
            let top = Vec3::new(a.cos(), 0.0, a.sin()) * STOOL_SEAT * 0.65
                + Vec3::Y * (STOOL_HEIGHT - seat_t);
            let foot = Vec3::new(a.cos(), 0.0, a.sin()) * STOOL_SEAT * 1.15;
            let d = top - foot;
            let e = spawn(
                s,
                Shape::Cylinder {
                    radius: 0.016,
                    height: 1.0,
                    segments: 8,
                },
            );
            v.push((
                e,
                (top + foot) * 0.5,
                Quat::from_rotation_arc(Vec3::Y, d.normalize()),
                Vec3::new(1.0, d.length(), 1.0),
            ));
        }
        v
    };
    let stools = [stool(&mut s), stool(&mut s)];
    // Two out to sit before the door, the mother who calls, and her child at play.
    let doorstep = door + DVec3::new(0.0, 0.0, 0.7);
    // Either side of the door, turned a little toward each other.
    let spots = [DVec3::new(-1.3, 0.0, -3.4), DVec3::new(0.9, 0.0, -3.3)];
    let looks = [
        facing(spots[0], spots[0] + DVec3::new(0.5, 0.0, 1.0)),
        facing(spots[1], spots[1] + DVec3::new(-0.5, 0.0, 1.0)),
    ];
    let sitters = [spawn(&mut s, 3, hidden, 0.0), spawn(&mut s, 2, hidden, 0.0)];
    let mother = spawn(&mut s, 0, hidden, 0.0);
    let child = spawn(&mut s, 4, DVec3::new(2.5, 0.0, 1.5), 0.0);

    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let outs = [(0.4, 3.8), (2.2, 5.6)];
    let sits = [4.5, 6.3];
    let talks = [(7.4, 9.4), (9.8, 11.6)];
    let mother_out = (10.6, 11.6);
    let calls = [12.0, 15.6];
    let child_stops = 13.4;
    let child_in = (14.0, 17.4);
    let last = 18.6;
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    // The child's play: round and round in the lane.
    let play = |t: f64| -> DVec3 {
        let a = t * 0.9;
        DVec3::new(0.9 + 1.3 * a.cos(), 0.0, 0.8 + 0.7 * (a * 1.3).sin())
    };
    let wide = (DVec3::new(0.2, 2.4, 7.6), DVec3::new(0.2, 0.8, -2.6));
    // Ahead of the carrier and off to the right, where the stool is.
    let carry_view = |p: DVec3, to: DVec3| {
        let ahead = (to - doorstep).normalize();
        let right = ahead.cross(DVec3::Y).normalize();
        (
            p + ahead * 2.4 + right * 1.1 + DVec3::Y * 1.35,
            p + DVec3::Y * 0.95,
        )
    };
    let sit_view = (DVec3::new(-0.2, 1.45, 0.2), DVec3::new(-0.2, 0.8, -3.6));
    let door_view = (
        doorstep + DVec3::new(1.6, 1.5, 2.6),
        doorstep + DVec3::new(0.0, 1.35, 0.0),
    );
    let stills: Vec<(&str, f64)> = vec![
        ("carry", 2.4),
        ("carry_b", 4.6),
        ("seated", 8.0),
        ("talk", 8.6),
        ("call", calls[0] + 0.7),
        ("beckon", calls[0] + 2.35),
        ("run_in", 15.0),
        ("street", 13.0),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        // Out of the door with the stool, to the spot, turned to sit.
        for k in 0..2 {
            let (a, b) = outs[k];
            let (p, yaw) = if t < a {
                (hidden, 0.0)
            } else if t < b {
                let u = ease((t - a) / (b - a));
                (doorstep.lerp(spots[k], u), facing(doorstep, spots[k]))
            } else {
                let u = ((t - b) / 0.5).min(1.0);
                (
                    spots[k],
                    lerp_angle(facing(doorstep, spots[k]), looks[k], u),
                )
            };
            {
                let tf = &mut *s.app.world.get_mut::<Transform>(sitters[k]).unwrap();
                tf.translation = p;
                tf.rotation = Quat::from_rotation_y(yaw);
            }
            let down = t >= sits[k] - 0.3;
            if !off {
                let carrying = t >= a && !down;
                set(
                    &mut s,
                    sitters[k],
                    CARRY_STOOL,
                    if carrying { 1.0 } else { 0.0 },
                );
            }
            set(
                &mut s,
                sitters[k],
                "sit",
                if t >= sits[k] { 1.0 } else { 0.0 },
            );
            let talking = t >= talks[k].0 && t < talks[k].1;
            set(
                &mut s,
                sitters[k],
                "talk_gesture",
                if talking { 1.0 } else { 0.0 },
            );
            // The stool down behind the spot, under the hips.
            let r = Quat::from_rotation_y(looks[k]);
            let middle = spots[k] + (r * Vec3::Z).as_dvec3() * SEAT_BACK as f64;
            for &(e, at, rot, scale) in &stools[k] {
                let tf = &mut *s.app.world.get_mut::<Transform>(e).unwrap();
                tf.translation = if down {
                    middle + (r * at).as_dvec3()
                } else {
                    hidden
                };
                tf.rotation = r * rot;
                tf.scale = scale;
            }
        }
        // The mother to the doorstep, and the child, called, running in past her.
        let (p, yaw) = if t < mother_out.0 {
            (hidden, 0.0)
        } else {
            let u = ease((t - mother_out.0) / (mother_out.1 - mother_out.0));
            let at = door.lerp(doorstep + DVec3::new(-0.1, 0.0, 0.15), u);
            (at, facing(at, play(child_stops)))
        };
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(mother).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
        }
        let stop = play(child_stops);
        let (p, yaw) = if t < child_stops {
            let next = play(t + 0.05);
            (play(t), facing(play(t), next))
        } else if t < child_in.0 {
            (stop, facing(stop, doorstep))
        } else if t < child_in.1 {
            let u = ((t - child_in.0) / (child_in.1 - child_in.0)).clamp(0.0, 1.0);
            let u = (u * 1.2 - 0.1).clamp(0.0, 1.0);
            let to = door + DVec3::new(0.0, 0.0, 0.3);
            (stop.lerp(to, u), facing(stop, to))
        } else {
            (hidden, 0.0)
        };
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(child).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
        }
        if !off {
            for &at in &calls {
                if now(at) {
                    trigger(&mut s, mother, "call_out");
                }
            }
        }
        s.app.update();
        let (eye, target) = if film {
            if t < 4.0 {
                carry_view(s.at(sitters[0]), spots[0])
            } else if t < 6.6 {
                carry_view(s.at(sitters[1]), spots[1])
            } else if t < 10.6 {
                sit_view
            } else if t < 15.2 {
                door_view
            } else {
                wide
            }
        } else {
            (DVec3::ZERO, DVec3::ZERO)
        };
        if film && f % 2 == 0 {
            s.shoot(&out.join(format!("evening_{:03}.png", f / 2)), eye, target);
            continue;
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "carry" => carry_view(s.at(sitters[0]), spots[0]),
                "carry_b" => carry_view(s.at(sitters[1]), spots[1]),
                "seated" | "talk" => sit_view,
                "call" | "beckon" => door_view,
                _ => wide,
            };
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            // The first picture taken can miss meshes spawned since the stage was ready.
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// The angle from `a` to `b` the short way round, `u` of the way.
fn lerp_angle(a: f32, b: f32, u: f64) -> f32 {
    let pi = std::f32::consts::PI;
    let mut d = b - a;
    while d > pi {
        d -= 2.0 * pi;
    }
    while d < -pi {
        d += 2.0 * pi;
    }
    a + d * (u.clamp(0.0, 1.0) as f32)
}

/// A rider and a horse on open ground: mounting from the left, walking, trotting (rising),
/// cantering round a bend, galloping, back to a walk and a halt, a whistle, the dismount.
/// The rider's root is put where a game puts it: the saddle's seat point (from the horse's
/// live body bone) less `RIDE_HIPS`, turned with the horse. `RIDE_OFF`: the rider placed the
/// same but with no riding cues (before this round); `RIDE_FILM`: frames at 30 fps;
/// `RIDE_ONLY=a,b`: only those stills.
fn riders(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::Animator;
    use engine_anim::build::humanoid::{
        DISMOUNT_SECS, MOUNT_SECS, MOUNT_SIDE, RIDE, RIDE_GAIT, RIDE_HIPS, RIDE_TURN, STIRRUPS,
    };
    use engine_world::animation::{AnimationTrigger, SkeletonPose};
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("RIDE_OFF").is_ok();
    let film = std::env::var("RIDE_FILM").is_ok();
    let only = std::env::var("RIDE_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    // A paddock: a track of beaten earth on the grass, a rail along one side.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([200.0, 0.01, 200.0], DVec3::new(0.0, 0.005, 0.0), 0x56603c),
            ([6.0, 0.02, 160.0], DVec3::new(0.0, 0.012, -60.0), 0x7a6a50),
        ],
    );
    for k in 0..40 {
        let z = 18.0 - 4.0 * k as f64;
        boxes(
            &mut s,
            DVec3::new(4.2, 0.0, z),
            0.0,
            false,
            &[
                ([0.12, 1.1, 0.12], DVec3::new(0.0, 0.55, 0.0), 0x6a5238),
                ([0.08, 0.1, 4.0], DVec3::new(0.0, 1.0, 2.0), 0x7a6040),
                ([0.08, 0.1, 4.0], DVec3::new(0.0, 0.55, 2.0), 0x7a6040),
            ],
        );
    }
    let withers = 1.6f32;
    let horse = s.person(
        DVec3::new(0.0, 0.0, 10.0),
        BodyRequest::new("horse").with_height(withers).with_seed(3),
    );
    let (path, rider_h) = &people[1];
    let scale = rider_h / 1.8;
    let rider = s.person(
        DVec3::new(-1.0, 0.0, 10.0),
        BodyRequest::human(1201)
            .with_model(path.clone())
            .with_height(*rider_h),
    );
    // Tack: a saddle (seat, pommel, cantle, flaps), stirrup leathers and irons, and reins.
    let part = |s: &mut Stage, shape: Shape, colour: u32| {
        let t = Transform::from_translation(DVec3::new(0.0, -50.0, 0.0));
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, StandardMaterial::hex(colour).with_roughness(0.6)),
            ))
            .id()
    };
    let cube = || Shape::Cuboid {
        size: [1.0, 1.0, 1.0],
    };
    let rod = || Shape::Cylinder {
        radius: 0.5,
        height: 1.0,
        segments: 8,
    };
    // (entity, offset in the saddle's frame, size)
    let leather = 0x3b2414;
    let saddle: Vec<(Entity, Vec3, Vec3)> = vec![
        (
            part(&mut s, cube(), leather),
            Vec3::new(0.0, -0.17, 0.02),
            Vec3::new(0.34, 0.06, 0.5),
        ),
        (
            part(&mut s, cube(), leather),
            Vec3::new(0.0, -0.12, -0.24),
            Vec3::new(0.3, 0.1, 0.08),
        ),
        (
            part(&mut s, cube(), leather),
            Vec3::new(0.0, -0.1, 0.27),
            Vec3::new(0.32, 0.14, 0.06),
        ),
        (
            part(&mut s, cube(), leather),
            Vec3::new(-0.2, -0.3, 0.0),
            Vec3::new(0.03, 0.3, 0.42),
        ),
        (
            part(&mut s, cube(), leather),
            Vec3::new(0.2, -0.3, 0.0),
            Vec3::new(0.03, 0.3, 0.42),
        ),
        (
            part(&mut s, cube(), 0x8a7a60),
            Vec3::new(0.0, -0.205, 0.02),
            Vec3::new(0.62, 0.02, 0.7),
        ),
    ];
    let irons = [
        part(&mut s, cube(), 0x8c8c90),
        part(&mut s, cube(), 0x8c8c90),
    ];
    let leathers = [part(&mut s, rod(), leather), part(&mut s, rod(), leather)];
    let reins = [part(&mut s, rod(), leather), part(&mut s, rod(), leather)];
    // The sun over the horse's left shoulder (the stage's lights its right).
    {
        let mut q = s
            .app
            .world
            .query_filtered::<&mut Transform, With<DirectionalLight>>();
        for mut tf in q.iter_mut(&mut s.app.world) {
            *tf = Transform::default().looking_at(DVec3::new(0.55, -0.7, 0.3), Vec3::Y);
        }
    }
    s.ready();
    engine_anim::horse_model::finish_loading(&mut s.app.world);
    s.run(0.2);
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    // The seat in the horse's model space at rest, and its body bone's rest.
    let (seat_rest, body_bone, body_rest) = {
        let a = s
            .app
            .world
            .get::<Animator>(horse)
            .expect("the horse's animator");
        let sk = &a.skeleton;
        let body = sk.index_of("body").expect("body bone");
        let neck = sk.index_of("neck_1").expect("neck bone");
        let (b, n) = (sk.rest_model[body], sk.rest_model[neck]);
        (
            Vec3::new(0.0, withers * 0.955 + 0.18, b.t.z + (n.t.z - b.t.z) * 0.42),
            body,
            b,
        )
    };
    println!("seat at rest {seat_rest} (body {})", body_rest.t);
    // (from s, speed m/s, turn deg/s left).
    let mount_at = 1.2;
    let dismount_at = 22.0;
    let whistle_at = 20.2;
    let plan: Vec<(f64, f64, f64)> = vec![
        (0.0, 0.0, 0.0),
        (3.0, 1.6, 0.0),
        (6.2, 3.6, 0.0),
        (9.4, 6.5, 0.0),
        (10.6, 6.5, 28.0),
        (13.4, 10.5, 0.0),
        (16.2, 3.6, 0.0),
        (17.4, 1.6, 0.0),
        (19.0, 0.0, 0.0),
    ];
    // ride_gait by speed: stand, walk 1.6, trot 3.6, canter 6.5, gallop 10.5.
    let gait_of = |v: f64| -> f32 {
        let marks = [0.0, 1.6, 3.6, 6.5, 10.5];
        for i in 0..4 {
            if v <= marks[i + 1] {
                return (i as f64 + (v - marks[i]) / (marks[i + 1] - marks[i])) as f32;
            }
        }
        4.0
    };
    let last = 24.6;
    let stills: Vec<(&str, f64)> = vec![
        ("before_mount", 0.9),
        ("mounting", mount_at + 0.4),
        ("swing", mount_at + 0.62),
        ("walk", 4.6),
        ("trot_up", 8.0),
        ("trot_side", 8.3),
        ("canter_turn", 11.6),
        ("gallop", 14.6),
        ("gallop_side", 15.0),
        ("whistle", whistle_at + 0.7),
        ("dismount", dismount_at + 0.4),
        ("landed", dismount_at + 1.4),
    ];
    let (mut heading, mut speed, mut turn_now) = (0.0f64, 0.0f64, 0.0f64);
    let mut cam = s.at(horse);
    let mut mounted = false;
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        let &(_, want, turn) = plan.iter().rev().find(|p| p.0 <= t).unwrap();
        speed += (want - speed) * (STEP / 0.7).min(1.0);
        turn_now += (turn - turn_now) * (STEP / 0.4).min(1.0);
        heading += f64::to_radians(turn_now) * STEP;
        let yaw = Quat::from_rotation_y(heading as f32);
        let ahead = DVec3::new(-heading.sin(), 0.0, -heading.cos());
        let right = DVec3::new(heading.cos(), 0.0, -heading.sin());
        {
            let mut tr = s.app.world.get_mut::<Transform>(horse).unwrap();
            tr.rotation = yaw;
            tr.translation += ahead * speed * STEP;
        }
        // The seat, moved with the horse's body bone as it last stood.
        let seat_model = {
            let a = s.app.world.get::<Animator>(horse).unwrap();
            let live = a.model.get(body_bone).copied().unwrap_or(body_rest);
            live.t + live.r * (body_rest.r.inverse() * (seat_rest - body_rest.t))
        };
        let horse_at = s.at(horse);
        let seat = horse_at + (yaw * seat_model).as_dvec3();
        if now(mount_at) {
            mounted = true;
            if !off {
                trigger(&mut s, rider, "mount");
            }
        }
        if now(dismount_at) && !off {
            trigger(&mut s, rider, "dismount");
        }
        if now(whistle_at) && !off {
            trigger(&mut s, rider, "whistle");
        }
        // Off the horse once the dismount has landed.
        if now(dismount_at + DISMOUNT_SECS as f64) {
            mounted = false;
        }
        let root = if mounted {
            seat - (yaw * RIDE_HIPS * scale).as_dvec3()
        } else {
            // Standing at the horse's left, by the saddle, facing its head.
            let mut p = seat - right * (MOUNT_SIDE * scale) as f64;
            p.y = 0.0;
            p
        };
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(rider).unwrap();
            tf.translation = root;
            tf.rotation = yaw;
        }
        if !off {
            let riding = t >= mount_at && t < dismount_at;
            set(&mut s, rider, RIDE, if riding { 1.0 } else { 0.0 });
            set(&mut s, rider, RIDE_GAIT, gait_of(speed));
            set(
                &mut s,
                rider,
                RIDE_TURN,
                // `turn_now` is degrees a second to the left; `ride_turn` is −1 for a left
                // turn.
                (-turn_now / 28.0).clamp(-1.0, 1.0) as f32,
            );
        }
        // The saddle on the horse's back, under the seat, turned with the body.
        let back = {
            let a = s.app.world.get::<Animator>(horse).unwrap();
            a.model
                .get(body_bone)
                .map_or(Quat::IDENTITY, |l| l.r * body_rest.r.inverse())
        };
        let frame = yaw * back;
        for &(e, at, size) in &saddle {
            let tf = &mut *s.app.world.get_mut::<Transform>(e).unwrap();
            tf.translation = seat + (frame * at).as_dvec3();
            tf.rotation = frame;
            tf.scale = size;
        }
        // Irons under the rider's stirrups (where the feet are kept), leathers up to the flap.
        let pose = s.app.world.get::<SkeletonPose>(rider).cloned();
        let rider_gt = *s.app.world.get::<GlobalTransform>(rider).unwrap();
        let bone_at = |name: &str| -> Option<DVec3> {
            let p = pose.as_ref()?;
            let i = p.index_of(name)?;
            Some(rider_gt.transform_point(p.bones[i].translation.as_dvec3()))
        };
        let rod_between = |s: &mut Stage, e: Entity, a: DVec3, b: DVec3, r: f32| {
            let d = (b - a).as_vec3();
            let tf = &mut *s.app.world.get_mut::<Transform>(e).unwrap();
            tf.translation = (a + b) * 0.5;
            tf.rotation = Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y));
            tf.scale = Vec3::new(r * 2.0, d.length().max(0.01), r * 2.0);
        };
        for k in 0..2 {
            let iron =
                seat + (yaw * ((STIRRUPS[k] - RIDE_HIPS) * scale + Vec3::Y * -0.06)).as_dvec3();
            {
                let tf = &mut *s.app.world.get_mut::<Transform>(irons[k]).unwrap();
                tf.translation = iron;
                tf.rotation = yaw;
                tf.scale = Vec3::new(0.11, 0.025, 0.07);
            }
            let side = if k == 0 { -1.0 } else { 1.0 };
            let flap = seat + (frame * Vec3::new(0.19 * side, -0.2, 0.02)).as_dvec3();
            rod_between(&mut s, leathers[k], flap, iron + DVec3::Y * 0.01, 0.012);
            // The reins from the fists to the bit, at the horse's mouth.
            let mouth = {
                let a = s.app.world.get::<Animator>(horse).unwrap();
                a.skeleton
                    .index_of("head")
                    .and_then(|h| a.model.get(h).copied())
            };
            let bit = mouth.map(|m| {
                // Below and ahead of the poll (the head bone), at the corner of the mouth.
                let off = Vec3::new(0.07 * side, -0.45, -0.15) * withers / 1.6;
                horse_at + (yaw * (m.t + m.r * off)).as_dvec3()
            });
            let fist = bone_at(["hand_l", "hand_r"][k]);
            // Taken up once astride, dropped as the dismount starts.
            let held = t > mount_at + 0.7 && t < dismount_at + 0.2;
            match (fist, bit, held) {
                (Some(a), Some(b), true) => rod_between(&mut s, reins[k], a, b, 0.008),
                _ => rod_between(
                    &mut s,
                    reins[k],
                    DVec3::new(0.0, -50.0, 0.0),
                    DVec3::new(0.0, -49.0, 0.0),
                    0.008,
                ),
            }
        }
        s.app.update();
        // Cameras: off the horse's right and a little ahead, following; side on; behind-left
        // for the mount.
        cam += (s.at(horse) - cam) * 0.5;
        let mid = cam + DVec3::Y * 1.2;
        // All on the horse's left, the mounting side, in the sun.
        let three_q = (mid + ahead * 4.6 - right * 4.0 + DVec3::Y * 0.6, mid);
        let side_on = (mid - right * 6.2 + ahead * 0.4, mid - DVec3::Y * 0.1);
        let near_left = (
            mid + ahead * 2.6 - right * 3.6 + DVec3::Y * 0.3,
            mid - right * 0.4,
        );
        let (eye, target) = if t < 3.4 || t > dismount_at - 0.6 {
            near_left
        } else if (7.4..9.4).contains(&t) || (14.4..16.0).contains(&t) {
            side_on
        } else {
            three_q
        };
        if film {
            if f % 2 == 0 {
                s.shoot(&out.join(format!("ride_{:03}.png", f / 2)), eye, target);
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "before_mount" | "mounting" | "swing" | "dismount" | "landed" | "whistle" => {
                    near_left
                }
                "trot_side" | "gallop_side" => side_on,
                _ => three_q,
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
    let _ = MOUNT_SECS;
}

/// Crafts out of doors along a street of workshops: a cooper hooping a cask, a tanner at the
/// fleshing beam, a net maker at a net on poles, a potter at the wheel and a spinner with
/// distaff and spindle (both seated), a boatwright planing a hull, a joiner sawing a plank,
/// and a ropemaker walking backward from the wheel paying out yarn; work set out, a piece
/// put by, work packed in. The props are laid out as the townsfolk module lays them.
/// `CRAFT_OFF`: the craft cues off (the cooper's hammer and the seats stay, as before this
/// round); `CRAFT_FILM`: frames at 30 fps; `CRAFT_ONLY=a,b`: only those stills.
fn crafts(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        DISTAFF_AT, HAMMER, MEND, PLANE, SAW, SCRAPE, SEAT_BACK, SEAT_HEIGHT, SIT, SPIN, THROW_POT,
        TWIST_ROPE,
    };
    use engine_world::animation::{AnimationTrigger, SkeletonPose};
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("CRAFT_OFF").is_ok();
    let film = std::env::var("CRAFT_FILM").is_ok();
    let only = std::env::var("CRAFT_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    // The street: workshop fronts along z = -6 facing +z.
    let wall = -6.0;
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([60.0, 0.01, 30.0], DVec3::new(0.0, 0.005, 0.0), 0x6a6250),
            ([40.0, 4.2, 0.6], DVec3::new(2.0, 2.1, wall - 0.3), 0x9a8a70),
        ],
    );
    // (craft, person, param, seated): one pitch every 3.6 m.
    let pitches: [(&str, usize, &str, bool); 7] = [
        ("cooper", 1, HAMMER, false),
        ("tanner", 3, SCRAPE, false),
        ("net", 0, MEND, false),
        ("potter", 2, THROW_POT, true),
        ("spinner", 10, SPIN, true),
        ("plane", 5, PLANE, false),
        ("saw", 6, SAW, false),
    ];
    let step = 3.6;
    let x0 = -12.0;
    let origin = |i: usize| DVec3::new(x0 + step * i as f64, 0.0, wall + 0.9);
    // The character frame (facing the street, +z): x right is world -x... turned half round.
    let w = |i: usize, c: Vec3| origin(i) + DVec3::new(-c.x as f64, c.y as f64, -c.z as f64);
    let mut parts: Vec<([f32; 3], DVec3, u32)> = Vec::new();
    let solid = |s: &mut Stage, shape: Shape, colour: u32, at: DVec3, rot: Quat| {
        let t = Transform::from_translation(at).with_rotation(rot);
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, StandardMaterial::hex(colour).with_roughness(0.85)),
        ));
    };
    let cyl = |r: f32, h: f32| Shape::Cylinder {
        radius: r,
        height: h,
        segments: 20,
    };
    let (wood, pale, iron, hide, clay, net, wool) = (
        0x6b5036, 0x9c7f58, 0x3a3a3c, 0xb08a5c, 0xa8603c, 0x3b4a40, 0xe6dcc4,
    );
    for (i, &(craft, _, _, seated)) in pitches.iter().enumerate() {
        let c = |x: f32, y: f32, z: f32| w(i, Vec3::new(x, y, z));
        match craft {
            "cooper" => {
                solid(
                    &mut s,
                    cyl(0.3, 0.78),
                    pale,
                    c(0.0, 0.39, -0.75),
                    Quat::IDENTITY,
                );
                for y in [0.12, 0.66] {
                    solid(
                        &mut s,
                        cyl(0.312, 0.05),
                        iron,
                        c(0.0, y, -0.75),
                        Quat::IDENTITY,
                    );
                }
                for k in 0..3 {
                    let at = c(-1.2 - 0.65 * k as f32, 0.3, 0.45);
                    let lying = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
                    solid(&mut s, cyl(0.3, 0.78), pale, at, lying);
                }
            }
            "tanner" => {
                let tilt = Quat::from_rotation_z(0.18);
                solid(
                    &mut s,
                    Shape::Cuboid {
                        size: [1.6, 0.16, 0.22],
                    },
                    wood,
                    c(0.0, 0.7, -0.75),
                    tilt,
                );
                solid(
                    &mut s,
                    Shape::Cuboid {
                        size: [1.0, 0.03, 0.5],
                    },
                    hide,
                    c(0.1, 0.8, -0.72),
                    tilt,
                );
                for a in [-0.6f32, 0.55] {
                    let hgt = 0.62 + 0.18 * a;
                    parts.push(([0.07, hgt, 0.07], c(a, hgt * 0.5, -0.75), wood));
                }
            }
            "net" => {
                for a in [-0.95f32, 0.95] {
                    parts.push(([0.06, 2.0, 0.06], c(a, 1.0, -0.75), wood));
                }
                parts.push(([1.95, 0.03, 0.03], c(0.0, 1.9, -0.75), 0xc8b088));
                for k in 0..9 {
                    let a = -0.8 + 0.2 * k as f32;
                    parts.push(([0.012, 1.5, 0.012], c(a, 1.13, -0.75), net));
                }
                for j in 0..8 {
                    let y = 0.42 + 0.2 * j as f32;
                    parts.push(([1.62, 0.012, 0.012], c(0.0, y, -0.75), net));
                }
            }
            "potter" => {
                use engine_anim::build::humanoid::{POT_AT as pot, POT_TALL};
                // The wheel head under the pot at knee height, on a post in front of the
                // knees.
                let head = pot.y - POT_TALL * 0.5;
                parts.push((
                    [0.12, head - 0.05, 0.12],
                    c(0.0, (head - 0.05) * 0.5, pot.z - 0.04),
                    wood,
                ));
                solid(
                    &mut s,
                    cyl(0.18, 0.05),
                    wood,
                    c(0.0, head - 0.025, pot.z),
                    Quat::IDENTITY,
                );
                solid(
                    &mut s,
                    cyl(0.1, POT_TALL),
                    clay,
                    c(0.0, pot.y, pot.z),
                    Quat::IDENTITY,
                );
                parts.push(([2.0, 0.05, 0.36], c(-1.9, 0.62, 0.5), wood));
                for k in 0..6 {
                    let r = if k % 2 == 0 { 0.11 } else { 0.08 };
                    let at = c(-1.2 - 0.26 * k as f32, 0.77, 0.5);
                    solid(&mut s, cyl(r, 0.24), clay, at, Quat::IDENTITY);
                }
            }
            "spinner" => {
                let fibre = engine_anim::build::humanoid::DISTAFF_AT;
                let foot = c(-0.44, 0.0, -0.18);
                let top = c(fibre.x - 0.04, fibre.y + 0.14, fibre.z - 0.04);
                let d = (top - foot).as_vec3();
                solid(
                    &mut s,
                    cyl(0.014, d.length()),
                    wood,
                    (foot + top) * 0.5,
                    Quat::from_rotation_arc(Vec3::Y, d.normalize()),
                );
                solid(
                    &mut s,
                    Shape::Sphere {
                        radius: 0.1,
                        segments: 12,
                    },
                    wool,
                    top - DVec3::Y * 0.04,
                    Quat::IDENTITY,
                );
                solid(
                    &mut s,
                    cyl(0.24, 0.28),
                    wood,
                    c(-1.0, 0.14, 0.4),
                    Quat::IDENTITY,
                );
            }
            "plane" => {
                for a in [-0.9f32, 0.9] {
                    parts.push(([0.08, 0.55, 0.6], c(a, 0.28, -0.85), wood));
                }
                // An upturned hull on the trestles, its near side's top where the plane runs.
                let top = engine_anim::build::humanoid::HULL_AT[0].y - 0.01;
                parts.push(([3.0, 0.3, 0.8], c(0.0, top - 0.15, -0.82), pale));
                parts.push(([3.1, 0.05, 0.06], c(0.0, top + 0.02, -0.92), 0x2a2018));
            }
            "saw" => {
                for a in [-0.7f32, 0.7] {
                    parts.push(([0.08, 0.6, 0.55], c(a, 0.3, -0.75), wood));
                }
                parts.push(([1.9, 0.06, 0.3], c(-0.1, 0.63, -0.75), pale));
                for k in 0..4 {
                    parts.push((
                        [1.6, 0.04, 0.26],
                        c(-1.5, 0.02 + 0.045 * k as f32, 0.45),
                        pale,
                    ));
                }
            }
            _ => {}
        }
        if seated {
            let seat = c(0.0, SEAT_HEIGHT, SEAT_BACK);
            solid(
                &mut s,
                cyl(0.17, 0.04),
                wood,
                seat - DVec3::Y * 0.02,
                Quat::IDENTITY,
            );
            for (dx, dz) in [(-0.1f32, -0.1f32), (0.1, -0.1), (0.0, 0.12)] {
                parts.push((
                    [0.035, SEAT_HEIGHT - 0.04, 0.035],
                    c(dx, (SEAT_HEIGHT - 0.04) * 0.5, SEAT_BACK + dz),
                    wood,
                ));
            }
        }
    }
    // The ropewalk past the last pitch: the wheel on its post by a door.
    let wheel = DVec3::new(x0 + step * 7.0 + 0.4, 0.0, wall + 1.25);
    parts.push(([0.12, 1.2, 0.12], wheel + DVec3::Y * 0.6, wood));
    solid(
        &mut s,
        cyl(0.42, 0.05),
        wood,
        wheel + DVec3::new(-0.08, 1.05, 0.0),
        Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
    );
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(1300 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let facing_street = std::f32::consts::PI;
    let crafters: Vec<Entity> = pitches
        .iter()
        .enumerate()
        .map(|(i, p)| spawn(&mut s, p.1, origin(i), facing_street))
        .collect();
    // The ropemaker faces the wheel (along -x) and walks backward along +x.
    let rope_from = wheel + DVec3::new(1.4, 0.0, 0.0);
    let roper = spawn(&mut s, 8, rope_from, -std::f32::consts::FRAC_PI_2);
    let rod = |s: &mut Stage, colour: u32| {
        let t = Transform::from_translation(DVec3::new(0.0, -50.0, 0.0));
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(
                    Shape::Cylinder {
                        radius: 0.5,
                        height: 1.0,
                        segments: 6,
                    },
                    StandardMaterial::hex(colour).with_roughness(1.0),
                ),
            ))
            .id()
    };
    let yarn = rod(&mut s, 0xc8b088);
    let thread = [rod(&mut s, wool), rod(&mut s, wool)];
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let bone_at = |s: &Stage, e: Entity, name: &str| -> Option<DVec3> {
        let p = s.app.world.get::<SkeletonPose>(e)?;
        let gt = s.app.world.get::<GlobalTransform>(e)?;
        let i = p.index_of(name)?;
        Some(gt.transform_point(p.bones[i].translation.as_dvec3()))
    };
    let rod_between = |s: &mut Stage, e: Entity, a: DVec3, b: DVec3, r: f32| {
        let d = (b - a).as_vec3();
        let tf = &mut *s.app.world.get_mut::<Transform>(e).unwrap();
        tf.translation = (a + b) * 0.5;
        tf.rotation = Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y));
        tf.scale = Vec3::new(r * 2.0, d.length().max(0.01), r * 2.0);
    };
    let work_from = 2.6;
    let set_out_at = 0.4;
    let aside_at = 13.0;
    let pack_at = 18.0;
    let rope_walk = (3.0, 22.0);
    let last = 22.5;
    // A close view of each pitch from the street, off its right; the street from across.
    let close = |i: usize| -> (DVec3, DVec3) {
        let o = origin(i);
        let look = o + DVec3::new(0.0, 0.95, 0.45);
        // Over the hull at the boatwright's: from higher, so it does not hide the hands.
        let from = if i == 5 {
            DVec3::new(-0.9, 1.9, 2.0)
        } else {
            DVec3::new(-1.7, 0.55, 2.4)
        };
        (look + from, look)
    };
    let wide = (
        DVec3::new(x0 + step * 3.0, 3.2, 9.5),
        DVec3::new(x0 + step * 3.0, 0.9, wall + 1.0),
    );
    let stills: Vec<(&str, f64, Option<usize>)> = vec![
        ("set_out", set_out_at + 0.9, Some(6)),
        ("cooper", 6.0, Some(0)),
        ("tanner", 6.4, Some(1)),
        ("tanner_push", 7.35, Some(1)),
        ("net", 6.8, Some(2)),
        ("potter", 7.2, Some(3)),
        ("spinner", 7.6, Some(4)),
        ("plane", 8.0, Some(5)),
        ("saw", 8.4, Some(6)),
        ("rope", 10.0, None),
        ("street", 9.0, None),
        ("set_aside", aside_at + 1.9, Some(2)),
        ("pack_in", pack_at + 0.9, Some(6)),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        for (i, &(_, _, param, seated)) in pitches.iter().enumerate() {
            let e = crafters[i];
            if seated {
                set(&mut s, e, SIT, 1.0);
            }
            let working = t >= work_from
                && !(i == 2 && (aside_at..aside_at + 3.2).contains(&t))
                && !(i == 6 && t >= pack_at - 0.5);
            if param == HAMMER || !off {
                set(&mut s, e, param, if working { 1.0 } else { 0.0 });
            }
        }
        if !off {
            if now(set_out_at) {
                trigger(&mut s, crafters[6], "set_out");
                trigger(&mut s, crafters[0], "set_out");
            }
            if now(aside_at) {
                trigger(&mut s, crafters[2], "set_aside");
            }
            if now(pack_at) {
                trigger(&mut s, crafters[6], "pack_in");
            }
        }
        // The ropemaker backs away from the wheel, paying out the yarn.
        let back = ((t - rope_walk.0).max(0.0) * 0.35).min((rope_walk.1 - rope_walk.0) * 0.35);
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(roper).unwrap();
            tf.translation = rope_from + DVec3::new(back, 0.0, 0.0);
        }
        if !off {
            set(
                &mut s,
                roper,
                TWIST_ROPE,
                if t >= rope_walk.0 - 0.5 { 1.0 } else { 0.0 },
            );
        }
        s.app.update();
        // The yarn from the wheel's hook to the leading hand, and the spinner's thread from
        // the wool down through the hands.
        let hook = wheel + DVec3::new(-0.1, 1.04, 0.0);
        if let Some(h) = bone_at(&s, roper, "hand_l") {
            rod_between(&mut s, yarn, hook, h, 0.008);
        }
        let spinner = crafters[4];
        let wool_top = w(4, DISTAFF_AT + Vec3::new(-0.04, 0.1, -0.04));
        if let (Some(l), Some(r)) = (
            bone_at(&s, spinner, "hand_l"),
            bone_at(&s, spinner, "hand_r"),
        ) {
            rod_between(&mut s, thread[0], wool_top, l, 0.003);
            rod_between(&mut s, thread[1], l, r, 0.003);
        }
        let roper_at = s.at(roper);
        let rope_view = (
            roper_at + DVec3::new(-1.6, 1.5, 3.0),
            roper_at + DVec3::new(-0.8, 1.0, 0.0),
        );
        if film {
            if f % 2 == 0 {
                // Along the street pitch by pitch, then the ropewalk.
                let span = 16.0;
                let u = (t / span).min(1.0);
                let (eye, target) = if t < span {
                    let x = x0 - 1.0 + (step * 6.0 + 2.0) * u;
                    (
                        DVec3::new(x - 1.2, 1.7, wall + 4.4),
                        DVec3::new(x, 0.9, wall + 1.0),
                    )
                } else {
                    rope_view
                };
                s.shoot(&out.join(format!("craft_{:03}.png", f / 2)), eye, target);
            }
            continue;
        }
        for &(name, at, pitch) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match (name, pitch) {
                ("street", _) => wide,
                ("rope", _) => rope_view,
                (_, Some(i)) => close(i),
                _ => wide,
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Limewashing a house front: a householder carries the bucket out, sets it down, draws the
/// brush and works it up and down the wall from the knees to over the head, stepping slowly
/// along, dips it in the bucket, and takes the bucket in again; a neighbour limewashes on
/// with the bucket to the left, and someone carries a bucket by. The fresh lime grows behind
/// the brush as the townsfolk module would draw it.
/// `LIME_OFF`: the cues off (the same steps and props, as before this round); `LIME_FILM`:
/// frames at 30 fps; `LIME_ONLY=a,b`: only those stills.
fn limewash(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BUCKET_AT, BUCKET_DOWN_AT, BUCKET_UP_AT, CARRY_BUCKET, DIP_BUCKET_AT, LIMEWASH,
        PAIL_HEIGHT, PAIL_RADIUS, WALL_OUT,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("LIME_OFF").is_ok();
    let film = std::env::var("LIME_FILM").is_ok();
    let only = std::env::var("LIME_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    // The house fronts along z = -6, facing +z: old dingy limewash over the stone.
    let wall = -6.0;
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([60.0, 0.01, 30.0], DVec3::new(0.0, 0.005, 0.0), 0x6a6250),
            ([30.0, 3.2, 0.6], DVec3::new(0.0, 1.6, wall - 0.3), 0xa89c86),
            (
                [30.0, 0.35, 0.64],
                DVec3::new(0.0, 0.175, wall - 0.3),
                0x6e655a,
            ),
            (
                [30.0, 0.3, 1.2],
                DVec3::new(0.0, 3.35, wall - 0.1),
                0x5a4030,
            ),
        ],
    );
    let x_a = -1.0;
    let x_b = 3.2;
    let out_z = wall + WALL_OUT as f64;
    let solid = |s: &mut Stage, shape: Shape, colour: u32, at: DVec3| {
        let t = Transform::from_translation(at);
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, StandardMaterial::hex(colour).with_roughness(0.85)),
            ))
            .id()
    };
    let cyl = |r: f32, h: f32| Shape::Cylinder {
        radius: r,
        height: h,
        segments: 20,
    };
    let (oak, lime) = (0x86663f, 0xf2eee4);
    // A bucket standing on the ground (body and lime), moved into place when it is down.
    let bucket = |s: &mut Stage, foot: DVec3| -> [Entity; 2] {
        [
            solid(
                s,
                cyl(PAIL_RADIUS, PAIL_HEIGHT),
                oak,
                foot + DVec3::Y * (PAIL_HEIGHT as f64 * 0.5),
            ),
            solid(
                s,
                cyl(PAIL_RADIUS - 0.012, 0.01),
                lime,
                foot + DVec3::Y * (PAIL_HEIGHT as f64 - 0.04),
            ),
        ]
    };
    let hidden = DVec3::new(0.0, -50.0, 0.0);
    let bucket_a = bucket(&mut s, hidden);
    let place = |s: &mut Stage, b: [Entity; 2], foot: DVec3| {
        s.app.world.get_mut::<Transform>(b[0]).unwrap().translation =
            foot + DVec3::Y * (PAIL_HEIGHT as f64 * 0.5);
        s.app.world.get_mut::<Transform>(b[1]).unwrap().translation =
            foot + DVec3::Y * (PAIL_HEIGHT as f64 - 0.04);
    };
    // The neighbour's bucket on its left; its wall already half done.
    let foot_b = DVec3::new(
        x_b - DIP_BUCKET_AT.x as f64,
        0.0,
        out_z + DIP_BUCKET_AT.z as f64,
    );
    bucket(&mut s, foot_b);
    // The fresh lime: a sheet on the wall from its left edge (moved as the brush goes) to the
    // right end of the stretch done.
    let fresh = |s: &mut Stage, colour: u32| {
        solid(
            s,
            Shape::Cuboid {
                size: [1.0, 1.0, 0.01],
            },
            colour,
            hidden,
        )
    };
    let fresh_a = fresh(&mut s, lime);
    let fresh_b = fresh(&mut s, lime);
    let sheet = |s: &mut Stage, e: Entity, left: f64, right: f64| {
        let tf = &mut *s.app.world.get_mut::<Transform>(e).unwrap();
        tf.translation = DVec3::new((left + right) * 0.5, 1.4, wall + 0.006);
        tf.scale = Vec3::new((right - left).max(0.01) as f32, 2.0, 1.0);
    };
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(1400 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let to_street = std::f32::consts::PI;
    let door_a = DVec3::new(x_a, 0.0, out_z + 2.6);
    let at_wall_a = DVec3::new(x_a, 0.0, out_z);
    let a = spawn(&mut s, 4, door_a, 0.0);
    let b = spawn(&mut s, 1, DVec3::new(x_b, 0.0, out_z), 0.0);
    let carrier_from = DVec3::new(9.0, 0.0, wall + 2.8);
    let carrier_to = DVec3::new(-9.0, 0.0, wall + 2.8);
    let c = spawn(&mut s, 6, carrier_from, -std::f32::consts::FRAC_PI_2);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let smooth = |t: f64, a: f64, b: f64| {
        let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    // A's day: out with the bucket, set down, the strokes stepping left, a dip, more strokes
    // stepping back, the bucket taken up and in.
    let set_down_at = 3.0;
    let wash_from = set_down_at + 2.0;
    let step_left = (5.6, 10.4);
    let dip_at = 10.8;
    let step_back = (16.4, 18.4);
    let take_up_at = 18.8;
    let away = (21.0, 24.0);
    let dip_b_at = 8.0;
    let last = 24.5;
    let step = 0.25;
    let a_at = |t: f64| -> (DVec3, f32) {
        if t < set_down_at {
            (
                door_a.lerp(at_wall_a, smooth(t, 0.2, set_down_at - 0.1)),
                0.0,
            )
        } else if t < away.0 {
            let left = step * smooth(t, step_left.0, step_left.1)
                - step * smooth(t, step_back.0, step_back.1);
            (at_wall_a - DVec3::X * left, 0.0)
        } else {
            let u = smooth(t, away.0, away.1);
            (at_wall_a.lerp(door_a + DVec3::Z * 1.0, u), to_street)
        }
    };
    let bucket_foot = at_wall_a + BUCKET_AT.as_dvec3();
    let mut edge_a = x_a + 0.9;
    let edge_b = x_b - 0.2;
    sheet(&mut s, fresh_b, edge_b, x_b + 2.2);
    let close_a = |p: DVec3| {
        (
            p + DVec3::new(2.3, 1.5, 1.5),
            p + DVec3::new(0.0, 1.3, -0.4),
        )
    };
    let low_a = |p: DVec3| {
        (
            p + DVec3::new(1.6, 1.15, 2.0),
            p + DVec3::new(0.15, 0.75, -0.2),
        )
    };
    let side_a = |p: DVec3| {
        (
            p + DVec3::new(2.6, 1.3, 0.2),
            p + DVec3::new(0.0, 1.2, -0.3),
        )
    };
    let close_b = (
        DVec3::new(x_b - 1.7, 1.2, out_z + 2.1),
        DVec3::new(x_b - 0.2, 0.75, out_z - 0.2),
    );
    let wide = (
        DVec3::new(x_a + 2.0, 2.4, wall + 8.0),
        DVec3::new(x_a + 2.0, 1.2, wall + 0.6),
    );
    // (name, time, view: 0 close, 1 low, 2 side, 3 the neighbour, 4 wide, 5 the carrier)
    let stills: Vec<(&str, f64, u8)> = vec![
        ("carry", 1.6, 2),
        ("set_down", set_down_at + 0.75, 1),
        ("brush_out", set_down_at + 1.5, 0),
        ("s1", 5.8, 0),
        ("s2", 6.6, 0),
        ("s3", 7.4, 0),
        ("s4", 8.2, 0),
        ("s5", 9.0, 0),
        ("s6", 9.8, 0),
        ("s7", 10.5, 0),
        ("s1_side", 5.8, 2),
        ("s4_side", 8.2, 2),
        ("s6_side", 9.8, 2),
        ("dip", dip_at + 0.8, 1),
        ("wipe", dip_at + 1.25, 1),
        ("dip_left", dip_b_at + 0.8, 3),
        ("take_up", take_up_at + 0.5, 1),
        ("lifted", take_up_at + 1.7, 1),
        ("walk_in", 22.6, 2),
        ("street", 14.0, 4),
        ("carrier", 6.0, 5),
        ("b1", 3.0, 6),
        ("b2", 5.0, 6),
        ("b3", 12.0, 6),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        let (pa, yaw_a) = a_at(t);
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(a).unwrap();
            tf.translation = pa;
            tf.rotation = Quat::from_rotation_y(yaw_a);
        }
        let pc = carrier_from.lerp(carrier_to, (t / 16.0).min(1.0));
        s.app.world.get_mut::<Transform>(c).unwrap().translation = pc;
        // The bucket on the ground from the set-down to the take-up (the game's).
        if now(set_down_at + BUCKET_DOWN_AT as f64) {
            place(&mut s, bucket_a, bucket_foot);
        }
        if now(take_up_at + BUCKET_UP_AT as f64) {
            place(&mut s, bucket_a, hidden);
        }
        // The fresh lime follows the brush leftward.
        if t >= wash_from && t < take_up_at {
            edge_a = edge_a.min(pa.x + 0.12);
        }
        sheet(&mut s, fresh_a, edge_a, x_a + 2.2);
        if !off {
            let carrying = t < set_down_at || t >= take_up_at;
            set(&mut s, a, CARRY_BUCKET, if carrying { 1.0 } else { 0.0 });
            let washing = t >= wash_from && t < step_back.1 && !(dip_at..dip_at + 2.2).contains(&t);
            set(&mut s, a, LIMEWASH, if washing { 1.0 } else { 0.0 });
            let washing_b = !(dip_b_at..dip_b_at + 2.2).contains(&t);
            set(&mut s, b, LIMEWASH, if washing_b { 1.0 } else { 0.0 });
            set(&mut s, c, CARRY_BUCKET, 1.0);
            if now(set_down_at) {
                trigger(&mut s, a, "set_down_bucket");
            }
            if now(dip_at) {
                trigger(&mut s, a, "dip_brush");
            }
            if now(take_up_at) {
                trigger(&mut s, a, "take_up_bucket");
            }
            if now(dip_b_at) {
                trigger(&mut s, b, "dip_brush_left");
            }
        }
        s.app.update();
        if film {
            if f % 2 == 0 {
                let (eye, target) = (
                    DVec3::new(pa.x + 1.9, 1.55, out_z + 3.0),
                    DVec3::new(pa.x + 0.1, 1.15, out_z - 0.3),
                );
                s.shoot(&out.join(format!("lime_{:03}.png", f / 2)), eye, target);
            }
            continue;
        }
        for &(name, at, view) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match view {
                0 => close_a(pa),
                1 => low_a(pa),
                2 => side_a(pa),
                3 => close_b,
                6 => (
                    DVec3::new(x_b - 2.2, 1.5, out_z + 1.6),
                    DVec3::new(x_b, 1.3, out_z - 0.4),
                ),
                5 => (
                    pc + DVec3::new(-1.0, 1.4, 3.0),
                    pc + DVec3::new(0.0, 0.9, 0.0),
                ),
                _ => wide,
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Out in the wilds: a hunter walks up a deer's trail, kneels to read a print and points the
/// way it went, follows it to the kill, kneels and skins it, rolls up the hide, takes it on
/// his shoulder and walks off; at the camp fire a woman warms her hands and yawns, and a man
/// comes in shivering from the cold and warms himself.
/// `HUNT_OFF`: the cues off (the same walks and props, as before this round); `HUNT_FILM`:
/// frames at 30 fps; `HUNT_ONLY=a,b`: only those stills.
fn hunt(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        CARCASS_AHEAD, CARRY_HIDE, CHILL, FIRE_AHEAD, SKIN, STUDY_TRACK_SECS, TAKE_HIDE_SECS,
        TRACK_AT, WARM_HANDS,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("HUNT_OFF").is_ok();
    let film = std::env::var("HUNT_FILM").is_ok();
    let only = std::env::var("HUNT_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    // A clearing: the forest floor, a few trunks at its edge.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[([60.0, 0.01, 60.0], DVec3::new(0.0, 0.005, 0.0), 0x4d5233)],
    );
    let solid = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, material),
            ))
            .id()
    };
    let cyl = |r: f32, h: f32| Shape::Cylinder {
        radius: r,
        height: h,
        segments: 16,
    };
    let bark = || StandardMaterial::hex(0x4a3a2c).with_roughness(0.95);
    for (x, z, r) in [
        (-4.5, -6.0, 0.22),
        (-1.5, -8.0, 0.3),
        (2.0, -7.0, 0.18),
        (5.5, -5.5, 0.26),
        (-7.0, -2.0, 0.24),
        (8.0, -1.0, 0.2),
    ] {
        solid(
            &mut s,
            cyl(r, 8.0),
            bark(),
            Transform::from_translation(DVec3::new(x, 4.0, z)),
        );
    }
    // The camp fire: a ring of stones, crossed logs, flames and their light.
    let fire = DVec3::new(2.8, 0.0, -0.6);
    for i in 0..9 {
        let a = i as f64 / 9.0 * std::f64::consts::TAU;
        solid(
            &mut s,
            Shape::Sphere {
                radius: 0.09,
                segments: 10,
            },
            StandardMaterial::hex(0x6d6a63).with_roughness(0.9),
            Transform::from_translation(fire + DVec3::new(a.cos() * 0.36, 0.05, a.sin() * 0.36)),
        );
    }
    for i in 0..3 {
        let yaw = i as f32 * 1.05;
        solid(
            &mut s,
            cyl(0.045, 0.6),
            bark(),
            Transform::from_translation(fire + DVec3::Y * 0.08)
                .with_rotation(Quat::from_rotation_y(yaw) * Quat::from_rotation_x(1.35)),
        );
    }
    for (dx, dz, h, r) in [
        (0.0, 0.0, 0.42, 0.12),
        (0.07, 0.05, 0.3, 0.08),
        (-0.06, -0.04, 0.26, 0.08),
    ] {
        solid(
            &mut s,
            Shape::Cone {
                radius: r,
                height: h,
                segments: 12,
            },
            StandardMaterial::hex(0xffb347).with_emissive([1.0, 0.55, 0.15], 12.0),
            Transform::from_translation(fire + DVec3::new(dx, 0.1 + h as f64 * 0.5, dz)),
        );
    }
    let glow = Transform::from_translation(fire + DVec3::Y * 0.45);
    s.app.world.spawn((
        glow,
        GlobalTransform::from(glow),
        PointLight {
            color: [1.0, 0.62, 0.3],
            intensity_lm: 2500.0,
            range: 12.0,
            radius: 0.1,
        },
    ));
    // The hunter's trail up the clearing toward -z, a print every stride, and the deer down
    // at its end lying across the way.
    let start = DVec3::new(0.0, 0.0, 4.2);
    let read_at = DVec3::new(0.0, 0.0, 1.6);
    let skin_at = DVec3::new(0.05, 0.0, -2.0);
    let first_print = read_at + TRACK_AT.as_dvec3();
    for i in 0..9 {
        let z = first_print.z + 0.2 - i as f64 * 0.42;
        let x = first_print.x - 0.02 * i as f64 + if i % 2 == 0 { 0.0 } else { -0.12 };
        solid(
            &mut s,
            cyl(0.035, 0.004),
            StandardMaterial::hex(0x2a2a1c).with_roughness(1.0),
            Transform::from_translation(DVec3::new(x, 0.012, z))
                .with_scale(Vec3::new(1.0, 1.0, 1.5)),
        );
    }
    // Its middle before the skinner (the body's root is at its shoulders).
    let deer_at = skin_at + DVec3::new(-0.6, 0.0, -(CARCASS_AHEAD as f64) - 0.32);
    let deer_yaw = std::env::var("HUNT_DEER_YAW")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(90.0);
    let deer = {
        let t = Transform::from_translation(deer_at)
            .with_rotation(Quat::from_rotation_y(deer_yaw.to_radians()));
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                BodyRequest::new("deer").with_seed(4),
                AnimationParams::default(),
            ))
            .id()
    };
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(1500 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let half_pi = std::f32::consts::FRAC_PI_2;
    let hunter = spawn(&mut s, 3, start, 0.0);
    let warm_at = fire + DVec3::new(0.0, 0.0, FIRE_AHEAD as f64);
    let warmer = spawn(&mut s, 0, warm_at, 0.0);
    let cold_to = fire + DVec3::new(FIRE_AHEAD as f64, 0.0, 0.0);
    let cold_from = cold_to + DVec3::new(6.0, 0.0, 1.5);
    let cold = spawn(&mut s, 5, cold_from, half_pi);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let smooth = |t: f64, a: f64, b: f64| {
        let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    // The hunter's day: up the trail, a print read, on to the kill, skinned, the hide taken
    // up and carried off toward the fire.
    let track_at = 2.6;
    let on_from = track_at + STUDY_TRACK_SECS as f64 + 0.1;
    let kneel_at = on_from + 3.4;
    let take_at = kneel_at + 7.6;
    let away = (
        take_at + TAKE_HIDE_SECS as f64 + 0.3,
        take_at + TAKE_HIDE_SECS as f64 + 4.3,
    );
    let last = away.1 + 0.5;
    // Off past the fire, behind the warmers.
    let leave_to = skin_at + DVec3::new(4.6, 0.0, -2.2);
    let leave_yaw = (-(leave_to.x - skin_at.x)).atan2(-(leave_to.z - skin_at.z)) as f32;
    let hunter_at = |t: f64| -> (DVec3, f32) {
        if t < on_from {
            (start.lerp(read_at, smooth(t, 0.2, track_at - 0.1)), 0.0)
        } else if t < away.0 {
            (
                read_at.lerp(skin_at, smooth(t, on_from, kneel_at - 0.2)),
                0.0,
            )
        } else {
            let u = smooth(t, away.0, away.1);
            // Turned to the right and away.
            let yaw = leave_yaw * smooth(t, away.0, away.0 + 0.8) as f32;
            (skin_at.lerp(leave_to, u), yaw)
        }
    };
    let yawns = [5.0, 15.5];
    let cold_in = (0.5, 7.0);
    // From the right; `high` for someone standing.
    let side = |p: DVec3, yaw: f32, high: f32| {
        let r = Quat::from_rotation_y(yaw);
        let off = r * Vec3::new(2.5, 1.25 + 0.2 * high, 0.3);
        (
            p + off.as_dvec3(),
            p + (r * Vec3::new(0.0, 0.7 + 0.35 * high, -0.35)).as_dvec3(),
        )
    };
    let front = |p: DVec3, yaw: f32| {
        let r = Quat::from_rotation_y(yaw);
        (
            p + (r * Vec3::new(1.6, 1.25, -1.9)).as_dvec3(),
            p + (r * Vec3::new(0.0, 0.55, -0.25)).as_dvec3(),
        )
    };
    let close = |p: DVec3, yaw: f32| {
        let r = Quat::from_rotation_y(yaw);
        (
            p + (r * Vec3::new(-1.3, 1.6, -1.8)).as_dvec3(),
            p + (r * Vec3::new(0.0, 1.15, -0.2)).as_dvec3(),
        )
    };
    let wide = (DVec3::new(-2.6, 2.6, 6.5), DVec3::new(1.0, 0.6, -1.0));
    // (name, time, who: 0 hunter, 1 warmer, 2 the cold man, 3 wide, view: 0 side, 1 front,
    // 2 close)
    let stills: Vec<(&str, f64, u8, u8)> = vec![
        ("walk_in", 1.4, 0, 0),
        ("track_down", track_at + 0.95, 0, 0),
        ("track_touch", track_at + 1.6, 0, 1),
        ("track_touch_side", track_at + 1.6, 0, 0),
        ("track_point", track_at + 3.0, 0, 1),
        ("track_point_side", track_at + 3.0, 0, 0),
        ("skin_down", kneel_at + 0.4, 0, 0),
        ("skin_1", kneel_at + 1.5, 0, 1),
        ("skin_2", kneel_at + 2.75, 0, 1),
        ("skin_3", kneel_at + 4.0, 0, 0),
        ("skin_4", kneel_at + 5.25, 0, 1),
        ("roll", take_at + 0.6, 0, 1),
        ("hide_up", take_at + 1.6, 0, 0),
        ("standing", take_at + 2.6, 0, 2),
        ("carry_away", away.0 + 2.2, 0, 2),
        ("warm_1", 3.0, 1, 2),
        ("warm_2", 9.6, 1, 2),
        ("warm_side", 9.6, 1, 0),
        ("yawn", yawns[0] + 1.3, 1, 2),
        ("shiver", 3.5, 2, 2),
        ("shiver_side", 4.5, 2, 0),
        ("warmed", 10.0, 2, 2),
        ("camp", 13.0, 3, 0),
        ("camp_2", kneel_at + 2.0, 3, 0),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        let (ph, yaw_h) = hunter_at(t);
        {
            let tf = &mut *s.app.world.get_mut::<Transform>(hunter).unwrap();
            tf.translation = ph;
            tf.rotation = Quat::from_rotation_y(yaw_h);
        }
        let pc = cold_from.lerp(cold_to, smooth(t, cold_in.0, cold_in.1));
        s.app.world.get_mut::<Transform>(cold).unwrap().translation = pc;
        set(&mut s, deer, "downed", 1.0);
        if !off {
            let skinning = t >= kneel_at && t < take_at;
            set(&mut s, hunter, SKIN, if skinning { 1.0 } else { 0.0 });
            set(
                &mut s,
                hunter,
                CARRY_HIDE,
                if t >= take_at { 1.0 } else { 0.0 },
            );
            if now(track_at) {
                trigger(&mut s, hunter, "study_track");
            }
            if now(take_at) {
                trigger(&mut s, hunter, "take_hide");
            }
            set(&mut s, warmer, WARM_HANDS, 1.0);
            for &y in &yawns {
                if now(y) {
                    trigger(&mut s, warmer, "yawn");
                }
            }
            let at_fire = t >= cold_in.1;
            set(&mut s, cold, CHILL, if at_fire { 0.0 } else { 1.0 });
            set(&mut s, cold, WARM_HANDS, if at_fire { 1.0 } else { 0.0 });
        }
        s.app.update();
        if film {
            if f % 2 == 0 {
                let (eye, target) = (
                    ph + DVec3::new(2.6, 1.5, 1.8),
                    ph + DVec3::new(0.2, 0.7, -0.5),
                );
                s.shoot(&out.join(format!("hunt_{:03}.png", f / 2)), eye, target);
            }
            continue;
        }
        for &(name, at, who, view) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (p, yaw) = match who {
                0 => (ph, yaw_h),
                1 => (warm_at, 0.0),
                _ => (pc, half_pi),
            };
            let (eye, target) = match (who, view) {
                (3, _) => wide,
                // Across the fire, the cold man warming on her left.
                (1, 2) => (
                    p + DVec3::new(-0.6, 1.5, -2.7),
                    p + DVec3::new(0.35, 1.0, -0.4),
                ),
                (0, 0) => side(p, yaw, 0.0),
                (_, 0) => side(p, yaw, 1.0),
                (_, 1) => front(p, yaw),
                _ => close(p, yaw),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Tending hurts and gear in a healer's yard: two people splint a leg each (the right, then
/// the left), the healer lays her hands over a patient twice, and someone hones a blade on a
/// whetstone. `TEND_OFF`: the cues off (the same people and splints, as before this round);
/// `TEND_FILM`: frames at 30 fps; `TEND_ONLY=a,b`: only those stills.
fn tend(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{PATIENT_AHEAD, SPLINT_SET_AT};
    use engine_anim::tend::SPLINT_SIDE;
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("TEND_OFF").is_ok();
    let film = std::env::var("TEND_FILM").is_ok();
    let only = std::env::var("TEND_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    // A packed-earth yard before a whitewashed wall, a bench along it.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([40.0, 0.01, 30.0], DVec3::new(0.0, 0.005, 0.0), 0x7a6a52),
            ([20.0, 3.0, 0.5], DVec3::new(0.0, 1.5, -4.0), 0xd8d2c2),
            ([3.0, 0.45, 0.4], DVec3::new(-1.0, 0.225, -3.4), 0x6b4f33),
        ],
    );
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(1600 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let at_r = DVec3::new(-4.5, 0.0, 0.0);
    let at_l = DVec3::new(-1.6, 0.0, 0.0);
    let healer_at = DVec3::new(1.4, 0.0, -0.2);
    let patient_at = healer_at - DVec3::Z * PATIENT_AHEAD as f64;
    let whet_at = DVec3::new(3.6, 0.0, 0.6);
    let splint_r = spawn(&mut s, 3, at_r, 0.0);
    let splint_l = spawn(&mut s, 1, at_l, 0.0);
    let healer = spawn(&mut s, 0, healer_at, 0.0);
    let patient = spawn(&mut s, 5, patient_at, std::f32::consts::PI);
    let honer = spawn(&mut s, 6, whet_at, 0.0);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let (splint_r_at, splint_l_at) = (1.5, 2.2);
    let lays = [3.0, 7.5];
    let whets = [1.0, 5.6];
    let last = 10.5;
    let front = |p: DVec3, side: f64| {
        (
            p + DVec3::new(1.5 * side, 1.05, -1.6),
            p + DVec3::new(0.12 * side, 0.5, -0.25),
        )
    };
    let side_on = |p: DVec3, side: f64| {
        (
            p + DVec3::new(2.3 * side, 1.0, -0.2),
            p + DVec3::new(0.0, 0.6, -0.25),
        )
    };
    let lay_view = (
        healer_at + DVec3::new(2.3, 1.55, -0.4),
        healer_at + DVec3::new(0.0, 1.2, -0.4),
    );
    let lay_front = (
        healer_at + DVec3::new(-1.3, 1.6, 0.9),
        healer_at + DVec3::new(0.1, 1.25, -0.5),
    );
    let whet_view = (
        whet_at + DVec3::new(0.5, 1.5, -1.5),
        whet_at + DVec3::new(0.05, 1.05, -0.25),
    );
    let whet_side = (
        whet_at + DVec3::new(1.9, 1.4, -0.6),
        whet_at + DVec3::new(0.0, 1.05, -0.25),
    );
    let wide = (DVec3::new(-0.5, 3.0, 9.5), DVec3::new(-0.5, 0.8, -0.8));
    // (name, time, view: 0 right splint front, 1 its side, 2 left splint front, 3 its side,
    // 4 healer side, 5 healer front, 6 whet front, 7 whet side, 8 wide)
    let stills: Vec<(&str, f64, u8)> = vec![
        ("splint_down", splint_r_at + 0.9, 0),
        ("splint_wrap", splint_r_at + 1.6, 0),
        ("splint_wrap_side", splint_r_at + 1.6, 1),
        ("splint_pull", splint_r_at + 2.75, 0),
        ("splint_pat", splint_r_at + 3.0, 1),
        ("splint_left", splint_l_at + 1.8, 2),
        ("splint_left_side", splint_l_at + 1.8, 3),
        ("lay", lays[0] + 1.0, 4),
        ("lay_front", lays[0] + 1.0, 5),
        ("lay_press", lays[0] + 1.9, 4),
        ("whet", whets[0] + 0.72, 6),
        ("whet_stroke", whets[0] + 1.5, 6),
        ("whet_side", whets[0] + 1.5, 7),
        ("whet_look", whets[0] + 3.4, 6),
        ("yard", 2.9, 8),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let now = |at: f64| f == (at / STEP).round() as usize;
        // The splints go on as the clip sets them (the game's), cues or not.
        if now(splint_r_at + SPLINT_SET_AT as f64) {
            engine_anim::props::spawn_splint(&mut s.app.world, splint_r, 1);
        }
        if now(splint_l_at + SPLINT_SET_AT as f64) {
            engine_anim::props::spawn_splint(&mut s.app.world, splint_l, 0);
        }
        if !off {
            if now(splint_r_at) {
                set(&mut s, splint_r, SPLINT_SIDE, 1.0);
                trigger(&mut s, splint_r, "splint");
            }
            if now(splint_l_at) {
                set(&mut s, splint_l, SPLINT_SIDE, -1.0);
                trigger(&mut s, splint_l, "splint");
            }
            for &l in &lays {
                if now(l) {
                    trigger(&mut s, healer, "lay_hands");
                }
            }
            for &w in &whets {
                if now(w) {
                    trigger(&mut s, honer, "whetstone");
                }
            }
        }
        let _ = patient;
        s.app.update();
        if film {
            if f % 2 == 0 {
                s.shoot(
                    &out.join(format!("tend_{:03}.png", f / 2)),
                    DVec3::new(-0.5, 2.6, 8.6),
                    DVec3::new(-0.5, 0.8, -0.6),
                );
            }
            continue;
        }
        for &(name, at, view) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match view {
                0 => front(at_r, 1.0),
                // Each from its open side.
                1 => side_on(at_r, -1.0),
                2 => front(at_l, -1.0),
                3 => side_on(at_l, 1.0),
                4 => lay_view,
                5 => lay_front,
                6 => whet_view,
                7 => whet_side,
                _ => wide,
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Work on a harbour quay: one hand coils a rope, another throws a line out to a boat, a
/// third makes a mooring rope fast round a bollard, and a fourth fends a drifting boat off
/// with a boat hook. `QUAY_OFF`: the cues off (the same people, boats and ropes, as before this
/// round); `QUAY_FILM`: frames at 30 fps; `QUAY_ONLY=a,b`: only those stills.
fn quay(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BOAT_HULL_AT, BOLLARD_AHEAD, BOLLARD_HEIGHT, BOLLARD_RADIUS, COIL_ROPE, FENDED_AT,
        MADE_FAST_AT, PUSHED, ROPE_RADIUS,
    };
    use engine_anim::quay::{LINE_LANDS_BELOW, ROPE_TO, THROW_REACH};
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("QUAY_OFF").is_ok();
    let film = std::env::var("QUAY_FILM").is_ok();
    let only = std::env::var("QUAY_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    // The quay's top this high over the water; its edge along x at z = 0, the water out on -z.
    let q = 0.8f64;
    let deck = q - LINE_LANDS_BELOW as f64 - 0.05;
    let wt = Transform::from_xyz(0.0, 0.004, -20.0);
    s.app.world.spawn((
        wt,
        GlobalTransform::from(wt),
        MeshRenderer::new(
            Shape::Plane {
                size: [80.0, 40.0],
                subdivisions: 1,
            },
            StandardMaterial::hex(0x2a454c).with_roughness(0.1),
        ),
    ));
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[(
            [40.0, q as f32, 14.0],
            DVec3::new(0.0, q * 0.5, 7.0),
            0x7d786d,
        )],
    );
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            // The wet stone of the face, weed at the waterline, the edge's coping.
            (
                [40.0, q as f32 - 0.1, 0.02],
                DVec3::new(0.0, (q - 0.1) * 0.5, -0.005),
                0x4e4b44,
            ),
            ([40.0, 0.14, 0.03], DVec3::new(0.0, 0.07, -0.01), 0x3b4a2c),
            (
                [40.0, 0.03, 0.42],
                DVec3::new(0.0, q + 0.012, 0.2),
                0x8d887c,
            ),
            // A warehouse front behind, crates and a barrel or two along it.
            ([40.0, 4.5, 0.5], DVec3::new(0.0, q + 2.25, 8.5), 0xa9977a),
            ([0.7, 0.6, 0.7], DVec3::new(-3.4, q + 0.3, 4.6), 0x7a5a3a),
            ([0.6, 0.5, 0.6], DVec3::new(-3.3, q + 0.85, 4.65), 0x6e5034),
            ([0.8, 0.7, 0.8], DVec3::new(3.6, q + 0.35, 5.2), 0x7a5a3a),
        ],
    );
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(1700 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let piece = |s: &mut Stage, shape: Shape, colour: u32, t: Transform| {
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, StandardMaterial::hex(colour).with_roughness(0.9)),
            ))
            .id()
    };
    // A rope lying from `a` to `b` (a unit cylinder stretched between).
    let rope = |s: &mut Stage, a: DVec3, b: DVec3| {
        let d = b - a;
        let len = d.length().max(0.01);
        let t = Transform::from_translation((a + b) * 0.5)
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, (d / len).as_vec3()))
            .with_scale(Vec3::new(1.0, len as f32, 1.0));
        piece(
            s,
            Shape::Cylinder {
                radius: ROPE_RADIUS,
                height: 1.0,
                segments: 6,
            },
            0xb59a6a,
            t,
        );
    };
    let coil_at = DVec3::new(-5.0, q, 2.2);
    let throw_at = DVec3::new(-2.2, q, 0.45);
    let fast_at = DVec3::new(1.0, q, 1.0);
    let fend_at = DVec3::new(6.8, q, 0.4);
    let coiler = spawn(&mut s, 3, coil_at, 0.0);
    let thrower = spawn(&mut s, 1, throw_at, 0.0);
    let fastener = spawn(&mut s, 0, fast_at, 0.0);
    let fender = spawn(&mut s, 6, fend_at, 0.0);
    // The coiler's rope snaking off along the quay from where it reaches the ground.
    let mut prev = coil_at + ROPE_TO.as_dvec3();
    for (i, step) in [
        DVec3::new(-0.35, 0.0, -0.3),
        DVec3::new(-0.45, 0.0, 0.1),
        DVec3::new(-0.3, 0.0, 0.4),
        DVec3::new(0.1, 0.0, 0.45),
        DVec3::new(-0.2, 0.0, 0.5),
    ]
    .into_iter()
    .enumerate()
    {
        let next = prev + step * (1.0 + 0.1 * i as f64);
        rope(&mut s, prev, next);
        prev = next;
    }
    // The boat the line is thrown to, out along x, its deck where the line lands.
    let boat_a = throw_at + DVec3::new(0.15, -q, -(THROW_REACH as f64));
    rowboat(&mut s, boat_a, std::f32::consts::FRAC_PI_2, deck);
    // The bollard, and a boat moored to it by a rope from its bow.
    let bollard = fast_at + DVec3::new(0.0, 0.0, -(BOLLARD_AHEAD as f64));
    let iron = 0x2e2c2a;
    piece(
        &mut s,
        Shape::Cylinder {
            radius: BOLLARD_RADIUS,
            height: BOLLARD_HEIGHT,
            segments: 16,
        },
        iron,
        Transform::from_translation(bollard + DVec3::Y * (BOLLARD_HEIGHT as f64 * 0.5)),
    );
    piece(
        &mut s,
        Shape::Cylinder {
            radius: BOLLARD_RADIUS + 0.035,
            height: 0.06,
            segments: 16,
        },
        iron,
        Transform::from_translation(bollard + DVec3::Y * (BOLLARD_HEIGHT as f64 + 0.03)),
    );
    let boat_b = DVec3::new(2.75, 0.0, -1.35);
    rowboat(&mut s, boat_b, std::f32::consts::FRAC_PI_2, 0.15);
    let bow = boat_b + DVec3::new(-1.6, 0.42, 0.0);
    let on_post = bollard + DVec3::new(0.0, 0.36, -BOLLARD_RADIUS as f64);
    let mid = on_post.lerp(bow, 0.5) - DVec3::Y * 0.12;
    rope(&mut s, on_post, mid);
    rope(&mut s, mid, bow);
    // The boat being fended off: its own boards and sides, moved as it is pushed.
    let boat_c = DVec3::new(
        fend_at.x - BOAT_HULL_AT.x as f64,
        0.0,
        fend_at.z + BOAT_HULL_AT.z as f64 - 0.7,
    );
    let (len, wid, gun) = (3.4f32, 1.4f32, 0.45f32);
    let mut drifting = vec![];
    for (size, c, colour) in [
        ([len, 0.1, wid], DVec3::new(0.0, 0.1, 0.0), 0x6e5034),
        (
            [len, gun, 0.05],
            DVec3::new(0.0, gun as f64 * 0.5, wid as f64 * 0.5),
            0x4a5a6a,
        ),
        (
            [len, gun, 0.05],
            DVec3::new(0.0, gun as f64 * 0.5, -wid as f64 * 0.5),
            0x4a5a6a,
        ),
        (
            [0.05, gun, wid],
            DVec3::new(len as f64 * 0.5, gun as f64 * 0.5, 0.0),
            0x4a5a6a,
        ),
        (
            [0.05, gun, wid],
            DVec3::new(-len as f64 * 0.5, gun as f64 * 0.5, 0.0),
            0x4a5a6a,
        ),
        ([0.26, 0.05, wid], DVec3::new(0.0, 0.42, 0.0), 0x7a5a3a),
    ] {
        let at = boat_c + c;
        let e = piece(
            &mut s,
            Shape::Cuboid { size },
            colour,
            Transform::from_translation(at),
        );
        drifting.push((e, at));
    }
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let throws = [1.0, 6.4];
    let fasts = [1.5];
    let fends = [2.0, 6.6];
    let last = 10.5;
    // How far out the fended boat has been pushed at `t`: driven out with the hook, drifting
    // on, and the swell bringing it back in before the next push.
    let pushed = |t: f64| -> f64 {
        let mut out = 0.0;
        for &f in &fends {
            let a = f + 0.95;
            let b = f + FENDED_AT as f64;
            let d = PUSHED.length() as f64;
            out += if t < a {
                0.0
            } else if t < b {
                d * (t - a) / (b - a)
            } else if t < b + 1.4 {
                d + 0.25 * (t - b) / 1.4
            } else if t < b + 3.6 {
                (d + 0.25) * (1.0 - (t - b - 1.4) / 2.2)
            } else {
                0.0
            };
        }
        out
    };
    let front = |p: DVec3, side: f64| {
        (
            p + DVec3::new(1.4 * side, 1.35, -2.5),
            p + DVec3::new(0.0, 0.85, -0.3),
        )
    };
    let side_on = |p: DVec3, side: f64| {
        (
            p + DVec3::new(2.4 * side, 1.2, -0.7),
            p + DVec3::new(0.0, 0.75, -0.45),
        )
    };
    let low_front = |p: DVec3, side: f64| {
        (
            p + DVec3::new(1.2 * side, 0.85, -1.9),
            p + DVec3::new(0.0, 0.45, -0.45),
        )
    };
    // Over the thrower's right shoulder out to the boat.
    let throw_wide = (
        throw_at + DVec3::new(1.6, 2.3, 2.6),
        throw_at + DVec3::new(-0.2, 0.4, -2.6),
    );
    // Over the fender's left shoulder down to the boat, and from its open side.
    let fend_wide = (
        fend_at + DVec3::new(-2.0, 2.0, 1.7),
        fend_at + DVec3::new(0.2, -0.2, -1.2),
    );
    let fend_side = (
        fend_at + DVec3::new(2.6, 1.4, -2.2),
        fend_at + DVec3::new(-0.1, 0.5, -0.6),
    );
    let fast_side = (
        fast_at + DVec3::new(1.6, 0.9, -1.4),
        fast_at + DVec3::new(0.0, 0.42, -0.4),
    );
    let wide = (DVec3::new(0.9, 5.4, -12.5), DVec3::new(0.9, 0.6, 1.0));
    // (name, time, view: 0 coiler front, 1 coiler side, 2 thrower front, 3 thrower side,
    // 4 the throw wide, 5 bollard low front, 6 bollard side, 7 fender front, 8 fender side,
    // 9 the fend wide, 10 wide)
    let stills: Vec<(&str, f64, u8)> = vec![
        ("coil_a", 3.0, 0),
        ("coil_b", 3.5, 0),
        ("coil_c", 4.0, 0),
        ("coil_d", 4.5, 0),
        ("coil_side", 3.8, 1),
        ("throw_take", throws[0] + 0.55, 2),
        ("throw_back", throws[0] + 1.0, 2),
        ("throw_back_side", throws[0] + 1.0, 3),
        ("throw_release", throws[0] + 1.4, 2),
        ("throw_fly", throws[0] + 1.75, 4),
        ("throw_lies", throws[0] + 3.4, 4),
        ("fast_wrap", fasts[0] + 1.6, 5),
        ("fast_wrap_side", fasts[0] + 1.6, 6),
        ("fast_hitch", fasts[0] + 2.95, 5),
        ("fast_pull", fasts[0] + MADE_FAST_AT as f64, 5),
        ("fast_done", fasts[0] + 4.6, 6),
        ("fend_ready", fends[0] + 0.5, 7),
        ("fend_set", fends[0] + 0.95, 9),
        ("fend_push", fends[0] + 1.45, 9),
        ("fend_push_side", fends[0] + 1.45, 8),
        ("fend_set_side", fends[0] + 0.95, 8),
        ("fend_front", fends[0] + 1.45, 7),
        ("quay", 3.4, 10),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        // The turns go on the bollard as the rope is made fast (the game's), cues or not.
        if now(fasts[0] + MADE_FAST_AT as f64) {
            for (k, (y, tilt)) in [(0.34, 0.22), (0.4, -0.22), (0.46, 0.12)]
                .into_iter()
                .enumerate()
            {
                piece(
                    &mut s,
                    Shape::Torus {
                        radius: BOLLARD_RADIUS + 0.008,
                        tube: ROPE_RADIUS,
                        segments: 20,
                    },
                    [0xb59a6a, 0xa98e5f, 0xb59a6a][k],
                    Transform::from_translation(bollard + DVec3::Y * y)
                        .with_rotation(Quat::from_rotation_x(tilt)),
                );
            }
        }
        if !off {
            if now(0.3) {
                let mut p = s.app.world.get_mut::<AnimationParams>(coiler).unwrap();
                p.set(COIL_ROPE, 1.0);
            }
            for &at in &throws {
                if now(at) {
                    trigger(&mut s, thrower, "throw_line");
                }
            }
            for &at in &fasts {
                if now(at) {
                    trigger(&mut s, fastener, "make_fast");
                }
            }
            for &at in &fends {
                if now(at) {
                    trigger(&mut s, fender, "fend_off");
                }
            }
            let out = pushed(t);
            for &(e, at) in &drifting {
                let mut tr = s.app.world.get_mut::<Transform>(e).unwrap();
                tr.translation = at - DVec3::Z * out;
            }
        }
        s.app.update();
        if film {
            if f % 2 == 0 {
                s.shoot(
                    &out.join(format!("quay_{:03}.png", f / 2)),
                    DVec3::new(0.9, 5.0, -11.8),
                    DVec3::new(0.9, 0.6, 1.0),
                );
            }
            continue;
        }
        for &(name, at, view) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match view {
                0 => front(coil_at, 1.0),
                1 => side_on(coil_at, -1.0),
                2 => front(throw_at, 1.0),
                3 => side_on(throw_at, 1.0),
                4 => throw_wide,
                5 => low_front(fast_at, -1.0),
                6 => fast_side,
                7 => front(fend_at, -1.0),
                8 => fend_side,
                9 => fend_wide,
                _ => wide,
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Work in a dungeon's long hall, lit by torches in sconces: a delver walks its length with a
/// torch held up, a miner works a seam of ore in the left wall (chips flying at each strike), a
/// guard hauls a lever down and the iron gate beside it rises, a thief on one knee picks the
/// lock of a door (a pick snaps), and a fourth kneels to open a chest and takes a purse out.
/// Stills at their own moments (`DELVE_ONLY=a,b` for some), or with `DELVE_FILM=1` frames at
/// 30 fps; `DELVE_OFF=1` sets no parameters and sends no triggers (as before the module
/// played them: the lid and the lever still, the torch carried by nobody).
fn delve(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        CARRY_TORCH, CHEST_AHEAD, CHEST_DEPTH, CHEST_LID, CHEST_RIM, CHEST_WIDTH, LEVER_DOWN_AT,
        LEVER_HANDLE, LEVER_PIVOT, LEVER_UP, LOCK_AT, MINE, PICK_LOCK, SEAM_AHEAD, STRIKE,
        chest_hinge, chest_lid, lever_angle, lever_handle,
    };
    use engine_core::ecs::message::{MessageCursor, Messages};
    use engine_world::animation::{AnimationEvent, AnimationTrigger};
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("DELVE_OFF").is_ok();
    let film = std::env::var("DELVE_FILM").is_ok();
    let only = std::env::var("DELVE_ONLY").ok();
    let mut s = stage(width, height);
    // Underground: only a little grey daylight down some shaft; the torches light it.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 25.0;
            l.color = [0.6, 0.66, 0.8];
            *t = Transform::default().looking_at(DVec3::new(0.3, -0.9, -0.3), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let pi2 = std::f32::consts::FRAC_PI_2;
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(1800 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let piece = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, material),
            ))
            .id()
    };
    let stone = |c: u32| StandardMaterial::hex(c).with_roughness(0.95);
    let iron = || {
        StandardMaterial::hex(0x2f2f31)
            .with_metallic(0.9)
            .with_roughness(0.55)
    };
    // The hall: its floor, the walls either side (x = ±3) and at its end; a side way out of
    // the left wall behind an iron gate (z from -2.9 to -1.7, 2.2 high).
    let (gate_a, gate_b, gate_top) = (-2.9f64, -1.7f64, 2.2f64);
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([6.0, 0.02, 14.0], DVec3::new(0.0, 0.01, -2.5), 0x47433d)],
    );
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([0.5, 3.8, 6.1], DVec3::new(-3.25, 1.9, -5.95), 0x5b554c),
            ([0.5, 3.8, 6.2], DVec3::new(-3.25, 1.9, 1.4), 0x5b554c),
            ([0.5, 1.6, 1.2], DVec3::new(-3.25, 3.0, -2.3), 0x544e46),
            ([0.5, 3.8, 14.0], DVec3::new(3.25, 1.9, -2.5), 0x58524a),
            ([6.0, 3.8, 0.5], DVec3::new(0.0, 1.9, -9.25), 0x524c45),
            // The vault over it, open only past the hall's mouth.
            ([7.0, 0.4, 13.0], DVec3::new(0.0, 4.0, -3.0), 0x47423c),
            // The side way's walls and floor beyond the gate.
            ([3.0, 2.4, 0.3], DVec3::new(-5.0, 1.2, -3.05), 0x4a453f),
            ([3.0, 2.4, 0.3], DVec3::new(-5.0, 1.2, -1.55), 0x4a453f),
            ([3.0, 0.3, 1.5], DVec3::new(-5.0, 2.55, -2.3), 0x4a453f),
            // Fallen stones along the walls, a pillar's stump, an old barrel.
            ([0.5, 0.35, 0.4], DVec3::new(-2.6, 0.17, -7.6), 0x4f4a43),
            ([0.35, 0.25, 0.3], DVec3::new(-2.75, 0.12, -6.9), 0x56504a),
            ([0.6, 0.5, 0.6], DVec3::new(2.6, 0.25, -7.8), 0x5a544c),
            ([0.3, 0.2, 0.35], DVec3::new(2.7, 0.1, 1.9), 0x4f4a43),
        ],
    );
    // The seam: rusty and green lumps of ore in the rock round where the pick will bite, and
    // spoil heaped at its foot.
    let mine_at = DVec3::new(-3.0, 0.0, -5.2);
    let miner_k = people[3].1 as f64 / 1.8;
    let miner_p = mine_at + DVec3::X * (SEAM_AHEAD as f64 * miner_k);
    let face = DVec3::new(
        -3.0,
        STRIKE.y as f64 * miner_k,
        miner_p.z - STRIKE.x as f64 * miner_k,
    );
    for (k, (dy, dz, sz, c)) in [
        (0.0, 0.0, 0.16, 0x8a4f2a),
        (0.18, -0.22, 0.12, 0x6f7a4a),
        (-0.15, 0.25, 0.14, 0x93592e),
        (0.3, 0.2, 0.1, 0x7c5232),
        (-0.28, -0.18, 0.13, 0x5f6e44),
        (0.08, 0.42, 0.09, 0x8a4f2a),
        (-0.05, -0.45, 0.11, 0x93592e),
    ]
    .into_iter()
    .enumerate()
    {
        piece(
            &mut s,
            Shape::Cuboid {
                size: [0.05, sz, sz * 1.3],
            },
            StandardMaterial::hex(c)
                .with_roughness(0.7)
                .with_metallic(0.2),
            Transform::from_translation(face + DVec3::new(0.0, dy, dz))
                .with_rotation(Quat::from_rotation_x(0.4 * k as f32)),
        );
    }
    for (dx, dz, sz) in [(0.25, 0.1, 0.18), (0.4, -0.25, 0.14), (0.18, -0.4, 0.12)] {
        piece(
            &mut s,
            Shape::Sphere {
                radius: sz,
                segments: 8,
            },
            stone(0x4c4741),
            Transform::from_translation(DVec3::new(-3.0 + dx, 0.02, face.z + dz))
                .with_scale(Vec3::new(1.0, 0.45, 1.0)),
        );
    }
    let miner = spawn(&mut s, 3, miner_p, pi2);
    // The lever on the left wall short of the gate, the gate's bars across the side way.
    let lever_k = people[1].1 as f64 / 1.8;
    let lever_p = DVec3::new(-3.0 + 0.76 * lever_k, 0.0, -0.9);
    let face_left = Quat::from_rotation_y(pi2);
    let local = |p: DVec3, rot: Quat, k: f64, v: Vec3| p + (rot * v).as_dvec3() * k;
    let pivot = local(lever_p, face_left, lever_k, LEVER_PIVOT);
    piece(
        &mut s,
        Shape::Cuboid {
            size: [0.05, 0.3, 0.16],
        },
        iron(),
        Transform::from_translation(DVec3::new(-2.975, pivot.y, pivot.z)),
    );
    let lever_shaft = piece(
        &mut s,
        Shape::Cylinder {
            radius: 0.022,
            height: 1.0,
            segments: 10,
        },
        iron(),
        Transform::default(),
    );
    let lever_bar = piece(
        &mut s,
        Shape::Cylinder {
            radius: 0.02,
            height: LEVER_HANDLE * lever_k as f32,
            segments: 10,
        },
        StandardMaterial::hex(0x5b4128).with_roughness(0.8),
        Transform::default(),
    );
    let set_lever = |s: &mut Stage, a: f32| {
        let h = local(lever_p, face_left, lever_k, lever_handle(a));
        let d = h - pivot;
        let len = d.length();
        let t = Transform::from_translation((pivot + h) * 0.5)
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, (d / len).as_vec3()))
            .with_scale(Vec3::new(1.0, len as f32, 1.0));
        s.app
            .world
            .entity_mut(lever_shaft)
            .insert((t, GlobalTransform::from(t)));
        let t =
            Transform::from_translation(h).with_rotation(Quat::from_rotation_arc(Vec3::Y, Vec3::Z));
        s.app
            .world
            .entity_mut(lever_bar)
            .insert((t, GlobalTransform::from(t)));
    };
    set_lever(&mut s, LEVER_UP);
    let mut bars = vec![];
    for k in 0..7 {
        let z = gate_a + 0.1 + k as f64 * (gate_b - gate_a - 0.2) / 6.0;
        let at = DVec3::new(-3.1, gate_top * 0.5, z);
        bars.push((
            piece(
                &mut s,
                Shape::Cylinder {
                    radius: 0.02,
                    height: gate_top as f32,
                    segments: 8,
                },
                iron(),
                Transform::from_translation(at),
            ),
            at,
        ));
    }
    for y in [0.35, 1.2, 2.0] {
        let at = DVec3::new(-3.1, y, (gate_a + gate_b) * 0.5);
        bars.push((
            piece(
                &mut s,
                Shape::Cuboid {
                    size: [0.03, 0.05, (gate_b - gate_a) as f32 - 0.1],
                },
                iron(),
                Transform::from_translation(at),
            ),
            at,
        ));
    }
    let puller = spawn(&mut s, 1, lever_p, pi2);
    // The door in the right wall, its lock; the thief kneeling at it.
    let lock_k = people[2].1 as f64 / 1.8;
    let face_right = Quat::from_rotation_y(-pi2);
    let picker_p = DVec3::new(2.97 + LOCK_AT.z as f64 * lock_k, 0.0, -4.4);
    let keyhole = local(picker_p, face_right, lock_k, LOCK_AT);
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            (
                [0.08, 2.05, 1.0],
                DVec3::new(2.99, 1.025, picker_p.z - 0.38),
                0x4a3424,
            ),
            (
                [0.1, 0.1, 1.16],
                DVec3::new(2.98, 2.1, picker_p.z - 0.38),
                0x3a2a1e,
            ),
            (
                [0.02, 0.06, 0.9],
                DVec3::new(2.945, 1.6, picker_p.z - 0.38),
                0x2a2a2c,
            ),
            (
                [0.02, 0.06, 0.9],
                DVec3::new(2.945, 0.45, picker_p.z - 0.38),
                0x2a2a2c,
            ),
            (
                [0.02, 0.2, 0.12],
                DVec3::new(2.94, keyhole.y, keyhole.z),
                0x3a3936,
            ),
            (
                [0.01, 0.035, 0.012],
                DVec3::new(2.93, keyhole.y, keyhole.z),
                0x0a0a0a,
            ),
        ],
    );
    let picker = spawn(&mut s, 2, picker_p, -pi2);
    // The chest against the right wall nearer the hall's mouth, its lid hinged at the back.
    let chest_k = people[5].1 as f64 / 1.8;
    let opener_p = DVec3::new(
        2.98 - (CHEST_DEPTH * 0.5 + CHEST_AHEAD) as f64 * chest_k,
        0.0,
        -0.3,
    );
    let ck = chest_k as f32;
    let chest_mid = local(
        opener_p,
        face_right,
        chest_k,
        Vec3::new(0.0, CHEST_RIM * 0.5, -CHEST_AHEAD),
    );
    let wood = || StandardMaterial::hex(0x6a4a2c).with_roughness(0.8);
    piece(
        &mut s,
        Shape::Cuboid {
            size: [CHEST_WIDTH * ck, CHEST_RIM * ck, CHEST_DEPTH * ck],
        },
        wood(),
        Transform::from_translation(chest_mid).with_rotation(face_right),
    );
    for x in [-0.25f32, 0.25] {
        piece(
            &mut s,
            Shape::Cuboid {
                size: [0.04 * ck, CHEST_RIM * ck + 0.01, CHEST_DEPTH * ck + 0.01],
            },
            iron(),
            Transform::from_translation(local(
                opener_p,
                face_right,
                chest_k,
                Vec3::new(x, CHEST_RIM * 0.5, -CHEST_AHEAD),
            ))
            .with_rotation(face_right),
        );
    }
    // Gold in it, under the purse.
    piece(
        &mut s,
        Shape::Cuboid {
            size: [CHEST_WIDTH * ck - 0.1, 0.03, CHEST_DEPTH * ck - 0.1],
        },
        StandardMaterial::hex(0xc9a046)
            .with_metallic(1.0)
            .with_roughness(0.35),
        Transform::from_translation(local(
            opener_p,
            face_right,
            chest_k,
            Vec3::new(0.0, CHEST_RIM - 0.12, -CHEST_AHEAD),
        ))
        .with_rotation(face_right),
    );
    let lid = piece(
        &mut s,
        Shape::Cuboid {
            size: [CHEST_WIDTH * ck, CHEST_LID * ck, CHEST_DEPTH * ck],
        },
        wood(),
        Transform::default(),
    );
    let lid_band = piece(
        &mut s,
        Shape::Cuboid {
            size: [CHEST_WIDTH * ck + 0.01, CHEST_LID * ck * 0.5, 0.03],
        },
        iron(),
        Transform::default(),
    );
    let set_lid = |s: &mut Stage, deg: f32| {
        let turn = Quat::from_rotation_x(-deg.to_radians());
        let h = chest_hinge();
        let mid = h + turn * Vec3::new(0.0, CHEST_LID * 0.5, CHEST_DEPTH * 0.5);
        let front = h + turn * Vec3::new(0.0, CHEST_LID * 0.5, CHEST_DEPTH);
        let rot = face_right * turn;
        for (e, at) in [(lid, mid), (lid_band, front)] {
            let t = Transform::from_translation(local(opener_p, face_right, chest_k, at))
                .with_rotation(rot);
            s.app
                .world
                .entity_mut(e)
                .insert((t, GlobalTransform::from(t)));
        }
    };
    set_lid(&mut s, 0.0);
    let opener = spawn(&mut s, 5, opener_p, -pi2);
    // Torches in sconces down the walls, and one at the end.
    for (at, out) in [
        (DVec3::new(-2.95, 2.05, -3.6), 1.0),
        (DVec3::new(-2.95, 2.05, 0.9), 1.0),
        (DVec3::new(2.95, 2.05, -2.4), -1.0),
        (DVec3::new(2.95, 2.05, 1.2), -1.0),
        (DVec3::new(-2.95, 2.05, -0.1), 1.0),
        (DVec3::new(2.95, 2.05, -6.6), -1.0),
        (DVec3::new(0.0, 2.05, -8.95), 0.0),
    ] {
        let tilt = if out == 0.0 {
            Quat::from_rotation_x(0.35)
        } else {
            Quat::from_rotation_z(-0.35 * out as f32)
        };
        let o = if out == 0.0 {
            DVec3::new(0.0, 0.0, 0.1)
        } else {
            DVec3::new(0.1 * out, 0.0, 0.0)
        };
        piece(
            &mut s,
            Shape::Cuboid {
                size: [0.08, 0.14, 0.08],
            },
            iron(),
            Transform::from_translation(at - DVec3::Y * 0.12),
        );
        piece(
            &mut s,
            Shape::Cylinder {
                radius: 0.02,
                height: 0.5,
                segments: 8,
            },
            StandardMaterial::hex(0x5a4128).with_roughness(0.85),
            Transform::from_translation(at + o * 0.5).with_rotation(tilt),
        );
        let flame = at + o + (tilt * Vec3::Y).as_dvec3() * 0.3;
        piece(
            &mut s,
            Shape::Cone {
                radius: 0.045,
                height: 0.16,
                segments: 10,
            },
            StandardMaterial::hex(0xff7a1e).with_emissive([1.0, 0.38, 0.08], 8.0),
            Transform::from_translation(flame),
        );
        let t = Transform::from_translation(flame + DVec3::Y * 0.1);
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            PointLight {
                color: [1.0, 0.56, 0.24],
                intensity_lm: 900.0,
                range: 11.0,
                radius: 0.05,
            },
        ));
    }
    // Light down the side way beyond the gate, so its bars stand against it.
    let t = Transform::from_xyz(-5.6, 1.6, -2.3);
    s.app.world.spawn((
        t,
        GlobalTransform::from(t),
        PointLight {
            color: [1.0, 0.6, 0.3],
            intensity_lm: 500.0,
            range: 6.0,
            radius: 0.05,
        },
    ));
    // The chest's lock plate and hasp on its front.
    piece(
        &mut s,
        Shape::Cuboid {
            size: [0.1 * ck, 0.12 * ck, 0.015],
        },
        iron(),
        Transform::from_translation(local(
            opener_p,
            face_right,
            chest_k,
            Vec3::new(
                0.0,
                CHEST_RIM - 0.08,
                -CHEST_AHEAD + CHEST_DEPTH * 0.5 + 0.008,
            ),
        ))
        .with_rotation(face_right),
    );
    // The delver with the torch, walking the hall's length toward its mouth.
    let walk = (-7.6f64, 2.6f64, 0.6f64, 1.05f64);
    let walker_at = |t: f64| {
        DVec3::new(
            -0.25,
            0.0,
            (walk.0 + (t - walk.2).max(0.0) * walk.3).min(walk.1),
        )
    };
    let walker = spawn(&mut s, 0, walker_at(0.0), std::f32::consts::PI);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let pull = 2.0;
    let chest = 3.0;
    let snap = 6.2;
    let last = 11.0;
    // The gate rises after the lever is down, over 1.8 s.
    let gate_lift = |t: f64| -> f64 {
        let u = ((t - pull - LEVER_DOWN_AT as f64 - 0.2) / 1.8).clamp(0.0, 1.0);
        2.0 * u * u * (3.0 - 2.0 * u)
    };
    let mut cursor = MessageCursor::<AnimationEvent>::default();
    let mut chips: Vec<(Entity, DVec3, DVec3)> = vec![];
    let mut strikes = 0usize;
    // Cameras (eye, target).
    let miner_side = (
        miner_p + DVec3::new(1.0, 1.45, 2.9),
        miner_p + DVec3::new(-0.55, 1.05, 0.0),
    );
    let miner_close = (
        miner_p + DVec3::new(0.2, 1.7, 1.7),
        DVec3::new(-2.9, 1.15, miner_p.z),
    );
    let lever_side = (
        lever_p + DVec3::new(0.1, 1.45, 2.7),
        lever_p + DVec3::new(-0.45, 1.0, -0.2),
    );
    let gate_view = (
        lever_p + DVec3::new(2.6, 1.8, 1.6),
        DVec3::new(-3.0, 1.1, (gate_a + gate_b) * 0.5),
    );
    let lock_side = (
        picker_p + DVec3::new(-0.7, 1.3, 2.0),
        picker_p + DVec3::new(0.35, 0.8, -0.1),
    );
    let lock_close = (
        picker_p + DVec3::new(-0.05, 1.22, 0.75),
        keyhole + DVec3::new(-0.15, -0.05, -0.05),
    );
    let chest_side = (
        opener_p + DVec3::new(-0.6, 1.55, 2.2),
        opener_p + DVec3::new(0.55, 0.55, -0.1),
    );
    let wide = (DVec3::new(0.6, 3.1, 6.8), DVec3::new(-0.2, 0.9, -4.0));
    // (name, time, view: 0 walker, 1 miner side, 2 miner close, 3 lever, 4 lock side,
    // 5 lock close, 6 chest, 7 wide)
    let stills: Vec<(&str, f64, u8)> = vec![
        ("torch_far", 2.6, 0),
        ("torch_near", 6.8, 0),
        ("mine_a", 2.0, 1),
        ("mine_b", 2.3, 1),
        ("mine_c", 2.6, 1),
        ("mine_d", 2.9, 1),
        ("mine_e", 3.2, 1),
        ("mine_close", 4.5, 2),
        ("lever_reach", pull + 0.6, 3),
        ("lever_haul", pull + 1.1, 3),
        ("lever_down", pull + LEVER_DOWN_AT as f64 + 0.1, 3),
        ("gate_shut", pull + 0.2, 8),
        ("gate_up", pull + 4.2, 8),
        ("lock_a", 2.2, 4),
        ("lock_b", 3.4, 5),
        ("lock_c", 3.8, 5),
        ("snap", snap + 0.4, 4),
        ("snap_look", snap + 1.15, 5),
        ("chest_lip", chest + 0.85, 6),
        ("chest_lift", chest + 1.35, 6),
        ("chest_open", chest + 2.0, 6),
        ("chest_take", chest + 2.5, 6),
        ("chest_look", chest + 3.0, 6),
        ("hall", 5.0, 7),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        {
            let p = walker_at(t);
            s.app
                .world
                .get_mut::<Transform>(walker)
                .unwrap()
                .translation = p;
        }
        if !off {
            if now(0.3) {
                set(&mut s, walker, CARRY_TORCH, 1.0);
                set(&mut s, miner, MINE, 1.0);
                set(&mut s, picker, PICK_LOCK, 1.0);
            }
            if now(pull) {
                trigger(&mut s, puller, "pull_lever");
            }
            if now(chest) {
                trigger(&mut s, opener, "open_chest");
            }
            if now(snap) {
                trigger(&mut s, picker, "pick_snap");
            }
            if t >= pull {
                set_lever(&mut s, lever_angle((t - pull) as f32));
                let up = gate_lift(t);
                for &(e, at) in &bars {
                    s.app.world.get_mut::<Transform>(e).unwrap().translation = at + DVec3::Y * up;
                }
            }
            if t >= chest {
                set_lid(&mut s, chest_lid((t - chest) as f32));
            }
        }
        s.app.update();
        // Chips of rock off the face at each strike, flying out and falling.
        let struck: Vec<Entity> = {
            let msgs = s.app.world.resource::<Messages<AnimationEvent>>();
            cursor
                .read(msgs)
                .filter(|e| e.name == "pick_strike")
                .map(|e| e.entity)
                .collect()
        };
        for e in struck {
            if e != miner {
                continue;
            }
            strikes += 1;
            for k in 0..6 {
                let a = (k as f64 * 1.7 + strikes as f64 * 0.9).sin();
                let b = (k as f64 * 2.3 + strikes as f64 * 1.3).cos();
                let v = DVec3::new(1.2 + 0.6 * b.abs(), 1.0 + 0.8 * a.abs(), 0.9 * a);
                let size = 0.025 + 0.012 * (k % 3) as f32;
                let at = face + DVec3::new(0.05, 0.0, 0.03 * b);
                let c = piece(
                    &mut s,
                    Shape::Cuboid {
                        size: [size, size * 0.8, size * 1.1],
                    },
                    stone(if k % 3 == 0 { 0x8a4f2a } else { 0x5e5850 }),
                    Transform::from_translation(at),
                );
                chips.push((c, at, v));
            }
        }
        for (e, p, v) in chips.iter_mut() {
            if p.y <= 0.02 {
                continue;
            }
            v.y -= 9.81 * STEP;
            *p += *v * STEP;
            p.y = p.y.max(0.02);
            let tr = &mut *s.app.world.get_mut::<Transform>(*e).unwrap();
            tr.translation = *p;
            tr.rotation = Quat::from_rotation_x((p.x * 9.0) as f32)
                * Quat::from_rotation_z((p.z * 7.0) as f32);
        }
        if film {
            if f % 2 == 0 {
                s.shoot(
                    &out.join(format!("delve_{:03}.png", f / 2)),
                    DVec3::new(0.9, 3.4, 7.2),
                    DVec3::new(-0.1, 0.8, -3.6),
                );
            }
            continue;
        }
        for &(name, at, view) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match view {
                0 => {
                    let p = walker_at(t);
                    (
                        p + DVec3::new(0.9, 1.65, 3.0),
                        p + DVec3::new(0.0, 1.25, 0.0),
                    )
                }
                1 => miner_side,
                2 => miner_close,
                3 => lever_side,
                4 => lock_side,
                5 => lock_close,
                6 => chest_side,
                8 => gate_view,
                _ => wide,
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A smithy and an alchemist's corner under one roof, lit by the forge: a smith hammers hot
/// iron on the anvil (sparks at each blow) and quenches it hissing in the trough, a striker
/// pumps the great bellows (the coals brightening at each blow), and an alchemist grinds herbs
/// in a mortar, then pours a potion from a flask into a vial and holds it up to the light.
/// Stills at their own moments (`SMITHY_ONLY=a,b` for some), or with `SMITHY_FILM=1` frames at
/// 30 fps; `SMITHY_OFF=1` sets no parameters and sends no triggers.
fn smithy(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        ANVIL_AHEAD, ANVIL_TOP, BELLOWS, BENCH_TOP, FLASK_DOWN_AT, FLASK_FROM, FORGE, MORTAR,
        MORTAR_AT, QUENCH_AT, TAKEN_UP_AT, VIAL_DOWN_AT, VIAL_FROM, bellows_handle, hammer_strikes,
    };
    use engine_core::ecs::message::{MessageCursor, Messages};
    use engine_world::animation::{AnimationEvent, AnimationTrigger};
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("SMITHY_OFF").is_ok();
    let film = std::env::var("SMITHY_FILM").is_ok();
    let only = std::env::var("SMITHY_ONLY").ok();
    let mut s = stage(width, height);
    // Dusk outside; the forge the light within.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 60.0;
            l.color = [0.6, 0.68, 0.9];
            *t = Transform::default().looking_at(DVec3::new(-0.4, -0.5, -0.75), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(1900 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let piece = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, material),
            ))
            .id()
    };
    let iron = || {
        StandardMaterial::hex(0x2a2a2c)
            .with_metallic(0.9)
            .with_roughness(0.5)
    };
    let wood = |c: u32| StandardMaterial::hex(c).with_roughness(0.8);
    let light = |s: &mut Stage, at: DVec3, lm: f32, range: f32, color: [f32; 3]| {
        let t = Transform::from_translation(at);
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                PointLight {
                    color,
                    intensity_lm: lm,
                    range,
                    radius: 0.1,
                },
            ))
            .id()
    };
    // The shop: a beaten floor, walls behind and either side, a roof, open to the front.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([9.0, 0.02, 6.0], DVec3::new(0.0, 0.01, -0.8), 0x4b4239)],
    );
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([9.0, 3.4, 0.3], DVec3::new(0.0, 1.7, -3.0), 0x6a5a48),
            ([0.3, 3.4, 6.0], DVec3::new(-4.5, 1.7, -0.8), 0x6a5a48),
            ([0.3, 3.4, 6.0], DVec3::new(4.5, 1.7, -0.8), 0x6a5a48),
            ([9.6, 0.25, 6.6], DVec3::new(0.0, 3.5, -0.8), 0x3e3329),
            // Beams under the roof.
            ([9.0, 0.18, 0.2], DVec3::new(0.0, 3.25, -0.6), 0x4a3a2a),
            ([9.0, 0.18, 0.2], DVec3::new(0.0, 3.25, 1.2), 0x4a3a2a),
        ],
    );
    // The smith and the anvil on its stump, the trough to the smith's left.
    let smith_p = DVec3::new(-0.4, 0.0, 0.2);
    let k = people[3].1 as f64 / 1.8;
    let ks = k as f32;
    let at_smith = |v: Vec3| smith_p + v.as_dvec3() * k;
    let face = at_smith(Vec3::new(-0.02, ANVIL_TOP, -ANVIL_AHEAD));
    piece(
        &mut s,
        Shape::Cylinder {
            radius: 0.24,
            height: (face.y - 0.2) as f32,
            segments: 16,
        },
        wood(0x5b4330),
        Transform::from_translation(DVec3::new(face.x, (face.y - 0.2) * 0.5, face.z)),
    );
    for (size, dy) in [
        ([0.3 * ks, 0.08, 0.2 * ks], -0.18),
        ([0.16 * ks, 0.07, 0.12 * ks], -0.11),
        ([0.5 * ks, 0.07, 0.16 * ks], -0.035),
    ] {
        piece(
            &mut s,
            Shape::Cuboid { size },
            iron(),
            Transform::from_translation(face + DVec3::Y * dy),
        );
    }
    piece(
        &mut s,
        Shape::Cone {
            radius: 0.045,
            height: 0.2,
            segments: 12,
        },
        iron(),
        Transform::from_translation(face + DVec3::new(0.34 * k, -0.035, 0.0))
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, Vec3::NEG_X)),
    );
    let water = at_smith(QUENCH_AT) - DVec3::Y * 0.02;
    let trough = water + DVec3::new(-0.08, 0.0, -0.06);
    for (size, c) in [
        ([0.5, 0.04, 0.62], DVec3::new(0.0, -water.y + 0.02, 0.0)),
        (
            [0.5, water.y as f32 + 0.06, 0.04],
            DVec3::new(0.0, -water.y * 0.5 + 0.03, 0.3),
        ),
        (
            [0.5, water.y as f32 + 0.06, 0.04],
            DVec3::new(0.0, -water.y * 0.5 + 0.03, -0.3),
        ),
        (
            [0.04, water.y as f32 + 0.06, 0.62],
            DVec3::new(0.25, -water.y * 0.5 + 0.03, 0.0),
        ),
        (
            [0.04, water.y as f32 + 0.06, 0.62],
            DVec3::new(-0.25, -water.y * 0.5 + 0.03, 0.0),
        ),
    ] {
        piece(
            &mut s,
            Shape::Cuboid { size },
            wood(0x4a3828),
            Transform::from_translation(trough + c),
        );
    }
    piece(
        &mut s,
        Shape::Cuboid {
            size: [0.46, 0.01, 0.58],
        },
        StandardMaterial::hex(0x1c2a2e).with_roughness(0.05),
        Transform::from_translation(trough),
    );
    let smith = spawn(&mut s, 3, smith_p, 0.0);
    // The forge's hearth behind the smith and to the left, coals glowing under the hood.
    let hearth = DVec3::new(-2.2, 0.0, -2.2);
    boxes(
        &mut s,
        hearth,
        0.0,
        false,
        &[
            ([1.3, 0.85, 1.0], DVec3::new(0.0, 0.425, 0.0), 0x6e655b),
            ([1.5, 0.12, 1.2], DVec3::new(0.0, 2.0, 0.0), 0x3a3633),
            ([0.7, 1.4, 0.6], DVec3::new(0.0, 2.7, -0.2), 0x4a4440),
        ],
    );
    let coals = piece(
        &mut s,
        Shape::Cuboid {
            size: [0.7, 0.08, 0.55],
        },
        StandardMaterial::hex(0xff5a14).with_emissive([1.0, 0.28, 0.04], 5.0),
        Transform::from_translation(hearth + DVec3::new(0.0, 0.87, 0.0)),
    );
    let _ = coals;
    let fire = light(
        &mut s,
        hearth + DVec3::new(0.0, 1.15, 0.35),
        2200.0,
        12.0,
        [1.0, 0.45, 0.15],
    );
    // The striker at the bellows on the hearth's left, its handle on a rocker from the beam.
    let striker_p = DVec3::new(-3.3, 0.0, -1.1);
    let striker_k = people[1].1 as f64 / 1.8;
    let at_striker = |v: Vec3| striker_p + v.as_dvec3() * striker_k;
    // The great bellows on a frame: a fixed top board, a bottom board hauled up by the rocker
    // above (its front end on a rope down to the handle, its back end on a rod down to the
    // bottom board), the leather between, the nozzle into the hearth's side.
    let bellows_body = at_striker(Vec3::new(0.3, 0.75, -0.95));
    let base_y = bellows_body.y - 0.15;
    for (dx, dz) in [(-0.3, 0.42), (0.3, 0.42), (-0.3, -0.42), (0.3, -0.42)] {
        piece(
            &mut s,
            Shape::Cuboid {
                size: [0.06, base_y as f32 - 0.03, 0.06],
            },
            wood(0x4a3828),
            Transform::from_translation(DVec3::new(
                bellows_body.x + dx,
                (base_y - 0.03) * 0.5,
                bellows_body.z + dz,
            )),
        );
    }
    piece(
        &mut s,
        Shape::Cuboid {
            size: [0.72, 0.05, 1.0],
        },
        wood(0x654c34),
        Transform::from_translation(DVec3::new(bellows_body.x, base_y + 0.38, bellows_body.z)),
    );
    piece(
        &mut s,
        Shape::Cone {
            radius: 0.07,
            height: 0.42,
            segments: 12,
        },
        iron(),
        Transform::from_translation(DVec3::new(
            bellows_body.x + 0.5,
            base_y + 0.3,
            bellows_body.z - 0.2,
        ))
        .with_rotation(Quat::from_rotation_arc(Vec3::Y, Vec3::X)),
    );
    let bellows_bottom = piece(
        &mut s,
        Shape::Cuboid {
            size: [0.72, 0.05, 1.0],
        },
        wood(0x5c4630),
        Transform::default(),
    );
    let bellows_hide = piece(
        &mut s,
        Shape::Cuboid {
            size: [0.64, 1.0, 0.92],
        },
        StandardMaterial::hex(0x4a3222).with_roughness(0.95),
        Transform::default(),
    );
    let handle_bar = piece(
        &mut s,
        Shape::Cylinder {
            radius: 0.02,
            height: 0.32,
            segments: 8,
        },
        wood(0x7a5a3a),
        Transform::default(),
    );
    let rope = || {
        (
            Shape::Cylinder {
                radius: 0.012,
                height: 1.0,
                segments: 6,
            },
            StandardMaterial::hex(0x8a7350).with_roughness(0.9),
        )
    };
    let (shape, material) = rope();
    let handle_rope = piece(&mut s, shape, material, Transform::default());
    let (shape, material) = rope();
    let back_rod = piece(&mut s, shape, material, Transform::default());
    let rocker = piece(
        &mut s,
        Shape::Cuboid {
            size: [0.07, 1.0, 0.09],
        },
        wood(0x6b4f35),
        Transform::default(),
    );
    // The rocker's pivot, hung from the roof on a post.
    let mid = at_striker(bellows_handle(0.5));
    let (front_arm, back_arm, rope_len) = (0.6, 0.4, 1.0);
    let pivot = DVec3::new(mid.x, mid.y + rope_len, mid.z - front_arm);
    piece(
        &mut s,
        Shape::Cuboid {
            size: [0.09, (3.4 - pivot.y) as f32, 0.09],
        },
        wood(0x4a3a2a),
        Transform::from_translation(DVec3::new(pivot.x, (3.4 + pivot.y) * 0.5, pivot.z)),
    );
    let between = |s: &mut Stage, e: Entity, a: DVec3, b: DVec3| {
        let d = (b - a).as_vec3();
        let t = Transform::from_translation((a + b) * 0.5)
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize()))
            .with_scale(Vec3::new(1.0, d.length(), 1.0));
        s.app
            .world
            .entity_mut(e)
            .insert((t, GlobalTransform::from(t)));
    };
    let set_bellows = |s: &mut Stage, down: f32| {
        let h = at_striker(bellows_handle(down));
        let t =
            Transform::from_translation(h).with_rotation(Quat::from_rotation_arc(Vec3::Y, Vec3::X));
        s.app
            .world
            .entity_mut(handle_bar)
            .insert((t, GlobalTransform::from(t)));
        // The rocker tips with the handle; its back end lifts the bottom board.
        let sin = ((h.y + rope_len - pivot.y) / front_arm).clamp(-0.9, 0.9);
        let dir = DVec3::new(0.0, sin, (1.0 - sin * sin).sqrt());
        let front = pivot + dir * front_arm;
        let back = pivot - dir * back_arm;
        between(s, rocker, back, front);
        between(s, handle_rope, h, front);
        let bottom = base_y + 0.17 * down as f64;
        let t = Transform::from_translation(DVec3::new(bellows_body.x, bottom, bellows_body.z));
        s.app
            .world
            .entity_mut(bellows_bottom)
            .insert((t, GlobalTransform::from(t)));
        between(s, back_rod, DVec3::new(back.x, bottom, back.z), back);
        let gap = base_y + 0.36 - bottom;
        let t = Transform::from_translation(DVec3::new(
            bellows_body.x,
            bottom + gap * 0.5,
            bellows_body.z,
        ))
        .with_scale(Vec3::new(1.0, gap as f32, 1.0));
        s.app
            .world
            .entity_mut(bellows_hide)
            .insert((t, GlobalTransform::from(t)));
    };
    set_bellows(&mut s, 0.0);
    let striker = spawn(&mut s, 1, striker_p, 0.0);
    // The alchemist's bench on the right, shelves of jars behind it, a lamp on it.
    let alch_p = DVec3::new(2.5, 0.0, -0.6);
    let ak = people[2].1 as f64 / 1.8;
    let at_alch = |v: Vec3| alch_p + v.as_dvec3() * ak;
    let top = at_alch(Vec3::new(0.0, BENCH_TOP, -0.52));
    piece(
        &mut s,
        Shape::Cuboid {
            size: [1.5, 0.06, 0.6],
        },
        wood(0x6b4f35),
        Transform::from_translation(top - DVec3::Y * 0.03),
    );
    for (dx, dz) in [(-0.68, -0.25), (0.68, -0.25), (-0.68, 0.25), (0.68, 0.25)] {
        piece(
            &mut s,
            Shape::Cuboid {
                size: [0.06, top.y as f32 - 0.06, 0.06],
            },
            wood(0x5b4330),
            Transform::from_translation(DVec3::new(top.x + dx, (top.y - 0.06) * 0.5, top.z + dz)),
        );
    }
    // The mortar: a stone foot, its wall a stack of rings round the bowl, herbs low in it.
    let mortar_at = at_alch(MORTAR_AT);
    let stone = || StandardMaterial::hex(0x9a9286).with_roughness(0.85);
    let floor = mortar_at.y - 0.055;
    piece(
        &mut s,
        Shape::Cylinder {
            radius: 0.07,
            height: (floor - top.y) as f32,
            segments: 16,
        },
        stone(),
        Transform::from_translation(DVec3::new(mortar_at.x, (floor + top.y) * 0.5, mortar_at.z)),
    );
    for (i, dy) in [-0.042, -0.028, -0.014].into_iter().enumerate() {
        piece(
            &mut s,
            Shape::Torus {
                radius: 0.058 + 0.003 * i as f32,
                tube: 0.014,
                segments: 20,
            },
            stone(),
            Transform::from_translation(mortar_at + DVec3::Y * dy),
        );
    }
    piece(
        &mut s,
        Shape::Cylinder {
            radius: 0.052,
            height: 0.012,
            segments: 16,
        },
        StandardMaterial::hex(0x4c6a2c).with_roughness(0.9),
        Transform::from_translation(DVec3::new(mortar_at.x, floor + 0.004, mortar_at.z)),
    );
    // The flask and the vial standing on the bench (hidden while in the hands).
    let glass = || {
        StandardMaterial::hex(0xd8e6e8)
            .with_roughness(0.08)
            .with_metallic(0.1)
    };
    let flask_foot = at_alch(FLASK_FROM);
    let vial_foot = at_alch(VIAL_FROM);
    let flask_parts = [
        piece(
            &mut s,
            Shape::Sphere {
                radius: 0.055,
                segments: 14,
            },
            glass(),
            Transform::from_translation(flask_foot + DVec3::Y * 0.055),
        ),
        piece(
            &mut s,
            Shape::Sphere {
                radius: 0.046,
                segments: 12,
            },
            StandardMaterial::hex(0x3a6fc0).with_emissive([0.25, 0.45, 1.0], 0.8),
            Transform::from_translation(flask_foot + DVec3::Y * 0.05),
        ),
        piece(
            &mut s,
            Shape::Cylinder {
                radius: 0.014,
                height: 0.11,
                segments: 10,
            },
            glass(),
            Transform::from_translation(flask_foot + DVec3::Y * 0.14),
        ),
    ];
    let vial_parts = [
        piece(
            &mut s,
            Shape::Cylinder {
                radius: 0.016,
                height: 0.1,
                segments: 10,
            },
            glass(),
            Transform::from_translation(vial_foot + DVec3::Y * 0.05),
        ),
        piece(
            &mut s,
            Shape::Cylinder {
                radius: 0.0135,
                height: 0.06,
                segments: 10,
            },
            StandardMaterial::hex(0x3fa35a).with_emissive([0.2, 0.8, 0.35], 0.8),
            Transform::from_translation(vial_foot + DVec3::Y * 0.032),
        ),
        piece(
            &mut s,
            Shape::Cylinder {
                radius: 0.012,
                height: 0.022,
                segments: 8,
            },
            wood(0x9a7550),
            Transform::from_translation(vial_foot + DVec3::Y * 0.108),
        ),
    ];
    let homes: Vec<(Entity, DVec3)> = flask_parts
        .iter()
        .chain(vial_parts.iter())
        .map(|&e| (e, s.app.world.get::<Transform>(e).unwrap().translation))
        .collect();
    // Shelves of jars on the wall behind.
    for (row, y) in [1.35, 1.75].into_iter().enumerate() {
        piece(
            &mut s,
            Shape::Cuboid {
                size: [1.6, 0.04, 0.26],
            },
            wood(0x5b4330),
            Transform::from_translation(DVec3::new(alch_p.x, y, -2.72)),
        );
        for j in 0..9 {
            let c = [0x7a4a8a, 0x3d7a5a, 0xa0763a, 0x4a6aa0, 0x8a3a3a][(j + row * 2) % 5];
            let h = 0.12 + 0.05 * ((j * 7 + row) % 3) as f32;
            piece(
                &mut s,
                Shape::Cylinder {
                    radius: 0.045,
                    height: h,
                    segments: 10,
                },
                StandardMaterial::hex(c).with_roughness(0.25),
                Transform::from_translation(DVec3::new(
                    alch_p.x - 0.7 + 0.17 * j as f64,
                    y + 0.02 + h as f64 * 0.5,
                    -2.72,
                )),
            );
        }
    }
    // A lamp on the bench's far end.
    piece(
        &mut s,
        Shape::Sphere {
            radius: 0.03,
            segments: 8,
        },
        StandardMaterial::hex(0xffc36a).with_emissive([1.0, 0.6, 0.2], 12.0),
        Transform::from_translation(top + DVec3::new(0.62, 0.22, -0.15)),
    );
    piece(
        &mut s,
        Shape::Cylinder {
            radius: 0.05,
            height: 0.18,
            segments: 10,
        },
        iron(),
        Transform::from_translation(top + DVec3::new(0.62, 0.09, -0.15)),
    );
    light(
        &mut s,
        top + DVec3::new(0.62, 0.3, -0.1),
        500.0,
        7.0,
        [1.0, 0.66, 0.36],
    );
    let alchemist = spawn(&mut s, 2, alch_p, 0.0);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let quench = 6.0;
    let pour = 4.6;
    let last = 11.0;
    let mut cursor = MessageCursor::<AnimationEvent>::default();
    // Flying bits: sparks off the anvil, steam off the trough (entity, place, velocity, born,
    // life, grows).
    let mut bits: Vec<(Entity, DVec3, DVec3, f64, f64, f32)> = vec![];
    let mut blows = 0usize;
    let mut last_blow: Option<f64> = None;
    // The handle's stroke through a pump, from the blow (the handle at the bottom).
    let stroke = |since: f64| -> f32 {
        let keys = [
            (0.0, 0.0),
            (0.35, 0.35),
            (0.75, 1.0),
            (0.9, 1.0),
            (1.4, 0.35),
            (1.8, 0.0),
        ];
        let p = (since + 0.75).rem_euclid(1.8);
        let i = keys.windows(2).position(|w| p <= w[1].0).unwrap_or(4);
        let (a, b) = (keys[i], keys[i + 1]);
        let u = (p - a.0) / (b.0 - a.0);
        let u = u * u * (3.0 - 2.0 * u);
        (a.1 + (b.1 - a.1) * u) as f32
    };
    let strike = at_smith(hammer_strikes());
    // Cameras (eye, target).
    let smith_front = (
        smith_p + DVec3::new(1.3, 1.6, -2.3),
        smith_p + DVec3::new(-0.05, 0.95, -0.35),
    );
    let smith_side = (
        smith_p + DVec3::new(2.4, 1.3, -0.2),
        smith_p + DVec3::new(-0.1, 0.95, -0.35),
    );
    let anvil_close = (
        strike + DVec3::new(0.55, 0.45, -0.75),
        strike + DVec3::new(0.0, 0.05, 0.0),
    );
    let quench_view = (
        smith_p + DVec3::new(1.1, 1.75, -2.7),
        smith_p + DVec3::new(-0.45, 1.0, -0.4),
    );
    let bellows_view = (
        striker_p + DVec3::new(1.9, 1.5, 1.6),
        striker_p + DVec3::new(0.2, 1.0, -0.5),
    );
    let alch_front = (
        alch_p + DVec3::new(-0.9, 1.55, -1.9),
        alch_p + DVec3::new(0.0, 1.0, -0.35),
    );
    let bench_close = (
        alch_p + DVec3::new(-0.55, 1.4, -1.05),
        alch_p + DVec3::new(0.0, 1.0, -0.38),
    );
    let wide = (DVec3::new(0.6, 2.4, 6.2), DVec3::new(-0.3, 1.0, -1.2));
    let alch_side = (
        alch_p + DVec3::new(1.7, 1.35, -0.45),
        alch_p + DVec3::new(0.0, 1.0, -0.3),
    );
    // (name, time, view: 0 smith front, 1 smith side, 2 anvil close, 3 quench, 4 bellows,
    // 5 alchemist front, 6 bench close, 7 wide, 8 alchemist side)
    let stills: Vec<(&str, f64, u8)> = vec![
        ("anvil_a", 2.0, 0),
        ("anvil_b", 2.2, 0),
        ("anvil_c", 2.45, 0),
        ("anvil_side", 3.0, 1),
        ("anvil_close", 3.4, 2),
        ("anvil_close_b", 3.55, 2),
        ("quench_lift", quench + 0.6, 3),
        ("quench_in", quench + 1.3, 3),
        ("quench_steam", quench + 1.8, 3),
        ("quench_back", quench + 3.0, 0),
        ("bellows_up", 2.0, 4),
        ("bellows_down", 2.6, 4),
        ("bellows_c", 3.2, 4),
        ("mortar_a", 2.0, 5),
        ("mortar_close", 2.4, 6),
        ("mortar_side", 2.6, 8),
        ("pour_side", pour + 1.55, 8),
        ("pour_take", pour + TAKEN_UP_AT as f64 + 0.1, 5),
        ("pour", pour + 1.5, 6),
        ("pour_b", pour + 1.7, 5),
        ("vial_up", pour + 2.5, 5),
        ("shop", 3.3, 7),
        ("shop_b", quench + 1.5, 7),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if !off {
            if now(0.3) {
                set(&mut s, smith, FORGE, 1.0);
                set(&mut s, striker, BELLOWS, 1.0);
                set(&mut s, alchemist, MORTAR, 1.0);
            }
            if now(quench) {
                trigger(&mut s, smith, "quench");
            }
            if now(quench + 3.3) {
                set(&mut s, smith, FORGE, 0.0);
            }
            if now(pour) {
                trigger(&mut s, alchemist, "pour_flask");
            }
            // The bench's flask and vial gone while they are in the hands.
            let u = t - pour;
            for (i, &(e, home)) in homes.iter().enumerate() {
                let away = if i < 3 {
                    (TAKEN_UP_AT as f64..FLASK_DOWN_AT as f64).contains(&u)
                } else {
                    (TAKEN_UP_AT as f64..VIAL_DOWN_AT as f64).contains(&u)
                };
                s.app.world.get_mut::<Transform>(e).unwrap().translation =
                    if away { home - DVec3::Y * 50.0 } else { home };
            }
            let down = last_blow.map_or(0.0, |b| stroke(t - b));
            set_bellows(&mut s, down);
            // The coals brighten under each blow of the bellows.
            let glow = 1500.0 + 1500.0 * down;
            s.app
                .world
                .get_mut::<PointLight>(fire)
                .unwrap()
                .intensity_lm = glow;
        }
        s.app.update();
        let heard: Vec<(Entity, String)> = {
            let msgs = s.app.world.resource::<Messages<AnimationEvent>>();
            cursor
                .read(msgs)
                .map(|e| (e.entity, e.name.clone()))
                .collect()
        };
        for (e, name) in heard {
            if e == striker && name == "bellows_blow" {
                last_blow = Some(t);
            }
            if e == smith && name == "hammer_strike" && t < quench {
                blows += 1;
                for k in 0..10 {
                    let a = (k as f64 * 2.1 + blows as f64 * 0.7).sin();
                    let b = (k as f64 * 1.3 + blows as f64 * 1.9).cos();
                    let v = DVec3::new(1.6 * a, 0.8 + 1.4 * b.abs(), 1.4 * b - 0.3);
                    let c = piece(
                        &mut s,
                        Shape::Cuboid {
                            size: [0.008, 0.008, 0.03],
                        },
                        StandardMaterial::hex(0xffb040).with_emissive([1.0, 0.55, 0.12], 20.0),
                        Transform::from_translation(strike),
                    );
                    bits.push((c, strike, v, t, 0.35 + 0.25 * b.abs(), 0.0));
                }
            }
            if e == smith && name == "quenched" {
                for k in 0..28 {
                    let a = k as f64 * 2.4;
                    let r = 0.03 + 0.06 * ((k * 5) % 7) as f64 / 7.0;
                    let at = water + DVec3::new(r * a.cos(), 0.01, r * a.sin());
                    let v = DVec3::new(
                        0.1 * a.cos() + 0.05,
                        0.45 + 0.08 * (k % 4) as f64,
                        0.08 * a.sin(),
                    );
                    let c = piece(
                        &mut s,
                        Shape::Sphere {
                            radius: 0.035,
                            segments: 10,
                        },
                        StandardMaterial::hex(0xf0f0f0)
                            .with_roughness(1.0)
                            .with_alpha(0.09),
                        Transform::from_translation(at),
                    );
                    bits.push((c, at, v, t + 0.03 * k as f64, 1.7, 1.3));
                }
            }
        }
        for (e, p, v, born, life, grows) in bits.iter_mut() {
            let age = t - *born;
            let tr = &mut *s.app.world.get_mut::<Transform>(*e).unwrap();
            if age < 0.0 || age > *life {
                tr.scale = Vec3::ZERO;
                continue;
            }
            if *grows == 0.0 {
                v.y -= 9.81 * STEP;
            }
            *p += *v * STEP;
            tr.translation = *p;
            tr.scale = Vec3::splat(if *grows > 0.0 {
                1.0 + *grows * age as f32
            } else {
                (1.0 - age / *life) as f32
            });
            if *grows == 0.0 {
                tr.rotation = Quat::from_rotation_arc(Vec3::Z, v.normalize().as_vec3());
            }
        }
        if film {
            if f % 2 == 0 {
                s.shoot(
                    &out.join(format!("smithy_{:03}.png", f / 2)),
                    DVec3::new(0.4, 2.3, 5.0),
                    DVec3::new(-0.4, 1.0, -1.2),
                );
            }
            continue;
        }
        for &(name, at, view) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match view {
                0 => smith_front,
                1 => smith_side,
                2 => anvil_close,
                3 => quench_view,
                4 => bellows_view,
                5 => alch_front,
                6 => bench_close,
                8 => alch_side,
                _ => wide,
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A snow day in a street: a boy rolls a snowball up big along the road, a woman packs snow
/// onto a snowman, a man lifts a ball onto a second snowman's base, and a girl and a man have
/// a snowball fight (the balls drawn in flight, bursting where they hit, each hit brushed
/// off). Snow falls throughout. Stills at their own moments (`SNOW_ONLY=a,b` for some), or with
/// `SNOW_FILM=1` frames at 30 fps; `SNOW_OFF=1` sets no parameters and sends no triggers.
fn snow(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BALL_R, LIFT_BALL_ONTO, LIFT_BALL_SECS, PACK_AHEAD, PACK_H, PACK_SNOW, ROLL_SNOW,
        ROLL_SPEED, SNOWBALL_RADIUS, ball_middle, lift_ball_at, snowball_at, snowball_flight_secs,
    };
    use engine_core::ecs::message::{MessageCursor, Messages};
    use engine_world::animation::{AnimationEvent, AnimationTrigger};
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("SNOW_OFF").is_ok();
    let film = std::env::var("SNOW_FILM").is_ok();
    let only = std::env::var("SNOW_ONLY").ok();
    let mut s = stage(width, height);
    // A grey winter day.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 22_000.0;
            l.color = [0.86, 0.9, 1.0];
            *t = Transform::default().looking_at(DVec3::new(-0.5, -0.45, -0.75), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(2100 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let k_of = |i: usize| people[i].1 as f64 / 1.8;
    let piece = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, material),
            ))
            .id()
    };
    let snow_white = || StandardMaterial::hex(0xf3f6fa).with_roughness(0.92);
    let ball = |s: &mut Stage, c: DVec3, r: f32| {
        piece(
            s,
            Shape::Sphere {
                radius: r,
                segments: 28,
            },
            snow_white(),
            Transform::from_translation(c),
        )
    };
    // The street: snow over everything, a trodden road, house fronts behind with snow on
    // their roofs and sills.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[
            ([60.0, 0.04, 40.0], DVec3::new(0.0, 0.02, -4.0), 0xeef2f7),
            ([60.0, 0.045, 2.6], DVec3::new(0.0, 0.022, 0.9), 0xd9dde3),
        ],
    );
    for (i, x) in [-6.5f64, -1.5, 3.5, 8.5].into_iter().enumerate() {
        let wall = [0x8a6f58, 0x9b8d7a, 0x7d6a5c, 0xa08668][i];
        boxes(
            &mut s,
            DVec3::new(x, 0.0, -6.5),
            0.0,
            false,
            &[
                ([4.6, 3.6, 0.4], DVec3::new(0.0, 1.8, 0.0), wall),
                ([4.9, 0.3, 1.6], DVec3::new(0.0, 3.75, 0.4), 0x4a3e36),
                ([4.95, 0.12, 1.65], DVec3::new(0.0, 3.96, 0.4), 0xf4f7fb),
                ([0.95, 1.9, 0.1], DVec3::new(-0.9, 0.95, 0.22), 0x4b3626),
                ([0.9, 0.8, 0.1], DVec3::new(1.1, 1.85, 0.22), 0x2c3440),
                ([1.0, 0.07, 0.2], DVec3::new(1.1, 1.43, 0.28), 0xf4f7fb),
                ([0.9, 0.8, 0.1], DVec3::new(-0.9, 2.95, 0.22), 0x2c3440),
            ],
        );
    }
    // A fence of posts along the road's far side, each capped with snow.
    for j in 0..16 {
        let x = -7.0 + j as f64 * 1.0;
        if (-3.4..-1.6).contains(&x) || (1.6..3.6).contains(&x) {
            continue;
        }
        boxes(
            &mut s,
            DVec3::new(x, 0.0, -3.9),
            0.0,
            false,
            &[
                ([0.1, 0.9, 0.1], DVec3::new(0.0, 0.45, 0.0), 0x5b4532),
                ([0.14, 0.06, 0.14], DVec3::new(0.0, 0.92, 0.0), 0xf4f7fb),
                ([1.0, 0.07, 0.05], DVec3::new(0.5, 0.7, 0.0), 0x5b4532),
                ([1.0, 0.04, 0.07], DVec3::new(0.5, 0.75, 0.0), 0xf4f7fb),
            ],
        );
    }
    // The finished snowman, with coal eyes, a carrot nose and stick arms; the packer before it.
    let man1 = DVec3::new(-2.6, 0.0, -2.4);
    let (r1, r2, r3) = (0.42f32, 0.3f32, 0.19f32);
    let c2 = man1 + DVec3::Y * (0.4 + r1 as f64 + r2 as f64 - 0.08);
    let c3 = c2 + DVec3::Y * (r2 as f64 + r3 as f64 - 0.05);
    ball(&mut s, man1 + DVec3::Y * 0.4, r1);
    ball(&mut s, c2, r2);
    ball(&mut s, c3, r3);
    let coal = || StandardMaterial::hex(0x1b1b1d).with_roughness(0.7);
    for (x, y) in [(-0.065, 0.05), (0.065, 0.05)] {
        piece(
            &mut s,
            Shape::Sphere {
                radius: 0.022,
                segments: 8,
            },
            coal(),
            Transform::from_translation(c3 + DVec3::new(x, y, r3 as f64 * 0.9)),
        );
    }
    for j in 0..3 {
        piece(
            &mut s,
            Shape::Sphere {
                radius: 0.025,
                segments: 8,
            },
            coal(),
            Transform::from_translation(c2 + DVec3::new(0.0, 0.12 - 0.11 * j as f64, 0.29)),
        );
    }
    piece(
        &mut s,
        Shape::Cone {
            radius: 0.025,
            height: 0.16,
            segments: 10,
        },
        StandardMaterial::hex(0xe07020).with_roughness(0.7),
        Transform::from_translation(c3 + DVec3::new(0.0, -0.01, r3 as f64 + 0.06))
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, Vec3::Z)),
    );
    for side in [-1.0f32, 1.0] {
        let d = Vec3::new(side, 0.5, -0.4).normalize();
        piece(
            &mut s,
            Shape::Cylinder {
                radius: 0.014,
                height: 0.6,
                segments: 6,
            },
            StandardMaterial::hex(0x4a3524).with_roughness(0.9),
            Transform::from_translation(c2 + (d * (r2 + 0.2)).as_dvec3())
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, d)),
        );
    }
    let k0 = k_of(0);
    let pack_world = 1.0;
    let packer_p = DVec3::new(
        man1.x,
        0.0,
        c2.z + r2 as f64 + PACK_AHEAD as f64 * k0 + 0.02,
    );
    let packer = spawn(&mut s, 0, packer_p, 0.0);
    // The second snowman's base, and the ball the lifter will set on it lying to his right.
    let k3 = k_of(3);
    let lifter_p = DVec3::new(2.9, 0.0, -1.9);
    let onto = lifter_p + LIFT_BALL_ONTO.as_dvec3() * k3;
    let base_r = 0.42f32;
    ball(
        &mut s,
        DVec3::new(onto.x, onto.y - base_r as f64, onto.z),
        base_r,
    );
    let lift_r = 0.29f32;
    let lifted = ball(
        &mut s,
        lifter_p + lift_ball_at(0.0, lift_r / k3 as f32).as_dvec3() * k3,
        lift_r,
    );
    let lifter = spawn(&mut s, 3, lifter_p, 0.0);
    // The boy rolling his ball along the road toward the right, the track behind it.
    let k11 = k_of(11);
    let boy_from = DVec3::new(-5.2, 0.0, 1.3);
    let boy = spawn(&mut s, 11, boy_from, -std::f32::consts::FRAC_PI_2);
    let roll_r = |t: f64| (0.15 + 0.012 * (t - 0.3).max(0.0)) as f32;
    let rolled = ball(&mut s, DVec3::ZERO, 1.0);
    let track = piece(
        &mut s,
        Shape::Cuboid {
            size: [1.0, 0.012, 1.0],
        },
        StandardMaterial::hex(0xcfd4db).with_roughness(0.95),
        Transform::default(),
    );
    // The snowball fight across the road: the girl on the left, the man on the right.
    let k4 = k_of(4);
    let k1 = k_of(1);
    let girl = spawn(
        &mut s,
        4,
        DVec3::new(-1.0, 0.0, 3.2),
        -std::f32::consts::FRAC_PI_2,
    );
    let dad = spawn(
        &mut s,
        1,
        DVec3::new(4.4, 0.0, 3.2),
        std::f32::consts::FRAC_PI_2,
    );
    let across = 5.4f64;
    // Each aims at the other's left shoulder, in its own frame.
    let girl_aim = Vec3::new(0.12, 1.4 / k4 as f32, -(across / k4) as f32);
    let dad_aim = Vec3::new(0.1, 1.0 / k1 as f32, -(across / k1) as f32);
    // Falling snow.
    let mut flakes: Vec<(Entity, DVec3, f64)> = (0..420)
        .map(|j| {
            let h = |m: f64| ((j as f64 * m).sin() * 43758.5453).fract().abs();
            let p = DVec3::new(
                -8.0 + 16.0 * h(12.9898),
                4.5 * h(78.233),
                -5.0 + 11.0 * h(37.719),
            );
            let e = piece(
                &mut s,
                Shape::Sphere {
                    radius: 0.011,
                    segments: 6,
                },
                StandardMaterial::hex(0xffffff)
                    .with_emissive([0.8, 0.85, 0.9], 0.6)
                    .with_roughness(0.9),
                Transform::from_translation(p),
            );
            (e, p, 0.55 + 0.4 * h(4.1414))
        })
        .collect();
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let place = |s: &mut Stage, e: Entity, t: Transform| {
        s.app
            .world
            .entity_mut(e)
            .insert((t, GlobalTransform::from(t)));
    };
    let lift_at = 3.0;
    let throws = [(girl, 1.0), (dad, 4.6), (girl, 8.0)];
    let last = 11.5;
    let mut cursor = MessageCursor::<AnimationEvent>::default();
    // Snowballs in flight (thrower, its frame then, aim, thrown at, the ball) and bursts.
    let mut flying: Vec<(Entity, Transform, f64, Vec3, f64, Entity)> = vec![];
    let mut bits: Vec<(Entity, DVec3, DVec3, f64)> = vec![];
    let mut boy_x = boy_from.x;
    // Cameras.
    let wide = (DVec3::new(0.6, 2.7, 10.5), DVec3::new(0.2, 0.9, -1.0));
    let fight = (DVec3::new(1.7, 1.7, 8.6), DVec3::new(1.7, 1.0, 3.0));
    let stills: Vec<(&str, f64)> = vec![
        ("street", 2.4),
        ("roll_a", 2.0),
        ("roll_front", 5.0),
        ("roll_b", 9.0),
        ("pack_pat", 2.2),
        ("pack_smooth", 2.95),
        ("pack_side", 3.6),
        ("lift_squat", lift_at + 0.85),
        ("lift_chest", lift_at + 1.45),
        ("lift_set", lift_at + 2.1),
        ("lift_done", lift_at + 3.0),
        ("throw_scoop", 1.0 + 0.62),
        ("throw_pack", 1.0 + 1.05),
        ("throw_wind", 1.0 + 1.55),
        ("throw_release", 1.0 + 1.8),
        ("fight_flight", 3.0),
        ("hit_flinch", 3.5),
        ("hit_brush", 4.15),
        ("dad_wind", 4.6 + 1.55),
        ("fight_back", 6.62),
        ("girl_hit", 7.0),
        ("girl_brush", 7.55),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if !off {
            if now(0.3) {
                set(&mut s, boy, ROLL_SNOW, 1.0);
                set(&mut s, packer, PACK_SNOW, 1.0);
                set(&mut s, packer, PACK_H, (pack_world / k0) as f32);
                set(&mut s, lifter, BALL_R, lift_r / k3 as f32);
            }
            if now(lift_at) {
                trigger(&mut s, lifter, "lift_ball");
            }
            for &(who, at) in &throws {
                if now(at) {
                    trigger(&mut s, who, "snowball");
                }
            }
            // The boy goes on at the rolling pace once he is bent to it; the ball grows.
            set(&mut s, boy, BALL_R, roll_r(t) / k11 as f32);
            if t > 0.75 {
                boy_x += ROLL_SPEED as f64 * k11 * STEP;
            }
        }
        {
            let r = roll_r(if off { 0.0 } else { t });
            let boy_t = Transform::from_translation(DVec3::new(boy_x, 0.0, boy_from.z))
                .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2));
            place(&mut s, boy, boy_t);
            let middle = boy_t.transform_point(ball_middle(r / k11 as f32).as_dvec3() * k11);
            let rr = r as f64;
            place(
                &mut s,
                rolled,
                Transform::from_translation(middle)
                    .with_scale(Vec3::splat(r))
                    .with_rotation(Quat::from_rotation_z(
                        -((middle.x - boy_from.x) / rr) as f32,
                    )),
            );
            let from = boy_from.x + 0.3;
            let len = (middle.x - from).max(0.01);
            place(
                &mut s,
                track,
                Transform::from_translation(DVec3::new(from + len * 0.5, 0.05, middle.z))
                    .with_scale(Vec3::new(len as f32, 1.0, (1.5 * rr) as f32)),
            );
        }
        if !off {
            // The lifter's ball in his hands.
            let u = t - lift_at;
            if (0.0..=LIFT_BALL_SECS as f64).contains(&u) {
                let p = lift_ball_at(u as f32, lift_r / k3 as f32).as_dvec3() * k3;
                place(&mut s, lifted, Transform::from_translation(lifter_p + p));
            }
        }
        s.app.update();
        let heard: Vec<(Entity, String)> = {
            let msgs = s.app.world.resource::<Messages<AnimationEvent>>();
            cursor
                .read(msgs)
                .map(|e| (e.entity, e.name.clone()))
                .collect()
        };
        for (e, name) in heard {
            if name == "snowball_release" {
                let frame = *s.app.world.get::<Transform>(e).unwrap();
                let (aim, k) = if e == girl {
                    (girl_aim, k4)
                } else {
                    (dad_aim, k1)
                };
                let b = ball(&mut s, frame.translation, SNOWBALL_RADIUS * k as f32);
                flying.push((e, frame, k, aim, t, b));
            }
        }
        flying.retain(|&(thrower, frame, k, aim, at, b)| {
            let u = (t - at) as f32;
            match snowball_at(u, aim) {
                Some(p) => {
                    let w = frame.transform_point(p.as_dvec3() * k);
                    place(&mut s, b, Transform::from_translation(w));
                    true
                }
                None => {
                    // It bursts where it hit and the one hit flinches.
                    let w = frame.transform_point(aim.as_dvec3() * k);
                    place(
                        &mut s,
                        b,
                        Transform::from_translation(w).with_scale(Vec3::ZERO),
                    );
                    for j in 0..14 {
                        let a = j as f64 * 2.39;
                        let v =
                            DVec3::new(0.9 * a.cos(), 0.6 + 0.5 * (j % 3) as f64, 0.9 * a.sin());
                        let c = ball(&mut s, w, 0.012 + 0.006 * (j % 3) as f32);
                        bits.push((c, w, v, t));
                    }
                    let _ = snowball_flight_secs(aim);
                    let hit = if thrower == girl { dad } else { girl };
                    trigger(&mut s, hit, "hit_by_snowball");
                    false
                }
            }
        });
        for (e, p, v, born) in bits.iter_mut() {
            let age = t - *born;
            v.y -= 9.81 * STEP;
            *p += *v * STEP;
            let gone = age > 0.6 || p.y < 0.03;
            let tr = &mut *s.app.world.get_mut::<Transform>(*e).unwrap();
            tr.translation = *p;
            tr.scale = if gone { Vec3::ZERO } else { Vec3::ONE };
        }
        for (j, (e, p, fall)) in flakes.iter_mut().enumerate() {
            p.y -= *fall * STEP;
            p.x += 0.12 * STEP * ((t * 0.7 + j as f64).sin());
            if p.y < 0.03 {
                p.y += 4.5;
            }
            s.app.world.get_mut::<Transform>(*e).unwrap().translation = *p;
        }
        if film {
            if f % 2 == 0 {
                s.shoot(
                    &out.join(format!("snow_{:03}.png", f / 2)),
                    DVec3::new(0.6, 2.9, 11.5),
                    DVec3::new(0.2, 0.9, -0.6),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let near = |s: &Stage, e: Entity, side: DVec3, up: f64, look: DVec3| {
                let p = s.at(e);
                (p + side + DVec3::Y * up, p + look)
            };
            let (eye, target) = match name {
                "street" => wide,
                "roll_a" | "roll_b" => near(
                    &s,
                    boy,
                    DVec3::new(0.9, 0.0, 2.6),
                    0.9,
                    DVec3::new(0.45, 0.45, 0.0),
                ),
                "roll_front" => near(
                    &s,
                    boy,
                    DVec3::new(2.9, 0.0, 0.9),
                    0.75,
                    DVec3::new(0.45, 0.4, 0.0),
                ),
                "pack_pat" | "pack_smooth" => near(
                    &s,
                    packer,
                    DVec3::new(1.5, 0.0, -1.2),
                    1.5,
                    DVec3::new(0.0, 1.0, -0.5),
                ),
                "pack_side" => near(
                    &s,
                    packer,
                    DVec3::new(2.3, 0.0, -0.3),
                    1.2,
                    DVec3::new(0.0, 0.95, -0.45),
                ),
                "lift_squat" | "lift_chest" | "lift_set" | "lift_done" => near(
                    &s,
                    lifter,
                    DVec3::new(1.9, 0.0, -1.5),
                    1.25,
                    DVec3::new(-0.2, 0.75, -0.4),
                ),
                "throw_scoop" | "throw_pack" | "throw_wind" | "throw_release" | "girl_hit"
                | "girl_brush" => near(
                    &s,
                    girl,
                    DVec3::new(1.4, 0.0, 2.1),
                    0.9,
                    DVec3::new(0.3, 0.75, 0.0),
                ),
                "hit_flinch" | "hit_brush" | "dad_wind" => near(
                    &s,
                    dad,
                    DVec3::new(-1.5, 0.0, 2.2),
                    1.1,
                    DVec3::new(-0.2, 1.2, 0.0),
                ),
                _ => fight,
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Stealth takedowns from behind in a castle yard at sundown: on the left a guard is choked
/// out and laid on his side, in the middle one is knocked out with a hammer fist to the back
/// of the head, on the right one is silenced with a hand over the mouth and a dagger under the
/// ribs; each attacker stands `TAKEDOWN_BEHIND` behind its victim and both triggers go on the
/// same frame. Stills at their own moments (`TAKEDOWNS_ONLY=a,b` for some), or with
/// `TAKEDOWNS_FILM=1` frames at 30 fps (the camera gliding from pair to pair);
/// `TAKEDOWNS_OFF=1` sends no triggers.
fn takedowns(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{TAKEDOWN_BEHIND, Takedown};
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("TAKEDOWNS_OFF").is_ok();
    let film = std::env::var("TAKEDOWNS_FILM").is_ok();
    let only = std::env::var("TAKEDOWNS_ONLY").ok();
    let mut s = stage(width, height);
    // A low, warm sun over the wall.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 7_000.0;
            l.color = [1.0, 0.74, 0.5];
            *t = Transform::default().looking_at(DVec3::new(-0.75, -0.3, -0.55), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3| {
        let (path, h) = &people[i];
        s.person(
            p,
            BodyRequest::human(2300 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        )
    };
    // The yard: flagstones, the curtain wall behind with its walkway and merlons, a tower
    // corner on the left, crates and barrels against the wall, torches in brackets.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 30.0], DVec3::new(0.0, 0.02, -3.0), 0x6f6a61)],
    );
    let stone = 0x837c70;
    let mut wall = vec![
        ([18.0, 4.2, 0.9], DVec3::new(0.0, 2.1, -4.6), stone),
        ([18.0, 0.25, 1.6], DVec3::new(0.0, 3.0, -3.8), 0x6a6258),
        ([3.2, 6.2, 3.2], DVec3::new(-7.2, 3.1, -4.2), 0x787166),
        ([0.9, 3.0, 0.5], DVec3::new(-1.2, 1.5, -4.14), 0x2d2620),
    ];
    for j in 0..12 {
        wall.push((
            [0.8, 0.7, 0.9],
            DVec3::new(-5.4 + j as f64 * 1.4, 4.55, -4.6),
            stone,
        ));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &wall);
    // Flagstone joints.
    for j in 0..14 {
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[
                (
                    [16.0, 0.006, 0.03],
                    DVec3::new(0.0, 0.043, -4.0 + j as f64 * 0.7),
                    0x57524a,
                ),
                (
                    [0.03, 0.006, 10.0],
                    DVec3::new(-7.0 + j as f64 * 1.1, 0.043, 0.5),
                    0x57524a,
                ),
            ],
        );
    }
    for (x, z, sz, c) in [
        (-5.2, -3.6, [0.8f32, 0.8, 0.8], 0x7a5a3a),
        (-4.4, -3.7, [0.6, 0.6, 0.6], 0x6e5034),
        (-5.0, -3.5, [0.5, 0.5, 0.5], 0x86663f),
        (4.8, -3.6, [1.1, 0.7, 0.7], 0x6e5034),
    ] {
        let y = if c == 0x86663f {
            1.05
        } else {
            sz[1] as f64 * 0.5
        };
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[(sz, DVec3::new(x, y, z), c)],
        );
    }
    let piece = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, material),
            ))
            .id()
    };
    for (x, z) in [(5.9, -3.7), (6.6, -3.5), (6.2, -2.9)] {
        piece(
            &mut s,
            Shape::Cylinder {
                radius: 0.3,
                height: 0.85,
                segments: 18,
            },
            StandardMaterial::hex(0x6b4a2c).with_roughness(0.8),
            Transform::from_translation(DVec3::new(x, 0.43, z)),
        );
    }
    for x in [-3.9f64, 1.3, 5.2] {
        let at = DVec3::new(x, 2.3, -4.1);
        piece(
            &mut s,
            Shape::Cuboid {
                size: [0.06, 0.5, 0.06],
            },
            StandardMaterial::hex(0x2b2b2d).with_roughness(0.6),
            Transform::from_translation(at),
        );
        piece(
            &mut s,
            Shape::Sphere {
                radius: 0.07,
                segments: 10,
            },
            StandardMaterial::hex(0xffb050).with_emissive([1.0, 0.55, 0.2], 9.0),
            Transform::from_translation(at + DVec3::Y * 0.3),
        );
        let lt = Transform::from_translation(at + DVec3::new(0.0, 0.35, 0.25));
        s.app.world.spawn((
            lt,
            GlobalTransform::from(lt),
            PointLight {
                color: [1.0, 0.6, 0.28],
                intensity_lm: 1200.0,
                range: 9.0,
                radius: 0.06,
            },
        ));
    }
    // The pairs: (kind, attacker, victim, x, when it starts).
    let pairs = [
        (Takedown::Choke, 6usize, 1usize, -2.6f64, 0.5f64),
        (Takedown::Knockout, 5, 3, 0.0, 5.2),
        (Takedown::Lethal, 8, 10, 2.6, 7.3),
    ];
    let z = -1.3;
    let mut bodies = vec![];
    for &(kind, a, v, x, at) in &pairs {
        let k = people[a].1 as f64 / 1.8;
        let victim = spawn(&mut s, v, DVec3::new(x, 0.0, z));
        let attacker = spawn(
            &mut s,
            a,
            DVec3::new(x, 0.0, z + TAKEDOWN_BEHIND as f64 * k),
        );
        bodies.push((kind, attacker, victim, x, at));
    }
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let last = 11.0;
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 0.3),
        ("choke_grab", 0.5 + 0.4),
        ("choke_kick", 0.5 + 0.95),
        ("choke_front", 0.5 + 1.6),
        ("choke_squeeze", 0.5 + 2.1),
        ("choke_limp", 0.5 + 2.8),
        ("choke_lower", 0.5 + 3.3),
        ("choke_down", 0.5 + 4.2),
        ("ko_wind", 5.2 + 0.3),
        ("ko_hit", 5.2 + 0.45),
        ("ko_knees", 5.2 + 0.82),
        ("ko_topple", 5.2 + 1.0),
        ("ko_down", 5.2 + 1.6),
        ("lethal_grab", 7.3 + 0.35),
        ("lethal_stab", 7.3 + 0.64),
        ("lethal_front", 7.3 + 0.9),
        ("lethal_sag", 7.3 + 1.35),
        ("lethal_lower", 7.3 + 1.75),
        ("lethal_down", 7.3 + 2.6),
        ("yard_after", 10.8),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if !off {
            for &(kind, attacker, victim, _, at) in &bodies {
                if now(at) {
                    trigger(&mut s, attacker, kind.attacker_clip());
                    trigger(&mut s, victim, kind.victim_clip());
                }
            }
        }
        s.app.update();
        let pair_x = |i: usize| bodies[i].3;
        if film {
            if f % 2 == 0 {
                // Gliding from pair to pair as each one starts.
                let w = |a: f64, b: f64| ((t - a) / (b - a)).clamp(0.0, 1.0);
                let ease = |u: f64| u * u * (3.0 - 2.0 * u);
                let x = pair_x(0)
                    + (pair_x(1) - pair_x(0)) * ease(w(4.6, 5.3))
                    + (pair_x(2) - pair_x(1)) * ease(w(6.7, 7.4));
                let focus = DVec3::new(x, 0.0, z);
                s.shoot(
                    &out.join(format!("takedowns_{:03}.png", f / 2)),
                    focus + DVec3::new(2.4, 1.55, 2.6),
                    focus + DVec3::new(-0.15, 0.8, 0.15),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let pair = if name.starts_with("choke") {
                0
            } else if name.starts_with("ko") {
                1
            } else {
                2
            };
            let c = DVec3::new(pair_x(pair), 0.0, z);
            let (eye, target) = match name {
                "yard" | "yard_after" => (DVec3::new(1.2, 2.6, 6.2), DVec3::new(0.0, 0.8, -1.4)),
                "choke_front" | "lethal_front" => (
                    c + DVec3::new(0.9, 1.5, -2.1),
                    c + DVec3::new(0.0, 1.3, 0.15),
                ),
                "choke_lower" | "lethal_lower" => (
                    c + DVec3::new(1.5, 1.7, 1.9),
                    c + DVec3::new(-0.1, 0.4, -0.1),
                ),
                // From the front, where the body lies facing.
                "choke_down" => (
                    c + DVec3::new(-0.9, 1.5, -2.3),
                    c + DVec3::new(-0.3, 0.3, 0.05),
                ),
                "lethal_down" => (
                    c + DVec3::new(0.9, 1.5, -2.3),
                    c + DVec3::new(0.3, 0.3, 0.05),
                ),
                "ko_down" => (
                    c + DVec3::new(1.8, 1.4, -1.5),
                    c + DVec3::new(0.0, 0.3, -0.5),
                ),
                "ko_knees" | "ko_topple" => (
                    c + DVec3::new(2.4, 1.3, 0.3),
                    c + DVec3::new(0.0, 0.6, -0.3),
                ),
                _ => (
                    c + DVec3::new(2.1, 1.45, 0.9),
                    c + DVec3::new(0.0, 1.1, 0.25),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Traps in a pine wood of an afternoon: a trapper sets a spring trap and later takes it back,
/// a tinker winds a clockwork decoy and lets it walk off, a man caught by the leg hauls and
/// pries at the jaws, wrenches twice and tears free, and a woman shut in a cage shakes its
/// bars. Stills at their own moments (`TRAPS_ONLY=a,b` for some), or with `TRAPS_FILM=1`
/// frames at 30 fps; `TRAPS_OFF=1` sends no triggers and sets no params.
fn traps(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        CAGED, CAUGHT_FOOT, CAUGHT_LEG, DECOY_DOWN_AT, DECOY_KEY, DECOY_LET_GO_AT, DECOY_MIDDLE,
        DEVICE_AT, DEVICE_DOWN_AT, DEVICE_TAKEN_AT,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("TRAPS_OFF").is_ok();
    let film = std::env::var("TRAPS_FILM").is_ok();
    let only = std::env::var("TRAPS_ONLY").ok();
    let mut s = stage(width, height);
    // A low, warm sun slanting through the trunks.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 16_000.0;
            l.color = [1.0, 0.8, 0.58];
            *t = Transform::default().looking_at(DVec3::new(-0.8, -0.38, -0.45), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3| {
        let (path, h) = &people[i];
        s.person(
            p,
            BodyRequest::human(2600 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        )
    };
    let solid = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, material),
            ))
            .id()
    };
    let cyl = |r: f32, h: f32| Shape::Cylinder {
        radius: r,
        height: h,
        segments: 16,
    };
    let ring = |r: f32, t: f32| Shape::Torus {
        radius: r,
        tube: t,
        segments: 18,
    };
    let bark = || StandardMaterial::hex(0x4b3b2d).with_roughness(0.95);
    let iron = || {
        StandardMaterial::hex(0x3d3a37)
            .with_metallic(0.8)
            .with_roughness(0.55)
    };
    let brass = || {
        StandardMaterial::hex(0xb08a3e)
            .with_metallic(1.0)
            .with_roughness(0.35)
    };
    let wood = || StandardMaterial::hex(0x7a5a3a).with_roughness(0.85);
    // The forest floor: needles and leaf litter, mossy patches.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[([60.0, 0.01, 60.0], DVec3::new(0.0, 0.005, -4.0), 0x3b3626)],
    );
    for (x, z, w, d, c) in [
        (-3.4, 1.2, 2.2, 1.6, 0x3a4426u32),
        (1.4, -2.2, 2.8, 1.4, 0x374124),
        (5.6, 1.4, 1.8, 2.0, 0x3a4426),
        (-0.6, 2.6, 1.6, 1.2, 0x4a3d2a),
        (3.8, -3.6, 2.4, 1.6, 0x4a3d2a),
    ] {
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[([w, 0.012, d], DVec3::new(x, 0.008, z), c)],
        );
    }
    // Pines: tall trunks, the lowest boughs as dark cones high up.
    for (x, z, r) in [
        (-5.6, -4.0, 0.3),
        (-2.2, -5.8, 0.24),
        (1.0, -6.6, 0.34),
        (4.2, -5.2, 0.26),
        (7.4, -3.2, 0.3),
        (-7.8, -0.6, 0.22),
        (9.2, 0.8, 0.28),
        (-4.0, -8.5, 0.3),
        (6.0, -8.8, 0.32),
    ] {
        solid(
            &mut s,
            cyl(r, 14.0),
            bark(),
            Transform::from_translation(DVec3::new(x, 7.0, z)),
        );
        for (y, cr) in [(6.0, 1.8f32), (8.0, 1.5), (10.0, 1.1)] {
            solid(
                &mut s,
                Shape::Cone {
                    radius: cr,
                    height: 2.6,
                    segments: 14,
                },
                StandardMaterial::hex(0x2c3a24).with_roughness(0.9),
                Transform::from_translation(DVec3::new(x, y, z)),
            );
        }
    }
    // A fallen trunk, a stump with the tinker's things on it, ferns, stones.
    solid(
        &mut s,
        cyl(0.24, 4.2),
        bark(),
        Transform::from_translation(DVec3::new(-1.0, 0.24, -2.8)).with_rotation(
            Quat::from_rotation_y(0.25) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        ),
    );
    let stump = DVec3::new(1.3, 0.0, 1.0);
    solid(
        &mut s,
        cyl(0.32, 0.5),
        bark(),
        Transform::from_translation(stump + DVec3::Y * 0.25),
    );
    solid(
        &mut s,
        Shape::Cuboid {
            size: [0.3, 0.12, 0.2],
        },
        wood(),
        Transform::from_translation(stump + DVec3::new(-0.05, 0.56, 0.02)),
    );
    for (dx, dz) in [(0.12, -0.1), (0.16, 0.08)] {
        solid(
            &mut s,
            Shape::Cylinder {
                radius: 0.02,
                height: 0.14,
                segments: 8,
            },
            brass(),
            Transform::from_translation(stump + DVec3::new(dx, 0.57, dz))
                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        );
    }
    for (x, z, h) in [
        (-4.4, -1.0, 0.7),
        (-3.6, -1.6, 0.5),
        (3.6, -1.8, 0.6),
        (-1.6, 1.8, 0.45),
        (6.8, -1.4, 0.65),
        (0.6, -3.4, 0.55),
        (-5.2, 1.4, 0.6),
        (7.4, 1.6, 0.5),
    ] {
        // A fern: fronds arching out from the crown, each a thin blade tipped up and out.
        let n = 9;
        for k in 0..n {
            let a = k as f32 / n as f32 * std::f32::consts::TAU + x as f32;
            let len = h * (0.85 + 0.3 * ((k * 7 % 5) as f32 / 5.0));
            let tilt = 0.55 + 0.25 * ((k * 3 % 4) as f32 / 4.0);
            let r = Quat::from_rotation_y(-a) * Quat::from_rotation_z(tilt);
            let mid = r * Vec3::new(len * 0.5, 0.0, 0.0);
            solid(
                &mut s,
                Shape::Cuboid {
                    size: [len, 0.008, 0.11],
                },
                StandardMaterial::hex(if k % 2 == 0 { 0x2a3d1b } else { 0x324a20 })
                    .with_roughness(0.85),
                Transform::from_translation(DVec3::new(x, 0.03, z) + mid.as_dvec3())
                    .with_rotation(r),
            );
        }
    }
    for (x, z, r) in [
        (-2.0, 0.9, 0.16),
        (3.4, 1.0, 0.2),
        (0.4, -1.6, 0.12),
        (6.2, 0.2, 0.18),
    ] {
        solid(
            &mut s,
            Shape::Sphere {
                radius: r,
                segments: 12,
            },
            StandardMaterial::hex(0x6d6a63).with_roughness(0.9),
            Transform::from_translation(DVec3::new(x, r as f64 * 0.6, z)),
        );
    }
    // The people: (who, where).
    let setter_at = DVec3::new(-2.8, 0.0, 0.0);
    let tinker_at = DVec3::new(-0.2, 0.0, 0.3);
    let caught_at = DVec3::new(2.4, 0.0, 0.0);
    let caged_at = DVec3::new(5.1, 0.0, -0.4);
    let setter = spawn(&mut s, 6, setter_at);
    let tinker = spawn(&mut s, 0, tinker_at);
    let caught = spawn(&mut s, 3, caught_at);
    let caged = spawn(&mut s, 2, caged_at);
    let k = |i: usize| people[i].1 as f64 / 1.8;
    // A device's pieces: (shape, material, place in its frame).
    type Pieces = Vec<(Shape, StandardMaterial, Transform)>;
    let at_ = |x: f64, y: f64, z: f64| Transform::from_translation(DVec3::new(x, y, z));
    let trap_open: Pieces = vec![
        (
            Shape::Cylinder {
                radius: 0.09,
                height: 0.03,
                segments: 14,
            },
            iron(),
            at_(0.0, 0.015, 0.0),
        ),
        (ring(0.18, 0.011), iron(), at_(0.0, 0.03, 0.0)),
        (
            Shape::Cuboid {
                size: [0.5, 0.02, 0.04],
            },
            iron(),
            at_(0.0, 0.02, 0.0),
        ),
        (
            Shape::Cuboid {
                size: [0.012, 0.012, 0.45],
            },
            iron(),
            at_(0.0, 0.01, 0.3),
        ),
        (
            Shape::Cylinder {
                radius: 0.018,
                height: 0.2,
                segments: 8,
            },
            iron(),
            at_(0.0, 0.05, 0.52),
        ),
    ];
    // Shut round a shin: the jaws stand up over the plate.
    let mut trap_shut: Pieces = vec![trap_open[0], trap_open[3], trap_open[4]];
    for (x, tilt) in [(-0.012f64, 0.08f32), (0.012, -0.08)] {
        trap_shut.push((
            ring(0.16, 0.011),
            iron(),
            at_(x, 0.16, 0.0).with_rotation(
                Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) * Quat::from_rotation_x(tilt),
            ),
        ));
    }
    let decoy: Pieces = vec![
        (
            Shape::Cylinder {
                radius: 0.11,
                height: 0.28,
                segments: 14,
            },
            brass(),
            at_(0.0, DECOY_MIDDLE as f64, 0.0).with_rotation(Quat::from_rotation_x(0.12)),
        ),
        (
            Shape::Sphere {
                radius: 0.08,
                segments: 12,
            },
            brass(),
            at_(0.0, 0.46, -0.02),
        ),
        (
            Shape::Cuboid {
                size: [0.05, 0.02, 0.01],
            },
            StandardMaterial::hex(0xe6b34d).with_emissive([1.0, 0.75, 0.35], 4.0),
            at_(0.0, 0.47, -0.085),
        ),
        (
            ring(0.07, 0.015),
            iron(),
            at_(-0.12, 0.075, 0.0)
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
        ),
        (
            ring(0.07, 0.015),
            iron(),
            at_(0.12, 0.075, 0.0).with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
        ),
    ];
    let key: Pieces = vec![(
        ring(0.04, 0.008),
        iron(),
        Transform::from_translation(DECOY_KEY.as_dvec3())
            .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
    )];
    let mut cage: Pieces = vec![];
    {
        let (hx, h, hz) = (0.45f64, 0.8f64, 0.6f64);
        let bx = |x: f32, y: f32, z: f32| Shape::Cuboid { size: [x, y, z] };
        for (x, z) in [(-hx, -hz), (hx, -hz), (-hx, hz), (hx, hz)] {
            cage.push((bx(0.035, h as f32, 0.035), iron(), at_(x, h * 0.5, z)));
        }
        for z in [-hz, hz] {
            cage.push((bx(hx as f32 * 2.0, 0.03, 0.03), iron(), at_(0.0, h, z)));
        }
        for x in [-hx, hx] {
            cage.push((bx(0.03, 0.03, hz as f32 * 2.0), iron(), at_(x, h, 0.0)));
            for j in 1..6 {
                let z = -hz + 2.0 * hz * j as f64 / 6.0;
                cage.push((cyl(0.008, h as f32), iron(), at_(x, h * 0.5, z)));
            }
        }
        for j in 1..5 {
            let x = -hx + 2.0 * hx * j as f64 / 5.0;
            cage.push((cyl(0.008, h as f32), iron(), at_(x, h * 0.5, hz)));
            cage.push((bx(0.012, 0.012, hz as f32 * 2.0), iron(), at_(x, h, 0.0)));
        }
        // The door down, barred.
        cage.push((
            bx(hx as f32 * 2.0, 0.03, 0.03),
            iron(),
            at_(0.0, h - 0.02, -hz),
        ));
        cage.push((bx(hx as f32 * 2.0, 0.03, 0.03), iron(), at_(0.0, 0.03, -hz)));
        for j in 0..7 {
            let x = -hx + 0.06 + (2.0 * hx - 0.12) * j as f64 / 6.0;
            cage.push((cyl(0.009, h as f32), iron(), at_(x, h * 0.5, -hz)));
        }
        cage.push((bx(0.3, 0.015, 0.3), wood(), at_(0.0, 0.01, 0.0)));
    }
    // Spawned hidden; placed by `put` (a frame, or None to hide).
    let make = |s: &mut Stage, pieces: &Pieces| -> Vec<(Entity, Transform)> {
        pieces
            .iter()
            .map(|(shape, m, local)| {
                let e = solid(s, *shape, *m, at_(0.0, -50.0, 0.0));
                (e, *local)
            })
            .collect()
    };
    let put = |s: &mut Stage, group: &[(Entity, Transform)], frame: Option<Transform>| {
        for &(e, local) in group {
            let t = match frame {
                Some(f) => Transform::from_translation(
                    f.translation + (f.rotation * local.translation.as_vec3()).as_dvec3(),
                )
                .with_rotation(f.rotation * local.rotation),
                None => at_(0.0, -50.0, 0.0),
            };
            s.app
                .world
                .entity_mut(e)
                .insert((t, GlobalTransform::from(t)));
        }
    };
    let set_trap = make(&mut s, &trap_open);
    let shut_trap = make(&mut s, &trap_shut);
    let shut_left = make(&mut s, &trap_shut);
    let walker = make(&mut s, &decoy);
    let walker_key = make(&mut s, &key);
    let the_cage = make(&mut s, &cage);
    let trap_spot = setter_at + DEVICE_AT.as_dvec3() * k(6);
    let decoy_spot = tinker_at + DEVICE_AT.as_dvec3() * k(0);
    let foot = caught_at + CAUGHT_FOOT.as_dvec3() * k(3);
    let foot = DVec3::new(foot.x, 0.0, foot.z);
    put(&mut s, &shut_trap, Some(at_(foot.x, 0.0, foot.z)));
    put(&mut s, &the_cage, Some(at_(caged_at.x, 0.0, caged_at.z)));
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let param = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    if !off {
        param(&mut s, caught, CAUGHT_LEG, 1.0);
        param(&mut s, caged, CAGED, 1.0);
    }
    let (set_at, take_at, wind_at) = (0.5, 5.0, 0.8);
    let wrenches = [2.4, 4.3];
    let free_at = 6.6;
    let last = 9.2;
    let stills: Vec<(&str, f64)> = vec![
        ("camp", 0.3),
        ("set_carry", set_at + 0.35),
        ("set_kneel", set_at + 1.0),
        ("set_down", set_at + 1.3),
        ("set_press", set_at + 1.68),
        ("set_rise", set_at + 2.75),
        ("wind_carry", wind_at + 0.4),
        ("wind_down", wind_at + 1.2),
        ("wind_key", wind_at + 2.1),
        ("wind_front", wind_at + 2.45),
        ("wind_go", wind_at + 4.0),
        ("caught_haul", 1.1),
        ("caught_pry", 2.0),
        ("caught_front", 1.75),
        ("wrench", wrenches[0] + 0.45),
        ("wrench_free", free_at + 0.62),
        ("free_after", free_at + 1.7),
        ("caged_shake", 1.2),
        ("caged_slump", 3.0),
        ("caged_side", 2.2),
        ("take_reach", take_at + 1.3),
        ("take_carry", take_at + 2.45),
        ("camp_after", 9.0),
    ];
    let mut warmed = false;
    let mut walker_t = 0.0f64;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if !off {
            if now(set_at) {
                trigger(&mut s, setter, "set_device");
            }
            if now(take_at) {
                trigger(&mut s, setter, "take_device");
            }
            if now(wind_at) {
                trigger(&mut s, tinker, "wind_decoy");
            }
            for &w in &wrenches {
                if now(w) {
                    trigger(&mut s, caught, "wrench");
                }
            }
            if now(free_at) {
                trigger(&mut s, caught, "wrench_free");
                param(&mut s, caught, CAUGHT_LEG, 0.0);
            }
        }
        // The devices where they lie, by the clips' clocks.
        if !off {
            let down = t >= set_at + DEVICE_DOWN_AT as f64 && t < take_at + DEVICE_TAKEN_AT as f64;
            put(
                &mut s,
                &set_trap,
                down.then(|| at_(trap_spot.x, 0.0, trap_spot.z)),
            );
            if now(free_at + 0.45) {
                // The foot out: the jaws stay shut on nothing.
                put(&mut s, &shut_trap, None);
                put(&mut s, &shut_left, Some(at_(foot.x, 0.0, foot.z)));
            }
            let wd = wind_at + DECOY_DOWN_AT as f64;
            let go = wind_at + DECOY_LET_GO_AT as f64;
            let key_turn = if t >= wd && t < go {
                // Turned by the winding hand, a quarter at each turn.
                ((t - wd) / 0.35).floor() * 1.4
            } else {
                0.0
            };
            if t >= go {
                walker_t += STEP;
            }
            let walk = DVec3::new(0.08 * (walker_t * 1.3).sin(), 0.0, -0.32 * walker_t);
            let frame = (t >= wd).then(|| {
                let p = decoy_spot + walk;
                at_(p.x, 0.0, p.z)
                    .with_rotation(Quat::from_rotation_y(0.15 * (walker_t * 1.3).cos() as f32))
            });
            put(&mut s, &walker, frame);
            let spin = key_turn + walker_t * 3.0;
            put(
                &mut s,
                &walker_key,
                frame.map(|f| {
                    let k = DECOY_KEY.as_dvec3();
                    let pivot = f.translation + (f.rotation * k.as_vec3()).as_dvec3();
                    Transform::from_translation(pivot - k)
                        .with_rotation(f.rotation * Quat::from_rotation_z(spin as f32))
                }),
            );
        }
        s.app.update();
        if film {
            if f % 2 == 0 {
                // Gliding along the wood from the trapper to the cage.
                let u = (t / last).clamp(0.0, 1.0);
                let ease = u * u * (3.0 - 2.0 * u);
                let x = setter_at.x - 0.4 + (caged_at.x - setter_at.x + 0.6) * ease;
                let focus = DVec3::new(x, 0.0, -0.3);
                s.shoot(
                    &out.join(format!("traps_{:03}.png", f / 2)),
                    focus + DVec3::new(1.6, 1.7, 3.6),
                    focus + DVec3::new(0.0, 0.55, -0.2),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let c = if name.starts_with("set") || name.starts_with("take") {
                setter_at
            } else if name.starts_with("wind") {
                tinker_at
            } else if name.starts_with("caught") || name.contains("free") || name == "wrench" {
                caught_at
            } else if name.starts_with("caged") {
                caged_at
            } else {
                DVec3::ZERO
            };
            let (eye, target) = match name {
                "camp" | "camp_after" => (DVec3::new(1.2, 3.0, 10.5), DVec3::new(1.1, 0.5, -0.5)),
                "wind_front" => (
                    c + DVec3::new(0.7, 0.9, -2.6),
                    c + DVec3::new(0.0, 0.35, -0.8),
                ),
                "wind_go" => (
                    c + DVec3::new(2.6, 1.5, 1.0),
                    c + DVec3::new(0.0, 0.5, -1.2),
                ),
                "set_carry" | "set_rise" | "take_carry" | "wind_carry" => (
                    c + DVec3::new(2.1, 1.4, 0.4),
                    c + DVec3::new(0.0, 0.85, -0.4),
                ),
                n if n.starts_with("set") || n.starts_with("take") => (
                    c + DVec3::new(1.5, 1.35, -1.5),
                    c + DVec3::new(0.0, 0.35, -0.7),
                ),
                n if n.starts_with("wind") => (
                    c + DVec3::new(2.0, 1.25, 0.2),
                    c + DVec3::new(0.0, 0.5, -0.65),
                ),
                "caught_front" | "wrench" => (
                    c + DVec3::new(1.3, 1.2, -2.3),
                    c + DVec3::new(-0.05, 0.65, 0.0),
                ),
                "caged_side" => (
                    c + DVec3::new(2.0, 1.0, -0.5),
                    c + DVec3::new(0.0, 0.4, -0.15),
                ),
                n if n.starts_with("caged") => (
                    c + DVec3::new(0.7, 0.95, -2.5),
                    c + DVec3::new(0.0, 0.4, -0.2),
                ),
                _ => (
                    c + DVec3::new(2.0, 1.3, 1.0),
                    c + DVec3::new(-0.05, 0.6, 0.0),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Bodies carried off by night in a guardhouse yard: three guards lie where they were taken
/// down (out cold on his side, out cold face down, dead on his side). On the left one is
/// hauled up over a shoulder, carried across the yard and laid back down on his side; in the
/// middle one face down is lifted and dumped onto a straw cart; on the right a dead one is
/// lifted and laid on his other side. Stills at their own moments (`CARRY_ONLY=a,b` for
/// some), or with `CARRY_FILM=1` frames at 30 fps; `CARRY_OFF=1` sends no carry triggers and
/// sets no params (the bodies still fall).
fn carry(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        CARRYING_BODY, DEAD, DUMP_AHEAD, LIFT_FROM, PUT_DOWN_SECS, Takedown, lift_from, lift_turn,
        put_down_root,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("CARRY_OFF").is_ok();
    let film = std::env::var("CARRY_FILM").is_ok();
    let only = std::env::var("CARRY_ONLY").ok();
    let mut s = stage(width, height);
    // Moonlight, cold and dim; torches carry the yard.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 900.0;
            l.color = [0.62, 0.72, 1.0];
            *t = Transform::default().looking_at(DVec3::new(0.5, -0.6, -0.6), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(2700 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let solid = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, material),
        ));
    };
    // The yard: cobbles, the guardhouse wall behind with a door and a barred window, a
    // trestle with a lantern, the straw cart.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 30.0], DVec3::new(0.0, 0.02, -3.0), 0x5d5850)],
    );
    for j in 0..16 {
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[
                (
                    [16.0, 0.006, 0.025],
                    DVec3::new(0.0, 0.043, -4.0 + j as f64 * 0.5),
                    0x46423c,
                ),
                (
                    [0.025, 0.006, 9.0],
                    DVec3::new(-7.0 + j as f64 * 0.9, 0.043, 0.5),
                    0x46423c,
                ),
            ],
        );
    }
    let stone = 0x77705f;
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([18.0, 4.0, 0.8], DVec3::new(0.0, 2.0, -4.2), stone),
            ([1.1, 2.2, 0.1], DVec3::new(-0.6, 1.1, -3.76), 0x3a2a1c),
            ([1.3, 0.12, 0.2], DVec3::new(-0.6, 2.26, -3.72), 0x5c5446),
            ([0.9, 0.7, 0.06], DVec3::new(2.6, 2.0, -3.78), 0x1a1612),
            ([18.2, 0.3, 1.1], DVec3::new(0.0, 4.1, -4.1), 0x4a3a2c),
        ],
    );
    for j in 0..5 {
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[(
                [0.04, 0.7, 0.04],
                DVec3::new(2.28 + j as f64 * 0.16, 2.0, -3.74),
                0x2a2826,
            )],
        );
    }
    // The straw cart the middle body is dumped onto: a low bed on two wheels, heaped straw.
    let cart = DVec3::new(0.44 + DUMP_AHEAD as f64 + 0.5, 0.0, 1.2);
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([1.1, 0.06, 1.0], cart + DVec3::new(0.0, 0.2, 0.0), 0x6a4c30),
            (
                [1.1, 0.12, 0.05],
                cart + DVec3::new(0.0, 0.28, 0.5),
                0x5c4128,
            ),
            (
                [1.1, 0.12, 0.05],
                cart + DVec3::new(0.0, 0.28, -0.5),
                0x5c4128,
            ),
            (
                [1.0, 0.1, 0.94],
                cart + DVec3::new(0.0, 0.27, 0.0),
                0xa8904e,
            ),
            (
                [0.7, 0.08, 0.7],
                cart + DVec3::new(0.1, 0.34, 0.05),
                0xb59a55,
            ),
            (
                [1.6, 0.05, 0.06],
                cart + DVec3::new(1.2, 0.22, 0.3),
                0x5c4128,
            ),
            (
                [1.6, 0.05, 0.06],
                cart + DVec3::new(1.2, 0.22, -0.3),
                0x5c4128,
            ),
        ],
    );
    for z in [-0.56f64, 0.56] {
        let t = Transform::from_translation(cart + DVec3::new(0.0, 0.2, z))
            .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
        solid(
            &mut s,
            Shape::Cylinder {
                radius: 0.2,
                height: 0.06,
                segments: 18,
            },
            StandardMaterial::hex(0x4a3420).with_roughness(0.9),
            t,
        );
    }
    // Barrels, a trestle with a lantern.
    for (x, z) in [(-5.6, -3.4), (-5.0, -3.5), (5.2, -3.3)] {
        solid(
            &mut s,
            Shape::Cylinder {
                radius: 0.3,
                height: 0.85,
                segments: 18,
            },
            StandardMaterial::hex(0x5b3e26).with_roughness(0.8),
            Transform::from_translation(DVec3::new(x, 0.43, z)),
        );
    }
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([1.6, 0.06, 0.6], DVec3::new(-2.4, 0.78, -3.3), 0x6a4c30),
            ([0.06, 0.75, 0.5], DVec3::new(-3.1, 0.38, -3.3), 0x5c4128),
            ([0.06, 0.75, 0.5], DVec3::new(-1.7, 0.38, -3.3), 0x5c4128),
        ],
    );
    let glow = |s: &mut Stage, at: DVec3, lm: f32| {
        solid(
            s,
            Shape::Sphere {
                radius: 0.06,
                segments: 10,
            },
            StandardMaterial::hex(0xffb050).with_emissive([1.0, 0.55, 0.2], 9.0),
            Transform::from_translation(at),
        );
        let lt = Transform::from_translation(at + DVec3::new(0.0, 0.05, 0.25));
        s.app.world.spawn((
            lt,
            GlobalTransform::from(lt),
            PointLight {
                color: [1.0, 0.6, 0.28],
                intensity_lm: lm,
                range: 10.0,
                radius: 0.06,
            },
        ));
    };
    glow(&mut s, DVec3::new(-2.2, 0.96, -3.3), 600.0);
    for x in [-3.6f64, 1.0, 4.4] {
        let at = DVec3::new(x, 2.3, -3.7);
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[([0.06, 0.5, 0.06], at, 0x2b2b2d)],
        );
        glow(&mut s, at + DVec3::Y * 0.3, 1400.0);
    }
    // The groups: (how it lies, carrier, body, body root, body yaw, lift at).
    let groups = [
        (
            0usize,
            6usize,
            1usize,
            DVec3::new(-3.4, 0.0, -1.4),
            -90.0f32,
            4.6f64,
        ),
        (1, 5, 3, DVec3::new(0.8, 0.0, 0.4), 180.0, 5.4),
        (2, 8, 10, DVec3::new(3.0, 0.0, -1.2), -90.0, 6.2),
    ];
    let mut bodies = vec![];
    for &(i, c, b, root, yaw, at) in &groups {
        let k = people[c].1 as f64 / 1.8;
        let turn = Quat::from_rotation_y(yaw.to_radians());
        let from = root + (turn * lift_from(i)).as_dvec3() * k;
        let body = spawn(&mut s, b, root, yaw.to_radians());
        let carrier = spawn(&mut s, c, from, (yaw + lift_turn(i)).to_radians());
        bodies.push((i, carrier, body, at, k));
    }
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    // How each body went down first.
    let downs = [Takedown::Choke, Takedown::Knockout, Takedown::Lethal];
    // The left carrier walks off with it, then lays it down; the middle one dumps it; the
    // right one lays it down dead.
    const WALK: (f64, f64, f64) = (7.4, 9.9, 1.1);
    const PUT_DOWN_LEFT: f64 = 10.4;
    const DUMP_AT: f64 = 9.0;
    const PUT_DOWN_RIGHT: f64 = 9.6;
    let last = 12.8;
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 4.4),
        ("side_reach", 4.6 + 0.55),
        ("side_haul", 4.6 + 0.85),
        ("side_up", 4.6 + 1.3),
        ("side_carried", 4.6 + 2.4),
        ("side_walk", 8.6),
        ("side_lower", PUT_DOWN_LEFT + 1.2),
        ("side_down", PUT_DOWN_LEFT + 2.1),
        ("front_reach", 5.4 + 0.55),
        ("front_haul", 5.4 + 0.9),
        ("front_up", 5.4 + 1.4),
        ("front_carried", 8.2),
        ("dump_tip", DUMP_AT + 0.35),
        ("dump_over", DUMP_AT + 0.6),
        ("dump_land", DUMP_AT + 0.8),
        ("dump_heap", DUMP_AT + 1.5),
        ("dead_reach", 6.2 + 0.55),
        ("dead_up", 6.2 + 1.3),
        ("dead_carried", 8.9),
        ("dead_lower", PUT_DOWN_RIGHT + 1.2),
        ("dead_down", PUT_DOWN_RIGHT + 2.1),
        ("yard_after", 12.6),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let mut laid: [Option<f64>; 3] = [None; 3];
    let mut carried = [false; 3];
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 0 {
            for (g, &(_, _, body, _, _)) in bodies.iter().enumerate() {
                trigger(&mut s, body, downs[g].victim_clip());
            }
        }
        if !off {
            for (g, &(i, carrier, body, at, _)) in bodies.iter().enumerate() {
                if now(at) {
                    set(&mut s, carrier, LIFT_FROM, i as f32);
                    set(&mut s, carrier, CARRYING_BODY, 1.0);
                    trigger(&mut s, carrier, "lift_body");
                    trigger(&mut s, body, "lifted");
                    carried[g] = true;
                }
            }
            let (_, c0, b0, _, _) = bodies[0];
            if now(PUT_DOWN_LEFT) {
                set(&mut s, c0, CARRYING_BODY, 0.0);
                trigger(&mut s, c0, "put_down_body");
                trigger(&mut s, b0, "put_down");
                laid[0] = Some(PUT_DOWN_LEFT);
            }
            let (_, c1, b1, _, _) = bodies[1];
            if now(DUMP_AT) {
                set(&mut s, c1, CARRYING_BODY, 0.0);
                trigger(&mut s, c1, "dump_body");
                trigger(&mut s, b1, "dumped");
            }
            let (_, c2, b2, _, _) = bodies[2];
            if now(PUT_DOWN_RIGHT) {
                set(&mut s, b2, DEAD, 1.0);
                set(&mut s, c2, CARRYING_BODY, 0.0);
                trigger(&mut s, c2, "put_down_body");
                trigger(&mut s, b2, "put_down");
                laid[2] = Some(PUT_DOWN_RIGHT);
            }
            // The left carrier walks ahead with its load.
            if (WALK.0..WALK.1).contains(&t) {
                let mut tr = s.app.world.get_mut::<Transform>(c0).unwrap();
                let ahead = tr.rotation * Vec3::NEG_Z;
                tr.translation += ahead.as_dvec3() * WALK.2 * STEP;
            }
            // Each body follows its carrier's root until it is laid down again.
            for g in 0..3 {
                let (_, carrier, body, _, k) = bodies[g];
                let carrier_tr = *s.app.world.get::<Transform>(carrier).unwrap();
                if let Some(from) = laid[g]
                    && t >= from + PUT_DOWN_SECS as f64
                {
                    if carried[g] {
                        carried[g] = false;
                        let off = carrier_tr.rotation * put_down_root(g == 2);
                        let mut tr = s.app.world.get_mut::<Transform>(body).unwrap();
                        tr.translation = carrier_tr.translation + off.as_dvec3() * k;
                        tr.rotation = carrier_tr.rotation;
                    }
                    continue;
                }
                if carried[g] {
                    let mut tr = s.app.world.get_mut::<Transform>(body).unwrap();
                    tr.translation = carrier_tr.translation;
                    tr.rotation = carrier_tr.rotation;
                }
            }
        }
        s.app.update();
        if film {
            if f % 2 == 0 && t >= 4.2 {
                let u = ((t - 4.2) / (last - 4.2)).clamp(0.0, 1.0);
                let eye = DVec3::new(-1.6 + 2.2 * u, 2.5, 6.0 - 0.6 * u);
                s.shoot(
                    &out.join(format!("carry_{:03}.png", (f - (4.2 / STEP) as usize) / 2)),
                    eye,
                    DVec3::new(-0.2 + 0.8 * u, 0.75, -0.4),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let g = if name.starts_with("side") {
                0
            } else if name.starts_with("front") || name.starts_with("dump") {
                1
            } else {
                2
            };
            let carrier_at = s.at(bodies[g].1);
            let c = DVec3::new(carrier_at.x, 0.0, carrier_at.z);
            let (eye, target) = match name {
                "yard" | "yard_after" => (DVec3::new(0.0, 2.8, 6.6), DVec3::new(0.0, 0.6, -0.6)),
                n if n.ends_with("reach") || n.ends_with("haul") => {
                    (c + DVec3::new(0.9, 1.3, 2.2), c + DVec3::new(0.4, 0.5, 0.0))
                }
                n if n.ends_with("lower") || n.ends_with("down") => (
                    c + DVec3::new(1.2, 1.5, 2.3),
                    c + DVec3::new(0.3, 0.4, -0.3),
                ),
                "dump_tip" | "dump_over" | "dump_land" | "dump_heap" => {
                    (c + DVec3::new(0.2, 1.6, 2.6), c + DVec3::new(0.6, 0.6, 0.0))
                }
                _ => (c + DVec3::new(1.4, 1.5, 2.4), c + DVec3::new(0.1, 1.1, 0.0)),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A house raising on a fair morning: a timber bent lies on its sills, half up, and three
/// neighbours under it with pike poles heave it upright on the master's call, walking in
/// under it after each heave while the poles steepen. Stills at their own moments
/// (`PIKES_ONLY=a,b` for some), or with `PIKES_FILM=1` frames at 30 fps; `PIKES_OFF=1` heaves
/// with the old boat-hook push (`fend_off`) instead of the pike params.
fn pikes(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        HEAVE_AT, HEAVE_SECS, PIKE_ANGLE, PIKE_PUSH, pike_angle_to, pike_tip,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("PIKES_OFF").is_ok();
    let film = std::env::var("PIKES_FILM").is_ok();
    let only = std::env::var("PIKES_ONLY").ok();
    let mut s = stage(width, height);
    // A fair morning: the sun low in the east, warm.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 30_000.0;
            l.color = [1.0, 0.9, 0.76];
            *t = Transform::default().looking_at(DVec3::new(-0.6, -0.5, -0.62), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(2800 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let solid = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, material),
            ))
            .id()
    };
    // The plot: grass, a trodden patch, the sills on stone pads, the stack of timbers, a
    // finished neighbour's frame behind.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([60.0, 0.01, 60.0], DVec3::new(0.0, 0.005, -4.0), 0x5b6b34),
            ([9.0, 0.012, 12.0], DVec3::new(0.0, 0.008, 1.0), 0x6e6243),
        ],
    );
    let oak = 0x9a7a52;
    let sill = 0.34;
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([4.6, 0.22, 0.22], DVec3::new(0.0, sill - 0.11, 0.0), oak),
            ([4.6, 0.22, 0.22], DVec3::new(0.0, sill - 0.11, -2.4), oak),
            ([0.22, 0.22, 2.6], DVec3::new(-2.0, sill - 0.11, -1.2), oak),
            ([0.22, 0.22, 2.6], DVec3::new(2.0, sill - 0.11, -1.2), oak),
            ([0.4, 0.12, 0.4], DVec3::new(-2.0, 0.06, 0.0), 0x8a8578),
            ([0.4, 0.12, 0.4], DVec3::new(2.0, 0.06, 0.0), 0x8a8578),
            ([0.4, 0.12, 0.4], DVec3::new(-2.0, 0.06, -2.4), 0x8a8578),
            ([0.4, 0.12, 0.4], DVec3::new(2.0, 0.06, -2.4), 0x8a8578),
        ],
    );
    // The bent already up at the back, its tie beam on.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([0.2, 2.4, 0.2], DVec3::new(-2.0, sill + 1.2, -2.4), oak),
            ([0.2, 2.4, 0.2], DVec3::new(2.0, sill + 1.2, -2.4), oak),
            ([4.4, 0.22, 0.22], DVec3::new(0.0, sill + 2.4, -2.4), oak),
        ],
    );
    // The stack, off to the left.
    for j in 0..6 {
        let y = 0.12 + (j / 3) as f64 * 0.22;
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[(
                [4.2, 0.2, 0.2],
                DVec3::new(-4.6, y, 1.0 + (j % 3) as f64 * 0.24),
                0x8c6c46,
            )],
        );
    }
    // The bent being raised: two posts, the tie beam, two braces, hinged at the front sill.
    let hinge = DVec3::new(0.0, sill, 0.0);
    let bent: Vec<(Entity, DVec3, [f32; 3])> = [
        ([0.2f32, 2.4, 0.2], DVec3::new(-2.0, 1.2, 0.0)),
        ([0.2, 2.4, 0.2], DVec3::new(2.0, 1.2, 0.0)),
        ([4.4, 0.22, 0.22], DVec3::new(0.0, 2.4, 0.0)),
        ([1.3, 0.14, 0.14], DVec3::new(-1.55, 1.95, 0.0)),
        ([1.3, 0.14, 0.14], DVec3::new(1.55, 1.95, 0.0)),
    ]
    .into_iter()
    .map(|(size, local)| {
        let e = solid(
            &mut s,
            Shape::Cuboid { size },
            StandardMaterial::hex(oak).with_roughness(0.85),
            Transform::from_translation(hinge + local),
        );
        (e, local, size)
    })
    .collect();
    let lean_of = |t: f64| -> f64 {
        // Up from 52 degrees off upright to 4 over five heaves, each heave lifting it while
        // the poles drive home.
        let mut lean = 52.0;
        for h in 0..5 {
            let start = 1.5 + h as f64 * 2.4;
            let u = ((t - start - 0.3) / (HEAVE_AT as f64 - 0.3 + 0.25)).clamp(0.0, 1.0);
            lean -= 9.6 * u * u * (3.0 - 2.0 * u);
        }
        lean
    };
    let pose_bent = |s: &mut Stage, lean: f64| {
        let r = Quat::from_rotation_x((lean as f32).to_radians());
        for (i, &(e, local, _)) in bent.iter().enumerate() {
            let brace = match i {
                3 => Quat::from_rotation_z(0.75),
                4 => Quat::from_rotation_z(-0.75),
                _ => Quat::IDENTITY,
            };
            let mut tr = s.app.world.get_mut::<Transform>(e).unwrap();
            tr.translation = hinge + (r * local.as_vec3()).as_dvec3();
            tr.rotation = r * brace;
        }
    };
    // The beam's underside where the poles meet it, at `lean`.
    let beam_at = |lean: f64| -> (f64, f64) {
        let a = lean.to_radians();
        (sill + 2.3 * a.cos(), 2.3 * a.sin())
    };
    // The pushers under the beam, facing it (-Z), and the master calling from the side.
    let pushers: Vec<(Entity, f64, f64)> = [(6usize, -1.3f64), (5, 0.1), (8, 1.4)]
        .into_iter()
        .map(|(i, x)| {
            let k = people[i].1 as f64 / 1.8;
            let (y, z) = beam_at(52.0);
            let a = pike_angle_to((y / k) as f32);
            let stand = z - pike_tip(a, 0.0).z as f64 * k;
            (spawn(&mut s, i, DVec3::new(x, 0.0, stand), 0.0), x, k)
        })
        .collect();
    let master = spawn(&mut s, 3, DVec3::new(3.4, 0.0, 2.2), 1.2);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let heaves: Vec<f64> = (0..5).map(|h| 1.5 + h as f64 * 2.4).collect();
    let last = 13.6;
    let stills: Vec<(&str, f64)> = vec![
        ("plot", 0.3),
        ("held", 1.3),
        ("gather", 1.5 + 0.3),
        ("heave", 1.5 + HEAVE_AT as f64),
        ("walk_in", 3.0),
        ("front_heave", heaves[2] + HEAVE_AT as f64),
        ("hands", heaves[3] + HEAVE_AT as f64),
        ("steep", heaves[4] + 0.2),
        ("last_heave", heaves[4] + HEAVE_AT as f64),
        ("raised", 13.4),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        let lean = if off { 52.0 } else { lean_of(t) };
        pose_bent(&mut s, lean);
        if now(0.4) && !off {
            for &(e, _, _) in &pushers {
                set(&mut s, e, PIKE_PUSH, 1.0);
            }
        }
        for &h in &heaves {
            if now(h) {
                for &(e, _, _) in &pushers {
                    trigger(&mut s, e, if off { "fend_off" } else { "heave" });
                }
                trigger(&mut s, master, "call_out");
            }
        }
        if !off {
            // Each pusher keeps its spike on the beam: the angle for its height, and after
            // each heave walks in to where that angle reaches.
            let (y, z) = beam_at(lean);
            for &(e, _, k) in &pushers {
                let a = pike_angle_to((y / k) as f32);
                set(&mut s, e, PIKE_ANGLE, a);
                let in_heave = heaves
                    .iter()
                    .any(|&h| t >= h && t < h + HEAVE_SECS as f64 * 0.7);
                let want = z - pike_tip(a, 0.0).z as f64 * k;
                let mut tr = s.app.world.get_mut::<Transform>(e).unwrap();
                let d = want - tr.translation.z;
                if !in_heave && d.abs() > 0.02 {
                    tr.translation.z += d.signum() * d.abs().min(0.7 * STEP);
                }
            }
        }
        s.app.update();
        let focus = DVec3::new(0.0, 0.0, beam_at(lean).1 + 1.6);
        if film {
            if f % 2 == 0 {
                let u = t / last;
                let eye = DVec3::new(6.4 - 2.0 * u, 2.2, focus.z + 3.6 - 0.8 * u);
                s.shoot(
                    &out.join(format!("pikes_{:03}.png", f / 2)),
                    eye,
                    DVec3::new(0.0, 1.4, focus.z - 0.8),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let p = s.at(pushers[1].0);
            let (eye, target) = match name {
                "plot" | "raised" => (DVec3::new(5.8, 3.2, 8.4), DVec3::new(0.0, 1.2, 0.6)),
                "front_heave" => (
                    DVec3::new(-1.6, 1.6, p.z + 3.0),
                    DVec3::new(0.3, 1.4, p.z - 1.0),
                ),
                "hands" => (
                    p + DVec3::new(1.8, 1.4, 0.6),
                    p + DVec3::new(0.0, 1.1, -0.4),
                ),
                _ => (
                    DVec3::new(6.0, 1.9, p.z - 0.6),
                    DVec3::new(0.0, 1.5, p.z - 1.6),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Takedowns gone wrong and on sleepers, in a barracks by lamplight: a guard breaks a choke
/// with an elbow and turns on his attacker, another twists the knife out of the hand at his
/// mouth, and two asleep on their cots are smothered and stabbed. Stills at their own moments
/// (`MISSED_ONLY=a,b` for some), or with `MISSED_FILM=1` frames at 30 fps; `MISSED_OFF=1`
/// plays the old takedowns that always work (the sleepers taken as if standing).
fn missed(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        CHOKE_BROKEN_SECS, DAGGER_DROPPED_AT, ESCAPED_TO, ESCAPED_TURN, KNIFE_TWISTED_SECS,
        SLEEPER_FROM, SLEEPER_TURN, TAKEDOWN_BEHIND,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("MISSED_OFF").is_ok();
    let film = std::env::var("MISSED_FILM").is_ok();
    let only = std::env::var("MISSED_ONLY").ok();
    let mut s = stage(width, height);
    // Night: the sun all but out; lamps carry the room.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 600.0;
            l.color = [0.6, 0.7, 1.0];
            *t = Transform::default().looking_at(DVec3::new(0.4, -0.7, -0.5), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(2900 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let solid = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, material),
        ));
    };
    // The barracks: plank floor, plastered walls on timber, a low ceiling beam, two cots
    // against the back wall, a rack of spears, a table with a lamp.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([14.0, 0.04, 10.0], DVec3::new(0.0, 0.02, -1.0), 0x5a4330),
            ([14.0, 6.0, 0.3], DVec3::new(0.0, 3.0, -4.0), 0x9c9280),
            ([0.3, 6.0, 10.0], DVec3::new(-6.5, 3.0, -1.0), 0x968c7a),
            ([14.0, 0.25, 0.3], DVec3::new(0.0, 4.6, -3.8), 0x4a3424),
            ([14.0, 0.25, 0.3], DVec3::new(0.0, 2.9, -3.8), 0x4a3424),
        ],
    );
    for j in 0..20 {
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[(
                [14.0, 0.006, 0.02],
                DVec3::new(0.0, 0.043, -4.0 + j as f64 * 0.42),
                0x3e2e21,
            )],
        );
    }
    for x in [-5.0f64, -2.0, 1.0, 4.0] {
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[([0.22, 6.0, 0.12], DVec3::new(x, 3.0, -3.82), 0x4a3424)],
        );
    }
    // Cots: a frame, a straw mattress whose top is at 0.5, a pillow at the wall end, a
    // blanket over the foot.
    let cots = [DVec3::new(1.6, 0.0, -2.75), DVec3::new(4.3, 0.0, -2.75)];
    for c in cots {
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[
                ([0.9, 0.08, 2.0], c + DVec3::new(0.0, 0.36, 0.1), 0x5c4128),
                ([0.84, 0.1, 1.94], c + DVec3::new(0.0, 0.45, 0.1), 0x9c8a5c),
                ([0.5, 0.08, 0.3], c + DVec3::new(0.0, 0.54, -0.75), 0xd8d0bc),
                ([0.88, 0.04, 0.8], c + DVec3::new(0.0, 0.52, 0.72), 0x5d4a6a),
                (
                    [0.08, 0.36, 0.08],
                    c + DVec3::new(-0.4, 0.18, -0.85),
                    0x4a3424,
                ),
                (
                    [0.08, 0.36, 0.08],
                    c + DVec3::new(0.4, 0.18, -0.85),
                    0x4a3424,
                ),
                (
                    [0.08, 0.36, 0.08],
                    c + DVec3::new(-0.4, 0.18, 1.05),
                    0x4a3424,
                ),
                (
                    [0.08, 0.36, 0.08],
                    c + DVec3::new(0.4, 0.18, 1.05),
                    0x4a3424,
                ),
            ],
        );
    }
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([1.4, 0.06, 0.7], DVec3::new(-4.6, 0.76, -3.2), 0x6a4c30),
            ([0.06, 0.74, 0.6], DVec3::new(-5.2, 0.37, -3.2), 0x5c4128),
            ([0.06, 0.74, 0.6], DVec3::new(-4.0, 0.37, -3.2), 0x5c4128),
            ([2.0, 0.08, 0.1], DVec3::new(-1.6, 1.5, -3.78), 0x4a3424),
        ],
    );
    for j in 0..4 {
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[(
                [0.03, 2.2, 0.03],
                DVec3::new(-2.3 + j as f64 * 0.45, 1.1, -3.7),
                0x6b5034,
            )],
        );
    }
    let glow = |s: &mut Stage, at: DVec3, lm: f32| {
        solid(
            s,
            Shape::Sphere {
                radius: 0.05,
                segments: 10,
            },
            StandardMaterial::hex(0xffb050).with_emissive([1.0, 0.55, 0.2], 9.0),
            Transform::from_translation(at),
        );
        let lt = Transform::from_translation(at + DVec3::new(0.0, 0.05, 0.2));
        s.app.world.spawn((
            lt,
            GlobalTransform::from(lt),
            PointLight {
                color: [1.0, 0.62, 0.3],
                intensity_lm: lm,
                range: 9.0,
                radius: 0.05,
            },
        ));
    };
    glow(&mut s, DVec3::new(-4.5, 0.95, -3.1), 700.0);
    for x in [-3.4f64, 0.0, 3.0] {
        glow(&mut s, DVec3::new(x, 2.2, -3.7), 1100.0);
    }
    // The pairs taken from behind, facing +X (the victim TAKEDOWN_BEHIND ahead).
    let yaw_x = -std::f32::consts::FRAC_PI_2;
    let behind = |x: f64, z: f64, k: f64| {
        (
            DVec3::new(x, 0.0, z),
            DVec3::new(x - TAKEDOWN_BEHIND as f64 * k, 0.0, z),
        )
    };
    let k6 = people[6].1 as f64 / 1.8;
    let k8 = people[8].1 as f64 / 1.8;
    let (v0, a0) = behind(-3.6, 0.2, k6);
    let (v1, a1) = behind(-0.6, 0.6, k8);
    let choke_v = spawn(&mut s, 1, v0, yaw_x);
    let choke_a = spawn(&mut s, 6, a0, yaw_x);
    let knife_v = spawn(&mut s, 10, v1, yaw_x);
    let knife_a = spawn(&mut s, 8, a1, yaw_x);
    // The sleepers on their cots (heads to the wall: the sleeper's +Z is -Z here), each
    // attacker beside its cot.
    let sleeper_yaw = std::f32::consts::PI;
    let sleepers: Vec<(Entity, Entity, f64)> = [(3usize, 5usize), (2, 6)]
        .into_iter()
        .zip(cots)
        .map(|((v, a), c)| {
            let k = people[a].1 as f64 / 1.8;
            let r = Quat::from_rotation_y(sleeper_yaw);
            let from = c + (r * SLEEPER_FROM).as_dvec3() * k;
            let victim = spawn(&mut s, v, c, sleeper_yaw);
            let attacker = spawn(&mut s, a, from, sleeper_yaw + SLEEPER_TURN.to_radians());
            (victim, attacker, k)
        })
        .collect();
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    const CHOKE_AT: f64 = 3.0;
    const KNIFE_AT: f64 = 6.5;
    const SMOTHER_AT: f64 = 10.0;
    const STAB_AT: f64 = 14.3;
    let last = 17.9;
    let stills: Vec<(&str, f64)> = vec![
        ("room", 2.8),
        ("choke_hold", CHOKE_AT + 0.75),
        ("choke_elbow", CHOKE_AT + 1.2),
        ("choke_duck", CHOKE_AT + 1.55),
        ("choke_faced", CHOKE_AT + 2.45),
        ("knife_caught", KNIFE_AT + 0.65),
        ("knife_twist", KNIFE_AT + 1.0),
        ("knife_free", KNIFE_AT + 1.45),
        ("knife_faced", KNIFE_AT + 2.42),
        ("smother_wake", SMOTHER_AT + 0.8),
        ("smother_struggle", SMOTHER_AT + 1.6),
        ("smother_limp", SMOTHER_AT + 3.0),
        ("smother_after", SMOTHER_AT + 3.95),
        ("stab_down", STAB_AT + 0.8),
        ("stab_jerk", STAB_AT + 1.0),
        ("stab_after", STAB_AT + 3.2),
        ("room_after", 17.8),
        ("choke_front", CHOKE_AT + 0.76),
        ("knife_front", KNIFE_AT + 0.66),
    ];
    let snap = |s: &mut Stage, e: Entity, k: f64| {
        let mut tr = s.app.world.get_mut::<Transform>(e).unwrap();
        let r = tr.rotation;
        tr.translation += (r * ESCAPED_TO).as_dvec3() * k;
        tr.rotation = r * Quat::from_rotation_y(ESCAPED_TURN.to_radians());
    };
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 0 {
            for &(v, _, _) in &sleepers {
                set(&mut s, v, "sleep", 1.0);
            }
        }
        if now(CHOKE_AT) {
            let (a, v) = if off {
                ("takedown_choke", "choked")
            } else {
                ("takedown_choke_broken", "broke_choke")
            };
            trigger(&mut s, choke_a, a);
            trigger(&mut s, choke_v, v);
        }
        if now(KNIFE_AT) {
            let (a, v) = if off {
                ("takedown_lethal", "stabbed_from_behind")
            } else {
                ("takedown_knife_twisted", "twisted_knife_away")
            };
            trigger(&mut s, knife_a, a);
            trigger(&mut s, knife_v, v);
        }
        for (g, at) in [(0usize, SMOTHER_AT), (1, STAB_AT)] {
            if now(at) {
                let (v, a, _) = sleepers[g];
                let names = match (off, g) {
                    (true, 0) => ("takedown_choke", "choked"),
                    (true, _) => ("takedown_lethal", "stabbed_from_behind"),
                    (false, 0) => ("takedown_smother", "smothered"),
                    (false, _) => ("takedown_sleeper_lethal", "stabbed_asleep"),
                };
                trigger(&mut s, a, names.0);
                trigger(&mut s, v, names.1);
            }
        }
        if !off {
            if now(CHOKE_AT + CHOKE_BROKEN_SECS as f64) {
                snap(&mut s, choke_v, people[1].1 as f64 / 1.8);
            }
            if now(KNIFE_AT + KNIFE_TWISTED_SECS as f64) {
                snap(&mut s, knife_v, people[10].1 as f64 / 1.8);
            }
            // The dropped dagger on the boards at the knife attacker's feet.
            if now(KNIFE_AT + DAGGER_DROPPED_AT as f64 + 0.35) {
                let t = Transform::from_translation(a1 + DVec3::new(0.5, 0.025, -0.25))
                    .with_rotation(Quat::from_rotation_y(0.7));
                solid(
                    &mut s,
                    Shape::Cuboid {
                        size: [0.03, 0.02, 0.3],
                    },
                    StandardMaterial::hex(0xb8bcc4)
                        .with_metallic(0.9)
                        .with_roughness(0.3),
                    t,
                );
            }
        }
        s.app.update();
        if film {
            if f % 2 == 0 {
                // Along the room from pair to pair to the cots.
                let w = |a: f64, b: f64| ((t - a) / (b - a)).clamp(0.0, 1.0);
                let ease = |u: f64| u * u * (3.0 - 2.0 * u);
                let x = -3.3
                    + 3.0 * ease(w(5.8, 6.6))
                    + 3.6 * ease(w(9.4, 10.2))
                    + 2.6 * ease(w(13.6, 14.4));
                s.shoot(
                    &out.join(format!("missed_{:03}.png", f / 2)),
                    DVec3::new(x + 0.4, 1.9, 3.4),
                    DVec3::new(x + 0.2, 0.85, -1.4),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let c = if name.starts_with("choke") {
                (v0 + a0) * 0.5
            } else if name.starts_with("knife") {
                (v1 + a1) * 0.5
            } else if name.starts_with("smother") {
                cots[0] + DVec3::new(0.4, 0.0, 0.0)
            } else {
                cots[1] + DVec3::new(0.4, 0.0, 0.0)
            };
            let (eye, target) = match name {
                "room" | "room_after" => (DVec3::new(0.4, 2.1, 7.2), DVec3::new(0.3, 1.1, -1.6)),
                n if n.ends_with("front") => {
                    (c + DVec3::new(2.4, 1.5, 0.6), c + DVec3::new(0.0, 1.3, 0.0))
                }
                n if n.starts_with("choke") || n.starts_with("knife") => {
                    (c + DVec3::new(0.5, 1.5, 2.6), c + DVec3::new(0.3, 1.1, 0.0))
                }
                _ => (
                    c + DVec3::new(1.5, 1.6, 0.55),
                    c + DVec3::new(-0.3, 0.78, -0.6),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Guards searching a stable yard by night after a noise: one with a torch stops to listen,
/// looks all round and gives it up, one peeks round a wall's end, one gets down to look under
/// a cot, one prods the hay, and one walks the back of the yard wary, the head sweeping.
/// Stills at their own moments (`SEARCH_ONLY=a,b` for some), or with `SEARCH_FILM=1` frames
/// at 30 fps; `SEARCH_OFF=1` has them stand and walk as before (no search clips).
fn search(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        CARRY_TORCH, CHECK_UNDER_SECS, LOOKED_LEFT_AT, LOOKED_RIGHT_AT, LOOKED_UNDER_AT,
        PEEK_CORNER, PEEKED_AT, PROD_AT, PRODS, SEARCH, UNDER_AHEAD,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("SEARCH_OFF").is_ok();
    let film = std::env::var("SEARCH_FILM").is_ok();
    let only = std::env::var("SEARCH_ONLY").ok();
    let mut s = stage(width, height);
    // Moonlight, cold and dim; the torches and a lantern carry the yard.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 800.0;
            l.color = [0.62, 0.72, 1.0];
            *t = Transform::default().looking_at(DVec3::new(0.5, -0.6, -0.6), Vec3::Y);
        }
    }
    // Night: the eye's exposure held down so the torches read.
    {
        let cam = s.camera;
        s.app.world.get_mut::<Camera>(cam).unwrap().exposure = Exposure::Auto {
            min_ev100: -3.0,
            max_ev100: 18.0,
            speed: 2.0,
            compensation: -1.0,
        };
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(3100 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let solid = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, material),
        ));
    };
    // The yard: packed earth, the stable's back wall with its doors, straw about.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 30.0], DVec3::new(0.0, 0.02, -3.0), 0x4e4537)],
    );
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([20.0, 4.8, 0.4], DVec3::new(1.0, 2.4, -4.6), 0x6a5a48),
            ([20.2, 0.3, 1.0], DVec3::new(1.0, 4.9, -4.4), 0x3e3024),
            ([20.0, 0.25, 0.3], DVec3::new(1.0, 2.6, -4.36), 0x3e3024),
            ([1.6, 2.2, 0.06], DVec3::new(-1.2, 1.1, -4.38), 0x3a2a1c),
            ([1.6, 2.2, 0.06], DVec3::new(2.4, 1.1, -4.38), 0x3a2a1c),
        ],
    );
    let guard_yaw = std::f32::consts::PI;
    let east = -std::f32::consts::FRAC_PI_2;
    // The listener with a torch, in the middle.
    let a_at = DVec3::new(0.0, 0.0, 0.0);
    // The peeker at a wall's end: the wall runs back from the corner along its right.
    let b_at = DVec3::new(-3.4, 0.0, 0.2);
    let rb = Quat::from_rotation_y(guard_yaw);
    let corner = b_at + (rb * PEEK_CORNER).as_dvec3();
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            (
                [0.4, 2.6, 3.2],
                corner + DVec3::new(-0.2, 1.3, -1.6),
                0x8a7c66,
            ),
            (
                [0.46, 0.14, 3.26],
                corner + DVec3::new(-0.2, 2.65, -1.6),
                0x4a3a2c,
            ),
        ],
    );
    // The one at the cot, side on to the camera: the cot's near edge UNDER_AHEAD on.
    let c_at = DVec3::new(2.6, 0.0, 0.4);
    let cot = c_at + DVec3::new(UNDER_AHEAD as f64 + 0.45, 0.0, 0.0);
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([0.9, 0.08, 2.0], cot + DVec3::new(0.0, 0.36, 0.0), 0x5c4128),
            (
                [0.84, 0.1, 1.94],
                cot + DVec3::new(0.0, 0.45, 0.0),
                0x9c8a5c,
            ),
            (
                [0.08, 0.36, 0.08],
                cot + DVec3::new(-0.4, 0.18, -0.95),
                0x4a3424,
            ),
            (
                [0.08, 0.36, 0.08],
                cot + DVec3::new(0.4, 0.18, -0.95),
                0x4a3424,
            ),
            (
                [0.08, 0.36, 0.08],
                cot + DVec3::new(-0.4, 0.18, 0.95),
                0x4a3424,
            ),
            (
                [0.08, 0.36, 0.08],
                cot + DVec3::new(0.4, 0.18, 0.95),
                0x4a3424,
            ),
            (
                [0.88, 0.04, 0.8],
                cot + DVec3::new(0.0, 0.52, 0.55),
                0x5d4a6a,
            ),
        ],
    );
    // The prodder at a haystack.
    let d_at = DVec3::new(5.4, 0.0, 0.6);
    let hay = d_at + DVec3::new(-PROD_AT.z as f64 + 0.72, 0.0, PROD_AT.x as f64);
    for (r, y, dx) in [(0.75f32, 0.45, 0.0), (0.6, 0.95, 0.1), (0.4, 1.35, 0.05)] {
        solid(
            &mut s,
            Shape::Sphere {
                radius: r,
                segments: 18,
            },
            StandardMaterial::hex(0xb59a52).with_roughness(0.95),
            Transform::from_translation(hay + DVec3::new(dx, y, 0.0))
                .with_scale(Vec3::new(1.0, 0.8, 1.2)),
        );
    }
    let glow = |s: &mut Stage, at: DVec3, lm: f32| {
        solid(
            s,
            Shape::Sphere {
                radius: 0.06,
                segments: 10,
            },
            StandardMaterial::hex(0xffb050).with_emissive([1.0, 0.55, 0.2], 9.0),
            Transform::from_translation(at),
        );
        let lt = Transform::from_translation(at + DVec3::new(0.0, 0.05, 0.2));
        s.app.world.spawn((
            lt,
            GlobalTransform::from(lt),
            PointLight {
                color: [1.0, 0.62, 0.3],
                intensity_lm: lm,
                range: 10.0,
                radius: 0.06,
            },
        ));
    };
    // A lantern on the stable wall and one on a post by the hay.
    glow(&mut s, DVec3::new(0.6, 2.4, -4.3), 1400.0);
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[([0.12, 2.3, 0.12], DVec3::new(4.2, 1.15, 1.9), 0x4a3424)],
    );
    glow(&mut s, DVec3::new(4.2, 2.35, 1.95), 1200.0);
    let a = spawn(&mut s, 6, a_at, guard_yaw);
    let b = spawn(&mut s, 1, b_at, guard_yaw);
    let c = spawn(&mut s, 8, c_at, east);
    let d = spawn(&mut s, 10, d_at, east);
    let e_from = DVec3::new(-2.6, 0.0, -2.4);
    let e = spawn(&mut s, 5, e_from, east);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    const LISTEN_AT: f64 = 1.0;
    const LOOK_AT: f64 = 4.0;
    const GIVE_UP_AT: f64 = 8.8;
    const PEEK_AT: f64 = 2.0;
    const UNDER_AT: f64 = 3.0;
    const PROD_FROM: f64 = 5.4;
    const WALK_FROM: f64 = 1.0;
    const WALK_SPEED: f64 = 0.8;
    let last = 12.2;
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 0.8),
        ("listen", LISTEN_AT + 1.3),
        ("peek", PEEK_AT + PEEKED_AT as f64),
        ("peek_front", PEEK_AT + PEEKED_AT as f64 + 0.3),
        ("under_down", UNDER_AT + 1.4),
        ("under", UNDER_AT + LOOKED_UNDER_AT as f64),
        ("look_left", LOOK_AT + LOOKED_LEFT_AT as f64),
        ("look_right", LOOK_AT + LOOKED_RIGHT_AT as f64),
        ("prod", PROD_FROM + PRODS[0] as f64),
        ("prod_again", PROD_FROM + PRODS[1] as f64),
        ("wary", 7.0),
        ("give_up", GIVE_UP_AT + 0.75),
        ("yard_after", 12.0),
    ];
    let _ = CHECK_UNDER_SECS;
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 0 {
            set(&mut s, e, CARRY_TORCH, 1.0);
            set(&mut s, d, engine_anim::takedown::DAGGER_DRAWN, 1.0);
            if !off {
                set(&mut s, e, SEARCH, 1.0);
            }
        }
        if !off {
            for (who, at, name) in [
                (a, LISTEN_AT, "listen"),
                (a, LOOK_AT, "look_round"),
                (a, GIVE_UP_AT, "give_up_search"),
                (b, PEEK_AT, "peek_right"),
                (b, 8.0, "peek_right"),
                (c, UNDER_AT, "check_under"),
                (d, PROD_FROM, "prod"),
                (d, 9.4, "prod"),
            ] {
                if now(at) {
                    trigger(&mut s, who, name);
                }
            }
        }
        // The wary walker along the back of the yard.
        if t >= WALK_FROM {
            let x = e_from.x + (t - WALK_FROM) * WALK_SPEED;
            s.app.world.get_mut::<Transform>(e).unwrap().translation.x = x.min(7.5);
        }
        s.app.update();
        if film {
            if f % 2 == 0 {
                let w = |a: f64, b: f64| ((t - a) / (b - a)).clamp(0.0, 1.0);
                let ease = |u: f64| u * u * (3.0 - 2.0 * u);
                let x = -1.6 + 3.2 * ease(w(4.8, 5.6)) - 1.2 * ease(w(9.4, 10.2));
                s.shoot(
                    &out.join(format!("search_{:03}.png", f / 2)),
                    DVec3::new(x + 0.4, 2.2, 6.4),
                    DVec3::new(x + 0.2, 0.9, -0.6),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "yard" | "yard_after" => (DVec3::new(1.2, 2.4, 8.4), DVec3::new(1.2, 0.9, -1.0)),
                "listen" | "look_left" | "look_right" | "give_up" => (
                    a_at + DVec3::new(0.4, 1.6, 2.8),
                    a_at + DVec3::new(0.0, 1.15, 0.0),
                ),
                "peek" => (
                    b_at + DVec3::new(0.6, 1.6, 3.0),
                    b_at + DVec3::new(-0.3, 1.2, 0.0),
                ),
                "peek_front" => (
                    corner + DVec3::new(-2.0, 1.25, 2.4),
                    corner + DVec3::new(0.1, 1.3, 0.0),
                ),
                "under_down" | "under" => (
                    c_at + DVec3::new(0.6, 1.0, 2.6),
                    c_at + DVec3::new(0.6, 0.5, 0.0),
                ),
                "prod" | "prod_again" => (
                    d_at + DVec3::new(0.5, 1.4, 3.0),
                    d_at + DVec3::new(0.5, 0.8, 0.0),
                ),
                _ => {
                    let p = s.app.world.get::<Transform>(e).unwrap().translation;
                    (p + DVec3::new(0.8, 1.6, 3.0), p + DVec3::new(0.2, 1.2, 0.0))
                }
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Raising the alarm in a barracks yard by night: a guard spots someone at the gate, points
/// and shouts; one with a torch blows a horn; one hauls on the alarm bell's rope; inside the
/// open barracks a guard shakes a sleeper awake and another is jolted awake by the bell, and
/// both scramble out of their cots; a watchman walks the yard with a lantern. Stills at their
/// own moments (`ALARM_ONLY=a,b` for some), or with `ALARM_FILM=1` frames at 30 fps;
/// `ALARM_OFF=1` plays what was there before (a call out, the sleepers getting up by `sleep`).
fn alarm(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BELL_PULLS, BELL_ROPE_AT, BELL_ROPE_TOP, CARRY_TORCH, HAND_LANTERN, ROUSE_SECS, ROUSED_TO,
        ROUSED_TURN, SLEEPER_FROM, SLEEPER_TURN, WAKE_SECS,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("ALARM_OFF").is_ok();
    let film = std::env::var("ALARM_FILM").is_ok();
    let only = std::env::var("ALARM_ONLY").ok();
    let mut s = stage(width, height);
    // Moonlight, cold and dim; lanterns, a torch and a brazier carry the yard.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 450.0;
            l.color = [0.62, 0.72, 1.0];
            *t = Transform::default().looking_at(DVec3::new(0.5, -0.6, -0.6), Vec3::Y);
        }
    }
    {
        let cam = s.camera;
        s.app.world.get_mut::<Camera>(cam).unwrap().exposure = Exposure::Auto {
            min_ev100: -3.0,
            max_ev100: 18.0,
            speed: 2.0,
            compensation: -1.0,
        };
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(3300 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let solid = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, material),
        ));
    };
    let glow = |s: &mut Stage, at: DVec3, lm: f32| {
        solid(
            s,
            Shape::Sphere {
                radius: 0.06,
                segments: 10,
            },
            StandardMaterial::hex(0xffb050).with_emissive([1.0, 0.55, 0.2], 9.0),
            Transform::from_translation(at),
        );
        let lt = Transform::from_translation(at + DVec3::new(0.0, 0.05, 0.2));
        s.app.world.spawn((
            lt,
            GlobalTransform::from(lt),
            PointLight {
                color: [1.0, 0.62, 0.3],
                intensity_lm: lm,
                range: 10.0,
                radius: 0.06,
            },
        ));
    };
    // The yard: packed earth; the curtain wall behind with its gate on the left.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 30.0], DVec3::new(0.0, 0.02, -3.0), 0x4e4537)],
    );
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            // High walls all round, so no sky shows behind the yard.
            ([8.0, 10.0, 0.6], DVec3::new(-10.2, 5.0, -5.0), 0x6e6658),
            ([20.0, 10.0, 0.6], DVec3::new(7.4, 5.0, -5.0), 0x6e6658),
            ([3.6, 6.2, 0.6], DVec3::new(-4.4, 6.9, -5.0), 0x6e6658),
            ([0.6, 10.0, 16.0], DVec3::new(-9.8, 5.0, 3.0), 0x6a6254),
            ([0.6, 10.0, 16.0], DVec3::new(8.4, 5.0, 3.0), 0x6a6254),
            ([18.8, 5.5, 0.6], DVec3::new(-0.7, 2.75, 11.0), 0x6a6254),
            ([3.6, 3.8, 0.3], DVec3::new(-4.4, 1.9, -5.6), 0x1e1a16),
            ([1.5, 3.4, 0.1], DVec3::new(-5.15, 1.7, -4.7), 0x3a2a1c),
            ([1.5, 3.4, 0.1], DVec3::new(-3.65, 1.7, -4.7), 0x3a2a1c),
            ([3.0, 0.16, 0.14], DVec3::new(-4.4, 2.2, -4.6), 0x2a2018),
        ],
    );
    glow(&mut s, DVec3::new(-6.6, 3.0, -4.6), 1200.0);
    glow(&mut s, DVec3::new(-2.2, 3.0, -4.6), 1200.0);
    // The bell's frame: two posts and a beam, the bell hung under it, its clapper's rope
    // down to the ringer.
    let ring_at = DVec3::new(-0.6, 0.0, -1.4);
    let east = -std::f32::consts::FRAC_PI_2;
    let k_ring = people[8].1 as f64 / 1.8;
    let rope = ring_at + (Quat::from_rotation_y(east) * BELL_ROPE_AT).as_dvec3() * k_ring;
    let top = BELL_ROPE_TOP as f64;
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            (
                [0.22, top as f32 + 0.75, 0.22],
                DVec3::new(rope.x - 1.0, (top + 0.75) * 0.5, rope.z),
                0x4a3424,
            ),
            (
                [0.22, top as f32 + 0.75, 0.22],
                DVec3::new(rope.x + 1.0, (top + 0.75) * 0.5, rope.z),
                0x4a3424,
            ),
            (
                [2.5, 0.26, 0.26],
                DVec3::new(rope.x, top + 0.75, rope.z),
                0x3e2c1e,
            ),
            (
                [0.5, 0.06, 0.5],
                DVec3::new(rope.x - 1.0, 0.06, rope.z),
                0x5a5248,
            ),
            (
                [0.5, 0.06, 0.5],
                DVec3::new(rope.x + 1.0, 0.06, rope.z),
                0x5a5248,
            ),
        ],
    );
    let bronze = || {
        StandardMaterial::hex(0x7a5a2e)
            .with_metallic(1.0)
            .with_roughness(0.4)
    };
    solid(
        &mut s,
        Shape::Cone {
            radius: 0.34,
            height: 0.5,
            segments: 24,
        },
        bronze(),
        Transform::from_translation(DVec3::new(rope.x, top + 0.38, rope.z)),
    );
    solid(
        &mut s,
        Shape::Torus {
            radius: 0.34,
            tube: 0.035,
            segments: 24,
        },
        bronze(),
        Transform::from_translation(DVec3::new(rope.x, top + 0.14, rope.z)),
    );
    solid(
        &mut s,
        Shape::Sphere {
            radius: 0.07,
            segments: 12,
        },
        StandardMaterial::hex(0x3c3d40)
            .with_metallic(1.0)
            .with_roughness(0.5),
        Transform::from_translation(DVec3::new(rope.x, top + 0.06, rope.z)),
    );
    // A brazier by the bell.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[([0.1, 0.9, 0.1], DVec3::new(-1.9, 0.45, 0.4), 0x2a2622)],
    );
    solid(
        &mut s,
        Shape::Cylinder {
            radius: 0.28,
            height: 0.18,
            segments: 16,
        },
        StandardMaterial::hex(0x2a2622)
            .with_metallic(1.0)
            .with_roughness(0.6),
        Transform::from_translation(DVec3::new(-1.9, 0.98, 0.4)),
    );
    glow(&mut s, DVec3::new(-1.9, 1.12, 0.4), 1600.0);
    // The barracks on the right: an open front under a lean-to roof, two cots against its
    // back wall (heads to the wall), a lamp on a post between them.
    let bx = 4.4;
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([7.0, 0.06, 4.0], DVec3::new(bx, 0.03, -2.6), 0x5a4330),
            ([7.0, 4.2, 0.3], DVec3::new(bx, 2.1, -4.6), 0x9c9280),
            ([0.3, 4.2, 4.0], DVec3::new(bx + 3.5, 2.1, -2.6), 0x968c7a),
            ([7.4, 0.14, 4.6], DVec3::new(bx, 3.5, -2.5), 0x4a3424),
            ([0.2, 3.4, 0.2], DVec3::new(bx - 3.3, 1.7, -0.7), 0x4a3424),
            ([0.2, 3.4, 0.2], DVec3::new(bx + 3.3, 1.7, -0.7), 0x4a3424),
            ([0.12, 2.3, 0.12], DVec3::new(bx, 1.15, -4.3), 0x4a3424),
        ],
    );
    glow(&mut s, DVec3::new(bx, 2.25, -4.2), 900.0);
    let cots = [
        DVec3::new(bx - 1.6, 0.0, -3.3),
        DVec3::new(bx + 1.6, 0.0, -3.3),
    ];
    for c in cots {
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[
                ([0.9, 0.08, 2.0], c + DVec3::new(0.0, 0.36, 0.1), 0x5c4128),
                ([0.84, 0.1, 1.94], c + DVec3::new(0.0, 0.45, 0.1), 0x9c8a5c),
                ([0.5, 0.08, 0.3], c + DVec3::new(0.0, 0.54, -0.75), 0xd8d0bc),
                ([0.88, 0.04, 0.8], c + DVec3::new(0.0, 0.52, 0.72), 0x5d4a6a),
                (
                    [0.08, 0.36, 0.08],
                    c + DVec3::new(-0.4, 0.18, -0.85),
                    0x4a3424,
                ),
                (
                    [0.08, 0.36, 0.08],
                    c + DVec3::new(0.4, 0.18, -0.85),
                    0x4a3424,
                ),
                (
                    [0.08, 0.36, 0.08],
                    c + DVec3::new(-0.4, 0.18, 1.05),
                    0x4a3424,
                ),
                (
                    [0.08, 0.36, 0.08],
                    c + DVec3::new(0.4, 0.18, 1.05),
                    0x4a3424,
                ),
            ],
        );
    }
    // The guards: the spotter facing the gate, the horn blower with a torch, the ringer.
    let spot_at = DVec3::new(-3.0, 0.0, 0.9);
    let horn_at = DVec3::new(-6.6, 0.0, 1.0);
    let spotter = spawn(&mut s, 6, spot_at, 0.55);
    let horner = spawn(&mut s, 1, horn_at, std::f32::consts::PI - 0.35);
    let ringer = spawn(&mut s, 8, ring_at, east);
    // The sleepers on their cots, the waker beside the first (the sleeper's +Z is -Z here).
    let sleeper_yaw = std::f32::consts::PI;
    let r_sleep = Quat::from_rotation_y(sleeper_yaw);
    let k_waker = people[5].1 as f64 / 1.8;
    let sleeper_a = spawn(&mut s, 3, cots[0], sleeper_yaw);
    let waker = spawn(
        &mut s,
        5,
        cots[0] + (r_sleep * SLEEPER_FROM).as_dvec3() * k_waker,
        sleeper_yaw + SLEEPER_TURN.to_radians(),
    );
    let sleeper_b = spawn(&mut s, 2, cots[1], sleeper_yaw);
    // The watchman walking the front of the yard, right to left.
    let walk_from = DVec3::new(-7.8, 0.0, 4.6);
    let watchman = spawn(&mut s, 10, walk_from, east);
    let k_watch = people[10].1 as f64 / 1.8;
    let lantern_light = {
        let lt = Transform::from_translation(walk_from + DVec3::Y * 0.7);
        s.app
            .world
            .spawn((
                lt,
                GlobalTransform::from(lt),
                PointLight {
                    color: [1.0, 0.66, 0.34],
                    intensity_lm: 260.0,
                    range: 7.0,
                    radius: 0.05,
                },
            ))
            .id()
    };
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    const SPOT_AT: f64 = 1.0;
    const HORN_AT: f64 = 2.6;
    const RING_AT: f64 = 3.4;
    const WAKE_AT: f64 = 4.6;
    const ROUSE_AT: f64 = RING_AT + 1.25;
    const WALK_FROM: f64 = 0.5;
    const WALK_SPEED: f64 = 0.75;
    let last = 10.6;
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 0.8),
        ("spot_start", SPOT_AT + 0.16),
        ("spot_point", SPOT_AT + 1.3),
        ("horn_lift", HORN_AT + 0.6),
        ("horn_blow", HORN_AT + 1.7),
        ("ring_up", RING_AT + 0.55),
        ("ring_haul", RING_AT + BELL_PULLS[0] as f64),
        ("ring_haul_front", RING_AT + BELL_PULLS[1] as f64),
        ("wake_shake", WAKE_AT + 0.6),
        ("wake_jolt", WAKE_AT + 1.0),
        ("wake_sit", WAKE_AT + 1.6),
        ("wake_wave", WAKE_AT + 2.05),
        ("wake_edge", WAKE_AT + 2.6),
        ("wake_up", WAKE_AT + 3.3),
        ("rouse_jolt", ROUSE_AT + 0.3),
        ("rouse_look", ROUSE_AT + 1.0),
        ("rouse_edge", ROUSE_AT + 2.5),
        ("barracks_after", 10.1),
        ("lantern", 5.0),
        ("yard_after", 10.4),
    ];
    // A point `right` off the right of one standing at `at` turned `yaw`, and `ahead` on.
    let side_on = |at: DVec3, yaw: f32, right: f64, ahead: f64| {
        let r = Quat::from_rotation_y(yaw);
        at + (r * Vec3::X).as_dvec3() * right + (r * Vec3::NEG_Z).as_dvec3() * ahead
    };
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 0 {
            set(&mut s, horner, CARRY_TORCH, 1.0);
            set(&mut s, sleeper_a, "sleep", 1.0);
            set(&mut s, sleeper_b, "sleep", 1.0);
            if !off {
                set(&mut s, watchman, HAND_LANTERN, 1.0);
            }
        }
        if off {
            if now(SPOT_AT) {
                trigger(&mut s, spotter, "call_out");
            }
            if now(WAKE_AT) {
                set(&mut s, sleeper_a, "sleep", 0.0);
            }
            if now(ROUSE_AT) {
                set(&mut s, sleeper_b, "sleep", 0.0);
            }
        } else {
            for (who, at, name) in [
                (spotter, SPOT_AT, "spot"),
                (horner, HORN_AT, "blow_horn"),
                (ringer, RING_AT, "ring_alarm"),
                (waker, WAKE_AT, "wake_sleeper"),
                (sleeper_a, WAKE_AT, "roused"),
                (sleeper_b, ROUSE_AT, "rouse"),
                (horner, 7.4, "blow_horn"),
                (ringer, 7.2, "ring_alarm"),
            ] {
                if now(at) {
                    trigger(&mut s, who, name);
                }
            }
            if now(WAKE_AT) {
                set(&mut s, sleeper_a, "sleep", 0.0);
            }
            if now(ROUSE_AT) {
                set(&mut s, sleeper_b, "sleep", 0.0);
            }
            // Out of bed: the roots moved to where the clips left them standing.
            for (e, at, i) in [
                (sleeper_a, WAKE_AT + WAKE_SECS as f64, 3usize),
                (sleeper_b, ROUSE_AT + ROUSE_SECS as f64, 2),
            ] {
                if now(at) {
                    let k = people[i].1 as f64 / 1.8;
                    let mut tr = s.app.world.get_mut::<Transform>(e).unwrap();
                    let r = tr.rotation;
                    tr.translation += (r * ROUSED_TO).as_dvec3() * k;
                    tr.rotation = r * Quat::from_rotation_y(ROUSED_TURN.to_radians());
                }
            }
        }
        // The watchman along the front of the yard, his lantern's light with him.
        if t >= WALK_FROM {
            let x = (walk_from.x + (t - WALK_FROM) * WALK_SPEED).min(7.0);
            let p = {
                let mut tr = s.app.world.get_mut::<Transform>(watchman).unwrap();
                tr.translation.x = x;
                tr.translation
            };
            if !off {
                let r = Quat::from_rotation_y(east);
                let at = p + (r * Vec3::new(0.24, 0.68, -0.3)).as_dvec3() * k_watch;
                s.app
                    .world
                    .get_mut::<Transform>(lantern_light)
                    .unwrap()
                    .translation = at;
            }
        }
        if off && f == 0 {
            s.app
                .world
                .get_mut::<PointLight>(lantern_light)
                .unwrap()
                .intensity_lm = 0.0;
        }
        s.app.update();
        if film {
            if f % 2 == 0 {
                let w = |a: f64, b: f64| ((t - a) / (b - a)).clamp(0.0, 1.0);
                let ease = |u: f64| u * u * (3.0 - 2.0 * u);
                let x = -3.4 + 2.6 * ease(w(2.0, 3.4)) + 4.6 * ease(w(4.2, 5.2))
                    - 3.0 * ease(w(8.8, 9.8));
                s.shoot(
                    &out.join(format!("alarm_{:03}.png", f / 2)),
                    DVec3::new(x + 0.4, 2.3, 6.4),
                    DVec3::new(x + 0.2, 1.0, -1.4),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "yard" | "yard_after" => (DVec3::new(0.6, 2.8, 9.4), DVec3::new(0.6, 1.1, -1.6)),
                // Off the right shoulder, ahead: the pointing arm side on.
                n if n.starts_with("spot") => (
                    side_on(spot_at, 0.55, 2.5, 1.4) + DVec3::Y * 1.6,
                    spot_at + DVec3::new(0.0, 1.3, 0.0),
                ),
                n if n.starts_with("horn") => (
                    side_on(horn_at, std::f32::consts::PI - 0.35, 1.8, 1.6) + DVec3::Y * 1.6,
                    horn_at + DVec3::new(0.0, 1.4, 0.0),
                ),
                "ring_haul_front" => (
                    ring_at + DVec3::new(2.0, 1.6, 2.6),
                    ring_at + DVec3::new(0.2, 1.3, 0.0),
                ),
                n if n.starts_with("ring") => (
                    ring_at + DVec3::new(0.4, 1.8, 3.6),
                    ring_at + DVec3::new(0.3, 1.5, 0.0),
                ),
                n if n.starts_with("wake") => (
                    cots[0] + DVec3::new(0.3, 1.7, 3.0),
                    cots[0] + DVec3::new(0.0, 0.8, -0.2),
                ),
                n if n.starts_with("rouse") => (
                    cots[1] + DVec3::new(0.8, 1.6, 2.8),
                    cots[1] + DVec3::new(0.3, 0.75, -0.2),
                ),
                "barracks_after" => (DVec3::new(bx, 2.0, 3.4), DVec3::new(bx, 0.9, -2.6)),
                _ => {
                    let p = s.app.world.get::<Transform>(watchman).unwrap().translation;
                    (p + DVec3::new(1.2, 1.3, 2.4), p + DVec3::new(0.2, 0.9, 0.0))
                }
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Takedowns dropped from above in a castle yard at sundown: two guards stand with their
/// backs to a wall 1.6 m high; one attacker steps off it onto the left guard's back and rides
/// him down, the other drops on the right guard with a dagger. On each trigger the attacker's
/// root is put on the ground `DROP_FROM` behind its victim (the clip carries the end of the
/// fall). `DROPS_OFF=1` plays the knockout from behind from the landing instead, as the game
/// did before.
fn drops(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        DROP_FROM, DROPPED_ON, KNOCKED_OUT_FROM_BEHIND, STABBED_FROM_ABOVE, TAKEDOWN_BEHIND,
        TAKEDOWN_DROP, TAKEDOWN_DROP_LETHAL, TAKEDOWN_KNOCKOUT,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("DROPS_OFF").is_ok();
    let film = std::env::var("DROPS_FILM").is_ok();
    let only = std::env::var("DROPS_ONLY").ok();
    let mut s = stage(width, height);
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 7_500.0;
            l.color = [1.0, 0.76, 0.52];
            *t = Transform::default().looking_at(DVec3::new(-0.7, -0.35, -0.6), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(3700 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    // Flagstones, the low wall the attackers stand on (its top walkable), the curtain wall
    // behind with its merlons, a tower corner, torches.
    let stone = 0x837c70;
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[
            ([40.0, 0.04, 30.0], DVec3::new(0.0, 0.02, 0.0), 0x6f6a61),
            ([9.0, 1.62, 0.5], DVec3::new(0.0, 0.81, -0.78), 0x8a8274),
        ],
    );
    let mut wall = vec![
        ([18.0, 4.2, 0.9], DVec3::new(0.0, 2.1, -5.2), stone),
        ([3.2, 6.2, 3.2], DVec3::new(-7.0, 3.1, -4.6), 0x787166),
        ([9.1, 0.08, 0.56], DVec3::new(0.0, 1.62, -0.78), 0x726b60),
    ];
    for j in 0..12 {
        wall.push((
            [0.8, 0.7, 0.9],
            DVec3::new(-5.4 + j as f64 * 1.4, 4.55, -5.2),
            stone,
        ));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &wall);
    for j in 0..14 {
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[
                (
                    [16.0, 0.006, 0.03],
                    DVec3::new(0.0, 0.043, -4.2 + j as f64 * 0.7),
                    0x57524a,
                ),
                (
                    [0.03, 0.006, 10.0],
                    DVec3::new(-7.0 + j as f64 * 1.1, 0.043, 0.5),
                    0x57524a,
                ),
            ],
        );
    }
    for x in [-3.6f64, 3.6] {
        let at = DVec3::new(x, 2.3, -4.7);
        for (shape, material, t) in [
            (
                Shape::Cuboid {
                    size: [0.06, 0.5, 0.06],
                },
                StandardMaterial::hex(0x2b2b2d).with_roughness(0.6),
                Transform::from_translation(at),
            ),
            (
                Shape::Sphere {
                    radius: 0.07,
                    segments: 10,
                },
                StandardMaterial::hex(0xffb050).with_emissive([1.0, 0.55, 0.2], 9.0),
                Transform::from_translation(at + DVec3::Y * 0.3),
            ),
        ] {
            s.app.world.spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, material),
            ));
        }
        let lt = Transform::from_translation(at + DVec3::new(0.0, 0.35, 0.25));
        s.app.world.spawn((
            lt,
            GlobalTransform::from(lt),
            PointLight {
                color: [1.0, 0.6, 0.28],
                intensity_lm: 1200.0,
                range: 9.0,
                radius: 0.06,
            },
        ));
    }
    // The pairs, the guards facing the yard (+Z) with their backs to the wall, each attacker
    // standing on the wall top behind: (attacker, victim, x, when, attacker clip, victim clip).
    let pairs = [
        (6usize, 1usize, -1.5f64, 1.0f64, TAKEDOWN_DROP, DROPPED_ON),
        (8, 3, 1.5, 4.4, TAKEDOWN_DROP_LETHAL, STABBED_FROM_ABOVE),
    ];
    let to_yard = std::f32::consts::PI;
    let mut bodies = vec![];
    for &(a, v, x, at, ac, vc) in &pairs {
        let victim = spawn(&mut s, v, DVec3::new(x, 0.0, 0.0), to_yard);
        let attacker = spawn(&mut s, a, DVec3::new(x, 1.66, -0.66), to_yard);
        let k = people[a].1 as f64 / 1.8;
        // Where the game puts the root as it drops (behind the victim is -Z here).
        let landing = if off {
            DVec3::new(x, 0.0, -TAKEDOWN_BEHIND as f64 * k)
        } else {
            DVec3::new(x, 0.0, -DROP_FROM.z as f64 * k)
        };
        let (ac, vc) = if off {
            (TAKEDOWN_KNOCKOUT, KNOCKED_OUT_FROM_BEHIND)
        } else {
            (ac, vc)
        };
        bodies.push((attacker, victim, x, at, ac, vc, landing));
    }
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let last = 7.8;
    let (a0, b0) = (pairs[0].3, pairs[1].3);
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 0.6),
        ("drop_air", a0 + 0.06),
        ("drop_hit", a0 + 0.18),
        ("drop_ride", a0 + 0.4),
        ("drop_knees", a0 + 0.6),
        ("drop_down", a0 + 1.05),
        ("drop_pin", a0 + 1.5),
        ("drop_up", a0 + 2.5),
        ("lethal_air", b0 + 0.06),
        ("lethal_stab", b0 + 0.22),
        ("lethal_ride", b0 + 0.45),
        ("lethal_down", b0 + 1.1),
        ("lethal_out", b0 + 1.55),
        ("lethal_sheathe", b0 + 1.9),
        ("lethal_up", b0 + 2.7),
        ("yard_after", 7.6),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        for &(attacker, victim, _, at, ac, vc, landing) in &bodies {
            if now(at) {
                s.app
                    .world
                    .get_mut::<Transform>(attacker)
                    .unwrap()
                    .translation = landing;
                trigger(&mut s, attacker, ac);
                trigger(&mut s, victim, vc);
            }
        }
        s.app.update();
        let pair_x = |i: usize| bodies[i].2;
        if film {
            if f % 2 == 0 {
                let w = |a: f64, b: f64| ((t - a) / (b - a)).clamp(0.0, 1.0);
                let ease = |u: f64| u * u * (3.0 - 2.0 * u);
                let x = pair_x(0) + (pair_x(1) - pair_x(0)) * ease(w(3.6, 4.3));
                let focus = DVec3::new(x, 0.0, 0.2);
                s.shoot(
                    &out.join(format!("drops_{:03}.png", f / 2)),
                    focus + DVec3::new(2.8, 2.1, 4.0),
                    focus + DVec3::new(-0.2, 1.25, -0.1),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let pair = usize::from(name.starts_with("lethal"));
            let c = DVec3::new(pair_x(pair), 0.0, 0.0);
            let (eye, target) = match name {
                "yard" | "yard_after" => (DVec3::new(0.8, 2.6, 8.6), DVec3::new(0.0, 1.35, -0.4)),
                // From the side, high, as it lands.
                "drop_air" | "drop_hit" | "lethal_air" | "lethal_stab" => (
                    c + DVec3::new(2.8, 1.9, 0.9),
                    c + DVec3::new(0.0, 1.45, -0.2),
                ),
                "drop_ride" | "drop_knees" | "lethal_ride" => {
                    (c + DVec3::new(2.3, 1.5, 2.0), c + DVec3::new(0.0, 0.9, 0.0))
                }
                // From the front, where it lies facing.
                _ => (
                    c + DVec3::new(1.3, 1.5, 3.2),
                    c + DVec3::new(0.0, 0.55, 0.5),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Two of the fallen pulled clear of a burning street by the armpits: one knocked out, one
/// dead, both lying on their faces with their heads toward the cart. Each rescuer walks up
/// to the head, squats, works its hands in under the armpits and hauls the chest up, walks
/// backward bent low dragging the body to the cart, and lowers it there. `DRAGS_OFF=1` plays
/// what there was before: the rescuer backs away and the body's root slides after it, lying
/// as it lay.
fn drags(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        DRAG_FROM, DRAG_SPEED, DRAG_TURN, DRAGGING_BODY, DROPPED_FROM_DRAG, GRAB_SECS,
        GRAB_TO_DRAG, GRABBED_TO_DRAG, KNOCKED_OUT_FROM_BEHIND, LET_GO_DRAG, LET_GO_SECS,
        STABBED_FROM_ABOVE,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("DRAGS_OFF").is_ok();
    let film = std::env::var("DRAGS_FILM").is_ok();
    let only = std::env::var("DRAGS_ONLY").ok();
    let mut s = stage(width, height);
    // A hazy afternoon sun.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 8_000.0;
            l.color = [1.0, 0.84, 0.68];
            *t = Transform::default().looking_at(DVec3::new(0.5, -0.45, -0.7), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(3800 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let solid = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, material),
        ));
    };
    // The street: packed earth, house fronts behind, a burning house on the left, the cart
    // on the right the fallen are pulled to.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 30.0], DVec3::new(0.0, 0.02, -3.0), 0x64594a)],
    );
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([6.0, 3.6, 0.5], DVec3::new(-6.4, 1.8, -4.2), 0x3a3029),
            ([7.0, 3.8, 0.5], DVec3::new(0.4, 1.9, -4.4), 0x8d8170),
            ([6.0, 3.4, 0.5], DVec3::new(7.0, 1.7, -4.2), 0x968a78),
            ([1.0, 2.1, 0.08], DVec3::new(1.4, 1.05, -4.12), 0x3e2c1d),
            ([0.8, 0.7, 0.06], DVec3::new(-1.2, 2.0, -4.12), 0x1d1915),
            ([7.2, 0.3, 1.0], DVec3::new(0.4, 3.9, -4.1), 0x4c3b2d),
            // Charred beams fallen across the street by the burning house.
            ([2.4, 0.16, 0.18], DVec3::new(-4.6, 0.1, -1.6), 0x1e1814),
            ([0.18, 0.16, 2.0], DVec3::new(-5.6, 0.1, 0.2), 0x241c16),
        ],
    );
    // The burning house: fire showing in its windows and door, embers along the fallen
    // beams, each with a light.
    let glow = |s: &mut Stage, size: [f32; 3], at: DVec3, strength: f32, lm: f32| {
        solid(
            s,
            Shape::Cuboid { size },
            StandardMaterial::hex(0xff7020).with_emissive([1.0, 0.42, 0.1], strength),
            Transform::from_translation(at),
        );
        if lm > 0.0 {
            let lt = Transform::from_translation(at + DVec3::new(0.0, 0.1, 0.6));
            s.app.world.spawn((
                lt,
                GlobalTransform::from(lt),
                PointLight {
                    color: [1.0, 0.5, 0.2],
                    intensity_lm: lm,
                    range: 9.0,
                    radius: 0.3,
                },
            ));
        }
    };
    glow(
        &mut s,
        [0.8, 0.7, 0.04],
        DVec3::new(-5.2, 2.2, -3.93),
        9.0,
        4000.0,
    );
    glow(
        &mut s,
        [0.8, 0.7, 0.04],
        DVec3::new(-7.6, 2.2, -3.93),
        7.0,
        2500.0,
    );
    glow(
        &mut s,
        [1.0, 2.0, 0.04],
        DVec3::new(-6.4, 1.0, -3.93),
        10.0,
        6000.0,
    );
    for (x, z, lm) in [
        (-5.2, -1.6, 900.0),
        (-4.2, -1.55, 0.0),
        (-5.6, 0.0, 700.0),
        (-5.62, 0.8, 0.0),
    ] {
        glow(&mut s, [0.22, 0.04, 0.16], DVec3::new(x, 0.19, z), 6.0, lm);
    }
    // Soot up the wall above the openings.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([1.2, 1.3, 0.02], DVec3::new(-5.2, 3.0, -3.94), 0x14110f),
            ([1.6, 1.5, 0.02], DVec3::new(-6.4, 2.6, -3.945), 0x14110f),
        ],
    );
    // The cart: a low bed on two wheels, sacks heaped on it.
    let cart = DVec3::new(3.3, 0.0, -0.4);
    boxes(
        &mut s,
        cart,
        0.0,
        false,
        &[
            ([1.2, 0.06, 2.0], DVec3::new(0.0, 0.56, 0.0), 0x6a4c30),
            ([0.05, 0.22, 2.0], DVec3::new(-0.6, 0.7, 0.0), 0x5c4128),
            ([0.05, 0.22, 2.0], DVec3::new(0.6, 0.7, 0.0), 0x5c4128),
            ([0.7, 0.4, 0.6], DVec3::new(0.05, 0.8, -0.5), 0xa08e66),
            ([0.6, 0.34, 0.5], DVec3::new(-0.1, 0.78, 0.3), 0x988560),
            ([0.06, 0.05, 1.6], DVec3::new(-0.3, 0.4, 1.7), 0x5c4128),
            ([0.06, 0.05, 1.6], DVec3::new(0.3, 0.4, 1.7), 0x5c4128),
        ],
    );
    for x in [-0.66f64, 0.66] {
        let t = Transform::from_translation(cart + DVec3::new(x, 0.42, 0.0))
            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2));
        solid(
            &mut s,
            Shape::Cylinder {
                radius: 0.42,
                height: 0.07,
                segments: 20,
            },
            StandardMaterial::hex(0x4a3420).with_roughness(0.9),
            t,
        );
    }
    for (x, z) in [(5.4, -3.4), (5.95, -3.5), (-2.8, -3.6)] {
        solid(
            &mut s,
            Shape::Cylinder {
                radius: 0.3,
                height: 0.85,
                segments: 18,
            },
            StandardMaterial::hex(0x5b3e26).with_roughness(0.8),
            Transform::from_translation(DVec3::new(x, 0.43, z)),
        );
    }
    // The pairs: (rescuer, body, body root, how it went down, grab at). The bodies lie on
    // their faces with their heads toward the cart (+X): turned -90 degrees.
    let pairs = [
        (
            6usize,
            1usize,
            DVec3::new(-2.3, 0.0, 0.7),
            KNOCKED_OUT_FROM_BEHIND,
            4.6f64,
        ),
        (8, 3, DVec3::new(-1.6, 0.0, -1.3), STABBED_FROM_ABOVE, 5.4),
    ];
    let body_yaw = -std::f32::consts::FRAC_PI_2;
    let rescuer_yaw = body_yaw + DRAG_TURN.to_radians();
    // Walking up from the cart side, then the drag.
    const WALK_SECS: f64 = 1.9;
    const WALK_LEN: f64 = 2.4;
    const DRAG_SECS: f64 = 3.0;
    let mut group = vec![];
    for &(r, b, root, down, grab) in &pairs {
        let k = people[r].1 as f64 / 1.8;
        let turn = Quat::from_rotation_y(body_yaw);
        let spot = root + (turn * DRAG_FROM).as_dvec3() * k;
        let body = spawn(&mut s, b, root, body_yaw);
        let rescuer = spawn(&mut s, r, spot + DVec3::X * WALK_LEN, rescuer_yaw);
        group.push((rescuer, body, spot, down, grab, k));
    }
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    // Each pair's moments: grab, drag from, let go.
    let moments = |g: usize| {
        let grab = pairs[g].4;
        let drag = grab + GRAB_SECS as f64 - 0.25;
        (grab, drag, drag + DRAG_SECS + 0.2)
    };
    let last = moments(1).2 + LET_GO_SECS as f64 + 1.0;
    let (a, b) = (pairs[0].4, pairs[1].4);
    let (_, a_drag, a_let) = moments(0);
    let (_, b_drag, b_let) = moments(1);
    let stills: Vec<(&str, f64)> = vec![
        ("street", 3.2),
        ("ko_squat", a + 0.45),
        ("ko_grab", a + 0.62),
        ("ko_haul", a + 1.15),
        ("ko_drag", a_drag + 1.2),
        ("ko_drag_back", a_drag + 2.0),
        ("ko_lower", a_let + 0.6),
        ("ko_down", a_let + 2.2),
        ("dead_grab", b + 0.62),
        ("dead_haul", b + 1.2),
        ("dead_drag", b_drag + 1.5),
        ("dead_drag_side", b_drag + 2.4),
        ("dead_down", b_let + 2.2),
        ("street_after", last - 0.2),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let film_from = 2.4;
    let mut prev = vec![DVec3::ZERO; group.len()];
    let mut dragged = vec![0.0f64; group.len()];
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 0 {
            for &(_, body, _, down, _, _) in &group {
                trigger(&mut s, body, down);
            }
        }
        for (g, &(rescuer, body, spot, _, grab, k)) in group.iter().enumerate() {
            let (_, drag, let_go) = moments(g);
            let walk_at = grab - 0.25 - WALK_SECS;
            // Walking up to the head; then backing away with the body, easing in and out.
            let along = WALK_LEN * (1.0 - ease((t - walk_at) / WALK_SECS));
            let pace = ease((t - drag) / 0.4) * (1.0 - ease((t - drag - DRAG_SECS + 0.4) / 0.4));
            dragged[g] += DRAG_SPEED as f64 * k * pace * STEP;
            // Let go, a step back off the head.
            let back = 0.6 * ease((t - let_go - LET_GO_SECS as f64 + 0.1) / 0.9);
            let at = spot + DVec3::X * (along + dragged[g] + back);
            s.app
                .world
                .get_mut::<Transform>(rescuer)
                .unwrap()
                .translation = at;
            if now(grab) && !off {
                set(&mut s, rescuer, DRAGGING_BODY, 1.0);
                trigger(&mut s, rescuer, GRAB_TO_DRAG);
                trigger(&mut s, body, GRABBED_TO_DRAG);
            }
            if now(let_go) && !off {
                set(&mut s, rescuer, DRAGGING_BODY, 0.0);
                trigger(&mut s, rescuer, LET_GO_DRAG);
                trigger(&mut s, body, DROPPED_FROM_DRAG);
            }
            // The body's root keeps its place from the rescuer's while it is dragged.
            if t >= drag && t < let_go && f > 0 {
                let d = at - prev[g];
                s.app.world.get_mut::<Transform>(body).unwrap().translation += d;
            }
            prev[g] = at;
        }
        s.app.update();
        if film {
            if f % 2 == 0 && t >= film_from {
                let c = (s.at(group[0].0) + s.at(group[1].0)) * 0.5;
                let x = c.x.clamp(-1.0, 2.6);
                s.shoot(
                    &out.join(format!(
                        "drags_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    DVec3::new(x + 1.2, 2.2, 5.2),
                    DVec3::new(x - 0.6, 0.6, -0.4),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let g = usize::from(name.starts_with("dead"));
            let r = s.at(group[g].0);
            let c = DVec3::new(r.x, 0.0, r.z);
            let (eye, target) = match name {
                "street" | "street_after" => {
                    (DVec3::new(-0.4, 3.0, 8.0), DVec3::new(-1.0, 0.8, -1.0))
                }
                // From the side, low, where the hands go in.
                n if n.ends_with("squat") || n.ends_with("grab") || n.ends_with("haul") => (
                    c + DVec3::new(-0.3, 1.1, 2.4),
                    c + DVec3::new(-0.5, 0.45, 0.0),
                ),
                // From behind the dragger, over the shoulder.
                "ko_drag_back" => (
                    c + DVec3::new(1.9, 1.6, 0.9),
                    c + DVec3::new(-0.8, 0.4, 0.0),
                ),
                "dead_drag_side" => (
                    c + DVec3::new(-0.5, 1.2, -2.6),
                    c + DVec3::new(-0.5, 0.45, 0.0),
                ),
                // From the front, the body coming on behind.
                n if n.ends_with("drag") => (
                    c + DVec3::new(-2.6, 1.3, 1.6),
                    c + DVec3::new(-0.4, 0.55, 0.0),
                ),
                // Lowered: from the far side (the other pair stands on the near one).
                "dead_down" => (
                    c + DVec3::new(-0.6, 1.4, -2.6),
                    c + DVec3::new(-0.7, 0.35, 0.0),
                ),
                // Lowered: from the side.
                _ => (
                    c + DVec3::new(-0.6, 1.4, 2.6),
                    c + DVec3::new(-0.7, 0.35, 0.0),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Two hurt men sitting slumped in a lane at dusk after a brawl, one against a cart wheel, one
/// against a barrel. A friend walks up to each, turns beside him, squats, draws his arm over
/// his shoulders and gets him up, and they walk off together up the lane, the hurt one
/// limping and leaning on the other. `SUPPORTS_OFF=1` plays what there was before: each gets
/// up by himself and limps along beside his friend.
fn supports(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        HELP_UP, HELP_UP_SECS, HELPED_UP, HELPER_AT, LAME, SLUMPED, SUPPORT_SPEED, SUPPORTED,
        SUPPORTING,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("SUPPORTS_OFF").is_ok();
    let film = std::env::var("SUPPORTS_FILM").is_ok();
    let only = std::env::var("SUPPORTS_ONLY").ok();
    let mut s = stage(width, height);
    // Dusk: a low warm sun from the left.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 6_500.0;
            l.color = [1.0, 0.74, 0.5];
            *t = Transform::default().looking_at(DVec3::new(0.8, -0.32, -0.5), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(3900 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let solid = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, material),
        ));
    };
    // The lane: packed earth between house fronts, an inn door ahead with a lamp.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 40.0], DVec3::new(0.0, 0.02, -3.0), 0x5f5546)],
    );
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([0.5, 3.6, 16.0], DVec3::new(-4.2, 1.8, -2.0), 0x8a7d6a),
            ([0.5, 3.4, 16.0], DVec3::new(4.6, 1.7, -2.0), 0x958873),
            ([9.0, 3.8, 0.5], DVec3::new(0.2, 1.9, -8.0), 0x857865),
            ([1.1, 2.2, 0.08], DVec3::new(0.4, 1.1, -7.72), 0x3e2c1d),
            ([0.08, 2.1, 1.0], DVec3::new(-3.92, 1.05, -3.0), 0x3a2a1c),
            ([0.06, 0.8, 0.7], DVec3::new(4.32, 1.9, -1.0), 0x1d1915),
            ([0.06, 0.8, 0.7], DVec3::new(-3.92, 1.9, 1.6), 0x1d1915),
            // A trestle by the wall with a jug and cups knocked over.
            ([1.6, 0.06, 0.6], DVec3::new(3.6, 0.78, 1.2), 0x6a4c30),
            ([0.06, 0.75, 0.5], DVec3::new(2.9, 0.38, 1.2), 0x5c4128),
            ([0.06, 0.75, 0.5], DVec3::new(4.3, 0.38, 1.2), 0x5c4128),
        ],
    );
    let lamp_at = DVec3::new(1.3, 2.3, -7.6);
    solid(
        &mut s,
        Shape::Sphere {
            radius: 0.08,
            segments: 10,
        },
        StandardMaterial::hex(0xffb050).with_emissive([1.0, 0.6, 0.25], 9.0),
        Transform::from_translation(lamp_at),
    );
    let lt = Transform::from_translation(lamp_at + DVec3::new(0.0, 0.0, 0.4));
    s.app.world.spawn((
        lt,
        GlobalTransform::from(lt),
        PointLight {
            color: [1.0, 0.62, 0.3],
            intensity_lm: 2500.0,
            range: 10.0,
            radius: 0.08,
        },
    ));
    // The pairs: (helper, hurt, hurt's root, help up at). Both hurt face down the lane (-Z),
    // sitting against what is behind them.
    let pairs = [
        (5usize, 1usize, DVec3::new(-1.6, 0.0, 1.2), 3.2f64),
        (8, 3, DVec3::new(1.4, 0.0, 2.0), 4.4),
    ];
    // A cart behind the first (its wheel at his back), a barrel behind the second.
    let wheel = pairs[0].2 + DVec3::new(0.0, 0.48, 0.62);
    solid(
        &mut s,
        Shape::Cylinder {
            radius: 0.48,
            height: 0.08,
            segments: 22,
        },
        StandardMaterial::hex(0x4a3420).with_roughness(0.9),
        Transform::from_translation(wheel)
            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
    );
    boxes(
        &mut s,
        wheel + DVec3::new(-0.7, 0.0, 0.0),
        0.0,
        false,
        &[
            ([1.3, 0.07, 2.0], DVec3::new(0.0, 0.14, 0.4), 0x6a4c30),
            ([0.05, 0.3, 2.0], DVec3::new(-0.62, 0.3, 0.4), 0x5c4128),
            ([1.0, 0.36, 0.6], DVec3::new(0.0, 0.36, 0.0), 0xa08e66),
        ],
    );
    solid(
        &mut s,
        Shape::Cylinder {
            radius: 0.32,
            height: 0.9,
            segments: 18,
        },
        StandardMaterial::hex(0x5b3e26).with_roughness(0.8),
        Transform::from_translation(pairs[1].2 + DVec3::new(0.0, 0.45, 0.68)),
    );
    // Each helper walks up from down the lane (facing back up it, +Z) to his place beside the
    // hurt one, then turns to face the way they will go.
    const WALK_IN: f64 = 2.2;
    const TURN_SECS: f64 = 0.7;
    const IN_LEN: f64 = 2.4;
    const WALK_OFF: f64 = 5.6;
    let mut group = vec![];
    for &(h, hurt, root, at) in &pairs {
        let k = people[h].1 as f64 / 1.8;
        let spot = root + HELPER_AT.as_dvec3() * k;
        let hurt_e = spawn(&mut s, hurt, root, 0.0);
        s.app
            .world
            .get_mut::<AnimationParams>(hurt_e)
            .unwrap()
            .set(SLUMPED, 1.0);
        let helper = spawn(&mut s, h, spot - DVec3::Z * IN_LEN, std::f32::consts::PI);
        group.push((helper, hurt_e, spot, at, k));
    }
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    let off_at = |g: usize| pairs[g].3 + HELP_UP_SECS as f64 + 0.1;
    let last = off_at(1) + WALK_OFF + 1.0;
    let (a, b) = (pairs[0].3, pairs[1].3);
    let (a_off, b_off) = (off_at(0), off_at(1));
    let stills: Vec<(&str, f64)> = vec![
        ("lane", 1.0),
        ("a_beside", a - 0.15),
        ("a_squat", a + 0.6),
        ("a_arm", a + 1.15),
        ("a_rise", a + 1.75),
        ("a_up", a + 2.4),
        ("a_walk", a_off + 2.2),
        ("a_walk_side", a_off + 3.2),
        ("a_walk_back", a_off + 4.2),
        ("b_arm", b + 1.15),
        ("b_rise", b + 1.75),
        ("b_walk", b_off + 2.6),
        ("lane_after", last - 0.4),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let film_from = 0.8;
    let mut prev = vec![DVec3::ZERO; group.len()];
    let mut walked = vec![0.0f64; group.len()];
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        for (g, &(helper, hurt, spot, at, k)) in group.iter().enumerate() {
            let walk_at = at - 0.3 - TURN_SECS - WALK_IN;
            let came = IN_LEN * ease((t - walk_at) / WALK_IN);
            let turn = ease((t - walk_at - WALK_IN) / TURN_SECS);
            let start = off_at(g);
            let pace = ease((t - start) / 0.6) * (1.0 - ease((t - start - WALK_OFF + 0.6) / 0.6));
            walked[g] += SUPPORT_SPEED as f64 * k * pace * STEP;
            let pos = spot - DVec3::Z * (IN_LEN - came) - DVec3::Z * walked[g];
            {
                let mut tr = s.app.world.get_mut::<Transform>(helper).unwrap();
                tr.translation = pos;
                tr.rotation = Quat::from_rotation_y(std::f32::consts::PI * (1.0 - turn as f32));
            }
            if now(at) {
                set(&mut s, hurt, SLUMPED, 0.0);
                if !before {
                    set(&mut s, helper, SUPPORTING, 1.0);
                    set(&mut s, hurt, SUPPORTED, 1.0);
                    trigger(&mut s, helper, HELP_UP);
                    trigger(&mut s, hurt, HELPED_UP);
                }
            }
            // Limping once on his feet (a stiff knee while getting up kicks the leg out).
            if now(start) {
                set(&mut s, hurt, LAME[0], 1.0);
            }
            if t >= start && f > 0 {
                let d = pos - prev[g];
                s.app.world.get_mut::<Transform>(hurt).unwrap().translation += d;
            }
            prev[g] = pos;
        }
        s.app.update();
        if film {
            if f % 2 == 0 && t >= film_from {
                // Both pairs in frame, backing up the lane ahead of them.
                let z = ((s.at(group[0].0).z + s.at(group[1].0).z) * 0.5).clamp(-3.0, 1.2);
                s.shoot(
                    &out.join(format!(
                        "supports_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    DVec3::new(1.2, 2.3, z - 5.4),
                    DVec3::new(-0.1, 0.85, z + 0.3),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let g = usize::from(name.starts_with("b_"));
            let p = s.at(group[g].0);
            let c = DVec3::new(p.x, 0.0, p.z);
            let (eye, target) = match name {
                "lane" | "lane_after" => (DVec3::new(0.6, 2.6, -6.4), DVec3::new(-0.2, 0.8, 0.6)),
                // Getting up: from ahead and to the helper's side.
                "a_beside" | "a_squat" | "a_arm" | "a_rise" | "a_up" | "b_arm" | "b_rise" => (
                    c + DVec3::new(1.5, 1.2, -2.0),
                    c + DVec3::new(-0.35, 0.6, 0.15),
                ),
                "a_walk_side" => (
                    c + DVec3::new(2.8, 1.3, -0.4),
                    c + DVec3::new(-0.2, 0.95, 0.0),
                ),
                "a_walk_back" => (
                    c + DVec3::new(-0.3, 1.7, 3.0),
                    c + DVec3::new(-0.2, 1.1, 0.0),
                ),
                // Walking: from ahead.
                _ => (
                    c + DVec3::new(0.5, 1.5, -3.4),
                    c + DVec3::new(-0.2, 1.0, 0.0),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Carrying the wounded in on stretchers across an infirmary courtyard on a grey morning.
/// Two men each lie on a stretcher by the gate cart; two bearers walk up to each, turn to
/// their ends, squat and lift together, carry it in step toward the infirmary door and set
/// it down. `STRETCHERS_OFF=1` plays what there was before: the bearers walk up and along as
/// they always did and the stretcher slides along between them at hand height.
fn stretchers(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        CARRYING_STRETCHER, GRIP_Z, LIFT_STRETCHER, LIFT_STRETCHER_SECS, ON_STRETCHER, POLE_HELD,
        SET_DOWN_STRETCHER, SET_DOWN_STRETCHER_SECS, STRETCHER_END, STRETCHER_LENGTH,
    };
    use engine_anim::stretcher::{StretcherPart, spawn_stretcher};
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("STRETCHERS_OFF").is_ok();
    let film = std::env::var("STRETCHERS_FILM").is_ok();
    let only = std::env::var("STRETCHERS_ONLY").ok();
    let mut s = stage(width, height);
    // A grey morning: a high, cool sun from the right.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 8_000.0;
            l.color = [0.92, 0.95, 1.0];
            *t = Transform::default().looking_at(DVec3::new(-0.6, -0.62, -0.45), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(4100 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let solid = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, material),
        ));
    };
    // The courtyard: flagstones inside cloister walls, the infirmary door ahead.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 40.0], DVec3::new(0.0, 0.02, -3.0), 0x7a7468)],
    );
    let mut walls = vec![
        ([0.6, 4.2, 22.0], DVec3::new(-5.4, 2.1, -1.0), 0xa39985),
        ([0.6, 4.0, 22.0], DVec3::new(5.6, 2.0, -1.0), 0xa89e8b),
        ([11.6, 4.6, 0.6], DVec3::new(0.1, 2.3, -9.0), 0x9d937f),
        // The gate wall behind, the gate standing open.
        ([4.0, 4.0, 0.6], DVec3::new(-3.4, 2.0, 9.6), 0xa39985),
        ([4.4, 4.0, 0.6], DVec3::new(3.6, 2.0, 9.6), 0xa39985),
        ([3.0, 0.9, 0.6], DVec3::new(0.2, 3.55, 9.6), 0xa39985),
        ([0.1, 2.9, 1.4], DVec3::new(-1.3, 1.45, 8.6), 0x4a3524),
        // The infirmary door, its step and the lamp's bracket.
        ([1.5, 2.5, 0.1], DVec3::new(0.3, 1.25, -8.68), 0x3b2a1b),
        ([2.2, 0.16, 0.7], DVec3::new(0.3, 0.08, -8.4), 0x8f8673),
        ([0.06, 0.06, 0.4], DVec3::new(1.4, 2.6, -8.5), 0x2a2622),
        // A bench under the right wall, a cot beside the door.
        ([0.45, 0.06, 2.6], DVec3::new(4.9, 0.46, -4.5), 0x6a4c30),
        ([0.4, 0.44, 0.08], DVec3::new(4.9, 0.22, -5.6), 0x5c4128),
        ([0.4, 0.44, 0.08], DVec3::new(4.9, 0.22, -3.4), 0x5c4128),
        ([0.8, 0.08, 2.0], DVec3::new(-3.6, 0.42, -7.4), 0x6e5032),
        ([0.75, 0.05, 1.9], DVec3::new(-3.6, 0.48, -7.4), 0xd8d0bc),
    ];
    // The cloister's piers along both walls.
    for i in 0..6 {
        let z = 5.5 - i as f64 * 2.6;
        walls.push(([0.5, 3.2, 0.5], DVec3::new(-4.85, 1.6, z), 0xb0a692));
        walls.push(([0.5, 3.2, 0.5], DVec3::new(5.05, 1.6, z), 0xb0a692));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &walls);
    // The cart by the gate they were brought in on, straw spilling from it.
    boxes(
        &mut s,
        DVec3::new(0.2, 0.0, 6.6),
        0.0,
        false,
        &[
            ([2.0, 0.08, 1.4], DVec3::new(0.0, 0.62, 0.0), 0x6a4c30),
            ([2.0, 0.34, 0.05], DVec3::new(0.0, 0.83, -0.68), 0x5c4128),
            ([1.7, 0.3, 1.1], DVec3::new(0.0, 0.8, 0.0), 0xc4a865),
            ([1.2, 0.05, 0.9], DVec3::new(-0.4, 0.04, -1.0), 0xb89c5c),
        ],
    );
    for x in [-1.05, 1.45] {
        solid(
            &mut s,
            Shape::Cylinder {
                radius: 0.5,
                height: 0.08,
                segments: 22,
            },
            StandardMaterial::hex(0x4a3420).with_roughness(0.9),
            Transform::from_translation(DVec3::new(x, 0.5, 6.6))
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
        );
    }
    let lamp_at = DVec3::new(1.4, 2.45, -8.3);
    solid(
        &mut s,
        Shape::Sphere {
            radius: 0.08,
            segments: 10,
        },
        StandardMaterial::hex(0xffb050).with_emissive([1.0, 0.6, 0.25], 7.0),
        Transform::from_translation(lamp_at),
    );
    let lt = Transform::from_translation(lamp_at + DVec3::new(0.0, 0.0, 0.4));
    s.app.world.spawn((
        lt,
        GlobalTransform::from(lt),
        PointLight {
            color: [1.0, 0.62, 0.3],
            intensity_lm: 1800.0,
            range: 9.0,
            radius: 0.08,
        },
    ));
    // The pairs: (front bearer, back bearer, the hurt, the stretcher's middle, how late, the
    // side the bearers come from: -1 left, 1 right).
    let pairs = [
        (
            1usize,
            6usize,
            3usize,
            DVec3::new(-1.6, 0.0, 2.2),
            0.0f64,
            -1.0f64,
        ),
        (5, 8, 7, DVec3::new(1.7, 0.0, 3.6), 1.6, 1.0),
    ];
    const WALK_IN: f64 = 2.3;
    const IN_LEN: f64 = 2.2;
    const TURN_SECS: f64 = 0.7;
    const CARRY_SECS: f64 = 5.6;
    const CARRY_SPEED: f64 = 0.85;
    let half = STRETCHER_LENGTH as f64 * 0.5;
    struct Pair {
        bearers: [Entity; 2],
        spots: [DVec3; 2],
        hurt: Entity,
        stretcher: Entity,
        mid: DVec3,
        late: f64,
        side: f64,
    }
    let mut group = vec![];
    for &(front, back, hurt, mid, late, side) in &pairs {
        let k = |i: usize| people[i].1 as f64 / 1.8;
        let spots = [
            mid - DVec3::Z * (half + GRIP_Z[0] as f64 * k(front)),
            mid + DVec3::Z * (half - GRIP_Z[1] as f64 * k(back)),
        ];
        let yaw = (side * std::f64::consts::FRAC_PI_2) as f32;
        let from = DVec3::X * side * IN_LEN;
        let bearers = [
            spawn(&mut s, front, spots[0] + from, yaw),
            spawn(&mut s, back, spots[1] + from, yaw),
        ];
        for (end, &b) in bearers.iter().enumerate() {
            s.app
                .world
                .get_mut::<AnimationParams>(b)
                .unwrap()
                .set(STRETCHER_END, end as f32);
        }
        let hurt_e = spawn(&mut s, hurt, mid, 0.0);
        let stretcher = spawn_stretcher(
            &mut s.app.world,
            Transform::from_translation(mid),
            bearers[0],
            bearers[1],
            Some(hurt_e),
        );
        group.push(Pair {
            bearers,
            spots,
            hurt: hurt_e,
            stretcher,
            mid,
            late,
            side,
        });
    }
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    // Before: the stretcher, its parts and the hurt put straight where it should be.
    let place = |s: &mut Stage, p: &Pair, at: Transform| {
        let w = &mut s.app.world;
        *w.get_mut::<Transform>(p.stretcher).unwrap() = at;
        let mut q = w.query::<(&StretcherPart, &mut Transform)>();
        for (part, mut t) in q.iter_mut(w) {
            if part.stretcher == p.stretcher {
                t.translation = at.translation + (at.rotation * part.offset).as_dvec3();
                t.rotation = at.rotation * part.turn;
            }
        }
        let mut t = w.get_mut::<Transform>(p.hurt).unwrap();
        t.translation = at.translation;
        t.rotation = at.rotation;
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    let lift_at = |g: usize| group[g].late + 0.6 + WALK_IN + TURN_SECS + 0.3;
    let carry_at = |g: usize| lift_at(g) + LIFT_STRETCHER_SECS as f64 - 0.1;
    let down_at = |g: usize| carry_at(g) + CARRY_SECS + 0.2;
    let last = down_at(1) + SET_DOWN_STRETCHER_SECS as f64 + 0.9;
    let (a, b) = (lift_at(0), lift_at(1));
    let (a_carry, b_carry) = (carry_at(0), carry_at(1));
    let a_down = down_at(0);
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 1.0),
        ("a_ends", a - 0.1),
        ("a_squat", a + 0.6),
        ("a_lift", a + 1.05),
        ("a_up", a + 1.7),
        ("a_carry", a_carry + 2.2),
        ("a_carry_side", a_carry + 3.2),
        ("a_carry_back", a_carry + 4.2),
        ("a_down", a_down + 0.85),
        ("a_set", a_down + 1.8),
        ("b_lift", b + 1.05),
        ("b_carry", b_carry + 2.4),
        ("yard_after", last - 0.3),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let film_from = 0.8;
    let mut walked = vec![0.0f64; group.len()];
    let mut was_on = vec![false; group.len()];
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 1 {
            for p in &group {
                trigger(&mut s, p.hurt, ON_STRETCHER);
            }
        }
        for g in 0..group.len() {
            let (lift, carry, down) = (lift_at(g), carry_at(g), down_at(g));
            let p = &group[g];
            let walk_at = p.late + 0.6;
            let came = IN_LEN * ease((t - walk_at) / WALK_IN);
            let turn = ease((t - walk_at - WALK_IN) / TURN_SECS);
            let pace = ease((t - carry) / 0.6) * (1.0 - ease((t - carry - CARRY_SECS + 0.6) / 0.6));
            walked[g] += CARRY_SPEED * pace * STEP;
            let yaw = (p.side * std::f64::consts::FRAC_PI_2 * (1.0 - turn)) as f32;
            for (end, &e) in p.bearers.iter().enumerate() {
                let pos = p.spots[end] + DVec3::X * p.side * (IN_LEN - came) - DVec3::Z * walked[g];
                let mut tr = s.app.world.get_mut::<Transform>(e).unwrap();
                tr.translation = pos;
                tr.rotation = Quat::from_rotation_y(yaw);
            }
            let bearers = p.bearers;
            if now(lift) && !before {
                for e in bearers {
                    set(&mut s, e, CARRYING_STRETCHER, 1.0);
                    trigger(&mut s, e, LIFT_STRETCHER);
                }
            }
            if now(down) && !before {
                for e in bearers {
                    set(&mut s, e, CARRYING_STRETCHER, 0.0);
                    trigger(&mut s, e, SET_DOWN_STRETCHER);
                }
            }
            if before {
                let on = t >= lift + 0.5 && t < down + 0.8;
                if on || was_on[g] {
                    let mid = group[g].mid - DVec3::Z * walked[g];
                    let y = if on { POLE_HELD as f64 } else { 0.26 };
                    let at = Transform::from_translation(mid + DVec3::Y * y);
                    place(&mut s, &group[g], at);
                }
                was_on[g] = on;
            }
        }
        s.app.update();
        if film {
            if f % 2 == 0 && t >= film_from {
                // Both stretchers in frame, from ahead and to the right, backing in with them.
                let z = ((s.at(group[0].stretcher).z + s.at(group[1].stretcher).z) * 0.5)
                    .clamp(-2.5, 3.0);
                s.shoot(
                    &out.join(format!(
                        "stretchers_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    DVec3::new(2.6, 2.6, z - 5.8),
                    DVec3::new(0.0, 0.7, z + 0.2),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let g = usize::from(name.starts_with("b_"));
            let p = s.at(group[g].stretcher);
            let c = DVec3::new(p.x, 0.0, p.z);
            let out_side = group[g].side;
            let (eye, target) = match name {
                "yard" | "yard_after" => (DVec3::new(1.4, 3.0, -7.2), DVec3::new(-0.2, 0.6, 1.4)),
                // At the ends and lifting: from the open side, a little ahead.
                "a_ends" | "a_squat" | "a_lift" | "a_up" | "b_lift" | "a_down" | "a_set" => (
                    c + DVec3::new(-out_side * 3.4, 1.5, -1.6),
                    c + DVec3::new(0.0, 0.55, 0.0),
                ),
                "a_carry_side" => (
                    c + DVec3::new(-out_side * 3.6, 1.4, 0.2),
                    c + DVec3::new(0.0, 0.8, 0.0),
                ),
                "a_carry_back" => (
                    c + DVec3::new(0.8, 1.9, 3.8),
                    c + DVec3::new(0.0, 0.9, -0.4),
                ),
                // Carrying: from ahead and to the side.
                _ => (
                    c + DVec3::new(-out_side * 1.6, 1.6, -4.0),
                    c + DVec3::new(0.0, 0.8, 0.0),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// After a scuffle in a farmyard of a late afternoon: one choked man is rolled onto his face
/// and dragged clear to the barn, a knifed one is rolled over, one knocked flat comes round
/// and sits up holding his head, and another comes round against a bale and is helped home.
/// `FALLEN_OFF=1` plays what there was before: no roll (the dragger can't take a body on its
/// side), and those coming round get straight up.
fn fallen(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        CHOKED, COME_TO_SITTING, DRAG_FROM, DRAG_SPEED, DRAG_TURN, DRAGGING_BODY,
        DROPPED_FROM_DRAG, GRAB_SECS, GRAB_TO_DRAG, GRABBED_TO_DRAG, HELP_UP, HELP_UP_SECS,
        HELPED_UP, HELPER_AT, KNOCKED_OUT_FROM_BEHIND, LAME, LET_GO_DRAG, LET_GO_SECS, ROLL_FROM,
        ROLL_FROM_PARAM, ROLL_OVER, ROLL_OVER_SECS, ROLLED_MOVE, ROLLED_OVER, ROLLED_TURN,
        SIT_UP_MOVE, SIT_UP_SECS, SLUMPED, STABBED_FROM_BEHIND, SUPPORT_SPEED, SUPPORTED,
        SUPPORTING,
    };
    use engine_world::animation::AnimationTrigger;
    use std::f32::consts::PI;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("FALLEN_OFF").is_ok();
    let film = std::env::var("FALLEN_FILM").is_ok();
    let only = std::env::var("FALLEN_ONLY").ok();
    let mut s = stage(width, height);
    // A low late-afternoon sun from the front left.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 7_500.0;
            l.color = [1.0, 0.89, 0.76];
            *t = Transform::default().looking_at(DVec3::new(0.55, -0.42, 0.7), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(4300 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let k = |i: usize| people[i].1 as f64 / 1.8;
    // The yard: trodden earth, the barn behind with its door open, a fence each side, bales.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 40.0], DVec3::new(0.0, 0.02, 0.0), 0x5a5040)],
    );
    let mut parts = vec![
        ([14.0, 4.6, 0.4], DVec3::new(0.0, 2.3, 4.6), 0x58342a),
        ([2.6, 3.0, 0.06], DVec3::new(-3.6, 1.5, 4.38), 0x1c1510),
        ([14.6, 0.5, 1.2], DVec3::new(0.0, 4.75, 4.4), 0x3e322b),
        // Bales by the barn, and one behind where the last one sits.
        ([1.1, 0.5, 0.55], DVec3::new(1.6, 0.25, 3.9), 0xa89366),
        ([1.1, 0.5, 0.55], DVec3::new(2.8, 0.25, 3.9), 0xa38e61),
        ([1.1, 0.5, 0.55], DVec3::new(2.2, 0.75, 3.9), 0xae996b),
        ([1.1, 0.5, 0.55], DVec3::new(3.0, 0.25, -1.82), 0xa89366),
        // A cart by the barn door.
        ([1.4, 0.08, 2.2], DVec3::new(-5.6, 0.62, 2.4), 0x6a4c30),
        ([0.05, 0.32, 2.2], DVec3::new(-6.27, 0.82, 2.4), 0x5c4128),
    ];
    for i in 0..14 {
        let z = 3.6 - i as f64 * 1.2;
        parts.push(([0.1, 1.1, 0.1], DVec3::new(-7.0, 0.55, z), 0x5a4632));
        parts.push(([0.1, 1.1, 0.1], DVec3::new(6.6, 0.55, z), 0x5a4632));
    }
    for y in [0.5, 0.95] {
        parts.push(([0.06, 0.1, 16.0], DVec3::new(-7.0, y, -4.2), 0x6a5440));
        parts.push(([0.06, 0.1, 16.0], DVec3::new(6.6, y, -4.2), 0x6a5440));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // The fallen (all facing -Z): A choked on its side, B knocked flat on its face, C knifed
    // on its side, D choked on its side against the bale.
    let roots = [
        DVec3::new(-0.9, 0.0, 0.7),
        DVec3::new(1.2, 0.0, 1.9),
        DVec3::new(3.6, 0.0, 0.5),
        DVec3::new(3.0, 0.0, -2.4),
    ];
    let downs = [CHOKED, KNOCKED_OUT_FROM_BEHIND, STABBED_FROM_BEHIND, CHOKED];
    let who = [3usize, 7, 2, 0];
    let bodies: Vec<Entity> = (0..4)
        .map(|i| spawn(&mut s, who[i], roots[i], 0.0))
        .collect();
    // The roller who then drags A (R1), the roller of C (R2), D's friend (H).
    let (r1, r2, h) = (1usize, 8usize, 5usize);
    const IN_LEN: f64 = 2.3;
    const WALK_IN: f64 = 2.0;
    let r1_spot = roots[0] + ROLL_FROM[0].as_dvec3() * k(r1);
    let r2_spot = roots[2] + ROLL_FROM[1].as_dvec3() * k(r2);
    let roller1 = spawn(&mut s, r1, r1_spot + DVec3::Z * IN_LEN, 0.0);
    let roller2 = spawn(&mut s, r2, r2_spot + DVec3::Z * IN_LEN, 0.0);
    let h_spot = roots[3] + HELPER_AT.as_dvec3() * k(h);
    let helper = spawn(&mut s, h, h_spot - DVec3::Z * IN_LEN, PI);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    set(&mut s, roller1, ROLL_FROM_PARAM, 0.0);
    set(&mut s, roller2, ROLL_FROM_PARAM, 1.0);
    // The moments.
    const A_ROLL: f64 = 7.4;
    const B_SIT: f64 = 6.2;
    const C_ROLL: f64 = 9.2;
    const D_SIT: f64 = 7.0;
    let roll_secs = ROLL_OVER_SECS as f64;
    let sit_secs = SIT_UP_SECS as f64;
    // A after the roll: the root turned onto its face, R1 round to the head to drag it.
    let a_rolled = roots[0] + ROLLED_MOVE[0].as_dvec3() * k(who[0]);
    let a_turn = ROLLED_TURN[0].to_radians();
    let drag_spot = a_rolled + (Quat::from_rotation_y(a_turn) * DRAG_FROM).as_dvec3() * k(r1);
    let drag_yaw = a_turn + DRAG_TURN.to_radians();
    let to_head_at = A_ROLL + roll_secs + 0.1;
    const TO_HEAD: f64 = 2.0;
    let grab = to_head_at + TO_HEAD + 0.3;
    let drag_from = grab + GRAB_SECS as f64 - 0.25;
    const DRAG_SECS: f64 = 3.0;
    let let_go = drag_from + DRAG_SECS + 0.2;
    // D's friend walks up once D sits, gets him up, and they go.
    let h_walk_at = D_SIT + sit_secs - 0.6;
    const TURN_SECS: f64 = 0.7;
    let help = h_walk_at + WALK_IN + TURN_SECS + 0.3;
    let off_at = help + HELP_UP_SECS as f64 + 0.1;
    const WALK_OFF: f64 = 4.4;
    let last = (let_go + LET_GO_SECS as f64).max(off_at + WALK_OFF) + 0.8;
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 5.6),
        ("b_press", B_SIT + 0.9),
        ("b_fours", B_SIT + 1.5),
        ("b_heels", B_SIT + 1.85),
        ("b_head", B_SIT + 2.8),
        ("a_kneel", A_ROLL + 1.0),
        ("a_shove", A_ROLL + 1.5),
        ("a_rolled", A_ROLL + 2.1),
        ("d_elbow", D_SIT + 1.0),
        ("d_hip", D_SIT + 1.7),
        ("d_head", D_SIT + 2.6),
        ("c_shove", C_ROLL + 1.5),
        ("c_rolled", C_ROLL + 2.5),
        ("a_grab", grab + 0.7),
        ("a_drag", drag_from + 1.6),
        ("d_help", help + 1.6),
        ("d_walk", off_at + 2.4),
        ("yard_after", last - 0.3),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let film_from = 4.8;
    let mut dragged = 0.0f64;
    let mut walked = 0.0f64;
    let mut prev_r1 = r1_spot;
    let mut prev_h = h_spot;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 0 {
            for i in 0..4 {
                trigger(&mut s, bodies[i], downs[i]);
            }
        }
        // The rollers walk up behind the backs.
        for (e, spot, at) in [(roller1, r1_spot, A_ROLL), (roller2, r2_spot, C_ROLL)] {
            if t <= at + 0.1 {
                let came = IN_LEN * ease((t - (at - 0.3 - WALK_IN)) / WALK_IN);
                s.app.world.get_mut::<Transform>(e).unwrap().translation =
                    spot + DVec3::Z * (IN_LEN - came);
            }
        }
        if now(A_ROLL) && !before {
            trigger(&mut s, roller1, ROLL_OVER);
            trigger(&mut s, bodies[0], ROLLED_OVER);
            let mut tr = s.app.world.get_mut::<Transform>(bodies[0]).unwrap();
            tr.translation = a_rolled;
            tr.rotation = Quat::from_rotation_y(a_turn);
        }
        if now(C_ROLL) && !before {
            trigger(&mut s, roller2, ROLL_OVER);
            trigger(&mut s, bodies[2], ROLLED_OVER);
            let mut tr = s.app.world.get_mut::<Transform>(bodies[2]).unwrap();
            tr.translation = roots[2] + ROLLED_MOVE[1].as_dvec3() * k(who[2]);
            tr.rotation = Quat::from_rotation_y(ROLLED_TURN[1].to_radians());
        }
        // R1 round to the head, then the drag backward along -X.
        if t > to_head_at {
            let u = ease((t - to_head_at) / TO_HEAD);
            let pace =
                ease((t - drag_from) / 0.4) * (1.0 - ease((t - drag_from - DRAG_SECS + 0.4) / 0.4));
            if !before {
                dragged += DRAG_SPEED as f64 * k(r1) * pace * STEP;
            }
            let back = 0.6 * ease((t - let_go - LET_GO_SECS as f64 + 0.1) / 0.9);
            let pos = r1_spot.lerp(drag_spot, u) - DVec3::X * (dragged + back);
            let mut tr = s.app.world.get_mut::<Transform>(roller1).unwrap();
            tr.translation = pos;
            tr.rotation = Quat::from_rotation_y(drag_yaw * u as f32);
            if t >= drag_from && t < let_go && !before {
                let d = pos - prev_r1;
                s.app
                    .world
                    .get_mut::<Transform>(bodies[0])
                    .unwrap()
                    .translation += d;
            }
            prev_r1 = pos;
        }
        if now(grab) && !before {
            set(&mut s, roller1, DRAGGING_BODY, 1.0);
            trigger(&mut s, roller1, GRAB_TO_DRAG);
            trigger(&mut s, bodies[0], GRABBED_TO_DRAG);
        }
        if now(let_go) && !before {
            set(&mut s, roller1, DRAGGING_BODY, 0.0);
            trigger(&mut s, roller1, LET_GO_DRAG);
            trigger(&mut s, bodies[0], DROPPED_FROM_DRAG);
        }
        // Coming round.
        if now(B_SIT) {
            if before {
                trigger(&mut s, bodies[1], "get_up_front");
            } else {
                set(&mut s, bodies[1], SLUMPED, 1.0);
                trigger(&mut s, bodies[1], COME_TO_SITTING);
                s.app
                    .world
                    .get_mut::<Transform>(bodies[1])
                    .unwrap()
                    .translation += SIT_UP_MOVE[1].as_dvec3() * k(who[1]);
            }
        }
        if now(D_SIT) {
            if before {
                trigger(&mut s, bodies[3], "get_up_back");
            } else {
                set(&mut s, bodies[3], SLUMPED, 1.0);
                trigger(&mut s, bodies[3], COME_TO_SITTING);
            }
        }
        // D's friend: up from down the yard, a turn beside him, the help up, away together.
        {
            let came = IN_LEN * ease((t - h_walk_at) / WALK_IN);
            let turn = ease((t - h_walk_at - WALK_IN) / TURN_SECS);
            let pace = ease((t - off_at) / 0.6) * (1.0 - ease((t - off_at - WALK_OFF + 0.6) / 0.6));
            walked += SUPPORT_SPEED as f64 * k(h) * pace * STEP;
            let pos = h_spot - DVec3::Z * (IN_LEN - came) - DVec3::Z * walked;
            let mut tr = s.app.world.get_mut::<Transform>(helper).unwrap();
            tr.translation = pos;
            tr.rotation = Quat::from_rotation_y(PI * (1.0 - turn as f32));
            if t >= off_at && f > 0 {
                let d = pos - prev_h;
                s.app
                    .world
                    .get_mut::<Transform>(bodies[3])
                    .unwrap()
                    .translation += d;
            }
            prev_h = pos;
        }
        if now(help) {
            set(&mut s, bodies[3], SLUMPED, 0.0);
            if !before {
                set(&mut s, helper, SUPPORTING, 1.0);
                set(&mut s, bodies[3], SUPPORTED, 1.0);
                trigger(&mut s, helper, HELP_UP);
                trigger(&mut s, bodies[3], HELPED_UP);
            }
        }
        if now(off_at) {
            set(&mut s, bodies[3], LAME[0], 1.0);
        }
        s.app.update();
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "fallen_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    DVec3::new(0.9, 3.4, -7.6),
                    DVec3::new(0.5, 0.4, 0.2),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let at_of = |e: Entity, s: &Stage| {
                let p = s.at(e);
                DVec3::new(p.x, 0.0, p.z)
            };
            let (eye, target) = match name {
                "yard" | "yard_after" => (DVec3::new(0.6, 3.2, -7.4), DVec3::new(0.6, 0.4, 0.6)),
                // The rolls: from ahead, a little to the head's side, low.
                "a_kneel" | "a_shove" | "a_rolled" => {
                    let c = roots[0];
                    (
                        c + DVec3::new(-1.2, 1.3, -2.6),
                        c + DVec3::new(-0.2, 0.35, 0.2),
                    )
                }
                "c_shove" | "c_rolled" => {
                    let c = roots[2];
                    (
                        c + DVec3::new(1.0, 1.3, -2.6),
                        c + DVec3::new(0.2, 0.35, 0.2),
                    )
                }
                // Coming round: from ahead and to the side.
                "b_press" | "b_fours" | "b_heels" | "b_head" => {
                    let c = roots[1] + SIT_UP_MOVE[1].as_dvec3();
                    (
                        c + DVec3::new(-2.0, 1.2, -1.8),
                        c + DVec3::new(0.0, 0.4, 0.0),
                    )
                }
                "d_elbow" | "d_hip" | "d_head" => {
                    let c = roots[3];
                    (
                        c + DVec3::new(-1.4, 1.1, -2.0),
                        c + DVec3::new(-0.1, 0.4, 0.0),
                    )
                }
                "d_help" => {
                    let c = roots[3];
                    (
                        c + DVec3::new(-1.0, 1.3, -2.6),
                        c + DVec3::new(0.2, 0.6, 0.0),
                    )
                }
                "d_walk" => {
                    let c = at_of(helper, &s);
                    (
                        c + DVec3::new(-0.8, 1.5, -3.4),
                        c + DVec3::new(-0.2, 0.9, 0.0),
                    )
                }
                // The drag: from the side it backs toward.
                _ => {
                    let c = at_of(roller1, &s);
                    (
                        c + DVec3::new(-1.0, 1.4, -2.8),
                        c + DVec3::new(0.7, 0.4, 0.0),
                    )
                }
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// An alley behind an inn of a late afternoon: a thief takes the cloak off a guard knocked out
/// on his back. `CLOAK_OFF=1` plays what there was before: the thief stands over him and the
/// cloak jumps from the body into his hand.
fn cloak(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        CLOAK_STRIPPED, CLOAK_TAKEN_AT, ON_STRETCHER, STRIP_CLOAK, STRIP_SECS, STRIPPER_AT,
        STRIPPER_TURN,
    };
    use engine_anim::strip::{CLOAKED, HOLDING_CLOAK};
    use engine_world::animation::AnimationTrigger;
    use std::f32::consts::FRAC_PI_2;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("CLOAK_OFF").is_ok();
    let film = std::env::var("CLOAK_FILM").is_ok();
    let only = std::env::var("CLOAK_ONLY").ok();
    let mut s = stage(width, height);
    // A low warm sun down the alley from the left, the walls throwing long shade.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 6_500.0;
            l.color = [1.0, 0.86, 0.68];
            *t = Transform::default().looking_at(DVec3::new(0.75, -0.42, 0.5), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(4900 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let k = |i: usize| people[i].1 as f64 / 1.8;
    // The alley: cobbles between the inn's back wall and a warehouse, the inn's back door
    // with its step, barrels and crates stacked by it, a drain down the middle.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[
            ([40.0, 0.04, 40.0], DVec3::new(0.0, 0.02, 0.0), 0x6b645a),
            ([30.0, 0.045, 0.3], DVec3::new(0.0, 0.025, -0.9), 0x4f4a44),
        ],
    );
    let parts = vec![
        // The inn's back wall behind them, its door and step, a shuttered window.
        ([14.0, 4.4, 0.6], DVec3::new(0.0, 2.2, 4.4), 0x8e7c66),
        ([1.2, 2.2, 0.08], DVec3::new(-1.6, 1.1, 4.06), 0x3e2b1c),
        ([1.6, 0.18, 0.6], DVec3::new(-1.6, 0.09, 3.8), 0x7c7468),
        ([1.0, 0.9, 0.08], DVec3::new(1.8, 2.0, 4.06), 0x4a3524),
        // The warehouse wall at the far end (to the right of the picture) and the near
        // corner (left).
        ([0.6, 5.0, 12.0], DVec3::new(-5.6, 2.5, 0.0), 0x7d6f5e),
        ([0.6, 3.6, 5.0], DVec3::new(5.8, 1.8, 2.2), 0x857563),
        // Crates and a barrel by the door.
        ([0.6, 0.6, 0.6], DVec3::new(-3.0, 0.3, 3.7), 0x7a5c3a),
        ([0.5, 0.5, 0.5], DVec3::new(-3.0, 0.85, 3.7), 0x6e5232),
        ([0.6, 0.6, 0.6], DVec3::new(-3.7, 0.3, 3.5), 0x735536),
        ([0.55, 0.85, 0.55], DVec3::new(2.9, 0.42, 3.8), 0x5c4128),
        ([0.55, 0.85, 0.55], DVec3::new(3.6, 0.42, 3.7), 0x634630),
        // A cart's shaft against the wall, and a dropped halberd beside the guard.
        ([0.08, 0.08, 2.0], DVec3::new(4.6, 0.6, 3.2), 0x4a3424),
        ([2.0, 0.04, 0.04], DVec3::new(0.9, 0.05, 0.35), 0x5a4128),
        ([0.06, 0.18, 0.22], DVec3::new(1.95, 0.07, 0.35), 0x9a9a9e),
    ];
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // The guard on his back across the alley, head to the right of the picture; the thief
    // comes out of the inn's door behind him and kneels at his near shoulder.
    let (thief_i, guard_i) = (6usize, 3usize);
    let body_yaw = -FRAC_PI_2;
    let r = Quat::from_rotation_y(body_yaw);
    let body_at = DVec3::new(0.4, 0.0, 1.2);
    let in_body = |v: Vec3| (r * v).as_dvec3();
    let spot = body_at + in_body(STRIPPER_AT) * k(thief_i);
    let thief_yaw = body_yaw + STRIPPER_TURN.to_radians();
    let door = DVec3::new(-1.6, 0.0, 3.4);
    let guard = spawn(&mut s, guard_i, body_at, body_yaw);
    let thief = spawn(&mut s, thief_i, door, std::f32::consts::PI);
    s.app
        .world
        .get_mut::<AnimationParams>(guard)
        .unwrap()
        .set(CLOAKED, 1.0);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    const WALK_IN: f64 = 2.8;
    const STRIP_AT: f64 = 3.4;
    let strip_end = STRIP_AT + STRIP_SECS as f64;
    let taken = STRIP_AT + CLOAK_TAKEN_AT as f64;
    // Then off along the alley to the left, the cloak in hand.
    let away_at = strip_end + 0.5;
    const AWAY: f64 = 3.0;
    let away_dir = DVec3::new(-1.0, 0.0, 0.25).normalize();
    let last = away_at + AWAY + 0.4;
    let stills: Vec<(&str, f64)> = vec![
        ("alley", 1.8),
        ("kneel", STRIP_AT + 1.1),
        ("shoulder", STRIP_AT + 2.0),
        ("sleeve", STRIP_AT + 2.9),
        ("rolled", STRIP_AT + 4.9),
        ("across", STRIP_AT + 6.8),
        ("taken", taken + 0.3),
        ("held", strip_end + 0.3),
        ("alley_after", last - 0.4),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let film_from = 0.6;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 1 {
            trigger(&mut s, guard, ON_STRETCHER);
        }
        // Out of the door and round to the guard's shoulder, turning to face him.
        let u = ease((t - 0.4) / WALK_IN);
        let mid = DVec3::new(spot.x - 0.8, 0.0, spot.z + 0.9);
        let mut pos = door
            .lerp(mid, (u / 0.6).min(1.0))
            .lerp(spot, ((u - 0.6) / 0.4).max(0.0));
        let mut yaw = std::f32::consts::PI + (thief_yaw - std::f32::consts::PI) * u as f32;
        let w = ease((t - away_at) / 0.6) * (t - away_at - 0.3).max(0.0);
        if t > away_at {
            pos = spot + away_dir * (w * 1.0).min(AWAY * 1.0);
            let turn = ease((t - away_at) / 0.6) as f32;
            let away_yaw = (-away_dir.x as f32).atan2(-away_dir.z as f32);
            yaw = thief_yaw + (away_yaw - thief_yaw) * turn;
        }
        {
            let mut tr = s.app.world.get_mut::<Transform>(thief).unwrap();
            tr.translation = pos;
            tr.rotation = Quat::from_rotation_y(yaw);
        }
        if now(STRIP_AT) && !before {
            trigger(&mut s, thief, STRIP_CLOAK);
            trigger(&mut s, guard, CLOAK_STRIPPED);
        }
        if now(taken) && before {
            // In a blink.
            set(&mut s, guard, CLOAKED, 0.0);
            set(&mut s, thief, HOLDING_CLOAK, 1.0);
        }
        s.app.update();
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "cloak_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    body_at + DVec3::new(-1.6, 1.7, -3.6),
                    body_at + DVec3::new(-0.2, 0.5, 0.6),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "alley" | "alley_after" => (
                    body_at + DVec3::new(-1.0, 2.3, -5.4),
                    body_at + DVec3::new(-0.4, 0.6, 1.2),
                ),
                // The roll: from the guard's feet, along him, his back to the thief.
                "rolled" => (
                    body_at + DVec3::new(2.6, 1.1, -1.2),
                    body_at + DVec3::new(-0.2, 0.3, 0.2),
                ),
                // Close, across the guard from the thief.
                _ => (
                    body_at + DVec3::new(-0.9, 1.2, -2.5),
                    body_at + DVec3::new(-0.2, 0.4, 0.3),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// The yard of a field hospital of a grey morning: two hurt men lie on their backs on
/// blankets; one helper binds the first one's thigh, another raises the second one's head and
/// gives him water. `AID_OFF=1` plays what there was before: the helpers stand over them and
/// the bandage appears in a blink.
fn first_aid(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        AID_TURN, BIND_LEG, BIND_LEG_SECS, BINDER_AT, BOUND_AT, DRANK_AT, DRINK_GIVEN, DRINK_SECS,
        GIVE_DRINK, LEG_BOUND, ON_STRETCHER, WATERER_AT,
    };
    use engine_anim::first_aid::BANDAGED_LEG;
    use engine_world::animation::AnimationTrigger;
    use std::f32::consts::FRAC_PI_2;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("AID_OFF").is_ok();
    let film = std::env::var("AID_FILM").is_ok();
    let only = std::env::var("AID_ONLY").ok();
    let mut s = stage(width, height);
    // A soft high light, a little warm, from the left and behind the camera.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 5_500.0;
            l.color = [1.0, 0.95, 0.88];
            *t = Transform::default().looking_at(DVec3::new(0.45, -0.75, 0.5), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(5000 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let k = |i: usize| people[i].1 as f64 / 1.8;
    // The yard: trodden grass and a gravel path, the hospital tent behind with its flap
    // tied open, a stone wall to the left, a cart and straw bales to the right.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[
            ([40.0, 0.04, 40.0], DVec3::new(0.0, 0.02, 0.0), 0x5e6a46),
            ([2.2, 0.045, 30.0], DVec3::new(-3.6, 0.025, 0.0), 0x8a8274),
        ],
    );
    let parts = vec![
        // The tent: canvas walls, the roof's slope stepped, the open flap.
        ([8.0, 2.2, 0.08], DVec3::new(0.4, 1.1, 5.2), 0xcfc4a8),
        ([0.08, 2.2, 3.4], DVec3::new(-3.6, 1.1, 6.9), 0xc8bda0),
        ([0.08, 2.2, 3.4], DVec3::new(4.4, 1.1, 6.9), 0xc8bda0),
        ([8.4, 0.3, 1.2], DVec3::new(0.4, 2.35, 5.6), 0xc2b696),
        ([8.4, 0.3, 1.2], DVec3::new(0.4, 2.65, 6.4), 0xbdb190),
        ([8.4, 0.3, 1.2], DVec3::new(0.4, 2.95, 7.2), 0xb8ac8c),
        ([1.4, 2.0, 0.1], DVec3::new(0.2, 1.0, 5.12), 0x3a342a),
        ([0.5, 2.0, 0.06], DVec3::new(-0.8, 1.0, 5.0), 0xbfb394),
        // A red cross on a pole by the door.
        ([0.05, 2.8, 0.05], DVec3::new(1.4, 1.4, 4.6), 0x4a3828),
        ([0.6, 0.6, 0.03], DVec3::new(1.4, 2.6, 4.56), 0xe8e4dc),
        ([0.42, 0.12, 0.035], DVec3::new(1.4, 2.6, 4.54), 0xa82a22),
        ([0.12, 0.42, 0.035], DVec3::new(1.4, 2.6, 4.54), 0xa82a22),
        // The stone wall down the left.
        ([0.7, 1.4, 14.0], DVec3::new(-5.4, 0.7, 1.0), 0x8c867a),
        // A cart and bales on the right, a bucket and a stack of folded blankets.
        ([1.4, 0.12, 2.4], DVec3::new(5.2, 0.8, 2.4), 0x6a4c30),
        ([0.08, 0.5, 2.4], DVec3::new(4.5, 1.1, 2.4), 0x5c4128),
        ([0.9, 0.9, 0.1], DVec3::new(4.5, 0.45, 1.4), 0x4a3424),
        ([1.0, 0.5, 0.6], DVec3::new(3.6, 0.25, 3.8), 0xc8b070),
        ([1.0, 0.5, 0.6], DVec3::new(3.6, 0.75, 3.8), 0xc2aa68),
        ([0.3, 0.32, 0.3], DVec3::new(-0.2, 0.16, 3.0), 0x6a5a48),
        ([0.6, 0.3, 0.5], DVec3::new(-1.8, 0.15, 4.2), 0x6e6658),
        // The blankets they lie on.
        ([2.0, 0.025, 0.95], DVec3::new(-1.3, 0.013, 1.0), 0x5a5048),
        ([2.0, 0.025, 0.95], DVec3::new(1.7, 0.013, 1.0), 0x4e5a62),
    ];
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // Both on their backs across the yard, heads to the right of the picture; the helpers come
    // out of the tent behind and kneel on their far sides.
    let (hurt, helpers) = ([3usize, 5usize], [1usize, 7usize]);
    let body_yaw = -FRAC_PI_2;
    let r = Quat::from_rotation_y(body_yaw);
    let bodies_at = [DVec3::new(-1.3, 0.0, 1.0), DVec3::new(1.7, 0.0, 1.0)];
    let in_body = |v: Vec3| (r * v).as_dvec3();
    let spots = [
        bodies_at[0] + in_body(BINDER_AT) * k(helpers[0]),
        bodies_at[1] + in_body(WATERER_AT) * k(helpers[1]),
    ];
    let helper_yaw = body_yaw + AID_TURN.to_radians();
    let doors = [DVec3::new(-0.2, 0.0, 4.6), DVec3::new(0.6, 0.0, 4.6)];
    let lying = [
        spawn(&mut s, hurt[0], bodies_at[0], body_yaw),
        spawn(&mut s, hurt[1], bodies_at[1], body_yaw),
    ];
    let walkers = [
        spawn(&mut s, helpers[0], doors[0], helper_yaw),
        spawn(&mut s, helpers[1], doors[1], helper_yaw),
    ];
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    const WALK: f64 = 2.6;
    let starts = [0.4, 2.2];
    let aid_at = [starts[0] + WALK + 0.3, starts[1] + WALK + 0.3];
    let bound = aid_at[0] + BOUND_AT as f64;
    let last = (aid_at[0] + BIND_LEG_SECS as f64).max(aid_at[1] + DRINK_SECS as f64) + 0.8;
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 2.6),
        ("press", aid_at[0] + 1.9),
        ("wind", aid_at[0] + 3.7),
        ("tied", bound + 0.1),
        ("raised", aid_at[1] + 2.5),
        ("drink", aid_at[1] + DRANK_AT as f64),
        ("bandage", last - 0.4),
        ("yard_after", last - 0.2),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let film_from = 0.6;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 1 {
            for &e in &lying {
                trigger(&mut s, e, ON_STRETCHER);
            }
        }
        // Out of the tent and round each body's far side to the spot.
        for i in 0..2 {
            let u = ease((t - starts[i]) / WALK);
            let mid = DVec3::new((doors[i].x + spots[i].x) * 0.5, 0.0, spots[i].z + 0.6);
            let pos = doors[i]
                .lerp(mid, (u / 0.6).min(1.0))
                .lerp(spots[i], ((u - 0.6) / 0.4).max(0.0));
            s.app
                .world
                .get_mut::<Transform>(walkers[i])
                .unwrap()
                .translation = pos;
        }
        if !before {
            if now(aid_at[0]) {
                trigger(&mut s, walkers[0], BIND_LEG);
                trigger(&mut s, lying[0], LEG_BOUND);
            }
            if now(aid_at[1]) {
                trigger(&mut s, walkers[1], GIVE_DRINK);
                trigger(&mut s, lying[1], DRINK_GIVEN);
            }
        } else if now(bound) {
            // In a blink.
            s.app
                .world
                .get_mut::<AnimationParams>(lying[0])
                .unwrap()
                .set(BANDAGED_LEG, 1.0);
        }
        s.app.update();
        let mid = (bodies_at[0] + bodies_at[1]) * 0.5;
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "aid_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    mid + DVec3::new(0.3, 2.0, -4.4),
                    mid + DVec3::new(0.0, 0.4, 0.8),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "yard" | "yard_after" => (
                    mid + DVec3::new(0.6, 2.4, -5.6),
                    mid + DVec3::new(0.0, 0.6, 1.2),
                ),
                // The bound thigh, close.
                "bandage" => (
                    bodies_at[0] + DVec3::new(0.7, 0.8, -1.2),
                    bodies_at[0] + DVec3::new(0.35, 0.15, 0.2),
                ),
                // Close on the thigh, across the first body from its helper.
                "press" | "wind" | "tied" => (
                    bodies_at[0] + DVec3::new(0.9, 1.1, -2.0),
                    bodies_at[0] + DVec3::new(0.3, 0.3, 0.3),
                ),
                // Close on the head, across the second.
                _ => (
                    bodies_at[1] + DVec3::new(-1.6, 1.0, -1.8),
                    bodies_at[1] + DVec3::new(-0.6, 0.35, 0.3),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A forest road of an evening: a footpad pats down a pedlar knocked down beside his
/// handcart and takes the purse from his belt. `PURSE_OFF=1` plays what there was before: the
/// footpad stands over him and the purse jumps from the belt into his hand.
fn frisk(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        FRISK_TURN, FRISKER_AT, ON_STRETCHER, PAT_DOWN, PAT_DOWN_SECS, PATTED_DOWN, PURSE_TAKEN_AT,
    };
    use engine_anim::frisk::{HOLDING_PURSE, PURSE_ON_BELT};
    use engine_world::animation::AnimationTrigger;
    use std::f32::consts::FRAC_PI_2;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("PURSE_OFF").is_ok();
    let film = std::env::var("PURSE_FILM").is_ok();
    let only = std::env::var("PURSE_ONLY").ok();
    let mut s = stage(width, height);
    // A low evening sun through the trees from the right, golden.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 5_000.0;
            l.color = [1.0, 0.8, 0.58];
            *t = Transform::default().looking_at(DVec3::new(-0.8, -0.35, 0.45), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(5100 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let k = |i: usize| people[i].1 as f64 / 1.8;
    // The road: a rutted track through the wood, leaf litter either side.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[
            ([40.0, 0.04, 40.0], DVec3::new(0.0, 0.02, 0.0), 0x434a2a),
            ([40.0, 0.045, 3.2], DVec3::new(0.0, 0.025, 0.6), 0x6e5e46),
            ([40.0, 0.05, 0.25], DVec3::new(0.0, 0.03, 0.0), 0x5e5040),
            ([40.0, 0.05, 0.25], DVec3::new(0.0, 0.03, 1.3), 0x5e5040),
        ],
    );
    let mut parts = vec![
        // The pedlar's handcart tipped on its side, its pack spilled, a wheel off.
        ([1.6, 0.08, 0.9], DVec3::new(-2.4, 0.45, 0.4), 0x6a4c30),
        ([1.6, 0.5, 0.06], DVec3::new(-2.4, 0.25, -0.05), 0x5c4128),
        ([0.9, 0.9, 0.08], DVec3::new(-1.3, 0.05, 1.5), 0x4a3424),
        ([0.06, 0.06, 1.4], DVec3::new(-3.6, 0.35, 0.9), 0x4a3424),
        ([0.5, 0.35, 0.4], DVec3::new(-1.7, 0.18, -0.4), 0x8a7a5a),
        ([0.3, 0.12, 0.3], DVec3::new(-1.2, 0.07, -0.6), 0xa08a5e),
        ([0.2, 0.2, 0.25], DVec3::new(-2.0, 0.1, -0.9), 0x7a6848),
        // A fallen log at the road's edge behind.
        ([3.2, 0.4, 0.4], DVec3::new(1.4, 0.2, 3.0), 0x4e3c2a),
    ];
    // The trees: trunks either side, dark canopy blocks over the far side.
    for (x, z, w) in [
        (-5.0, 3.6, 0.5),
        (-2.6, 4.4, 0.4),
        (-0.4, 3.9, 0.6),
        (2.2, 4.6, 0.45),
        (4.6, 3.8, 0.55),
        (6.4, 4.8, 0.4),
        (-6.4, -3.6, 0.5),
        (5.4, -3.4, 0.45),
        (-3.6, 6.4, 0.5),
        (1.0, 6.8, 0.55),
        (4.0, 7.2, 0.5),
    ] {
        parts.push(([w, 9.0, w], DVec3::new(x, 4.5, z), 0x3e3226));
        parts.push(([w * 6.0, 2.2, w * 6.0], DVec3::new(x, 7.4, z), 0x2e3e22));
    }
    // Brush along the wood's edge.
    for (x, z) in [(-4.0, 3.0), (-1.4, 3.2), (3.2, 3.3), (5.8, 3.1), (0.6, 3.6)] {
        parts.push(([1.2, 0.7, 0.9], DVec3::new(x, 0.35, z), 0x3a4a28));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // The pedlar on his back across the road, head to the right of the picture; the footpad
    // comes out of the trees behind and kneels at his far hip.
    let (thief_i, hurt_i) = (5usize, 1usize);
    let body_yaw = -FRAC_PI_2;
    let r = Quat::from_rotation_y(body_yaw);
    let body_at = DVec3::new(0.2, 0.0, 0.7);
    let in_body = |v: Vec3| (r * v).as_dvec3();
    let spot = body_at + in_body(FRISKER_AT) * k(thief_i);
    let thief_yaw = body_yaw + FRISK_TURN.to_radians();
    let wood = DVec3::new(1.8, 0.0, 3.6);
    let hurt = spawn(&mut s, hurt_i, body_at, body_yaw);
    let thief = spawn(&mut s, thief_i, wood, thief_yaw);
    s.app
        .world
        .get_mut::<AnimationParams>(hurt)
        .unwrap()
        .set(PURSE_ON_BELT, 1.0);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    const WALK_IN: f64 = 2.6;
    const PAT_AT: f64 = 3.3;
    let pat_end = PAT_AT + PAT_DOWN_SECS as f64;
    let taken = PAT_AT + PURSE_TAKEN_AT as f64;
    // Then off back into the wood, the purse in hand.
    let away_at = pat_end + 0.4;
    const AWAY: f64 = 3.0;
    let away_dir = DVec3::new(0.45, 0.0, 1.0).normalize();
    let last = away_at + AWAY + 0.4;
    let stills: Vec<(&str, f64)> = vec![
        ("road", 1.6),
        ("chest", PAT_AT + 1.8),
        ("coat", PAT_AT + 3.1),
        ("hips", PAT_AT + 4.0),
        ("purse", PAT_AT + 5.0),
        ("tug", taken - 0.1),
        ("weigh", PAT_AT + 6.1),
        ("road_after", last - 0.6),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let film_from = 0.6;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 1 {
            trigger(&mut s, hurt, ON_STRETCHER);
        }
        // Out of the trees and round behind the pedlar to his hip.
        let u = ease((t - 0.3) / WALK_IN);
        let mid = DVec3::new(spot.x + 0.6, 0.0, spot.z + 0.7);
        let mut pos = wood
            .lerp(mid, (u / 0.6).min(1.0))
            .lerp(spot, ((u - 0.6) / 0.4).max(0.0));
        let mut yaw = thief_yaw;
        if t > away_at {
            let w = ease((t - away_at) / 0.6) * (t - away_at - 0.3).max(0.0);
            pos = spot + away_dir * (w * 1.3).min(AWAY * 1.3);
            let turn = ease((t - away_at) / 0.6) as f32;
            let away_yaw = (-away_dir.x as f32).atan2(-away_dir.z as f32);
            let mut d = away_yaw - thief_yaw;
            if d > std::f32::consts::PI {
                d -= std::f32::consts::TAU;
            } else if d < -std::f32::consts::PI {
                d += std::f32::consts::TAU;
            }
            yaw = thief_yaw + d * turn;
        }
        {
            let mut tr = s.app.world.get_mut::<Transform>(thief).unwrap();
            tr.translation = pos;
            tr.rotation = Quat::from_rotation_y(yaw);
        }
        if now(PAT_AT) && !before {
            trigger(&mut s, thief, PAT_DOWN);
            trigger(&mut s, hurt, PATTED_DOWN);
        }
        if now(taken) && before {
            // In a blink.
            set(&mut s, hurt, PURSE_ON_BELT, 0.0);
            set(&mut s, thief, HOLDING_PURSE, 1.0);
        }
        s.app.update();
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "purse_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    body_at + DVec3::new(0.8, 1.6, -3.4),
                    body_at + DVec3::new(0.0, 0.5, 0.6),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "road" | "road_after" => (
                    body_at + DVec3::new(0.6, 2.2, -5.0),
                    body_at + DVec3::new(0.0, 0.6, 1.2),
                ),
                // The purse: low, across the pedlar's belly from the footpad.
                "purse" | "tug" => (
                    body_at + DVec3::new(0.2, 0.9, -1.5),
                    body_at + DVec3::new(0.0, 0.25, 0.3),
                ),
                // Close, across the pedlar from the footpad.
                _ => (
                    body_at + DVec3::new(0.6, 1.2, -2.2),
                    body_at + DVec3::new(-0.1, 0.4, 0.3),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A stable yard of a morning: a horse thief knocked down on his face; the stable hand kneels
/// on him, draws his wrists behind his back and ties them. `TIE_OFF=1` plays what there was
/// before: she stands over him and the rope appears on his wrists in a blink.
fn tie(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BOUND_TIGHT_AT, KNOCKED_OUT_FROM_BEHIND, TIE_SECS, TIE_TURN, TIE_WRISTS, TIER_AT,
        WRISTS_TIED,
    };
    use engine_anim::tie::WRISTS_BOUND;
    use engine_world::animation::AnimationTrigger;
    use std::f32::consts::FRAC_PI_2;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("TIE_OFF").is_ok();
    let film = std::env::var("TIE_FILM").is_ok();
    let only = std::env::var("TIE_ONLY").ok();
    let mut s = stage(width, height);
    // A clear morning sun from the left, behind the camera.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 7_000.0;
            l.color = [1.0, 0.93, 0.82];
            *t = Transform::default().looking_at(DVec3::new(0.55, -0.6, 0.6), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(5200 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let k = |i: usize| people[i].1 as f64 / 1.8;
    // The yard: packed earth and straw, the stable behind with its doors open, a trough, hay
    // bales and a rail fence.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[
            ([40.0, 0.04, 40.0], DVec3::new(0.0, 0.02, 0.0), 0x7a6a50),
            ([3.0, 0.045, 2.2], DVec3::new(-1.6, 0.025, 2.6), 0xb09a5c),
        ],
    );
    let parts = vec![
        // The stable: plank wall, two open doors (dark inside), the roof's eave.
        ([12.0, 3.4, 0.3], DVec3::new(0.0, 1.7, 4.6), 0x6e5034),
        ([1.6, 2.4, 0.1], DVec3::new(-1.2, 1.2, 4.42), 0x231a12),
        ([1.6, 2.4, 0.1], DVec3::new(2.4, 1.2, 4.42), 0x231a12),
        ([0.1, 2.4, 1.4], DVec3::new(-2.05, 1.2, 3.8), 0x5c4128),
        ([12.6, 0.25, 1.4], DVec3::new(0.0, 3.5, 4.0), 0x5a3a2a),
        // A water trough and hay bales.
        ([1.8, 0.6, 0.6], DVec3::new(4.0, 0.3, 3.4), 0x5c4a38),
        ([1.7, 0.08, 0.5], DVec3::new(4.0, 0.58, 3.4), 0x3c5a6a),
        ([1.0, 0.5, 0.6], DVec3::new(-3.6, 0.25, 3.6), 0xc8b070),
        ([1.0, 0.5, 0.6], DVec3::new(-3.6, 0.75, 3.6), 0xc2aa68),
        ([1.0, 0.5, 0.6], DVec3::new(-4.7, 0.25, 3.5), 0xbfa762),
        // The rail fence down the right of the picture, and a dropped saddle.
        ([0.12, 1.2, 0.12], DVec3::new(-5.0, 0.6, -1.0), 0x5c4128),
        ([0.12, 1.2, 0.12], DVec3::new(-5.0, 0.6, 1.4), 0x5c4128),
        ([0.08, 0.1, 2.6], DVec3::new(-5.0, 1.0, 0.2), 0x6a4c30),
        ([0.08, 0.1, 2.6], DVec3::new(-5.0, 0.55, 0.2), 0x6a4c30),
        ([0.6, 0.25, 0.4], DVec3::new(-1.8, 0.13, -0.6), 0x5a3220),
    ];
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // The thief on his face across the yard, head to the left of the picture; the stable hand
    // comes out of the stable door behind and kneels at his far hip.
    let (captor_i, thief_i) = (7usize, 6usize);
    let body_yaw = -FRAC_PI_2;
    let r = Quat::from_rotation_y(body_yaw);
    let body_at = DVec3::new(-0.8, 0.0, 0.8);
    let in_body = |v: Vec3| (r * v).as_dvec3();
    let hips = body_at + in_body(Vec3::new(0.0, 0.0, -0.8)) * k(thief_i);
    let spot = body_at + in_body(TIER_AT) * k(captor_i);
    let captor_yaw = body_yaw + TIE_TURN.to_radians();
    let door = DVec3::new(-1.2, 0.0, 4.0);
    let thief = spawn(&mut s, thief_i, body_at, body_yaw);
    let captor = spawn(&mut s, captor_i, door, captor_yaw);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    const WALK_IN: f64 = 2.4;
    const TIE_AT: f64 = 4.1;
    let tie_end = TIE_AT + TIE_SECS as f64;
    let bound = TIE_AT + BOUND_TIGHT_AT as f64;
    let last = tie_end + 1.2;
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 2.3),
        ("wrists", TIE_AT + 1.7),
        ("drawn", TIE_AT + 2.6),
        ("wind", TIE_AT + 3.7),
        ("knot", bound),
        ("rope", last - 0.5),
        ("yard_after", last - 0.2),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let film_from = 1.8;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 1 {
            // Knocked down on his face (out of the picture's first moments).
            trigger(&mut s, thief, KNOCKED_OUT_FROM_BEHIND);
        }
        // Out of the door and round behind him to his hip.
        let u = ease((t - 1.4) / WALK_IN);
        let mid = DVec3::new(spot.x - 0.5, 0.0, spot.z + 0.8);
        let pos = door
            .lerp(mid, (u / 0.6).min(1.0))
            .lerp(spot, ((u - 0.6) / 0.4).max(0.0));
        s.app
            .world
            .get_mut::<Transform>(captor)
            .unwrap()
            .translation = pos;
        if now(TIE_AT) && !before {
            trigger(&mut s, captor, TIE_WRISTS);
            trigger(&mut s, thief, WRISTS_TIED);
        }
        if now(bound) && before {
            // In a blink.
            s.app
                .world
                .get_mut::<AnimationParams>(thief)
                .unwrap()
                .set(WRISTS_BOUND, 1.0);
        }
        s.app.update();
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "tie_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    hips + DVec3::new(-0.6, 1.6, -3.2),
                    hips + DVec3::new(0.0, 0.5, 0.5),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "yard" | "yard_after" => (
                    hips + DVec3::new(-0.4, 2.3, -5.2),
                    hips + DVec3::new(0.0, 0.7, 1.4),
                ),
                // The wrists, close and low, from the thief's feet.
                "rope" | "knot" => (
                    hips + DVec3::new(-1.2, 0.8, -1.0),
                    hips + DVec3::new(0.1, 0.25, 0.1),
                ),
                // Close, across the thief from her.
                _ => (
                    hips + DVec3::new(-0.6, 1.2, -2.2),
                    hips + DVec3::new(0.0, 0.4, 0.3),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// The stable yard again: the horse thief lies tied on his face; the stable hand takes him by
/// the collar and the rope at his wrists, hauls him onto his knees and up, turns him by the
/// rope and marches him off with a fist round his arm. `ESCORT_OFF=1` plays what there was
/// before: he is swapped for one standing untied, who walks off beside her.
fn escort(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        ESCORT_SPEED, ESCORTING, HAUL_SECS, HAUL_TURN, HAUL_UP, HAULED_TO, HAULED_TURN, HAULED_UP,
        HAULER_AT, TIED_FACE_DOWN,
    };
    use engine_anim::tie::WRISTS_BOUND;
    use engine_world::animation::AnimationTrigger;
    use std::f32::consts::FRAC_PI_2;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("ESCORT_OFF").is_ok();
    let film = std::env::var("ESCORT_FILM").is_ok();
    let only = std::env::var("ESCORT_ONLY").ok();
    let mut s = stage(width, height);
    // A clear morning sun from the left, behind the camera.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 7_000.0;
            l.color = [1.0, 0.93, 0.82];
            *t = Transform::default().looking_at(DVec3::new(0.55, -0.6, 0.6), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(5200 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let k = |i: usize| people[i].1 as f64 / 1.8;
    // The yard of the tying: packed earth and straw, the stable behind with its doors open, a
    // trough, hay bales, a rail fence; the lane out of the yard toward the camera.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[
            ([40.0, 0.04, 40.0], DVec3::new(0.0, 0.02, 0.0), 0x7a6a50),
            ([3.0, 0.045, 2.2], DVec3::new(-1.6, 0.025, 2.6), 0xb09a5c),
            ([2.6, 0.045, 14.0], DVec3::new(0.6, 0.025, -6.0), 0x6c5e48),
        ],
    );
    let parts = vec![
        ([12.0, 3.4, 0.3], DVec3::new(0.0, 1.7, 4.6), 0x6e5034),
        ([1.6, 2.4, 0.1], DVec3::new(-1.2, 1.2, 4.42), 0x231a12),
        ([1.6, 2.4, 0.1], DVec3::new(2.4, 1.2, 4.42), 0x231a12),
        ([0.1, 2.4, 1.4], DVec3::new(-2.05, 1.2, 3.8), 0x5c4128),
        ([12.6, 0.25, 1.4], DVec3::new(0.0, 3.5, 4.0), 0x5a3a2a),
        ([1.8, 0.6, 0.6], DVec3::new(4.0, 0.3, 3.4), 0x5c4a38),
        ([1.7, 0.08, 0.5], DVec3::new(4.0, 0.58, 3.4), 0x3c5a6a),
        ([1.0, 0.5, 0.6], DVec3::new(-3.6, 0.25, 3.6), 0xc8b070),
        ([1.0, 0.5, 0.6], DVec3::new(-3.6, 0.75, 3.6), 0xc2aa68),
        ([1.0, 0.5, 0.6], DVec3::new(-4.7, 0.25, 3.5), 0xbfa762),
        // The rail fence down both sides of the lane out.
        ([0.12, 1.2, 0.12], DVec3::new(-5.0, 0.6, -1.0), 0x5c4128),
        ([0.12, 1.2, 0.12], DVec3::new(-5.0, 0.6, 1.4), 0x5c4128),
        ([0.08, 0.1, 2.6], DVec3::new(-5.0, 1.0, 0.2), 0x6a4c30),
        ([0.08, 0.1, 2.6], DVec3::new(-5.0, 0.55, 0.2), 0x6a4c30),
        ([0.12, 1.2, 0.12], DVec3::new(-2.6, 0.6, -2.0), 0x5c4128),
        ([0.12, 1.2, 0.12], DVec3::new(-2.6, 0.6, -6.0), 0x5c4128),
        ([0.12, 1.2, 0.12], DVec3::new(-2.6, 0.6, -10.0), 0x5c4128),
        ([0.08, 0.1, 8.0], DVec3::new(-2.6, 1.0, -6.0), 0x6a4c30),
        ([0.08, 0.1, 8.0], DVec3::new(-2.6, 0.55, -6.0), 0x6a4c30),
        ([0.12, 1.2, 0.12], DVec3::new(3.4, 0.6, -2.0), 0x5c4128),
        ([0.12, 1.2, 0.12], DVec3::new(3.4, 0.6, -6.0), 0x5c4128),
        ([0.12, 1.2, 0.12], DVec3::new(3.4, 0.6, -10.0), 0x5c4128),
        ([0.08, 0.1, 8.0], DVec3::new(3.4, 1.0, -6.0), 0x6a4c30),
        ([0.08, 0.1, 8.0], DVec3::new(3.4, 0.55, -6.0), 0x6a4c30),
        // The dropped saddle.
        ([0.6, 0.25, 0.4], DVec3::new(-1.8, 0.13, -0.6), 0x5a3220),
    ];
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // The thief on his face across the yard, his head to the left of the picture; the stable
    // hand comes out of the stable door behind him to his far shoulder.
    let (captor_i, thief_i) = (7usize, 6usize);
    let body_yaw = -FRAC_PI_2;
    let r = Quat::from_rotation_y(body_yaw);
    let body_at = DVec3::new(-0.6, 0.0, 0.9);
    let in_body = |v: Vec3| (r * v).as_dvec3();
    let spot = body_at + in_body(HAULER_AT) * k(captor_i);
    let stood = body_at + in_body(HAULED_TO) * k(thief_i);
    let captor_yaw = body_yaw + HAUL_TURN.to_radians();
    let stood_yaw = body_yaw + HAULED_TURN.to_radians();
    let door = DVec3::new(-1.2, 0.0, 4.0);
    let thief = spawn(&mut s, thief_i, body_at, body_yaw);
    let captor = spawn(&mut s, captor_i, door, captor_yaw);
    // Before: the one standing free he is swapped for, waiting out of sight.
    let far = DVec3::new(60.0, 0.0, 60.0);
    let free = before.then(|| spawn(&mut s, thief_i, far, stood_yaw));
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    const WALK_IN: f64 = 2.4;
    const HAUL_AT: f64 = 3.3;
    const MARCH: f64 = 5.2;
    let off = HAUL_AT + HAUL_SECS as f64 + 0.1;
    let last = off + MARCH + 0.6;
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 2.0),
        ("collar", HAUL_AT + 1.0),
        ("knees", HAUL_AT + 1.7),
        ("kneel", HAUL_AT + 2.4),
        ("step", HAUL_AT + 3.0),
        ("turn", HAUL_AT + 3.6),
        ("up", HAUL_AT + 4.4),
        ("march", off + 1.6),
        ("march_side", off + 2.6),
        ("march_back", off + 3.6),
        ("lane_after", last - 0.2),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let film_from = 1.0;
    let mut walked = 0.0f64;
    let mut prev = spot;
    let mut focus: Option<DVec3> = None;
    let walker = free.unwrap_or(thief);
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 1 {
            // Lying tied where she left him.
            trigger(&mut s, thief, TIED_FACE_DOWN);
            set(&mut s, thief, WRISTS_BOUND, 1.0);
        }
        // Out of the door to his far shoulder, then off down the lane with him.
        let u = ease((t - 0.6) / WALK_IN);
        let pace = ease((t - off) / 0.6) * (1.0 - ease((t - off - MARCH + 0.8) / 0.8));
        walked += ESCORT_SPEED as f64 * k(captor_i) * pace * STEP;
        let pos = door.lerp(spot, u) - DVec3::Z * walked;
        s.app
            .world
            .get_mut::<Transform>(captor)
            .unwrap()
            .translation = pos;
        if now(HAUL_AT) {
            if before {
                // Swapped in a blink for one standing free.
                s.app.world.get_mut::<Transform>(thief).unwrap().translation = far;
                let mut tr = s.app.world.get_mut::<Transform>(walker).unwrap();
                tr.translation = stood;
                tr.rotation = Quat::from_rotation_y(stood_yaw);
            } else {
                set(&mut s, captor, ESCORTING, 1.0);
                trigger(&mut s, captor, HAUL_UP);
                trigger(&mut s, thief, HAULED_UP);
                let mut tr = s.app.world.get_mut::<Transform>(thief).unwrap();
                tr.translation = stood;
                tr.rotation = Quat::from_rotation_y(stood_yaw);
            }
        }
        if t >= off && f > 0 {
            let d = pos - prev;
            s.app
                .world
                .get_mut::<Transform>(walker)
                .unwrap()
                .translation += d;
        }
        prev = pos;
        s.app.update();
        // The camera follows the middle of the two, smoothly.
        let mid = if t < HAUL_AT {
            (pos + body_at + in_body(Vec3::new(0.0, 0.0, -0.9))) * 0.5
        } else {
            (pos + s.at(walker)) * 0.5
        };
        let c = match focus {
            Some(c) => c + (mid - c) * (STEP / 0.8).min(1.0),
            None => mid,
        };
        focus = Some(c);
        let c = DVec3::new(c.x, 0.0, c.z);
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "escort_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    c + DVec3::new(-1.7, 1.5, -3.4),
                    c + DVec3::new(0.0, 0.75, 0.2),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "yard" | "lane_after" => (
                    c + DVec3::new(-0.8, 2.3, -5.4),
                    c + DVec3::new(0.0, 0.7, 1.0),
                ),
                // From behind, the rope and her hold.
                "march_back" => (c + DVec3::new(0.6, 1.7, 3.0), c + DVec3::new(0.0, 1.0, 0.0)),
                "march_side" => (
                    c + DVec3::new(-2.8, 1.3, -0.6),
                    c + DVec3::new(0.0, 0.95, 0.0),
                ),
                "march" => (
                    c + DVec3::new(-0.9, 1.5, -3.2),
                    c + DVec3::new(0.0, 1.0, 0.0),
                ),
                // Close, from in front of the two and to the side of his head.
                _ => (
                    c + DVec3::new(-1.6, 1.3, -2.4),
                    c + DVec3::new(0.0, 0.6, 0.3),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// The stable yard at dusk: the horse thief stands tied by the stable wall; his accomplice
/// slips up behind him, takes the rope and saws through it with a dagger; his arms spring
/// free, he rubs his wrist, and the two make off. `FREE_OFF=1` plays what there was before:
/// the rope vanishes in a blink.
fn cut_free(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{CUT_FREE, CUT_ROPE, CUT_THROUGH_AT, CUTTER_AT, FREE_SECS};
    use engine_anim::tie::WRISTS_BOUND;
    use engine_world::animation::AnimationTrigger;
    use std::f32::consts::FRAC_PI_2;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("FREE_OFF").is_ok();
    let film = std::env::var("FREE_FILM").is_ok();
    let only = std::env::var("FREE_ONLY").ok();
    let mut s = stage(width, height);
    // Dusk: a low warm sun from the left, a lamp by the stable door.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 5_000.0;
            l.color = [1.0, 0.7, 0.46];
            *t = Transform::default().looking_at(DVec3::new(0.8, -0.3, 0.5), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(5400 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let k = |i: usize| people[i].1 as f64 / 1.8;
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[
            ([40.0, 0.04, 40.0], DVec3::new(0.0, 0.02, 0.0), 0x7a6a50),
            ([3.0, 0.045, 2.2], DVec3::new(-1.6, 0.025, 2.6), 0xb09a5c),
        ],
    );
    let parts = vec![
        ([12.0, 3.4, 0.3], DVec3::new(0.0, 1.7, 4.6), 0x6e5034),
        ([1.6, 2.4, 0.1], DVec3::new(-1.2, 1.2, 4.42), 0x231a12),
        ([1.6, 2.4, 0.1], DVec3::new(2.4, 1.2, 4.42), 0x231a12),
        ([0.1, 2.4, 1.4], DVec3::new(-2.05, 1.2, 3.8), 0x5c4128),
        ([12.6, 0.25, 1.4], DVec3::new(0.0, 3.5, 4.0), 0x5a3a2a),
        ([1.8, 0.6, 0.6], DVec3::new(4.0, 0.3, 3.4), 0x5c4a38),
        ([1.7, 0.08, 0.5], DVec3::new(4.0, 0.58, 3.4), 0x3c5a6a),
        ([1.0, 0.5, 0.6], DVec3::new(-3.6, 0.25, 3.6), 0xc8b070),
        ([1.0, 0.5, 0.6], DVec3::new(-3.6, 0.75, 3.6), 0xc2aa68),
        ([1.0, 0.5, 0.6], DVec3::new(-4.7, 0.25, 3.5), 0xbfa762),
        // A hitching post he stands by.
        ([0.16, 1.4, 0.16], DVec3::new(1.2, 0.7, 1.7), 0x5c4128),
        ([0.12, 1.2, 0.12], DVec3::new(-5.0, 0.6, -1.0), 0x5c4128),
        ([0.12, 1.2, 0.12], DVec3::new(-5.0, 0.6, 1.4), 0x5c4128),
        ([0.08, 0.1, 2.6], DVec3::new(-5.0, 1.0, 0.2), 0x6a4c30),
        ([0.08, 0.1, 2.6], DVec3::new(-5.0, 0.55, 0.2), 0x6a4c30),
    ];
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    let lamp_at = DVec3::new(-0.2, 2.4, 4.3);
    {
        let t = Transform::from_translation(lamp_at);
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(
                Shape::Sphere {
                    radius: 0.08,
                    segments: 10,
                },
                StandardMaterial::hex(0xffb050).with_emissive([1.0, 0.6, 0.25], 9.0),
            ),
        ));
        let lt = Transform::from_translation(lamp_at + DVec3::new(0.0, 0.0, -0.4));
        s.app.world.spawn((
            lt,
            GlobalTransform::from(lt),
            PointLight {
                color: [1.0, 0.62, 0.3],
                intensity_lm: 2800.0,
                range: 10.0,
                radius: 0.08,
            },
        ));
    }
    // The thief stands tied facing the yard (-Z); his friend comes round the stable corner
    // behind him.
    let (thief_i, friend_i) = (6usize, 1usize);
    let at = DVec3::new(0.3, 0.0, 1.6);
    let thief = spawn(&mut s, thief_i, at, 0.0);
    let spot = at + CUTTER_AT.as_dvec3() * k(friend_i);
    let corner = DVec3::new(-3.2, 0.0, 3.6);
    let friend = spawn(&mut s, friend_i, corner, 0.0);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    const WALK_IN: f64 = 2.6;
    const CUT_AT: f64 = 3.4;
    const OFF_SECS: f64 = 3.4;
    let cut = CUT_AT + CUT_THROUGH_AT as f64;
    let off = CUT_AT + FREE_SECS as f64 + 0.2;
    let last = off + OFF_SECS + 0.3;
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 1.4),
        ("behind", CUT_AT + 1.0),
        ("saw", CUT_AT + 2.5),
        ("cut", cut + 0.3),
        ("rub", CUT_AT + 4.8),
        ("free", CUT_AT + 6.3),
        ("off", off + 1.4),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let film_from = 0.8;
    let mut walked = 0.0f64;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 1 {
            set(&mut s, thief, WRISTS_BOUND, 1.0);
        }
        // Round the corner behind him, then both off to the left of the picture.
        let u = ease((t - 0.4) / WALK_IN);
        let turn = ease((t - off) / 0.5) as f32;
        let pace = ease((t - off - 0.2) / 0.6);
        walked += 1.3 * pace * STEP;
        let away = DVec3::new(-walked, 0.0, 0.0);
        let yaw = Quat::from_rotation_y(FRAC_PI_2 * turn);
        {
            let mid = DVec3::new(spot.x - 0.6, 0.0, spot.z + 0.5);
            let pos = corner
                .lerp(mid, (u / 0.7).min(1.0))
                .lerp(spot, ((u - 0.7) / 0.3).max(0.0));
            let mut tr = s.app.world.get_mut::<Transform>(friend).unwrap();
            tr.translation = pos + away;
            tr.rotation = yaw;
        }
        {
            let mut tr = s.app.world.get_mut::<Transform>(thief).unwrap();
            tr.translation = at + away + DVec3::new(0.0, 0.0, 0.25 * turn as f64);
            tr.rotation = yaw;
        }
        if now(CUT_AT) && !before {
            trigger(&mut s, friend, CUT_ROPE);
            trigger(&mut s, thief, CUT_FREE);
        }
        if now(cut) && before {
            set(&mut s, thief, WRISTS_BOUND, 0.0);
        }
        s.app.update();
        let c = (at + away + DVec3::new(0.0, 0.0, 0.2)) * DVec3::new(1.0, 0.0, 1.0);
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "free_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    c + DVec3::new(-1.6, 1.5, -3.3),
                    c + DVec3::new(0.0, 0.95, 0.3),
                );
            }
            continue;
        }
        for &(name, when) in &stills {
            if !now(when) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "yard" | "off" => (
                    c + DVec3::new(-0.6, 2.0, -5.6),
                    c + DVec3::new(-0.4, 0.9, 0.6),
                ),
                // From his left side, the wrists and the dagger between them.
                "saw" | "cut" => (
                    c + DVec3::new(-2.4, 1.5, 0.8),
                    c + DVec3::new(0.0, 1.1, 0.35),
                ),
                _ => (
                    c + DVec3::new(-1.3, 1.4, -2.3),
                    c + DVec3::new(0.0, 1.0, 0.3),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A town street of a morning: she walks up to her front door, knocks and listens, finds no
/// one in, takes her key from her belt and unlocks it, pushes the door open on its hinges and
/// goes in. `DOORS_OFF=1` plays what there was before: the door swings open by itself as she
/// stands there.
fn doors(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        DOOR_AHEAD, DOOR_HINGE, DOOR_WIDTH, HANDLE_ALONG, HANDLE_HEIGHT, HANDLE_OUT, KEYHOLE,
        KNOCK_DOOR, KNOCK_SECS, KNOCKS, OPEN_DOOR, OPEN_DOOR_SECS, UNLOCK_DOOR, UNLOCK_SECS,
        UNLOCKED_AT, door_swing,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("DOORS_OFF").is_ok();
    let film = std::env::var("DOORS_FILM").is_ok();
    let only = std::env::var("DOORS_ONLY").ok();
    let mut s = stage(width, height);
    // A morning sun, low and warm, from the right and behind the camera.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 6_500.0;
            l.color = [1.0, 0.86, 0.7];
            *t = Transform::default().looking_at(DVec3::new(-0.55, -0.45, -0.7), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let who = 0usize;
    let (path, h) = &people[who];
    let k = *h as f64 / 1.8;
    // Where she stands at the door (facing -Z), and the door's face and hinge.
    let at = DVec3::new(0.0, 0.0, 0.0);
    let face = at.z - DOOR_AHEAD as f64 * k;
    let hinge = at + DOOR_HINGE.as_dvec3() * k;
    let width_d = DOOR_WIDTH as f64 * k;
    let tall = 2.05 * k;
    let wall = 0.32;
    let (left, right) = (hinge.x, hinge.x + width_d);
    let back = face - wall;
    // The street (cobbles), a stone step strip along the house, the room's boards inside.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[
            ([40.0, 0.04, 40.0], DVec3::new(0.0, 0.02, 0.0), 0x76716a),
            (
                [14.0, 0.01, 1.2],
                DVec3::new(0.0, 0.045, face + 0.6),
                0x9a948a,
            ),
            (
                [8.0, 0.01, 5.0],
                DVec3::new(0.0, 0.045, back - 2.5),
                0x6e4e32,
            ),
            (
                [width_d as f32, 0.012, wall as f32],
                DVec3::new(0.0, 0.046, face - wall * 0.5),
                0x8c857a,
            ),
        ],
    );
    let plaster = 0xd9ccb0;
    let timber = 0x4a3222;
    let wz = face - wall * 0.5;
    let mid = (left + right) * 0.5;
    let mut parts = vec![
        // The front wall round the door: left, right, over the door.
        (
            [5.0, 6.0, wall as f32],
            DVec3::new(left - 2.5, 3.0, wz),
            plaster,
        ),
        (
            [5.0, 6.0, wall as f32],
            DVec3::new(right + 2.5, 3.0, wz),
            plaster,
        ),
        (
            [width_d as f32, (6.0 - tall) as f32, wall as f32],
            DVec3::new(mid, tall + (6.0 - tall) * 0.5, wz),
            plaster,
        ),
        // The door frame's posts and lintel (timber, standing proud).
        (
            [0.12, tall as f32 + 0.12, 0.06],
            DVec3::new(left - 0.06, (tall + 0.12) * 0.5, face + 0.03),
            timber,
        ),
        (
            [0.12, tall as f32 + 0.12, 0.06],
            DVec3::new(right + 0.06, (tall + 0.12) * 0.5, face + 0.03),
            timber,
        ),
        (
            [width_d as f32 + 0.36, 0.16, 0.08],
            DVec3::new(mid, tall + 0.14, face + 0.04),
            timber,
        ),
        // Half-timbering: a sill beam, posts and a beam under the upper floor.
        (
            [10.0, 0.18, 0.06],
            DVec3::new(0.0, 0.09, face + 0.03),
            timber,
        ),
        (
            [10.0, 0.2, 0.08],
            DVec3::new(0.0, 2.75, face + 0.04),
            timber,
        ),
        (
            [0.16, 2.75, 0.06],
            DVec3::new(-2.6, 1.37, face + 0.03),
            timber,
        ),
        (
            [0.16, 2.75, 0.06],
            DVec3::new(2.7, 1.37, face + 0.03),
            timber,
        ),
        (
            [0.16, 3.2, 0.06],
            DVec3::new(-4.8, 4.4, face + 0.03),
            timber,
        ),
        ([0.16, 3.2, 0.06], DVec3::new(0.0, 4.4, face + 0.03), timber),
        ([0.16, 3.2, 0.06], DVec3::new(4.8, 4.4, face + 0.03), timber),
        // The windows either side: dark panes in timber frames, a sill each.
        (
            [1.1, 1.0, 0.04],
            DVec3::new(-1.55, 1.55, face + 0.005),
            0x1c2228,
        ),
        (
            [1.1, 1.0, 0.04],
            DVec3::new(1.65, 1.55, face + 0.005),
            0x1c2228,
        ),
        (
            [1.3, 0.08, 0.16],
            DVec3::new(-1.55, 1.0, face + 0.08),
            timber,
        ),
        (
            [1.3, 0.08, 0.16],
            DVec3::new(1.65, 1.0, face + 0.08),
            timber,
        ),
        (
            [0.06, 1.0, 0.05],
            DVec3::new(-1.55, 1.55, face + 0.03),
            timber,
        ),
        (
            [0.06, 1.0, 0.05],
            DVec3::new(1.65, 1.55, face + 0.03),
            timber,
        ),
        (
            [1.1, 0.06, 0.05],
            DVec3::new(-1.55, 1.55, face + 0.03),
            timber,
        ),
        (
            [1.1, 0.06, 0.05],
            DVec3::new(1.65, 1.55, face + 0.03),
            timber,
        ),
        // Upstairs windows.
        (
            [0.9, 0.9, 0.04],
            DVec3::new(-2.4, 4.0, face + 0.005),
            0x1c2228,
        ),
        (
            [0.9, 0.9, 0.04],
            DVec3::new(2.4, 4.0, face + 0.005),
            0x1c2228,
        ),
        // A flower box under the left window, a bench under the right, a barrel by the door.
        (
            [1.1, 0.2, 0.22],
            DVec3::new(-1.55, 0.88, face + 0.12),
            0x6a4a2e,
        ),
        (
            [0.95, 0.12, 0.16],
            DVec3::new(-1.55, 1.02, face + 0.12),
            0x4f7a3a,
        ),
        (
            [1.4, 0.06, 0.4],
            DVec3::new(1.75, 0.45, face + 0.25),
            0x7a5a3a,
        ),
        (
            [0.08, 0.42, 0.34],
            DVec3::new(1.15, 0.21, face + 0.25),
            0x5a4028,
        ),
        (
            [0.08, 0.42, 0.34],
            DVec3::new(2.35, 0.21, face + 0.25),
            0x5a4028,
        ),
        (
            [0.5, 0.75, 0.5],
            DVec3::new(-0.95, 0.375, face + 0.35),
            0x6a4a2e,
        ),
        // The jetty: the upper floor overhangs the street.
        (
            [12.0, 0.3, 1.0],
            DVec3::new(0.0, 2.95, face + 0.3),
            0x5a3a26,
        ),
        ([12.0, 3.4, 0.3], DVec3::new(0.0, 4.6, face + 0.65), plaster),
        // Inside: the room's back and side walls, a table and a dresser.
        ([8.0, 2.9, 0.2], DVec3::new(0.0, 1.45, back - 5.0), 0xb8a88a),
        (
            [0.2, 2.9, 5.0],
            DVec3::new(-3.2, 1.45, back - 2.5),
            0xb0a084,
        ),
        ([0.2, 2.9, 5.0], DVec3::new(3.2, 1.45, back - 2.5), 0xb0a084),
        ([8.0, 0.2, 5.4], DVec3::new(0.0, 2.95, back - 2.6), 0x5a3a26),
        (
            [1.4, 0.06, 0.8],
            DVec3::new(0.9, 0.76, back - 2.6),
            0x7a5232,
        ),
        (
            [0.07, 0.73, 0.07],
            DVec3::new(0.3, 0.365, back - 2.3),
            0x6a4428,
        ),
        (
            [0.07, 0.73, 0.07],
            DVec3::new(1.5, 0.365, back - 2.3),
            0x6a4428,
        ),
        (
            [0.07, 0.73, 0.07],
            DVec3::new(0.3, 0.365, back - 2.9),
            0x6a4428,
        ),
        (
            [0.07, 0.73, 0.07],
            DVec3::new(1.5, 0.365, back - 2.9),
            0x6a4428,
        ),
        (
            [1.2, 1.9, 0.45],
            DVec3::new(-2.2, 0.95, back - 4.6),
            0x5e3e26,
        ),
        // Across the street behind the camera's back, a low wall.
        ([14.0, 0.9, 0.4], DVec3::new(0.0, 0.45, 6.5), 0x8a8276),
    ];
    // Cobble rows on the street.
    for i in 0..10 {
        parts.push((
            [14.0, 0.012, 0.05],
            DVec3::new(0.0, 0.041, face + 1.4 + i as f64 * 0.5),
            0x5f5a54,
        ));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // A lamp lit inside, seen through the open door.
    {
        let lamp = DVec3::new(0.9, 1.0, back - 2.6);
        let t = Transform::from_translation(lamp);
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(
                Shape::Sphere {
                    radius: 0.06,
                    segments: 10,
                },
                StandardMaterial::hex(0xffb050).with_emissive([1.0, 0.6, 0.25], 8.0),
            ),
        ));
        let lt = Transform::from_translation(lamp + DVec3::new(0.0, 0.3, 0.0));
        s.app.world.spawn((
            lt,
            GlobalTransform::from(lt),
            PointLight {
                color: [1.0, 0.65, 0.35],
                intensity_lm: 1800.0,
                range: 8.0,
                radius: 0.06,
            },
        ));
    }
    // The door: planks, two iron straps, the latch handle, a keyhole plate; each part kept by
    // its place on the door from the hinge (along, up, out) and turned with it.
    let iron = || {
        StandardMaterial::hex(0x2c2a28)
            .with_metallic(1.0)
            .with_roughness(0.5)
    };
    let kf = k as f32;
    let thick = 0.05f32;
    let keyhole_along = (KEYHOLE.x - DOOR_HINGE.x) * kf;
    let door_parts: Vec<([f32; 3], Vec3, StandardMaterial)> = vec![
        (
            [width_d as f32 - 0.01, tall as f32 - 0.01, thick],
            Vec3::new(width_d as f32 * 0.5, tall as f32 * 0.5, -thick * 0.5),
            StandardMaterial::hex(0x5c3a20).with_roughness(0.8),
        ),
        (
            [width_d as f32 - 0.08, 0.06, 0.012],
            Vec3::new(width_d as f32 * 0.5, 0.45 * kf, 0.006),
            iron(),
        ),
        (
            [width_d as f32 - 0.08, 0.06, 0.012],
            Vec3::new(width_d as f32 * 0.5, 1.65 * kf, 0.006),
            iron(),
        ),
        // The handle: a bar standing out on two feet.
        (
            [0.024, 0.17 * kf, 0.024],
            Vec3::new(HANDLE_ALONG, HANDLE_HEIGHT, HANDLE_OUT) * kf,
            iron(),
        ),
        (
            [0.02, 0.02, HANDLE_OUT * kf],
            Vec3::new(
                HANDLE_ALONG * kf,
                HANDLE_HEIGHT * kf + 0.075,
                HANDLE_OUT * kf * 0.5,
            ),
            iron(),
        ),
        (
            [0.02, 0.02, HANDLE_OUT * kf],
            Vec3::new(
                HANDLE_ALONG * kf,
                HANDLE_HEIGHT * kf - 0.075,
                HANDLE_OUT * kf * 0.5,
            ),
            iron(),
        ),
        // The latch's thumb press over it.
        (
            [0.02, 0.012, 0.05],
            Vec3::new(HANDLE_ALONG * kf, HANDLE_HEIGHT * kf + 0.1, 0.03),
            iron(),
        ),
        (
            [0.05, 0.1, 0.006],
            Vec3::new(keyhole_along, KEYHOLE.y * kf - 0.02, 0.003),
            iron(),
        ),
    ];
    let door: Vec<(Entity, Vec3)> = door_parts
        .into_iter()
        .map(|(size, off, m)| {
            let t = Transform::from_translation(hinge + off.as_dvec3());
            let e = s
                .app
                .world
                .spawn((
                    t,
                    GlobalTransform::from(t),
                    MeshRenderer::new(Shape::Cuboid { size }, m),
                ))
                .id();
            (e, off)
        })
        .collect();
    let swing_door = |s: &mut Stage, deg: f32| {
        let r = Quat::from_rotation_y(deg.to_radians());
        for &(e, off) in &door {
            let mut t = s.app.world.get_mut::<Transform>(e).unwrap();
            t.translation = hinge + (r * off).as_dvec3();
            t.rotation = r;
        }
    };
    let start = at + DVec3::new(0.6, 0.0, 4.2);
    let her = s.person(
        start,
        BodyRequest::human(5600 + who as u64)
            .with_model(path.clone())
            .with_height(*h),
    );
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    const WALK_UP: f64 = 3.4;
    const KNOCK_AT: f64 = 3.9;
    let unlock_at = KNOCK_AT + KNOCK_SECS as f64 + 0.9;
    let open_at = unlock_at + UNLOCK_SECS as f64 + 0.3;
    let in_at = open_at + OPEN_DOOR_SECS as f64 - 0.5;
    const IN_SECS: f64 = 2.8;
    let last = in_at + IN_SECS + 0.8;
    let inside = at + DVec3::new(0.15, 0.0, -2.9 * k);
    let stills: Vec<(&str, f64)> = vec![
        ("street", 2.0),
        ("knock", KNOCK_AT + KNOCKS[1] as f64),
        ("listen", KNOCK_AT + 2.0),
        ("key", unlock_at + UNLOCKED_AT as f64),
        ("push", open_at + 1.3),
        ("open", open_at + 2.2),
        ("in", in_at + 1.2),
    ];
    let frames = (last / STEP).round() as usize;
    let film_from = 0.8;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        // Up the street to the door, then (the door open) in across the threshold.
        let u = ease(t / WALK_UP);
        let w = ease((t - in_at) / IN_SECS);
        let pos = start.lerp(at, u).lerp(inside, w);
        let dir = if t < WALK_UP { at - start } else { inside - at };
        let facing = dir.x.atan2(-dir.z) as f32;
        let settle = ease((t - WALK_UP + 0.8) / 0.8) as f32;
        let yaw = if t < in_at {
            -facing * (1.0 - settle)
        } else {
            -facing
        };
        {
            let mut tr = s.app.world.get_mut::<Transform>(her).unwrap();
            tr.translation = pos;
            tr.rotation = Quat::from_rotation_y(yaw);
        }
        if !before {
            if now(KNOCK_AT) {
                trigger(&mut s, her, KNOCK_DOOR);
            }
            if now(unlock_at) {
                trigger(&mut s, her, UNLOCK_DOOR);
            }
            if now(open_at) {
                trigger(&mut s, her, OPEN_DOOR);
            }
        }
        let deg = door_swing((t - open_at).max(0.0) as f32);
        swing_door(&mut s, deg);
        s.app.update();
        if film {
            if f % 2 == 0 && t >= film_from {
                let c = DVec3::new(pos.x * 0.5, 0.0, (pos.z * 0.5).max(-0.6));
                s.shoot(
                    &out.join(format!(
                        "doors_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    c + DVec3::new(2.2, 1.6, 3.6),
                    c + DVec3::new(-0.3, 1.1, -0.6),
                );
            }
            continue;
        }
        for &(name, when) in &stills {
            if !now(when) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "street" => (DVec3::new(2.6, 1.7, 6.0), DVec3::new(-0.2, 1.3, 0.0)),
                // From her right, close: the fist on the door, the key in the lock.
                // Close in at the lock from beside the door.
                "key" => (
                    at + DVec3::new(0.95, 1.4, -0.05),
                    at + DVec3::new(0.1, 1.1, -0.36),
                ),
                "knock" | "listen" => (
                    at + DVec3::new(1.5, 1.5, 0.55),
                    at + DVec3::new(0.0, 1.2, -0.3),
                ),
                "push" | "open" => (
                    at + DVec3::new(1.4, 1.6, 2.2),
                    at + DVec3::new(-0.1, 1.1, -0.6),
                ),
                _ => (
                    at + DVec3::new(0.9, 1.6, 3.2),
                    at + DVec3::new(0.0, 1.2, -2.0),
                ),
            };
            // Twice: a prop just taken up shows only from the second view on.
            s.shoot(&out.join(format!("{name}.png")), eye, target);
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A village lane at noon: a carter faints in the road and drops on his back; a woman
/// runs out, kneels and binds his bleeding thigh where he lies, moves up to his head and
/// gives him water, and he gets up. `DOWNED_AID_OFF=1` plays what there was before: first aid
/// only fitted a body laid out flat, so the body slides along the road into that place
/// first, and back again before he gets up.
fn aid_downed(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        AID_TURN, BIND_LEG, BIND_LEG_SECS, BINDER_AT_DOWNED, BOUND_AT, DOWNED_AID_SHIFT, DRANK_AT,
        DRINK_GIVEN, DRINK_GIVEN_DOWNED, DRINK_SECS, GIVE_DRINK, LEG_BOUND, LEG_BOUND_DOWNED,
        WATERER_AT_DOWNED,
    };
    use engine_world::animation::AnimationTrigger;
    use std::f32::consts::FRAC_PI_2;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("DOWNED_AID_OFF").is_ok();
    let film = std::env::var("DOWNED_AID_FILM").is_ok();
    let only = std::env::var("DOWNED_AID_ONLY").ok();
    let mut s = stage(width, height);
    // A high noon sun, white and warm.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 8_000.0;
            l.color = [1.0, 0.96, 0.88];
            *t = Transform::default().looking_at(DVec3::new(0.3, -0.85, 0.35), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(5700 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let k = |i: usize| people[i].1 as f64 / 1.8;
    // The lane: packed earth between grass verges, cottages behind, a well and a cart.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[
            // The ground's top at 0: a body lying flat sinks into nothing.
            ([40.0, 0.04, 40.0], DVec3::new(0.0, -0.025, 0.0), 0x5f6b44),
            ([40.0, 0.01, 4.0], DVec3::new(0.0, -0.004, 0.0), 0x8a7a5c),
        ],
    );
    let mut parts = vec![
        // Cottages behind (-Z): whitewash, dark doors, thatch stepped.
        ([5.0, 2.6, 4.0], DVec3::new(-4.5, 1.3, -6.0), 0xe2dccb),
        ([5.4, 0.5, 4.4], DVec3::new(-4.5, 2.85, -6.0), 0x9c8248),
        ([4.4, 0.5, 3.4], DVec3::new(-4.5, 3.3, -6.0), 0x94793f),
        ([1.0, 1.9, 0.08], DVec3::new(-3.6, 0.95, -3.98), 0x3a2a1c),
        ([4.2, 2.4, 4.0], DVec3::new(2.6, 1.2, -6.4), 0xd8d0bc),
        ([4.6, 0.5, 4.4], DVec3::new(2.6, 2.65, -6.4), 0x9c8248),
        ([3.6, 0.5, 3.4], DVec3::new(2.6, 3.1, -6.4), 0x94793f),
        ([0.9, 1.8, 0.08], DVec3::new(1.4, 0.9, -4.38), 0x3a2a1c),
        ([0.8, 0.7, 0.06], DVec3::new(3.4, 1.4, -4.38), 0x22282c),
        // A low stone wall along the verge with a gap.
        ([5.0, 0.6, 0.4], DVec3::new(-5.0, 0.3, -2.6), 0x8a8478),
        ([6.0, 0.6, 0.4], DVec3::new(4.6, 0.3, -2.6), 0x8a8478),
        // The well across the lane, its roof on two posts.
        ([1.2, 0.8, 1.2], DVec3::new(-2.6, 0.4, 3.6), 0x8e887c),
        ([0.1, 1.6, 0.1], DVec3::new(-3.15, 1.6, 3.6), 0x5c4128),
        ([0.1, 1.6, 0.1], DVec3::new(-2.05, 1.6, 3.6), 0x5c4128),
        ([1.5, 0.1, 1.0], DVec3::new(-2.6, 2.45, 3.6), 0x6a4c30),
        // The carter's cart, stood in the road behind him, a sack fallen off.
        ([1.6, 0.12, 2.6], DVec3::new(5.6, 0.75, 0.4), 0x6a4c30),
        ([1.6, 0.4, 0.08], DVec3::new(5.6, 1.0, 1.7), 0x5c4128),
        ([0.1, 0.9, 0.9], DVec3::new(4.75, 0.45, 0.0), 0x4a3424),
        ([0.1, 0.9, 0.9], DVec3::new(6.45, 0.45, 0.0), 0x4a3424),
        ([0.7, 0.5, 0.5], DVec3::new(5.5, 1.06, 0.6), 0xc8b88a),
        ([0.6, 0.35, 0.45], DVec3::new(4.2, 0.2, 0.9), 0xc2b284),
    ];
    for i in 0..6 {
        parts.push((
            [0.5, 0.45, 0.5],
            DVec3::new(-7.0 + i as f64 * 2.8, 0.22, 2.6 + (i % 2) as f64 * 0.4),
            0x4f6a38,
        ));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // He walks down the lane toward -X and drops where he is: on his back, his head toward
    // +X. She comes out of the right-hand cottage.
    let (man_i, her_i) = (3usize, 7usize);
    let body_yaw = FRAC_PI_2;
    let r = Quat::from_rotation_y(body_yaw);
    let in_body = |v: Vec3| (r * v).as_dvec3();
    let body_at = DVec3::new(0.0, 0.0, 0.0);
    let walk_from = DVec3::new(3.4, 0.0, 0.0);
    let spots = [
        body_at + in_body(BINDER_AT_DOWNED) * k(her_i),
        body_at + in_body(WATERER_AT_DOWNED) * k(her_i),
    ];
    let her_yaw = body_yaw + AID_TURN.to_radians();
    let door = DVec3::new(1.4, 0.0, -4.0);
    let man = spawn(&mut s, man_i, walk_from, body_yaw);
    let her = spawn(&mut s, her_i, door, her_yaw);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    const WALK: f64 = 3.0;
    const FAINT_AT: f64 = 3.1;
    const RUN_FROM: f64 = 4.0;
    const RUN: f64 = 2.6;
    let aid_at = RUN_FROM + RUN + 0.4;
    let move_at = aid_at + BIND_LEG_SECS as f64 + 0.2;
    const MOVE: f64 = 1.4;
    let drink_at = move_at + MOVE + 0.3;
    let up_at = drink_at + DRINK_SECS as f64 + 0.5;
    let last = up_at + 3.4;
    // Before: the body's root moved toward the head to where first aid wants it.
    let shift = in_body(Vec3::new(0.0, 0.0, DOWNED_AID_SHIFT)) * k(man_i);
    let stills: Vec<(&str, f64)> = vec![
        ("lane", 1.4),
        ("fallen", aid_at - 0.6),
        ("start", aid_at + 0.12),
        ("wind", aid_at + 3.7),
        ("tied", aid_at + BOUND_AT as f64 + 0.1),
        ("drink", drink_at + DRANK_AT as f64),
        ("done", drink_at + DRINK_SECS as f64 - 0.2),
        ("rise", up_at + 1.0),
        ("up", last - 0.3),
    ];
    let frames = (last / STEP).round() as usize;
    let film_from = 0.6;
    let mut root = walk_from;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        // Down the lane, then down where he stands.
        if t <= FAINT_AT {
            root = walk_from.lerp(body_at, (t / WALK).min(1.0));
        }
        if now(FAINT_AT) {
            set(&mut s, man, "downed", 1.0);
        }
        // Out of her door and round to his right thigh; up and along to his head.
        let u = ease((t - RUN_FROM) / RUN);
        let w = ease((t - move_at) / MOVE);
        let mid = DVec3::new(spots[0].x - 0.4, 0.0, spots[0].z - 0.9);
        let pos = door
            .lerp(mid, (u / 0.6).min(1.0))
            .lerp(spots[0], ((u - 0.6) / 0.4).max(0.0))
            .lerp(spots[1], w);
        {
            let mut tr = s.app.world.get_mut::<Transform>(her).unwrap();
            tr.translation = pos;
        }
        if now(aid_at) {
            trigger(&mut s, her, BIND_LEG);
            if before {
                root = body_at + shift;
                trigger(&mut s, man, LEG_BOUND);
            } else {
                trigger(&mut s, man, LEG_BOUND_DOWNED);
            }
        }
        if now(drink_at) {
            trigger(&mut s, her, GIVE_DRINK);
            trigger(
                &mut s,
                man,
                if before {
                    DRINK_GIVEN
                } else {
                    DRINK_GIVEN_DOWNED
                },
            );
        }
        if now(up_at) {
            if before {
                root = body_at;
                trigger(&mut s, man, "get_up_back");
            }
            set(&mut s, man, "downed", 0.0);
        }
        s.app.world.get_mut::<Transform>(man).unwrap().translation = root;
        s.app.update();
        let c = body_at + DVec3::new(0.65, 0.0, 0.0);
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "downed_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    c + DVec3::new(0.6, 2.2, 4.2),
                    c + DVec3::new(0.0, 0.5, -0.6),
                );
            }
            continue;
        }
        for &(name, when) in &stills {
            if !now(when) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "lane" | "up" => (
                    c + DVec3::new(1.0, 2.0, 6.4),
                    c + DVec3::new(0.0, 0.9, -1.0),
                ),
                // Across him from the far verge, the whole body and her.
                _ => (
                    c + DVec3::new(0.3, 1.7, 3.0),
                    c + DVec3::new(0.0, 0.3, -0.5),
                ),
            };
            // Twice: a prop just taken up shows only from the second view on.
            s.shoot(&out.join(format!("{name}.png")), eye, target);
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A town square of an afternoon: two men meet and shake hands; two women who haven't seen
/// each other in a while run together and embrace. `MEET_OFF=1` plays what there was before:
/// they walk up and stand face to face.
fn meet(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        CLASP_AT, EMBRACE, EMBRACE_APART, PATS, SHAKE_APART, SHAKE_HANDS,
    };
    use engine_world::animation::AnimationTrigger;
    use std::f32::consts::FRAC_PI_2;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("MEET_OFF").is_ok();
    let film = std::env::var("MEET_FILM").is_ok();
    let only = std::env::var("MEET_ONLY").ok();
    let mut s = stage(width, height);
    // A warm afternoon sun from the left and behind the camera.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 7_000.0;
            l.color = [1.0, 0.9, 0.76];
            *t = Transform::default().looking_at(DVec3::new(0.55, -0.6, 0.6), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(5800 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let k = |i: usize| people[i].1 as f64 / 1.8;
    // The square: flagstones, a fountain behind, house fronts round it, market stalls.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 40.0], DVec3::new(0.0, -0.02, 0.0), 0x9a9285)],
    );
    let parts = vec![
        // The fountain: a round-ish basin of stone blocks and a column.
        ([2.6, 0.5, 2.6], DVec3::new(0.0, 0.25, 4.2), 0x8c867a),
        ([2.3, 0.06, 2.3], DVec3::new(0.0, 0.47, 4.2), 0x4a6a78),
        ([0.4, 1.8, 0.4], DVec3::new(0.0, 0.9, 4.2), 0x9a9488),
        ([0.9, 0.2, 0.9], DVec3::new(0.0, 1.8, 4.2), 0x9a9488),
        // House fronts behind.
        ([4.0, 5.0, 0.4], DVec3::new(-5.5, 2.5, 7.0), 0xd8c8a8),
        ([3.6, 5.6, 0.4], DVec3::new(-1.7, 2.8, 7.4), 0xc8b494),
        ([3.6, 4.6, 0.4], DVec3::new(2.0, 2.3, 7.2), 0xe0d4ba),
        ([4.0, 5.2, 0.4], DVec3::new(5.8, 2.6, 7.0), 0xbca88a),
        ([1.0, 2.0, 0.1], DVec3::new(-5.5, 1.0, 6.78), 0x3a2a1c),
        ([1.0, 2.0, 0.1], DVec3::new(2.0, 1.0, 6.98), 0x3a2a1c),
        // A stall to the right: counter, posts, an awning, crates of apples.
        ([2.0, 0.9, 0.7], DVec3::new(5.0, 0.45, 2.6), 0x7a5a3a),
        ([0.08, 2.2, 0.08], DVec3::new(4.05, 1.1, 2.3), 0x5c4128),
        ([0.08, 2.2, 0.08], DVec3::new(5.95, 1.1, 2.3), 0x5c4128),
        ([2.3, 0.06, 1.2], DVec3::new(5.0, 2.2, 2.6), 0xa83a2a),
        ([0.5, 0.25, 0.4], DVec3::new(4.6, 1.0, 2.6), 0x8a2a1e),
        ([0.5, 0.25, 0.4], DVec3::new(5.3, 1.0, 2.6), 0x6a8a2a),
        // Barrels to the left.
        ([0.55, 0.8, 0.55], DVec3::new(-4.8, 0.4, 2.4), 0x6a4a2e),
        ([0.55, 0.8, 0.55], DVec3::new(-4.1, 0.4, 2.7), 0x6a4a2e),
    ];
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // The men on the left, the women on the right, each pair along X.
    let (stays, comes) = ([1usize, 7usize], [3usize, 0usize]);
    let apart = [
        SHAKE_APART as f64 * (k(stays[0]) + k(comes[0])) * 0.5,
        EMBRACE_APART as f64 * (k(stays[1]) + k(comes[1])) * 0.5,
    ];
    let spots = [DVec3::new(-2.2, 0.0, 0.0), DVec3::new(1.2, 0.0, 0.3)];
    let east = -FRAC_PI_2;
    let west = FRAC_PI_2;
    let stay = [
        spawn(&mut s, stays[0], spots[0], east),
        spawn(&mut s, stays[1], spots[1], east),
    ];
    let to = [
        spots[0] + DVec3::new(apart[0], 0.0, 0.0),
        spots[1] + DVec3::new(apart[1], 0.0, 0.0),
    ];
    let from = [
        to[0] + DVec3::new(3.6, 0.0, -1.2),
        to[1] + DVec3::new(4.4, 0.0, 1.6),
    ];
    let come = [
        spawn(&mut s, comes[0], from[0], west),
        spawn(&mut s, comes[1], from[1], west),
    ];
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    let walk = [(0.2, 3.0), (2.4, 2.6)];
    let greet_at = [3.6, 5.4];
    let last = greet_at[1] + 4.6;
    let stills: Vec<(&str, f64)> = vec![
        ("square", 2.0),
        ("reach", greet_at[0] + 0.55),
        ("clasp", greet_at[0] + 1.1),
        ("open", greet_at[1] + 0.6),
        ("hug", greet_at[1] + 1.5),
        ("pat", greet_at[1] + PATS[1] as f64),
        ("part", greet_at[1] + 3.3),
    ];
    let frames = (last / STEP).round() as usize;
    let film_from = 0.6;
    let _ = CLASP_AT;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        for i in 0..2 {
            let (start, secs) = walk[i];
            let u = ease((t - start) / secs);
            let pos = from[i].lerp(to[i], u);
            let d = to[i] - from[i];
            let facing = d.x.atan2(-d.z) as f32;
            let settle = ease((t - start - secs + 0.7) / 0.7) as f32;
            let yaw = -facing * (1.0 - settle) + west * settle;
            let mut tr = s.app.world.get_mut::<Transform>(come[i]).unwrap();
            tr.translation = pos;
            tr.rotation = Quat::from_rotation_y(yaw);
        }
        if !before {
            for (i, name) in [SHAKE_HANDS, EMBRACE].into_iter().enumerate() {
                if now(greet_at[i]) {
                    trigger(&mut s, stay[i], name);
                    trigger(&mut s, come[i], name);
                }
            }
        }
        s.app.update();
        let mid = [(spots[0] + to[0]) * 0.5, (spots[1] + to[1]) * 0.5];
        if film {
            if f % 2 == 0 && t >= film_from {
                let c = (mid[0] + mid[1]) * 0.5;
                s.shoot(
                    &out.join(format!(
                        "meet_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    c + DVec3::new(0.0, 1.9, -5.6),
                    c + DVec3::new(0.0, 1.0, 0.4),
                );
            }
            continue;
        }
        for &(name, when) in &stills {
            if !now(when) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "square" => {
                    let c = (mid[0] + mid[1]) * 0.5;
                    (
                        c + DVec3::new(0.0, 2.0, -6.4),
                        c + DVec3::new(0.0, 1.0, 0.5),
                    )
                }
                // From the side, the hands between them.
                "reach" | "clasp" => (
                    mid[0] + DVec3::new(-0.4, 1.45, -2.0),
                    mid[0] + DVec3::new(0.0, 1.1, 0.0),
                ),
                _ => (
                    mid[1] + DVec3::new(-0.9, 1.6, -2.1),
                    mid[1] + DVec3::new(0.0, 1.25, 0.0),
                ),
            };
            // Twice: a prop just taken up shows only from the second view on.
            s.shoot(&out.join(format!("{name}.png")), eye, target);
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A market lane of an afternoon: villagers standing about talking, each with a gesture: one
/// points down the lane, one beckons, one shrugs, one nods, one shakes her head, one scratches
/// his head, one stands with her arms folded, the cook with his hands on his hips.
/// `GESTURES_OFF=1` plays what there was before: all of them standing still.
fn gestures(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BECKON, CROSS_ARMS, HANDS_ON_HIPS, NOD_YES, POINT_AT, SCRATCH_HEAD, SHAKE_HEAD, SHRUG,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("GESTURES_OFF").is_ok();
    let film = std::env::var("GESTURES_FILM").is_ok();
    let only = std::env::var("GESTURES_ONLY").ok();
    let mut s = stage(width, height);
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 7_000.0;
            l.color = [1.0, 0.9, 0.78];
            *t = Transform::default().looking_at(DVec3::new(-0.5, -0.65, 0.55), Vec3::Y);
        }
    }
    let people = merry_people(models);
    // The lane: packed earth, house fronts behind, a stall, a cart, barrels.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 40.0], DVec3::new(0.0, -0.02, 0.0), 0x8f826e)],
    );
    let parts = vec![
        ([4.2, 5.0, 0.4], DVec3::new(-6.0, 2.5, 4.6), 0xd6c6a4),
        ([3.6, 5.8, 0.4], DVec3::new(-2.2, 2.9, 5.0), 0xbfae8e),
        ([3.8, 4.6, 0.4], DVec3::new(1.6, 2.3, 4.8), 0xe2d6bc),
        ([4.2, 5.4, 0.4], DVec3::new(5.6, 2.7, 4.6), 0xb8a284),
        ([1.0, 2.0, 0.1], DVec3::new(-6.0, 1.0, 4.38), 0x3c2c1e),
        ([1.0, 2.0, 0.1], DVec3::new(1.6, 1.0, 4.58), 0x3c2c1e),
        ([1.0, 0.9, 0.1], DVec3::new(-2.2, 2.6, 4.78), 0x2a3440),
        ([1.0, 0.9, 0.1], DVec3::new(5.6, 2.8, 4.38), 0x2a3440),
        // The stall behind the cook: counter, posts, awning, crates.
        ([2.2, 0.9, 0.7], DVec3::new(4.6, 0.45, 2.6), 0x7a5a3a),
        ([0.08, 2.2, 0.08], DVec3::new(3.55, 1.1, 2.3), 0x5c4128),
        ([0.08, 2.2, 0.08], DVec3::new(5.65, 1.1, 2.3), 0x5c4128),
        ([2.5, 0.06, 1.2], DVec3::new(4.6, 2.2, 2.6), 0x3a6a8a),
        ([0.5, 0.25, 0.4], DVec3::new(4.2, 1.0, 2.6), 0x9a6a2a),
        ([0.5, 0.25, 0.4], DVec3::new(4.9, 1.0, 2.6), 0x6a8a2a),
        // A hand cart and barrels on the left.
        ([1.4, 0.5, 0.9], DVec3::new(-4.6, 0.7, 2.2), 0x6e5034),
        ([0.1, 0.8, 0.8], DVec3::new(-5.3, 0.4, 2.2), 0x4a3422),
        ([0.55, 0.8, 0.55], DVec3::new(-6.2, 0.4, 1.6), 0x6a4a2e),
        ([0.55, 0.8, 0.55], DVec3::new(-6.0, 0.4, 2.4), 0x6a4a2e),
    ];
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // (who, where, facing, what): a loose half ring facing the camera, in talking pairs.
    let cast: [(usize, DVec3, f32, &str); 8] = [
        (1, DVec3::new(-3.4, 0.0, 0.2), -0.9, POINT_AT),
        (0, DVec3::new(-2.3, 0.0, -0.3), -0.5, SHAKE_HEAD),
        (3, DVec3::new(-1.1, 0.0, 0.4), 0.2, SHRUG),
        (7, DVec3::new(-0.1, 0.0, 0.1), -0.45, NOD_YES),
        (6, DVec3::new(1.0, 0.0, 0.5), 0.3, SCRATCH_HEAD),
        (2, DVec3::new(2.0, 0.0, 0.0), -0.4, CROSS_ARMS),
        (9, DVec3::new(3.4, 0.0, 0.9), 0.0, HANDS_ON_HIPS),
        (10, DVec3::new(-4.7, 0.0, 1.0), 0.5, BECKON),
    ];
    let mut cast_e = Vec::new();
    for (n, &(i, p, yaw, _)) in cast.iter().enumerate() {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(6100 + n as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        cast_e.push(e);
    }
    s.ready();
    s.once = true;
    // When each one-shot starts (the stances come on at 0.4 s).
    let start = |what: &str| match what {
        BECKON => 1.0,
        POINT_AT => 1.3,
        SCRATCH_HEAD => 1.5,
        SHAKE_HEAD => 1.6,
        SHRUG => 2.0,
        NOD_YES => 2.2,
        _ => 0.4,
    };
    let last = 5.6;
    let stills: Vec<(&str, f64)> = vec![
        ("lane", 2.55),
        ("beckon", start(BECKON) + 0.9),
        ("point", start(POINT_AT) + 1.2),
        ("shake", start(SHAKE_HEAD) + 0.3),
        ("shrug", start(SHRUG) + 0.75),
        ("nod", start(NOD_YES) + 0.3),
        ("scratch", start(SCRATCH_HEAD) + 1.05),
        ("crossed", 3.6),
        ("hips", 3.6),
    ];
    let who = |name: &str| match name {
        "beckon" => 7,
        "point" => 0,
        "shake" => 1,
        "shrug" => 2,
        "nod" => 3,
        "scratch" => 4,
        "crossed" => 5,
        _ => 6,
    };
    let frames = (last / STEP).round() as usize;
    let film_from = 0.6;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if !before {
            for (n, &(_, _, _, what)) in cast.iter().enumerate() {
                if !now(start(what)) {
                    continue;
                }
                if what == CROSS_ARMS || what == HANDS_ON_HIPS {
                    s.app
                        .world
                        .get_mut::<AnimationParams>(cast_e[n])
                        .unwrap()
                        .set(what, 1.0);
                } else {
                    s.app.world.write_message(AnimationTrigger {
                        entity: cast_e[n],
                        name: what.into(),
                    });
                }
            }
        }
        s.app.update();
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "gestures_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    DVec3::new(-0.7, 1.75, -8.6),
                    DVec3::new(-0.7, 1.05, 0.4),
                );
            }
            continue;
        }
        for &(name, when) in &stills {
            if !now(when) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = if name == "lane" {
                (DVec3::new(-0.7, 1.75, -8.6), DVec3::new(-0.7, 1.05, 0.4))
            } else {
                let (_, p, yaw, _) = cast[who(name)];
                // In front of them, a little to the side they face.
                let ahead = DVec3::new(-(yaw as f64).sin(), 0.0, -(yaw as f64).cos());
                let side = DVec3::new(ahead.z, 0.0, -ahead.x);
                // The pointer from the side, the arm across the picture.
                let (along, across) = if name == "point" {
                    (1.0, 2.4)
                } else {
                    (2.3, 0.5)
                };
                (
                    p + ahead * along + side * across + DVec3::new(0.0, 1.5, 0.0),
                    p + ahead * (along * 0.3) + DVec3::new(0.0, 1.25, 0.0),
                )
            };
            s.shoot(&out.join(format!("{name}.png")), eye, target);
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// The inn's yard of an afternoon: two men at a table, one eating stew while the other drinks,
/// then the two raising their tankards to each other, clinking them and drinking; a third at
/// his own table eating and drinking. `MEAL_OFF=1` plays what there was before: all three sat
/// with their hands on their thighs.
fn meal(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        AT_TABLE, BOWL_AT, CLINK_AT, DRINK_SEATED, EAT, SEAT_BACK, SEAT_HEIGHT, SIT, TABLE_DEPTH,
        TABLE_HEIGHT, TABLE_NEAR, TANKARD_AT, TANKARD_TALL, TOAST_SEATED,
    };
    use engine_anim::dining::TANKARD_IN_HAND;
    use engine_world::animation::AnimationTrigger;
    use std::f32::consts::FRAC_PI_2;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("MEAL_OFF").is_ok();
    let film = std::env::var("MEAL_FILM").is_ok();
    let only = std::env::var("MEAL_ONLY").ok();
    let mut s = stage(width, height);
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 6_500.0;
            l.color = [1.0, 0.88, 0.74];
            *t = Transform::default().looking_at(DVec3::new(0.5, -0.55, 0.65), Vec3::Y);
        }
    }
    let people = merry_people(models);
    // The yard: packed earth, the inn's back wall with a door and windows, a woodpile, barrels.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([30.0, 0.04, 30.0], DVec3::new(0.0, -0.02, 0.0), 0x8a7a62)],
    );
    let yard = vec![
        ([9.0, 4.2, 0.4], DVec3::new(0.0, 2.1, 3.2), 0xcdb894),
        ([1.0, 2.1, 0.1], DVec3::new(-2.6, 1.05, 2.98), 0x3a2a1c),
        ([0.9, 0.8, 0.1], DVec3::new(0.2, 1.7, 2.98), 0x2a3440),
        ([0.9, 0.8, 0.1], DVec3::new(2.4, 1.7, 2.98), 0x2a3440),
        ([0.14, 0.14, 9.0], DVec3::new(0.0, 3.9, -0.6), 0x5a4128),
        ([0.12, 3.9, 0.12], DVec3::new(-3.6, 1.95, -0.6), 0x5a4128),
        ([0.12, 3.9, 0.12], DVec3::new(3.6, 1.95, -0.6), 0x5a4128),
        ([1.8, 0.9, 0.5], DVec3::new(3.6, 0.45, 2.7), 0x6e5034),
        ([0.55, 0.8, 0.55], DVec3::new(-3.9, 0.4, 2.4), 0x6a4a2e),
        ([0.55, 0.8, 0.55], DVec3::new(-3.3, 0.4, 2.6), 0x6a4a2e),
    ];
    boxes(&mut s, DVec3::ZERO, 0.0, false, &yard);
    let solid = |s: &mut Stage, shape: Shape, colour: u32, at: DVec3, metal: bool| {
        let t = Transform::from_translation(at);
        let m = if metal {
            StandardMaterial::hex(colour)
                .with_metallic(0.9)
                .with_roughness(0.35)
        } else {
            StandardMaterial::hex(colour).with_roughness(0.8)
        };
        s.app
            .world
            .spawn((t, GlobalTransform::from(t), MeshRenderer::new(shape, m)))
            .id()
    };
    let cyl = |r: f32, h: f32| Shape::Cylinder {
        radius: r,
        height: h,
        segments: 24,
    };
    // (who, spot, facing): the pair across a table along x, the third facing the camera.
    let pair_at = DVec3::new(-1.3, 0.0, 0.5);
    let apart = (2.0 * TABLE_NEAR + TABLE_DEPTH) as f64;
    let cast: [(usize, DVec3, f32); 3] = [
        (1, pair_at, -FRAC_PI_2),
        (6, pair_at + DVec3::new(apart, 0.0, 0.0), FRAC_PI_2),
        (3, DVec3::new(1.5, 0.0, 0.9), 0.0),
    ];
    let mut cast_e = Vec::new();
    let mut tankards = Vec::new();
    for (n, &(i, p, yaw)) in cast.iter().enumerate() {
        let r = Quat::from_rotation_y(yaw);
        let c = |v: Vec3| p + (r * v).as_dvec3();
        // The stool.
        solid(
            &mut s,
            cyl(0.17, 0.04),
            0x6b5036,
            c(Vec3::new(0.0, SEAT_HEIGHT - 0.02, SEAT_BACK)),
            false,
        );
        let legs: Vec<([f32; 3], DVec3, u32)> = [(-0.1f32, -0.1f32), (0.1, -0.1), (0.0, 0.12)]
            .iter()
            .map(|&(dx, dz)| {
                (
                    [0.035, SEAT_HEIGHT - 0.04, 0.035],
                    DVec3::new(
                        dx as f64,
                        (SEAT_HEIGHT as f64 - 0.04) * 0.5,
                        (SEAT_BACK + dz) as f64,
                    ),
                    0x6b5036,
                )
            })
            .collect();
        boxes(&mut s, p, yaw, false, &legs);
        // The bowl of stew for the eaters, a tankard for everyone.
        if n != 1 {
            solid(
                &mut s,
                cyl(0.08, 0.06),
                0x8a5a34,
                c(BOWL_AT + Vec3::Y * 0.03),
                false,
            );
            solid(
                &mut s,
                cyl(0.07, 0.01),
                0x7a4a22,
                c(BOWL_AT + Vec3::Y * 0.055),
                false,
            );
        }
        tankards.push((
            solid(
                &mut s,
                cyl(0.042, TANKARD_TALL),
                0x9a9a94,
                DVec3::ZERO,
                true,
            ),
            c(TANKARD_AT + Vec3::Y * (TANKARD_TALL * 0.5)),
        ));
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(6300 + n as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = r;
        cast_e.push(e);
    }
    // The tables: the pair's between them, the third's before him.
    let top = TABLE_HEIGHT as f64;
    let table = |middle: DVec3, size: [f32; 2]| {
        let mut parts = vec![(
            [size[0], 0.04, size[1]],
            DVec3::new(0.0, top - 0.02, 0.0),
            0x7a5a3a,
        )];
        for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            parts.push((
                [0.06, TABLE_HEIGHT - 0.04, 0.06],
                DVec3::new(
                    sx * (size[0] as f64 * 0.5 - 0.06),
                    (top - 0.04) * 0.5,
                    sz * (size[1] as f64 * 0.5 - 0.06),
                ),
                0x5c4128,
            ));
        }
        (middle, parts)
    };
    let pair_mid = pair_at + DVec3::new(apart * 0.5, 0.0, 0.0);
    let third_mid = cast[2].1 + DVec3::new(0.0, 0.0, -(TABLE_NEAR + TABLE_DEPTH * 0.5) as f64);
    for (middle, parts) in [
        table(pair_mid, [TABLE_DEPTH, 1.2]),
        table(third_mid, [1.2, TABLE_DEPTH]),
    ] {
        boxes(&mut s, middle, 0.0, false, &parts);
    }
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    // (who, when, what).
    let toast_at = 8.4;
    let plays: [(usize, f64, &str); 6] = [
        (0, 2.4, EAT),
        (1, 3.0, DRINK_SEATED),
        (2, 2.6, EAT),
        (2, 8.6, DRINK_SEATED),
        (0, toast_at, TOAST_SEATED),
        (1, toast_at, TOAST_SEATED),
    ];
    let last = 14.2;
    let stills: Vec<(&str, f64)> = vec![
        ("yard", 4.5),
        ("dip", 2.6 + 0.85),
        ("spoon", 2.6 + 1.7),
        ("drink", 3.0 + 2.0),
        ("rest", 8.3),
        ("raise", toast_at + 1.25),
        ("clink", toast_at + CLINK_AT as f64),
        ("swig", toast_at + 3.0),
        ("stoop", 2.6 + 0.5),
    ];
    let frames = (last / STEP).round() as usize;
    let film_from = 1.6;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        for (n, &e) in cast_e.iter().enumerate() {
            set(&mut s, e, SIT, 1.0);
            if !before && t >= 1.8 {
                set(&mut s, e, AT_TABLE, 1.0);
            }
            let held = s
                .app
                .world
                .get::<AnimationParams>(e)
                .unwrap()
                .get(TANKARD_IN_HAND)
                > 0.5;
            let (tk, at) = tankards[n];
            s.app.world.get_mut::<Transform>(tk).unwrap().translation =
                if held { DVec3::new(0.0, -5.0, 0.0) } else { at };
        }
        if !before {
            for &(n, at, what) in &plays {
                if now(at) {
                    trigger(&mut s, cast_e[n], what);
                }
            }
        }
        s.app.update();
        let wide = (DVec3::new(0.0, 1.7, -4.4), DVec3::new(0.0, 0.85, 0.6));
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "meal_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    wide.0,
                    wide.1,
                );
            }
            continue;
        }
        for &(name, when) in &stills {
            if !now(when) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let third = cast[2].1;
            let (eye, target) = match name {
                "yard" => wide,
                "stoop" => (
                    third + DVec3::new(1.9, 1.2, 0.0),
                    third + DVec3::new(0.0, 0.9, 0.0),
                ),
                "dip" | "spoon" | "rest" => (
                    third + DVec3::new(-0.6, 1.4, -1.6),
                    third + DVec3::new(0.0, 0.95, 0.05),
                ),
                _ => (
                    pair_mid + DVec3::new(-0.1, 1.3, -1.75),
                    pair_mid + DVec3::new(0.0, 0.98, 0.0),
                ),
            };
            s.shoot(&out.join(format!("{name}.png")), eye, target);
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A village green of a morning: people standing about in twos and threes. Each fidgets in
/// turn (looking around, rolling the shoulders, rubbing the hands, shading the eyes,
/// brushing a sleeve, yawning), then all of them are left to `fidget` on their own.
/// `FIDGETS_OFF=1` plays what there was before: everyone standing still.
fn fidgets(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BRUSH_SLEEVE, LOOK_AROUND, ROLL_SHOULDERS, RUB_HANDS, SHADE_EYES, YAWN_CLIP,
    };
    use engine_anim::idles::FIDGET;
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("FIDGETS_OFF").is_ok();
    let film = std::env::var("FIDGETS_FILM").is_ok();
    let only = std::env::var("FIDGETS_ONLY").ok();
    let mut s = stage(width, height);
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 7_500.0;
            l.color = [1.0, 0.95, 0.86];
            *t = Transform::default().looking_at(DVec3::new(-0.45, -0.6, 0.65), Vec3::Y);
        }
    }
    let people = merry_people(models);
    // The green: grass, a well, cottages behind, a fence.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 40.0], DVec3::new(0.0, -0.02, 0.0), 0x6d7f45)],
    );
    let parts = vec![
        ([5.0, 3.2, 4.0], DVec3::new(-5.5, 1.6, 7.0), 0xe4dccb),
        ([5.4, 0.3, 4.4], DVec3::new(-5.5, 3.35, 7.0), 0x7a4a30),
        ([4.4, 3.0, 4.0], DVec3::new(1.0, 1.5, 7.6), 0xd8cdb6),
        ([4.8, 0.3, 4.4], DVec3::new(1.0, 3.15, 7.6), 0x6a3f2a),
        ([4.6, 3.4, 4.0], DVec3::new(7.0, 1.7, 7.0), 0xe0d2b8),
        ([5.0, 0.3, 4.4], DVec3::new(7.0, 3.55, 7.0), 0x7a4a30),
        ([1.0, 2.0, 0.1], DVec3::new(1.0, 1.0, 5.58), 0x3c2c1e),
        ([0.9, 0.8, 0.1], DVec3::new(-5.0, 1.8, 4.98), 0x2a3440),
        // The well.
        ([1.3, 0.7, 1.3], DVec3::new(4.2, 0.35, 3.0), 0x8c867a),
        ([0.1, 1.6, 0.1], DVec3::new(3.6, 1.15, 3.0), 0x5c4128),
        ([0.1, 1.6, 0.1], DVec3::new(4.8, 1.15, 3.0), 0x5c4128),
        ([1.6, 0.08, 1.0], DVec3::new(4.2, 2.0, 3.0), 0x6a3f2a),
        // A fence along the back.
        ([12.0, 0.08, 0.06], DVec3::new(-1.0, 0.9, 4.4), 0x7a6040),
        ([12.0, 0.08, 0.06], DVec3::new(-1.0, 0.5, 4.4), 0x7a6040),
    ];
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // (who, where, facing, what): two pairs and a three, half turned to each other.
    let cast: [(usize, DVec3, f32, &str); 8] = [
        (1, DVec3::new(-3.6, 0.0, 0.3), -0.7, LOOK_AROUND),
        (0, DVec3::new(-2.7, 0.0, 0.6), 0.8, RUB_HANDS),
        (3, DVec3::new(-1.0, 0.0, 0.0), 0.2, SHADE_EYES),
        (7, DVec3::new(0.3, 0.0, 0.5), 0.6, ROLL_SHOULDERS),
        (5, DVec3::new(-1.9, 0.0, 1.4), -0.5, YAWN_CLIP),
        (6, DVec3::new(1.6, 0.0, 0.4), -0.6, BRUSH_SLEEVE),
        (2, DVec3::new(2.5, 0.0, 1.0), 0.9, LOOK_AROUND),
        (9, DVec3::new(3.2, 0.0, -0.2), 0.0, RUB_HANDS),
    ];
    let mut cast_e = Vec::new();
    for (n, &(i, p, yaw, _)) in cast.iter().enumerate() {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(6500 + n as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        cast_e.push(e);
    }
    s.ready();
    s.once = true;
    // Each in turn, then all left to themselves from `free_at`.
    let start = |n: usize| 1.0 + n as f64 * 0.7;
    let free_at = 9.0;
    let last = 24.0;
    let stills: Vec<(&str, f64, usize)> = vec![
        ("green", 3.4, 99),
        ("look", start(0) + 1.3, 0),
        ("rub", start(1) + 1.2, 1),
        ("shade", start(2) + 2.0, 2),
        ("roll", start(3) + 0.75, 3),
        ("yawn", start(4) + 1.1, 4),
        ("brush", start(5) + 1.1, 5),
        ("later", 17.0, 99),
    ];
    let frames = (last / STEP).round() as usize;
    let film_from = 0.6;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if !before {
            for (n, &(_, _, _, what)) in cast.iter().enumerate() {
                if now(start(n)) {
                    s.app.world.write_message(AnimationTrigger {
                        entity: cast_e[n],
                        name: what.into(),
                    });
                }
                if now(free_at) {
                    s.app
                        .world
                        .get_mut::<AnimationParams>(cast_e[n])
                        .unwrap()
                        .set(FIDGET, 1.0);
                }
            }
        }
        s.app.update();
        let wide = (DVec3::new(-0.3, 1.8, -7.6), DVec3::new(-0.3, 1.05, 0.6));
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "fidgets_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    wide.0,
                    wide.1,
                );
            }
            continue;
        }
        for &(name, when, who) in &stills {
            if !now(when) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = if who == 99 {
                wide
            } else {
                // From the camera's side, clear of those in front.
                let (_, p, _, _) = cast[who];
                let dx = [0.4, 0.3, 0.3, 0.5, -0.5, 0.3][who];
                (
                    p + DVec3::new(dx, 1.5, -2.1),
                    p + DVec3::new(0.0, 1.25, 0.0),
                )
            };
            s.shoot(&out.join(format!("{name}.png")), eye, target);
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A lake below a wooded bank of a summer afternoon: one treads water by the jetty, two swim
/// breaststroke across, one the crawl down the middle; a fifth treads water, sets off in
/// breaststroke and then sprints in the crawl. `SWIM_OFF=1` plays what there was before:
/// the same bodies walking upright through the water.
fn swim(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{FLOAT_DEPTH, SWIM};
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("SWIM_OFF").is_ok();
    let film = std::env::var("SWIM_FILM").is_ok();
    let only = std::env::var("SWIM_ONLY").ok();
    let mut s = stage(width, height);
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 9_000.0;
            l.color = [1.0, 0.95, 0.85];
            *t = Transform::default().looking_at(DVec3::new(0.5, -0.55, 0.65), Vec3::Y);
        }
    }
    let people = merry_people(models);
    // The surface, the bed under it, the bank behind with its trees, a jetty, reeds.
    // The stage's ground is the lake's bed, the surface well above it.
    let surface = 3.0;
    let solid = |s: &mut Stage, shape: Shape, m: StandardMaterial, at: DVec3, r: Quat| {
        let t = Transform::from_translation(at).with_rotation(r);
        s.app
            .world
            .spawn((t, GlobalTransform::from(t), MeshRenderer::new(shape, m)))
            .id()
    };
    solid(
        &mut s,
        Shape::Cuboid {
            size: [60.0, 0.02, 60.0],
        },
        StandardMaterial::hex(0x2a5f68)
            .with_roughness(0.04)
            .with_metallic(0.1)
            .with_alpha(0.82),
        DVec3::new(0.0, surface - 0.01, 0.0),
        Quat::IDENTITY,
    );
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            // The bank: a slope up out of the water and the grass on top.
            (
                [40.0, surface as f32 + 0.4, 6.0],
                DVec3::new(0.0, (surface + 0.4) * 0.5, 12.5),
                0x7a6e4e,
            ),
            (
                [40.0, 0.4, 8.0],
                DVec3::new(0.0, surface + 0.5, 16.0),
                0x4f6a35,
            ),
            // The jetty's planks and posts.
            (
                [1.4, 0.08, 6.0],
                DVec3::new(-4.2, surface + 0.45, 7.5),
                0x8a6a46,
            ),
            (
                [0.12, 3.6, 0.12],
                DVec3::new(-4.8, surface - 1.3, 5.0),
                0x5a4128,
            ),
            (
                [0.12, 3.6, 0.12],
                DVec3::new(-3.6, surface - 1.3, 5.0),
                0x5a4128,
            ),
            (
                [0.12, 3.6, 0.12],
                DVec3::new(-4.8, surface - 1.3, 7.8),
                0x5a4128,
            ),
            (
                [0.12, 3.6, 0.12],
                DVec3::new(-3.6, surface - 1.3, 7.8),
                0x5a4128,
            ),
        ],
    );
    let mut trees = Vec::new();
    for (i, x) in [-14.0, -9.5, -5.0, 0.5, 4.5, 9.0, 13.5]
        .into_iter()
        .enumerate()
    {
        let h = 6.0 + (i % 3) as f64;
        let z = 17.5 + (i % 2) as f64 * 1.5;
        trees.push((
            [0.45, h as f32, 0.45],
            DVec3::new(x, surface + 0.7 + h * 0.5, z),
            0x4a3424,
        ));
        trees.push((
            [3.0, 3.4, 3.0],
            DVec3::new(x, surface + h - 0.2, z),
            0x35562d,
        ));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &trees);
    for i in 0..22 {
        let x = 4.5 + (i as f64 * 0.37) % 3.0;
        let z = 9.4 + ((i * 7) % 5) as f64 * 0.25;
        let h = 0.9 + (i % 4) as f32 * 0.2;
        solid(
            &mut s,
            Shape::Cylinder {
                radius: 0.012,
                height: h,
                segments: 6,
            },
            StandardMaterial::hex(0x6a7a3a).with_roughness(0.8),
            DVec3::new(x, surface + h as f64 * 0.5 - 0.2, z),
            Quat::from_rotation_z(0.06 * ((i % 5) as f32 - 2.0)),
        );
    }
    // (who, start, heading (yaw), when it sets off and its speed, when it sprints).
    struct Swimmer {
        who: usize,
        at: DVec3,
        yaw: f32,
        go: f64,
        speed: f64,
        sprint: f64,
    }
    let cast = [
        Swimmer {
            who: 0,
            at: DVec3::new(-2.6, 0.0, 5.0),
            yaw: 0.4,
            go: 99.0,
            speed: 0.0,
            sprint: 99.0,
        },
        Swimmer {
            who: 1,
            at: DVec3::new(-6.0, 0.0, 2.0),
            yaw: -1.57,
            go: 0.0,
            speed: 1.1,
            sprint: 99.0,
        },
        Swimmer {
            who: 7,
            at: DVec3::new(5.5, 0.0, 6.0),
            yaw: 0.9,
            go: 0.0,
            speed: 0.9,
            sprint: 99.0,
        },
        Swimmer {
            who: 6,
            at: DVec3::new(-9.0, 0.0, -1.5),
            yaw: -1.57,
            go: 0.0,
            speed: 2.8,
            sprint: 99.0,
        },
        Swimmer {
            who: 3,
            at: DVec3::new(-2.0, 0.0, 3.0),
            yaw: -1.2,
            go: 5.0,
            speed: 1.2,
            sprint: 10.0,
        },
    ];
    let heading = |yaw: f32| DVec3::new(-(yaw as f64).sin(), 0.0, -(yaw as f64).cos());
    let mut cast_e = Vec::new();
    let mut place = Vec::new();
    for (n, c) in cast.iter().enumerate() {
        let (path, h) = &people[c.who];
        // Floated as the movement module floats it: its middle a share of its height under.
        let root = surface - (0.5 + FLOAT_DEPTH as f64) * *h as f64;
        let p = DVec3::new(c.at.x, root, c.at.z);
        let e = s.person(
            p,
            BodyRequest::human(6900 + n as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(c.yaw);
        cast_e.push(e);
        place.push(p);
    }
    s.ready();
    s.once = true;
    let last = 15.0;
    let stills: Vec<(&str, f64, usize)> = vec![
        ("lake", 3.0, 99),
        ("tread", 4.2, 0),
        ("breath", 6.25, 1),
        ("glide", 7.05, 1),
        ("crawl", 5.4, 3),
        ("crawl_breath", 6.0, 3),
        ("her", 8.6, 2),
        ("start", 6.4, 4),
        ("sprint", 12.6, 4),
        ("tread_under", 4.6, 100),
        ("breast_under", 6.6, 101),
        ("crawl_under", 5.8, 103),
    ];
    let frames = (last / STEP).round() as usize;
    let film_from = 1.0;
    let mut speeds = vec![0.0f64; cast.len()];
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        for (n, c) in cast.iter().enumerate() {
            let want = if t < c.go {
                0.0
            } else if t < c.sprint {
                c.speed
            } else {
                2.8
            };
            // Speeding up and slowing as the water lets it.
            speeds[n] += (want - speeds[n]) * (1.0 - (-STEP / 0.8).exp());
            place[n] += heading(c.yaw) * speeds[n] * STEP;
            let e = cast_e[n];
            s.app.world.get_mut::<Transform>(e).unwrap().translation = place[n];
            let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
            p.set(SWIM, if before { 0.0 } else { 1.0 });
            p.set("speed", speeds[n] as f32);
        }
        if f == 0 {
            for _ in 0..120 {
                s.app.update();
            }
        }
        s.app.update();
        let wide = (
            DVec3::new(1.0, surface + 2.6, -7.5),
            DVec3::new(-1.0, surface - 0.2, 3.5),
        );
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "swim_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    wide.0,
                    wide.1,
                );
            }
            continue;
        }
        for &(name, when, who) in &stills {
            if !now(when) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = if who == 99 {
                wide
            } else if who >= 100 {
                // From under the water, beside it.
                let who = who - 100;
                let p = place[who];
                let ahead = heading(cast[who].yaw);
                let side = DVec3::new(-ahead.z, 0.0, ahead.x);
                let mid = DVec3::new(p.x, surface, p.z) - ahead * 0.3;
                (
                    mid + side * 2.6 + ahead * 0.5 - DVec3::Y * 0.75,
                    mid - DVec3::Y * 0.45,
                )
            } else {
                // From ahead and to its right, a little above the water.
                let p = place[who];
                let ahead = heading(cast[who].yaw);
                let side = DVec3::new(-ahead.z, 0.0, ahead.x);
                let mid = DVec3::new(p.x, surface, p.z) - ahead * 0.2;
                (
                    mid + ahead * 1.9 + side * 1.3 + DVec3::Y * 0.75,
                    mid + DVec3::Y * 0.02,
                )
            };
            s.shoot(&out.join(format!("{name}.png")), eye, target);
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A camp in a clearing at dusk: three sit round a fire (one cross-legged poking it, one with
/// his knees up, one leant back on her hands), a fourth walks up, sits down and warms his
/// hands; at the end the first gets up. `CAMP_OFF=1` plays what there was before: all four
/// standing round the fire.
fn camp(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        FIRE_AT, GROUND_POSE, POKE_FIRE, SIT_GROUND, STICK_LENGTH, WARM_HANDS_SEATED,
    };
    use engine_anim::camp::STICK_IN_HAND;
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("CAMP_OFF").is_ok();
    let film = std::env::var("CAMP_FILM").is_ok();
    let only = std::env::var("CAMP_ONLY").ok();
    let mut s = stage(width, height);
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 650.0;
            l.color = [0.62, 0.7, 1.0];
            *t = Transform::default().looking_at(DVec3::new(0.7, -0.22, 0.6), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let fire = DVec3::new(0.0, 0.0, 1.0);
    // The clearing: earth, trees round about, a fallen log, packs.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 40.0], DVec3::new(0.0, -0.02, 0.0), 0x5a5a3a)],
    );
    let mut parts = vec![
        ([2.6, 0.32, 0.34], DVec3::new(-2.4, 0.16, 3.0), 0x5a4128),
        ([0.5, 0.4, 0.3], DVec3::new(2.4, 0.2, 2.6), 0x6a5a3a),
        ([0.4, 0.5, 0.3], DVec3::new(2.0, 0.25, 3.0), 0x4a4a32),
        ([1.0, 0.02, 2.0], DVec3::new(-2.6, 0.01, 1.4), 0x7a6a50),
    ];
    for (i, (x, z)) in [
        (-4.5, 5.0),
        (-1.5, 6.5),
        (2.0, 5.8),
        (5.0, 4.6),
        (-6.0, 2.0),
        (6.2, 1.5),
    ]
    .into_iter()
    .enumerate()
    {
        let h = 5.0 + (i % 3) as f64;
        parts.push(([0.4, h as f32, 0.4], DVec3::new(x, h * 0.5, z), 0x4a3424));
        parts.push(([2.4, 2.6, 2.4], DVec3::new(x, h - 0.6, z), 0x2f4a2a));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    let solid = |s: &mut Stage, shape: Shape, m: StandardMaterial, at: DVec3, r: Quat| {
        let t = Transform::from_translation(at).with_rotation(r);
        s.app
            .world
            .spawn((t, GlobalTransform::from(t), MeshRenderer::new(shape, m)))
            .id()
    };
    let cyl = |r: f32, h: f32| Shape::Cylinder {
        radius: r,
        height: h,
        segments: 16,
    };
    // The fire: a ring of stones, crossed logs, embers and flames, and its light.
    for i in 0..10 {
        let a = i as f64 / 10.0 * std::f64::consts::TAU;
        solid(
            &mut s,
            Shape::RoundedCuboid {
                size: [0.16, 0.1, 0.12],
                radius: 0.03,
                segments: 0,
            },
            StandardMaterial::hex(0x77736a).with_roughness(0.9),
            fire + DVec3::new(a.cos() * 0.36, 0.05, a.sin() * 0.36),
            Quat::from_rotation_y(-a as f32),
        );
    }
    for i in 0..4 {
        let a = i as f32 / 4.0 * std::f32::consts::PI;
        solid(
            &mut s,
            cyl(0.04, 0.55),
            StandardMaterial::hex(0x3a2a1c).with_roughness(0.9),
            fire + DVec3::Y * 0.07,
            Quat::from_rotation_y(a) * Quat::from_rotation_z(1.35),
        );
    }
    solid(
        &mut s,
        cyl(0.2, 0.02),
        StandardMaterial::hex(0xff5a10).with_emissive([1.0, 0.3, 0.05], 6.0),
        fire + DVec3::Y * 0.02,
        Quat::IDENTITY,
    );
    for (i, (dx, dz, h)) in [(0.0, 0.0, 0.42), (0.07, 0.04, 0.3), (-0.06, -0.03, 0.34)]
        .into_iter()
        .enumerate()
    {
        solid(
            &mut s,
            Shape::Cone {
                radius: 0.09 - 0.015 * i as f32,
                height: h,
                segments: 10,
            },
            StandardMaterial::hex(0xff8a2a).with_emissive([1.0, 0.45, 0.1], 10.0),
            fire + DVec3::new(dx, 0.06 + h as f64 * 0.5, dz),
            Quat::IDENTITY,
        );
    }
    let t = Transform::from_translation(fire + DVec3::Y * 0.45);
    s.app.world.spawn((
        t,
        GlobalTransform::from(t),
        PointLight {
            color: [1.0, 0.55, 0.22],
            intensity_lm: 2_600.0,
            range: 9.0,
            radius: 0.1,
        },
    ));
    // (who, angle round the fire from the camera's side, pose): each sits facing the fire.
    let cast: [(usize, f64, f32); 4] = [
        (1, -0.35, 0.0),
        (5, 1.25, 1.0),
        (7, -1.6, 2.0),
        (3, 2.6, 0.0),
    ];
    // She sits back on her hands, her legs out: further from the fire.
    let spot = |a: f64| {
        let d = FIRE_AT.length() as f64 + if a == cast[2].1 { 0.55 } else { 0.0 };
        fire + DVec3::new(a.sin() * d, 0.0, a.cos() * d)
    };
    let mut cast_e = Vec::new();
    for (n, &(i, a, _)) in cast.iter().enumerate() {
        let (path, h) = &people[i];
        // The walker starts a few steps out and comes in.
        let p = if n == 3 {
            spot(a) + DVec3::new(2.4, 0.0, 1.2)
        } else {
            spot(a)
        };
        let e = s.person(
            p,
            BodyRequest::human(6700 + n as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(a as f32);
        cast_e.push(e);
    }
    // The poker's stick lying by his right hip.
    let (a0, r0) = (cast[0].1, Quat::from_rotation_y(cast[0].1 as f32));
    let stick_at = spot(a0) + (r0 * Vec3::new(0.36, 0.015, -0.3)).as_dvec3();
    let stick = solid(
        &mut s,
        cyl(0.011, STICK_LENGTH),
        StandardMaterial::hex(0x6e5236).with_roughness(0.9),
        stick_at,
        r0 * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2 + 0.03),
    );
    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    let (walk_at, walk_secs) = (2.4, 2.4);
    let sits_at = walk_at + walk_secs + 0.3;
    let poke_at = 3.2;
    let warm_at = sits_at + 3.2;
    let up_at = 15.6;
    let last = up_at + 3.4;
    let stills: Vec<(&str, f64)> = vec![
        ("camp", 3.0),
        ("poke", poke_at + 1.7),
        ("knees", 3.6),
        ("lean", 9.0),
        ("down", sits_at + 1.4),
        ("crossed", sits_at + 2.9),
        ("warm", warm_at + 1.6),
        ("up", up_at + 1.3),
    ];
    let frames = (last / STEP).round() as usize;
    let film_from = 1.0;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        // The fourth walks in, turning to the fire as he arrives.
        {
            let a = cast[3].1;
            let (from, to) = (spot(a) + DVec3::new(2.4, 0.0, 1.2), spot(a));
            let u = ease((t - walk_at) / walk_secs);
            let d = to - from;
            let heading = (-d.x).atan2(-d.z) as f32;
            let settle = ease((t - walk_at - walk_secs + 0.6) / 0.6) as f32;
            let mut tr = s.app.world.get_mut::<Transform>(cast_e[3]).unwrap();
            tr.translation = from.lerp(to, u);
            tr.rotation = Quat::from_rotation_y(heading * (1.0 - settle) + a as f32 * settle);
        }
        if !before {
            for (n, &(_, _, pose)) in cast.iter().enumerate() {
                let e = cast_e[n];
                set(&mut s, e, GROUND_POSE, pose);
                let sat = match n {
                    0 => t < up_at,
                    3 => t >= sits_at,
                    _ => true,
                };
                set(&mut s, e, SIT_GROUND, if sat { 1.0 } else { 0.0 });
            }
            if now(poke_at) {
                trigger(&mut s, cast_e[0], POKE_FIRE);
            }
            if now(warm_at) {
                trigger(&mut s, cast_e[3], WARM_HANDS_SEATED);
            }
        }
        let held = s
            .app
            .world
            .get::<AnimationParams>(cast_e[0])
            .unwrap()
            .get(STICK_IN_HAND)
            > 0.5;
        s.app.world.get_mut::<Transform>(stick).unwrap().translation = if held {
            DVec3::new(0.0, -5.0, 0.0)
        } else {
            stick_at
        };
        // The sitters are already down when the scene opens.
        if f == 0 {
            for _ in 0..240 {
                s.app.update();
            }
        }
        s.app.update();
        let wide = (
            fire + DVec3::new(0.3, 1.7, -4.2),
            fire + DVec3::new(0.0, 0.45, 0.0),
        );
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "camp_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    wide.0,
                    wide.1,
                );
            }
            continue;
        }
        for &(name, when) in &stills {
            if !now(when) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            // Each from in front of them, past the fire's edge.
            let who = match name {
                "poke" | "up" => 0,
                "knees" => 1,
                "lean" => 2,
                "camp" => 9,
                _ => 3,
            };
            let (eye, target) = if who == 9 {
                wide
            } else {
                let a = cast[who].1;
                let p = spot(a);
                let ahead = DVec3::new(-a.sin(), 0.0, -a.cos());
                let side = DVec3::new(ahead.z, 0.0, -ahead.x);
                let (up, back, by) = if name == "up" {
                    (0.85, 2.6, -1.3)
                } else {
                    (0.55, 2.2, 0.7)
                };
                (
                    p + ahead * back + side * by + DVec3::new(0.0, 1.1 + up * 0.3, 0.0),
                    p + ahead * 0.3 + DVec3::new(0.0, up, 0.0),
                )
            };
            s.shoot(&out.join(format!("{name}.png")), eye, target);
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A ford of an afternoon: four cross a river on foot both ways, slowing as it deepens to
/// the waist, and a fifth stands knee-deep before wading on. The game's part, as the town's
/// will be: each frame `wade` is the water's depth at the feet over the height. `FORD_OFF=1`
/// plays what there was before: the same people walking upright through it. With `lead`
/// (mode `lead`) a mother and her daughter and a father and his son cross hand in hand
/// instead (`LEAD_ONLY`, `LEAD_FILM`). With `asked` too (mode `families`) the people are asked
/// for by height alone, as the town asks (no model named): the children at 1.3 and 1.18 m,
/// and a few more watching from the bank with no height asked. With `ride` too (mode
/// `shoulders`) the father carries his son across on his shoulders; `SHOULDERS_OFF=1` has
/// them hand in hand as before (`SHOULDERS_ONLY`, `SHOULDERS_FILM`). With `piggy` too (mode
/// `piggyback`) the mother carries her daughter across on her back as well; `PIGGYBACK_OFF=1`
/// has those two hand in hand as before (`PIGGYBACK_ONLY`, `PIGGYBACK_FILM`). With `hip` too
/// (mode `hip`) the daughter is smaller (1 m) and carried on her mother's hip instead
/// (`HIP_OFF`, `HIP_ONLY`, `HIP_FILM`).
#[allow(clippy::too_many_arguments)]
fn ford(
    models: &std::path::Path,
    out: &std::path::Path,
    width: u32,
    height: u32,
    lead: bool,
    asked: bool,
    ride: bool,
    piggy: bool,
    hip: bool,
) {
    use engine_anim::build::humanoid::{
        CHILD_LIFT_FROM, CHILD_ON_SHOULDERS, HOLD_HANDS, LIFT_CHILD, LIFT_CHILD_SECS, LIFTED_UP,
        ON_SHOULDERS, SET_DOWN, SET_DOWN_CHILD, WADE, WAIST_DEEP, lift_root, ride_root,
        set_down_root,
    };
    use engine_anim::build::humanoid::{
        CHILD_ON_BACK, CLIMB_FROM, CLIMB_ON_BACK, LET_DOWN_RIDER, ON_CARRIER_BACK,
        PIGGYBACK_ON_SECS, SLIDE_OFF_BACK, STOOP_FOR_RIDER, back_root, climb_root, slide_off_root,
    };
    use engine_anim::build::humanoid::{
        CHILD_ON_HIP, HIP_FACING, ON_CARRIER_HIP, PICK_UP_CHILD, PICK_UP_FROM, PICK_UP_SECS,
        PICKED_UP, PUT_DOWN_CHILD, PUT_DOWN_FROM_HIP, hip_root, off_hip_root, pick_up_root,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let mode = if hip {
        "HIP"
    } else if piggy {
        "PIGGYBACK"
    } else if ride {
        "SHOULDERS"
    } else if lead {
        "LEAD"
    } else {
        "FORD"
    };
    let off = std::env::var(format!("{mode}_OFF")).is_ok();
    // Without the ride they wade hand in hand; the ford's own before doesn't wade.
    // With the piggyback the father always rides his son; the mother's carry is what changes.
    let (before, riding, piggy_on) = if piggy {
        (false, true, !off)
    } else if ride {
        (false, !off, false)
    } else {
        (off, false, false)
    };
    let film = std::env::var(format!("{mode}_FILM")).is_ok();
    let only = std::env::var(format!("{mode}_ONLY")).ok();
    let mut s = stage(width, height);
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 18_000.0;
            l.color = [1.0, 0.94, 0.84];
            *t = Transform::default().looking_at(DVec3::new(0.45, -0.6, -0.65), Vec3::Y);
        }
    }
    let people = merry_people(models);
    // The banks' tops well above the stage's own ground; the river between them runs along
    // z, its bed sinking to the deepest in the middle, the surface a little under the banks.
    let top = 3.0;
    let half = 4.5;
    let surface = top - 0.04;
    let bed = |x: f64| {
        let u = (1.0 - (x / half).powi(2)).max(0.0);
        top - 0.98 * u.powf(0.7)
    };
    let strip = 0.25;
    let mut ground = vec![
        (
            [16.0, top as f32, 40.0],
            DVec3::new(-half - 8.0, top * 0.5, 0.0),
            0x6e6a3e,
        ),
        (
            [16.0, top as f32, 40.0],
            DVec3::new(half + 8.0, top * 0.5, 0.0),
            0x6e6a3e,
        ),
    ];
    let n = (2.0 * half / strip).round() as usize;
    for i in 0..n {
        let x = -half + (i as f64 + 0.5) * strip;
        let y = bed(x);
        let shade = 0x686250;
        ground.push((
            [strip as f32, y as f32, 40.0],
            DVec3::new(x, y * 0.5, 0.0),
            shade,
        ));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, true, &ground);
    let solid = |s: &mut Stage, shape: Shape, m: StandardMaterial, at: DVec3, r: Quat| {
        let t = Transform::from_translation(at).with_rotation(r);
        s.app
            .world
            .spawn((t, GlobalTransform::from(t), MeshRenderer::new(shape, m)))
            .id()
    };
    solid(
        &mut s,
        Shape::Cuboid {
            size: [2.0 * half as f32, 0.02, 40.0],
        },
        StandardMaterial::hex(0x3a6a62)
            .with_roughness(0.05)
            .with_metallic(0.1)
            .with_alpha(0.7),
        DVec3::new(0.0, surface - 0.01, 0.0),
        Quat::IDENTITY,
    );
    // Trees and bushes along both banks, stones at the water's edge, reeds.
    let mut parts = Vec::new();
    for (i, (x, z)) in [
        (-9.0, -6.0),
        (-11.0, 2.0),
        (-8.0, 9.0),
        (-13.0, -12.0),
        (8.5, -7.5),
        (11.0, 1.0),
        (9.0, 8.0),
        (13.0, -14.0),
    ]
    .into_iter()
    .enumerate()
    {
        let h = 5.0 + (i % 3) as f64 * 1.2;
        parts.push((
            [0.45, h as f32, 0.45],
            DVec3::new(x, top + h * 0.5, z),
            0x4a3424,
        ));
        parts.push(([3.0, 3.0, 3.0], DVec3::new(x, top + h - 0.4, z), 0x3a5a2c));
    }
    for i in 0..14 {
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let z = -9.0 + i as f64 * 1.4;
        let s0 = 0.22 + (i % 3) as f32 * 0.08;
        parts.push((
            [s0, s0 * 0.6, s0 * 1.2],
            DVec3::new(side * (half - 0.35), bed(side * (half - 0.35)) + 0.05, z),
            0x7a766c,
        ));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    for i in 0..30 {
        let side = if i % 3 == 0 { 1.0 } else { -1.0 };
        let x = side * (half - 0.15 - (i % 4) as f64 * 0.12);
        let z = 3.5 + (i as f64 * 0.41) % 5.0;
        let h = 0.9 + (i % 5) as f32 * 0.15;
        solid(
            &mut s,
            Shape::Cylinder {
                radius: 0.012,
                height: h,
                segments: 6,
            },
            StandardMaterial::hex(0x6a7a3a).with_roughness(0.8),
            DVec3::new(x, bed(x) + h as f64 * 0.5, z),
            Quat::from_rotation_z(0.07 * ((i % 5) as f32 - 2.0)),
        );
    }
    // (who, start x, z, direction along x, sets off, stops at x for a while (or never), whose
    // hand it holds).
    struct Wader {
        who: usize,
        x: f64,
        z: f64,
        dir: f64,
        go: f64,
        pause: Option<(f64, f64)>,
        with: Option<usize>,
    }
    let pair = |who: usize, x: f64, z: f64, dir: f64, go: f64, with: usize| Wader {
        who,
        x,
        z,
        dir,
        go,
        pause: None,
        with: Some(with),
    };
    // Leading children across: a mother and her daughter one way, a father and his son the
    // other, each child on the grown-up's right.
    let cast = if lead {
        vec![
            pair(0, -8.0, 0.4, 1.0, 0.3, 1),
            pair(4, -8.0, 1.02, 1.0, 0.3, 0),
            pair(1, 8.0, -0.9, -1.0, 2.5, 3),
            pair(11, 8.0, -1.52, -1.0, 2.5, 2),
        ]
    } else {
        vec![
            Wader {
                who: 1,
                x: -8.0,
                z: 0.0,
                dir: 1.0,
                go: 0.3,
                pause: None,
                with: None,
            },
            Wader {
                who: 0,
                x: 8.0,
                z: 1.3,
                dir: -1.0,
                go: 1.2,
                pause: None,
                with: None,
            },
            Wader {
                who: 6,
                x: -8.6,
                z: -1.5,
                dir: 1.0,
                go: 4.0,
                pause: None,
                with: None,
            },
            Wader {
                who: 7,
                x: -3.3,
                z: 3.0,
                dir: 1.0,
                go: 0.0,
                pause: Some((-3.3, 9.0)),
                with: None,
            },
            Wader {
                who: 3,
                x: 8.4,
                z: -3.2,
                dir: -1.0,
                go: 6.0,
                pause: None,
                with: None,
            },
        ]
    };
    let mut cast_e = Vec::new();
    for (n, w) in cast.iter().enumerate() {
        let (path, h) = &people[w.who];
        // Asked by height alone, the children a little smaller than the models.
        let request = if asked {
            let h = match w.who {
                4 if hip => 1.0,
                4 => 1.3,
                11 => 1.18,
                _ => *h,
            };
            // (The daughter's seed picks the girl.)
            let seed = 9900 + n as u64 + u64::from(w.who == 4);
            BodyRequest::human(seed).with_height(h)
        } else {
            BodyRequest::human(9900 + n as u64)
                .with_model(path.clone())
                .with_height(*h)
        };
        let e = s.person(DVec3::new(w.x, bed(w.x), w.z), request);
        s.app.world.get_mut::<Transform>(e).unwrap().rotation =
            Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 * w.dir as f32);
        cast_e.push(e);
    }
    // Watching from the bank: whoever the town would get with no height asked, and a small
    // child.
    if asked {
        for (n, (z, h)) in [
            (3.2, None),
            (3.9, None),
            (4.6, Some(1.12)),
            (5.3, None),
            (6.1, None),
            (2.5, None),
        ]
        .into_iter()
        .enumerate()
        {
            let mut request = BodyRequest::human(9960 + n as u64 * 7);
            request.height = h;
            let x = -6.4 - (n % 2) as f64 * 0.5;
            let e = s.person(DVec3::new(x, top, z), request);
            s.app.world.get_mut::<Transform>(e).unwrap().rotation =
                Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 + 0.3 * (n as f32 - 2.5) * 0.2);
        }
    }
    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    // Slower the deeper: a stroll on the bank, half a meter a second at the waist (the town
    // slows its waders the same way).
    let pace = |wade: f64| 1.35 - (1.35 - 0.5) * (wade / WAIST_DEEP as f64).clamp(0.0, 1.0);
    let mut xs: Vec<f64> = cast.iter().map(|w| w.x).collect();
    let last = if riding { 24.5 } else { 21.0 };
    // The ride: the father lifts his son at LIFT_AT, sets off when he is up, and sets him
    // down a little after reaching the far bank at STOP_X.
    const LIFT_AT: f64 = 0.8;
    const STOP_X: f64 = -5.2;
    let lift_secs = LIFT_CHILD_SECS as f64;
    let mut arrived: Option<f64> = None;
    // The piggyback: the daughter climbs on at PIGGY_AT, the mother sets off once she is up
    // and lets her down a little after reaching the far bank.
    const PIGGY_AT: f64 = 0.5;
    let piggy_secs = if hip { PICK_UP_SECS } else { PIGGYBACK_ON_SECS } as f64;
    let mut landed: Option<f64> = None;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    // (still, who, when it gets to x along its way, eye and target offsets in its frame:
    // ahead, left, up).
    let stills = if lead {
        vec![
            ("behind", 0, -6.4, [-2.4, -0.3, 1.4], [0.0, -0.3, 0.7]),
            ("bank", 0, -5.0, [2.8, -0.3, 1.3], [0.0, -0.3, 0.8]),
            ("in", 0, -3.4, [2.4, -2.6, 1.5], [0.0, -0.3, 0.9]),
            ("deep", 0, -0.6, [-2.4, -0.3, 1.9], [0.0, -0.3, 1.1]),
            ("deep_front", 2, 0.8, [3.0, 1.0, 1.7], [0.0, 0.3, 1.0]),
            ("boy", 2, -1.8, [1.0, 3.2, 1.6], [0.0, 0.3, 0.9]),
            ("out", 0, 3.8, [2.2, -2.4, 1.3], [0.0, -0.3, 0.8]),
            ("ride", 2, 2.6, [2.4, 1.2, 2.0], [0.0, 0.0, 1.5]),
            ("ride_bank", 2, 5.6, [2.6, -1.6, 1.8], [0.0, 0.0, 1.5]),
        ]
    } else {
        vec![
            ("knee", 0, -3.0, [2.2, 2.6, 1.3], [0.0, 0.0, 0.5]),
            ("waist", 0, -0.2, [0.8, 3.4, 1.6], [0.0, 0.0, 1.1]),
            ("waist_front", 1, 0.4, [2.8, -0.8, 1.5], [0.0, 0.0, 1.0]),
            ("knee_still", 3, -3.3, [2.4, -1.6, 1.3], [0.0, 0.0, 0.95]),
            ("third", 2, -1.0, [2.6, 1.6, 1.2], [0.0, 0.0, 0.7]),
            ("out", 0, 3.6, [1.8, 2.8, 1.2], [0.0, 0.0, 0.7]),
            ("back", 4, 1.6, [2.6, -2.2, 1.6], [0.0, 0.0, 1.0]),
        ]
    };
    let mut shot = vec![false; stills.len()];
    let wide = (
        DVec3::new(-3.0, top + 2.0, 8.0),
        DVec3::new(0.3, top - 0.2, 0.3),
    );
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let depth = |n: usize, x: f64| {
            ((surface - bed(x)).max(0.0) / people[cast[n].who].1 as f64).min(1.0)
        };
        let was = xs.clone();
        for (n, w) in cast.iter().enumerate() {
            let x = was[n];
            let wade = depth(n, x);
            // On the shoulders: the son rides his father (who comes first in the cast).
            if piggy_on && w.who == 4 {
                let carrier = cast_e[n - 1];
                let (at, turn) = {
                    let t = s.app.world.get::<Transform>(carrier).unwrap();
                    (t.translation, t.rotation)
                };
                let e = cast_e[n];
                let (a, c) = (people[cast[n - 1].who].1, if hip { 1.0 } else { 1.3 });
                let off_at = landed.map(|t| t + 0.6);
                let tick = |when: f64| (t - when).abs() < STEP * 0.5;
                // (carrier's up and down, the child's, the params)
                let (names, params) = if hip {
                    (
                        [PICK_UP_CHILD, PICKED_UP, PUT_DOWN_CHILD, PUT_DOWN_FROM_HIP],
                        [CHILD_ON_HIP, ON_CARRIER_HIP],
                    )
                } else {
                    (
                        [
                            STOOP_FOR_RIDER,
                            CLIMB_ON_BACK,
                            LET_DOWN_RIDER,
                            SLIDE_OFF_BACK,
                        ],
                        [CHILD_ON_BACK, ON_CARRIER_BACK],
                    )
                };
                if tick(PIGGY_AT) {
                    trigger(&mut s, carrier, names[0]);
                    trigger(&mut s, e, names[1]);
                    set(&mut s, e, params[1], 1.0);
                    set(&mut s, carrier, params[0], 1.0);
                }
                if off_at.is_some_and(tick) {
                    trigger(&mut s, carrier, names[2]);
                    trigger(&mut s, e, names[3]);
                }
                let up = ((t - PIGGY_AT) / piggy_secs) as f32;
                let down = off_at.map_or(-1.0, |d| ((t - d) / piggy_secs) as f32);
                let ground = up < 0.0 || down >= 1.0;
                let from = if hip { PICK_UP_FROM } else { CLIMB_FROM } * a / 1.8;
                let root = if down >= 1.0 {
                    set(&mut s, e, params[1], 0.0);
                    set(&mut s, carrier, params[0], 0.0);
                    from
                } else if down >= 0.0 {
                    if hip {
                        off_hip_root(down, a, c)
                    } else {
                        slide_off_root(down, a, c)
                    }
                } else if up < 0.0 {
                    from
                } else if up < 1.0 {
                    if hip {
                        pick_up_root(up, a, c)
                    } else {
                        climb_root(up, a, c)
                    }
                } else if hip {
                    hip_root(a, c)
                } else {
                    back_root(a, c)
                };
                let mut p = at + (turn * root).as_dvec3();
                if ground {
                    p.y = bed(p.x);
                }
                // On the hip it faces in.
                let facing = if hip {
                    turn * Quat::from_rotation_y(HIP_FACING.to_radians())
                } else {
                    turn
                };
                s.app.world.get_mut::<Transform>(e).unwrap().translation = p;
                s.app.world.get_mut::<Transform>(e).unwrap().rotation = facing;
                set(&mut s, e, HOLD_HANDS, 0.0);
                set(&mut s, e, WADE, 0.0);
                set(&mut s, carrier, HOLD_HANDS, 0.0);
                continue;
            }
            let rider = riding && w.who == 11;
            if rider {
                let carrier = cast_e[n - 1];
                let (at, turn) = {
                    let t = s.app.world.get::<Transform>(carrier).unwrap();
                    (t.translation, t.rotation)
                };
                let e = cast_e[n];
                let (a, c) = (1.8, 1.18);
                let down_at = arrived.map(|t| t + 0.6);
                let tick = |when: f64| (t - when).abs() < STEP * 0.5;
                if tick(LIFT_AT) {
                    trigger(&mut s, carrier, LIFT_CHILD);
                    trigger(&mut s, e, LIFTED_UP);
                    set(&mut s, e, ON_SHOULDERS, 1.0);
                    set(&mut s, carrier, CHILD_ON_SHOULDERS, 1.0);
                }
                if down_at.is_some_and(tick) {
                    trigger(&mut s, carrier, SET_DOWN_CHILD);
                    trigger(&mut s, e, SET_DOWN);
                }
                let up = ((t - LIFT_AT) / lift_secs) as f32;
                let down = down_at.map_or(-1.0, |d| ((t - d) / lift_secs) as f32);
                let root = if down >= 1.0 {
                    set(&mut s, e, ON_SHOULDERS, 0.0);
                    set(&mut s, carrier, CHILD_ON_SHOULDERS, 0.0);
                    CHILD_LIFT_FROM * a / 1.8
                } else if down >= 0.0 {
                    set_down_root(down, a, c)
                } else if up < 0.0 {
                    CHILD_LIFT_FROM * a / 1.8
                } else if up < 1.0 {
                    lift_root(up, a, c)
                } else {
                    ride_root(a, c)
                };
                // On the ground (before and after) its feet are on the bank.
                let mut p = at + (turn * root).as_dvec3();
                if !(0.0..1.0).contains(&up) && (up < 0.0 || down >= 1.0) {
                    p.y = bed(p.x);
                }
                s.app.world.get_mut::<Transform>(e).unwrap().translation = p;
                s.app.world.get_mut::<Transform>(e).unwrap().rotation = turn;
                set(&mut s, e, HOLD_HANDS, 0.0);
                set(&mut s, e, WADE, 0.0);
                set(&mut s, carrier, HOLD_HANDS, 0.0);
                continue;
            }
            // A pair goes at the pace of the one deeper in (a carrier at its own).
            let carrying = riding && w.who == 1;
            let piggying = piggy_on && w.who == 0;
            let slowest = match w.with {
                Some(o) if !(carrying || piggying) => pace(wade).min(pace(depth(o, was[o]))),
                _ => pace(wade),
            };
            let held = w.pause.is_some_and(|(_, until)| t < until);
            // A carrier waits for its child to be up, and stops on the far bank.
            let across = x * w.dir >= -STOP_X;
            let held = held
                || (carrying && (t < LIFT_AT + lift_secs + 0.2 || across))
                || (piggying && (t < PIGGY_AT + piggy_secs + 0.2 || across));
            if carrying && across && arrived.is_none() {
                arrived = Some(t);
            }
            if piggying && across && landed.is_none() {
                landed = Some(t);
            }
            if t >= w.go && !held && f > 0 {
                xs[n] = x + w.dir * slowest * STEP;
            }
            let e = cast_e[n];
            let x = xs[n];
            s.app.world.get_mut::<Transform>(e).unwrap().translation = DVec3::new(x, bed(x), w.z);
            if !before {
                set(&mut s, e, WADE, wade as f32);
            }
            if lead && !(carrying || piggying) {
                set(&mut s, e, HOLD_HANDS, 1.0);
            }
        }
        // They are on their marks when the scene opens.
        if f == 0 {
            for _ in 0..120 {
                s.app.update();
            }
        }
        s.app.update();
        if film {
            if f % 2 == 0 {
                let name = if lead { "lead" } else { "ford" };
                // The ride follows the father from his son's side, ahead of them.
                let (eye, target) = if riding {
                    // (The piggyback follows the mother.)
                    let k = if piggy { 0 } else { 2 };
                    let p = DVec3::new(xs[k], top.min(bed(xs[k]) + 0.6), cast[k].z);
                    let (ahead, left) = (DVec3::X * cast[k].dir, DVec3::NEG_Z * cast[k].dir);
                    (
                        p + ahead * 3.2 - left * 2.4 + DVec3::Y * 1.9,
                        p + ahead * 0.3 + DVec3::Y * 1.2,
                    )
                } else {
                    wide
                };
                s.shoot(&out.join(format!("{name}_{:03}.png", f / 2)), eye, target);
            }
            continue;
        }
        let mut wanted: Vec<(String, DVec3, DVec3)> = Vec::new();
        if f == (7.0 / STEP).round() as usize {
            wanted.push((if lead { "lead" } else { "ford" }.into(), wide.0, wide.1));
        }
        // Getting on and off, from behind the mother and from her side (her left for the hip).
        if piggy {
            let mother = 0;
            let p = DVec3::new(xs[mother], bed(xs[mother]), cast[mother].z);
            let dir = cast[mother].dir;
            let (ahead, left) = (DVec3::X * dir, DVec3::NEG_Z * dir);
            let o = |v: [f64; 3]| p + ahead * v[0] + left * v[1] + DVec3::Y * v[2];
            let mut at = if hip {
                vec![
                    (
                        "pick_low",
                        PIGGY_AT + 0.3 * piggy_secs,
                        [1.9, 1.5, 1.1],
                        [0.0, 0.25, 0.6],
                    ),
                    (
                        "pick_up",
                        PIGGY_AT + 0.6 * piggy_secs,
                        [1.9, 1.6, 1.3],
                        [0.0, 0.2, 0.9],
                    ),
                    (
                        "on_hip",
                        PIGGY_AT + 1.0 * piggy_secs + 0.15,
                        [1.8, 1.3, 1.5],
                        [0.0, 0.15, 1.05],
                    ),
                    (
                        "hip_back",
                        PIGGY_AT + 1.0 * piggy_secs + 0.6,
                        [-1.9, 1.4, 1.6],
                        [0.0, 0.1, 1.05],
                    ),
                ]
            } else {
                vec![
                    (
                        "climb_low",
                        PIGGY_AT + 0.3 * piggy_secs,
                        [-1.2, 2.2, 1.3],
                        [-0.2, 0.0, 0.9],
                    ),
                    (
                        "climb_up",
                        PIGGY_AT + 0.45 * piggy_secs,
                        [-1.0, 2.3, 1.4],
                        [-0.15, 0.0, 1.0],
                    ),
                    (
                        "climbed",
                        PIGGY_AT + 1.0 * piggy_secs + 0.15,
                        [1.6, 1.9, 1.5],
                        [0.0, 0.0, 1.1],
                    ),
                    (
                        "piggy_back",
                        PIGGY_AT + 1.0 * piggy_secs + 0.6,
                        [-1.9, 1.3, 1.6],
                        [0.0, 0.0, 1.1],
                    ),
                ]
            };
            if let Some(a) = landed.filter(|_| hip) {
                let d = a + 0.6;
                at.push((
                    "put_down",
                    d + 0.55 * piggy_secs,
                    [1.9, 1.6, 1.3],
                    [0.0, 0.2, 0.85],
                ));
                at.push((
                    "down",
                    d + piggy_secs + 0.4,
                    [1.8, 1.8, 1.2],
                    [0.0, 0.25, 0.7],
                ));
            }
            if let Some(a) = landed.filter(|_| !hip) {
                let d = a + 0.6;
                at.push((
                    "slide_off",
                    d + 0.55 * piggy_secs,
                    [-1.0, 2.3, 1.4],
                    [-0.15, 0.0, 0.95],
                ));
                at.push((
                    "off",
                    d + piggy_secs + 0.4,
                    [1.0, 2.4, 1.3],
                    [-0.2, 0.0, 0.85],
                ));
            }
            for (name, when, eye, target) in at {
                if (t - when).abs() < STEP * 0.5 {
                    wanted.push((name.into(), o(eye), o(target)));
                }
            }
        }
        // The lift and the set-down, from the son's side of his father.
        if riding && !piggy {
            let father = 2;
            let p = DVec3::new(xs[father], bed(xs[father]), cast[father].z);
            let dir = cast[father].dir;
            let (ahead, left) = (DVec3::X * dir, DVec3::NEG_Z * dir);
            let o = |v: [f64; 3]| p + ahead * v[0] + left * v[1] + DVec3::Y * v[2];
            let mut at = vec![
                (
                    "lift_low",
                    LIFT_AT + 0.33 * lift_secs,
                    [2.2, -1.4, 1.3],
                    [0.2, 0.0, 1.0],
                ),
                (
                    "lift_high",
                    LIFT_AT + 0.7 * lift_secs,
                    [2.4, -1.6, 1.6],
                    [0.1, 0.0, 1.5],
                ),
                (
                    "lifted",
                    LIFT_AT + 1.0 * lift_secs + 0.1,
                    [2.2, 1.4, 1.7],
                    [0.0, 0.0, 1.5],
                ),
            ];
            if let Some(a) = arrived {
                let d = a + 0.6;
                at.push((
                    "set_down",
                    d + 0.45 * lift_secs,
                    [2.2, -1.6, 1.6],
                    [0.1, 0.0, 1.3],
                ));
                at.push((
                    "down",
                    d + lift_secs + 0.4,
                    [2.4, -1.4, 1.2],
                    [0.2, 0.0, 0.8],
                ));
            }
            for (name, when, eye, target) in at {
                if (t - when).abs() < STEP * 0.5 {
                    wanted.push((name.into(), o(eye), o(target)));
                }
            }
        }
        if asked && f == (1.5 / STEP).round() as usize {
            wanted.push((
                "watchers".into(),
                DVec3::new(-3.4, top + 1.3, 4.6),
                DVec3::new(-6.6, top + 0.95, 4.3),
            ));
        }
        for (i, &(name, who, at, eye, target)) in stills.iter().enumerate() {
            let w = &cast[who];
            let reached = if name == "knee_still" {
                t >= 4.5
            } else {
                (xs[who] - at) * w.dir >= 0.0
            };
            if shot[i] || !reached {
                continue;
            }
            shot[i] = true;
            let p = DVec3::new(xs[who], bed(xs[who]), w.z);
            // Its frame: ahead along its way, left of that, up.
            let (ahead, left) = (DVec3::X * w.dir, DVec3::NEG_Z * w.dir);
            let at = |o: [f64; 3]| p + ahead * o[0] + left * o[1] + DVec3::Y * o[2];
            wanted.push((name.into(), at(eye), at(target)));
        }
        for (name, eye, target) in wanted {
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A stream of a summer noon: a man walks up to its bank, kneels and drinks from his cupped
/// hands, then splashes his face and gets up; a woman kneeling a little upstream splashes
/// hers, and a girl on the far bank drinks. The game's part: `kneel_water` raised at the edge,
/// `drink_from_hands` and `splash_face` fired while down. `STREAM_OFF=1` plays what there was
/// before: the same three standing at the water (`STREAM_ONLY`, `STREAM_FILM`).
fn stream(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{DRINK_FROM_HANDS, KNEEL_WATER, SPLASH_FACE};
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("STREAM_OFF").is_ok();
    let film = std::env::var("STREAM_FILM").is_ok();
    let only = std::env::var("STREAM_ONLY").ok();
    let mut s = stage(width, height);
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 22_000.0;
            l.color = [1.0, 0.95, 0.86];
            *t = Transform::default().looking_at(DVec3::new(0.35, -0.75, -0.55), Vec3::Y);
        }
    }
    let people = merry_people(models);
    // The banks' tops well above the stage's own ground, the stream between them along z,
    // its surface a hand's depth under the grass.
    let top = 3.0;
    let half = 1.1;
    let surface = top - 0.03;
    let bed = top - 0.42;
    let grass = 0x5e6a34;
    let mut ground = vec![
        (
            [20.0, top as f32, 40.0],
            DVec3::new(-half - 10.0, top * 0.5, 0.0),
            grass,
        ),
        (
            [20.0, top as f32, 40.0],
            DVec3::new(half + 10.0, top * 0.5, 0.0),
            grass,
        ),
        (
            [2.0 * half as f32, bed as f32, 40.0],
            DVec3::new(0.0, bed * 0.5, 0.0),
            0x5a5244,
        ),
    ];
    // Earth showing at the cut of each bank.
    for side in [-1.0, 1.0] {
        ground.push((
            [0.06, 0.4, 40.0],
            DVec3::new(side * (half - 0.03), top - 0.2, 0.0),
            0x4e4030,
        ));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, true, &ground);
    let solid = |s: &mut Stage, shape: Shape, m: StandardMaterial, at: DVec3, r: Quat| {
        let t = Transform::from_translation(at).with_rotation(r);
        s.app
            .world
            .spawn((t, GlobalTransform::from(t), MeshRenderer::new(shape, m)))
            .id()
    };
    solid(
        &mut s,
        Shape::Cuboid {
            size: [2.0 * half as f32 - 0.1, 0.02, 40.0],
        },
        StandardMaterial::hex(0x3c6c66)
            .with_roughness(0.04)
            .with_metallic(0.1)
            .with_alpha(0.72),
        DVec3::new(0.0, surface - 0.01, 0.0),
        Quat::IDENTITY,
    );
    // Willows and alders back from both banks, stones in the bed and at the edges, reeds.
    let mut parts = Vec::new();
    for (i, (x, z)) in [
        (-5.5, -6.0),
        (-7.0, 1.5),
        (-4.8, 8.0),
        (-9.0, -12.0),
        (5.0, -4.5),
        (7.5, 3.0),
        (5.5, 9.5),
        (9.5, -11.0),
    ]
    .into_iter()
    .enumerate()
    {
        let h = 4.5 + (i % 3) as f64 * 1.1;
        parts.push((
            [0.42, h as f32, 0.42],
            DVec3::new(x, top + h * 0.5, z),
            0x4a3a28,
        ));
        parts.push(([3.2, 2.6, 3.2], DVec3::new(x, top + h - 0.3, z), 0x40602e));
    }
    for i in 0..22 {
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let z = -10.0 + i as f64 * 0.97;
        let s0 = 0.16 + (i % 4) as f32 * 0.06;
        let x = side * (half - 0.12 - (i % 3) as f64 * 0.25);
        parts.push((
            [s0 * 1.2, s0 * 0.7, s0],
            DVec3::new(x, bed + s0 as f64 * 0.3, z),
            0x7a766c,
        ));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    for i in 0..36 {
        let side = if i % 3 == 0 { 1.0 } else { -1.0 };
        let x = side * (half + 0.12 + (i % 4) as f64 * 0.1);
        let z = -11.0 + (i as f64 * 0.53) % 6.0 + if i % 2 == 0 { 13.0 } else { 0.0 };
        let h = 0.45 + (i % 5) as f32 * 0.1;
        solid(
            &mut s,
            Shape::Cylinder {
                radius: 0.011,
                height: h,
                segments: 6,
            },
            StandardMaterial::hex(0x6a7a3a).with_roughness(0.8),
            DVec3::new(x, top + h as f64 * 0.5, z),
            Quat::from_rotation_z(0.08 * ((i % 5) as f32 - 2.0)),
        );
    }
    // (who, where it kneels, which bank (−1 left, facing +x), walks in from x, raises
    // `kneel_water` at, drinks at, splashes at, gets up at).
    struct Kneeler {
        who: usize,
        x: f64,
        z: f64,
        side: f64,
        from: f64,
        kneel: f64,
        drinks: &'static [f64],
        splashes: &'static [f64],
        up: f64,
    }
    let cast = [
        Kneeler {
            who: 1,
            x: -1.3,
            z: 0.0,
            side: -1.0,
            from: -5.0,
            kneel: 3.4,
            drinks: &[6.0],
            splashes: &[10.8],
            up: 15.4,
        },
        Kneeler {
            who: 0,
            x: -1.3,
            z: -2.4,
            side: -1.0,
            from: -1.3,
            kneel: 0.0,
            drinks: &[9.6],
            splashes: &[1.2, 5.4],
            up: 99.0,
        },
        Kneeler {
            who: 4,
            x: 1.22,
            z: -0.9,
            side: 1.0,
            from: 1.22,
            kneel: 0.0,
            drinks: &[2.0, 7.0],
            splashes: &[12.0],
            up: 99.0,
        },
    ];
    let mut cast_e = Vec::new();
    for (n, k) in cast.iter().enumerate() {
        let (path, h) = &people[k.who];
        let e = s.person(
            DVec3::new(k.from, top, k.z),
            BodyRequest::human(9950 + n as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        // Facing the water: −Z turned to +x on the left bank, to −x on the right.
        s.app.world.get_mut::<Transform>(e).unwrap().rotation =
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 * k.side as f32);
        cast_e.push(e);
    }
    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let mut xs: Vec<f64> = cast.iter().map(|k| k.from).collect();
    let last = 17.5;
    // (still, who, at s, eye and target offsets in its frame: toward the water, left, up).
    let stills = [
        ("kneeling", 0, 4.55, [0.6, 3.0, 1.0], [0.1, 0.0, 0.6]),
        ("scoop", 0, 7.0, [1.5, 1.3, 0.75], [0.25, 0.0, 0.35]),
        ("drink", 0, 8.45, [0.9, 1.6, 0.95], [0.1, 0.0, 0.75]),
        ("splash", 1, 6.85, [1.3, -1.1, 1.0], [0.05, 0.0, 0.8]),
        ("girl", 2, 4.4, [1.4, -1.0, 0.75], [0.05, 0.0, 0.55]),
        ("face", 0, 13.35, [1.2, 0.9, 1.0], [0.05, 0.0, 0.8]),
        ("up", 0, 16.2, [0.6, 2.6, 1.1], [0.0, 0.0, 0.85]),
    ];
    let mut shot = [false; 7];
    let wide = (
        DVec3::new(-3.4, top + 1.3, 3.4),
        DVec3::new(0.0, top + 0.35, -1.2),
    );
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let at = |when: f64| (t - when).abs() < STEP * 0.5;
        for (n, k) in cast.iter().enumerate() {
            let e = cast_e[n];
            // Walking up to the edge.
            if xs[n] < k.x && f > 0 {
                xs[n] = (xs[n] + 1.2 * STEP).min(k.x);
            }
            s.app.world.get_mut::<Transform>(e).unwrap().translation = DVec3::new(xs[n], top, k.z);
            if before {
                continue;
            }
            let down = t >= k.kneel && t < k.up;
            set(&mut s, e, KNEEL_WATER, if down { 1.0 } else { 0.0 });
            if k.drinks.iter().any(|&w| at(w)) {
                trigger(&mut s, e, DRINK_FROM_HANDS);
            }
            if k.splashes.iter().any(|&w| at(w)) {
                trigger(&mut s, e, SPLASH_FACE);
            }
        }
        // They are on their marks (and the two already at the water down) when it opens.
        if f == 0 {
            for _ in 0..150 {
                s.app.update();
            }
        }
        s.app.update();
        if film {
            if f % 2 == 0 {
                s.shoot(
                    &out.join(format!("stream_{:03}.png", f / 2)),
                    wide.0,
                    wide.1,
                );
            }
            continue;
        }
        let mut wanted: Vec<(String, DVec3, DVec3)> = Vec::new();
        if at(8.4) {
            wanted.push(("stream".into(), wide.0, wide.1));
        }
        for (i, &(name, who, when, eye, target)) in stills.iter().enumerate() {
            if shot[i] || t < when {
                continue;
            }
            shot[i] = true;
            let k = &cast[who];
            let p = DVec3::new(xs[who], top, k.z);
            // Its frame: toward the water, left of that, up.
            let (ahead, left) = (DVec3::X * -k.side, DVec3::NEG_Z * -k.side);
            let o = |v: [f64; 3]| p + ahead * v[0] + left * v[1] + DVec3::Y * v[2];
            wanted.push((name.into(), o(eye), o(target)));
        }
        for (name, eye, target) in wanted {
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A village green of an afternoon: a father swings his son round by the hands and a mother
/// her daughter, each spinning on the spot, the child skipping round at first and then off
/// its feet and flying out as the spin quickens, then slowing and set down again; a few
/// watch. The people are asked for by height, as the town asks. `SWING_OFF=1` plays what
/// there was before: the grown-ups turning on the spot and the children carried round them
/// standing (`SWING_ONLY`, `SWING_FILM`). With `seesaw` (mode `seesaw`) two more children
/// play on a seesaw in front; `SEESAW_OFF=1` has them standing by it as it tilts, as before
/// (`SEESAW_ONLY`, `SEESAW_FILM`).
fn swing(out: &std::path::Path, width: u32, height: u32, seesaw: bool) {
    use engine_anim::build::humanoid::{
        ON_SEESAW, SEESAW_HALF, SEESAW_PIVOT_HEIGHT, SEESAW_PLANK, SEESAW_SEAT, SWING_SPEED,
        SWINGING_CHILD, SWUNG, SWUNG_FACING, seesaw_root, seesaw_tilt, swing_rate, swung_root,
    };
    std::fs::create_dir_all(out).expect("output directory");
    let mode = if seesaw { "SEESAW" } else { "SWING" };
    let off = std::env::var(format!("{mode}_OFF")).is_ok();
    // With the seesaw the swings always play; its children are what changes.
    let (before, playing) = if seesaw { (false, !off) } else { (off, false) };
    let film = std::env::var(format!("{mode}_FILM")).is_ok();
    let only = std::env::var(format!("{mode}_ONLY")).ok();
    let mut s = stage(width, height);
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 21_000.0;
            l.color = [1.0, 0.94, 0.84];
            *t = Transform::default().looking_at(DVec3::new(0.5, -0.62, -0.6), Vec3::Y);
        }
    }
    // The green, trees round it, a bench and a well.
    let mut parts = vec![([60.0, 0.02, 60.0], DVec3::new(0.0, 0.0, 0.0), 0x4a5628)];
    for (i, (x, z)) in [
        (-8.0, -7.0),
        (-10.0, 2.0),
        (-6.5, 9.0),
        (7.5, -8.5),
        (10.0, 0.5),
        (6.0, 8.0),
        (0.5, -11.0),
        (-2.0, 12.0),
    ]
    .into_iter()
    .enumerate()
    {
        let h = 4.2 + (i % 3) as f64 * 1.0;
        parts.push(([0.4, h as f32, 0.4], DVec3::new(x, h * 0.5, z), 0x4a3a28));
        parts.push(([3.4, 2.8, 3.4], DVec3::new(x, h - 0.2, z), 0x3e5e2c));
    }
    // A bench (seat, legs) and a well's stone ring.
    parts.push(([1.8, 0.06, 0.42], DVec3::new(-1.0, 0.45, 4.2), 0x6a4a2e));
    for x in [-1.75, -0.25] {
        parts.push(([0.08, 0.44, 0.38], DVec3::new(x, 0.22, 4.2), 0x5a3e26));
    }
    parts.push(([1.3, 0.7, 1.3], DVec3::new(4.6, 0.35, 3.6), 0x8a8478));
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // (grown-up's height, child's, where the grown-up stands, faces at the start (yaw), starts
    // swinging at, speed up for, holds for, slows for).
    struct Pair {
        grown: f32,
        child: f32,
        at: DVec3,
        yaw: f32,
        go: f64,
        hold: f64,
    }
    let pairs = [
        Pair {
            grown: 1.8,
            child: 1.18,
            at: DVec3::new(-1.6, 0.01, 0.0),
            yaw: 0.6,
            go: 1.0,
            hold: 6.0,
        },
        Pair {
            grown: 1.66,
            child: 1.3,
            at: DVec3::new(2.2, 0.01, -1.4),
            yaw: -0.9,
            go: 2.4,
            hold: 5.0,
        },
    ];
    const UP: f64 = 3.0;
    const DOWN: f64 = 3.0;
    let mut grown_e = Vec::new();
    let mut child_e = Vec::new();
    for (n, p) in pairs.iter().enumerate() {
        let g = s.person(
            p.at,
            BodyRequest::human(9700 + n as u64).with_height(p.grown),
        );
        let c = s.person(
            p.at,
            BodyRequest::human(9711 + n as u64).with_height(p.child),
        );
        grown_e.push(g);
        child_e.push(c);
    }
    // Watching from by the bench.
    for (n, (x, z, h, yaw)) in [
        (-0.6, 4.6, 1.7, 0.2),
        (0.4, 4.4, 1.83, -0.25),
        (-1.5, 3.9, 1.22, 0.05),
    ]
    .into_iter()
    .enumerate()
    {
        let e = s.person(
            DVec3::new(x, 0.01, z),
            BodyRequest::human(9720 + n as u64).with_height(h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
    }
    // The seesaw in front: its foot, the plank and its two handles (turned each frame), and
    // a child at each end facing the pivot.
    let pivot = DVec3::new(0.6, 0.01, -4.0);
    let mut plank = Vec::new();
    let mut riders = Vec::new();
    if seesaw {
        boxes(
            &mut s,
            pivot,
            0.0,
            false,
            &[
                (
                    [0.34, SEESAW_PIVOT_HEIGHT - 0.03, 0.34],
                    DVec3::new(0.0, (SEESAW_PIVOT_HEIGHT as f64 - 0.03) * 0.5, 0.0),
                    0x5a4630,
                ),
                (
                    [0.12, 0.12, 0.5],
                    DVec3::new(0.0, SEESAW_PIVOT_HEIGHT as f64 - 0.06, 0.0),
                    0x3a3a3a,
                ),
            ],
        );
        let wood = StandardMaterial::hex(0x8a6a44).with_roughness(0.8);
        let handle = (SEESAW_SEAT - 0.24) as f64;
        // (size, where on the plank: along, up)
        let pieces = [
            ([2.0 * SEESAW_HALF, SEESAW_PLANK, 0.26], (0.0, 0.0)),
            ([0.04, 0.36, 0.04], (-handle, 0.21)),
            ([0.04, 0.04, 0.3], (-handle, 0.39)),
            ([0.04, 0.36, 0.04], (handle, 0.21)),
            ([0.04, 0.04, 0.3], (handle, 0.39)),
        ];
        for (size, along) in pieces {
            let e = s
                .app
                .world
                .spawn((
                    Transform::from_translation(pivot),
                    GlobalTransform::default(),
                    MeshRenderer::new(Shape::Cuboid { size }, wood),
                ))
                .id();
            plank.push((e, along));
        }
        for (n, (end_b, h)) in [(false, 1.25), (true, 1.2)].into_iter().enumerate() {
            let root = pivot + seesaw_root(end_b).as_dvec3();
            let e = s.person(root, BodyRequest::human(9730 + n as u64).with_height(h));
            let yaw = if end_b { 1.0 } else { -1.0 } * std::f32::consts::FRAC_PI_2;
            s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
            riders.push(e);
        }
    }
    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    // The children get on the seesaw at GET_ON and off at GET_OFF.
    const GET_ON: f64 = 0.5;
    const GET_OFF: f64 = 14.0;
    let speed_at = |p: &Pair, t: f64| -> f32 {
        let u = if t < p.go {
            0.0
        } else if t < p.go + UP {
            (t - p.go) / UP
        } else if t < p.go + UP + p.hold {
            1.0
        } else {
            1.0 - (t - p.go - UP - p.hold) / DOWN
        };
        let u = u.clamp(0.0, 1.0) as f32;
        u * u * (3.0 - 2.0 * u)
    };
    let mut yaws: Vec<f32> = pairs.iter().map(|p| p.yaw).collect();
    let last = 16.0;
    // (still, pair, at s, eye and target, from the pair's spot).
    let stills = if seesaw {
        vec![
            ("seesaw", 2, 2.0, [0.6, 1.4, -3.6], [0.0, 0.5, 0.0]),
            ("seesaw_low", 2, 6.1, [1.2, 0.7, -2.6], [-0.6, 0.45, 0.0]),
            ("seesaw_side", 2, 5.6, [2.8, 1.0, -2.6], [0.0, 0.5, 0.0]),
            ("seesaw_top", 2, 7.5, [-2.4, 1.2, -2.2], [-0.4, 0.6, 0.0]),
            ("seesaw_green", 2, 8.4, [-1.2, 1.6, -4.4], [0.3, 0.8, 4.0]),
        ]
    } else {
        vec![
            ("slow", 0, 2.4, [2.6, 1.3, 2.6], [0.0, 0.8, 0.0]),
            ("lifting", 0, 3.3, [2.8, 1.2, 2.4], [0.0, 0.9, 0.0]),
            ("flying", 0, 6.0, [3.0, 1.1, 2.2], [0.0, 1.0, 0.0]),
            ("flying_low", 0, 7.3, [2.4, 0.5, 2.6], [0.0, 1.1, 0.0]),
            ("mother", 1, 8.1, [-2.6, 1.3, 2.6], [0.0, 0.95, 0.0]),
            ("slowing", 0, 11.4, [2.6, 1.3, 2.6], [0.0, 0.85, 0.0]),
            ("down", 0, 14.2, [2.4, 1.4, 2.4], [0.0, 0.85, 0.0]),
        ]
    };
    let mut shot = vec![false; stills.len()];
    let wide = (DVec3::new(0.2, 2.2, -8.0), DVec3::new(0.3, 0.8, 0.8));
    let frames = (last / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        for (n, p) in pairs.iter().enumerate() {
            let speed = speed_at(p, t);
            let on = t >= p.go - 0.3 && t < p.go + UP + p.hold + DOWN + 0.3;
            yaws[n] += swing_rate(speed) * STEP as f32;
            let turn = Quat::from_rotation_y(yaws[n]);
            let (g, c) = (grown_e[n], child_e[n]);
            s.app.world.get_mut::<Transform>(g).unwrap().translation = p.at;
            s.app.world.get_mut::<Transform>(g).unwrap().rotation = turn;
            let root = p.at + (turn * swung_root(p.grown, p.child)).as_dvec3();
            s.app.world.get_mut::<Transform>(c).unwrap().translation = root;
            s.app.world.get_mut::<Transform>(c).unwrap().rotation =
                turn * Quat::from_rotation_y(SWUNG_FACING.to_radians());
            if before {
                continue;
            }
            for e in [g, c] {
                set(&mut s, e, SWING_SPEED, speed);
            }
            set(&mut s, g, SWINGING_CHILD, if on { 1.0 } else { 0.0 });
            set(&mut s, c, SWUNG, if on { 1.0 } else { 0.0 });
        }
        // The seesaw tilts from when they get on, and comes to rest when they get off.
        if seesaw {
            let since = (t - GET_ON).max(0.0) as f32;
            let tilt = if t < GET_OFF {
                seesaw_tilt(since)
            } else {
                seesaw_tilt((GET_OFF - GET_ON) as f32)
            };
            let r = Quat::from_rotation_z(tilt);
            for &(e, (along, up)) in &plank {
                let p = pivot
                    + DVec3::Y * SEESAW_PIVOT_HEIGHT as f64
                    + (r * Vec3::new(along as f32, up as f32, 0.0)).as_dvec3();
                *s.app.world.get_mut::<Transform>(e).unwrap() =
                    Transform::from_translation(p).with_rotation(r);
            }
            let on = playing && (GET_ON..GET_OFF).contains(&t);
            for (n, &e) in riders.iter().enumerate() {
                set(&mut s, e, ON_SEESAW, if on { 1.0 + n as f32 } else { 0.0 });
            }
        }
        // They are on their marks when it opens.
        if f == 0 {
            for _ in 0..120 {
                s.app.update();
            }
        }
        s.app.update();
        if film {
            if f % 2 == 0 {
                let (eye, target) = if seesaw {
                    (
                        pivot + DVec3::new(-1.4, 1.5, -4.6),
                        pivot + DVec3::new(0.2, 0.6, 2.0),
                    )
                } else {
                    wide
                };
                s.shoot(&out.join(format!("swing_{:03}.png", f / 2)), eye, target);
            }
            continue;
        }
        let mut wanted: Vec<(String, DVec3, DVec3)> = Vec::new();
        if (t - 7.0).abs() < STEP * 0.5 {
            wanted.push(("green".into(), wide.0, wide.1));
        }
        for (i, &(name, n, when, eye, target)) in stills.iter().enumerate() {
            if shot[i] || t < when {
                continue;
            }
            shot[i] = true;
            let at = if n == 2 { pivot } else { pairs[n].at };
            let o = |v: [f64; 3]| at + DVec3::new(v[0], v[1], v[2]);
            wanted.push((name.into(), o(eye), o(target)));
        }
        for (name, eye, target) in wanted {
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A beggar by a church door of a morning, sitting cross-legged on the cobbles: a woman
/// walking by stops, he holds his cupped hands up to her, she drops a coin in them and he
/// blesses her; a man stops after her, is asked and shakes his head. `ALMS_OFF=1` plays what
/// there was before: the beggar sits still while they stop, the coin dropped by him.
fn alms(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::BoneAttachment;
    use engine_anim::build::humanoid::{
        ALMS_AT, BEG_SEATED, BLESS_SEATED, COIN_LET_GO, GROUND_POSE, NOD_YES, SHAKE_HEAD,
        SIT_GROUND,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("ALMS_OFF").is_ok();
    let film = std::env::var("ALMS_FILM").is_ok();
    let only = std::env::var("ALMS_ONLY").ok();
    let pi = std::f32::consts::PI;
    let hidden = DVec3::new(0.0, -5.0, 0.0);
    let mut s = stage(width, height);
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 30_000.0;
            l.color = [1.0, 0.93, 0.82];
            *t = Transform::default().looking_at(DVec3::new(-0.55, -0.5, -0.65), Vec3::Y);
        }
    }
    let people = merry_people(models);
    // The square's cobbles, their top at 0 (a seated body's crossed ankles lie on it).
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 40.0], DVec3::new(0.0, -0.02, 0.0), 0x7d756a)],
    );
    // The church front: pale stone, a deep arched doorway with oak doors, two windows, a
    // buttress either side; the houses of the square off to the left.
    let stone = 0xb9ae98;
    let mut parts = vec![
        ([16.0, 10.0, 1.0], DVec3::new(0.0, 5.0, -2.1), stone),
        ([0.7, 6.0, 0.9], DVec3::new(-2.6, 3.0, -1.2), 0xa99e88),
        ([0.7, 6.0, 0.9], DVec3::new(2.9, 3.0, -1.2), 0xa99e88),
        ([0.38, 3.3, 0.5], DVec3::new(-1.08, 1.65, -1.38), 0xa39882),
        ([0.38, 3.3, 0.5], DVec3::new(1.08, 1.65, -1.38), 0xa39882),
        ([2.6, 0.45, 0.5], DVec3::new(0.0, 3.5, -1.38), 0xa39882),
        ([1.8, 0.7, 0.2], DVec3::new(0.0, 3.0, -1.55), 0x8e846f),
        ([0.86, 2.7, 0.1], DVec3::new(-0.44, 1.35, -1.6), 0x4a3220),
        ([0.86, 2.7, 0.1], DVec3::new(0.44, 1.35, -1.6), 0x45301e),
        ([0.05, 0.05, 0.05], DVec3::new(0.08, 1.2, -1.53), 0x2a2622),
        ([2.4, 0.16, 1.2], DVec3::new(0.0, 0.08, -1.0), 0x9a9080),
        ([0.9, 2.2, 0.1], DVec3::new(-4.4, 4.6, -1.58), 0x2c3440),
        ([0.9, 2.2, 0.1], DVec3::new(4.6, 4.6, -1.58), 0x2c3440),
        ([1.0, 0.3, 0.3], DVec3::new(-4.4, 3.45, -1.5), 0xa39882),
        ([1.0, 0.3, 0.3], DVec3::new(4.6, 3.45, -1.5), 0xa39882),
        ([0.4, 0.06, 0.4], DVec3::new(1.95, 0.03, -1.05), 0x6a5a48),
        ([6.0, 7.0, 6.0], DVec3::new(-12.0, 3.5, 3.0), 0xc8b89a),
        ([6.0, 8.0, 6.0], DVec3::new(-12.0, 4.0, 9.5), 0xb59a7a),
        ([6.0, 6.5, 6.0], DVec3::new(12.5, 3.25, 6.0), 0xc4a888),
    ];
    for i in 0..9 {
        parts.push((
            [0.08, 0.02, 0.08],
            DVec3::new(-3.0 + i as f64 * 0.8, 0.005, 1.6 - (i % 3) as f64 * 0.7),
            0x6e675d,
        ));
    }
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    let solid = |s: &mut Stage, shape: Shape, m: StandardMaterial, at: DVec3| {
        let t = Transform::from_translation(at);
        s.app
            .world
            .spawn((t, GlobalTransform::from(t), MeshRenderer::new(shape, m)))
            .id()
    };
    // He sits right of the door facing the square; those he asks stand ahead and to his
    // right (the door's side).
    let beggar = DVec3::new(1.8, 0.0, -0.6);
    let facing_him = Quat::from_rotation_y(pi);
    let alms = beggar + (facing_him * ALMS_AT).as_dvec3();
    // His wooden bowl by his left knee.
    let bowl = beggar + DVec3::new(0.42, 0.0, 0.32);
    solid(
        &mut s,
        Shape::Cylinder {
            radius: 0.08,
            height: 0.05,
            segments: 18,
        },
        StandardMaterial::hex(0x6a4a2c).with_roughness(0.8),
        bowl + DVec3::Y * 0.025,
    );
    let (bp, bh) = &people[5];
    let him = s.person(
        beggar,
        BodyRequest::human(9800)
            .with_model(bp.clone())
            .with_height(*bh),
    );
    s.app.world.get_mut::<Transform>(him).unwrap().rotation = facing_him;
    // The two who stop: where each comes from, stands (the giver's let-go over his hands)
    // and goes to.
    let a = 30f64.to_radians();
    let ask = DVec3::new(-a.sin(), 0.0, a.cos());
    let (wp, wh) = &people[0];
    let (mp, mh) = &people[3];
    // Her let-go is half a meter ahead of her and a little right (her frame, scaled).
    let right = DVec3::new(a.cos(), 0.0, a.sin());
    let flat = DVec3::new(alms.x, 0.0, alms.z);
    let k = *wh as f64 / 1.8;
    let her_at = flat + ask * (0.52 * k) - right * (0.08 * k);
    let his_at = flat + ask * 0.78;
    let walkers = [
        (
            wp,
            *wh,
            DVec3::new(-4.8, 0.0, 2.8),
            her_at,
            DVec3::new(5.5, 0.0, 4.2),
        ),
        (
            mp,
            *mh,
            DVec3::new(-5.0, 0.0, 3.4),
            his_at,
            DVec3::new(5.5, 0.0, 3.6),
        ),
    ];
    let mut walker_e = Vec::new();
    for (n, (p, h, from, _, _)) in walkers.iter().enumerate() {
        let e = s.person(
            *from,
            BodyRequest::human(9810 + n as u64)
                .with_model((*p).clone())
                .with_height(*h),
        );
        walker_e.push(e);
    }
    let coin = |s: &mut Stage| {
        solid(
            s,
            Shape::Cylinder {
                radius: 0.012,
                height: 0.003,
                segments: 10,
            },
            StandardMaterial::hex(0xd8b450)
                .with_metallic(1.0)
                .with_roughness(0.3),
            hidden,
        )
    };
    // The coin: in her fist, falling, then in his cupped hands (or in the bowl, before).
    let in_her_fist = coin(&mut s);
    s.app.world.entity_mut(in_her_fist).insert(
        BoneAttachment::new(walker_e[0], "hand_r")
            .with_offset(Vec3::new(0.0, -0.1, 0.0), Quat::from_rotation_x(pi / 2.0))
            .in_fist(),
    );
    let in_his_hand = coin(&mut s);
    s.app.world.entity_mut(in_his_hand).insert(
        BoneAttachment::new(him, "hand_r")
            .with_offset(Vec3::ZERO, Quat::IDENTITY)
            .in_fist(),
    );
    let falling = coin(&mut s);
    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    let heading = |d: DVec3| (-d.x).atan2(-d.z) as f32;
    // (sets off, stands from .. to) for each walker; walking at 1.3 m/s.
    let pace = 1.3;
    let plan = [(0.2, 6.8), (8.6, 14.6)];
    let arrive = |n: usize| plan[n].0 + walkers[n].2.distance(walkers[n].3) / pace;
    let beg = [arrive(0) - 0.9, arrive(1) - 0.9];
    let toss = beg[0] + 1.6 - COIN_LET_GO as f64;
    let out_at = toss + COIN_LET_GO as f64;
    let landed = out_at + 0.22;
    let pocketed = beg[0] + 2.4;
    let bless = beg[0] + 3.0;
    let nod = bless + 0.5;
    let refuse = beg[1] + 1.4;
    let last = plan[1].1 + 3.0;
    let stills: Vec<(&str, f64)> = vec![
        ("door", 1.5),
        ("ask", beg[0] + 1.3),
        ("coin", landed + 0.05),
        ("bless", bless + 1.1),
        ("bless_side", bless + 1.2),
        ("ask2", beg[1] + 1.3),
        ("refused", refuse + 0.45),
    ];
    let frames = (last / STEP).round() as usize;
    let film_from = 0.5;
    let mut let_go: Option<DVec3> = None;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        for (n, &(_, _, from, at, to)) in walkers.iter().enumerate() {
            let (go, leave) = plan[n];
            let reach = arrive(n);
            let toward_him = heading(-ask);
            let (p, yaw) = if t < reach {
                let u = ((t - go) / (reach - go)).clamp(0.0, 1.0);
                let settle = ease((t - reach + 0.6) / 0.6) as f32;
                let walk = heading(at - from);
                (
                    from.lerp(at, u),
                    walk * (1.0 - settle) + toward_him * settle,
                )
            } else if t < leave {
                (at, toward_him)
            } else {
                let away = at.distance(to) / pace;
                let u = ((t - leave) / away).clamp(0.0, 1.0);
                let turn = ease((t - leave) / 0.5) as f32;
                let walk = heading(to - at);
                let mut d = walk - toward_him;
                if d > pi {
                    d -= 2.0 * pi;
                } else if d < -pi {
                    d += 2.0 * pi;
                }
                (at.lerp(to, u), toward_him + d * turn)
            };
            let tf = &mut *s.app.world.get_mut::<Transform>(walker_e[n]).unwrap();
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(yaw);
        }
        set(&mut s, him, SIT_GROUND, 1.0);
        set(&mut s, him, GROUND_POSE, 0.0);
        if now(toss) {
            trigger(&mut s, walker_e[0], "toss_coin");
        }
        if !before {
            if now(beg[0]) || now(beg[1]) {
                trigger(&mut s, him, BEG_SEATED);
            }
            if now(bless) {
                trigger(&mut s, him, BLESS_SEATED);
            }
            if now(nod) {
                trigger(&mut s, walker_e[0], NOD_YES);
            }
        }
        if now(refuse) {
            trigger(&mut s, walker_e[1], SHAKE_HEAD);
        }
        // The coin: shown in her fist from the toss to the let-go, falling, then his.
        let held = t >= toss + 0.2 && t < out_at;
        let vis = |s: &mut Stage, e: Entity, v: bool| {
            let r = &mut s.app.world.get_mut::<MeshRenderer>(e).unwrap();
            if r.visible != v {
                r.visible = v;
            }
        };
        vis(&mut s, in_her_fist, held);
        if held {
            let_go = Some(
                s.app
                    .world
                    .get::<GlobalTransform>(in_her_fist)
                    .unwrap()
                    .translation(),
            );
        }
        let cupped = s
            .app
            .world
            .get::<GlobalTransform>(in_his_hand)
            .unwrap()
            .translation();
        let into = if before {
            bowl + DVec3::Y * 0.03
        } else {
            cupped
        };
        let fall = if t >= out_at && t < landed {
            let u = (t - out_at) / (landed - out_at);
            let_go.unwrap_or(into).lerp(into, u)
        } else if before && t >= landed {
            into
        } else {
            hidden
        };
        s.app
            .world
            .get_mut::<Transform>(falling)
            .unwrap()
            .translation = fall;
        vis(&mut s, in_his_hand, !before && t >= landed && t < pocketed);
        // He is already sitting when the scene opens.
        if f == 0 {
            for _ in 0..240 {
                s.app.update();
            }
        }
        s.app.update();
        let wide = (DVec3::new(-0.6, 2.1, 6.4), DVec3::new(0.9, 1.0, -0.6));
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "alms_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    wide.0,
                    wide.1,
                );
            }
            continue;
        }
        for &(name, when) in &stills {
            if !now(when) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let (eye, target) = match name {
                "door" => wide,
                "coin" => (
                    beggar + DVec3::new(0.75, 0.95, 1.55),
                    beggar + DVec3::new(-0.15, 0.5, 0.35),
                ),
                "bless_side" => (
                    beggar + DVec3::new(1.9, 1.0, 0.75),
                    beggar + DVec3::new(0.0, 0.6, 0.0),
                ),
                "refused" => (
                    beggar + DVec3::new(2.5, 1.35, 2.3),
                    beggar + DVec3::new(-0.5, 0.8, 0.3),
                ),
                _ => (
                    beggar + DVec3::new(0.8, 1.05, 2.6),
                    beggar + DVec3::new(-0.2, 0.6, 0.3),
                ),
            };
            s.shoot(&out.join(format!("{name}.png")), eye, target);
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Outside a village gate of an afternoon: a man thrown from an overturned cart lies on his
/// back, two bearers lay him on a stretcher and carry him off. `LOADING_OFF=1` plays what
/// there was before: the body put on the stretcher in a blink.
fn loading(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        CARRYING_STRETCHER, GRIP_Z, LAID_DOWN_AT, LAID_ON_STRETCHER, LIFT_STRETCHER,
        LIFT_STRETCHER_SECS, LOAD_MOVE, LOAD_SECS, LOAD_STRETCHER, LOADER_AT, LOADER_TURN,
        ON_STRETCHER, STRETCHER_END, STRETCHER_LENGTH,
    };
    use engine_anim::stretcher::{Stretcher, spawn_stretcher};
    use engine_world::animation::AnimationTrigger;
    use std::f32::consts::FRAC_PI_2;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("LOADING_OFF").is_ok();
    let film = std::env::var("LOADING_FILM").is_ok();
    let only = std::env::var("LOADING_ONLY").ok();
    let mut s = stage(width, height);
    // An afternoon sun, warm, from the left and behind the camera.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 7_000.0;
            l.color = [1.0, 0.92, 0.8];
            *t = Transform::default().looking_at(DVec3::new(-0.5, -0.55, 0.65), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(4800 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let k = |i: usize| people[i].1 as f64 / 1.8;
    // The road: packed earth, the village wall behind with its gate open, the cart on its side
    // with a wheel off and sacks spilled, a milestone and a hedge bank.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[
            ([40.0, 0.04, 40.0], DVec3::new(0.0, 0.02, 0.0), 0x6a6050),
            ([30.0, 0.05, 3.4], DVec3::new(0.0, 0.03, 0.4), 0x7d7058),
        ],
    );
    let parts = vec![
        // The wall and the gate.
        ([9.0, 3.6, 0.7], DVec3::new(-6.4, 1.8, 5.6), 0x9a8e78),
        ([9.0, 3.6, 0.7], DVec3::new(6.6, 1.8, 5.6), 0x948872),
        ([2.4, 1.0, 0.7], DVec3::new(0.1, 3.6, 5.6), 0x9a8e78),
        ([1.6, 2.6, 0.08], DVec3::new(-1.0, 1.3, 4.9), 0x4a3524),
        ([9.4, 0.3, 1.0], DVec3::new(-6.4, 3.75, 5.5), 0x6c5e4c),
        ([9.4, 0.3, 1.0], DVec3::new(6.6, 3.75, 5.5), 0x6c5e4c),
        // Roofs over the wall.
        ([5.0, 1.6, 4.0], DVec3::new(-5.0, 4.6, 8.0), 0x6e4636),
        ([6.0, 2.0, 4.0], DVec3::new(6.0, 4.8, 8.6), 0x704a38),
        // The cart on its side: bed, sides, a wheel flat beside it.
        ([0.1, 1.3, 2.4], DVec3::new(-3.6, 0.65, 1.8), 0x6a4c30),
        ([0.7, 0.08, 2.4], DVec3::new(-3.95, 0.04, 1.8), 0x5c4128),
        ([0.7, 0.08, 2.4], DVec3::new(-3.95, 1.26, 1.8), 0x5c4128),
        ([0.08, 0.08, 1.8], DVec3::new(-2.9, 0.5, 3.4), 0x4a3424),
        ([1.0, 0.08, 1.0], DVec3::new(-2.4, 0.05, 3.4), 0x4a3420),
        // Sacks spilled on the road.
        ([0.6, 0.3, 0.4], DVec3::new(-2.6, 0.15, 1.6), 0xb8a27a),
        ([0.55, 0.28, 0.42], DVec3::new(-2.2, 0.14, 2.2), 0xae9870),
        ([0.5, 0.25, 0.4], DVec3::new(-3.0, 0.13, 0.9), 0xb39d75),
        // A milestone, and a hedge bank down the right.
        ([0.35, 0.8, 0.25], DVec3::new(3.4, 0.4, -1.6), 0x8c877c),
        ([1.2, 1.1, 9.0], DVec3::new(-8.4, 0.55, -1.0), 0x3f5a30),
        ([1.2, 1.1, 9.0], DVec3::new(8.8, 0.55, -1.0), 0x41592f),
    ];
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    // The fallen man on his back across the road, his head to the right of the picture; the
    // bearers come out of the gate behind him; the stretcher lies on his near side.
    let (front_i, back_i, hurt_i) = (1usize, 5usize, 3usize);
    let body_yaw = -FRAC_PI_2;
    let r = Quat::from_rotation_y(body_yaw);
    let body_at = DVec3::new(0.4, 0.0, 1.2);
    let in_body = |v: Vec3| (r * v).as_dvec3();
    let bed = body_at + in_body(Vec3::new(LOAD_MOVE.x, 0.0, LOAD_MOVE.z)) * k(hurt_i);
    let spots = [
        body_at + in_body(LOADER_AT[0]) * k(front_i),
        body_at + in_body(LOADER_AT[1]) * k(back_i),
    ];
    let bearer_yaw = body_yaw + LOADER_TURN.to_radians();
    const IN_LEN: f64 = 3.0;
    let bearers = [
        spawn(&mut s, front_i, spots[0] + DVec3::Z * IN_LEN, bearer_yaw),
        spawn(&mut s, back_i, spots[1] + DVec3::Z * IN_LEN, bearer_yaw),
    ];
    for (end, &b) in bearers.iter().enumerate() {
        s.app
            .world
            .get_mut::<AnimationParams>(b)
            .unwrap()
            .set(STRETCHER_END, end as f32);
    }
    let hurt = spawn(&mut s, hurt_i, body_at, body_yaw);
    let stretcher = spawn_stretcher(
        &mut s.app.world,
        Transform::from_translation(bed).with_rotation(r),
        bearers[0],
        bearers[1],
        None,
    );
    // A woman from the village watching by the gate, hands to her face.
    spawn(&mut s, 0, DVec3::new(-1.6, 0.0, 3.6), 0.4);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    // The stretcher's ends (its front at the feet, to the left of the picture).
    let half = STRETCHER_LENGTH as f64 * 0.5;
    let front_dir = in_body(Vec3::NEG_Z);
    let ends = [
        bed + front_dir * (half + GRIP_Z[0] as f64 * k(front_i)),
        bed - front_dir * (half - GRIP_Z[1] as f64 * k(back_i)),
    ];
    // Round each end, clear of the stretcher, on the way.
    let round = [ends[0] + DVec3::Z * 0.9, ends[1] + DVec3::Z * 0.9];
    const WALK_IN: f64 = 2.6;
    const LOAD_AT: f64 = 3.2;
    let load_end = LOAD_AT + LOAD_SECS as f64;
    const ROUND_SECS: f64 = 3.0;
    let lift_at = load_end + ROUND_SECS + 0.4;
    let carry_at = lift_at + LIFT_STRETCHER_SECS as f64 - 0.1;
    const CARRY_SECS: f64 = 4.4;
    const CARRY_SPEED: f64 = 0.85;
    let last = carry_at + CARRY_SECS + 0.6;
    let stills: Vec<(&str, f64)> = vec![
        ("road", 1.6),
        ("squat", LOAD_AT + 1.0),
        ("hands_under", LOAD_AT + 1.6),
        ("lifted", LOAD_AT + 2.5),
        ("step_in", LOAD_AT + 3.2),
        ("laid", LOAD_AT + LAID_DOWN_AT as f64),
        ("loaded", load_end + 0.3),
        ("ends", lift_at - 0.1),
        ("carried", carry_at + 2.2),
        ("road_after", last - 0.3),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let film_from = 0.6;
    let mut walked = 0.0f64;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 1 {
            trigger(&mut s, hurt, ON_STRETCHER);
        }
        // The bearers come out of the gate to his side.
        let came = IN_LEN * ease((t - 0.3) / WALK_IN);
        // Round to the ends, then the carry toward the front.
        let u = ((t - load_end - 0.1) / ROUND_SECS).clamp(0.0, 1.0);
        let pace =
            ease((t - carry_at) / 0.6) * (1.0 - ease((t - carry_at - CARRY_SECS + 0.6) / 0.6));
        walked += CARRY_SPEED * pace * STEP;
        for end in 0..2 {
            let mut pos = spots[end] + DVec3::Z * (IN_LEN - came);
            let mut yaw = bearer_yaw;
            if u > 0.0 {
                let a = ease((u / 0.5).min(1.0));
                let b = ease(((u - 0.5) / 0.5).max(0.0));
                pos = spots[end].lerp(round[end], a).lerp(ends[end], b);
                yaw = bearer_yaw + (body_yaw - bearer_yaw) * ease(u) as f32;
            }
            pos += front_dir * walked;
            let mut tr = s.app.world.get_mut::<Transform>(bearers[end]).unwrap();
            tr.translation = pos;
            tr.rotation = Quat::from_rotation_y(yaw);
        }
        if now(LOAD_AT) {
            if before {
                // In a blink.
                trigger(&mut s, hurt, ON_STRETCHER);
            } else {
                for e in bearers {
                    trigger(&mut s, e, LOAD_STRETCHER);
                }
                trigger(&mut s, hurt, LAID_ON_STRETCHER);
            }
            let mut tr = s.app.world.get_mut::<Transform>(hurt).unwrap();
            tr.translation = body_at + in_body(LOAD_MOVE) * k(hurt_i);
        }
        if now(load_end) {
            // On the bed now: it goes with the stretcher.
            s.app.world.get_mut::<Stretcher>(stretcher).unwrap().body = Some(hurt);
        }
        if now(lift_at) {
            for e in bearers {
                set(&mut s, e, CARRYING_STRETCHER, 1.0);
                trigger(&mut s, e, LIFT_STRETCHER);
            }
        }
        s.app.update();
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "loading_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    DVec3::new(-0.6, 2.4, -5.6),
                    DVec3::new(0.6, 0.6, 1.2),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let st = s.at(stretcher);
            let c = DVec3::new(st.x, 0.0, st.z);
            let (eye, target) = match name {
                "road" => (DVec3::new(-0.6, 2.4, -5.6), DVec3::new(0.6, 0.6, 1.2)),
                "road_after" => (
                    c + DVec3::new(-2.6, 2.0, -4.6),
                    c + DVec3::new(0.4, 0.7, 0.6),
                ),
                // The lift: low from the stretcher's side, the bearers facing in.
                "squat" | "hands_under" | "lifted" | "step_in" | "laid" | "loaded" => (
                    body_at + DVec3::new(-1.2, 1.2, -3.0),
                    body_at + DVec3::new(0.0, 0.45, 0.1),
                ),
                "ends" => (
                    c + DVec3::new(-1.4, 1.5, -3.4),
                    c + DVec3::new(0.0, 0.5, 0.0),
                ),
                _ => (
                    c + DVec3::new(2.4, 1.6, -3.2),
                    c + DVec3::new(0.0, 0.8, 0.0),
                ),
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// A village lane of a morning: a guard glances past a man stepping out from behind crates,
/// looks again, leans in to peer, and backs away with his hands open as the man comes on with
/// a knife out; a stallholder looks twice at a customer come up shouting and talks him down,
/// hands open. `WARY_OFF=1` plays what there was before: no second look, and backing away is
/// walking backward with the arms hanging.
fn wary(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BACK_AWAY_SPEED, DOUBLE_TAKE, DOUBLE_TAKE_SECS, MENACE, PLACATE, SHOUT, SNAPPED_AT,
    };
    use engine_world::animation::AnimationTrigger;
    use std::f32::consts::FRAC_PI_2;
    std::fs::create_dir_all(out).expect("output directory");
    let before = std::env::var("WARY_OFF").is_ok();
    let film = std::env::var("WARY_FILM").is_ok();
    let only = std::env::var("WARY_ONLY").ok();
    let mut s = stage(width, height);
    // Morning: cool light from high on the left.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 6_500.0;
            l.color = [0.9, 0.93, 1.0];
            *t = Transform::default().looking_at(DVec3::new(0.45, -0.7, 0.5), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(4600 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let k = |i: usize| people[i].1 as f64 / 1.8;
    // The lane: cobbles, house fronts along the back with doors and shutters, an alley gap,
    // crates stacked at its mouth, a stall against the right-hand house.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 40.0], DVec3::new(0.0, 0.02, 0.0), 0x5e5a52)],
    );
    let mut parts = vec![
        // Houses: left of the alley and right of it, their eaves, a far wall across the gap.
        ([22.0, 5.2, 0.5], DVec3::new(-10.8, 2.6, 4.2), 0x8a7f6c),
        ([22.0, 5.2, 0.5], DVec3::new(13.4, 2.6, 4.2), 0x7d7262),
        ([22.4, 0.4, 1.0], DVec3::new(-10.8, 5.3, 3.9), 0x40342a),
        ([22.4, 0.4, 1.0], DVec3::new(13.4, 5.3, 3.9), 0x40342a),
        // The lane bends away at each end: houses across it.
        ([0.5, 5.6, 14.0], DVec3::new(-15.0, 2.8, -2.6), 0x82776a),
        ([0.5, 5.6, 14.0], DVec3::new(16.0, 2.8, -2.6), 0x7a6f60),
        // A gable over the right-hand house's middle, a chimney on the left one.
        ([3.2, 1.2, 0.5], DVec3::new(9.6, 5.9, 4.2), 0x7d7262),
        ([0.7, 1.6, 0.7], DVec3::new(-7.4, 6.1, 4.6), 0x5a4a3e),
        ([2.4, 5.0, 0.4], DVec3::new(1.3, 2.5, 8.0), 0x6e6456),
        ([0.4, 5.0, 3.8], DVec3::new(0.0, 2.5, 6.1), 0x766b5b),
        ([0.4, 5.0, 3.8], DVec3::new(2.6, 2.5, 6.1), 0x766b5b),
        // Doors and shutters.
        ([1.1, 2.1, 0.06], DVec3::new(-5.6, 1.05, 3.94), 0x3a2a1e),
        ([1.1, 2.1, 0.06], DVec3::new(7.6, 1.05, 3.94), 0x3a2a1e),
        ([0.9, 1.0, 0.06], DVec3::new(-2.6, 1.9, 3.94), 0x4a5a48),
        ([0.9, 1.0, 0.06], DVec3::new(-2.6, 3.9, 3.94), 0x4a5a48),
        ([0.9, 1.0, 0.06], DVec3::new(5.2, 3.9, 3.94), 0x4a5a48),
        ([0.9, 1.0, 0.06], DVec3::new(9.8, 1.9, 3.94), 0x4a5a48),
        ([1.1, 2.1, 0.06], DVec3::new(-11.0, 1.05, 3.94), 0x3a2a1e),
        ([0.9, 1.0, 0.06], DVec3::new(-8.6, 1.9, 3.94), 0x4a5a48),
        ([0.9, 1.0, 0.06], DVec3::new(-8.6, 3.9, 3.94), 0x4a5a48),
        ([0.9, 1.0, 0.06], DVec3::new(12.6, 3.9, 3.94), 0x4a5a48),
        // Crates at the alley's mouth.
        ([0.8, 0.7, 0.7], DVec3::new(0.7, 0.35, 1.7), 0x7a5e3c),
        ([0.8, 0.7, 0.7], DVec3::new(1.55, 0.35, 1.75), 0x735836),
        ([0.75, 0.65, 0.7], DVec3::new(1.1, 1.03, 1.72), 0x80643f),
        ([0.6, 0.5, 0.6], DVec3::new(0.85, 1.6, 1.75), 0x6e5434),
        // The stall: a trestle table of goods, posts and a cloth awning.
        ([2.0, 0.08, 0.8], DVec3::new(4.6, 0.82, 3.3), 0x6a4c30),
        ([0.08, 0.8, 0.7], DVec3::new(3.7, 0.4, 3.3), 0x5a4128),
        ([0.08, 0.8, 0.7], DVec3::new(5.5, 0.4, 3.3), 0x5a4128),
        ([0.5, 0.22, 0.4], DVec3::new(4.1, 0.97, 3.3), 0x9a7a3a),
        ([0.4, 0.3, 0.35], DVec3::new(4.8, 1.01, 3.25), 0x7a8a4a),
        ([0.35, 0.18, 0.3], DVec3::new(5.25, 0.95, 3.35), 0x8a4a32),
        ([0.06, 2.3, 0.06], DVec3::new(3.6, 1.15, 2.7), 0x4a3424),
        ([0.06, 2.3, 0.06], DVec3::new(5.6, 1.15, 2.7), 0x4a3424),
        ([2.3, 0.04, 1.5], DVec3::new(4.6, 2.3, 3.3), 0x8a3c2c),
        // A barrel and a bench along the left house.
        ([0.6, 0.9, 0.6], DVec3::new(-6.4, 0.45, 3.4), 0x5c4128),
        ([1.8, 0.45, 0.4], DVec3::new(-1.4, 0.23, 3.6), 0x5a4632),
    ];
    // The lane's near kerb, a line of setts.
    parts.push(([30.0, 0.06, 0.3], DVec3::new(0.0, 0.03, -3.0), 0x4a463e));
    boxes(&mut s, DVec3::ZERO, 0.0, false, &parts);
    let east = -FRAC_PI_2;
    let west = FRAC_PI_2;
    // The guard (G) facing up the lane; the knifeman (S) behind the crates; the stallholder
    // (K) at her stall and the customer (M) coming up the lane to it.
    let (gi, si, ki, mi) = (3usize, 8usize, 2usize, 5usize);
    let g_at = DVec3::new(-3.0, 0.0, 0.6);
    let s_hid = DVec3::new(1.15, 0.0, 2.55);
    let s_out = DVec3::new(0.4, 0.0, 0.6);
    let k_at = DVec3::new(3.9, 0.0, 2.2);
    let m_from = DVec3::new(9.5, 0.0, 2.2);
    let m_at = DVec3::new(5.1, 0.0, 2.2);
    let guard = spawn(&mut s, gi, g_at, east);
    let knifeman = spawn(&mut s, si, s_hid, west + 0.4);
    // She is turned to her goods when he comes up.
    let keeper = spawn(&mut s, ki, k_at, east + 0.9);
    let customer = spawn(&mut s, mi, m_from, west);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    let ease = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    // The moments.
    const S_OUT: f64 = 2.0;
    const S_OUT_SECS: f64 = 1.8;
    const G_TAKE: f64 = 4.2;
    const M_WALK: f64 = 1.0;
    const M_WALK_SECS: f64 = 3.6;
    const K_TURN: f64 = 3.6;
    const K_TAKE: f64 = 4.0;
    const SHOUTS: [f64; 2] = [5.2, 8.6];
    const K_EASY: f64 = 5.6;
    const K_EASY_OFF: f64 = 11.6;
    let come_on = G_TAKE + DOUBLE_TAKE_SECS as f64 + 0.2;
    const COME_SECS: f64 = 3.8;
    const COME_SPEED: f64 = 0.85;
    let g_easy = come_on + 0.25;
    let last = come_on + COME_SECS + 2.4;
    let take = G_TAKE + SNAPPED_AT as f64;
    let stills: Vec<(&str, f64)> = vec![
        ("lane", S_OUT + 1.4),
        ("g_away", G_TAKE + 0.5),
        ("g_snap", take + 0.06),
        ("g_peer", G_TAKE + 1.55),
        ("k_snap", K_TAKE + SNAPPED_AT as f64 + 0.06),
        ("k_easy", SHOUTS[0] + 1.3),
        ("k_shout", SHOUTS[1] + 0.45),
        ("g_back", come_on + 1.4),
        ("g_back2", come_on + 3.0),
        ("lane_after", last - 0.4),
    ];
    let mut warmed = false;
    let frames = (last / STEP).round() as usize;
    let film_from = 1.6;
    let mut backed = 0.0f64;
    let mut came = 0.0f64;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if f == 0 {
            set(&mut s, knifeman, engine_anim::takedown::DAGGER_DRAWN, 1.0);
        }
        // The knifeman steps out from behind the crates and squares up to the guard.
        {
            let u = ease((t - S_OUT) / S_OUT_SECS);
            let pace =
                ease((t - come_on) / 0.5) * (1.0 - ease((t - come_on - COME_SECS + 0.6) / 0.6));
            came += COME_SPEED * k(si) * pace * STEP;
            let mut tr = s.app.world.get_mut::<Transform>(knifeman).unwrap();
            tr.translation = s_hid.lerp(s_out, u) - DVec3::X * came;
            tr.rotation = Quat::from_rotation_y(west + 0.4 * (1.0 - u as f32));
        }
        if now(S_OUT + 0.8) && !before {
            set(&mut s, knifeman, MENACE, 1.0);
        }
        if now(G_TAKE) && !before {
            trigger(&mut s, guard, DOUBLE_TAKE);
        }
        // The guard backs off down the lane as the knifeman comes on, still facing him.
        {
            let pace =
                ease((t - g_easy) / 0.5) * (1.0 - ease((t - come_on - COME_SECS + 0.4) / 0.7));
            backed += BACK_AWAY_SPEED as f64 * k(gi) * pace * STEP;
            s.app.world.get_mut::<Transform>(guard).unwrap().translation = g_at - DVec3::X * backed;
        }
        if now(g_easy) && !before {
            set(&mut s, guard, PLACATE, 1.0);
        }
        // The customer comes up the lane to the stall; she turns from her goods to him.
        {
            let u = ease((t - M_WALK) / M_WALK_SECS);
            s.app
                .world
                .get_mut::<Transform>(customer)
                .unwrap()
                .translation = m_from.lerp(m_at, u);
            let turn = ease((t - K_TURN) / 0.5);
            s.app.world.get_mut::<Transform>(keeper).unwrap().rotation =
                Quat::from_rotation_y(east + 0.9 * (1.0 - turn as f32));
        }
        if now(K_TAKE) && !before {
            trigger(&mut s, keeper, DOUBLE_TAKE);
        }
        for at in SHOUTS {
            if now(at) {
                trigger(&mut s, customer, SHOUT);
            }
        }
        if now(K_EASY) && !before {
            set(&mut s, keeper, PLACATE, 1.0);
        }
        if now(K_EASY_OFF) {
            set(&mut s, keeper, PLACATE, 0.0);
        }
        s.app.update();
        if film {
            if f % 2 == 0 && t >= film_from {
                s.shoot(
                    &out.join(format!(
                        "wary_{:03}.png",
                        (f - (film_from / STEP).round() as usize) / 2
                    )),
                    DVec3::new(-0.5, 2.5, -10.4),
                    DVec3::new(-0.5, 1.2, 1.4),
                );
            }
            continue;
        }
        for &(name, at) in &stills {
            if !now(at) {
                continue;
            }
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            let at_of = |e: Entity, s: &Stage| {
                let p = s.at(e);
                DVec3::new(p.x, 0.0, p.z)
            };
            let (eye, target) = match name {
                "lane" | "lane_after" => (DVec3::new(-0.5, 2.5, -10.4), DVec3::new(-0.5, 1.2, 1.4)),
                // The double take: ahead of the guard and to the near side, face on.
                "g_away" | "g_snap" | "g_peer" => {
                    let c = at_of(guard, &s);
                    (
                        c + DVec3::new(2.6, 1.55, -0.7),
                        c + DVec3::new(0.1, 1.3, 0.1),
                    )
                }
                "k_snap" => {
                    let c = at_of(keeper, &s);
                    (
                        c + DVec3::new(2.0, 1.5, -2.2),
                        c + DVec3::new(0.15, 1.25, 0.0),
                    )
                }
                // Talking him down: side on, both of them in frame.
                "k_easy" | "k_shout" => {
                    let c = at_of(keeper, &s);
                    (
                        c + DVec3::new(0.6, 1.5, -3.3),
                        c + DVec3::new(0.6, 1.1, 0.0),
                    )
                }
                // Backing off: side on, the knifeman coming on.
                _ => {
                    let c = at_of(guard, &s);
                    (
                        c + DVec3::new(1.6, 1.6, -4.4),
                        c + DVec3::new(1.5, 1.0, 0.0),
                    )
                }
            };
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Fighting a fire in a village yard: a bucket chain from the well to a burning shed, each
/// full bucket handed on from one to the next and thrown on by the last, and one beating at
/// the flames in the grass with a green bough. Stills at their own moments (`BRIGADE_ONLY=a,b`
/// for some), or with `BRIGADE_FILM=1` frames at 30 fps; `BRIGADE_OFF=1` plays the chain as
/// it was (no bucket drawn, no hand-on: the bucket jumps from one to the next).
fn brigade(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{BEAT_FLAMES, CARRY, DRAW_WATER, PASS_GAP, PASS_SECS};
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("BRIGADE_OFF").is_ok();
    let film = std::env::var("BRIGADE_FILM").is_ok();
    let only = std::env::var("BRIGADE_ONLY").ok();
    let mut s = stage(width, height);
    // Late afternoon: a low warm sun.
    {
        let w = &mut s.app.world;
        let mut q = w.query::<(&mut DirectionalLight, &mut Transform)>();
        for (mut l, mut t) in q.iter_mut(w) {
            l.illuminance = 9000.0;
            l.color = [1.0, 0.82, 0.62];
            *t = Transform::default().looking_at(DVec3::new(-0.6, -0.35, -0.7), Vec3::Y);
        }
    }
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(3500 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let solid = |s: &mut Stage, shape: Shape, material: StandardMaterial, t: Transform| {
        s.app.world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, material),
        ));
    };
    let flame = |s: &mut Stage, at: DVec3, size: f32, lm: f32| {
        for (r, h, c, e, dy) in [
            (0.5f32, 1.4f32, 0xff7a1a, [1.0, 0.36, 0.06], 0.0f64),
            (0.3, 1.0, 0xffc04a, [1.0, 0.7, 0.25], 0.05),
        ] {
            solid(
                s,
                Shape::Cone {
                    radius: r * size,
                    height: h * size,
                    segments: 12,
                },
                StandardMaterial::hex(c).with_emissive(e, 6.0),
                Transform::from_translation(
                    at + DVec3::Y * (h * size * 0.5) as f64 + DVec3::Y * dy,
                ),
            );
        }
        let lt = Transform::from_translation(at + DVec3::Y * (0.8 * size) as f64);
        s.app.world.spawn((
            lt,
            GlobalTransform::from(lt),
            PointLight {
                color: [1.0, 0.55, 0.22],
                intensity_lm: lm,
                range: 12.0,
                radius: 0.3,
            },
        ));
    };
    // The yard: trodden earth, a cottage wall behind.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[([40.0, 0.04, 30.0], DVec3::new(0.0, 0.02, -3.0), 0x5e5440)],
    );
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[([24.0, 4.0, 0.5], DVec3::new(0.0, 2.0, -6.0), 0x8f8470)],
    );
    // The well on the left: a round stone curb, two posts and a roof.
    let well = DVec3::new(-3.2, 0.0, 0.0);
    solid(
        &mut s,
        Shape::Cylinder {
            radius: 0.65,
            height: 0.8,
            segments: 24,
        },
        StandardMaterial::hex(0x8a8478).with_roughness(0.95),
        Transform::from_translation(well + DVec3::Y * 0.4),
    );
    solid(
        &mut s,
        Shape::Cylinder {
            radius: 0.52,
            height: 0.01,
            segments: 24,
        },
        StandardMaterial::hex(0x14181a).with_roughness(0.1),
        Transform::from_translation(well + DVec3::Y * 0.78),
    );
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            (
                [0.12, 2.0, 0.12],
                well + DVec3::new(0.0, 1.0, -0.6),
                0x4a3424,
            ),
            (
                [0.12, 2.0, 0.12],
                well + DVec3::new(0.0, 1.0, 0.6),
                0x4a3424,
            ),
            (
                [0.08, 0.08, 1.4],
                well + DVec3::new(0.0, 1.7, 0.0),
                0x3e2c1e,
            ),
            (
                [1.6, 0.06, 1.6],
                well + DVec3::new(0.0, 2.05, 0.0),
                0x5a3a24,
            ),
        ],
    );
    // The burning shed on the right: charred planks, flames through the roof and in the grass
    // before it.
    let shed = DVec3::new(6.6, 0.0, -1.2);
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            ([2.6, 2.4, 2.4], shed + DVec3::new(0.0, 1.2, 0.0), 0x3a2a1e),
            (
                [2.9, 0.12, 2.7],
                shed + DVec3::new(0.0, 2.45, 0.0),
                0x2a1e16,
            ),
            (
                [0.9, 1.8, 0.04],
                shed + DVec3::new(-0.3, 0.9, 1.22),
                0x1a1410,
            ),
        ],
    );
    flame(&mut s, shed + DVec3::new(0.3, 2.5, 0.2), 1.3, 9000.0);
    flame(&mut s, shed + DVec3::new(-0.8, 2.5, -0.5), 0.9, 0.0);
    flame(&mut s, shed + DVec3::new(-0.3, 0.0, 1.3), 0.8, 2500.0);
    // Flames in the dry grass before it, where the bough beats.
    let beat_at = DVec3::new(5.4, 0.0, 4.4);
    let k_beat = people[8].1 as f64 / 1.8;
    let patch = beat_at + DVec3::new(0.0, 0.0, -1.15 * k_beat);
    for (dx, dz, sz) in [
        (0.0f64, 0.0f64, 0.35f32),
        (0.35, -0.25, 0.28),
        (-0.3, -0.35, 0.3),
    ] {
        flame(&mut s, patch + DVec3::new(dx, 0.0, dz), sz, 0.0);
    }
    for (dx, dz) in [(0.6f64, 0.4f64), (-0.5, 0.3), (0.1, -0.7)] {
        boxes(
            &mut s,
            DVec3::ZERO,
            0.0,
            false,
            &[([0.6, 0.01, 0.5], patch + DVec3::new(dx, 0.03, dz), 0x1e1a14)],
        );
    }
    // The chain from the well to the shed along x, facing along it; heights differ, so the
    // gap is the mean of theirs.
    let crew = [1usize, 6, 3, 5, 2];
    let k_mean = crew.iter().map(|&i| people[i].1 as f64 / 1.8).sum::<f64>() / crew.len() as f64;
    let gap = PASS_GAP as f64 * k_mean;
    let first = DVec3::new(well.x + 1.3, 0.0, 0.6);
    let stations: Vec<DVec3> = (0..crew.len())
        .map(|i| first + DVec3::X * gap * i as f64)
        .collect();
    let to_fire = -std::f32::consts::FRAC_PI_2;
    let to_well = std::f32::consts::FRAC_PI_2;
    let line: Vec<Entity> = crew
        .iter()
        .zip(&stations)
        .map(|(&i, &p)| spawn(&mut s, i, p, to_well))
        .collect();
    let beater = spawn(&mut s, 8, beat_at, 0.0);
    let watcher = spawn(&mut s, 10, DVec3::new(0.9, 0.0, -1.7), -1.2);
    s.ready();
    s.once = true;
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        s.app
            .world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    #[derive(Clone, Copy, PartialEq)]
    enum Hand {
        Empty,
        Drawing,
        Full,
        Giving,
        Throwing,
    }
    let n = line.len();
    let mut hands = vec![Hand::Empty; n];
    // Buckets already up the line at the start.
    hands[1] = Hand::Full;
    hands[3] = Hand::Full;
    let mut busy = vec![0.0f64; n];
    let mut yaw: Vec<f32> = vec![to_well; n];
    const DRAW_S: f64 = 1.8;
    const THROW_S: f64 = 1.75;
    let last_t = 12.0;
    let mut passes: Vec<(f64, usize)> = Vec::new();
    let mut throws: Vec<f64> = Vec::new();
    let mut shots: Vec<(String, DVec3, DVec3)> = Vec::new();
    let mut warmed = false;
    let frames = (last_t / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        if f == 0 {
            if !off {
                set(&mut s, beater, BEAT_FLAMES, 1.0);
            } else {
                set(&mut s, beater, "aghast", 1.0);
            }
            set(&mut s, watcher, "aghast", 1.0);
            for &e in &line {
                if off {
                    set(&mut s, e, "hide_props", 1.0);
                }
            }
        }
        // The chain's step, as NPC AI works it.
        for i in 0..n {
            if busy[i] > t {
                continue;
            }
            match hands[i] {
                Hand::Drawing => hands[i] = Hand::Full,
                Hand::Giving | Hand::Throwing => hands[i] = Hand::Empty,
                _ => {}
            }
        }
        let last = n - 1;
        if hands[last] == Hand::Full && busy[last] <= t && t > 0.6 {
            hands[last] = Hand::Throwing;
            busy[last] = t + THROW_S;
            throws.push(t);
            trigger(&mut s, line[last], "throw");
        }
        for i in (0..last).rev() {
            if hands[i] == Hand::Full
                && busy[i] <= t
                && hands[i + 1] == Hand::Empty
                && busy[i + 1] <= t
                && (yaw[i] - to_fire).abs() < 0.2
                && (yaw[i + 1] - to_well).abs() < 0.2
            {
                hands[i] = Hand::Giving;
                busy[i] = t + PASS_SECS as f64;
                hands[i + 1] = Hand::Full;
                busy[i + 1] = t + PASS_SECS as f64;
                passes.push((t, i));
                if !off {
                    trigger(&mut s, line[i], "hand_on_bucket");
                    trigger(&mut s, line[i + 1], "take_bucket");
                }
            }
        }
        if hands[0] == Hand::Empty && busy[0] <= t && (yaw[0] - to_well).abs() < 0.2 {
            hands[0] = Hand::Drawing;
            busy[0] = t + DRAW_S;
        }
        for i in 0..n {
            let carry = matches!(hands[i], Hand::Full | Hand::Giving | Hand::Throwing);
            set(&mut s, line[i], CARRY, if carry { 1.0 } else { 0.0 });
            let draw = hands[i] == Hand::Drawing;
            set(&mut s, line[i], DRAW_WATER, if draw { 1.0 } else { 0.0 });
            // Turned to the fire with a bucket, to the well without; held facing the other
            // through a hand-on.
            let want = match hands[i] {
                Hand::Full if busy[i] > t => to_well,
                Hand::Full | Hand::Giving | Hand::Throwing => to_fire,
                _ => to_well,
            };
            let d = want - yaw[i];
            let turn = 6.0 * STEP as f32;
            yaw[i] += d.clamp(-turn, turn);
            s.app.world.get_mut::<Transform>(line[i]).unwrap().rotation =
                Quat::from_rotation_y(yaw[i]);
        }
        s.app.update();
        if film {
            if f % 2 == 0 {
                let w = |a: f64, b: f64| ((t - a) / (b - a)).clamp(0.0, 1.0);
                let ease = |u: f64| u * u * (3.0 - 2.0 * u);
                let x = -0.6 + 3.4 * ease(w(5.0, 7.0)) - 1.6 * ease(w(9.6, 11.0));
                s.shoot(
                    &out.join(format!("brigade_{:03}.png", f / 2)),
                    DVec3::new(x + 0.3, 2.4, 7.6),
                    DVec3::new(x + 0.3, 1.0, -0.4),
                );
            }
            continue;
        }
        // Stills: the yard, each early hand-on side on at its handing, a throw, the bough.
        shots.clear();
        if (t - 0.8).abs() < STEP * 0.5 {
            shots.push((
                "yard".into(),
                DVec3::new(2.0, 3.4, 11.8),
                DVec3::new(2.0, 1.0, 0.8),
            ));
        }
        if (t - 11.8).abs() < STEP * 0.5 {
            shots.push((
                "yard_after".into(),
                DVec3::new(2.0, 3.4, 11.8),
                DVec3::new(2.0, 1.0, 0.8),
            ));
        }
        for (j, &(at, i)) in passes.iter().enumerate().take(4) {
            let mid = (stations[i] + stations[i + 1]) * 0.5;
            for (name, dt, eye) in [
                ("reach", 0.32, DVec3::new(0.2, 1.4, 2.6)),
                ("handed", 0.52, DVec3::new(0.0, 1.3, 2.4)),
                ("back", 0.95, DVec3::new(0.2, 1.4, 2.6)),
                ("handed_high", 0.52, DVec3::new(1.4, 2.6, 2.0)),
            ] {
                if (t - (at + dt)).abs() < STEP * 0.5 && (j < 2 || name == "handed") {
                    shots.push((
                        format!("pass{j}_{name}"),
                        mid + eye,
                        mid + DVec3::new(0.0, 0.95, 0.0),
                    ));
                }
            }
        }
        if let Some(&at) = throws.first() {
            let p = stations[n - 1];
            for (name, dt) in [("throw_back", 0.55), ("throw", 0.78)] {
                if (t - (at + dt)).abs() < STEP * 0.5 {
                    shots.push((
                        name.into(),
                        p + DVec3::new(-0.9, 1.6, 4.2),
                        p + DVec3::new(0.8, 1.0, 0.0),
                    ));
                }
            }
        }
        // On the bough's own clock (its loop starts with the scene).
        for (name, at) in [
            ("bough_up", 5.2),
            ("bough_down", 5.62),
            ("bough_front", 6.87),
        ] {
            if (t - at).abs() < STEP * 0.5 {
                let eye = if name == "bough_front" {
                    beat_at + DVec3::new(0.9, 1.3, -4.0)
                } else {
                    beat_at + DVec3::new(4.2, 1.6, -0.8)
                };
                let aim = if name == "bough_front" { 0.6 } else { 1.15 };
                shots.push((name.into(), eye, beat_at + DVec3::new(0.0, aim, -0.5)));
            }
        }
        for (name, eye, target) in shots.clone() {
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            if !warmed {
                s.shoot(&out.join(format!("{name}.png")), eye, target);
                warmed = true;
            }
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

/// Boxes (size, centre, colour) laid out in a frame at `at` turned `yaw` about up; floors
/// (`walk`) are surfaces for the feet to stand on.
fn boxes(s: &mut Stage, at: DVec3, yaw: f32, walk: bool, parts: &[([f32; 3], DVec3, u32)]) {
    let r = Quat::from_rotation_y(yaw);
    for &(size, c, colour) in parts {
        let t = Transform::from_translation(at + (r * c.as_vec3()).as_dvec3()).with_rotation(r);
        let e = s
            .app
            .world
            .spawn((
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(
                    Shape::Cuboid { size },
                    StandardMaterial::hex(colour).with_roughness(0.85),
                ),
            ))
            .id();
        if walk {
            s.app
                .world
                .entity_mut(e)
                .insert(engine_anim::ik::IkSurface {
                    shape: engine_anim::ik::IkShape::Box,
                    half_extents: size.map(|x| x * 0.5),
                    surface: 0,
                });
        }
    }
}

/// An open rowing boat along its frame's z: boards at `deck`, sides and ends up to the
/// gunwale, a thwart to sit on amidships.
fn rowboat(s: &mut Stage, at: DVec3, yaw: f32, deck: f64) {
    let (len, wid, wall) = (3.4f32, 1.4f32, 0.3f32);
    let side = 0x5a3d26;
    let gun = deck + wall as f64;
    boxes(
        s,
        at,
        yaw,
        true,
        &[([wid, 0.1, len], DVec3::new(0.0, deck - 0.05, 0.0), 0x6e5034)],
    );
    boxes(
        s,
        at,
        yaw,
        false,
        &[
            (
                [0.05, gun as f32, len],
                DVec3::new(wid as f64 * 0.5, gun * 0.5, 0.0),
                side,
            ),
            (
                [0.05, gun as f32, len],
                DVec3::new(-wid as f64 * 0.5, gun * 0.5, 0.0),
                side,
            ),
            (
                [wid, gun as f32, 0.05],
                DVec3::new(0.0, gun * 0.5, len as f64 * 0.5),
                side,
            ),
            (
                [wid, gun as f32, 0.05],
                DVec3::new(0.0, gun * 0.5, -len as f64 * 0.5),
                side,
            ),
            (
                [wid, 0.05, 0.26],
                DVec3::new(0.0, deck + 0.42, 0.06),
                0x7a5a3a,
            ),
        ],
    );
}

fn water(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        FISH, HAUL, IN_BOAT, ROPE_HEIGHT, ROPE_X, ROW, SIT_EDGE, SKIP, WATER_BELOW_BANK,
        WATER_BELOW_DECK,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("WATER_OFF").is_ok();
    let film = std::env::var("WATER_FILM").is_ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(80 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    // The water at the stage's ground (just over it), the bank a slab behind z = 0 standing
    // out of it.
    let bank = WATER_BELOW_BANK as f64;
    let deck = WATER_BELOW_DECK as f64;
    let wt = Transform::from_xyz(0.0, 0.004, 20.0);
    s.app.world.spawn((
        wt,
        GlobalTransform::from(wt),
        MeshRenderer::new(
            Shape::Plane {
                size: [80.0, 40.0],
                subdivisions: 1,
            },
            StandardMaterial::hex(0x2c4a50).with_roughness(0.12),
        ),
    ));
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        true,
        &[
            (
                [40.0, bank as f32, 12.0],
                DVec3::new(0.0, bank * 0.5, -6.0),
                0x6b6250,
            ),
            // A grassy top.
            (
                [40.0, 0.02, 11.9],
                DVec3::new(0.0, bank + 0.01, -6.05),
                0x4f5a34,
            ),
        ],
    );
    let toward_water = std::f32::consts::PI;
    let fisher = spawn(&mut s, 3, DVec3::new(-2.6, bank, -0.3), toward_water + 0.25);
    let sitter = spawn(&mut s, 2, DVec3::new(-1.1, bank, 0.0), toward_water);
    let skipper = spawn(&mut s, 11, DVec3::new(0.4, bank, -0.2), toward_water - 0.5);
    // A rowing boat along x, its rower facing the stern (-x).
    let row_at = DVec3::new(2.4, 0.0, 2.6);
    rowboat(&mut s, row_at, std::f32::consts::FRAC_PI_2, deck);
    let rower = spawn(
        &mut s,
        1,
        row_at + DVec3::new(0.0, deck, 0.0),
        std::f32::consts::FRAC_PI_2,
    );
    // Another out on the left along z, its fisher sitting side-on over the gunwale.
    let boat_at = DVec3::new(-3.2, 0.0, 3.4);
    rowboat(&mut s, boat_at, 0.2, deck);
    let boat_fisher = spawn(
        &mut s,
        5,
        boat_at + DVec3::new(0.0, deck, 0.0),
        -std::f32::consts::FRAC_PI_2 + 0.2,
    );
    // A rope ferry: a punt crossing out from the bank along z under a rope from a post on
    // the bank, its hauler facing out across (toward the camera) with the rope at its right.
    let ferry_at = DVec3::new(7.0, 0.0, 3.0);
    boxes(
        &mut s,
        ferry_at,
        0.0,
        true,
        &[(
            [1.8, 0.12, 2.8],
            DVec3::new(0.0, deck - 0.06, 0.0),
            0x6e5034,
        )],
    );
    boxes(
        &mut s,
        ferry_at,
        0.0,
        false,
        &[
            (
                [0.06, 0.22, 2.8],
                DVec3::new(0.9, deck + 0.05, 0.0),
                0x5a3d26,
            ),
            (
                [0.06, 0.22, 2.8],
                DVec3::new(-0.9, deck + 0.05, 0.0),
                0x5a3d26,
            ),
        ],
    );
    let rope_y = deck + ROPE_HEIGHT as f64;
    let rope_x = ferry_at.x - ROPE_X as f64;
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[
            (
                [0.024, 0.024, 30.0],
                DVec3::new(rope_x, rope_y, 14.4),
                0xb59a6a,
            ),
            (
                [0.16, 1.4, 0.16],
                DVec3::new(rope_x, bank + 0.7, -0.7),
                0x4a3320,
            ),
        ],
    );
    let hauler = spawn(
        &mut s,
        6,
        ferry_at + DVec3::new(0.0, deck, 0.0),
        std::f32::consts::PI,
    );
    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let secs = 9.0;
    let stills = [
        ("wide", 3.0),
        ("bank", 4.9),
        ("fish", 2.5),
        ("strike", 4.25),
        ("reel", 5.9),
        ("edge", 3.2),
        ("skip", 1.8),
        ("stoop", 2.65),
        ("skip_set", 1.35),
        ("skip_follow", 2.1),
        ("row1", 4.0),
        ("row2", 4.9),
        ("boat_fish", 3.6),
        ("boat_strike", 6.6),
        ("haul", 3.0),
        ("haul2", 3.4),
    ];
    let frames = (secs / STEP).round() as usize;
    let throws = [1.0, 4.6, 8.0];
    let reels = [(4.0, fisher), (6.4, boat_fisher)];
    for f in 0..=frames {
        if !off {
            set(&mut s, fisher, FISH, 1.0);
            set(&mut s, sitter, SIT_EDGE, 1.0);
            set(&mut s, skipper, SKIP, 1.0);
            set(&mut s, rower, ROW, 1.0);
            set(&mut s, rower, IN_BOAT, 1.0);
            set(&mut s, boat_fisher, FISH, 1.0);
            set(&mut s, boat_fisher, IN_BOAT, 1.0);
            set(&mut s, hauler, HAUL, 1.0);
            let now = |at: f64| f == (at / STEP).round() as usize;
            for at in throws {
                if now(at) {
                    s.app.world.write_message(AnimationTrigger {
                        entity: skipper,
                        name: "throw".into(),
                    });
                }
            }
            for (at, e) in reels {
                if now(at) {
                    s.app.world.write_message(AnimationTrigger {
                        entity: e,
                        name: "reel".into(),
                    });
                }
            }
        }
        s.app.update();
        if film && f % 2 == 0 {
            s.shoot(
                &out.join(format!("water_{:03}.png", f / 2)),
                DVec3::new(0.6, 2.6, 10.5),
                DVec3::new(0.6, 0.7, 0.8),
            );
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if f != (at / STEP).round() as usize {
                continue;
            }
            let near = |s: &Stage, e: Entity, side: DVec3, up: f64, look: f64| {
                let p = s.at(e);
                (p + side + DVec3::Y * up, p + DVec3::Y * look)
            };
            let (eye, target) = match name {
                "wide" => (DVec3::new(0.6, 2.6, 10.5), DVec3::new(0.6, 0.7, 0.8)),
                // Along the bank from the water off its left end, the boats beyond.
                "bank" => (DVec3::new(-7.4, 1.7, 5.2), DVec3::new(-0.4, 0.8, 0.6)),
                // From down the bank, the rod out over the water.
                "fish" | "strike" | "reel" => near(&s, fisher, DVec3::new(2.6, 0.0, 2.6), 1.2, 1.5),
                "edge" => near(&s, sitter, DVec3::new(1.4, 0.0, 2.6), 0.5, 0.35),
                "skip" | "stoop" | "skip_set" | "skip_follow" => {
                    near(&s, skipper, DVec3::new(0.6, 0.0, 3.2), 0.6, 0.7)
                }
                // From off the beam, the oars swept.
                "row1" | "row2" => near(&s, rower, DVec3::new(-2.6, 0.0, 3.4), 2.0, 0.5),
                "boat_fish" | "boat_strike" => {
                    near(&s, boat_fisher, DVec3::new(3.2, 0.0, 2.6), 1.3, 1.0)
                }
                _ => near(&s, hauler, DVec3::new(0.6, 0.0, 3.8), 0.6, 1.1),
            };
            // Framed for 16:9: back off for a narrower picture.
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}

fn market(models: &std::path::Path, out: &std::path::Path, width: u32, height: u32) {
    use engine_anim::build::humanoid::{
        BASKET, JEER, PELT_RELEASE, SELL, STOCKS, STOCKS_NECK, STOCKS_SEAT,
    };
    use engine_world::animation::AnimationTrigger;
    std::fs::create_dir_all(out).expect("output directory");
    let off = std::env::var("MARKET_OFF").is_ok();
    let film = std::env::var("MARKET_FILM").is_ok();
    // `MARKET_ONLY=give,pay` takes just those stills.
    let only = std::env::var("MARKET_ONLY").ok();
    let mut s = stage(width, height);
    let people = merry_people(models);
    let spawn = |s: &mut Stage, i: usize, p: DVec3, yaw: f32| {
        let (path, h) = &people[i];
        let e = s.person(
            p,
            BodyRequest::human(100 + i as u64)
                .with_model(path.clone())
                .with_height(*h),
        );
        s.app.world.get_mut::<Transform>(e).unwrap().rotation = Quat::from_rotation_y(yaw);
        e
    };
    let yaw_to = |from: DVec3, to: DVec3| {
        let d = to - from;
        (-d.x).atan2(-d.z) as f32
    };
    // A cobbled square.
    boxes(
        &mut s,
        DVec3::ZERO,
        0.0,
        false,
        &[([30.0, 0.01, 20.0], DVec3::new(0.0, 0.005, -2.0), 0x7d7468)],
    );
    // Two stalls facing the square (+z): a counter, an awning on posts, wares on the counter.
    let stalls = [DVec3::new(-5.2, 0.0, -1.6), DVec3::new(-2.2, 0.0, -2.2)];
    for (n, &at) in stalls.iter().enumerate() {
        let cloth = [0xa8433a, 0x3f6a8a][n];
        boxes(
            &mut s,
            at,
            0.0,
            false,
            &[
                ([1.9, 0.9, 0.6], DVec3::new(0.0, 0.45, 0.42), 0x6e5034),
                ([2.1, 0.05, 1.5], DVec3::new(0.0, 2.25, 0.25), cloth),
                ([0.08, 2.25, 0.08], DVec3::new(-0.98, 1.12, 0.95), 0x4a3320),
                ([0.08, 2.25, 0.08], DVec3::new(0.98, 1.12, 0.95), 0x4a3320),
                ([0.08, 2.25, 0.08], DVec3::new(-0.98, 1.12, -0.4), 0x4a3320),
                ([0.08, 2.25, 0.08], DVec3::new(0.98, 1.12, -0.4), 0x4a3320),
                ([0.4, 0.12, 0.3], DVec3::new(-0.5, 0.96, 0.45), 0xc9a066),
                ([0.3, 0.1, 0.25], DVec3::new(0.55, 0.95, 0.4), 0x8aa04a),
            ],
        );
    }
    let holders = [(9, stalls[0]), (0, stalls[1])].map(|(i, at)| {
        spawn(
            &mut s,
            i,
            at + DVec3::new(0.0, 0.0, -0.1),
            std::f32::consts::PI,
        )
    });
    // A shopper at each counter (1.35 m out, facing in), one with a basket already; a girl
    // waiting a step back at the first.
    let shoppers = [(2, stalls[0]), (1, stalls[1])]
        .map(|(i, at)| spawn(&mut s, i, at + DVec3::new(0.0, 0.0, 1.35), 0.0));
    let waiting = spawn(&mut s, 4, stalls[0] + DVec3::new(1.2, 0.0, 2.35), -0.4);
    // The stocks, facing +x across the square: a low seat, two posts, the board at the neck.
    let stocks_at = DVec3::new(2.4, 0.0, -1.0);
    let stocks_yaw = -std::f32::consts::FRAC_PI_2;
    let facing = DVec3::X;
    let (culprit_i, culprit_h) = (3usize, people[3].1 as f64);
    // The boards where this body's neck sits in the stocks (measured; a standard body's is
    // `STOCKS_NECK`).
    let k = culprit_h / 1.8;
    let neck = DVec3::new(0.0, 0.955, -0.29) * (k / 1.0167);
    let _ = STOCKS_NECK;
    boxes(
        &mut s,
        stocks_at,
        stocks_yaw,
        false,
        &[
            (
                [1.3, 0.06, 0.34],
                DVec3::new(0.0, STOCKS_SEAT as f64 * k - 0.03, 0.08),
                0x6e5034,
            ),
            ([0.1, 1.15, 0.1], DVec3::new(-0.62, 0.575, neck.z), 0x4a3320),
            ([0.1, 1.15, 0.1], DVec3::new(0.62, 0.575, neck.z), 0x4a3320),
            (
                [1.34, 0.19, 0.08],
                DVec3::new(0.0, neck.y + 0.1, neck.z),
                0x7a5a3a,
            ),
            (
                [1.34, 0.19, 0.08],
                DVec3::new(0.0, neck.y - 0.1, neck.z),
                0x7a5a3a,
            ),
            // The seam and the three dark holes on the front face, round neck and wrists.
            (
                [1.35, 0.012, 0.082],
                DVec3::new(0.0, neck.y, neck.z),
                0x2a1d12,
            ),
            (
                [0.17, 0.15, 0.01],
                DVec3::new(0.0, neck.y, neck.z - 0.04),
                0x1a120b,
            ),
            (
                [0.11, 0.1, 0.01],
                DVec3::new(-0.27 * k, neck.y - 0.02, neck.z - 0.04),
                0x1a120b,
            ),
            (
                [0.11, 0.1, 0.01],
                DVec3::new(0.27 * k, neck.y - 0.02, neck.z - 0.04),
                0x1a120b,
            ),
        ],
    );
    let culprit = spawn(&mut s, culprit_i, stocks_at, stocks_yaw);
    let head = stocks_at + DVec3::new(-neck.z, neck.y + 0.12, 0.0);
    // The guard who locks them in, at the end of the boards; the crowd in a ragged half ring
    // out in front; kin with water.
    let guard_at = stocks_at + DVec3::new(0.62, 0.0, -0.95);
    let guard = spawn(&mut s, 7, guard_at, yaw_to(guard_at, head));
    let crowd: Vec<(Entity, DVec3)> = [
        (6, 0.0f32, 3.4),
        (10, -0.55, 3.9),
        (11, 0.55, 3.4),
        (8, -1.05, 3.4),
    ]
    .iter()
    .map(|&(i, a, r)| {
        let p = stocks_at + (Quat::from_rotation_y(a) * facing.as_vec3()).as_dvec3() * r;
        (spawn(&mut s, i, p, yaw_to(p, head)), p)
    })
    .collect();
    let kin_at = stocks_at + facing * 0.8 + DVec3::new(0.0, 0.0, 0.0);
    let kin_home = stocks_at + DVec3::new(1.0, 0.0, 1.7);
    let kin = spawn(&mut s, 5, kin_home, yaw_to(kin_home, head));
    s.ready();
    s.once = true;
    let set = |s: &mut Stage, e: Entity, name: &str, v: f32| {
        let mut p = s.app.world.get_mut::<AnimationParams>(e).unwrap();
        if p.get(name) != v {
            p.set(name, v);
        }
    };
    let trigger = |s: &mut Stage, e: Entity, name: &str| {
        s.app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let secs = 9.0;
    let stills = [
        ("wide", 3.3),
        ("square", 2.3),
        ("lock", 1.0),
        ("stocks", 2.4),
        ("throw", 2.12),
        ("flinch", 2.85),
        ("jeer", 3.5),
        // A throwaway shot first: the renderer streams new meshes (the cup, taken up at 5.4)
        // in over a few frames, and none run between shots.
        ("warm", 6.3),
        ("give", 6.6),
        ("hand_over", 3.0),
        ("pay", 3.62),
        ("basket", 1.4),
    ];
    // The crowd's throws: (seconds, who, hit).
    let throws = [
        (1.5, 0, true),
        (2.9, 2, true),
        (3.9, 1, false),
        (4.6, 3, true),
        (7.2, 0, true),
        (8.0, 2, false),
    ];
    let flight = 0.5;
    let sales = [(1.9, 0), (4.6, 1)];
    let give_at = 5.4;
    let mut pelts: Vec<(Entity, DVec3, DVec3, f64)> = Vec::new();
    let frames = (secs / STEP).round() as usize;
    for f in 0..=frames {
        let t = f as f64 * STEP;
        let now = |at: f64| f == (at / STEP).round() as usize;
        if !off {
            set(&mut s, culprit, STOCKS, 1.0);
            for &(e, _) in &crowd {
                set(&mut s, e, JEER, 1.0);
            }
            for &h in &holders {
                set(&mut s, h, SELL, 1.0);
            }
            set(&mut s, shoppers[0], BASKET, 1.0);
            set(&mut s, waiting, BASKET, 1.0);
            // The second shopper carries a basket from the first buy.
            let bought = t > sales[1].0 + 2.0;
            set(&mut s, shoppers[1], BASKET, if bought { 1.0 } else { 0.0 });
            if now(0.25) {
                trigger(&mut s, guard, "lock");
            }
            for (at, n) in sales {
                if now(at) {
                    trigger(&mut s, shoppers[n], "pay");
                    trigger(&mut s, holders[n], "hand_over");
                }
            }
            for &(at, who, hit) in &throws {
                let (e, p) = crowd[who];
                if now(at) {
                    trigger(&mut s, e, "throw");
                }
                if now(at + PELT_RELEASE as f64) {
                    // From the hand up over the shoulder, to the head or wide of it.
                    let k = people[[6, 10, 11, 8][who]].1 as f64 / 1.8;
                    let ahead = (head - p).with_y(0.0).normalize();
                    let right = DVec3::new(-ahead.z, 0.0, ahead.x);
                    let from = p + ahead * 0.42 * k + right * 0.22 * k + DVec3::Y * 1.6 * k;
                    let to = if hit {
                        head
                    } else {
                        head + DVec3::new(0.0, -0.5, 0.0) - ahead * 0.6 + right * 0.5
                    };
                    let tt = Transform::from_translation(from);
                    let ball = s
                        .app
                        .world
                        .spawn((
                            tt,
                            GlobalTransform::from(tt),
                            MeshRenderer::new(
                                Shape::Sphere {
                                    radius: 0.05,
                                    segments: 10,
                                },
                                StandardMaterial::hex(0x6b7a3a).with_roughness(0.9),
                            ),
                        ))
                        .id();
                    pelts.push((ball, from, to, t));
                }
                if hit && now(at + PELT_RELEASE as f64 + flight - 0.18) {
                    trigger(&mut s, culprit, "flinch");
                }
            }
            // Kin come up with water, give it, and step back.
            let kin_p = if (give_at - 1.0..give_at + 4.0).contains(&t) {
                kin_at
            } else {
                kin_home
            };
            {
                let mut tf = s.app.world.get_mut::<Transform>(kin).unwrap();
                tf.translation = kin_p;
                tf.rotation = Quat::from_rotation_y(yaw_to(kin_p, head));
            }
            if now(give_at) {
                trigger(&mut s, kin, "give");
            }
            if now(give_at + 0.7) {
                trigger(&mut s, culprit, "drink");
            }
        }
        // Pelts in the air: a low arc, then gone.
        pelts.retain(|&(ball, from, to, at)| {
            let u = ((t - at) / flight).clamp(0.0, 1.0);
            let up = 4.0 * u * (1.0 - u) * (0.25 + 0.08 * from.distance(to));
            let p = from.lerp(to, u) + DVec3::Y * up;
            let keep = t - at < flight + 0.05;
            if let Ok(mut e) = s.app.world.get_entity_mut(ball) {
                if keep {
                    let tt = Transform::from_translation(p);
                    e.insert((tt, GlobalTransform::from(tt)));
                } else {
                    e.despawn();
                }
            }
            keep
        });
        s.app.update();
        if std::env::var("MARKET_DEBUG").is_ok() && (now(1.0) || now(3.0) || now(6.6)) {
            let w = &s.app.world;
            let a = w.get::<engine_anim::Animator>(culprit).unwrap();
            let gt = w.get::<GlobalTransform>(culprit).unwrap();
            let i = a.skeleton.index_of("neck").unwrap();
            eprintln!("t {t} neck {:?}", a.bone_world(gt, i).0);
            let i = a.skeleton.index_of("head").unwrap();
            let (hp, hr) = a.bone_world(gt, i);
            eprintln!(
                "head {hp:?} up {:?} fwd {:?}",
                hr * Vec3::Y,
                hr * Vec3::NEG_Z
            );
            let a = w.get::<engine_anim::Animator>(kin).unwrap();
            let gt = w.get::<GlobalTransform>(kin).unwrap();
            for b in ["hips", "hand_r", "hand_l"] {
                let i = a.skeleton.index_of(b).unwrap();
                eprintln!("kin {b} {:?}", a.bone_world(gt, i).0);
            }
            let p = w.get::<AnimationParams>(kin).unwrap();
            eprintln!("kin giving {}", p.get("giving_water"));
            let p = w.get::<AnimationParams>(holders[0]).unwrap();
            eprintln!(
                "holder ware {} sell {}",
                p.get("holding_ware"),
                p.get("selling")
            );
        }
        // The film opens on the stocks (locked in, the first pelt), drifts over to the stalls
        // for the second sale, and back for the water and the last pelts.
        let (stocks_view, stalls_view) = (DVec3::new(3.6, 0.9, -0.8), DVec3::new(-3.4, 0.9, -1.8));
        let pan = |a: f64, b: f64| {
            let u = ((t - a) / (b - a)).clamp(0.0, 1.0);
            u * u * (3.0 - 2.0 * u)
        };
        let film_target = stocks_view.lerp(stalls_view, pan(1.7, 3.2) - pan(4.9, 6.0));
        let film_eye = film_target + DVec3::new(0.6, 1.9, 6.0);
        if film && f % 2 == 0 {
            s.shoot(
                &out.join(format!("market_{:03}.png", f / 2)),
                film_eye,
                film_target,
            );
        }
        if film {
            continue;
        }
        for &(name, at) in &stills {
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n == name))
            {
                continue;
            }
            if f != (at / STEP).round() as usize {
                continue;
            }
            let see = |e: Entity, side: DVec3, up: f64, look: f64| {
                let p = s.at(e);
                (p + side + DVec3::Y * up, p + DVec3::Y * look)
            };
            let (eye, target) = match name {
                "wide" => (DVec3::new(-0.6, 3.0, 9.4), DVec3::new(-0.6, 0.9, -1.0)),
                // Over the crowd's shoulders to the one in the stocks.
                "square" => (
                    stocks_at + DVec3::new(4.4, 1.9, 4.4),
                    stocks_at + DVec3::new(1.1, 0.9, 0.0),
                ),
                // Three-quarters on to the face in the boards.
                // From the kin's left, the side the cup sits (inside the right fist).
                "give" => (
                    head + DVec3::new(0.35, 0.35, 1.5),
                    head + DVec3::new(0.2, -0.08, 0.0),
                ),
                "stocks" | "flinch" => (
                    head + DVec3::new(2.0, 0.1, 0.9),
                    head + DVec3::new(0.1, -0.25, 0.0),
                ),
                "lock" => (
                    head + DVec3::new(1.4, 0.4, 1.9),
                    head + DVec3::new(0.0, 0.0, -0.4),
                ),
                "throw" => see(crowd[0].0, DVec3::new(-1.6, 0.0, 2.8), 1.4, 1.3),
                "jeer" => (
                    stocks_at + DVec3::new(2.4, 1.5, 4.6),
                    stocks_at + DVec3::new(3.3, 1.1, -0.2),
                ),
                "hand_over" | "pay" => {
                    let mid = (s.at(shoppers[0]) + s.at(holders[0])) * 0.5;
                    (mid + DVec3::new(1.0, 1.4, 2.7), mid + DVec3::Y * 1.05)
                }
                _ => see(shoppers[0], DVec3::new(-2.0, 0.0, 1.4), 1.3, 1.0),
            };
            // Framed for 16:9: back off for a narrower picture.
            let narrow = (16.0 / 9.0 * height as f64 / width as f64)
                .max(1.0)
                .powf(0.8);
            let eye = target + (eye - target) * narrow;
            s.shoot(&out.join(format!("{name}.png")), eye, target);
        }
    }
}
