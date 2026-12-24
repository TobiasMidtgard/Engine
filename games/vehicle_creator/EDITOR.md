# How the editor works

One rule: the hands stay on the craft. Anything about where a part is happens in the view;
panels hold only what has no place in it.

| File | What it does |
| --- | --- |
| `cam.rs` | The editor's camera: turn, slide, zoom, straight-on views, framing |
| `tools.rs` | Selection, the move, turn and size handles, snapping, G/R/S with typed amounts |
| `hold.rs` | A part in hand: joints it fits, sticking to surfaces, mirror and copies |
| `tailor.rs` | Makes a new part for the place it goes: sizes, turn, copies |
| `mark.rs` | A marking in hand: where it lies on the skin and its grips |
| `keep.rs` | The craft saved by itself, and pieces kept on the shelf |
| `overlay.rs` | Draws handles, joint rings, drag labels and the outline round the selection |
| `dock.rs` | The screens: top bar, shelf, tool bar, staging column, figures, menus |
| `partui.rs` | The selected part's settings and the craft's tree |
| `thumbs.rs`, `icons.rs` | Part pictures rendered from the real meshes; the icon set |
| `panel.rs` | State, keys, and every action by name (`vc.*`) |

Choices worth keeping:

- **A drag is one undo step**, however long it lasts. Escape or right-click puts the part back.
- **Free joints outrank surfaces**, and only joints nothing sits on are offered. A new tank or
  adapter takes the width of what it joins.
- **A new part comes made for its place.** A rocket engine lifts what stands on it, a wing lies
  flat and turns into a tailplane or a fin at the tail, front wheels steer, gear legs come out
  level, a ship's propeller goes under the stern. Only parts off the shelf: a copy keeps its
  sizes. `hold.rs` has tests that build a plane, a boat and an airship from a bare body.
- **A new craft starts as something**, not as an upright tube: a plane gets a body with a
  cabin, a boat a hull. The shelf opens at what comes next and the figures say what is missing.
- **Size handles pull real dimensions** (a tank's length, a wing's span), not a scale, so the
  physics always knows what changed.
- **Markings work like parts**: in hand they show on the skin as they will be painted, on every
  copy. While one is moved it is out of the design and drawn alone (`mark::ghost`), so a
  fuselage is not drawn anew each frame. They stand along the craft's own axes, however the
  view is tilted, and lettering runs up something tall.
- **Nothing is lost**: `designs/auto/last.json` follows every change and opens next time, when
  no `--preset` is given. Kept pieces are `designs/pieces/*.json`.
- **Snapping is relative** to where the part was, so steps stay even; Ctrl turns it round.
- **Nothing of the editor shows in flight.** `panel::sync` hides it while `Flight::active()`,
  and the keys and handles return at once.
- **Colour means something**: green where a part fits, red where it hangs on nothing; a figure
  turns amber to look at and red when it keeps the craft from working.
- **Pictures can work the editor**: `--do "tool:move;tug:y,0,-60"` holds a handle mid-pull,
  `hold:jet;at:0.5,0.5` carries a part and `;drop` puts it down, `space:paint`, `pop:open` and `shelf:tree` open
  screens. `|` separates the lists of successive pictures.
