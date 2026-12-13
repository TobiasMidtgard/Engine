# engine_fire — Fire

**Owner:** Fire and smoke. **Status:** first full version: spreading ground fires, burning
objects, embers and spot fires, flames, scorch, light, heat, smoke emission and damage.

## What it does

- **Ground fires** spread through fuel on a sparse grid of 0.5 m cells that exists only where
  something is burning (32 × 32-cell tiles, created as the fire reaches them). Each cell holds
  fuel (kind, load in kg/m², moisture), absorbed heat, flame intensity, coals, scorch and the
  ground height. Every step, burning cells heat the fuel around them through a kernel that
  leans with the local wind (`WindField`), so fires run downwind, creep on their flanks and
  barely back into the wind. It also tilts with the ground under each tile (a plane fitted to
  the cells' heights): heat reaches farther and stronger up a slope, so fires run uphill
  (about twice as fast for every 10°, McArthur's rule) and slow to a creep going down. A cell
  ignites once it has absorbed the energy to heat its fuel and boil off its water. Calibrated
  against CSIRO grassland spread: about 0.05 m/s in still air, 0.6 m/s at 3 m/s wind, 2 m/s at
  10 m/s (`field::tests::calibrate`); 1.9× at 10° upslope, 3.6× at 20°, 0.4× at 10° downslope
  (`field::tests::fire_runs_uphill_and_slows_downhill`).
- **Fuel** comes from the ground material (`SurfaceMaterials`: grass, leaves and wood burn;
  rock, sand, water don't) or from `FuelPatch` components that override it in an area: a dry
  meadow, a forest floor of litter, brush, or a firebreak (`FuelKind::None`).
- **Moisture** matters the way it does in reality: wet fuel needs more heat to ignite and
  burns weaker (Rothermel damping), and above the fuel's extinction moisture it won't carry a
  fire at all. Rain soaks fuel and puts fires out; dry weather dries dead fuel toward the
  humidity's equilibrium. Green fuel (placed at moisture 0.3 or more, like a watered lawn or a
  living hedge) dries back to its own moisture instead, so a green firebreak stays green.
  Puddles, snow and surface wetness (`SurfaceLayers`) count too.
- **Burnout and regrowth:** fuel burns down to glowing coals, then black scorch. With
  `regrow_secs` the char fades and the fuel grows back.
- **Objects** with a `Combustible` (trees, walls, crates, hay) heat up from the ground fire,
  from radiant heat of other fires and from flames touching them, ignite at their ignition
  temperature, burn through their fuel and smolder out. While burning they heat the ground
  (a burning tree lights the grass under it), throw embers, smoke and light. Their flames fill
  a `FlameShape` (a trunk, a crown). `Charring` darkens and shrinks simple props as they burn:
  once well charred a solid thing (a trunk, a log, a bale, a shed's boards) turns to black
  alligator char (`char_cracks`, a 1 m triplanar tile) glowing orange only in its seams, in
  patches, while leaves scorch, blacken and burn away without glowing. A fire's light is as
  wide as the flames it stands for (`FireLightTarget::size_m`), so close by it lights as they
  do, not as a point.
  `ContainedFire` is a campfire, brazier or torch that never spreads; `perpetual` keeps it lit.
- **Kept fires of a house** (`hearth.rs`): `hearth(width_m, outlet)` is a fireplace's fire,
  already burning well, and `forge(outlet)` a smithy's coals whose `Bellows` make them flare
  every few seconds. A kept fire lights and warms its room but never sets it alight or fills
  its smoke layer (rooms count only fires that are not `ContainedFire`), and with a `Flue` its
  smoke leaves at the chimney's top (`outlet`, in the fire's frame), pale and slow, not where
  it burns: its smoke and the steam and tar that condense over a chimney on a cool evening
  (`Flue::plume`, 0.9 of the wood burnt for a fireplace). `Firewood` lays split logs on a bed
  of charcoal in the firebox (the flames stand on them; front toward −Z), or a forge's coals,
  and the fire's light shines from the mouth of the firebox, so the box's sooty walls stay
  dark behind the flames.
- **Torches, lanterns and candles** (`lamps.rs`): a `Lamp` (`Lamp::torch()`, `lantern()`,
  `candle()`) is a real small fire that burns its fuel down (a pitch torch 40 min, a lantern
  8 h of oil, a candle 5 h), lights the scene with a flickering lamp light and draws its own
  flames: a torch's head burns all over and smokes; lanterns and candles burn as one steady
  teardrop, blue at the root. It reads the air going past it (the wind less its own
  velocity): a torch left still burns low and guttering and flares when carried or swung
  (at about 1.2 m/s, as torches were waved to keep them going), a gale flattens it; a
  candle goes out above about 3 m/s; a lantern's glass shields it. Dropped hard (falling
  and stopped by more than 3.5 m/s) a lantern breaks and its burning oil spills (outdoors a
  `FireCommand::Splash` that soaks into the ground and burns off in seconds, setting dry
  grass under it alight; indoors it starts the room's fire). A torch lying on the ground
  for 1.5 s lights the grass or floor under it, and heats what burns within its reach.
  `lamp_meshes(world)` gives meshes for all three (front -Z, flame at `Lamp::flame`).
- **Embers** are lofted by the plume, carried by the wind and can start spot fires where they
  land, which is how fires jump roads.
- **Flame volumes** (`volume.rs`; `FireSettings::volumes`, off by default): the compact
  burning things (a
  campfire, a torch, a crate, a bale, a trunk: flames up to `volume_widest_m` in radius)
  that show largest near the camera burn as gas. Each gets a box of cells (88 × 88 × 88,
  sized to its flames, up to `volume_slots` at once) in which fuel gas comes off the burning
  thing's skin (a dome over it) in separate jets, each a short crack, so a wood fire stands
  as many flames and not one column. A crack stays where it is and only blows harder and
  softer (now and then one goes out for a while): a flame's foot does not wander.
  A fire of logs says where its logs lie (`FlameLines`: segments in the entity's frame, and
  for a split log which way its bark faces and how much of the round it keeps;
  `props::campfire_flame_lines` for the campfire prop). The volume draws that wood into its
  cells (`Slot::wood`: which cells are wood, which are its skin, how far each cell is from
  the nearest wood): the gas comes out of cracks in the skin of each log's upper sides,
  where the log lies in the fire, and a little off the embers heaped under the logs, and
  nowhere else, so every flame stands on something that burns; and the logs stand in the
  gas's way, so flames go round them.
  The gas burns where it is hot and finds air, swells as it heats, makes soot where it is
  short of air, rises, sways and cools, on the GPU at 60
  steps a second (`shaders/flame_sim.wgsl`: MacCormack advection, buoyancy, vortex
  confinement, thermal expansion, a pressure solve round the ground, the wood and a solid
  burning thing). Eddies smaller than a cell fold air into the gas as it rises (slowly at
  the wood, where a flame is smooth, and fully a hand away from it): that air burns the
  fuel the gas carries and cools what has none left, so a tongue lasts as long as its fuel
  and ends in a point where that runs out; a pocket that tears off burns out as it rises.
  The picture is a march through the box
  (`shaders/flame_volume.wgsl`) that draws a flame as what it is to the eye, thin bright
  sheets: the gas is folded sideways by noise far taller than it is wide (which rises with
  the gas and whips more toward the tips, and not at all at the wood a flame stands on;
  the noise rises as hot gas does, a quarter as fast at the foot as at the tip and drawn
  out on the way; `volume_detail`), it glows only where it is hot
  enough, with the edge found exactly between two steps (crisp at any distance), the heat
  it takes to glow climbs with height unevenly so the fire ends in separate tongues, and
  inside the flame thin curtains glow strongly with a weak glow between them. The colour
  is the thickness of glowing soot along the line of sight, exposed as film takes it (thin
  veils red and orange, bodies yellow, a fire's heart near white; `spectrum.rs` for the
  soot's glow); flames are part see-through, so the wood shows behind them, and cooled soot
  is thin smoke lit by the sky. The noise is one small repeating texture
  (`volume::fold_noise`), six lookups a step inside a flame. Near a flame's edge and inside it the
  gas is read as a quadratic spline over three layers of cells up and down (`state_smooth`,
  two more lookups a step there): blended between two layers alone, a thin leaning sheet
  showed level stripes a cell apart. `volume_pace` is the clock of
  the jets, the tongues' heights and the gusts: at 1 the fire changes shape almost every
  frame, at the default 0.3 a tongue keeps its place for a few seconds and the fire holds
  its shape from frame to frame as the sprites do. The fire simulation still decides what
  burns and how tall its flames stand; a box follows its fire, fades in as its flames stand up, and goes
  when the fire is out or far (`volume_range_m`). Fires without a box are drawn as sprites,
  and so are wide fires (a crown, a roof), whose flames the cells of a box show less finely
  than sprites do, and ground fire: a front is tens of meters long and a box a few, and low
  flames are only a few cells of one (`volume_ground` gives the tall flames of a front
  boxes too).
- **Sprites:** the other flames are camera-facing sprites, leaning with the wind, that play a flame
  flipbook: a small 2D fire simulation (`flipbook.rs`: fuel, combustion, buoyancy, vortex
  confinement, MacCormack advection) run once at startup on a worker thread and recorded into
  a looping 64 × 128 × 96 texture, so flames neck in at the base, lick and shed tongues the
  way real ones do. Each sprite plays it from its own point, at its own pace (taller flames
  flicker slower, as √height), some mirrored. Color is blackbody (deep red tips to a yellow
  core) with soot at the tips; brightness follows the camera's exposure within limits, so
  flames show by day and stay orange at night instead of burning out to white. Heat haze bends
  the scene above them. A grass fire's flames stand along its leading edge: cells within two
  of unburnt fuel draw tall, bright flames, the band still burning behind them only a
  scattered few, lower and narrower, with black stubble showing between, and flames whose
  fuel is gone mostly none (one sprite per cell, every one alike, read as an orange carpet).
  Embers are motion-blurred streaks; a screen-space decal chars the
  ground (and the grass on it), with ragged edges, glowing coal cracks and the burning litter
  under the flames (only while it has fuel). The coals' and litter's patterns scale their glow
  after its cap, so where they blur together (far off, or seen low) the ground shows their
  dim average rather than a smooth red sheet, and seen low they fade further, hidden by the
  stubble. Burning grass glows at the cut ends of some blades, softly capped. Point lights waver with the fire: each stays with one fire, eases in and
  out, and wavers about ±12 % at the rate its flames puff (about 1.5/√D Hz, some 2 Hz for a
  hearth, under 1 Hz for a burning house), while the light itself stays put
  (a point light that moves redraws its shadows with dark blotches for a frame or two).

- **Buildings on fire, room by room** (`rooms.rs`): every indoor `Room` holds a hot smoke
  layer under its ceiling, as fire engineers' zone models do (CFAST, BRANZFIRE). Plumes take
  in air on the way up (NFPA 92), the layer deepens and pours out of doors and windows once it
  reaches down past their tops, rises up stairwells and hatches into the room above (so an
  upper floor fills first), and never flows down into a cellar. Its heat and glow light the
  furniture in it (flashover near 600 °C); timber walls and ceilings (`FireRoom`) catch and
  burn; a room burns only as fast as its openings let air in (Kawagoe), and the rest comes out
  as flames out of its windows (Law's heights) that climb the front and take the next room.
  Rollover: from about 500 °C the layer's underside burns, flames running out under the
  ceiling from where the biggest fire's plume strikes it and reaching the walls by about
  700 °C; at flashover the whole layer burns. They are drawn as one sheet per room (tiles
  that blend into each other, `ceiling_sheet` in flames.wgsl): turbulent tongues carried
  outward with the ceiling jet, ragged fingers at their front, hanging down into the room
  with depth that shifts as the camera moves, dark smoke between them.
  Linings char as they burn (Eurocode 5 rates); once about a third of a room's boards
  gone they read as black alligator char (`char_boards`, a 2 m tile of 12 boards) whose
  cracks and board joints glow in patches while the room is fierce, flames come out through
  its outside walls, and a top room's fire comes up through the roof (2 to 5 m flames).
  Past 70% burnt, box linings (`Shape::Cuboid`) break down (`ruin`): walls to rows of ragged
  charred stubs, ceilings and roofs fall through board by board (floors on the ground stay),
  and what fell lies in heaps on the floor below (lower still where that floor fell too, as
  do the room's furniture and anything else standing on it). A quarter of the burnt wood is
  embers (`RoomFire::embers_kg`, burning away over about an hour at the room's pace): the
  heaps (`textures::ash_embers`: drifts of grey ash over black cracked char, glowing in the
  cracks only in sparse hot pockets) glow, breathing with the wind, give off thin grey wisps and a small flame when a
  gust fans them, and light the ruin dull red. A room with no roof left over it becomes a
  roofless ruin: fire sets its `Room` to not indoor (`Unroofed`), so its smoke goes straight
  out and rain and sky reach it; `fire.reset` and loads put the roof back. Stone walls and
  chimneys, which are no linings, stand.
  Glass breaks at 350 °C, shutters and doors burn through. Checked against McCaffrey,
  Quintiere and Harkleroad's measured room temperatures (within 20%). `Timber` beams char
  (Butler, by the heat on them) and fall; `Flour` sacks flash into fireballs. Hot smoke at
  head height hurts (`FireVulnerable`). `FireRoom::pace` runs a building's fire faster for a
  story. `fire.ignite_room {"room": name}` starts a fire on a room's floor; stories hear
  `StoryEvent`s `room_on_fire`, `room_flashover`, `beam_falls` and `flour_flash` (place: the
  room). A flour flash's fireball burns whoever stands in it (Fire damage, up to three times a
  fire's, its sack as the source). Heat
  from a burning thing reaches only its own room, and a fire indoors never lights the ground.
  Flames and embers are drawn after the smoke, each dimmed by the smoke between it and the
  camera only (its light before the tone cap, so a flame still shows through smoke that
  hides the rest of the room). Smoke from a fire indoors is black and as hot as its room's
  gas, so the smoke module draws a flashed-over room's gas burning.
  Saves keep building fires (`FireSave`, registered with `save_resource`): each room's smoke
  layer, lining, flashover and alight, every burning or burnt object (`Burning`,
  `Combustible`, `Timber` char and fallen beams, flashed `Flour`), started floor fires and
  opened windows. A load puts every building fire out, makes what burnt whole, then sets the
  saved fire back; `fire.reset` does the first half alone. The ground fire and smoke already in
  the air are not kept.
  Demo: `cargo run -p showcase --example house_fire --release`.

### Water

A villager's bucket, a water spell or a pump's jet (`engine_world::Douse`, or
`FireCommand::Douse` / `fire.douse {at, kg, radius}`) puts fire out by cooling it: each kg that
reaches the flames takes about 2.6 MJ to boil. Thrown water reaches the fire only in part
(about 0.3; the rest splashes past). What lands on a burning thing knocks its flames down at
once (as much heat as a few seconds of the fire's own), boils some away on the hot char (a
burst of white steam) and stays on it as a film (`Burning::water_kg`) that keeps the surface it
covers from burning, while 15 % of the fire's heat, fed back to its fuel, boils the film away.
Wet coals stop glowing. So two buckets put out a burning chair, a burning cart of firewood
takes a bucket line of three throwing for a minute and flares back between buckets, and
nothing a village throws saves a room ablaze from wall to wall. Thrown into a burning room,
some water boils off in its hot layer, the rest wets its walls and floor; outdoors it wets the
ground. A bucket puts out a torch or a candle; a lantern behind glass needs a good soaking.

## Contracts

Reads: `IgniteRequest`, `Douse`, hot `WorldImpulse` (explosions), `WindField`, `WeatherState` (rain,
humidity, temperature), `SurfaceLayers` (wetness, puddles, snow), `Ground`, `Water`,
`SurfaceMaterials`, `Combustible`, `FocusPoints`, `Indoors` (rooms and portals: buildings burn room by room).

Writes: `HeatField` (°C, decays when nothing keeps it hot), `SurfaceLayers::scorch` (so
foliage can show burnt grass), `SmokeEmission` (per 2 × 2 m block of burning ground and per
burning object, with mass, temperature and darkness: white steam from wet fuel, grey-brown smoke from
grass and darker from wood, about as much light as real biomass smoke absorbs; `smoke_yield` 0.025 kg per kg burned, about what open wood fires give; burning
ground gives that times its fuel's `smoke_share`, 0.25 for fast, clean-burning grass, so a grass front's smoke is a veil the flames and hills show through),
`DamageEvent` (kind `Fire`) for anything with `FireVulnerable` or a
`CharacterController` standing in flames, `WindField` updrafts over big fires,
`Combustible::state` (owners react: foliage swaps a burnt tree, destruction drops a beam),
`Portal::open`/`glass` (windows that broke and doors that burnt through stand open).

Follows `WorldShift`: in `WorldShiftSet::Apply` the fire field moves its origin and ground
heights (exact at any distance; a shift that turns the world resamples it into the new frame,
nearest cell, and the cells it newly covers get their fuel at the next step), and embers,
pending spot-fire landings, placed `FuelPatch`es, light targets and queued `fire.*` commands
move with the world. Patches a shift moved are not refueled.

## Using it

```rust,ignore
// Light a fire (or send an IgniteRequest, or an explosion with heat).
world.write_message(IgniteRequest { position, radius: 1.5, temperature_c: 900.0, source: None });

// A dry meadow that regrows two minutes after it burns, with a gravel road through it.
commands.spawn((Transform::from_xyz(0.0, 0.0, 0.0),
    FuelPatch::grass(PatchShape::Rect { half_extents: [30.0, 20.0] }).with_regrow(120.0)));
commands.spawn((Transform::from_xyz(10.0, 0.0, 0.0),
    FuelPatch::firebreak(PatchShape::Rect { half_extents: [1.5, 20.0] }).with_priority(10)));

// A tree whose crown can burn.
commands.spawn((transform, Combustible { fuel_kg: 40.0, moisture: 0.3, ..default() },
    FlameShape { radius: 2.3, height: 5.0, offset: [0.0, -2.0, 0.0] },
    Charring { shrink: 0.55, ..default() }));
```

```rust,ignore
// A cottage's hearth on its hearthstone, its chimney's top 5.3 m up and 0.2 m back; a forge.
commands.spawn((engine_fire::hearth(1.1, Vec3::new(0.0, 5.3, 0.2)), Transform::from_translation(at)));
commands.spawn((engine_fire::forge(Vec3::new(0.0, 3.6, 0.05)), Transform::from_translation(coals)));
// A lantern on its hook and a watchman's torch (a child of his hand, so it moves with him).
let meshes = engine_fire::lamps::lamp_meshes(world);
world.spawn((Lamp::lantern(), Transform::from_translation(hook), MeshRenderer::new(meshes.lantern, iron)));
world.spawn((Lamp::torch(), Transform::default(), MeshRenderer::new(meshes.torch, wood), ChildOf(hand)));
```

AI bridge: `fire.ignite`, `fire.ignite_room`, `fire.rooms`, `fire.reset`, `fire.extinguish`, `fire.douse`, `fire.clear`, `fire.status`, `fire.sample`,
`fire.demo`; tune `FireSettings` (spread, embers, damage, lights) and the demo live.

## Demo

`demo::spawn_demo(commands, origin)` builds a 64 × 44 m meadow of dry grass (the showcase's
grass field): a fire starts at whichever edge of it faces the wind blowing at the time (west
of the road) and runs across it with the wind, stops at a gravel road and a soaked patch, lights four trees (trunk first, then the crown), a wooden
shed and hay bales, while the bales across the road survive. A campfire burns forever by the
path. Once the meadow has regrown, the next fire starts. The first fire is already 50 s along
when the demo starts so there's something to see right away. `demo::VIEWS` lists camera spots
for it (fire front, burning trees, campfire at dusk, the smoke plume, the fire at night), each
with the moment it shows: `fire.demo {"at_secs": 25}` starts a fresh fire that far along, which
the showcase tour calls on arriving at each stop (with `smoke.clear`). The jump fast-forwards
only the fire, so most stops then watch it for 20 s (`demo::WATCH_SECS`, undrawn in the tour)
while the smoke rises and drifts. A jump puts back everything the last fire left (grass, props,
embers, its random sequence), so each stop looks the same whichever stop came before it.

The grass is a `GrassMeadow` (`grass.rs`): a few hundred thousand curved, tapered blades
drawn on the GPU, thinned with distance, swaying in the wind and casting shadows, standing on
the `Ground` (hills too). It grows
only where the fuel is grass (roads and fire pits stay bare, the soaked patch is lush green)
and follows the fire field: burning blades glow at their cut ends and collapse, burnt cells
keep black stubble, and regrowth comes up green and cures to straw.

The props are procedural meshes and textures (`props.rs`, `textures.rs`), built once and
shared by key in `Assets`: grown broadleaf trees (flared, branching trunks with bark, alpha
leaf cards whose crowns scorch brown, blacken and drop out as they burn; `Foliage`), a timber
shed (framed board walls with gaps, a ledged door on strap hinges, a corrugated iron roof), round
hay bales with twine, and a campfire ring of shaped fieldstones around split logs and charcoal.
Materials carry albedo, normal, roughness/AO and an emissive mask, so charring props glow in
their cracks. The `PaintedGround` (dirt, gravel road, mud, fire-pit ash, litter) darkens to
char and ash wherever the fire map is scorched; it drapes over the `Ground` like the grass. `examples/fire_gallery.rs` renders every view
and close-ups of each prop (`fire_gallery [out_dir] [views|all] [width] [height]`; a view may
be `key@secs` to take it at another time).

`examples/fire_hill.rs` lights a fire low on a dry hillside in calm air and renders it climbing
toward the ridge (`fire_hill [out_dir] [view@secs,...] [width] [height]`): the check for slope
spread and for grass and ground that follow a hill.

`examples/hearths.rs` (showcase) is a stone cottage and a smithy at dusk, `before` with a
glowing box and a lamp as the Valley had them, `after` with `hearth` and `forge`:
`cargo run -p showcase --example hearths --release -- out after all 2560x1440`
(views lane, roofs, hearth, forge; `HEARTH_FILM=forge:90` films one).

`examples/lamps.rs` (showcase) is a village lane on a clear night: lanterns on posts (the
middle one knocked off its hook, its oil burning on the lane), a bench with three candles
and a lantern, a watchman walking with a torch and a torch dropped in the dewy verge.
`before` has glowing boxes and lamps: `cargo run -p showcase --example lamps --release --
out after all 2560x1440` (views lane, lantern, bench, torch, grass, spill; `LAMPS_FILM=lane:180`
films one, `LAMPS_EV` shifts the exposure).

`examples/buckets.rs` (showcase) is a yard at dusk: a cart of firewood and a woodpile burn,
and from 35 s four villagers throw buckets at them (steam, knockdown, flare-backs; the
woodpile goes out at once, the cart after about a minute). `before` throws the same buckets
for show only: `cargo run -p showcase --example buckets --release -- out after 34,37,52,90 all
2560x1440` (views yard, cart; `BUCKETS_FILM=34:300` films the yard, `BUCKETS_EV` shifts the
exposure).

`examples/flame_look.rs` is a bench for the flames alone (a grass fire, a campfire, a burning
crate, by day or night: `flame_look [out_dir] [secs] [views] [hour] [WxH]`); `flame_look sheet`
writes the flipbook as a contact sheet. `FLAME_SPRITES=1` turns the flame volumes off for a
picture of the sprites alone, and `FLAME_SET='{"volume_swirl":2}'` patches `FireSettings`.
`FLAME_FILM=150` writes a film: that many more frames 1/30 s apart, after each picture of
`fire_gallery` (`<view>_0000.png` ...) and in `flame_look`'s `frames` view (`film0000.png`
...), for judging how the flames move (join them with ffmpeg).

## Performance

Only tiles with fire, coals or heat are stepped, in parallel, at `sim_hz` (20 Hz) of world
time (slow motion slows the fire too). Tiles farther than `sim_radius_m` from every focus
point (or the camera) pause. A 60 × 40 m grass fire is about 10 tiles. Flame sprites merge
into 1 × 1, 2 × 2 or 4 × 4-cell blocks with distance.

A flame volume is about 36 MB of video memory at the default grid (freed when its fire goes
out) and, each step, one pass over its 680,000 cells for each of advection, burning,
divergence, `volume_iterations` pressure passes, projection and curl; the march takes half
a cell a step, skips 4-cell bricks with no flame within its folds' reach and stops at
`volume_march_steps`. All volumes share one 3.5 MB noise texture. `volume_slots: 0` or
`volumes: false` gives the sprites alone.

## Not yet

- Slope within a tile: each 16 m tile uses one fitted slope, so a ridge inside a tile counts
  as flat.
- Flame volumes on by default. The first ones were judged worse than the sprites (30 Nov
  2026: too smooth, one beam of fire); they were redrawn as thin sheets in separate
  tongues, standing along the logs, and slowed (`volume_pace`) after films showed them
  restless; on 2 Dec they were judged "way more realistic" than the sprites, with roots
  that wandered: the roots were pinned to the wood. They stay off until their cost is
  measured on a real GPU (about 300 texture lookups for a pixel a flame covers, by count;
  not yet timed).
- Wood of other fires: only the campfire prop gives `FlameLines`; a brazier, a hearth, a
  crate or a pile of planks burns from a dome over it until it says where its wood lies,
  and its flames' feet are held still only in the simulation, not in the picture's folds.
- Chimney plumes read as a ribbon only in still air (smoke's `stable_air`): on a windy or
  sunny day the billows still tear a hearth's thin smoke into puffs within a few meters.
- Gas flames for wide fires (crowns, roofs, a whole grass front): they are sprites. It
  takes finer cells than a box of this size has, or detail added below the cells.
- Flame volumes do not yet cast their own light (the fire's point lights do), throw the
  embers, or know of walls: gas passes through whatever stands in the box but the ground
  and a fire's own wood.
- Fuel from foliage instances (each grass blade or bush as fuel) once foliage exposes them.
