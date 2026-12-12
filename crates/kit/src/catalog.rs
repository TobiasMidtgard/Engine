//! Every piece of the kit: its key, name, palette group, how it snaps and its own size.

use serde::Serialize;

/// Where a piece snaps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Snap {
    /// The middle of a cell.
    Cell,
    /// The middle of a cell edge, running along it.
    Edge,
    /// A cell corner.
    Corner,
    /// Anywhere on the surface below (furniture, props, towers, rafts, bridges).
    Free,
}

/// A piece of the kit.
#[derive(Debug, Clone, Copy)]
pub struct PieceInfo {
    pub key: &'static str,
    /// The placed entity's name (styled pieces get the style after it: "Wall (stone)").
    pub label: &'static str,
    pub icon: &'static str,
    pub group: &'static str,
    pub snap: Snap,
    /// Built differently in each style.
    pub styled: bool,
    /// Its own size, meters (x, y, z), used where a KitPiece's size is zero.
    pub size: [f32; 3],
    pub tip: &'static str,
}

pub const WALLS: &str = "Walls and floors";
pub const ROOFS: &str = "Roofs";
pub const CASTLE: &str = "Castle";
pub const FURNITURE: &str = "Furniture";
pub const SQUARE: &str = "Square";
pub const YARD: &str = "Yard and fields";
pub const WATER: &str = "Water and bridges";
pub const RAFTS: &str = "Vantress";
pub const LAYERS: &str = "Layers and lines";

/// The palette's groups, in order.
pub const GROUPS: [&str; 9] = [
    WALLS, ROOFS, CASTLE, FURNITURE, SQUARE, YARD, WATER, RAFTS, LAYERS,
];

#[allow(clippy::too_many_arguments)]
const fn p(
    key: &'static str,
    label: &'static str,
    icon: &'static str,
    group: &'static str,
    snap: Snap,
    styled: bool,
    size: [f32; 3],
    tip: &'static str,
) -> PieceInfo {
    PieceInfo {
        key,
        label,
        icon,
        group,
        snap,
        styled,
        size,
        tip,
    }
}

const W: [f32; 3] = [4.0, 3.0, 0.0];

/// Every piece, in palette order.
#[rustfmt::skip]
pub const CATALOG: &[PieceInfo] = &[
    // Walls and floors.
    p("floor", "Floor", "⬛", WALLS, Snap::Cell, true, [4.0, 0.12, 4.0],
        "A 4 m floor. On the ground it stands on a stone footing (on a Vantress raft, on the deck). Floors make the building's room: homes and work places are rooms."),
    p("wall", "Wall", "◼", WALLS, Snap::Edge, true, W,
        "A 4 m wall on a cell edge: timber framing, coursed stone, castle ashlar or Vantress weatherboards. Corner posts come at its ends."),
    p("door", "Door wall", "🚪", WALLS, Snap::Edge, true, W,
        "A wall with a plank door on strap hinges, a step and a lamp: a doorway people walk through (an engine_world Portal)."),
    p("window", "Window wall", "⊞", WALLS, Snap::Edge, true, W,
        "A wall with a leaded window, shutters and a flower box (a Portal letting light in)."),
    p("shop", "Shop front", "🏪", WALLS, Snap::Edge, true, W,
        "A wide opening with a counter board and a striped awning, for the ground floor of a shop."),
    p("balcony", "Balcony wall", "🏯", WALLS, Snap::Edge, true, W,
        "A door onto a railed balcony on brackets, for upper storeys."),
    p("arch", "Archway", "⌒", WALLS, Snap::Edge, true, W,
        "An open round arch through a wall: passages, gateways, cloisters."),
    p("corner", "Corner", "▪", WALLS, Snap::Corner, true, [0.3, 3.0, 0.3],
        "A corner post (timber), quoins (stone, castle) or a lacquered post."),
    p("half", "Low wall", "▬", WALLS, Snap::Edge, true, [4.0, 1.1, 0.0],
        "A waist-high wall or railing: parapets, terraces, yard walls."),
    p("stairs", "Stairs", "📶", WALLS, Snap::Cell, false, [4.0, 3.0, 4.0],
        "Twelve steps up one storey along the cell."),
    // Roofs.
    p("roof", "Roof", "⏶", ROOFS, Snap::Cell, false, [4.0, 0.0, 4.0],
        "A pitched roof laid tile by tile over its size (x along the ridge, z across): clay, slate, shingle, thatch or copper. Put it one storey above the walls, or let Roof it fit one."),
    p("gable", "Gable", "⏏", ROOFS, Snap::Edge, true, [4.0, 1.7, 0.0],
        "Closes a roof's end: boards (timber), crow steps (stone), ashlar (castle), lacquered boards with a carved bargeboard (Vantress)."),
    p("chimney", "Chimney", "🏭", ROOFS, Snap::Edge, false, [1.0, 6.4, 1.0],
        "A stone chimney against a wall, outside, with pots on top; R puts it on the other side."),
    p("dormer", "Dormer", "⌂", ROOFS, Snap::Free, false, [1.6, 1.6, 1.8],
        "A little gabled window standing out of a roof slope."),
    p("cone", "Spire roof", "▲", ROOFS, Snap::Free, false, [6.0, 6.0, 6.0],
        "A conical roof of slates in rings with a finial, for round towers (x = width)."),
    p("porch", "Porch roof", "⛩", ROOFS, Snap::Edge, false, [3.0, 2.6, 1.8],
        "A lean-to roof on two posts over a door."),
    // Castle.
    p("curtain", "Curtain wall", "🧱", CASTLE, Snap::Free, false, [8.0, 8.0, 2.6],
        "A castle wall run (x long): ashlar faces, a battered plinth, a wall-walk and battlements with arrow slits. Draw a wall makes these between towers."),
    p("tower", "Round tower", "♜", CASTLE, Snap::Free, false, [6.0, 12.0, 6.0],
        "A round tower (x = width, y = height) with arrow slits, a corbelled parapet and battlements; flag 1 gives it a spire roof."),
    p("gatehouse", "Gatehouse", "⛫", CASTLE, Snap::Free, false, [10.0, 10.0, 8.0],
        "A gate passage under a round arch with a portcullis and oak doors, between two towers."),
    p("battlement", "Battlements", "⩩", CASTLE, Snap::Edge, false, [4.0, 1.3, 0.6],
        "Merlons and crenels along a flat roof's edge or a wall top."),
    // Furniture.
    p("bed", "Bed", "💤", FURNITURE, Snap::Free, false, [1.0, 1.0, 2.0],
        "Somewhere to sleep: a Bed use spot. Give it to a resident or the household."),
    p("chair", "Chair", "💺", FURNITURE, Snap::Free, false, [0.5, 1.0, 0.5],
        "A Chair use spot: people sit to eat and rest."),
    p("bench", "Bench", "➖", FURNITURE, Snap::Free, false, [1.6, 0.5, 0.4],
        "A Chair use spot for anyone (tavern, square)."),
    p("table", "Table", "🍴", FURNITURE, Snap::Free, false, [1.6, 0.8, 0.9], "A table."),
    p("hearth", "Hearth", "🔥", FURNITURE, Snap::Free, false, [1.8, 1.8, 1.1],
        "An open hearth with a fire: a Hearth use spot to cook at. Homes need one."),
    p("workbench", "Workbench", "🔨", FURNITURE, Snap::Free, false, [1.8, 0.9, 0.8],
        "A Workbench use spot, 7 to 18."),
    p("anvil", "Anvil", "⚒", FURNITURE, Snap::Free, false, [0.8, 0.8, 0.5],
        "A smith's anvil on a stump: an Anvil use spot, 7 to 18."),
    p("stall", "Market stall", "⛺", FURNITURE, Snap::Free, false, [2.4, 2.6, 1.6],
        "A stall with a striped awning: a Stall use spot, 8 to 18. Its owner sells here."),
    p("counter", "Counter", "🍺", FURNITURE, Snap::Free, false, [2.0, 1.1, 0.6],
        "A shop or bar counter: a Counter use spot, 8 to 22."),
    p("barrel", "Barrel", "🍯", FURNITURE, Snap::Free, false, [0.6, 0.9, 0.6], "A barrel."),
    p("crate", "Crate", "📦", FURNITURE, Snap::Free, false, [0.7, 0.7, 0.7], "A crate."),
    // Square.
    p("well", "Well", "◎", SQUARE, Snap::Free, false, [2.4, 3.6, 2.4],
        "A stone well with a shingled roof on posts, a windlass, rope and bucket: a Lean use spot where anyone stops to chat."),
    p("lamp", "Lamp post", "💡", SQUARE, Snap::Free, false, [0.6, 2.9, 0.6],
        "An iron lamp post with a lantern that lights the street."),
    p("fountain", "Fountain", "⛲", SQUARE, Snap::Free, false, [4.0, 2.0, 4.0], "A marble fountain."),
    p("altar", "Altar", "✝", SQUARE, Snap::Free, false, [1.6, 1.2, 0.8],
        "An altar with candles: an Altar use spot to pray at."),
    p("plinth", "Statue plinth", "🗿", SQUARE, Snap::Free, true, [1.6, 1.8, 1.6],
        "A stepped monument plinth with panelled sides. Put a statue model from the Content \
         Browser on top."),
    p("signpost", "Signpost", "➡", SQUARE, Snap::Free, false, [1.0, 2.4, 0.2], "A signpost."),
    p("brazier", "Watch post", "♨", SQUARE, Snap::Free, false, [0.8, 1.4, 0.8],
        "A brazier on a tripod: a Post use spot where guards keep watch."),
    p("cart", "Hand cart", "🛒", SQUARE, Snap::Free, false, [2.8, 1.3, 1.5],
        "A two-wheeled cart loaded with sacks."),
    // Yard and fields.
    p("paving", "Paving", "▣", YARD, Snap::Cell, false, [4.0, 0.1, 4.0], "Cobbles over one cell."),
    p("plot", "Farm plot", "🌱", YARD, Snap::Cell, false, [4.0, 0.3, 4.0],
        "Tilled ridges with young crops: a Field use spot, 6 to 18, for the farmer."),
    p("fence", "Fence", "⊟", YARD, Snap::Edge, true, [4.0, 1.2, 0.0],
        "Post and rail (timber), a dry-stone wall (stone), a crenellated yard wall (castle) or a rope rail (Vantress) along a cell edge."),
    p("hay", "Hay bales", "🌾", YARD, Snap::Free, false, [1.6, 1.0, 1.0], "A stack of hay bales."),
    p("woodpile", "Woodpile", "🪵", YARD, Snap::Free, false, [2.0, 1.2, 0.8],
        "Split logs stacked under a little roof."),
    // Water and bridges.
    p("pond", "Pond", "💧", WATER, Snap::Corner, false, [7.0, 1.0, 7.0],
        "A round pond 7 m across, ringed with stones: real water (a WaterBody with a bowl bed), so it ripples, reflects and wets what falls in. The renderer draws up to 16 bodies."),
    p("bridge", "Footbridge", "🌉", WATER, Snap::Free, false, [6.0, 1.0, 1.6],
        "A timber footbridge 6 m long on stone footings, arched over a stream or a ditch. R turns it."),
    p("jetty", "Jetty", "⚓", WATER, Snap::Free, false, [4.0, 1.0, 1.6],
        "Planks on posts reaching 4 m out over a pond or a river bank, with a mooring post."),
    p("skiff", "Skiff", "🛶", WATER, Snap::Free, false, [5.0, 0.8, 1.5],
        "A flat-bottomed boat moored on the water, with oars and a crate."),
    // Vantress.
    p("raft", "Raft", "🟫", RAFTS, Snap::Free, false, [12.0, 0.6, 12.0],
        "A square raft of tarred logs on pontoon barrels with a plank deck, a rim beam and bollards: Vantress's ground. Build on it like on land; rafts sit a jump apart."),
    p("rope_bridge", "Rope bridge", "〰", RAFTS, Snap::Free, false, [6.0, 0.5, 1.2],
        "Planks on two sagging ropes with hand lines and posts: Vantress's streets between rafts (x = length, y = sag)."),
    p("gangway", "Gangway", "▭", RAFTS, Snap::Free, false, [4.0, 0.3, 1.6],
        "A stiff plank bridge with rails between two decks."),
    p("pile_bridge", "Pile bridge", "🌉", RAFTS, Snap::Free, false, [14.0, 1.1, 2.6],
        "A humpbacked timber bridge on tarred piles with red rails, for a ward's main ways (x = length, y = rise, z = width): level where it meets the decks, high enough in the middle for a skiff to pass under. Flag 1 hangs lanterns at its ends."),
    p("pile_walk", "Pile walk", "╤", RAFTS, Snap::Free, false, [12.0, 0.4, 1.8],
        "A level plank walk on piles with a rope rail on one side and mooring posts on the other, any length: across a wide channel or out to a landing. Flag 1 no rail, 2 a rail on both sides."),
    p("ferry", "Rope ferry", "⛴", RAFTS, Snap::Free, false, [22.0, 0.5, 2.4],
        "A flat punt pulled along a rope between a post on either landing, where a channel is too wide to bridge (x = the channel's width). The seed says where on the crossing it floats; the rope is a hand-over-hand way across for those who will not wait."),
    p("scum", "Scum mat", "🟢", RAFTS, Snap::Free, false, [5.0, 0.02, 3.0],
        "What lies on a sump's water, set down on it: flag 0 a mat of duckweed, 1 grey-brown scum, 2 an oil slick. The seed shapes it; it is not solid and casts no shadow."),
    p("outfall", "Drain outfall", "⤵", RAFTS, Snap::Free, false, [0.4, 0.6, 1.6],
        "A lead drain pipe out of a deck's side with its trickle, its stain and the scum it feeds (y = the drop to the water, z = how far the scum reaches). Put it on a raft's edge at deck height, facing the water."),
    p("anchor", "Anchor post", "⚓", RAFTS, Snap::Free, false, [1.3, 1.6, 1.3],
        "A low stone anchor post with an iron ring and a red-painted chain into the water: what keeps a raft where its seal says."),
    p("water_tower", "Water tower", "🏺", RAFTS, Snap::Free, false, [2.4, 4.6, 2.4],
        "A pale ceramic rain cistern on legs, for roofs and decks."),
    p("tank", "Rain tank", "🛢", RAFTS, Snap::Free, false, [4.6, 8.0, 4.6],
        "A tall riveted rain tank on a timber cradle with a ladder, a hatch and an outlet: the Rainworks' skyline. Size sets its width and height."),
    p("awning", "Awning", "⛱", RAFTS, Snap::Free, false, [3.0, 2.6, 1.8],
        "A bright market awning on poles; seed picks the colour."),
    p("lantern", "Lantern pole", "🏮", RAFTS, Snap::Free, false, [0.6, 3.2, 0.6],
        "A pole with a hanging amber paper lantern."),
    // Layers and lines: the ways between a city's levels, sized for runners.
    p("gallery", "Gallery", "═", LAYERS, Snap::Edge, true, [4.0, 1.0, 1.2],
        "A plank walk on brackets along the outside of a wall, with a red rail: run it round a storey for a street one floor up. Flag 1 leaves the rail off for an open edge to leap from."),
    p("catwalk", "Catwalk", "▬", LAYERS, Snap::Free, false, [6.0, 0.2, 0.9],
        "A plank bridge between two buildings, any length up to a running leap (8 m) and beyond with a rail. 0.5 m wide or less it is a bare balance beam."),
    p("scaffold", "Bamboo scaffold", "▦", LAYERS, Snap::Edge, false, [4.0, 6.0, 1.2],
        "Lashed bamboo up the outside of a wall with a plank lift level with every storey: a climb from the deck to the roofs (y = height)."),
    p("ladder", "Wall ladder", "☷", LAYERS, Snap::Free, false, [0.5, 3.0, 0.2],
        "A ladder fixed to the wall behind it (y = height). Characters climb it (an engine_world Climbable)."),
    p("net", "Cargo net", "▩", LAYERS, Snap::Free, false, [3.0, 6.0, 0.2],
        "A cargo net hung down the wall behind it, climbed anywhere across its width."),
    p("mast", "Mast", "⚑", LAYERS, Snap::Free, false, [2.0, 18.0, 2.0],
        "A tall mast with rungs, a railed crow's nest, lanterns and stays: the way up to the high lines and where they start (y = height)."),
    p("line", "Rope line", "➰", LAYERS, Snap::Free, false, [8.0, 0.3, 0.0],
        "A rope from one anchor to another (x = length, y = sag, z = how much higher the far end is). Flags: 0 a tightrope to walk, 1 a clothesline with washing, 2 a string of lanterns, 3 a zip line with a trolley."),
    p("pile", "Mooring pile", "╿", LAYERS, Snap::Free, false, [0.36, 1.4, 0.36],
        "A tarred post standing out of the water with a flat iron cap: a perch. A row of them 4 to 6 m apart is a way across a channel without a bridge."),
    p("crane", "Jib crane", "⚒", LAYERS, Snap::Free, false, [7.0, 9.0, 1.9],
        "A harbour crane: a braced post, a jib wide enough to run along, a counterweight, a red chain and hook, rungs and a winch (x = reach, y = height). Flag 1 hangs a crate on the hook."),
];

pub fn find(key: &str) -> Option<&'static PieceInfo> {
    CATALOG.iter().find(|p| p.key == key)
}
