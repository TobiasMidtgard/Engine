# engine_weather — Weather, sky and the ground it changes

**Owner:** Weather, wind and clouds.

Dynamic weather that moves across the world and changes it: fronts that carry clear skies,
fair-weather clouds, showers, rain, thunderstorms, snow or fog toward the player; temperature, humidity
and wind that follow the weather and the time of day; true volumetric clouds; rain and snow that
wet the ground, fill puddles and pile up; lightning; and the day–night sky with the sun, the
moon and the stars.

```rust,ignore
app.add_plugins((DefaultPlugins, engine_weather::WeatherPlugin));

// From game code:
let mut weather = world.resource_mut::<engine_weather::Weather>();
weather.preset = engine_weather::WeatherPreset::Storm;
weather.transition_s = 300.0; // the storm rolls in over five game minutes

// Or from the console, a script or an AI agent:
call_api(world, "weather.set", json!({"preset": "storm", "transition_s": 300}));
```

## What it does

**Weather that travels.** Asking for new weather doesn't flip a switch: a front forms upwind
and moves toward the player with the wind. You see the towers on the horizon first, the wind
picks up as the gust front arrives, then the rain starts, and later it clears again. Clouds,
rain and the numbers in `WeatherState` all come from one function (`WeatherSim::regime_at`), so
what you see is what falls. Presets: `clear`, `partly_cloudy`, `overcast`, `showers`, `rain`, `storm`,
`snow`, `blizzard`, `fog`, `sandstorm`, `thunderheads`. `Weather::auto` picks new weather by itself; `Weather::forecast`
queues changes.

**Air.** Temperature follows the season, the time of day, cloud cover (clouds keep nights
warm and days cool), rain (evaporative cooling) and altitude (6.5 °C per km). Dew point,
humidity, pressure, cloud base height (from the temperature–dew point spread), visibility and
fog (including radiation fog on calm, humid nights) follow. Wind has a prevailing direction,
gusts and a gust front ahead of storms. Fires warm the ground around them through
`HeatField` (snow melts there).

**Volumetric clouds.** Ray-marched clouds carved from a cloud map (coverage, type, rain,
density) with Perlin-Worley shape noise and Worley detail noise: flat stratus sheets, heaped
cumulus with cauliflower tops and crisp edges, and towering storm clouds that narrow as they climb and spread
into an anvil. Lit by the sun or the moon with self-shadowing, a strong forward glow (silver
linings), multiple scattering, light that diffuses down through thick decks (a storm's base is
grey, not navy), dark rain bellies, sky and ground ambient light, and lightning lighting them
from inside. They sit in the atmosphere (aerial perspective, distance haze, and the renderer's
fog in front of them out to any distance, so fogged hills fade into the sky instead of ending in
a wall), cast grey rain shafts under distant showers, wrap around mountains and the camera when
it flies through them, and are visible from above (a sea of clouds from a plane or a mountain).
They also feed the environment map, so reflections and ambient light change with the sky, and
cast shadows: every frame they draw the renderer's cloud shadow map (512² texels over 48 km
around the camera, `CloudSettings::cloud_shadows`), so fair-weather cumulus dapple the valley
and the mountains, a storm's shelf darkens the land before it arrives, and the volumetric fog
under a cloud loses its sunbeams. The map holds the sunlight relative to the dimming the sun
already gets under thick overcast at the player, so a deck isn't darkened twice.

**Rain and snow.** Rain streaks with motion blur that catch the light of lamps behind them,
splashes on the ground and on roofs, snowflakes that flutter; all generated on the GPU (no CPU
cost per drop) in a box that follows the camera, blown by the wind, stopped by roofs (the sky
occlusion map). Past the particles both veil the view as real precipitation does: rain leaves
kilometers of visibility (about 10 km at 1 mm/h, 1 km in a cloudburst), snow hides the valley a
few hundred meters out (about 500 m in steady snow, under 300 m in a blizzard), up to the
cloud base, so mountains in a snowfall fade into the grey instead of standing out above the
valley fog.

**Sandstorms.** `sandstorm` (also `haboob`, `dust`) comes as a storm's outflow does over dry
land: a wall of dust a kilometer and more high, lobed and overhanging at its foot, that closes
at the wind's speed with a gust front at its face. It is drawn as the clouds are while far off
(tan where the sun is on it, brown with gold rims against the light, casting its shadow on the
land before it), and against the scene's depth at full resolution within the last kilometer and
inside it, where it takes a street's far end, then the house across the street: visibility
falls from kilometers to about 80 m in the head of the wall in under a minute, then eases to a
few hundred meters. Inside, the sun is a pale disc or gone, sunlight is cut to a small share
and turned orange (`SkyLights::dust_dimming`, `dust_tint`), thicker patches drift past, and
sand runs over the ground in snaking streamers. `Air::dust` (0 to 1) and
`Air::dust_extinction` are the numbers for games (`weather.get` gives `dust` and
`dust_visibility_m`); `weather.tune {"dust": 0.3}` sets an even haze by hand. Auto weather
never picks a sandstorm by itself: a game calls it where the land is dry.

**A sea of fog.** On a still night under an open sky, when the air is all but saturated, the
low country fills with fog to one level (`sea::FogSea`, drawn by `fs_sea` in
`cloud_composite.wgsl`): the weather looks at the ground round the player (`Ground`), finds
the basin's floor and rim and fills a little over half of the relief; flat country holds none
(its fog is `WeatherState::fog`), and under a preset that lays its own thick fog over
everything (fog, a blizzard) no sea forms on top of it. It fills over some minutes, lies thickest just after
sunrise and is gone within the half hour once the sun is up. From the air it is a white
floor with slow swells that catch a low sun and throw shadows, the hills islands in it and
the trees on their slopes wading; from its shore it laps round the ground pixel by pixel (the
pass reads the scene's depth at full resolution); inside it one sees about 120 m, the sun is a
glow and then gone, and the light is the fog's own, even and shadowless: the sky's clock dims
the sun and moon by the fog over the player (`SkyLights::fog_dimming`, where the weather
drives the lights) and the sky map takes
the fog's light instead, while the sky above keeps the whole sun. Lamps stand in a glow.
`weather.sea` switches it, fills it by hand and sets its level and depth where a game knows
its valley or pit better than the rings of height samples do; `weather.get` reports it as
`fog_sea`. Tour stop 30. Steady rain pools a mist of its own
(`sea::rain_mist_under`: from 1.5 mm/h, full at 6, stirred out by a gale, none in snow), but
only where the wind over the rim cannot reach: in a pit or a gorge, whose walls stand within
400 m of the player (`Basin::sheltered`), or where a game has given the sea a level by hand
because it knows such a place (Veyrhold's quarry is built of pieces, not of terrain:
`weather.sea {"level_m": 44, "depth_m": 44}`). A broad valley gets none; the rain's own haze
is all there is. The rain's mist stands a little over half as deep as a night's fog over the
same floor and one sees more than twice as far in it: a pale bottom to the pit that the
lamps glow in, by day as by night. `fog_sea` reports it as `rain_share`. Under a cloud deck
the sea takes the deck's grey light instead of the open sky's blue.

**Rain on rock.** In rain a rock face, a quarry bench or a wall does not get evenly wet: the
water of the top above gathers at the low spots of its lip and at the joints and comes down
in bands a stride or two wide, which break into rivulets further down; right under the lip
the whole face runs. `ground.wgsl` draws that on every steep surface that has a top above it
in the renderer's top-down height map (so not on people, posts or tree trunks, and not under
an overhang): the stone darker where water runs over it (dark stone darkens little, to about
0.7), a rough sheen that a lantern on the wall spreads round itself, and threads of water
that catch the open sky and travel down at walking pace, in pulses. Past the height map's
128 m, out to 236 m, any steep face is taken to have a top, so the far benches of a pit show
their streaks too. It goes on as a trickle while the top is still wet. And where an edge
drops 4.5 m or more from a level top (a bench, a cliff top, a wall walk, a flat roof; a
pitched roof only drips along its eaves), one spot in a dozen strides of lip sheds a stream
(`precipitation.wgsl`, `vs_fall`): a clear rope for the first hand to a few meters, then
strings of drops that stretch as they fall, leaning out and downwind, into a boil of spray
at the foot; heavier where higher ground stands behind the lip, bench under bench. They need
real rain (from about 1.5 mm/h; a drizzle only drips, which is the roof run-off) and dwindle to a
trickle after. `GroundEffectSettings::faces` and `face_reach_m` switch and bound the water
on faces, `PrecipitationSettings::falls` the streams. Tour stop 33.

**The town's glow.** Over a lit town an overcast night is not dark: part of every lamp's
light goes up, past its shade and off the paving and walls, and the clouds a few hundred
meters over the roofs send most of it back down (measured over Berlin, an overcast night sky
is ten times as bright as a clear one; in open country clouds make the night darker). The
weather keeps a map of the light the lamps round the player send up (`TownGlow`: every
`PointLight`'s lumens, 0.45 of them skyward, in cells of 128 m over 8 km), and the clouds, the
rain and haze under them and a sea of fog lying over the streets all take it: a storm's base
over the roofs glows the color of the street lamps, brightest over the brightest streets, a
blanket of fog over a lit quarter glows from below, and from outside the town its glow on the
clouds shows before its lamps do. A lightning flash is no lamp, and no single light counts
for more than a stadium mast. `weather.glow` switches it and reports the lamps counted and
the light reaching the cloud base. Two settings are for a game's towns, which are built at a
fraction of a real town's size and lit against a night far brighter than a real one:
`town_scale` says how many times as wide the town this one stands for is (the clouds are
then lit as over that town: the glow spreads that much wider over the sky, round the middle of
the lamps, and comes to nearly all the streets send up, never more; near the roofs the town
stays as built, so the fog in its streets ends where they do), and `strength` multiplies the
light, to hold its own against a stylised night (the Second City, built at about an eighth,
looks right at `town_scale` 8 and `strength` 2; much over that and the sky lights the town
more than its lamps do, and from a dark roof the night reads as dusk).

**Thunderheads.** `thunderheads` (also `anvils`, `cumulonimbus`) is a fair, hot day on which
single thunderstorms stand far apart in the sky, each over its own patch of country, as they
do over a steppe or a summer sea. A storm is a `StormCell` (`cells.rs`) with a life of about
an hour: a heap towers up for a quarter of it, reaches the tropopause and spreads an anvil
that the wind aloft draws out ahead of it (25 km long after half an hour, up to 48), rains
from the downwind half of its base, and when the rain's own downdraft has choked it the
tower dissolves from below while the anvil drifts on for three quarters of an hour, fibrous,
its rain drying up on the way down (virga). Mammatus hang under the anvil a few kilometers
downwind in the storm's prime. The cells ride the cloud pattern, stand in a moat of clear
sky, and are painted into the cloud map and a second map for the anvils, so they cast
shadows, flash, rain on the ground under them and can be watched for an hour from thirty
kilometers off as from underneath. The anvil is ice: thin by the measure of a water cloud,
firm and knuckled where it is young, combed into streaks along the wind where it is old.
`weather.cells` lists them, raises one where a game wants it (a bearing, a distance and an
age: a spell's storm, a storm over a far city) and clears them. Setting the cloud cover or
the rain by hand switches them off. Auto weather turns a partly cloudy summer day into
thunderheads now and then. Far towers and decks also take the low sun on their flanks now:
the march's long strides used to land inside them, in the dark. Tour stop 32.

**What the weather hides.** The sea of fog and a sandstorm's dust register themselves in
`engine_world::Obscurance` (`sight.rs`; layers `fog_sea` and `sandstorm`), as they are drawn
but without the noise, so NPC sight, sound and anything else that asks "how much is between
these two points" sees the weather without depending on this crate.

**The ground changes.** The weather writes the shared `SurfaceLayers` grid around the player:
rain wets exposed ground within a millimeter; what the ground can't soak up collects in the low
spots as puddles (asphalt pools, sand soaks it up, see `GroundPatch`; soft ground such as a
meadow drains, so water stands only where the terrain itself dips: hollows, ruts, a dry stream
bed); snow piles up below
freezing and melts by degree-days; sun, wind and dry air evaporate it again. Covered ground
stays dry (roofs with colliders are found by raycasts; `WeatherShelter` marks covers without
one). A ground pass draws it: puddles that mirror the world (screen-space reflections, the sky
where they leave the screen) with rings from raindrops, darker wet ground, and snow lying in the
open. Puddles only show within a few centimeters of the ground height, so grass blades,
tabletops and car roofs stay dry, and snow buries what stands lower than its surface (grass, the
foot of a post) while taller blades poke out. Footsteps, fire and vehicle grip can read the same grid.

**Lightning.** Storm cells strike on their own (`Lightning`), or on demand
(`weather.lightning`). Bolts are jagged, branching channels with a return-stroke flicker; the
flash lights the clouds from inside and the ground. Strikes hit the tallest thing near the
spot, send `NoiseEvent` (thunder for AI), `WorldImpulse` and, where the ground is dry,
`IgniteRequest`, and emit the world's `LightningStrike` message for sound and gameplay. The
drawn main channel is `LightningStrike::path`, so thunder rolls along the bolt you see. A bolt
chars the ground it comes down on (`SurfaceLayers` scorch). A strike asked for with
`force: false` keeps the bolt, its light, thunder and mark but sends no `WorldImpulse` and no
`IgniteRequest`: an aimed spell's bolt, where the caster decides the harm. `weather.lightning`
answers with where the bolt ends.

**Day and night.** A clock and calendar (`Sky`) for a place on a planet (`Climate`: latitude,
axial tilt, year length) drive the sun and moon `DirectionalLight`s: real sun paths through the
seasons, twilight, a moon with phases that rises and sets, and a turning star field with the
Milky Way. Thick cloud dims the sun until under a full deck the ground is lit by the deck
itself; by day the sun stays brighter than the moon so the renderer keeps it as its sun. With
the sun low behind you and a shower ahead, a rainbow stands on the rain: the primary bow, the
fainter reversed secondary and the dark band between them. A world without a directional light
gets a sun and moon spawned; a game with its own untagged light keeps control (tag it `SunLight`
to hand it over).

## Showcase

`demo::spawn_demo(commands, origin)` builds a weather station of about 26 × 16 m from
generated meshes and textures (nothing loaded from disk):

- an asphalt bus yard with wheel ruts, sealed cracks, road markings, a drain and a manhole, where
  rain pools into puddles; a sand pit that soaks it all up and a stone patio between them
- a glazed bus shelter whose ground stays dry, with lights that come on at night
- a lattice wind mast with a cup anemometer and a wind vane, and a windsock whose bands lift
  one after another as the wind picks up
- a fenced enclosure with a Stevenson screen, a rain gauge that fills and a snow stake
- a big thermometer with a display cycling temperature, wind and rain rate
- street lamps that switch on at dusk and in dark storms, and a chrome ball that reflects the sky

In the showcase valley it stands in the `weather` zone, with tour stops for the station, rain,
snow and a storm.

`cargo run -p engine_weather --release --example weather_tour [out_dir] [shots]` renders the
station through a day of changing weather (clear morning, fair-weather clouds, a storm rolling
in, a downpour, puddles after the rain, night rain under lamps, lightning, a foggy morning,
sunset, above the clouds, snow, a moonlit night, a rainbow in the showers, cloud shadows on
the valley, flying over fair-weather clouds), then close-ups of
the station (the last from under the bus shelter in the rain), and saves a screenshot of each.
Around the station the tour builds its own landscape: a meadow with grass, wooded hills, rocks,
a farm track and a mountain range. Puddles only form within a few centimeters of the ground, so
grass blades and tabletops stay dry.

## Tuning

| Resource | What it controls |
|---|---|
| `Weather` | Current preset, transition time, auto weather, forecast, time-lapse, prevailing wind, seed |
| `Climate` | Latitude, axial tilt, year length, mean temperature and daily/seasonal swing |
| `Sky` | Hour, day of year, clock speed, moon phase and brightness, night fill |
| `GroundWeather` | Soak and evaporation rates, puddle share and depth, snow melt |
| `Lightning` | Strike rate, flash brightness, fires from strikes |
| `CloudSettings` | March resolution and steps, extinction, draw distance, noise scales, rain shafts, star brightness, moon size |
| `PrecipitationSettings` | Drop/flake/splash counts, area, drop width, motion blur, bolts |
| `GroundEffectSettings` | Puddle reflections (steps), ripples |

Components: `SunLight`, `MoonLight`, `WeatherShelter` (cover without a collider),
`GroundPatch` (ground the terrain doesn't describe: how much it absorbs, where it pools).

## API

| Function | |
|---|---|
| `weather.get` | Weather at the player: preset, temperature, humidity, wind, rain, cover, fog, ground |
| `weather.set` | Change the weather: preset, transition time, how long the change takes where the player stands (`change_s`), auto, prevailing wind; answers with when it starts to show and when it has arrived |
| `weather.forecast` | Queue weather changes |
| `weather.time` | Set the clock: hour, day of year, clock speed, moon phase |
| `weather.advance` | Run the weather forward (rain falls, ground soaks, snow piles up) |
| `weather.ground` | Set the ground directly: dry, wetness, puddle depth, snow depth (covered ground stays as it is) |
| `weather.lightning` | Strike at a position, to the ground or inside the cloud; `force: false` throws nothing and starts no fire; answers with where the bolt ends |
| `weather.sea` | The sea of fog in the low country: on or off, how full, its level and depth, how far one sees in it |
| `weather.cells` | Thunderstorm cells: list them, raise one by bearing, distance and age, clear them |
| `weather.glow` | The town's glow on clouds, rain and fog: on or off, its strength, the share of lamp light that goes up, the size of the town it stands for |
| `weather.presets` | List presets and what they mean |

## Contracts

Reads: `Time`, `FocusPoints` (where the player is), `Ground` (height), `SurfaceMaterials`,
`HeatField`, physics raycasts (roofs).

Writes: `WeatherState` (temperature, humidity, pressure, wind, cloud cover and base,
precipitation, fog, time of day, sun direction), `SurfaceLayers` (wetness, puddles, snow),
`DirectionalLight` on `SunLight`/`MoonLight` entities, `AmbientLight`; messages `NoiseEvent`,
`WorldImpulse`, `IgniteRequest`, `LightningStrike`.

Follows `WorldShift`: fronts, the cloud pattern, the sky's compass (sun, moon, stars) and
puddle spots live in the weather's own frame (`WeatherSim::frame`), which follows every
floating-origin move or turned frame, so the weather stays over the same ground.

Renders through three `RenderFeature`s: `weather clouds` (march, sky and geometry composites,
environment map), `weather precipitation` (rain, snow, splashes, bolts) and `weather ground`
(puddles, wet ground and snow cover).

## Known gaps

- A thunderstorm cell has no overshooting dome, pileus or flanking line of its own, and its
  gust front throws up no shelf cloud (a front's squall line does). Its anvil scatters like
  a water cloud (ice scatters a little more evenly). Up to eight cells at a time.

- Water on rock faces is a film drawn over the lit picture, not a change to the surface
  itself: its sheen is right for lamps and the sky, but the stone's own roughness under the
  film is the renderer's (`wet_surface` gives walls half the ground's wetness). Streams off
  ledges are found in the top-down height map and so only within 120 m of the camera; they
  have no sound and do not fill a pool where they land. Past 128 m a house wall under wide
  eaves runs like a rock face.

- The sea of fog has one level for the whole view, the basin's the player is in: a valley
  beyond the ridge fills to the same height. The sun is dimmed for the whole scene by the fog
  over the player, so from a few meters under the top a hill that stands in the sun is
  darker than it should be (it is seen through fog there, and the sky is not dimmed).

- Under thick overcast the sun is dimmed as a whole, so a break in the deck lets through no
  more than that dimmed sun (the renderer's cloud shadows can only darken).

While the clouds are on, the renderer's own flat cloud layer is switched off
(`RenderSettings::sky_cloud_layer`), so with `replace_sky` off the clouds blend over a clear
sky. The renderer shades wetness and snow on weather-taking materials per pixel from the same
ground state (`surface_weather`); the ground pass adds only what that leaves out (puddles, the
soaked rim around them, snow burying grass), so wet ground seen from under a roof isn't
darkened twice.
