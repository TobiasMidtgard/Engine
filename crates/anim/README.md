# engine_anim — Animation

**Owner:** Animation system. Background research: `game-engine-research/animation.md` in the
project files.

Skeletal and procedural animation for people, animals, creatures and vehicles: clips, blend
graphs and state machines, IK, legged gaits for any number of legs, vehicle rigs, spring
chains, muscles that tense with effort, and GPU skinning that wrinkles clothing where it
compresses and stretches.

## What it does

- **Clips and graphs.** `AnimationClip` (keyed or generated from a function, with curves such
  as `effort` and events such as `footstep` or `impact`). `AnimGraph` nodes: clip, 1D blend
  with sync and speed matching, additive, masked layers, and state machines with crossfades
  or inertialized transitions, one-shot triggers and conditions on parameters. An
  inertialized transition shows the new state at once and decays the difference from the old
  pose on a spring together with the old pose's velocity (Bollo's Gears of War
  inertialization in Holden's spring form; half-life 0.3 of the transition, clamped so it
  can't overshoot, faded out by the end), so a cut-off swing carries on a moment instead of
  stopping dead. Graphs are serde data, so tools and AI
  agents can add or edit them at runtime (`anim.add_graph`).
- **Motion matching.** A `motion_match` graph node plays whichever moment of captured motion
  best continues the pose toward where the character is going (`motion::MotionDatabase`,
  after Clavet's For Honor talk and Holden's articles): 27 features per frame (feet
  positions and velocities, hips velocity, the root's place and facing 1/3, 2/3 and 1 s
  ahead), brute-force search every 0.1 s, jumps hidden by spring inertialization that keeps
  velocity. Takes keep their root motion (starts, stops, turns on the spot and into a walk,
  walk and run cycles at five paces), each also mirrored; loops play round, and a take's
  trajectory carries on past its end. Every frame is labelled with which heels and toes are
  on the ground (below 3 cm and 0.25 m/s, lifted above 5 cm or 0.5 m/s, smoothed over five
  frames, MotionBricks' thresholds); the node publishes them as `contact.foot_l`/`_r` curves
  and foot IK holds a foot as soon as the data has it down, before it has come to rest. Strafing and backpedalling hand over to the blend
  tree. Diagonals up to 60° stay on the captured walk, turned (below). Fetched people move with 28 Rocketbox takes (`anim/moves/`); `examples/motion_db.rs`
  reports a database and which moves a scripted walk plays.
- **Parkour.** People jump, fly (an air blend by vertical speed: rising, at the top,
  falling), double-jump, land soft or hard, slide, and run on walls either side with a kick
  off across to the next. `parkour::Parkour` turns a `LocomotionState` (its mode and velocity)
  into the graph's parameters and triggers, so whatever moves a person (Movement's
  player, an NPC, the paddock's course runner) gets them with no new contract fields. Which
  side the wall is on and how far is found with rays at hip height against physics colliders
  and `IkSurface` boxes; the wall-run cycle (0.56 s a stride, 4 m at 7 m/s, after sprint data)
  plants the feet flat on a wall 0.55 m off with the body leaning 32° from it, the inside
  arm held out toward it and the head level, and `wall_ik` moves the feet onto the wall that
  is actually there (`build/humanoid/parkour.rs`).
- **Animal actions.** A horse grazes (its neck solved so its lips reach the grass, the head
  hanging steeply and the forehand lowered; going down it steps the left foreleg 30 cm out
  ahead and stands split, moves the right one up as it grazes on, and squares up again as
  the head comes up), drinks, rears, shakes its head and paws; a dog sits,
  lies down (from standing or from the sit), bows to play, shakes off and sniffs a trail.
  Each is a clip played over the gait that frees the legs it moves with `release` curves
  (`build::quadruped`, poses keyed as body, neck, tail and folded legs placed by IK) and puts
  them back on the ground as they fall. `actions::AnimalActions` takes requests (or a
  parameter `act.<action>`) and queues them, cutting into a hold where an action allows; an
  idle picker plays one when the animal has stood a while. Borrowed from MotionBricks, with
  none of its code or data: of an action's entry clips the one whose first pose is nearest
  the pose shown plays, with a fade from that distance (a sitting dog lies down from the
  sit), and an `ActionSpot` (a trough) names its action and the point it is about, the neck
  reaching the muzzle to it by CCD while the clip's `reach` curve is up. The dog also barks
  and snarls. The wild animals (`build::wild`: deer, wolf, boar, rabbit, sheep, bear, rat, fox)
  hold
  actions while a parameter is up (`downed`, `lie`, `rest`, a bear's `stand` on its hind
  legs, a wolf's `drag` backing away with its kill and `snarl`, `alert`, `graze`) and cut in
  on triggers (`flinch`, `rear`, `howl`, `bark`, a bear's `huff` and `ground_slap`). The
  tavern cellar's brown rat (`rat`, 7.5 cm at the shoulder, a bare ringed tail nearly as long
  as its body) walks, trots and gallops in a half-bound; its `graze` sits up on its haunches
  to eat from its hands, `alert` rears up on its hind feet, and `groom` washes its face
  (`wild_shots rat`). The red fox along the Valley roads (`fox`, 0.4 m, black stockings
  and ear backs, a white bib and a white-tipped brush) walks, trots, canters and gallops; its
  `graze` is mousing (the nose over the grass, the head cocked to listen), `lie` curls it up
  (the back bent sideways at the loin, `Stance::loin_yaw`) with the brush round its nose,
  `alert` points with a forepaw lifted, and `pounce` is the mousing leap, high and nose first
  (event `pounce_land`; it leaps in place, so the mover carries it `POUNCE_REACH` ahead)
  (`wild_shots fox`). The goats of the mountain pastures (`goat`, `chamois`, `ibex` and their
  aliases) share one rig, the red deer's frame at 0.65 of its size, with a goat's barrel,
  thick neck, short straight face, bar-pupilled amber eyes and a flagging tail; each breed
  has its own horns, grown along a bending curve (a chamois's black crooks, an ibex billy's
  ridged scimitars, a domestic goat's sweep back and out), coat and marks (the chamois's
  black face bands and back stripe), and billies a beard (`wild_shots goats`). Horses wear
  coats by kind (`build::horse::Coat`): a `wild_horse` is a Przewalski's, a `konik` or
  `fjord` a dun, others chestnut, bay, black, grey or dun by seed; the imported horse's
  texture is recoloured from its chestnut (`wild_shots horses`).
- **Birds.** `build::bird` gives the NPC module's wildlife a winged rig: gull, grey heron,
  raven (rook, crow), mallard (drake or hen), golden eagle, griffon vulture and red grouse,
  each a body grown over its bones with every flight and tail feather its own vane (an eagle's
  and a vulture's primaries part into fingers). Wingbeats follow Pennycuick's formula from
  weight, span and wing area (a vulture 2.5 a second, a mallard 7, a grouse 10). Parameters
  `fly` (taking off from the ground, landing from the air), `glide`, `hover`, `swim` (a
  dabbling `peck` on the water), `peck`, `alert`, `lie` and `downed`; triggers `take_off`
  and `land`, with events `lift_off` and `touch_down`. Folded, the wing lies in a Z against
  the body, each feather turned about its own root (`bird_shots views`, `lineup`, `glide`).
- **Locomotion warping.** Before foot IK, `LocomotionWarp` (Unreal's Animation Warping, as
  Lyra uses it) fits the captured walk to how the body actually moves. Orientation warping
  turns the hips toward the travel, up to 60°, while the spine, chest, neck and head take the
  turn back (35%, 70%, 90%, 100%), so the legs walk where the body goes and the eyes face
  where it faces. Motion matching reads `warp_max` from the parameters, searches for a
  forward walk within it and hands over to the blend tree only past it (+0.15 rad).
  Stride warping scales each ankle's reach along the travel by the body's speed over the
  speed the playing feet cover (`MotionPlayer::stride_speed`, after motion matching's own
  0.8 to 1.25 play rate), within 0.75 to 1.35, and the hips drop just enough for the farther
  foot to reach. Both ease in from 0.3 to 0.6 m/s, so starts, stops and turns on the spot
  play as captured. People with `FootIk` get one; it acts only while motion matching plays.
- **Combat.** `combat::AttackSet`s are serde data like graphs: each move plays a clip over
  the character's graph (`Animator::play_over`, an overlay slot with fades and crossfades)
  and carries timed windows (Unreal's montage notify states): `hit` (the striking hand
  lands a `DamageEvent` on the target when its knuckles come within reach of the face or
  chest, once per window, and both fighters freeze for a few frames of hitstop,
  `Animator::freeze_for`), `cancel` (a buffered press that matches one of the move's links
  starts the next move), `warp` (the attacker closes to striking range and turns to face
  the target, at a capped speed, like Unreal's Motion Warping) and `armor`. An `Attacker`
  takes the `attack_light` / `attack_heavy` triggers; only the newest press counts and it
  waits 0.2 s (For Honor's buffering), so an early press still links and mashing doesn't
  queue a combo. A hit window that a long frame steps right over (a slow machine, or a film
  at 8 frames a second against a 0.11 s window) still lands. While a strike plays, two-bone IK pulls the fist onto the target's face,
  weighted by the clip's `strike` curve, so blows land where the target is rather than
  where the clip was authored. The built-in `boxing` set chains jab, cross, hook and
  uppercut (or, on a heavy press after the hook, `uppercut_heavy`, a knockdown finisher;
  on a heavy press after the jab, `body_hook`, a lead hook to the liver thrown from bent
  knees with the trunk leaning over, which a high guard doesn't block) (generated punch
  clips with chest turn, a dip on the uppercut and a pivoting rear foot); the struck person's flinch (`hit`) snaps the head away from each blow, and
  the attacker's face sets as each punch lands (the `strike` curve feeds `Face` effort).
  A target holding up its guard (`guarding` > 0.5) blocks high strikes from within 70° of
  its front: the fist is aimed at and lands on the nearer glove, with the set's `Block`
  share of damage (0.2) and push (0.35) so the guarding arm flinches back, 0.6 of the
  hitstop (blockstun is shorter than hitstun in fighting games), and the attacker is pushed
  back 0.12 m (`HitReaction::knock`), as fighting games push a blocked attacker out of
  reach; `Attacker::blocked` counts them. Damage numbers and who may hit whom stay with the
  combat module, which reads the published phase, cancel and armor flags.
- **IK.** `FootIk` plants feet on uneven ground (pelvis drop, two-bone legs, foot tilt, toes
  stay flat at toe-off) and locks them: a foot that comes down still is held where it
  landed until it lifts, however the clip's stride matches the body's speed, and a body
  turned or moved off its standing feet steps them round one at a time. `LookAt` turns spine, neck and head toward an entity or point.
  `ReachIk` reaches hands to world points or to points on other bones (the off hand on a
  two-handed grip), faded in and out by a clip curve. Feet step on `IkSurface` boxes, ramps
  and stairs, on `Ground`, and on physics colliders through `PhysicsQueries`.
- **Procedural motion.** `LeggedGait` drives any number of legs from the entity's actual
  motion: gait stages by speed (a horse walks, trots, canters and gallops), step timing,
  swing arcs, body bob, pitch and roll, turning, and per-leg load for muscles. Leg styles:
  two-bone, yaw-root (spiders), hoofed (in the swing the cannon folds and the hoof curls back
  behind the fetlock; a planted foot far behind tips the cannon on its toe) and scapular (a
  hoofed leg under a rocking shoulder blade, for dogs and cats); `stance_offset` centers a
  leg's stride, so hind legs stride from under the hip, and a leg's `release` curve frees it
  from the ground for the animated pose (a tarantula's raised front legs). `VehicleRig` gives cars sprung
  suspension, body roll and pitch from acceleration, steering and wheel spin.
  `SpringChains` make tails, manes and ponytails lag and swing.
- **Muscles.** `MuscleRig` activates each muscle from joint angles, clip curves (`effort`,
  `brace`, `flex`), gait load and speed; activation rises fast and relaxes slowly, relaxed
  muscle jiggles. Activation drives bulge morph targets (with corrected normals), a flush
  on working skin and veins on bare arms and legs.
- **GPU skinning.** `SkinnedMeshRenderer` draws through a `RenderFeature`: a compute pass
  applies morph targets and linear blend skinning, a second pass measures how much each
  vertex's edges compress or stretch against the rest pose. The material bunches compressed
  cloth outward and folds it into rings across the limb (sleeves at the elbow), draws
  diagonal pull lines where it stretches (a shirt across the back), and adds veins, flush
  and fabric sheen. All of it is procedural and fades by distance. Meshes are split into
  submeshes, each drawn with its own textured surface (base color, normal, metal/rough,
  alpha mask for hair cards); the procedural detail goes on top where the mask says skin
  or cloth.
- **Fur.** A `SkinMaterial` with `fur_length` grows a coat where the vertices say so
  (`SkinVertex::fur`): the mesh is drawn again as shells pushed out along the normal, the
  strands' tips sagging and combed back along the body, each shell cut into tapering strands
  on a jittered grid that sticks to the skin. Roots are darker than tips, light scatters
  through the coat, and the shells thin out with distance (`fur_lod`).
- **Imported characters and clips.** `import` reads rigged glTF/GLB characters (meshes,
  skins, materials, textures) and their animation clips. `Retargeter` drives an imported
  skeleton from a logic skeleton (bones matched by position and direction, in-between
  spine bones blended, fingers closed by grip curves) and turns imported clips back into
  logic clips. `HumanModel` dresses a humanoid in an imported Biped character: the
  humanoid's rig, clips, IK and muscles keep running on a logic skeleton fitted to the
  character, muscles get bulge morphs on the character's own mesh, hair cards hang on the
  ponytail spring chain, and optional motion-capture idle, walk and run replace the
  generated ones. Files load on background threads; until then the person keeps its
  generated body.
- **People from 3D generators (Tripo, Hunyuan3D) and other tools.** `HumanModel` (and a
  `BodyRequest` with a model path) takes any person file, not only Biped rigs
  (`character::import_person`). A rig from Tripo's rigging, Mixamo, VRM, Unreal, Unity or
  Blender has its bones recognized by name (`mixamorig:LeftForeArm`, `L_Forearm`,
  `lowerarm_l`, `J_Bip_L_LowerArm`...) and keeps its own skin weights; missing toes or
  fingers are fine. A model with no bones (Hunyuan3D, Tripo without rigging, any static
  mesh) is rigged by `autorig::humanoid`: joints found from the body's shape in a T- or
  A-pose (within 4% of standing height on our scans), the mesh bound by geodesic voxel
  binding (bone distances measured inside the body, so an arm at the hip doesn't drag the
  hip). Either way the model is turned to face forward (generators export facing +X or +Z)
  and sized by where its head sits, so hats and staffs don't shrink it (default 1.75 m).
  Biped clip files play on these models through each clip file's own skeleton, strides
  scaled to the legs. `generated_shots` renders them (`lineup`, `film`, `probe`).
- **Animals from 3D generators.** A wild kind's `BodyRequest` with a model path
  (`BodyRequest::new("deer").with_model(path)`) wears that model on the kind's rig
  (`animal_model`): any four-legged file, rigged or not (its own bones and clips are set
  aside). `autorig::quadruped` finds the feet, legs, withers, croup, nose and rear on the
  model and on the kind's own body, warps the kind's skeleton to fit (within 2% of withers
  on stretched bodies, 5% for a wolf's rig on a fox) and binds the mesh as for people. The
  kind's actions are rebuilt for the fitted skeleton, so a horse on the deer's rig grazes
  with its own neck. Corners split for hard edges or texture seams are welded for weighting,
  so flat-shaded models don't tear. A model that brings its own skin weights keeps them as
  far as which part each vertex belongs to (a leg, the trunk, neck and head, or the tail):
  its bones are sorted into parts by the rig's shape (each foot's chain up to where the
  legs meet), and the voxels only choose bones within that part, so a thigh never pulls
  belly skin. The tail's root is found where the rump thins behind the hind legs, and the
  kind's tail is moved there (and lengthened for a long tail, such as a horse's on the
  deer's rig). Each hind hock goes where the model's own leg bends back (the height where
  the leg's front edge lies furthest back), with the stifle kept forward in the hip, stifle
  and hock triangle, so a horse's lower hock on the deer's rig bends where its leg does. A
  hip set high in the template comes down to about two thirds of the withers, and skin
  between the legs is the trunk's, so the croup and belly stay whole at the canter and
  gallop. The neck's bones and the head are set down the middle of the model's own neck,
  the head as far back from the nose as the template's is (scaled with the body), so a
  head held out level isn't rigged as neck; the croup over each hip joint stays with the
  trunk. A horse kind with a model that isn't the paddock's rigged horse file
  (`BodyRequest::new("horse").with_model(path)`, or a `HorseModel` on such a file) gets the
  same autorig onto the horse's own skeleton (`horse_model::from_generated_horse`), so it
  walks, trots, canters and gallops with the horse's gait, hooves and timing, sized to
  `HorseModel::scale` times the paddock file's 1.9 m (or the request's height); it keeps its
  own surfaces (no repaint or fur coat) and grows the paddock horse's mane, forelock and
  tail hair: the crest follows the top of the model's neck, the hair drapes on skin sampled
  across its triangles (a generator's few big triangles would let it fall through), and the
  tail's bones are hung as the paddock horse's, clear of the rump (the model's own sculpted
  tail rides the dock). Normals that point into the body, as some exporters write them, are
  turned out on import. Behind each hip the buttock is mostly the trunk's, so it stretches
  rather than rolling round with the thigh at full reach. Its actions are made for its own
  rig (`horse::fitted_actions`, named with its size, `horse_graze@150cm.<file>`): the neck
  bends until the muzzle (placed from the model's own nose) reaches the grass or the trough
  as the paddock horse's does, the head held at the same angle, and a foreleg lifted to rear
  or paw keeps to the model's own shoulder. `generated_shots` renders them (`animals`, `animal_probe`, `animal_dump`,
  `animal_film`, and `animal_gaits`: one animal walking, trotting and turning, or with
  `GAIT_COURSE=fast` up through every gait to the gallop and back; `GAIT_SIDE` films it
  side on).
- **Robes and fingers on generated people.** A robe, skirt or long coat on an imported
  person (`autorig::skirt`: cloth standing out past the thighs in one piece round both
  legs, or a fitted coat or dress that bridges the gap between the legs above the knees)
  gets 8 chains of 3 bones of its own under the hips. The robe's vertices move to them;
  boots and trousers under the hem stay on the legs, trousers modelled under the cloth go
  with it above the knees. `SkirtDrive` lays the chains on the legs: down to the knees each
  joint rides on the thighs where it hangs at rest, below them it hangs from the joint above
  (rest flare, turned with the hips, resting on the ground), kept off each leg; springs add
  the lag and swing, kept out of the legs by capsules (`SpringCollider`), so the hem flares
  with the stride and a seated or kneeling robe lies on the thighs and hangs from the knees. An unrigged person's
  hands get finger bones (thumb and four fingers, three joints each) traced on the skin
  (`autorig::hand`: geodesic distance from the wrist; each fingertip is a peak and the
  fingers' pieces join at the webs, so curled, touching fingers still come apart), each
  finger's skin on its own bones and the palm on the hand, so fists close with knuckles.
  Hands whose fingers can't be traced fall back on a standard hand scaled to the measured
  width. Finger curls count from a straight finger, so half-curled models relax right.
  `generated_shots` renders them (`robe`, `hands`, `jobs` with `JOB_MODEL`/`JOB_ONLY`/
  `JOB_CAM`; `finger_probe` measures the traced joints against a scan's own rig; `jobs`
  and `ROBE_TORN=1 robe` print the most stretched triangles).
- **Directions and blows.** People blend by `heading` (where they move relative to where
  they face, positive left): walking ahead, sidestepping (stance widened so the feet never
  cross) and backpedalling, jogging and running sideways (hips turned into the run) and
  backwards, clips solved by leg IK so planted feet move at the body's speed; generated
  people stroll on whole steps below walking speed. `accel` (from the motion: speeding up
  along the facing) tips the trunk forward into a start and sits it back on bent knees into
  a stop. `grade` (from the motion: rise per meter on the ground, full at a flight of
  stairs) leans the body into a climb, and going down softens the knees, drops the chin to
  watch the steps and holds the arms a little out. A `DamageEvent` makes the
  struck person flinch (`HitReaction`): joints below the hit give with the blow, joints above
  lag, a low blow shoves the hips (the knees give and the trunk leans against it), the
  face winces, and it all springs back. `guarding` > 0.5 holds a boxer's `guard`.
- **Contracts.** Reads `AnimationParams` and `AnimationTrigger` (`attack_heavy` swings,
  `block` raises the guard, and a mover's `LocomotionState.blocking` holds it); writes `SkeletonPose` every
  frame and `AnimationEvent` at marked frames, so movement, AI, cloth and hair never depend
  on this crate. Footsteps and hoof falls become `GroundContact` (foot, paw or hoof, with
  load and speed) and `NoiseEvent`; hammer impacts are loud `NoiseEvent`s.
- **Character contract.** People with an `Appearance` get a `Face` seeded from it that
  writes `FaceControls` every frame (ARKit blink, squint, brows, cheeks, mouth and jaw
  weights from effort, wincing and limpness, plus gaze from the humanoid head). While a
  character module draws appearances (`AppearanceBodies`), those people keep their humanoid
  `SkeletonPose` but no fetched model and no mesh of this crate's (`tests/appearance.rs`).
  Requested people also get `HandControls`: each hand's grip from the clips' `grip`, `flex`
  and `fist` curves, at least what it holds (`HandGrip`), for the character module to curl
  the fingers (`tests/hands.rs`). Hands also take the shape of what people do: the `open`
  curves (`open`, `open_l`, `open_r`) hold a hand flat (the lookout's hand over her brow,
  hands up in surrender, open palms and an offered hand as people talk, hands on the head in
  dismay) and the `point` curves point the index finger (talking). Imported models straighten
  their fingers past the model's own half-curled rest pose, the thumb laid in along the
  flat fingers rather than sticking out (`HandShape::Open` and `Point` in
  `HandControls` for the character module; `tests/hand_shapes.rs`). `talk_shots hands` draws
  them close up.
- **Bodies on request.** A module that moves an entity itself puts `BodyRequest` on it
  (`human`, `horse`, `dog` or `spider`, an optional model path, height and seed) and gets a body:
  the paddock's rigs and models, animated from the entity's motion (`LocomotionState` or
  the transform's frame-to-frame movement; speed picks walk or run, a horse's trot, canter
  or gallop, turning leans), with footstep `AnimationEvent`s and `GroundContact`s. The
  `SkeletonPose` appearing is the answer; removing the request takes the body away and
  leaves the entity as it was. People are the fetched Rocketbox characters by seed (or by
  height: 1.74 m or 1.81 m), else generated; the imported horse is scaled to the requested
  shoulder height and the dog is built at it. Other kinds get no body and keep the
  requester's stand-in.
- **Ragdolls.** A person, dog or horse with `Ragdoll { weight }` (the physics contract)
  turns physical. A person is fourteen capsule bodies (pelvis, belly, chest, head, upper and
  lower arms and legs, feet) weighing 75 kg at 1.75 m, with real joint ranges (hinged elbows
  and knees, cones and twist limits at hips, shoulders, spine and ankles) and joint friction.
  Dogs (30 kg at 56 cm, scaled by size) and horses (500 kg) are sixteen: trunk, neck, head
  and three parts a leg, the elbows and hocks folding forward, the carpi and stifles back. At weight 1 the body is
  limp and carries the momentum it had; between 0 and 1 each part is pulled toward the
  animated pose and held up against gravity, so a half-limp person staggers and sags instead
  of collapsing. The pose follows the bodies (feet, gait and footsteps stop) and blends back
  to the animation when the weight returns to 0. Parts collide with the world but not with
  each other or their owner's controller (`RAGDOLL_LAYER`), foot IK ignores them, and hard
  hits become `GroundContact`s of kind `Body` and `NoiseEvent`s. Without a physics module the
  body stays animated. It runs in `AnimSet::Ragdoll`, after IK and before muscles.
- **Physical hit reactions.** `PhysicalBlend` makes part of a body physical for a moment
  (Unreal's `SetAllBodiesBelowPhysicsBlendWeight`): each `PhysicalPulse` simulates the parts
  from a root bone down, driven toward the animated pose with drives softened by its weight,
  and shows up to `peak` of their simulated pose, rising and falling back to the animation.
  The parts it doesn't reach are kinematic bodies moved with the animation, so the legs of a
  person rocked by a blow stay planted. A blow of at least `HitReaction::physical_above`
  (15 N·s) starts one from the spine up, peaking at about half the simulated pose and
  settling in half a second, and pushes the part nearest the hit with a share of the blow,
  so each punch rocks the head and chest its own way on top of the flinch, without bending
  the neck or back past what looks unbroken. The bodies exist only while a pulse runs.
- **Stagger steps.** A blow pushing at least `HitReaction::stagger_above` (25 N·s) along the
  ground knocks the body back to its capture point (inverted pendulum, Pratt et al. 2006):
  `v·sqrt(h/g)` along the push for the speed `v` the blow gives 75 kg (scaled by size³),
  times `stagger_scale`, at most `stagger_max`. The body glides there, fast at first and
  easing out over `sqrt(h/g)` (0.3 s), and `FootIk::hurry` makes the feet step after it
  even though it moves fast: the foot farthest along the push first, then the other.
  A character with a `CharacterController` (its movement owns the transform and collides),
  or with `stagger_move` off, only publishes `stagger_velocity` for its movement to apply. `HitReaction::knock` moves a body the same way for other reasons;
  the paddock's sparring partner and boxer step back to their marks with it
  (`DemoStep::home`).
- **Knockdowns.** A blow that would carry the body farther than two steps can catch it
  (`HitReaction::fall_beyond`, 0.55 m of knock-back still to come, counting what earlier
  blows left: N-step capturability, Koolen, Pratt et al. 2012) knocks it down when a physics
  backend can catch it (`Knockdown`); without one it staggers. The body goes limp with
  `RagdollTone` holding a protective brace until it lands: `fall_brace` (arms forward and
  down) when pushed from behind, else `fall_back_brace` (chin tucked, hips sitting down,
  arms back and out at about 45°, palms down, as a judo back breakfall). The blow's push is
  spread over the parts by mass, more to the parts higher up, so the body topples over its
  feet. Once the hips have lain still for `down_secs` (1 s), the entity is stood where the
  get-up starts and the body gets up off its back or front; `Knockdown` goes once it
  stands. Blows while down only push the limp parts, a walk asked for (`knock`) waits until
  it is up, and an `Attacker` drops presses aimed at a downed target. The `boxing` set's
  `uppercut_heavy` (a heavy press after the hook: 95 N·s, 30 damage, 0.13 s hitstop) does it.
- **Hurt.** Where a blow lands matters, and blows add up (`Hurt`, like EA UFC's separate
  head, body and leg damage). Each blow is sorted by where it struck the skeleton: the head
  (nearer the face than either hand), the trunk, the liver (the trunk on the person's own
  right below the chest) or a glove or limb (nothing lasting). Head blows fill `daze`
  (push over 120 N·s, draining 0.08/s): past `rocked_at` (0.6) the legs go to rubber, as
  balance and gait go first after a concussive blow. The hips sway on two slow sines that
  don't line up, the knees dip, the trunk and head loll against the sway, the hands drop,
  and every second or so the body lurches and the feet step to catch it. Body blows fill
  `wind` (over 60 N·s, draining 0.2/s): the trunk folds over the stomach, the knees give and
  two-bone IK brings the hands down to cover it (from a guard or from hanging). A liver blow
  of 30 N·s or more folds the body onto a knee 0.45 s later, as a liver shot's reaction is
  delayed while the nerves respond: `kneel_hurt` (4 s, generated) slides the right foot back
  onto its knee, the right hand clutching the side and the left forearm on the left knee,
  head down, then pushes up off the left leg. A rocked, winded or kneeling body doesn't
  block (`Hurt::guard_down`) and attackers hold off while it kneels (`Hurt::is_down`).
- **Slips, rolls and counters.** Good fighters move their heads instead of only raising a
  guard. A thrown punch goes where the head *was*: an `Attacker`'s aim follows the target
  until 0.2 s before the move's first hit window, then holds, and the hit still has to come
  within `reach` of the target's current head or chest (`Attacker::missed` counts the
  ones that didn't). Each move names the evasion that beats it (`AttackMove::evaded_by`):
  in `boxing` the jab is beaten by `slip_right` (outside it), the cross by `slip_left`, the
  hook by `roll` (a U-shaped dip under it) and the uppercuts by `pull_back`; a body hook
  can't be slipped. The clips are generated from the boxer's stance: knees bent and hips
  under the body rather than a bend at the waist, trunk and head turning with the slip, the
  head moving about 25 cm. An `Evader` (`skill` 0..1, `read_secs` 0.18, like an action
  game's perfect-dodge window) reads a strike aimed at it that close to its hit and plays the
  evasion as an overlay with probability `skill` (deterministic per strike); the
  `AnimationParams` "evasive", when set, switches it. After a roll or pull-back an evader
  with its own `Attacker` presses `attack_heavy` halfway through, coming up with a counter.
  A fighter in the middle of their own strike or evasion doesn't block.
- **Chaining kills (freeflow).** As in Batman Arkham, Spider-Man and Sifu, each press goes at
  the foe the stick points at. A `Freeflow` on an `Attacker` picks the target again on every
  press: foes within `reach()` (6 m, growing 0.25 m with each blow of the combo up to 7.5 m)
  and 60° of the stick, scored 0.7 by angle and 0.3 by distance, the current target kept
  unless the stick points clearly elsewhere (`keep_bonus`). With no stick it stays on the
  current target, or takes the nearest in front. A target that goes down (knocked down, on a
  knee, despawned) is handed over at once and the waiting press kept, so a kill never eats
  the next press; `Attacker::struck` is who the current move is aimed at, and once its blows
  are over a press at the new target starts at once (from the top of the combo) instead of
  waiting out the recovery. A foe past the strike's range is closed on first with one of the
  attack set's `approaches`: in `boxing` a `lunge` (0.45 s, a push-off with both feet off the
  ground for a moment) beyond 1 m, a `leap` (0.75 s, a deep load, tucked flight, a landing
  that sinks) beyond 2.6 m. Their warp is eased (`WindowKind::Warp::ease`: speeding up over
  the first quarter and slowing over the last, capped at 12 and 18 m/s), turns to face the
  target by 40% of the travel, and the punch follows on touch-down. `combo` counts blows in a
  row (and is set as the `combo` parameter); it ends after 1.5 s without one or when the
  fighter is hit. Gameplay steers it with `Freeflow::stick` or the `stick_x` / `stick_z`
  parameters and limits it to `Freeflow::foes`; `freeflow::pick` is the choice on its own.
- **Weapons.** [`build::weapons`](src/build/weapons.rs) authors sword, shield, great sword
  and bow clips by the weapon rather than the joints: each key says where the grip is,
  which way the blade points and which way its edge faces, plus the hips, trunk and feet;
  between keys the blade swings round the shoulders with its speed peaking 60 to 70% of the
  way through the cut and following through past the target, and both arms and legs are
  solved with two-bone IK when the clip is built (so the fists stay on the hilt and the
  feet on the ground). Sets: `sword_shield` (a forehand slash, a rising backhand, a thrust
  finisher, a heavy overhead and `shield_bash`), `greatsword` (a horizontal sweep with the
  blade rolling over so the edge leads, a rising cut, an overhead from high guard armored
  through its wind-up), `bow` (`bow_shot` and the held `bow_shot_full`: draw to an anchor
  under the jaw with the draw elbow behind it, a `release` event, the hand carrying on back
  along the jaw). A hit window can name a `Striker`, a segment in a bone's frame (the blade,
  the shield's face): it lands when that segment, swept from last frame's place to this
  one's, passes within reach of the target, pushes along the blade's motion, and sends
  `Slash`, `Pierce` or `Blunt`. A `Shield` on the target (`shield_guard` > 0.5) blocks high
  and low strikes from within 80° of its front at the shield's face, letting through 5% of
  the damage. A weapon that lands on a guard bounces off it: after the hitstop the swing
  runs back up its own arc at 1.4 times its speed for 0.22 s and fades to the stance, the
  move ending with it (`Animator::rebound`); `Attacker::recoil` counts down meanwhile and no
  new move starts, which is the defender's opening for a guard counter (Elden Ring's
  bounce). In every hitstop the struck body shakes side to side, tapering off, by more for
  longer hitstops (`Animator::shake_for`, Sakurai's hit-stop shake). A guard has three
  answers, kept in a `Defense` on anything an `Attacker` goes for: raised within 0.2 s of a
  weapon's blow landing (0.07 s if it came down under 0.4 s before, so mashing doesn't
  work), it deflects (Sekiro, Elden Ring's parry): no damage, the attacker's blade flies
  back harder and it stays open 0.9 s, and the shield swats out (`shield_deflect`); a
  blocked blow shoves the defender back and holds it in shield-stun (no new move for the
  hitstop and 0.15 s); a hit window with `breaks_guard` (the great sword overhead, the
  shield bash) breaks the guard: the shield is flung open (`guard_broken`) and blocks
  nothing for 1 s, whatever the parameters say. Presses wait in the buffer while a fighter
  can't act and go the moment it can. Graph states `sword_stance`, `shield_guard`, `greatsword_stance` and the
  arms-only layers `sword_carry`, `greatsword_carry` and `bow_carry` are set by parameters
  of the same names. A weapon stance walks: by `speed` it blends into the locomotion (walk,
  sidestep, backpedal) with the stance's upper body layered on from the spine up (its
  `*_moving` clip: hips square, the trunk turned by what the standing stance puts in both,
  so the guard holds while the legs step). [`Footwork`](src/footwork.rs) keeps a fighter at
  its `measure` from its foe (its `Attacker`'s target unless set), facing it: it steps in
  (0.8 m/s) or back (0.7 m/s) once it is more than `slack` off, circles round the foe when
  the `circle` parameter says (-1 right, 1 left), rests while its own move, an evasion, a
  knock-back or a fall plays (a fighter shoved back by a bash steps back in after), and
  stands its ground while the foe's move plays. It moves the `Transform` and writes `speed`
  and `heading`, or publishes `velocity` with `move_transform` off. A move with a `Pairing` is
  a riposte played with its victim ([`paired`](src/paired.rs), Unreal's Contextual
  Animation and FromSoftware's throws): a light press at a foe whose blade was just
  deflected (`Attacker::open`) or whose guard was just broken, within 2.4 m and 60° of the
  front, throws the set's riposte (`sword_riposte`, `greatsword_riposte`; in a cancel window
  it comes before the link). The foe starts `riposted` on the same frame, is moved onto its
  spot in front facing back over 0.25 s and held there (`Riposted`); the blade goes in on
  the keyed frame, unblockable, for about three times a thrust; nobody else's blows touch
  the pair; the foe sags on the blade, drops to a knee, falls on its back and gets up out of
  `get_up_back`. [`props`](src/props.rs) spawns matching weapons on the hands
  (`spawn_sword`, `spawn_shield`, `spawn_greatsword` with the off hand reaching for the hilt
  by the clip's `grip` curve, `spawn_bow` with a string from both tips to the draw hand and
  a nocked arrow) and `shoot_arrow` flies a prop arrow that sticks. Blade blows under the
  ribs don't fold a body onto a knee (`Hurt` keeps that for blunt blows to the liver).
- **Grips.** [`grip`](src/grip.rs) fits held items to the hands people see. Clips and props
  share one standard fist per hand (origin at `GRIP`, fingers −Y, thumb side −Z, palm toward
  `PALM`). An imported model's [`Retargeter`] turns each visible hand so its palm faces the
  standard way (knuckles and all, not just the hand's direction) and measures where its fist
  closes: behind the knuckles and a palm's depth plus a sword grip's radius below them,
  scaled by the hand's size. Props attached `in_fist` and two-handed reaches with `fist`
  then hold the item in that fist, and a `Reach` with `turn` also turns the off hand to the
  grip (the great sword's left hand is held the same way round as the right). Each prop
  declares its handle (`HeldItems`: axis, radius, length), a hand holding one is closed on
  it, and `Retargeter::wrap` curls each finger segment from the knuckle out until it
  touches the handle (joint-lock-on-contact, Rijpkema and Girard 1991), so a bow's thick
  riser and a sword's grip close differently. `Retargeter::grip_report` measures a posed
  hand on its handle (palm gap, finger penetration and gaps, thumb opposition, handle size
  over hand length) and `cargo run -p engine_anim --example grip_check --release` runs the
  paddock and reports every held hand. Each item's grip is data, `GripPresets`
  (`assets/anim/grips.json`, built in): its handle's size, its seat in the fist (slid along
  the handle, rolled about it) and an extra curl per finger. Changing an entry re-seats every
  hand holding that item; the editor's Grips tab draws a chosen hand's grip over the scene
  view (handle, palm, finger segments coloured by their gap), shows the measurements against
  the grip research's limits, tunes the seat and finger curls live and saves the file.
- **Getting up.** A person whose weight returns to 0 while lying flat gets up rather than
  blending straight to standing: `get_up_back` (sits up, tucks a leg, plants a hand and a
  knee, steps up) or `get_up_front` (palms down, pushes up to all fours, kneels, steps up),
  with hands, knees and feet planted by IK on the floor. The clip starts from where and how
  the body lies, its first frame lined up with the body and blended in from the limp pose;
  foot IK stays off while on the floor. It reports `getting_up` and `got_up`
  `AnimationEvent`s so a mover knows when to take over again. A body moved far from its
  entity while limp (more than `GET_UP_REACH`) blends straight back to standing.
- **Bracing.** `RagdollTone` gives a limp body muscle tone: each joint turns toward its
  animated angle, with no pull toward a place and no help against gravity, so a falling
  person holds the shape of the `fall_brace` clip (arms reaching to take the fall, knees
  bent, chin tucked) until the first hard landing relaxes it.
- **Faces.** Imported people with Biped face joints (eyes, lids, jaw, mouth corners, lips,
  brows, cheeks) get a `Face`: seeded blinks, eyes that lead the head toward `LookAt` or
  `Face::look_at` (clamped to their sockets) and glance about otherwise, an effort
  expression from the `effort`, `brace` and `flex` curves (narrowed eyes, brows down and
  knit, mouth pulled into a grimace over gritted teeth), and a limp body's drooping lids and
  hanging jaw. It runs after retargeting, on the imported skeleton.
- **Time.** Every animator uses `Time::delta_for(LocalTimeScale)`, so `TimeDilation` slows
  animation and a hero who ignores world dilation keeps moving at full speed. Animators
  beyond `lod_distance` from the simulation focus update at a quarter rate. Beyond the
  `SimulationRange` they rest: the last pose stays, with a fresh one every 2 s
  (`REST_POSE_SECS`), and procedural layers, IK, skinning and demo walkers skip them
  (`Animator::posed`); on waking, gaits, springs, muscles and car rigs start their motion
  history over (`Animator::fresh`). Car wheels probe the ground again only once they move.
  `cargo run -p engine_anim --release --example paddock_bench -- 20 150 --profile` times the
  paddock without a renderer.
- **Loading.** The paddock's generated bodies take seconds to make, so they are made off the
  main thread: `demo::prefetch` starts them on a worker (`demo::ready` says when they are
  in) and `spawn_demo` then makes none; a streamed cell can use `demo::build_demo` (worker)
  and `demo::place_demo` (about a millisecond). The skinning pass keeps each mesh's morph and
  edge tables, so a character arriving doesn't redo every other mesh's.
- **World shifts.** On a `WorldShift` (floating origin, a new planet's frame) planted feet,
  spring chains, muscle jiggle, wheel contacts, look and reach targets and demo paths move
  with the world, so nothing pops, whips or slides.
- **Villagers at their spots.** An NPC schedule raises `sit`, `sleep`, `hammer`, `hoe` or
  `lean` while a person uses a spot, and the humanoid sits down on the seat behind it (0.45 m
  high, its middle 0.38 m back), lies down in bed (head toward +Z), strikes at an anvil with
  a smith's hammer in the fist and tongs in the other hand, hoes the ground ahead, or leans
  on a wall 0.24 m behind, then gets up and walks on. `climb` turns the body to a ladder
  0.12 m ahead (rungs 0.3 m apart); the clip goes up or down with the entity and paces
  itself to how fast it rises (`LADDER_RISE`). `tools.rs` puts the hammer or the hoe in the
  hands while the parameter is up. The sitting and hoeing come from CMU motion capture
  (`bvh.rs` reads the files, `mocap.rs` retargets a stretch of a take onto the stock
  skeleton); without the fetched files posed clips stand in under the same names.
  `cargo run -p engine_anim --release --example chores_shots -- yard` draws them.
  A body made while its spot parameter is already up (a villager loaded, or time-skipped into
  bed) starts in the chore: asleep in bed, not lying down; seated, not sitting down. The
  graph settles into the state its parameters hold it in, as if they had been set long ago
  (`GraphInstance::settle`, one-shots counted as played out, without their events), and each
  body starts at its own point in the loop. A new animator settles over its first frames by
  itself; after a time skip or a teleport, send the `settle` `AnimationTrigger`
  (`engine_anim::SETTLE`). `chores_shots loaded` draws the yard loaded mid-evening.
- **Talking.** Put `talk::Speaking` (the line's text, when it started, who it is said `to`,
  Yarn mood tags) on a body and `talk.rs` does the rest: the line is spelled out into
  Meta's 15 visemes with Klatt-style durations (about four syllables a second, pauses at
  commas and stops), blended by dominance so the lips still close on m, b and p and round
  on oo and w (`talk/lipsync.rs`); the mouth, brows on stressed words and the mood (happy,
  angry, afraid, sad, pained) drive the face rig and the ARKit `FaceControls`. The speaker
  glances away as a line starts and back at its listener, nods on stressed words and talks
  with its free hands through longer phrases (open palms, an offered hand, a hand on the
  chest, a shrug, hands together, pointing: `talk_gesture`, `talk_gesture_kind`); the
  listener turns to the speaker and nods at phrase ends. `wave` (0..1, `WAVE`, left alone by
  talk) raises the right hand beside the head, palm out, and swings it slowly side to side,
  over standing or walking: an upper-body layer the game ramps up for a greeting. `ConversationCamera` (or the
  `anim.talk_camera` API) frames whoever speaks over the other's shoulder, keeping to one
  side of the line and cutting on each new line. Each mood is strong enough to read across
  a room: a smile with raised cheeks, anger's lowered knitted brows and lifted lip, fear's
  raised brows and wide eyes (also on Biped face rigs), sadness's lifted inner brows and
  drooping mouth, pain's squinting grimace. The tongue (a joint ending in `tongue`) is
  shaded as inside the mouth (`SkinVertex::cavity`), so it no longer mirrors the sky.
  `talk_shots moods` draws the same line said in each mood.
- **Merrymaking (`merry.rs`, `build/humanoid/merry.rs`).** The game's `dance`, `pipe`,
  `clap` and `count` (0 or 1, as the NPC module's ring dance and hide and seek set them) are
  eased into `dancing`, `piping`, `clapping` and `counting`, each a layer above the hips over
  whatever the legs do. Dancers hold their arms low and out with the hands half closed, the
  chest and head bobbing on the steps; next to each other in a ring (on each other's left
  and right, shoulders within both arms' reach) they take hands: each pair's hands meet at
  the lowest point both arms reach, a little ahead, by two-bone IK (`merry::join_hands`,
  after the reach IK), so a child and a grown-up meet nearer the child. A piper holds a pipe
  at the lips in both hands (`tools::Tool::Pipe`, attached to the head; the clip's IK puts the
  hands on it), the head bobbing and the trunk swaying; onlookers clap palm to palm twice a
  second; a child counting bows its head with a hand flat over each eye.
  `generated_shots merry <rocketbox dir>` films a ring of eight round a piper with onlookers
  and a counting child (`MERRY_OFF`, `MERRY_FILM`, `MERRY_AT`).
- **An evening at the inn (`inn.rs`, `build/humanoid/inn.rs`).** The NPC module's tavern
  sets `toast`, `sing`, `cheer` (0 or 1), `drunk` (0..1), `brawl` and `knocked_down`, and
  sends `punch` and `flinch`. Anyone drinking (drunk at all, toasting or singing, and not
  fighting or cheering) has a pewter cup in the right fist (`tools::Tool::Cup`, while the
  eased `holding_cup` is up), held upright before the belly by IK. A toast lifts it high
  ahead with the trunk leaning back and the mouth open; singers sway with the chin up and
  sweep the free hand out palm up; the drunk's trunk and head loll round in a slow loop
  over whatever the legs do; onlookers cheer with both fists pumping over the shoulders.
  `brawl` raises the boxer's guard (`guarding`), each `punch` throws the next of jab,
  cross, hook and uppercut over it, a `flinch` (held back until the punch lands) snaps the
  head and trunk back out of the guard and back in, and `knocked_down` knocks it out
  (`knocked_out` with `downed`): the head snaps back, it reels a step on going legs, sits
  down hard and falls flat on its back, the head bouncing once, and lies as `downed_back`
  until it gets up. Drunk enough, the walk itself staggers (`drunk_walk`, blended in step by
  the eased `swaying`): the right foot lurches long across the line, the left catches it out
  wide, the hips swing and roll and the arms hang out for balance. `generated_shots inn <rocketbox dir>` films a table, a drunk, a brawl and its
  ring (`INN_OFF`, `INN_FILM`).
- **By the water (`water.rs`, `build/humanoid/water.rs`).** The NPC module's waterside, boats
  and ferries set `fish`, `sit_edge`, `skip`, `row`, `haul` and `in_boat` (0 or 1) and send
  `reel` and `throw`; the module eases its own copies, fishing standing at the bank or seated
  in a boat (`in_boat`). A fisher holds a rod (`tools::Tool::Rod`) out over the water in
  both fists by IK, the left up the rod from the right, jigging it now and then; the line
  runs from the tip to a red float on the water (0.4 m under a bank, 0.25 m under a deck).
  `reel` strikes the rod up near upright, pumps it twice against the fish and lowers it
  again. On the bank's edge the legs hang over and swing in turn, leaning back on the hands.
  A rower sits facing the stern and pulls the oars (`Tool::Oars`, each from the fist through
  its lock at `OARLOCK`) from the catch in to the ribs, the blades in the water on the drive
  and lifted clear on the recovery. A ferry hauler pulls the rope at its right hand over
  hand. A child skipping holds a flat stone (`Tool::Stone`); `throw` crouches, draws it back
  low, whips it round flat at hip height, lets go ahead (`stone_release`), follows through,
  and stoops for the next, empty-handed until it picks it up. `generated_shots water <rocketbox dir>`
  films all six (`WATER_OFF`, `WATER_FILM`).
- **Market day and the stocks (`market.rs`, `build/humanoid/market.rs`).** A shopper carrying
  a `basket` holds a wicker basket (`tools::Tool::Basket`) on the left forearm; `pay` reaches
  a coin across the stall and `hand_over` passes a parcel (`Tool::Ware`) over the counter. In
  the `stocks` the whole body sits low behind the boards, bent forward with the neck and both
  wrists through them (a runtime IK pass puts each wrist beside this body's own neck); `lock`
  and `unlock` are the guard's two hands bringing the top board down or lifting it (events
  `boards_shut`, `boards_open`), `flinch` jerks the head aside with a wince, `drink` tips it
  up to the cup that kin `give` (`Tool::Cup`). `jeer` shakes a fist and points with the
  other hand on the hip, and a jeerer's empty-handed `throw` (no `carry`, no `skip`) is an
  overarm pelt (`Tool::Pelt`, released at `pelt_release`). `generated_shots market <rocketbox dir>`
  films a square with two stalls and a culprit in the stocks (`MARKET_OFF`, `MARKET_FILM`).
- **Weddings and funerals (`rites.rs`, `build/humanoid/rites.rs`).** A bearer with
  `carry_coffin` takes the coffin on the outer shoulder, the inner hand steadying its side and
  the head tipped away (the side comes from where the other bearers stand); `lift` is a squat
  and rise together and `set_down` the same in reverse, and `build::humanoid::coffin_raised` gives the
  game the coffin's height through the lift. `lower` pays out the straps hand under hand,
  `bow` bows the head with hands clasped low. `hold_hands` joins right hands face to face,
  and `give_ring` brings the giver's right hand and the bride's left together at the chest
  with a ring (`Tool::Ring`) in it. `arm_in_arm` slips one arm through the partner's (a
  runtime IK pass lays the hand on the partner's forearm); `cheer` throws both arms up once,
  `toast` raises a cup, and a `throw` from a guest with no `jeer` scatters grain underarm
  (event `grain_cast`). `generated_shots rites <rocketbox dir>` films a church door and a
  funeral passing to the grave (`RITES_OFF`, `RITES_FILM`).
- **Wash day and the town crier (`town.rs`, `build/humanoid/town.rs`).** A washer at the
  water or the tub (`wash`) kneels up over the board rubbing the linen with one hand, a
  battledore (`tools::Tool::Battledore`) resting in the other, and `beat` swings it up and
  down flat on the linen twice (event `battledore_hit`). The washing rides on the left hip
  with the arm over the basket (`Tool::LaundryBasket`) while `laundry` is up, or `basket` on
  one who has been at the washing in the last `town::WASHER_SECS` (a shopper's basket stays
  on the forearm). `hang` stoops to the basket at the feet and pegs a piece of linen out on
  the line, held between the hands (`Tool::Linen`, event `washing_pegged`); `take_in`
  unpegs one and drops it in the basket. The crier rings a handbell held up by the head
  (`bell`, `Tool::Bell`, event `bell_ring` at each swing) with the proclamation rolled in
  the left fist, `unroll` opens it between the hands, `read` holds it at the chest and reads
  out, `roll_up` rolls it again. `generated_shots town <rocketbox dir>` films a cottage on
  wash day and a crier in the square (`TOWN_OFF`, `TOWN_FILM`).
- **The farming year and fetching water (`fields.rs`, `build/humanoid/fields.rs`).** A
  sower (`sow`) walks with the seed-lip on the belly (`Tool::SeedLip`) and flings a handful
  out to the right from it each pass (event `seed_cast`) over the legs' walk. A reaper
  (`reap`) stoops in the corn, closes the left hand on a handful and draws the sickle
  (`Tool::Sickle`) through under it (event `sickle_cut`), laying the cut aside; a binder
  (`bind`) sweeps the cut together, and the `bind` trigger gathers an armful up, ties it
  with a band and lays the sheaf down (`Tool::Sheaf`, events `sheaf_bound`, `sheaf_laid`).
  The game drops `reap`, `bind` and `hoe` for the step on: the legs walk it while the trunk
  stays stooped (`stooped_step`) and the sickle and hoe stay in hand for
  `fields::HELD_SECS`. `draw` turns the well's windlass with both hands on its handle
  (`Tool::Crank`, the axle at `WINDLASS` in the winder's frame); `dip` kneels at the water's
  edge and dips a pail from each hand in turn (`Tool::Pails`, the water `DIP_WATER_BELOW`
  under the bank, `DIP_AHEAD` out); `carry_water` carries them full at arm's length and the
  `set_down_pails` trigger squats and stands them at the sides. `generated_shots fields
  <rocketbox dir>` films a harvest, a sower and a hoer, a well and a pond (`FIELDS_OFF`,
  `FIELDS_FILM`).
- **Hauling (`haul.rs`, `build/humanoid/haul.rs`).** `carry_load` with one of `carry_crate`,
  `carry_sack` or `carry_barrel` carries that load (`Tool::Load`): a crate on both forearms
  at the belly, a barrel hugged to the chest, a sack slung on the right shoulder. The
  `lift_load` trigger squats over the piece `LOAD_AHEAD` out, grips it (`LOAD_GRIPPED`),
  drives up and settles it (`LIFT_LOAD_SECS`); `set_down_load` squats and sets it down,
  letting go at `LOAD_RELEASED`. The game keeps the params up from `lift_load` to the end
  of the set-down and hides its own piece between the grip and the release; the load in
  the hands is this crate's. `generated_shots haul <rocketbox dir>` films three porters
  across a warehouse yard (`HAUL_OFF`, `HAUL_FILM`).
- **The lamplighter (`lamp.rs`, `build/humanoid/lamp.rs`).** `lamp_pole` carries the long
  pole upright in the right hand over the walk (`Tool::Pole`, the brass snuffer cap on its
  tip, a wick out of its side). The `light_lamp` trigger takes it in both hands, raises it
  till the tip is in the lantern's door (`LANTERN`, 2.75 m up and 0.65 m ahead), turns the
  wick to light it at `LAMP_CHANGES` and brings it down (`TEND_SECS`); `snuff_lamp` caps the
  flame the same way (events `lamp_lit`, `lamp_snuffed`). With `light_lamp` up and no
  trigger seen it reaches up and holds. The wick burns while the game's `pole_flame` is up,
  or without it after `light_lamp` until `snuff_lamp`. `generated_shots lamps <rocketbox
  dir>` films a dusk street, one lighting and one putting out (`LAMPS_OFF`, `LAMPS_FILM`).
- **Street players (`busk.rs`, `build/humanoid/busk.rs`).** `juggle` keeps a three-ball
  cascade going: the hands throw from the inside and catch at the outside on the beat
  (`JUGGLE_BEAT`, events `juggle_throw_r` / `juggle_throw_l`), the eyes up on the balls.
  The balls (`Tool::Balls`) are this crate's: each flies the arc two beats of free fall make
  (`JUGGLE_PEAK`) from one fist to the other and rides in the palm between, timed by a
  clock (`juggle_clock`) that the throws set right. `puppets` works a glove puppet on each
  hand up over the head (`Tool::Puppets`, a king and a fool), one scurrying and thwacking,
  the other ducking out of sight and popping up; the booth's playboard should be a little
  over the puppeteer's head. Triggers: `lay_hat` and `lift_hat` squat to the upturned hat
  0.66 m ahead (on the ground at 1.0 s, off it at `HAT_UP`), `bow` sweeps the arm into a
  deep bow, `toss_coin` lets the coin go at `COIN_LET_GO`, `laugh` (head back, shoulders
  shaking, the face's `laugh` curve) and `gasp` (hands to the mouth, the `fear` curve).
  `generated_shots busker <rocketbox dir>` films a market square (`BUSK_OFF`, `BUSK_FILM`).
  The puppet show's loop time is written to `puppets_clock` (s, 0..`PUPPETS_SECS`) for the
  sound to keep time with.
- **The cutpurse (`nip.rs`, `build/humanoid/nip.rs`).** `cut_purse` leans in behind the
  mark, eyes still on the show, the knife hand at the purse and the other cupped under it,
  cuts the strings at `PURSE_CUT` (event `purse_cut`) and tucks the purse at its own belt
  (`BELT_PURSE`) by `PURSE_TUCKED`; `pick_side` (-1 or +1) says which side ahead the purse
  is on (`PURSE_AT`, the cutpurse's height's). The knife and the cut purse in hand are this
  crate's (`Tool::Nip`); the purse on the mark and at the belt after are the game's.
  `give_up` throws the hands up, open, beside the head, and `hands_up` (0 or 1) holds them
  there; `pat_purse` pats the belt for a purse that is gone, head down. `generated_shots
  cutpurse <rocketbox dir>` films a crowd round a juggler (`NIP_OFF`, `NIP_FILM`).
- **The inn dog (`build/dog.rs`, `actions.rs`, `build/humanoid/hound.rs`).** A dog's triggers
  `beg` (down on the haunches and up, forepaws raised, tail sweeping, `BEG_SECS`), `catch`
  (head up, mouth wide, the jaws snapping shut at `CATCH_SNAP` on whatever is at
  `CATCH_MOUTH`, then chewing; event `catch_snap`), `wag`, and now `sniff` and `play_bow`
  too, cut in at once like `bark`. A person's `toss_scrap` throws underhand, the scrap
  (`Tool::Scrap`) leaving the fingers at `SCRAP_LET_GO` from `SCRAP_FROM`; `pat_dog`
  squats and pats the head of a dog standing 1.3 m ahead (`PAT_DOG_AT`). `generated_shots
  inn_dog <rocketbox dir>` films the inn's yard (`DOG_OFF`, `DOG_FILM`).
- **Chores at the door (`yardwork.rs`, `build/humanoid/yardwork.rs`).** `broom` (0 or 1)
  carries a besom in the right hand; with `sweep` up too it is swept in strokes across the
  ground ahead, the left hand on the shaft's top before the chest; with `lean` up too it
  stands upright and both hands rest on its top (a `lean` with no besom is still against a
  wall). The besom stands on the ground under two hands, its shaft sliding through the fists
  (`BROOM_LENGTH`), and carried in one its twigs are `BROOM_BELOW` from the fist. `cloth`
  holds a cloth up by two corners and `shake_cloth` shakes it out twice (`SHAKE_SECS`).
  `axe` rests the axe's head on a chopping block `BLOCK_AHEAD` ahead with its top
  `BLOCK_TOP` high; each `chop` swings it up over the head and down into the block at
  `CHOP_HIT` (event `axe_hit`, knees giving). `gather_logs` squats by the block and picks
  up the split pieces either side of it (`GATHER_FROM`), in the arms by `GATHERED`;
  `carry_logs` carries the armful. `wave` waves hello, with the left hand while the right
  holds the besom or the axe. The besom, cloth, axe and armful are this crate's
  (`Tool::Broom`, `Cloth`, `Axe`, `Logs`); the block, woodpile and pieces on the ground
  the game's. `generated_shots yardwork <rocketbox dir>` films a house front (`YARD_OFF`,
  `YARD_FILM`).
- **Street hawkers (`hawk.rs`, `build/humanoid/hawk.rs`).** `cry_wares` draws a breath,
  throws the head back and shouts the cry in two breaths (the face's `shout`, event `cry` at
  `CRY_AT`, `CRY_SECS`), the right hand cupped at the mouth, or with the hands full (a load,
  the pails, `carry_water`) the head and chest alone. `serve_wares` serves a buyer standing
  `BUYER_AHEAD` ahead over `SERVE_SECS`, the ware in the buyer's hands at `WARE_HANDED`
  (event `ware_handed`): holding a crate (`carry_load` with `carry_crate`) the right hand
  takes a pie off it and holds it out on the palm, the left keeping the crate; otherwise, the
  pails set down at the sides, a squat to dip a tin measure in the right one, up, a lean to
  the buyer's jug (its mouth at `MILK_INTO`, on an upturned crate) and the milk poured. The
  game's `pie_crate` shows pies on the crate. The pie and the measure are this crate's
  (`Tool::PieCrate`, `Tool::Measure`, while `holding_pie` and `holding_measure`); the jug
  and the pails on the ground the game's. `generated_shots hawkers <rocketbox dir>` films a
  street with a pie-man and a milk-woman (`HAWK_OFF`, `HAWK_ONLY`, `HAWK_FILM`).
- **Caught in a shower (`shower.rs`, `build/humanoid/shower.rs`).** `cover_head` (0 or 1)
  raises the left forearm over the head, the palm flat on the hair and the head ducked,
  laid over the left arm and the neck so the right arm and the legs keep their run; it goes
  up fast (`covering_head`, eased in 0.12 s). `shake_off` brushes each arm down with the
  other hand and flicks both at the sides (`SHAKE_OFF_SECS`); `feel_rain` holds the right
  palm out and up and turns the face to the sky (`FEEL_RAIN_SECS`, event `palm_out` at
  `PALM_OUT`). `generated_shots shower <rocketbox dir>` films townsfolk running for two
  doorways in the rain (`SHOWER_OFF`, `SHOWER_ONLY`, `SHOWER_FILM`).
- **Shop fronts (`shop.rs`, `build/humanoid/shop.rs`).** The keeper stands `KEEPER_OUT` out
  from the wall facing the street, the window board (`BOARD_TOP` high, `BOARD_LENGTH` long,
  `BOARD_DEPTH` deep) along the wall to the keeper's right from `BOARD_FROM`. Triggers:
  `open_shutter` / `close_shutter` turn to the shutter and pull it down onto its brackets or
  lift it back (`SHUTTER_SECS`, events `shutter_down` / `shutter_up` at `SHUTTER_DONE`);
  `lay_out` sets a loaf from the arms at the next of `BOARD_SPOTS`, `take_in_ware` takes the
  last back (`LAY_SECS`, events `ware_laid` / `ware_taken` at `LAID`); `serve_board` takes
  the last loaf laid and holds it out on the palm to a buyer `BUYER_OUT` from the wall
  (`SERVE_BOARD_SECS`, `ware_handed` at `BOARD_HANDED`). `shop_laid` counts the loaves out
  (opening clears it); `holding_board_ware` draws the loaf on the palm. The game's
  `carry_loaf` / `carry_parcel` ease `carrying_loaf` (a loaf along the left forearm) and
  `carrying_parcel` (a tied parcel before the chest in both hands). `generated_shots shops
  <rocketbox dir>` films a baker's morning (`SHOP_OFF`, `SHOP_ONLY`, `SHOP_FILM`).
- **Sitting out of an evening (`evening.rs`, `build/humanoid/evening.rs`).** The game's
  `carry_stool` (0 or 1) eases `carrying_stool`: a three-legged stool (`STOOL_HEIGHT` to the
  seat, the seat `STOOL_SEAT` round) under the right arm, the seat against the side, the legs
  out ahead and the fist round one of them at `STOOL_FIST`, laid over the right arm alone
  so the walk keeps its left arm. `call_out` cups the right hand at the mouth for two calls
  and beckons twice, palm in (`CALL_OUT_SECS`, event `call` at `CALL_AT`). `generated_shots
  evening <rocketbox dir>` films two neighbours bringing stools out to sit and a mother
  calling her child in (`EVENING_OFF`, `EVENING_ONLY`, `EVENING_FILM`).
- **On horseback (`ride.rs`, `build/humanoid/ride.rs`).** The game puts the rider's root at
  the saddle's seat point less `RIDE_HIPS` (times height / 1.8), turned with the horse, and
  sets `ride` (0 or 1, easing `riding`, a whole-body layer), `ride_gait` (0 stand, 1 walk, 2
  trot, 3 canter, 4 gallop; one loop each `RIDE_SECS`) and `ride_turn` (−1 to 1, a lean into
  the turn). The feet stay in the stirrups at `STIRRUPS`, the rein fists near `REINS`; the
  trot rises once a stride, the gallop stands in a two-point seat; the clips carry `floor`,
  so foot IK leaves the feet in the irons. `mount` (`MOUNT_SECS`) starts on the ground
  `MOUNT_DROP` under the seat, `MOUNT_SIDE` to the horse's left, with a hand in the mane and
  one on the cantle, and ends astride (event `mounted`); `dismount` (`DISMOUNT_SECS`) lands
  there (event `landed`). The root jumps onto the seat as the mount starts and back to the
  ground as the dismount ends, so neither fades across it. `whistle` puts two fingers to the
  lips (upper body; event `whistle` at `WHISTLE_AT`). `generated_shots riders <rocketbox
  dir>` mounts, rides the four gaits round a bend and dismounts, with a stand-in saddle,
  irons and reins (`RIDE_OFF`, `RIDE_ONLY`, `RIDE_FILM`).
- **Crafts out of doors (`crafts.rs`, `build/humanoid/crafts.rs`).** One param at a time (0
  or 1, eased in about a third of a second) starts a craft: `scrape` (the tanner's two-handled flesher
  down the hide on the beam at `HIDE_AT`), `mend` (netting needle through a net hung at
  `NET_AT`), `plane` (the boatwright along the hull's top at `HULL_AT`), `saw` (a plank's edge
  at `PLANK_AT`, event `saw_stroke`) and `twist_rope` (yarn held toward the wheel at
  `YARN_AT` while the game walks the ropemaker backward); seated on the stool with `sit`,
  `throw_pot` (both hands round the pot at `POT_AT`, the wheel's head under it between the
  knees) and `spin` (fibre drawn from the distaff at `DISTAFF_AT`, the spindle twirled by the
  right knee). The bent crafts lean from the hips; the seated ones layer over the sitting
  body. The tools are drawn in the hands. The cooper is the smith's `hammer` (the cask's rim
  at the anvil face). Triggers: `set_out` / `pack_in` (bend and set the work down ahead, or
  take it up), `set_aside` / `set_aside_left` (lift a finished piece and set it down by the
  wall behind, event `set_down` at `SET_DOWN_AT`). `generated_shots crafts <rocketbox dir>`
  is a street of seven pitches (`CRAFT_OFF`, `CRAFT_ONLY`, `CRAFT_FILM`).
- **Limewashing (`limewash.rs`, `build/humanoid/limewash.rs`).** `carry_bucket` (0 or 1)
  carries the lime pail in the right hand with the brush standing in it; `limewash` brushes
  the wall `WALL_OUT` ahead with both hands on the long brush, cross strokes over the head,
  down strokes at the chest and low strokes from a bent back, about 2.3 m to 0.45 m. Triggers:
  `set_down_bucket` stands the pail at `BUCKET_AT` (event `bucket_down` at `BUCKET_DOWN_AT`)
  and draws the brush out by `BRUSH_OUT_AT`; `dip_brush` (pail at `DIP_BUCKET_AT`, to the
  right and back toward the wall, where it sits once the worker has stepped left along the
  wall) and `dip_brush_left` (mirrored) dip and wipe on the rim (event `brush_dipped` at
  `DIPPED_AT`); `take_up_bucket` stands the brush in the pail and lifts it (event `bucket_up`
  at `BUCKET_UP_AT`, when the game hides its ground pail). The brush and the carried pail are
  drawn in the hands. `generated_shots limewash <rocketbox dir>` whitens a house front with
  two workers and a passing carrier (`LIME_OFF`, `LIME_ONLY`, `LIME_FILM`).
- **Out in the wilds (`hunt.rs`, `build/humanoid/hunt.rs`).** `chill` (0..1) hunches the upper
  body with the arms wrapped round the chest and a shiver through it, over walking or
  standing; `warm_hands` holds the palms out to a fire `FIRE_AHEAD` ahead and rubs them
  together now and then; `skin` kneels (over `SKIN_EASE`) at a kill lying across the way
  `CARCASS_AHEAD` ahead, the left fist drawing the hide back and the knife cutting under it
  (event `knife_cut` at `KNIFE_CUTS`); `carry_hide` carries the rolled hide on the left
  shoulder. Triggers: `study_track` (down on the left knee, a finger to the print at
  `TRACK_AT`, event `track_read`, then a look and a point ahead along the trail), `yawn` (a
  stretch with the fists over the head, the jaw open), `take_hide` (the hide rolled up from
  the kneel, onto the shoulder at `HIDE_UP_AT` with event `hide_up`, and up; the game sets
  `skin` 0 and `carry_hide` 1 with it). The knife and the roll are drawn in the hands.
  `generated_shots hunt <rocketbox dir>` is a clearing with a trail, a downed deer and a camp
  fire (`HUNT_OFF`, `HUNT_ONLY`, `HUNT_FILM`).
- **Tending hurts and gear (`tend.rs`, `build/humanoid/tend.rs`).** Triggers played over the
  body: `splint` (down on the sound knee, the hands working a binding round the shin of the
  leg `splint_side` names, −1 left or +1 right, two pulls tight and up; events `splint_set`,
  when the game puts `props::spawn_splint` on the leg, and `splint_tied`), `lay_hands` (a
  healer's palms held over the chest of a patient `PATIENT_AHEAD` ahead, circling a little,
  event `healed`) and `whetstone` (a blade across in front in the left fist, four strokes of
  the stone along its edge with `whet_stroke` events, then a look along it; we draw the
  blade and the stone). `generated_shots tend <rocketbox dir>` is a healer's yard
  (`TEND_OFF`, `TEND_ONLY`, `TEND_FILM`).
- **Work on the quay (`quay.rs`, `build/humanoid/quay.rs`).** The param `coil_rope` eases
  `coiling` (upper body: the coil hangs from the left fist, the right hand draws the rope back
  an arm's length and lays each loop on it). Triggers: `throw_line` (half the coil into the
  right hand, swung back low and heaved out underarm, event `line_thrown`; the line flies
  `THROW_REACH` ahead, or the game's `throw_reach` m, lands `LINE_LANDS_BELOW` under the feet
  and lies there from the left fist until a `make_fast`), `make_fast` (a squat at a bollard
  `BOLLARD_AHEAD` ahead, the rope passed round it in turns, a hitch, two pulls back, event
  `made_fast`) and `fend_off` (a boat hook in both fists set on a hull at `BOAT_HULL_AT`, one
  long leaning push, event `fended`). We draw the coil, the line and the hook.
  `generated_shots quay <rocketbox dir>` is a harbour quay (`QUAY_OFF`, `QUAY_ONLY`,
  `QUAY_FILM`).
- **Work in caves and dungeons (`delve.rs`, `build/humanoid/delve.rs`).** Params: `carry_torch`
  eases `carrying_torch` (left arm only: a lit torch held up ahead, its light with it), `mine`
  eases `mining` (a pick swung into a face `SEAM_AHEAD` ahead at `SEAM_HEIGHT`, event
  `pick_strike` each swing), `pick_lock` eases `picking_lock` (on the left knee at a door, a
  tension wrench and a raking pick in the keyhole at `LOCK_AT`, event `pick_rake`). Triggers:
  `pick_snap` (the pick breaks, event `pick_snapped`), `open_chest` (kneel, lift the lid by its
  lip, let it fall open, `chest_lid(t)` gives its angle, events `lid_up`, `loot_taken`,
  `loot_stowed`; a purse in the hand between) and `pull_lever` (both hands on its cross handle,
  hauled down with the knees, `lever_angle(t)`, event `lever_down`). The pick and lock picks
  win over the torch (the game puts it in a sconce for two-handed work).
  `generated_shots delve <rocketbox dir>` is a dungeon hall (`DELVE_OFF`, `DELVE_ONLY`,
  `DELVE_FILM`).
- **The smithy and the still room (`smithy.rs`, `build/humanoid/smithy.rs`).** Params: `forge`
  eases `forging` (squared up to an anvil `ANVIL_TOP` high `ANVIL_AHEAD` ahead, the tongs in
  the left fist holding a bar on its face, three hammer blows a loop, event `hammer_strike`),
  `bellows` eases `blowing_bellows` (the handle hauled down from `BELLOWS_UP` to
  `BELLOWS_DOWN` with the knees, event `bellows_blow`; `bellows_handle(down)` places the
  game's handle), `mortar` eases `grinding_herbs` (the upper body: a pestle ground round a
  mortar at `MORTAR_AT` on a bench `BENCH_TOP` high, the left hand steadying it, event
  `pestle_grind`). Triggers: `quench` (the bar carried to the trough at `QUENCH_AT` and plunged,
  event `quenched`: steam and hiss; the iron goes cold), `heat_iron` (hot again; `forge` coming
  on does it too) and `pour_flask` (flask and vial taken up from `FLASK_FROM` and `VIAL_FROM`,
  poured, event `poured`, set back at `FLASK_DOWN_AT` and `VIAL_DOWN_AT`; the game hides its
  own between). The bar glows and carries a light while hot.
  `generated_shots smithy <rocketbox dir>` is a smithy with an alchemist's bench (`SMITHY_OFF`,
  `SMITHY_ONLY`, `SMITHY_FILM`).
- **A snow day (`snow.rs`, `build/humanoid/snow.rs`).** Params: `roll_snow` eases
  `rolling_snow` (bent to a ball rolled ahead, both hands flat on its back, shuffling after it:
  the game moves the body at `ROLL_SPEED`; `ball_r` is the ball's radius, its middle at
  `ball_middle(r)`), `pack_snow` eases `packing_snow` (patting snow onto a snowman whose near
  side is `PACK_AHEAD` ahead at `pack_h`, squatting, bent or standing; event `pat_snow`).
  `ball_r` and `pack_h` are in the 1.8 m frame, so the game divides by height / 1.8. Triggers:
  `snowball` (scoop, pack, wind up and throw overarm; event `snowball_release` at
  `SNOWBALL_RELEASE`, the ball from `RELEASE_FROM` along `snowball_at(t, to)`), `hit_by_snowball`
  (a flinch, the snow brushed off the left shoulder at `HIT_ON`) and `lift_ball` (a ball on the
  ground ahead-right lifted onto a base whose top is `LIFT_BALL_ONTO`, events `ball_gripped`
  and `ball_set`, the ball along `lift_ball_at(t, r)`). The quay's thrown line also takes
  `throw_side` and `throw_drop` now.
  `generated_shots snow <rocketbox dir>` is a snowy street (`SNOW_OFF`, `SNOW_ONLY`,
  `SNOW_FILM`).
- **Stealth takedowns (`takedown.rs`, `build/humanoid/takedown.rs`).** Paired clips made on
  one clock: every attacker hand is solved onto the victim's posed neck, head, mouth, ribs or
  shoulder, every victim hand onto the attacker's forearm. The victim stands `TAKEDOWN_BEHIND`
  ahead of the attacker (× height / 1.8), both facing the same way, and the game sends both
  triggers on one frame. `takedown_choke` + `choked` (`CHOKE_SECS`; the forearm across the
  throat, clawing and kicking, `choke_limp`, lowered onto the left side, `choke_down`, then
  `out_cold_side`), `takedown_knockout` + `knocked_out_from_behind` (`KO_SECS`; a hammer fist to
  the back of the head, `ko_hit`, onto the knees and the face, `ko_down`, then `out_cold_front`
  with the hips at `KO_LIES_AT`) and `takedown_lethal` + `stabbed_from_behind` (`LETHAL_SECS`;
  a hand over the mouth, a dagger under the right ribs, `stab`, held, sagging, laid on the right
  side, `lethal_down`, then `dead_on_side`; the dagger shows until `DAGGER_SHEATHED_AT`). The
  attacker's clips play over its body and end standing; the victim's are graph states and it
  stays down until `get_up_back` or `get_up_front`.
  `generated_shots takedowns <rocketbox dir>` is a castle yard at sundown (`TAKEDOWNS_OFF`,
  `TAKEDOWNS_ONLY`, `TAKEDOWNS_FILM`).
- **Takedowns that go wrong, and on sleepers (`build/humanoid/missed.rs`).** The same paired
  solver. `takedown_choke_broken` + `broke_choke` (`CHOKE_BROKEN_SECS`): the victim tucks its
  chin, hauls on the forearm and drives its right elbow back (`elbowed`), ducks out
  (`broke_free`) and turns with its hands up while the attacker doubles over.
  `takedown_knife_twisted` + `twisted_knife_away` (`KNIFE_TWISTED_SECS`): both hands catch the
  knife wrist short of the ribs and twist it out until the dagger drops (`dagger_dropped`, the
  game drops one), then a shove free (`broke_free`). Both victims end `ESCAPED_TO` from where
  they stood, turned `ESCAPED_TURN` (the game moves the root there), back in the graph's `move`.
  On a body `asleep` in bed the attacker stands at `SLEEPER_FROM` (in the sleeper's frame)
  turned `SLEEPER_TURN`: `takedown_smother` + `smothered` (`SMOTHER_SECS`; a hand over the
  mouth, a hand on the chest, the sleeper waking, kicking and clawing at the arm until it goes
  limp, `smother_limp`, then `out_cold_in_bed`) and `takedown_sleeper_lethal` +
  `stabbed_asleep` (`SLEEPER_LETHAL_SECS`; the mouth covered, the dagger down into the chest,
  `stab`, a jerk, then `dead_in_bed`). One `out_cold_in_bed` gets out of bed as a sleeper does
  (`get_out_of_bed`, `OUT_OF_BED_SECS`, the root unmoved) when `sleep` goes down or on the
  game's `woke_in_bed`, which also gets a plain sleeper up. `generated_shots missed <rocketbox
  dir>` is a barracks by lamplight (`MISSED_OFF`, `MISSED_ONLY`, `MISSED_FILM`).
- **Takedowns from above (`build/humanoid/from_above.rs`).** The same paired solver for an
  attacker dropping onto an unaware victim: the game puts the attacker's root on the ground
  `DROP_FROM` behind the victim (its frame) at the end of the fall and starts both clips, the
  attacker's hips starting `DROP_HEIGHT` above where they land. `takedown_drop` + `dropped_on`
  (`DROP_SECS`): the knees come down on the upper back and the hands on the shoulders
  (`drop_hit`), the victim buckles onto its knees and over onto its face (`drop_down`, then
  `out_cold_front`), the attacker riding it down to crouch astride its legs, pinning its back,
  then standing. `takedown_drop_lethal` + `stabbed_from_above` (`DROP_LETHAL_SECS`): the dagger
  raised in the fall and driven down into the top of the right shoulder on landing (`stab`),
  drawn as it pitches over and sheathed (`DROP_SHEATHED_AT`); `dead_face_down` after. The
  attacker ends standing `DROP_ENDS_AT` from where its root was (the game moves the root
  there). `generated_shots drops <rocketbox dir>` is a castle yard at sundown (`DROPS_OFF`
  plays the knockout from behind from the landing, `DROPS_ONLY`, `DROPS_FILM`).
- **Dragging a body clear (`drag.rs`, `build/humanoid/drag.rs`).** By the armpits, for a body
  lying on its face (`DRAG_LIES`: `out_cold_front`, `dead_face_down`; one on its side is
  carried). The game stands the dragger `DRAG_FROM` from the body (its frame) turned
  `DRAG_TURN`, at the head facing along it, and fires `grab_to_drag` on the dragger
  (`GRAB_SECS`: a deep squat over the head, both hands worked in under the armpits, `grabbed`
  at `GRABBED_AT`, the chest hauled up) with `grabbed_to_drag` on the body, and sets
  `dragging_body` to 1: the dragger's `dragging` state holds it bent low with the hands under
  the armpits, standing or stepping backward by `speed` (`DRAG_SPEED`), while the body lies
  `dragged` (chest up, head hanging, legs trailing on the ground). The game moves the dragger
  backward and keeps the body's root at the same place from it. `let_go_drag` (`LET_GO_SECS`,
  `let_go` at `LET_GO_AT`) with `dropped_from_drag` (and `dragging_body` to 0) lowers it back
  onto its face where it is. `generated_shots drags <rocketbox dir>` is a burning street
  (`DRAGS_OFF` slides the lying body after a rescuer backing away, `DRAGS_ONLY`, `DRAGS_FILM`).
- **Helping the hurt along (`support.rs`, `build/humanoid/support.rs`).** For one sitting
  `slumped`: the game stands the helper `HELPER_AT` from it (its frame, at its right side,
  facing the same way), fires `help_up` on the helper (`HELP_UP_SECS`, over its body) with
  `helped_up` on the hurt one, and sets `slumped` 0 and `supporting` / `supported` 1. The
  helper squats beside it, draws its right arm over its own shoulders by the wrist, gets the
  left hand under it and they rise together (`on_feet` at `ON_FEET_AT`). Then both are in
  `move` with a layer each, eased from those params (`holding_up`, `leaning_on`): the helper's
  left arm round the hurt one's waist and right hand on the wrist at its shoulder; the hurt
  one's arm over the shoulders, leaning in, head down, the other arm hanging (a `lame_l` /
  `lame_r` leg limps under it). The game keeps the hurt one's root at `SUPPORTED_AT` from the
  helper's (`SUPPORT_SPEED` suits them); setting the params to 0 lets go where they stand.
  `generated_shots supports <rocketbox dir>` is a lane at dusk after a brawl (`SUPPORTS_OFF`
  gets each up alone, limping beside his friend, `SUPPORTS_ONLY`, `SUPPORTS_FILM`).
- **A stretcher carried by two (`stretcher.rs`, `build/humanoid/stretcher.rs`).**
  `spawn_stretcher` lays one on the ground (two poles `STRETCHER_GAP` apart and
  `STRETCHER_LENGTH` long, a canvas bed, feet `POLE_DOWN` high; its front toward its −Z) for a
  front and a back bearer, with the body on it (fire `on_stretcher` on the body: on its back,
  arms along its sides, head at the back). The front bearer stands ahead of it facing the
  front, the back one `BEARER_SPAN` behind him, each with `stretcher_end` 0 or 1. Both fire
  `lift_stretcher` (`LIFT_STRETCHER_SECS`, up at `STRETCHER_UP_AT`) and set
  `carrying_stretcher` 1: a squat (the back one deeper, leaning over the poles), the fists
  closing on the pole ends, a rise to `POLE_HELD`; then a layer over `move` per end
  (`stretcher_held_front` / `_back`) keeps the arms on the poles while they walk.
  `set_down_stretcher` with `carrying_stretcher` 0 lowers it (`STRETCHER_DOWN_AT`) and lets go.
  While both bearers' `stretcher_grip` curves are on, `follow_stretchers` puts the stretcher
  between their four fists and the body on its bed; otherwise it lies where it was put.
  `generated_shots stretchers <rocketbox dir>` is an infirmary courtyard of a grey morning
  (`STRETCHERS_OFF` slides the stretcher between bearers walking as usual,
  `STRETCHERS_ONLY`, `STRETCHERS_FILM`).
- **Laying a body on a stretcher (`build/humanoid/loading.rs`).** Lay the stretcher beside a
  body on its back, on its left (the body's root moved by `LOAD_MOVE` is on the bed), and
  stand the two bearers at `LOADER_AT` on its right turned `LOADER_TURN`, the front one by the
  knees (`stretcher_end` 0) and the back one by the shoulders (1). Both fire `load_stretcher`
  (`LOAD_SECS`) and the body `laid_on_stretcher`, its root moved `LOAD_MOVE` the same frame:
  they squat and lean in, slide their hands under the shoulders and back and under the hips
  and knees, rise with it to the waist (the body sagging, head back, arms hanging), step in
  over the poles and lay it down (`body_down` at `LAID_DOWN_AT`), and stand. It ends as
  `on_stretcher`; set the stretcher's `body` and they go round to its ends to lift it.
  `generated_shots loading <rocketbox dir>` is a road outside a village gate by an
  overturned cart (`LOADING_OFF` puts the body on the bed in a blink, `LOADING_ONLY`,
  `LOADING_FILM`).
- **Taking a cloak off a body (`strip.rs`, `build/humanoid/strip.rs`).** Kneel the stripper
  at `STRIPPER_AT` by the right shoulder of a body lying on its back, turned
  `STRIPPER_TURN`, and fire `strip_cloak` on the stripper and `cloak_stripped` on the body
  (`STRIP_SECS`; the body's root stays): a hand under the shoulder lifts it, the right arm is
  drawn up out of its sleeve, the body is rolled away onto its left side and the cloak tugged
  from under it, it is laid back, and the left arm is lifted and drawn across out of the
  other sleeve. It ends lying as `on_stretcher` does. At `CLOAK_TAKEN_AT` (event
  `cloak_off`) the body's `cloaked` drops to 0 and the stripper's `holding_cloak` goes to 1.
  A stand-in wool cloak is drawn spread flat on the ground under a body with `cloaked` 1 and
  bundled in the right hand with `holding_cloak` 1 (the game clears it). `generated_shots
  cloak <rocketbox dir>` is an alley behind an inn (`CLOAK_OFF` jumps the cloak into the
  hand, `CLOAK_ONLY`, `CLOAK_FILM`).
- **First aid for someone on its back (`first_aid.rs`, `build/humanoid/first_aid.rs`).**
  Kneel the helper turned `AID_TURN` at `BINDER_AT` (the right thigh) and fire `bind_leg` on
  it and `leg_bound` on the body (`BIND_LEG_SECS`): both hands press on the wound, the left
  lifts the knee while the right winds a bandage roll twice round the thigh, both tie it off
  (`bound` at `BOUND_AT`: the body's `bandaged_leg` goes to 1), the knee is let down and the
  helper stands. Or at `WATERER_AT` (by the head) fire `give_drink` and `drink_given`
  (`DRINK_SECS`): the left hand slides under the head and raises it and the shoulders, the
  right brings a leather flask to the lips (`drank` at `DRANK_AT`), the head is laid down.
  The body's root stays and it ends as `on_stretcher`. The roll and the flask show in the
  right hand while the clips have them out (curves `bandage_roll`, `aid_flask`); the bandage
  stays on the right thigh while `bandaged_leg` is 1 (the game may set or clear it).
  `generated_shots first_aid <rocketbox dir>` is the yard of a field hospital (`AID_OFF`
  puts the bandage on in a blink, `AID_ONLY`, `AID_FILM`).
- **Patting down a body and taking its purse (`frisk.rs`, `build/humanoid/frisk.rs`).**
  Kneel the thief at `FRISKER_AT` by the right hip of a body on its back, turned
  `FRISK_TURN`, and fire `pat_down` on the thief and `patted_down` on the body
  (`PAT_DOWN_SECS`; the body's root stays): both hands pat down the chest in turn, the right
  slips in under the coat while the left lifts its edge, both pat the hips, the left holds the
  belt and the right tugs the purse off the far hip (`purse_taken` at `PURSE_TAKEN_AT`; the
  body rocks toward the thief), and the thief sits back weighing it and stands. It ends as
  `on_stretcher`. A leather purse hangs at the left hip of a body with `purse_on_belt` 1 and
  sits in the right hand with `holding_purse` 1; at the tug the first drops to 0 and the
  second goes to 1 (the game clears it). `generated_shots frisk <rocketbox dir>` is a forest
  road by a tipped handcart (`PURSE_OFF` jumps the purse into the hand, `PURSE_ONLY`,
  `PURSE_FILM`).
- **Tying a captive's wrists (`tie.rs`, `build/humanoid/tie.rs`).** With a body on its face
  (`out_cold_front`), kneel the captor at `TIER_AT` by its right hip, turned `TIE_TURN`, and
  fire `tie_wrists` on the captor and `wrists_tied` on the body (`TIE_SECS`; the body's root
  stays): both wrists are taken and drawn up behind the back, crossed under the left hand,
  the right winds a rope three times round them (a coil in that hand), both knot it and pull
  it tight (`bound` at `BOUND_TIGHT_AT`: the body's `wrists_bound` goes to 1 and the rope
  stays on its wrists until the game clears it), and the captor stands. The body lies on in
  `tied_face_down`, the wrists crossed on the small of the back. `generated_shots tie
  <rocketbox dir>` is a stable yard (`TIE_OFF` puts the rope on in a blink, `TIE_ONLY`,
  `TIE_FILM`).
- **Hauling a tied captive up and marching it off (`escort.rs`,
  `build/humanoid/escort.rs`).** Firing `tied_face_down` puts any body there (set its
  `wrists_bound` too). Stand the captor at `HAULER_AT` by the captive's right shoulder,
  turned `HAUL_TURN`, fire `haul_up` on the captor and `hauled_up` on the captive, set the
  captor's `escorting` to 1, and in the same frame move the captive's root `HAULED_TO` and
  turn it `HAULED_TURN` (`HAUL_SECS`): the captor stoops, takes the collar and the rope at
  the wrists, hauls it onto its knees and up (`on_feet` at `STOOD_AT`), turns it by the rope
  and takes its right arm above the elbow. Then the game keeps the captive's root at
  `ESCORT_AT` from the captor's (`ESCORT_SPEED` is a good pace): `escort_hold` (eased from
  `escorting`) holds the captor's upper body to the arm and the rope, and anyone with
  `wrists_bound` 1 walks and stands with its wrists crossed behind it (`hands_bound`,
  eased). `generated_shots escort <rocketbox dir>` is the stable yard again (`ESCORT_OFF`
  swaps him for one standing free, `ESCORT_ONLY`, `ESCORT_FILM`).
- **Cutting a captive free (`cut_free.rs`, `build/humanoid/cut_free.rs`).** With a captive
  standing tied (`wrists_bound` 1), stand the rescuer at `CUTTER_AT` behind it, facing the
  same way, and fire `cut_rope` on the rescuer and `cut_free` on the captive (`FREE_SECS`,
  neither root moves): the captive looks round over its shoulder, the rescuer holds the
  rope at its left wrist and saws through it with the dagger (`cut` at `CUT_THROUGH_AT`: the
  captive's `wrists_bound` goes to 0 and the rope is gone; the dagger is put away at
  `KNIFE_AWAY_AT`), the captive's arms spring apart, it brings them round, rubs its right
  wrist, shakes its hands out and stands free. `generated_shots cut_free <rocketbox dir>`
  is the stable yard at dusk (`FREE_OFF` makes the rope vanish, `FREE_ONLY`, `FREE_FILM`).
- **Greetings (`greet.rs`, `build/humanoid/greet.rs`).** Stand two people face to face and
  fire the same trigger on both in the same frame: `shake_hands` (`HANDSHAKE_SECS`,
  `SHAKE_APART` root to root × height / 1.8: the right hands clasp halfway, `clasp` at
  `CLASP_AT`, three pumps together, a nod, let go) or `embrace` (`EMBRACE_SECS`,
  `EMBRACE_APART`: arms open and close round the other, the right over its left shoulder,
  the left under its right arm, heads past each other, two pats on the back, `pat` at each
  of `PATS`). Played over the body, no root motion. `generated_shots meet <rocketbox dir>`
  is a town square of an afternoon (`MEET_OFF` leaves them standing, `MEET_ONLY`,
  `MEET_FILM`).
- **Gestures (`gestures.rs`, `build/humanoid/gestures.rs`).** Signs a person makes on purpose,
  apart from the beat gestures of talking (`talk_gesture`). Fire one of `GESTURES` to play it
  over whatever the body does: `point_at` (`POINT_AT_SECS`, the right arm out along
  `POINTING`, the forefinger out, a jab, the head looking along it), `beckon` (palm up, the
  fingers curled in three times), `shrug`, `scratch_head`, and `nod_yes` / `shake_head`, which
  move only the neck and head and so play over walking or working too. Set `cross_arms` or
  `hands_on_hips` to 1 to fold the arms or put the hands on the hips while standing or
  walking (eased into `crossing_arms` / `akimbo`). `generated_shots gestures <rocketbox dir>`
  is a market lane of eight villagers (`GESTURES_OFF` leaves them standing still,
  `GESTURES_ONLY`, `GESTURES_FILM`).
- **A meal at a table (`dining.rs`, `build/humanoid/dining.rs`).** On someone seated (`sit`),
  raise `at_table` and the forearms go onto a table `TABLE_HEIGHT` high whose near edge is
  `TABLE_NEAR` ahead of the spot (eased into `dining`). Fire `eat` (spoonfuls from a bowl at
  `BOWL_AT`, the left hand steadying it), `drink_seated` (the tankard at `TANKARD_AT` up to
  the lips and back) or `toast_seated` (two facing across a table `TABLE_DEPTH` deep fire it
  together: both sit forward onto the seat's edge and reach out, heads up and looking at each
  other, the tankards meet at `CLINK_AT`, both drink). They play over the seat and key only
  the trunk, arms and head (the toast the hips too, to sit forward). `spoon_in_hand` / `tankard_in_hand` say when
  the spoon or tankard is in the hand (hide the table's tankard then).
  `generated_shots meal <rocketbox dir>` is an inn's yard (`MEAL_OFF` leaves them sitting
  with their hands on their thighs, `MEAL_ONLY`, `MEAL_FILM`).
- **Idle fidgets (`idles.rs`, `build/humanoid/idles.rs`).** Raise `fidget` on ambient people
  and, while they stand about (`move`, `speed` under `STILL_SPEED`, nothing played over
  them), every `FIDGET_EVERY` seconds or so each plays one of `FIDGETS`, never the same twice
  running, at their own pace: `look_around`, `roll_shoulders`, `rub_hands`, `shade_eyes`,
  `brush_sleeve` or the hunter's `yawn` (upper body only, over the standing idle). Any of
  them can also be fired as a trigger. `generated_shots fidgets <rocketbox dir>` is a village
  green (`FIDGETS_OFF` leaves everyone standing still, `FIDGETS_ONLY`, `FIDGETS_FILM`).
- **Swimming (`swim.rs`, `build/humanoid/swim.rs`).** A person whose `LocomotionState` says
  `Swim` (the movement module's deep water) gets `swim` raised, and the graph goes to
  `swimming` from whatever it was doing: by `speed` it treads water (upright, sat back as in a
  chair, the shins circling and the hands sculling, the shoulders at the surface), swims
  breaststroke from `BREASTSTROKE_FROM` (glide, the hands sweep out and in as the head comes
  up to breathe, the frog kick) or the crawl from `CRAWL_FROM` (each arm reaching in ahead and
  pulling under, recovering over the water elbow high, the body rolling, a flutter kick, a
  breath to the right). The root is where the movement module floats it (`WATERLINE` below
  the surface for a 1.8 m body); the clips carry the `floor` curve so the feet don't reach for
  the bed. A body the game moves itself is put in the water by raising `swim`.
  `generated_shots swim <rocketbox dir>` is a lake (`SWIM_OFF` walks them upright through the
  water as before, `SWIM_ONLY`, `SWIM_FILM`).
- **Wading (`wade.rs`, `build/humanoid/wade.rs`).** Set `wade` each frame to the water's
  depth at the feet over the body's height (0 dry, `KNEE_DEEP` 0.27, `WAIST_DEEP` 0.5). It is
  eased into `wading`, which blends the walk into wading steps: shorter, the swing foot lifted
  high and clear, the trunk leant into the push, deeper and deeper. Past the hips
  (`ARMS_FROM`..`ARMS_UP`) the arms come up out of the water and are held out for balance
  (`wade_arms`). Only a walk straight ahead wades; sidesteps and backing away keep their own
  steps. Slow waders yourself: the steps fit `KNEE_WADE_SPEED`/`KNEE_WADE_FAST` and
  `WAIST_WADE_SPEED`/`WAIST_WADE_FAST`. `generated_shots ford <rocketbox dir>` is a river
  crossing (`FORD_OFF` walks them upright through it as before, `FORD_ONLY`, `FORD_FILM`).
- **Hand in hand (`merry.rs`).** Two side by side with `hold_hands` up take hands, the
  one's left in the other's right, as dancers in a ring do: a grown-up leading a child too.
  The joined hands meet clear of both bodies (`HIP_CLEAR` shoulder half widths out from
  each), not at the taller one's hip, and close round each other (`grip_l`/`grip_r`, which
  close one hand: `HOLD_GRIP`). `generated_shots lead <rocketbox dir>` is two parents leading
  their children across the ford.
- **Children and more people (`body.rs`).** A `human` request with no model gets one of ten
  fetched Rocketbox people: the four paddock people, four more grown-ups (`woman`, `mother`,
  `farmer`, `elder`) and two children (`girl`, `boy`). Asked for a height under
  `CHILD_HEIGHT` (1.5 m), it gets a child; otherwise a grown-up within 8 cm of the height.
  Either way it is drawn at the height asked, rounded to `HEIGHT_STEP` (4 cm) so a crowd
  shares a few loaded copies; within 2 cm of their own, at their own (always given to the
  import: the children's files stand at a grown-up's height). `generated_shots families <rocketbox dir>` is the ford with
  parents and children asked for by height alone, and people watching from the bank.
- **On the shoulders (`shoulders.rs`, `build/humanoid/shoulders.rs`).** Set
  `child_on_shoulders` on a grown-up and `on_shoulders` on a child, and put the child's root
  at `ride_root(carrier height, child height)` in the carrier's frame each frame: the child
  sits astride the neck with its hands on the carrier's head, swaying and looking about, and
  the carrier's hands come up to hold its shins over whatever the legs do (walking, wading).
  To get it up there, fire `lift_child` on the carrier and `lifted_onto_shoulders` on the
  child together, the child standing `CHILD_LIFT_FROM` ahead, and move its root along
  `lift_root(phase, ..)`: the carrier bends, takes it under the arms, swings it up over its
  head and seats it, the hands sliding down to its shins (event `child_up`).
  `set_down_child` with `set_down_from_shoulders` is the same backwards (`set_down_root`,
  event `child_down`). `generated_shots shoulders <rocketbox dir>` is a father lifting his
  son, carrying him across the ford and setting him down on the far bank.
- **Piggyback (`piggyback.rs`, `build/humanoid/piggyback.rs`).** Set `child_on_back` on a
  grown-up and `on_carrier_back` on a child, and put the child's root at
  `back_root(carrier height, child height)` in the carrier's frame each frame: the child
  rides on the back with its arms round the carrier's neck, its head over the right
  shoulder and its legs round the waist, and the carrier leans a little with its hands
  under the child's knees, over whatever the legs do. To get it on, stand the child
  `CLIMB_FROM` behind, fire `stoop_for_rider` on the carrier and `climb_on_back` on the
  child together and move its root along `climb_root(phase, ..)`: the carrier bends its
  knees and reaches back, the child crouches and jumps up, and the carrier stands with it
  (event `on_back`). `let_down_rider` with `slide_off_back` is the same backwards
  (`slide_off_root`, event `off_back`). `generated_shots piggyback <rocketbox dir>` is the
  ford with the mother carrying her daughter across on her back too (`PIGGYBACK_OFF=1`:
  hand in hand, as before).
- **On the hip (`hip.rs`, `build/humanoid/hip.rs`).** Set `child_on_hip` on a grown-up and
  `on_carrier_hip` on a small child, and put the child's root at `hip_root(carrier height,
  child height)` in the carrier's frame each frame, turned `HIP_FACING` (facing in): it sits
  on the carrier's left hip, one leg round the front and one round the back, its right arm
  round the carrier's neck and its head turned out to look ahead; the carrier's left arm
  comes round under it while the rest of the body walks or wades and the right arm swings.
  To pick it up, stand it `PICK_UP_FROM` by the carrier's left facing in, fire
  `pick_up_child` on the carrier and `picked_up_onto_hip` on the child together and move its
  root along `pick_up_root(phase, ..)`: the carrier squats and turns to it, takes it under
  the arms, lifts it in close onto the hip and brings the left arm round (event
  `child_on_hip`). `put_down_child` with `put_down_from_hip` is the same backwards
  (`off_hip_root`, event `child_off_hip`). `generated_shots hip <rocketbox dir>` is the ford
  with the mother carrying a smaller daughter (1 m) across on her hip (`HIP_OFF=1`: hand in
  hand, as before).
- **Swinging a child round (`build/humanoid/swing.rs`).** Raise `swinging_child` on a
  grown-up and `swung` on a child, ease `swing_speed` (0..1) up on both and back down, turn
  the grown-up on the spot to its left at `swing_rate(speed)` and put the child's root at
  `swung_root(..)` in its frame, turned `SWUNG_FACING` to face it: hands in hands, the
  grown-up steps round leaning back with its arms out; the child skips round on its feet,
  and as the spin quickens it is lifted off them and flies out, its legs trailing and
  kicking. `generated_shots swing` is a green where a father and a mother swing their
  children round (`SWING_OFF=1`: the children carried round standing, as before).
- **A seesaw (`build/humanoid/seesaw.rs`).** The game makes the seesaw to
  `SEESAW_PIVOT_HEIGHT`, `SEESAW_HALF` and `SEESAW_SEAT` (for children about `SEESAW_CHILD`
  tall) and tilts its plank by `seesaw_tilt(t)` from when the children got on. Set
  `on_seesaw` to 1 on the child at end A and 2 on the one at end B in the same frame, roots
  on the ground under their seats (`seesaw_root`) facing the pivot: each sits astride
  holding the handle, its feet come down at the bottom as it squats and pushes off, and it
  rides up with its legs dangling. 0 gets them off. `generated_shots seesaw` is the green
  with two children on a seesaw in front (`SEESAW_OFF=1`: standing by it, as before).
- **At the water's edge (`stream.rs`, `build/humanoid/stream.rs`).** Raise `kneel_water`
  with the body standing at a stream or a pond, facing it, and it goes down on the right
  knee and then the left (`kneel_down`), kneels up with the hands on the thighs
  (`at_water`), and gets up off the left foot when it drops (`kneel_up`); the knees come
  down a little behind the spot, the water `WATER_AT` ahead and a hand's depth below.
  While down, `drink_from_hands` leans over, scoops with both hands cupped together, lifts
  them and drinks with the head bowed into them, and `splash_face` throws two scoops up into
  the face and draws both hands down it (events `scoop` and `splash`, for ripples and
  drops). `generated_shots stream <rocketbox dir>` is three at a stream of a noon.
- **Sitting round a fire (`camp.rs`, `build/humanoid/camp.rs`).** Raise `sit_ground` and the
  body sits down on the spot (`sit_to_ground`: crouch, a hand back to the ground, down) and
  sits on in `on_ground`, posed by `ground_pose` (0 cross-legged, 1 knees up with the arms
  round them, 2 leant back on the hands, eased in `ground_posing`); drop it and they get up
  (`stand_from_ground`). While sitting, fire `poke_fire` (the stick taken from by the right
  hip, `STICK_TAKEN_AT`..`STICK_LAID_AT`, drawn in the hand while `stick_in_hand` is 1) or
  `warm_hands_seated`; `FIRE_AT` is where the fire is in the sitter's frame. `generated_shots
  camp <rocketbox dir>` is a camp at dusk (`CAMP_OFF` leaves everyone standing, `CAMP_ONLY`,
  `CAMP_FILM`).
- **Begging and blessing, sitting (`build/humanoid/camp.rs`).** Sitting in `on_ground`, fire
  `beg_seated` (both hands cupped palm up at `ALMS_AT`, toward someone standing ahead and to
  the right, the head raised to them and bobbing twice, 3.2 s) or `bless_seated` (the right
  hand over the heart and a bow of the head, 2.4 s). They key the trunk, arms and head only,
  like the camp clips. `generated_shots alms <rocketbox dir>` is a beggar by a church door: a
  woman drops a coin in his hands and is blessed, a man shakes his head (`ALMS_OFF` leaves
  him sitting still, `ALMS_ONLY`, `ALMS_FILM`).
- **First aid where the body fell (`build/humanoid/first_aid.rs`).** On a body lying in
  `downed_back` (after `collapse_back` or a knockout), fire `leg_bound_downed` or
  `drink_given_downed` on the body with the helper's usual `bind_leg` or `give_drink`, the
  helper at `BINDER_AT_DOWNED` or `WATERER_AT_DOWNED`: the root stays where it fell (no
  slide to `on_stretcher`'s place, `DOWNED_AID_SHIFT` behind), the arms come in from where
  they lay and go back out, and the body lies on in `downed_back`, ready for `downed` 0 and
  `get_up_back`. `generated_shots aid_downed <rocketbox dir>` is a village lane at noon
  (`DOWNED_AID_OFF` slides the body into place and back, `DOWNED_AID_ONLY`,
  `DOWNED_AID_FILM`).
- **At a door (`doors.rs`, `build/humanoid/doors.rs`).** Stand the person square to a shut
  door `DOOR_AHEAD` from its face (× height / 1.8), the hinge on its left (`DOOR_HINGE`),
  and fire `knock_door` (`KNOCK_SECS`: three knocks, a `knock` event at each of `KNOCKS`,
  then a lean in to listen), `unlock_door` (`UNLOCK_SECS`: the key from the belt, pinched
  along the fingers into `KEYHOLE`, turned twice with the forearm, `unlocked` at
  `UNLOCKED_AT`, put away; drawn in the hand from `KEY_TAKEN_AT` to `KEY_STOWED_AT`) or
  `open_door` (`OPEN_DOOR_SECS`: the hand round the latch handle, a lean and a push; the
  game turns its door by `door_swing` of the clip's time, `door_handle` is where the handle
  is at an angle, and the door swings on to `DOOR_OPEN` once let go at `DOOR_LET_GO`).
  `generated_shots doors <rocketbox dir>` is a town street of a morning (`DOORS_OFF` lets
  the door swing open by itself, `DOORS_ONLY`, `DOORS_FILM`).
- **Turning the fallen over, and coming round (`fallen.rs`, `build/humanoid/fallen.rs`).**
  A body on its side (`OUT_COLD_SIDE`, `DEAD_ON_SIDE`, in `ROLL_LIES` order) is rolled onto
  its face: the roller stands at `ROLL_FROM` behind its back, sets `roll_from` and fires
  `roll_over` (`ROLL_OVER_SECS`): down on one knee, hands on the top shoulder and hip, a
  shove (`rolled` at `ROLLED_AT`), and up. With it the game fires `rolled_over` on the body
  and turns its root `ROLLED_TURN` and moves it `ROLLED_MOVE` in the same frame; it ends in
  `ROLLED_TO` (face down, ready for `grabbed_to_drag` or a lift; a body `dead_face_down` now
  lifts like one out cold on its face). `come_to_sitting` on one out cold on its side or face
  (`SIT_UP_FROM`; set `slumped` 1 and move the root `SIT_UP_MOVE`) pushes up (from the face:
  onto hands and knees, back on the heels, down onto the hip), sits, holds its head and
  settles `slumped_sitting`, so `help_up` follows on. `generated_shots fallen <rocketbox
  dir>` is a farmyard after a scuffle (`FALLEN_OFF`, `FALLEN_ONLY`, `FALLEN_FILM`).
- **Second looks and backing off (`wary.rs`, `build/humanoid/wary.rs`).** `double_take`
  (`DOUBLE_TAKE_SECS`, over the body; face the thing first): a glance off to the left that
  drifts on, the head snapping back (`snapped` at `SNAPPED_AT`), a half step in on the right
  foot to peer with the chin out, and back to where the feet began. `placate` (0..1, eased
  into `placating` over whatever the legs do): both hands up and open before the chest,
  palms out, patting the air; walk the root backward (up to `BACK_AWAY_SPEED`) to back away,
  or stand to talk someone down (giving up is still `surrender`, or the cutpurse's
  `hands_up`). `menace` (eased into `menacing`) is the other side of it: leant in, the knife
  held out low ahead (draw it with `dagger_drawn`), the left hand out to fend. `generated_shots
  wary <rocketbox dir>` is a village lane: a guard and a man with a knife, a stallholder and
  a shouting customer (`WARY_OFF`, `WARY_ONLY`, `WARY_FILM`).
- **Traps and tinkering (`traps.rs`, `build/humanoid/traps.rs`).** `set_device`
  (`SET_DEVICE_SECS`): a stride in, down on the left knee, the trap carried by its jaws and laid
  `DEVICE_AHEAD` ahead (`device_down`), the springs pressed flat twice (`device_armed`), and back
  up. `take_device`: the same in reverse, the jaws taken up (`device_taken`) and put away at the
  hip (`device_stowed`). `wind_decoy`: the clockwork walker set on its wheels (`decoy_down`),
  steadied by the left palm while the right turns its key four times (`wind_turn`), let go
  (`decoy_let_go`). The trap and the walker are drawn between the fists while carried. The
  game's `caught_leg` param eases a looping layer: the left foot held at `CAUGHT_FOOT`, hauling
  at the thigh, prying at the jaws; `wrench` is one heave against it (`wrench`), `wrench_free`
  the one that tears loose (`wrenched_free`), the knee snatched up and a step home. `caged`
  sits the body on its heels under a `CAGE_ROOF` roof, fists on the door's bars
  `CAGE_BARS_AHEAD` ahead, shaking them. `generated_shots traps <rocketbox dir>` is a pine wood
  of an afternoon (`TRAPS_OFF`, `TRAPS_ONLY`, `TRAPS_FILM`).
- **Carrying a body (`carry.rs`, `build/humanoid/carry.rs`).** Paired clips made on one
  clock, the carrier's fists solved onto the body's posed belt and thighs. The carrier stands
  at `lift_from(i)` of a body lying in `LIES[i]` (out cold on its side, out cold face down,
  dead on its side), turned `lift_turn(i)`, sets its `lift_from` param to `i` and fires
  `lift_body` (`LIFT_BODY_SECS`) while the body gets `lifted`: down into a squat, both fists
  in the belt, hauled up and over the right shoulder (`body_up`). From then the body's root is
  the carrier's (`CARRIED_AT`) and it hangs `carried`, swaying; the game's `carrying_body`
  param eases a layer from the spine up (the right arm round the thighs) while the legs walk.
  `put_down_body` with `put_down` lays it on its side, or with the body's `dead` param on its
  other side (`body_down`), its root then at `put_down_root(dead)`; `dump_body` with `dumped`
  heaves it up over the shoulder onto its back `DUMP_AHEAD` ahead (`body_dumped`).
  `generated_shots carry <rocketbox dir>` is a guardhouse yard by night (`CARRY_OFF`,
  `CARRY_ONLY`, `CARRY_FILM`).
- **Pike poles (`pike.rs`, `build/humanoid/pike.rs`).** The game's `pike_push` param holds a
  `PIKE_LENGTH` pole in both hands, its butt low behind the right hip and its spike up ahead:
  from the spine up while walking in, the whole body's staggered stance while standing.
  `pike_angle` (degrees above level, `PIKE_ANGLE_RANGE`) tilts it across clips made at four
  angles; `pike_tip(angle, thrust)` says where the spike is and `pike_angle_to(height)` the
  angle that puts it at a height, so the game stands the pusher where the tip meets the
  timber. `heave` is one shove (`HEAVE_SECS`): a gather, then the hands drive up the pole's
  own line, the spike `HEAVE_REACH` on at `HEAVE_AT`. `generated_shots pikes <rocketbox
  dir>` is a house raising (`PIKES_OFF`, `PIKES_ONLY`, `PIKES_FILM`).
- **Searching after a noise (`search.rs`, `build/humanoid/search.rs`).** The game's `search`
  param eases a wary layer on the trunk's and head's own bones (hunched a little, the head
  low and sweeping), so the arms keep a torch or a weapon. Triggers play over the body:
  `listen` (stock still, the head cocked, the left hand cupped behind the ear, `listened`),
  `look_round` (the feet planted, the trunk wound far left and far right, `looked_left`,
  `looked_right`; the arms stay the graph's), `peek_left` / `peek_right` (a wall's end at the
  shoulder, `PEEK_CORNER`: the near hand on the wall, a step and a lean round it, `peeked`),
  `check_under` (down on the knees before a cot `UNDER_AHEAD` ahead, the head low to the
  floor, `looked_under`), `prod` (a step in and two thrusts of the right fist at `PROD_AT`,
  `prod`) and `give_up_search` (a shrug, palms up, a shake of the head). With a torch carried
  the clips that use the left hand play `_torch` versions that leave it alone. The game's
  `dagger_drawn` shows the dagger in the right fist outside a takedown.
  `generated_shots search <rocketbox dir>` is a stable yard by night (`SEARCH_OFF`,
  `SEARCH_ONLY`, `SEARCH_FILM`).
- **Raising the alarm (`alarm.rs`, `build/humanoid/alarm.rs`).** Triggers on a guard play over
  the body: `spot` (a start back, `spotted`, then the right arm flung out pointing and the left
  hand cupped at the mouth, `shout`; a `_torch` version while a torch is carried),
  `blow_horn` (the horn from the belt to the lips, the head back, `horn` to `horn_end`; the
  horn drawn in the right fist, a torch kept in the left) and `ring_alarm` (both hands up the
  bell's rope at `BELL_ROPE_AT`, three hauls from the knees, `bell` at each; the rope drawn
  from `BELL_ROPE_TOP` through the fists, the game hides its own). Sleepers: `wake_sleeper` on
  one standing at `SLEEPER_FROM` with `roused` on the sleeper (both hands rocking the near
  shoulder, `shook`; the sleeper jolts onto its elbows, `woke`, stares round, swings its legs
  out over its left side and stands; the waker waves it on, shouting), and `rouse` alone (the
  same jolt, a look round, out of bed). Both end standing `ROUSED_TO` from the bed turned
  `ROUSED_TURN` (the game moves the root and sets `sleep` 0 with the trigger; the trigger
  wins over `sleep`'s own get-up). The game's `lantern` eases a right arm carrying a
  horn-paned lantern by its bail. `generated_shots alarm <rocketbox dir>` is a barracks yard
  by night (`ALARM_OFF`, `ALARM_ONLY`, `ALARM_FILM`).
- **A bucket chain (`brigade.rs`, `build/humanoid/brigade.rs`).** `carry` now draws the
  bucket itself (hung plumb from the fist; `hide_props` hides it). A pass is two triggers on
  the same frame, `hand_on_bucket` on the giver and `take_bucket` on the taker, standing
  `PASS_GAP` apart (scaled by height) and facing: both step in, both right fists meet on the
  bail `BAIL_AT` ahead, the bucket changes hands at `BUCKET_HANDED_AT` of `PASS_SECS` (the
  `handed` event) and they straighten up. The taker keeps facing the giver until the pass
  ends. `beat_flames` (a parameter) beats grass fire with a green bough held two-handed:
  raised over the right shoulder and brought down `BOUGH_AHEAD` in front from braced knees,
  `beat` at `BOUGH_BEAT_AT` of each `BOUGH_SECS` swing. `generated_shots brigade <rocketbox
  dir>` is a village yard: a five-strong chain from the well to a burning shed, the last one
  throwing, a beater in the grass fire (`BRIGADE_OFF`, `BRIGADE_ONLY`, `BRIGADE_FILM`).
- **First person with a body.** `first_person::FirstPersonView` on the game camera puts it
  at the body's eyes after the game has turned it (the rotation stays the input's), settles
  the head's walking bob, brings the near plane in to 5 cm, hides the head, spreads the look
  down the spine so the arms follow it, and while it aims a bow, holds up a gun or casts,
  levels the upper body over the walking hips and steadies the hands in the view. The mover
  turns the body to the view's yaw.
- **Casting.** The magic module's triggers play here: `cast_one_hand` throws the right hand
  open at the target, `cast_two_hand` gathers both low and heaves them up and out, `channel`
  raises both open hands and holds them (on while `channeling` is up); the legs walk on under
  them.
- **The badly hurt.** `slumped` sits a person down against something 0.36 m behind, a hand
  pressed under the ribs, the head hanging, breathing hard; `sling_l` / `sling_r` carry
  that forearm across the belly in any state; `lame_l` / `lame_r` limp on that leg with a
  stiff knee, no wound needed. The `bandage` trigger binds a bite on the left forearm: the
  arm up across the front, the head bowed over it, the right hand winding round it four
  times with its palm on the bandage, two pulls on the knot (the `bandage_tied` event, where
  the game puts on `props::spawn_bandage`), the hand tried as the arm comes down
  (`talk_shots bandage`).
- **NPC acts** (`build/humanoid/acts.rs`). `surrender` up lays the weapon down (the
  `weapon_drop` event) and kneels with the hands up beside the head, afraid, getting up when
  it drops; the `surrender` trigger throws the hands up standing. `carry` holds the right arm
  straight down for a bucket (drawn by `tools.rs`; `props::spawn_bucket` hangs one by
  hand), `throw` heaves its water two-handed, the mouth at the fire at `water_release`; `shout` is a war cry (the
  face's `shout` curve opens the mouth wide), `spring` a leap from hiding into a fighting
  crouch.
- **Dying of a wound** (`build/humanoid/wounded.rs`): `clutch` walks hunched with the right
  hand pressed to the left side (`props::spawn_bolt` puts a crossbow bolt there); `dying` sits
  the person down slumped, the breaths slow to one last deep one (the `last_breath` event), the
  head drops, the hand falls from the wound and the eyes half close (the face's `slack` curve),
  and they stay dead (`dead_slumped`); dropped before the last breath, they live on slumped.
- **The wolf's fight**: `crouch` (or a crouching `MoveIntent`) holds a wolf low, its head level
  and reaching (the lunge's tell, and stalking on the move); `bite` or `attack_light` lunges
  with the forepaws off the ground, the jaws wide and shut on the `bite` event, and a shake.
- **Villagers at work** (`build/humanoid/trades.rs`), each while its parameter is up, with
  its tool from `tools.rs`: `cook` stirs a pot at `POT` with a ladle and tastes, `chop`
  chops on a bench `BENCH_HEIGHT` high and `BENCH_AHEAD` ahead (a `chop` event each cut),
  `serve` polishes a tankard over a counter `COUNTER_HEIGHT` high and holds it to the light,
  `sell` leans on a stall's front edge (`STALL_EDGE`), offers, calls and beckons, `pray`
  kneels with the hands together and the head bowed and gets up when it drops, `mourn` goes
  down on the right knee by a body lying ahead, leans over it with the right hand laid on it
  at `MOURN_HAND` (stroking it now and then), the left forearm on the left knee and the head
  bowed low, and gets up when it drops, `watch` stands
  with a staff, the weight shifting, looking about.
- **A house on fire** (`build/humanoid/fire.rs`): `smoke` holds the left forearm across the
  mouth and nose and bows the head over walking and running; `cough` bends the person over a
  fist at the mouth for three coughs (a `cough` event each, the legs walking on under it);
  `aghast` watches it burn, the hands to the head, then one over the mouth and the other arm
  across the belly, then the hands clasped, the head shaking, the eyes wide; `draw_water`
  hauls a well rope hand over hand (before `carry` and `throw`). A planted hand's elbow can
  point where the pose needs it (`Key::elbow`): down under a hand at the mouth, out to the
  sides with the hands on the head. `talk_shots fire` draws them at night by a burning house.
- **Fright and the watch** (`build/humanoid/fright.rs`): `afraid` hunches a person over their
  walk or run and turns them to glance back over one shoulder and then the other, the eyes
  wide (a gang breaking, an archer put to flight, villagers running from a raid); `cower`
  drops them onto their heels with the hands on the back of the head and the elbows round the
  face, trembling, peeking out now and then; `lookout` shades the eyes and scans the view,
  then stands hands on hips shifting from foot to foot. `talk_shots mill` draws the Burnt
  Mill's yard as the gang breaks.

## Using it

`AnimationPlugin` registers everything. The quickest way to see it is the paddock:

```rust,ignore
engine_anim::demo::spawn_demo(&mut commands, zone_center);
```

or spawn single characters with `demo::spawn_humanoid`, `spawn_horse`, `spawn_dog`, `spawn_spider`,
`spawn_car`, or from an AI agent with `anim.spawn {"kind": "horse", "at": [0, 0, 0]}`.
To animate your own character, register a `Skeleton`, clips and an `AnimGraph` in the
`AnimationLibrary`, then spawn an entity with `AnimatorSettings`, `AnimationParams` and a
`SkinnedMeshRenderer`; set parameters (`speed`, `turn`, ...) and send `AnimationTrigger`s.
`build::sdf::Body` turns smooth-blended capsules, ellipsoids and boxes into a skinned mesh
with automatic weights and muscle morph targets.

People's `SkeletonPose` uses the humanoid skeleton (`build::humanoid::skeleton()`), whether
they wear a generated body or a fetched model (fitted with `fit_skeleton`, which keeps these
names and parents). Model space, meters, facing −Z, +X to the person's right; `_l` / `_r` are
the person's own left and right. Each bone below is followed by its parent:

| Bone | Parent | | Bone | Parent |
|---|---|---|---|---|
| `root` | — | | `clavicle_l`, `clavicle_r` | `chest` |
| `hips` | `root` | | `upper_arm_l`, `upper_arm_r` | `clavicle_l`, `clavicle_r` |
| `spine` | `hips` | | `lower_arm_l`, `lower_arm_r` | `upper_arm_l`, `upper_arm_r` |
| `chest` | `spine` | | `hand_l`, `hand_r` | `lower_arm_l`, `lower_arm_r` |
| `neck` | `chest` | | `upper_leg_l`, `upper_leg_r` | `hips` |
| `head` | `neck` | | `lower_leg_l`, `lower_leg_r` | `upper_leg_l`, `upper_leg_r` |
| `ponytail_1` | `head` | | `foot_l`, `foot_r` | `lower_leg_l`, `lower_leg_r` |
| `ponytail_2` | `ponytail_1` | | `toe_l`, `toe_r` | `foot_l`, `foot_r` |
| `ponytail_3` | `ponytail_2` | | | |

There are no finger bones yet (hands pose as a whole); the ponytail bones swing on spring
chains. The order in `SkeletonPose::names` is the one to index by; don't assume the order
of this table.

Tunable at runtime (JSON, console, scripts, AI agents): `AnimatorSettings`, `FootIk`,
`LookAt`, `ReachIk`, `IkSurface`, `SpringChains`, `LeggedGait`, `VehicleRig`, `MuscleRig`,
`SkinnedMeshRenderer` (with its `SkinMaterial`), `BoneAttachment`, `DemoPath`, `DemoScript`,
`Stunt`.

API: `anim.list`, `anim.state` (graph state, curves, events, muscles, gait), `anim.clips`,
`anim.set_param`, `anim.trigger`, `anim.add_graph`, `anim.set_graph`, `anim.spawn`,
`anim.demo`, `anim.demo_restart` (start the paddock's test cases over), `anim.pose` (a
scene's `<<pose "Kit Fenn" slumped>>`: `{"who": name or id, "pose": ..., "now": bool}` with the
poses in `build::humanoid::POSES`, slumped, dying, kneel, pray, mourn, surrender, sit, sleep, lean,
cower, lookout, aghast, watch, or `stand`; one at a time; `now` settles straight into it).

## The paddock (showcase test cases)

The four people wear Microsoft Rocketbox characters (MIT licence, © Microsoft) with
Rocketbox motion-capture idle, walk and run. The horse is the CC0 "Rigged Horse" (model and
textures by Lyndon Daniels, rig by ChadM, glTF export from OloEngine), fitted with the horse
rig by [`horse_model`](src/horse_model.rs): the procedural horse's skeleton is placed on the
model's joints (adding the point of shoulder, stifle, fetlocks and two neck vertebrae the file
lacks), its skin weights are handed over, the mesh is smoothed with PN-triangle subdivision,
and it grows a mane, forelock and tail of alpha-cut hair cards. The car is
[Car Concept](https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/CarConcept)
by Eric Chadwick and Darmstadt Graphics Group GmbH (CC BY 4.0; the Khronos logos are not
shown), its body, wheels, calipers and doors driven by the vehicle rig through a
[`RigModel`](src/model.rs). All are listed in `assets/manifests/animation.toml` and are not in
git; fetch them with `cargo run -p fetch-assets -- animation`. Without them the paddock keeps
its generated people, horse and car, and every test still runs. The dog is generated from
code ([`build::dog`](src/build/dog.rs)) at any size: a Labrador's deep chest and tucked
belly, drop ears and an otter tail on springs, a furred golden coat, and a rotary gallop
whose speeds and stride rate scale with its size. The spider is a giant red-knee tarantula
from code ([`build::spider`](src/build/spider.rs)): a tan-rimmed carapace with fovea and
grooves, eight eyes, furred chelicerae over folded fangs, tapping pedipalps, a long-haired
abdomen on a spring, and stout hairy legs with orange knees; the `threat` parameter rears
it up with its front legs raised and fangs out. A `DemoPath` can stop at waypoints
(`DemoPause`), easing a parameter up while it waits. The paddock's props wear the
renderer's generated materials (planks, concrete, sand, rock), and the spider climbs
[`build::rock`](src/build/rock.rs) boulders whose flat tops are its walkable boxes.

| Test case | What to look for |
|---|---|
| Hammer athlete | Two-handed sledgehammer strike onto a tractor tire: arms, shoulders and back tense on the strike and relax after; veins on the forearms; the ponytail whips; then a braced guard (`hammer_block`, held while `hammer_guard` is on): left foot forward, knees bent, the handle across the face with the left hand on it by `ReachIk` |
| Lifter | Front double-biceps: a breath in, the fists curl up and the elbows swing out to shoulder height, a hit that overshoots and settles, two squeezes (fists curl, shoulders lift, chest up, face strained), then the elbows drop and the arms shake loose; biceps, shoulders and chest bulge |
| Shirt reach | Up on tiptoe to a hanging lantern: a glance up and a dip, the elbow leads the arm up, `ReachIk` puts the hand on the glass while `grip` closes it, then down onto the heels with a give in the knees; the sleeve bunches at the elbow and rides up the raised arm |
| Step course | A walker leans into a ramp, crosses a deck, walks down stairs watching the steps with feet planted by IK and arms a little out, then runs back leaning into the turns (`paddock_stairs`) |
| Footwork drill | An athlete walks a square facing one way: ahead, sidestepping left, backpedalling, sidestepping right, blending through the corners, every planted foot still on the sand (`paddock_footwork`) |
| Shuttle lane | An athlete sprints the lane flat out from a standing start (leaning into it, then at 7 m/s with the trunk forward, knees driven high, heels kicked up and arms pumping from hip to chin), digs in to stop, runs back backwards, turns on the spot and runs sideways to the start; a coach beside the lane, arms folded, turns where they stand to keep watching, the head first and the feet stepping round once the runner is well off to one side (`paddock_sprint_start`, `paddock_sprint_stop`) |
| Sparring partner | A lifter in a boxer's guard (lead foot and fist forward, elbows tucked, bouncing lightly) blocks the boxer's jab, but a hook to the body gets under the guard to the liver and half a second later he folds onto his right knee, clutching his side, and gets up (`paddock_body_shot`); then he blocks the jab and cross on the gloves, takes the hook and uppercut to the face (the head snaps back and the feet step back to catch the body), a blow to the stomach (folds over it) and a shove on the back of a shoulder, flinching away from each and stepping back to the mark (`paddock_flinch`); in the last combo the guard drops early, the head shots leave his legs wobbling and a heavy uppercut knocks him down onto his back, braced (chin tucked, arms back), he lies a beat, gets up and comes back to the mark (`paddock_knockdown`) |
| Boxer | An athlete squares up to the sparring partner and throws jab, cross, hook and uppercut, each press buffered until the last punch's cancel window opens; she steps in to range on the jab and closer for the hook and uppercut, each fist reaching the face, and both freeze for a beat as each lands (`paddock_combo`) |
| Freeflow ring | An athlete tapping the light attack drops three dummies one after another with a jab, cross and hook each: the stick swings to the next as one goes down and she goes straight at it, a lunge to the one on the left, a leap to the one on the right, facing it before she lands and punching on touch-down; the dummies get up and walk back (`paddock_freeflow`) |
| Weapons yard | A swordsman cuts a slash, a rising backhand and a thrust into his partner; his overhead bounces off the partner's raised shield and the partner cuts back while he recovers; then a slash, his own shield rammed in and a thrust land; his shield comes up just as the partner's cut lands, swats it aside and he runs the partner through while it staggers open (a riposte: the two lined up, the partner sags on the blade, drops to a knee, falls on its back and gets up). Each struck body shakes through the hitstop. Between blows the two step back to measure and circle each other in guard. A great sword's sweep bounces off a dummy's raised shield, its overhead from high guard flings the shield open and a riposte runs the dummy through; it falls and gets up. An archer draws to the jaw and looses three arrows into a butt 12 m off, one held at full draw (`paddock_sword`, `paddock_shield`, `paddock_bash`, `paddock_circle`, `paddock_deflect`, `paddock_riposte`, `paddock_greatsword`, `paddock_greatsword_riposte`, `paddock_bow`, `paddock_butt`) |
| Horse oval | A textured horse walks, trots, canters and gallops by speed; in the swing the knees fold, the hocks bend and the hooves curl back behind the fetlocks; haunches and shoulders flex with each stride; the mane rides the neck and the tail streams. At the end of the lap it stops by a water trough and drinks, its neck reaching for the water, then grazes beside it (`paddock_gallop`, `paddock_horse_drink`, `paddock_horse_graze`) |
| Dog run | A furred Labrador walks off, trots, canters out of a turn and gallops down the far straight, the spine flexing with each stride, ears and tail swinging; it pants as it goes. Then it stops to shake off, casts about with its nose down, sits, lies down from the sit and gets up into a play bow (`paddock_dog_trot`, `paddock_dog`, `paddock_dog_shake`, `paddock_dog_sniff`, `paddock_dog_sit`, `paddock_dog_lie`, `paddock_dog_bow`) |
| Wall-run course | An athlete sprints down a lane between two staggered walls, jumps onto the left one and runs along it (feet on the wall, body tilted off it, inside arm out toward it), kicks across onto the right one, runs that, drops off and lands, then jogs back (`paddock_wallrun`, `paddock_wallkick`, `paddock_wallrun_right`, `paddock_wall_land`) |
| Spider garden | A furred red-knee tarantula climbs over boulders in alternating sets of legs, a wave running from the back legs forward; its palps tap, its jaws work and its abdomen sways (`paddock_spider`). On the far side it slows to a stop and rears up in threat: the front of the body tips up on the planted back legs, the first pair of legs rises high and the second reaches out level, the palps lift and the fangs unfold, then it settles back onto its footholds and walks on (`paddock_spider_threat`) |
| Car loop | A concept car: suspension over speed bumps, roll in corners, steering and spinning wheels with the brake calipers held still |
| Parked car | A second concept car inside the loop swings its doors open on their front hinges, holds, and shuts them with a bounce on the latch |
| Stunt yard | A stuntman climbs the stairs to a deck, sprints across and goes off the edge braced, arms out and knees bent; he goes limp on the crash mat with the run's momentum, lies still with a slack face, gets up off his back or front with a hand and a knee planted, and walks back round (`paddock_stunt`, `paddock_stunt_down`, `paddock_stunt_up`; needs the physics module) |
| Faces | The imported people blink at their own times and glance about; under effort (the lifter's flex, the hammer strike, the block) the eyes narrow, the brows knit and the teeth grit (`paddock_face`; needs the fetched characters) |
| Spectators | Three people in front of the stage who ask a character module for their look (`AppearanceRequest`): two follow the hammer down to the tire, one glances about with his arms folded, all blink and wince at each strike (the `wince` clip: shoulders up, arms drawn in and the hands up in front of the body; its `effort` squeezes the eyes and knits the brows through `FaceControls`). Each starts the graph at a different point (`AnimatorSettings::start_secs`), so they don't move in step; the generated bodies' standing idle settles the weight on one leg and then the other, arms hanging close at the sides. Without a character module they keep anim's bodies (`paddock_crowd`, `paddock_crowd_wince`, `paddock_crowd_glance`) |

`cargo run -p engine_anim --example anim_gallery --release -- out_dir` renders close-ups of
each test case (`GALLERY_SEQUENCE=horse:11:12:0.05` renders a strip of one subject;
`GALLERY_TRIGGER=get_up_back:1.0` with subject `stuntman` plays a graph state on him).
In the showcase valley the paddock is the `paddock` zone; `demo::VIEWS` are its close-up
tour stops, each restarting the paddock and waiting for its moment
(`cargo run -p showcase --release -- --headless --tour paddock_hammer,paddock_gallop`).

## Tests

Unit tests cover clips, graphs, IK, gaits, muscles, skinning and the shaders (WGSL validated,
GPU struct layouts checked). `tests/demo_scene.rs` runs the paddock and checks each test case
does what it shows (the hammer lands on the tire with both hands on the handle, muscles tense
and relax, the walker climbs and runs, the horse gallops with working haunches, the dog's
planted paws stay on the ground at a walk and trot); with the
character files fetched it runs the same checks on the imported people. `tests/render.rs`
renders a skinned character on the GPU and checks the pixels follow the pose, and that
textured submeshes each draw with their own surface, and that fur shells grow strands over a
furred skin. `tests/world_shift.rs` runs two
paddocks, shifts one halfway, and checks every pose and place still matches.
`tests/feet.rs` walks, runs, turns, sidesteps, backpedals and runs sideways and backwards
a person and measures how far each planted foot slides (under 1 cm per step), that one
turned on the spot steps round, and that a sprint start and a hard stop lean it forward and
back.
`tests/motion_matching.rs` builds a database from the humanoid's clips given root motion
and checks paces and turns, that standing, walking, running and turning each play their
move with every jump blended (no bone turns over 0.3 rad in a frame), that motion-matched
walking fires footsteps, and that strafing hands over to the fallback and back; a 45°
diagonal hands over too unless `warp_max` is set, and then plays the forward walk.
`tests/warp.rs` turns the humanoid's walk toward a 45° diagonal (hips 45°, head within 1°,
the ankles' line swung with the hips), stretches a stride by 1.3 (each ankle reaches 30%
farther, keeps its height and stays within reach, the hips drop under 8 cm), and changes
nothing when standing or while the fallback shows. A unit test in `graph.rs` checks that an
inertialized transition carries on the old motion's velocity and settles without overshoot.
`tests/combat.rs` puts a boxer in front of a partner and checks that four presses link into
jab, cross, hook and uppercut that step in and all land with a few frames of hitstop, that
an early press waits in the buffer and a stale one is dropped, that mashing plays one move
at a time, that blows out of reach miss (with the warp it would have taken published), and
that a raised guard blocks all four on the gloves and pushes the boxer back.
`tests/sparring.rs` checks the paddock partner's guard blocks the boxer's jab and cross,
the hook and uppercut land once it drops, and the head snaps back from the first one.
`tests/hits.rs` punches a person and checks the head snaps back and recovers.
`tests/body_request.rs` asks for a hiker, a horse, a 40 cm dog and an unknown kind on
entities the test moves itself: the bodies walk, run and gallop from that motion, step on the ground, keep the
requester's own parameters, rebuild on a changed request and go with a removed one.
`tests/hit_physics.rs` punches a person on a stand-in backend that integrates forces: a
hard blow spawns bodies with kinematic legs, pushes the neck, moves the head beyond the
flinch while the feet stay within 5 mm, and the bodies are gone and the pose is the
animation's again a second later, and the neck and back bend less than 30° and 20° past
the flinch; a light blow only flinches.
`tests/knockdown.rs` (stand-in backend) knocks a person down with a 95 N·s blow: limp and
toned, braced to fall back, the parts pushed by about the blow; laid on its back, it waits a
second still, gets up where it lies and the knockdown is over. Without a backend the same
blow only staggers, and two 55 N·s blows close together knock down where one does not.
`tests/combat.rs` also checks a heavy press after the hook throws `uppercut_heavy` and that
presses at a downed target are dropped, and that a body hook lands under a raised guard
(the jab before it blocked) and presses wait while the target kneels, and at 8 frames a
second the body hook still lands.
`tests/freeflow.rs` rings a fighter with four dummies at 1.1, 3, 5 and 2 m (ahead, left,
right, behind), taps the light attack every 0.22 s with the stick on the next dummy still up,
and three blows put one down: all four go down in order, the left and behind ones after a
lunge and the right one after a leap, the next move starts within 0.3 s of each kill, no
blow whiffs, the warp never passes 18 m/s and the combo reaches 12. Unit tests in
`freeflow.rs` check the stick picks the foe it points at over a nearer one, the current
target is kept unless the stick points clearly elsewhere, no stick stays on it or takes the
nearest in front, and reach grows with the combo up to its limit.
Against a skilled `Evader` the jab, cross and hook all miss (`missed` 3, no hits or
blocks), slipped right, slipped left and rolled under, and the counter cross lands on the
attacker; with "evasive" off the combo lands.
`tests/hurt.rs` lands three quick blows on the chin: rocked, the hips sway more than 5 cm
from side to side and dip, the body lurches, and it wears off; a blow to the stomach folds
the chest forward with both hands within 20 cm of the stomach, and the wind comes back; a
liver blow takes the body down on a knee (hips under 0.72 of their height) only after the
delay, and it stands again.
`tests/stagger.rs` shoves a person in the chest: 40 N·s knocks them 0.1 to 0.5 m back, both
feet lift and end in their places in the stance, 10 N·s moves nothing, and with
`stagger_move` off only `stagger_velocity` says where to go.
`tests/ragdoll.rs` turns a walking person limp on a stand-in physics backend: fourteen
jointed parts that start together, keep the walk's momentum and ignore each other and the
owner's controller; the pose follows them, footsteps stop, half-limp parts are pulled
toward the animation and held up, hard hits sound like a body falling, and the pose blends
back to standing. A body laid face down gets up off its front with `getting_up` and
`got_up` events and stands on its entity; one moved far away blends straight up; muscle
tone turns joints without pulling or holding the body up, and relaxes on landing. A dog
and a horse go limp at their weight and get up again too. `face.rs` tests blinks, gaze
within the sockets, the effort and limp expressions, and that a skeleton without face
joints is left alone.
`tests/chores.rs` sits a person on the seat (hips over it, feet on the floor in front) and
stands them up, lays them in bed on their back and gets them out, has a smith strike the
anvil face from over the shoulder with the hammer in hand and the tongs at the anvil, hoes
out in front, leans back against the wall and climbs with hands over the head and feet on
the next rung; it holds with and without the fetched motion capture.
`tests/talk.rs` checks the jaw opens on vowels and the lips close on m, b and p, the head
turns to the listener and the hands rise through a long line and fall after it, and the
conversation camera's cut between speakers on one side of the line. `tests/first_person.rs`
puts the camera at the eyes with the game's rotation, the head hidden and the chest bowing
with the look; walking, the view bobs less than half as much as the head and the hands of a
held channel move under 2 cm in it; and the cast triggers throw and heave the hands.
`tests/wounded.rs` slumps a person against what is behind with a hand on the wound and
stands them up again, makes bodies already slumped or asleep start there, holds a sling
across the belly standing and slumped, and limps a lame leg with no wound. `tests/acts.rs`
takes a bandit with his sword up down to kneel with his hands up and back up, throws hands
up on the trigger, carries a bucket on a straight arm and heaves it with both hands, and
plays a war cry into a spring that leaves the ground. `tests/trades.rs` puts each trade
in its state with its tool and back out, and kneels a priest to pray and stands her up. `tests/dying.rs`
walks Kit in holding his side, sits him down to breathe his last and keeps him dead, or keeps
him alive slumped if `dying` drops in time. `tests/fire.rs` runs a person out through the
smoke with the arm over the face, coughs them three times on the `cough` events and lets them
walk on, has a watcher's hands go up to the head with the eyes wide and a hauler's hands
climb the rope, and lets both go back to standing. `tests/fright.rs` runs a person scared and
checks the head turns back past 50 degrees each way, cowers one low with both hands over the
head and stands them up again, and has a lookout's hand at the brow and then both on the hips.

## Not yet

Ragdolls for spiders; an imported spider (no free realistic one exists, so it is generated
from code).
