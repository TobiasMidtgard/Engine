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
- **Fly** takes the design out to its site on the test ground and a test pilot flies it: a car
  laps the circuit (braking for the turns by stopping distance), a boat loops the harbour
  basin, a plane takes off down the 3 km runway (rotating a little above its stall speed,
  climbing at 8° nose up), an airship drops ballast and motors off, a rocket or missile lights
  its first stage on the launch pad and stages each one as it burns out. The camera follows,
  the right panel reads speed, height, throttle and stage; Fly again brings it back.
- **Pilot: test / you** swaps the test pilot for your keys. Cars: W throttle, S brake, A/D
  steer, Space handbrake. Boats: W/S ahead and astern, A/D helm. Aircraft and rockets:
  Shift/Ctrl throttle (Z full, X cut), W/S pitch (S pulls the nose up), A/D roll, Q/E yaw,
  Space stages, R/F drop ballast or vent gas.
- The test ground (`src/ground.rs`): grass field, the concrete hangar apron, a 3 km runway
  with centre line, threshold bars, touchdown and aiming marks, a 1.8 km circuit with red and
  white kerbs and a chequered start line, a 460 x 660 m harbour basin (water from
  `engine_water`) with quay walls and a slipway, and a launch pad with a flame trench and a
  78 m service tower.
- Click a part to select it. Left-drag orbits, right-drag pans, scroll zooms. Markers shows the
  centre of mass (yellow), centre of lift (blue) and thrust line (orange).

Headless picture sheets (lavapipe works without a GPU):

```
cargo run -p vehicle_creator --release -- --headless --size 2560x1440 --shots out/ \
    [--only coupe,missile] [--views 34,rear34,side,top,detail] [--design my.json] \
    [--ui --tab Part --select rocket_engine] [--markers] [--views fly,ground --fly-s 12]
```

The `fly` view shoots each design that many seconds into its test flight (defaults: car 20,
boat 16, plane 24 to 40 by its stall speed, airship 10, missile 1.2, others 7); `ground` is
the whole test ground from the air.
