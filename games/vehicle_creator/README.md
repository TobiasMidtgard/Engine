# Vehicle creator

Build cars, boats, airships, planes, rockets and missiles from procedural parts
(`engine_vehicles::craft`) and read their physics live.

```
cargo run -p vehicle_creator --release                 # the creator, heavy launcher loaded
cargo run -p vehicle_creator --release -- --preset coupe
```

- **Shelf** (left): every part with its picture, by category or search. Click one to take it
  in hand, or drag it onto the craft; green rings show the joints it fits. The second tab is
  the craft's own tree.
- **Handles** (in the view): 1 place, 2 move, 3 turn, 4 size, 5 shape. G, R and S start at once,
  X Y Z keep to an axis, numbers give an exact amount. Snapping, mirror and copies are in the
  bar at the bottom.
- **Right side**: the craft's vital figures, the selected part's settings, and the staging
  column with delta-v and thrust-to-weight per stage; drag a part's picture to another stage.
- **Build, Paint, Analyse** at the top are the workspaces. Analyse holds the wind tunnel and the
  power, structure, entry, orbit, radio, life support and flotation studies.
- In **Paint**, take lettering, roundels, stripes and flags in hand and click the craft where
  they go. Drag one to move it; its corners size it, its sides stretch it and its knob turns
  it. The rollers paint whole parts, and the strips at the top are ready-made schemes.
- The craft on the apron is saved by itself and comes back next time. The star in a part's
  settings keeps it on the shelf with all that is on it, for any craft.
- F1 lists every key. [EDITOR.md](EDITOR.md) says how it is built and why.
- **Launch** (Drive for a car) takes the design out to its site on the test ground and a test pilot flies it: a car
  laps the circuit (braking for the turns by stopping distance), a boat loops the harbour
  basin, a plane takes off down the 3 km runway (rotating a little above its stall speed,
  climbing at 8° nose up), an airship drops ballast and motors off, a rocket or missile lights
  its first stage on the launch pad and stages each one as it burns out. The creator leaves
  the screen while it flies; End flight brings it back.
- The settings beside Launch choose the test pilot or your keys, the start and the weather. Cars: W throttle, S brake, A/D
  steer, Space handbrake. Boats: W/S ahead and astern, A/D helm. Aircraft and rockets:
  Shift/Ctrl throttle (Z full, X cut), W/S pitch (S pulls the nose up), A/D roll, Q/E yaw,
  Space stages, R/F drop ballast or vent gas.
- The test ground (`src/ground.rs`): grass field, the concrete hangar apron, a 3 km runway
  with centre line, threshold bars, touchdown and aiming marks, a 1.8 km circuit with red and
  white kerbs and a chequered start line, a 460 x 660 m harbour basin (water from
  `engine_water`) with quay walls and a slipway, and a launch pad with a flame trench and a
  78 m service tower.
- Click a part to select it. Drag turns the view, middle-drag slides it, the wheel zooms. B shows
  the centre of mass (yellow), centre of lift (blue) and thrust line (orange).

Headless picture sheets (lavapipe works without a GPU):

```
cargo run -p vehicle_creator --release -- --headless --size 2560x1440 --shots out/ \
    [--only coupe,missile] [--views 34,rear34,side,top,detail] [--design my.json] \
    [--ui --select rocket_engine --do "tool:move"] [--quick] [--markers] [--views fly,ground --fly-s 12]
```

The `fly` view shoots each design that many seconds into its test flight (defaults: car 20,
boat 16, plane 24 to 40 by its stall speed, airship 10, missile 1.2, others 7); `ground` is
the whole test ground from the air.
