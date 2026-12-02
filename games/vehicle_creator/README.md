# Vehicle creator

Build cars, boats, airships, planes, rockets and missiles from procedural parts
(`engine_vehicles::craft`) and read their physics live.

```
cargo run -p vehicle_creator --release                 # the creator, heavy launcher loaded
cargo run -p vehicle_creator --release -- --preset coupe
```

- Left panel: presets, Undo/Redo/Save/Load (designs/<name>.json), and three tabs. **Parts**
  adds a part to the selected one (stacked on a free node, mirrored onto wheel nodes, or on its
  surface with the chosen symmetry) and lists the part tree. **Part** shapes the selection with
  sliders and choices, moves it on its parent (along, around, out, offset, rotation), sets
  symmetry, its stage and its paint slot. **Craft** sets the kind, starts a new design and picks
  the livery.
- Right panel: mass, dry mass, delta-v per stage (vacuum), thrust-to-weight, stability margin,
  draft, lift, 0-100 and warnings.
- **Fly** (right panel) takes the design out of the hangar as a real vehicle on the apron and a
  test pilot flies it: a car drives into a long curve, a plane rotates a little above its stall
  speed and climbs out at 8° nose up, an airship drops ballast and motors off, a rocket or
  missile lights its first stage and stages each one as it burns out. The camera follows; Fly
  again brings it back. Boats stay in (the apron has no water).
- Click a part to select it. Left-drag orbits, right-drag pans, scroll zooms. Markers shows the
  centre of mass (yellow), centre of lift (blue) and thrust line (orange).

Headless picture sheets (lavapipe works without a GPU):

```
cargo run -p vehicle_creator --release -- --headless --size 2560x1440 --shots out/ \
    [--only coupe,missile] [--views 34,rear34,side,top,detail] [--design my.json] \
    [--ui --tab Part --select rocket_engine] [--markers] [--views fly --fly-s 12]
```

The `fly` view shoots each design that many seconds into its test flight (defaults: car 4,
plane 24, airship 10, missile 1.2, others 7).
