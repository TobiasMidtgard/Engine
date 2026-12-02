# engine_water — Water

**Owner:** Water simulation. **Status:** round 2: lakes, streams, interaction, puddles, the
test area and the showcase valley's lake and stream work end to end. Oceans and planet-scale
water come next.
Background research: `game-engine-research/graphics.md` in the project files.

## What it does

- **Lakes, pools and oceans** (`WaterBody`): wind waves from `WindField` (a fetch-limited
  spectrum of Gerstner waves, choppiness, swell), drawn on one camera-centered polar grid whose
  rings grow with distance, so a pond and a 30 km sea cost the same. Positions are re-anchored at
  the camera in f64, so waves stay smooth far from the world origin.
- **Streams, waterfalls and floods** (`FlowRegion`): shallow-water flow on a grid (virtual
  pipes): water runs downhill, pools in hollows and spills over lips. Sources and drains,
  basins filled at the start, open or walled edges. Lake bodies feed regions that overlap them (reservoirs).
  Water over a lip falls on its arc until it meets the rock: onto a ledge or into a pool it
  lands, down a face too steep to land on it clings and slides, white, and leaves it again
  where the face drops away (`FlowSim::fall_path`), so falls cascade down crevices instead of
  cutting through them. Regions step in parallel bands and skip dry ground. The bed follows
  the world: whatever stands on it in the water (a dropped crate, a boulder; from
  the physics scene, patch by patch) raises it, so the stream parts and piles up round it, and
  terrain edits re-read the ground under it. Fixed scenery that stood there when the stream
  was made is left out (the stream was laid round it).
- **Surf and swash** (`swash`): where a body meets a beach the shallow-water equations take
  over from its waves (finite volumes, HLL fluxes, hydrostatic reconstruction, on the GPU, in
  a 64 m window round the camera). The surf zone lies inside a strip set by the waves coming in
  (`Strip::for_waves`: free from where the water is twice as deep as they are high), so a swell
  shoals, steepens and breaks into bores that cross the shallows, run up the sand and drain
  back; a lake's ripples and wakes still break on the last meter. Rocks standing in it
  (`ShoreRock`) are raised in its bed: the water piles up on their weather side, wraps round
  and leaves a wake. Where it breaks (a bore's front, sheets meeting, water thrown at rock,
  two waves running into each other: the water either side closing on a cell) it
  foams, drives air under that rises as a pale cloud for a second or two, stirs sand off the
  bed and throws spray (`render/spray.rs`: clumps flown on the CPU, drawn with the falls'
  cards). `WaterSettings::sim_quality` (console: `water.quality`) sets its cells: 25, 12.5, 8
  or 6 cm; unset it follows the game's quality preset one step under the top, and it can
  change while the game runs.
  Water can be poured onto it and drawn out of it (`swash::Pour` through
  `SwashLink::add_pour`: a depth over a round patch, with its own momentum and foam; the volume
  is kept), and what it does is read back a value a meter (`SwashReach::flow_at`: depth, speed
  and level), so `WaterState::sample`, and through it everything that floats, feels a bore or a
  poured wave: a crate at the top of the swash is lifted and carried up the sand, then dragged
  back by the backwash.
- **Held water** (`held.rs`): `HeldWater` is a ball of water held in the air, for magic. It
  is drawn up out of the water under it (`HeldWater::gathered`: the sea gives up that volume,
  a rope of beads climbs to the ball), carried (`HeldMove`), and let go (`drop_with`): it
  falls, bursts into spray where it lands and pours its volume into the shallows as a wave
  that spreads, runs up the beach and breaks against other waves. The ball is drawn as clear
  water that bends what is behind it, wobbling and stretched by its speed. Console:
  `water.ball {"at": [x, y, z], "volume_m3": 4, "from": [x, y, z], "gather_s": 2.5}` (it
  answers with the ball's entity), `water.ball_move {"entity": id, "to": [x, y, z], "secs":
  1.5}`, `water.ball_drop {"entity": id, "push": [x, y, z]}`.
- **Interaction**: a fluid field follows the camera (or the first `SimulationFocus`) over the
  nearest interactive body, or the stream beside it (where rings, wakes and foam drift
  downstream with the current): shallow water on a staggered grid, so pushes make ripples that
  bend in the shallows and reflect off the shore, and bodies moving through it drag the water
  along. Their wash curls into eddies (vortex shedding behind hulls and swimmers, vorticity
  confinement keeps the swirls tight), a propeller churns, and foam rides the currents.
  `WaterSettings::current_life_s` and `swirl` tune it. It steps only the 16-cell tiles where
  something moves, in parallel: calm water costs nothing. Swimmers and waders
  (`WaterInteractor`, `GroundContact`; wakes come from how they move through the water, so one
  standing in a stream parts it), cloth, ropes, hair and paddles (`WaterDisturbance`), bullets
  (`ProjectileTrace`), blasts (`WorldImpulse`, domes from underwater charges), drops and wakes
  push it. Every splash is published as `WaterSplash` (particles, audio) and `NoiseEvent` (AI),
  including steady puffs of spray from fast boats' bows and from the foot of every waterfall
  the flow finds. The drops a splash throws (a crown round the hole, a jet up the middle after
  a fast, small entry) fly back down and ring the water and fleck it with foam where they land
  (`drops`).
- **Dispersive ripples** (`surface`): over the fluid field, the surface that is drawn and
  floated on is evolved for every wavelength at once in Fourier space (Tessendorf's eWave;
  the hybrid with a shallow-water solver is Jeschke & Wojtan 2023): long waves outrun short
  ones, a stone sends out a spreading train of rings and hulls draw Kelvin wakes, the 19.5°
  wedge of feathered crests. It is carried along streams (through a cubic, which keeps short
  waves where a bilinear trace would blur them away; a hull's own short-lived wash carries
  nothing), shut out of dry land and soaked up at the edge. The renderer runs it on the GPU and reads its
  heights back for floating things; `WaterSettings::cpu_surface` runs it on the CPU where
  there is no GPU (the GPU picks up where it left off). `ENGINE_WATER_CPU_RIPPLES=1` draws the
  field's own waves instead, to compare. It runs on two levels, the fine one over the field
  (64 m) and a coarse one of 1 m cells (256 m) feeling the lake's mean depth; waves shorter
  than 4 m belong to the fine level, longer ones to the coarse, each push going into both
  for its own band, so a boat's long transverse waves spread into its whole wake. Long hulls
  (`WaterInteractor::with_length`) press the water down in the shape of their waterline,
  pointed at the bow (a moving pressure patch, Havelock 1908) rather than pushing it away,
  so the lake neither rises nor sinks round their course; its sharp edges make the short
  divergent waves that draw the wake's V. Its waves fade by `WaterSettings::surface_damping`
  (0.05/s), so a wake rolls on across the lake.
- **Floating** (`Buoyancy`): Archimedes over a probe grid with drag and wave forces, for props
  the module moves itself (`Floating`): buoys, moored boats, debris. Physics bodies
  (`RigidBody`) float in the physics module from their real collider shapes, through the same
  `Water` query, so `Buoyancy` leaves them alone. Blasts throw floating things; hitting the
  water splashes. `Tether` moors boats and buoys.
- **Rain**: weather rain and local `RainShower`s draw rings on water and fill puddles in hollows
  (`SurfaceLayers::puddle_m`), which soak in and evaporate by material, temperature and wind.
- **Wet shores**: water wets the ground it reaches (`SurfaceLayers::wetness`): a band of dark
  sand above a lake's or sea's waterline, wider when the waves are bigger, stream banks, and the
  ground and rock round a waterfall's foot, soaked by its spray. The weather dries them as it
  dries rain. A `ShoreCover` (the jetty's deck) keeps the ground under it out of it, since
  surfaces read the wetness of the ground they stand on.
- **Rendering** (`WaterFeature`): refraction of the scene behind, depth absorption and
  scattering, caustics on the bed, screen-space and sky reflections, sun glitter, light through
  thin crests, foam (whitecaps, wakes, rapids, shorelines), soft waterlines, puddles, and an
  underwater view (Snell's window, fog, caustics, light shafts). Waves too short for the
  Gerstner set, down to 2 cm ripples, continue its spectrum in two FFT tiles evolved on the GPU
  each frame (`detail`, after Tessendorf): they ride every lake, sea and stream (carried
  downstream on streams) and pinch into whitecaps that linger. Their mips keep slope moments
  (LEAN mapping), so what a pixel can't resolve widens the sun's glitter and blurs reflections
  by Cox and Munk's measured slopes instead of shimmering, and the sun glitters as a disk, not
  a point. Shaders are validated in a unit test.
- **Script API**: `water.sample`, `water.splash`, `water.bodies`, `water.spawn_lake`,
  `water.spawn_ocean`, `water.pour`, `water.calm`.

## Test area (`demo::spawn_demo`, showcase zone "water")

A tarn on a hill with a stream out of it; the showcase places it in its "water" zone.
`demo::area_height` and `demo::area_surface` describe the hill's ground, so a world's terrain
can carry it instead (`spawn_demo_with(.., DemoOptions { ground_mesh: false })`).

The showcase valley's own lake and the stream that falls over the cliff into it get real water
from `demo::spawn_valley`: the lake as a body over the landscape's ground, and each stream as a
flow region from its spring, prewarmed so it already runs into the lake.

A game that will show either asks for their art early (`demo::art::WaterDemoArt::prefetch`):
textures, ground, rocks, boats, the jetty, buoys, logs and the streams' beds are made on workers
while it loads (`WaterLoading::is_ready` waits for them), so the spawn itself only places them
(about 20 ms in a release build, from 100 ms).

| Test case | Shows |
| --- | --- |
| Tarn with a sandy shore and a jetty | Wind waves, depth color, shallows, caustics, reflections |
| Motorboat lapping the lake | Wake and bow waves, buoyancy with thrust and keel forces |
| Rowboat and five buoys on tethers | Floating objects bobbing on waves, moorings |
| Cork, pine, ice and concrete blocks dropped every 14 s | Floating by density (cork high, ice nearly awash, concrete sinks), splashes |
| Swimmer and wader | Ripples following people, footsteps in shallow water |
| Gunfire volleys from the rim | Bullet splashes along each trace |
| Depth charge every 11 s | A dome and ring waves from an underwater blast, boats thrown |
| Logs over the falls | Floating things carried by flowing water |
| Outlet, waterfall, rapids and stream | Shallow-water flow, white water, flow-mapped ripples |
| Crag across the tarn: a spring cascading down a crevice into a cove | Falls in tiers: a free fall onto a ledge pool, rapids down a slab, a curtain sliding down a face, a last fall into the lake that parts round a boss into two tongues |
| Pond, spill ditch and culvert | Water pooling at the foot of the stream, a drain |
| Two rain showers | Raindrop rings on water, puddles filling in hollows |
| Sea cove west of the hill: a sandy bay, a half-meter swell, boulders in the surf (`demo::cove`) | The surf zone: the swell breaking into bores, white water and the air under it, spray, wash round the boulders, run-up and backwash on the sand |
| A water caster on the cove's beach (`demo::bender`, console `water.bend {"scene": "ball"\|"clash"}`) | Held water: a ball drawn up out of the surf, carried and dropped beside crates, a log and a hauled-up rowboat, which its wave carries up the sand; two balls hurled at each other along the shallows from twenty meters apart, each landing as a wave front (`swash::Pour::front`), the two fronts meeting head-on in a ridge and a curtain of thrown water |

`tests/demo_area.rs` runs the area for 12 s without drawing and checks each case: floating order
by density, the ice block's freeboard, the concrete block on the bed, the stream running and the
pond full, the motorboat moving and staying on the water, and at least ten splashes.

Screenshots from several viewpoints, without a window:

```text
cargo run -p engine_water --example water_gallery --release -- <out_dir> [seconds] [views]
```

Views: overview, falls, shore, under, pond, wake, aerial, swirl (looking down on the
motorboat's wake), ditch, cascade, crevice, ford (a wader in the stream), cove, cove_surf,
cove_rocks, cove_air, bend, clash. Asked for one view, it simulates from there, so a stream's interactive
water is live in it. The surf only runs while frames are drawn: `GALLERY_FRAMES=170` draws that
many at each view first (small ones until the last few), `GALLERY_SIZE=2560x1440` sets the
pictures' size, and `ENGINE_WATER_OLD_SURF=1` runs the shallows as before the surf zone, to
compare.
`GALLERY_BEND=ball|clash` starts the water caster's scene at the views `bend` and
`clash`, and `GALLERY_FILM=n` saves the next n frames (30 a second) for a film; the caster's
body is only in the showcase (`showcase --headless --film water_bend --secs 15`), where the
animation module builds it. `ENGINE_WATER_SWASH_DEBUG=<dir>` prints what the surf's grid holds
and dumps it there now and then (water, sand, targets, bed, still, as raw f32s);
`ENGINE_WATER_SWASH_EVERY=6` makes that a numbered file every six frames, for how a scene's
waves grow, run and meet (pictures taken with the dump on come out with black ground).

To try shader changes without rebuilding, point `ENGINE_WATER_SHADER` at a copy of
`src/render/water.wgsl`; the gallery and the showcase then load the shader from that file.

## Contracts

Reads: `WindField`, `WeatherState` (rain, temperature, wind), `Ground` and `SurfaceMaterials`,
`FocusPoints`, `GroundContact`, `WaterDisturbance`, `ProjectileTrace`, `WorldImpulse`.

Writes: the `Water` query (surface height, depth, velocity, normal), `SurfaceLayers` puddles
and wetness by the water, `WaterSplash`, `NoiseEvent`.

Cross-module interaction goes through `engine_world` (see AGENTS.md). If a contract is missing,
ask the core owner to add it rather than depending on another module's crate.

## Next

- Oceans: an FFT spectrum, horizon LOD and a showcase coast; planet oceans (spherical surface,
  per-planet gravity and optics).
- Boats beyond the fine level (32 m from the camera) float on the coarse level's waves too.
- Plunging breakers as geometry (the swash's bores are spilling breakers: a height field cannot
  curl over).

## Checklist

- Plugin registers its tunable components/resources (with docs) and `water.*` API functions.
- Fixed-step simulation in the right `SimSet`; honors `TimeDilation`/`LocalTimeScale`.
- Rendering through `RenderFeature`; shaders validated in a unit test.
- Unit tests plus a headless screenshot test.
- A `demo` module with `pub fn spawn_demo(commands: &mut Commands, origin: DVec3)` that builds a small showcase of the feature around `origin`; `games/showcase` places it in its zone.
