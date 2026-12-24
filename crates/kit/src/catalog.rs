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
pub const CAMP: &str = "Camp";
pub const CHURCH: &str = "Churchyard and cloister";
pub const WATER: &str = "Water and bridges";
pub const RAFTS: &str = "Vantress";
pub const LAYERS: &str = "Layers and lines";
pub const STREET: &str = "Street life";
pub const ARENA: &str = "Arena City";
/// The Sifting Basin's mud terraces, sails and pools.
pub const BASIN: &str = "Sifting Basin";
/// Veyrhold's quarry benches, stairs, spoil heaps and testing ground.
pub const VEYRHOLD: &str = "Veyrhold";
/// Orath's terraces, stairs and ribs: the Hollow Crown and the hill town under it.
pub const ORATH: &str = "Orath";
/// Keth Veyra's dam: its stepped face, buttresses, spillways and water.
pub const KETH: &str = "Keth Veyra";
/// The Second City: the rooftop street on its iron arches, bridges, glass arcades and
/// night-sails.
pub const SECOND: &str = "The Second City";
pub const TESSARA: &str = "Tessara";

/// The palette's groups, in order.
pub const GROUPS: [&str; 19] = [
    WALLS, ROOFS, CASTLE, FURNITURE, SQUARE, STREET, YARD, CAMP, CHURCH, WATER, RAFTS, LAYERS,
    ARENA, BASIN, VEYRHOLD, ORATH, KETH, SECOND, TESSARA,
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
    p(
        "house",
        "House",
        "🏠",
        WALLS,
        Snap::Free,
        true,
        crate::house::SIZE,
        "A whole house merged out of ready-made parts: another roll of the dice is another house",
    ),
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
    p("arch", "Archway", "⛩", WALLS, Snap::Edge, true, W,
        "An open round arch through a wall: passages, gateways, cloisters."),
    p("corner", "Corner", "▪", WALLS, Snap::Corner, true, [0.3, 3.0, 0.3],
        "A corner post (timber), quoins (stone, castle) or a lacquered post."),
    p("half", "Low wall", "➖", WALLS, Snap::Edge, true, [4.0, 1.1, 0.0],
        "A waist-high wall or railing: parapets, terraces, yard walls."),
    p("stairs", "Stairs", "📶", WALLS, Snap::Cell, false, [4.0, 3.0, 4.0],
        "Twelve steps up one storey along the cell."),
    p("footing", "Stone footing", "◼", WALLS, Snap::Free, false, [4.0, 1.2, 4.0],
        "Field stones in courses under a floor, for a house on a slope (x and z = the floor it carries, y = how far down it goes). A whole place builds these by itself."),
    p("door_steps", "Door steps", "📐", WALLS, Snap::Free, false, [1.7, 0.8, 0.0],
        "Worn stone steps from the ground up to a door, a landing before it (x = width, y = how high the door is). With a rail: a hand rail down one side."),
    // Roofs.
    p("roof", "Roof", "⏶", ROOFS, Snap::Cell, false, [4.0, 0.0, 4.0],
        "A pitched roof laid tile by tile over its size (x along the ridge, z across): clay, slate, shingle, thatch or copper. Put it one storey above the walls, or let Roof it fit one."),
    p("gable", "Gable", "⏏", ROOFS, Snap::Edge, true, [4.0, 1.7, 0.0],
        "Closes a roof's end: boards (timber), crow steps (stone), ashlar (castle), lacquered boards with a carved bargeboard (Vantress)."),
    p("chimney", "Chimney", "🏭", ROOFS, Snap::Edge, false, [1.0, 6.4, 1.0],
        "A stone chimney against a wall, outside, with pots on top; R puts it on the other side."),
    p("dormer", "Dormer", "🏠", ROOFS, Snap::Free, false, [1.6, 1.6, 1.8],
        "A little gabled window standing out of a roof slope."),
    p("cone", "Spire roof", "🔺", ROOFS, Snap::Free, false, [6.0, 6.0, 6.0],
        "A conical roof of slates in rings with a finial, for round towers (x = width)."),
    p("porch", "Porch roof", "⛩", ROOFS, Snap::Edge, false, [3.0, 2.6, 1.8],
        "A lean-to roof on two posts over a door."),
    // Castle.
    p("curtain", "Curtain wall", "▓", CASTLE, Snap::Free, false, [8.0, 8.0, 2.6],
        "A castle wall run (x long): ashlar faces, a battered plinth, a wall-walk and battlements, weathered; its dice pick buttresses, arrow loops, a privy, a timber gallery and ivy. Draw a wall makes these between towers."),
    p("tower", "Round tower", "♜", CASTLE, Snap::Free, false, [6.0, 12.0, 6.0],
        "A round tower (x = width, y = height) with a stone porch and an oak door, arrow slits, a corbelled parapet and battlements; flag 1 gives it a spire roof."),
    p("gatehouse", "Gatehouse", "🏰", CASTLE, Snap::Free, false, [10.0, 10.0, 8.0],
        "A gate passage under a round arch with a portcullis and oak doors, between two towers."),
    p("battlement", "Battlements", "♜", CASTLE, Snap::Edge, false, [4.0, 1.3, 0.6],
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
    p("shelf", "Shelf", "🍯", FURNITURE, Snap::Free, false, [1.5, 0.9, 0.3],
        "Two boards of jars, jugs and bowls on the wall: put it down at the wall's foot, its back to the wall, and it hangs at its height."),
    p("dresser", "Dresser", "🍽", FURNITURE, Snap::Free, false, [1.4, 2.0, 0.5],
        "A tall dresser with plates standing on its shelves and a runner over its top."),
    p("bookcase", "Bookcase", "📚", FURNITURE, Snap::Free, false, [1.2, 2.15, 0.34],
        "Five shelves of books, no two rows alike. R rolls them."),
    p("chest", "Chest", "🗄", FURNITURE, Snap::Free, false, [1.1, 0.6, 0.52],
        "An iron-bound chest with a lock."),
    p("rug", "Rug", "🏷", FURNITURE, Snap::Free, false, [2.4, 0.02, 1.6],
        "A knotted rug with a fringe. R picks its colours; stretch it to the room."),
    p("candle_stand", "Candle stand", "🕯", FURNITURE, Snap::Free, false, [0.4, 1.6, 0.4],
        "An iron stand of candles that lights a corner."),
    p("chandelier", "Chandelier", "🔱", FURNITURE, Snap::Free, false, [1.2, 2.85, 1.2],
        "A wheel of candles on chains. Put it down on the floor where it should hang; its height is how high the ceiling is."),
    p("banner", "Banner", "🚩", FURNITURE, Snap::Free, false, [1.1, 2.2, 0.1],
        "A lord's arms on a pole against the wall: put it down at the wall's foot. R picks the arms, the same as a throne's or a shield's."),
    p("arms_rack", "Rack of arms", "⚔", FURNITURE, Snap::Free, false, [1.8, 1.5, 0.5],
        "Spears, a halberd, swords and two painted shields."),
    p("throne", "High seat", "👑", FURNITURE, Snap::Free, false, [2.3, 2.5, 1.9],
        "A lord's chair on two steps under a carpet: a Chair use spot. R picks the arms."),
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
    p("cart", "Hand cart", "🚚", SQUARE, Snap::Free, false, [2.8, 1.3, 1.5],
        "A two-wheeled cart loaded with sacks."),
    // Street life: what a lane's people leave at their doors.
    p("stoop", "Doorstep bench", "💺", STREET, Snap::Free, false, [1.7, 0.9, 0.6],
        "A weathered bench against a house wall with what the household left on and about it: a jug and a bowl, a folded cloth or a basket, a bucket, a besom, clogs. R rolls another; x sets its length."),
    p("door_pots", "Pots by a door", "🌱", STREET, Snap::Free, false, [1.3, 1.6, 0.6],
        "Clay pots with whatever a house grows in them: a bay tree clipped to a ball, hollyhocks, roses or lavender in the big ones, geraniums before them. R rolls another; x is how much of the wall they take."),
    p("shop_goods", "Goods before a shop", "🍞", STREET, Snap::Free, false, [2.0, 1.1, 0.7],
        "What a shop sets out under its window: trays of greens, bread, cheese, fish or pots on two boards over trestles, and at the end a sack, a cask or a basket. R rolls the trade; x sets its length."),
    p("wash_tub", "Wash tub", "🛁", STREET, Snap::Free, false, [1.9, 0.8, 1.2],
        "A staved tub of grey suds with a washboard in it, wrung linen on a stool, a bucket, and the deck wet round it."),
    p("eel_pots", "Eel pots", "🐟", STREET, Snap::Free, false, [1.9, 2.0, 1.1],
        "Wicker eel pots stacked to dry, their line coiled beside them, a string of painted cork floats and a boat hook against the wall behind."),
    p("net_rack", "Net rack", "🕸", STREET, Snap::Free, false, [3.2, 1.9, 1.0],
        "A fishing net drying over a cane pole on two trestles, floats along its hem (x = the rack's length)."),
    p("timber_stack", "Timber stack", "☰", STREET, Snap::Free, false, [3.2, 0.5, 0.9],
        "Sawn planks seasoning in layers on bearers, offcuts at the end (x = the planks' length). With a sawhorse: a plank half cut on a trestle before it."),
    p("wall_things", "Things on a wall", "👕", STREET, Snap::Free, false, [1.6, 2.4, 0.4],
        "What people hang on the outside of a house: washing on a line, a ladder on hooks, a net with its floats, ivy, onions or fish on a pole, pots on a shelf, oars and rope, baskets. Put it down at the wall's foot. R rolls the next one (x = how much of the wall it takes)."),
    p("roof_things", "Things on a roof", "🐦", ROOFS, Snap::Free, false, [1.6, 1.0, 1.6],
        "What people keep on their roofs: a pigeon loft, a rain cask on a stand, a roof window, boards nailed over a leak, a stove's pipe, and for the ridge a terrace with washing on it, a weather vane, a stork's nest. R rolls the next one; y is how steep the roof is under it (how far it falls in a meter, 0.01 for a flat one). It faces down the slope."),
    p("wares", "Goods for a counter", "🍞", STREET, Snap::Free, false, [2.3, 0.5, 0.7],
        "What a stall sells, laid out in trays: greens, bread, cheese, fish or pots, a balance to weigh them on, more on boxes behind. Set it on a counter, a table or a shelf that is there already. R rolls the trade (x = length, z = depth: on a narrow shelf the goods stand in one row)."),
    p("cook_stand", "Cook stand", "🍲", STREET, Snap::Free, false, [2.0, 2.3, 1.3],
        "A street cook's clay stove with its fire showing, a pot of broth, a table of bowls and flat bread, a stool and a paper lantern on a cane: it glows after dark."),
    p("shop_sign", "Shop sign", "📛", STREET, Snap::Free, false, [0.3, 3.0, 1.2],
        "A lacquered post with an arm out over the lane and a painted board under it. R rolls the trade: alehouse, locksmith, oil seller, chandler, cobbler, baker (y = height). With a lantern: a paper lantern at the arm's end."),
    p("rain_barrel", "Rain barrel", "☔", STREET, Snap::Free, false, [0.7, 0.8, 0.7],
        "A staved barrel brimful of rain with a cane dipper across it, the deck wet round it. Set it under a rain chain. With a lid: half of it covered by boards with a stone on them."),
    p("rain_chain", "Rain chain", "⛓", STREET, Snap::Free, false, [0.12, 3.0, 0.12],
        "Copper cups on a chain from an eave to the ground: when it rains the water runs down it from cup to cup. Click an eave: it hangs from there down to whatever is under it, a barrel's water if one stands there (y = its length). With a bowl: it ends in a clay bowl of pebbles."),
    p("rain_gutter", "Bamboo gutter", "🎋", STREET, Snap::Free, false, [4.0, 0.2, 0.15],
        "Split cane hung under an eave on iron straps. Two clicks along the eave: the first where the water is to come out, the second at the far end. Hang a rain chain at the first (x = its length)."),
    p("umbrella", "Paper umbrella", "⛱", STREET, Snap::Free, false, [1.1, 2.3, 1.1],
        "Oiled paper on cane ribs, left open to dry. Up: a big one on a cane over a stall or a bench. Shut: two of them in a jar by the door. R rolls its colours."),
    p("garden_bed", "Garden bed", "🌱", STREET, Snap::Free, false, [4.0, 0.5, 1.6],
        "Earth in a frame of thick planks with a flat rail round it: plant it with the Foliage tools (x = length, y = height, z = depth)."),
    p("tree_tub", "Tree tub", "🌳", STREET, Snap::Free, false, [2.2, 0.7, 2.2],
        "A tub of staves with iron hoops, big enough for a tree, and a bench round it to sit in the shade."),
    // Yard and fields.
    p("paving", "Paving", "▣", YARD, Snap::Cell, false, [4.0, 0.1, 4.0], "Cobbles over one cell."),
    p("plot", "Farm plot", "🌱", YARD, Snap::Cell, false, [4.0, 0.3, 4.0],
        "Tilled ridges with young crops: a Field use spot, 6 to 18, for the farmer."),
    p("field", "Field", "🌾", YARD, Snap::Free, false, [48.0, 0.3, 30.0],
        "A whole field for the land round a town: bare furrows, young green, cabbages, ripe corn, stubble with haycocks or pasture (R rolls which), with a low hedge along two sides (x = length, z = width). Flag 1: no hedge."),
    p("fence", "Fence", "⊟", YARD, Snap::Edge, true, [4.0, 1.2, 0.0],
        "Post and rail (timber), a dry-stone wall (stone), a crenellated yard wall (castle) or a rope rail (Vantress) along a cell edge."),
    p("hedge", "Hedge", "🌳", YARD, Snap::Edge, false, [4.0, 1.2, 0.7],
        "A clipped hedge along a cell edge (x = length, y = height, z = thickness): box, close and dark, or hawthorn, looser and lighter."),
    p("flower_border", "Flower border", "🌱", YARD, Snap::Free, false, [3.0, 1.9, 0.8],
        "A strip of dug earth behind half sunk stones, for the foot of a wall: hollyhocks, foxgloves and roses at its back, lavender, marguerites and catmint before them. R rolls the planting (x = length, y = how tall it may grow, z = depth). Its back is toward -z."),
    p("windmill", "Mill tower", "🌾", YARD, Snap::Free, false, [7.4, 10.0, 0.0],
        "A windmill without its sails (x = width at the foot, y = height to its cap): stone, or in timber a boarded smock on a stone foot, with a stage round it, a cap and a tail pole. The Windmill blueprint hangs the sails on it."),
    p("mill_sails", "Mill sails", "💨", YARD, Snap::Free, false, [14.0, 0.0, 0.0],
        "Four sails that turn with the wind, faster the harder it blows (x = the width of their circle). Put them on the end of a shaft. Furled: the cloth is rolled up and they stand still."),
    p("hay", "Haycock", "🌾", YARD, Snap::Free, false, [1.8, 1.3, 1.8],
        "A heap of loose hay, chest high, with a fork left in it."),
    p("woodpile", "Woodpile", "🌲", YARD, Snap::Free, false, [2.0, 1.2, 0.8],
        "Split logs stacked under a little roof."),
    p("lean_to", "Lean-to shed", "🐎", YARD, Snap::Free, false, [5.2, 3.0, 2.4],
        "A roof on posts against a wall behind it (-z), boarded at its ends, with what has to stay dry under it: hay, firewood, casks, a cart or a workbench. R rolls which (x = length, y = height at the wall, z = depth). Flag 1 leaves it empty."),
    // A camp.
    p("tent", "Tent", "⛺", CAMP, Snap::Free, false, [2.4, 1.9, 3.4],
        "A ridge tent of patched canvas for two (x = width, y = height, z = length), its door toward you. Open: the flaps tied back, a bed of straw and a blanket inside."),
    p("pavilion", "Pavilion", "🎪", CAMP, Snap::Free, false, [5.6, 4.6, 5.6],
        "A commander's round tent of dyed cloth under a gilded ball, its door held open: a rug, a table and a map inside (x = width, y = height). R rolls its colour. Striped: by turns with unbleached cloth."),
    p("campfire", "Campfire", "♨", CAMP, Snap::Free, false, [1.8, 1.8, 1.8],
        "A fire in a ring of stones, a kettle over it from three poles. It burns and lights the camp."),
    p("log_seat", "Log seat", "🌲", CAMP, Snap::Free, false, [1.9, 0.45, 0.4],
        "Half a log to sit on by a fire (x = length)."),
    p("palisade", "Palisade", "Λ", CAMP, Snap::Free, false, [6.0, 3.0, 0.5],
        "A wall of sharpened stakes: click where it starts, then where it ends. Its stakes go deep enough for a slope. With a gate: two great posts, a beam across, and two leaves standing open in the middle."),
    p("watch_tower", "Lookout", "🗼", CAMP, Snap::Free, false, [3.0, 8.6, 3.0],
        "A lookout of round timber on four raking legs: a ladder up its back, boards to stand behind and a shingled cap (x = width, y = height)."),
    // A churchyard, and an abbey's cloister.
    p("gravestone", "Grave", "✝", CHURCH, Snap::Free, false, [1.1, 1.0, 2.3],
        "An old grave with the grass grown up round it: a round-headed stone, a wheel cross, a slab or a cross of wood under its own little roof."),
    p("high_cross", "High cross", "✝", CHURCH, Snap::Free, false, [2.3, 4.2, 2.3],
        "A tall carved cross on three worn steps, for a churchyard or a market (y = height)."),
    p("cloister", "Cloister", "⛪", CHURCH, Snap::Free, false, [24.0, 4.9, 24.0],
        "The covered walk of an abbey round its garth: a stone wall outside with a door in each side, a paved walk, and round arches on slim columns under a roof that leans in (x and z = its sides, in steps of 4 m, y = height of its wall)."),
    // Water and bridges.
    p("water_wheel", "Water wheel", "🌊", WATER, Snap::Free, false, [4.6, 0.0, 1.3],
        "A mill's wheel that turns on its axle (x = its height, z = how broad it is). The Watermill blueprint hangs it in its race."),
    p("mill_race", "Mill race", "🌊", WATER, Snap::Free, false, [1.8, 0.0, 14.0],
        "Water between two low walls of stone for a mill's wheel (x = how wide the water is, z = its length). Open: its ends run on into a stream you draw."),
    p("lighthouse", "Light tower", "🗼", WATER, Snap::Free, false, [5.6, 15.0, 0.0],
        "A white tower with red bands, a gallery and a lamp room of glass (x = width at the foot, y = height to the gallery). R rolls its bands. The Lighthouse blueprint lights it."),
    p("beacon", "Beacon lamp", "💡", WATER, Snap::Free, false, [1.1, 1.3, 0.0],
        "A lighthouse's lamp: a flame between two ringed lenses that turn."),
    p("pond", "Pond", "💧", WATER, Snap::Corner, false, [7.0, 1.0, 7.0],
        "A pond 7 m across with field stones, reeds and water lilies: real water (a WaterBody with a bowl bed), so it ripples, reflects and wets what falls in. The renderer draws up to 16 bodies."),
    p("bridge", "Footbridge", "🌉", WATER, Snap::Free, false, [6.0, 1.0, 1.6],
        "A timber footbridge 6 m long on stone footings, arched over a stream or a ditch. R turns it."),
    p("jetty", "Jetty", "⚓", WATER, Snap::Free, false, [4.0, 1.0, 1.6],
        "Planks on posts reaching 4 m out over a pond or a river bank, with a mooring post."),
    p("skiff", "Skiff", "🚣", WATER, Snap::Free, false, [5.0, 0.8, 1.5],
        "A flat-bottomed boat moored on the water, with oars and a crate."),
    p("fishing_boat", "Fishing boat", "🎣", WATER, Snap::Free, false, [8.4, 1.0, 2.6],
        "A fishing boat of lapped strakes: a wheelhouse with lit windows, a mast with a tanned sail furled on its boom, a net drying, baskets of fish (x = length, y = how high the quay is it is tied to, z = breadth). R rolls her colours and what is on her. Flag 1 takes the mast down, 2 / 4 tie her to a quay on her left / right, 8 leaves the lantern off."),
    p("barge", "Cargo barge", "📦", WATER, Snap::Free, false, [11.6, 1.0, 3.3],
        "A broad barge with a low cabin and a hold full of casks, logs, sacks, hay or chests under a tarpaulin: R rolls which. Flags as for the fishing boat."),
    p("houseboat", "Houseboat", "🏡", WATER, Snap::Free, false, [11.0, 1.0, 3.8],
        "A home on a flat hull: shutters and flower boxes, a porch under a striped cloth, a stove, a garden, firewood and the washing on its roof. R rolls the next one."),
    p("market_boat", "Market boat", "🍉", WATER, Snap::Free, false, [6.4, 1.0, 1.7],
        "A slim open boat that sells from the water: fruit, fish, cheese or bread on boards across her, a striped cloth on hoops over them. R rolls the trade."),
    p("rowing_boat", "Rowing boat", "🚣", WATER, Snap::Free, false, [4.6, 1.0, 1.5],
        "An open boat of lapped strakes with her oars laid along the seats, and a net, baskets of fish, a cask or a chest in her. R rolls her colours. Flags 2 / 4 tie her to a quay on her left / right."),
    p("boat_lamp", "Boat lantern", "🏮", WATER, Snap::Free, false, [0.7, 2.1, 0.3],
        "A boat's evening light: a pole lashed at the gunwale that leans out over the water, with a paper lantern or a storm lantern under its crook. Size sets the pole's height."),
    // Vantress.
    p("raft", "Raft", "⬛", RAFTS, Snap::Free, false, [12.0, 0.6, 12.0],
        "A square raft of tarred logs on pontoon barrels with a plank deck, a rim beam and bollards: Vantress's ground. Build on it like on land; rafts sit a jump apart. Its deck is an old one (planks of every width, damp patches, repairs, moss, sedge, puddles); New deck lays it fresh."),
    p("rope_bridge", "Rope bridge", "〰", RAFTS, Snap::Free, false, [6.0, 0.5, 1.2],
        "Planks on two sagging ropes with hand lines and posts: Vantress's streets between rafts (x = length, y = sag)."),
    p("gangway", "Gangway", "⬌", RAFTS, Snap::Free, false, [4.0, 0.3, 1.6],
        "A stiff plank bridge with rails between two decks."),
    p("pile_bridge", "Pile bridge", "🌉", RAFTS, Snap::Free, false, [14.0, 1.1, 2.6],
        "A humpbacked timber bridge on tarred piles with red rails, for a ward's main ways (x = length, y = rise, z = width): level where it meets the decks, high enough in the middle for a skiff to pass under. Flag 1 hangs lanterns at its ends."),
    p("pile_walk", "Pile walk", "〰", RAFTS, Snap::Free, false, [12.0, 0.4, 1.8],
        "A level plank walk on piles with a rope rail on one side and mooring posts on the other, any length: across a wide channel or out to a landing. Flag 1 no rail, 2 a rail on both sides."),
    p("quay_piles", "Quay piles", "〰", RAFTS, Snap::Free, false, [5.8, 1.15, 0.4],
        "The edge of an old quay, drawn along a deck's side: a row of worn piles that stand up past the planks, with hawsers, iron hoops and rope fenders (x = length, y = how high the tallest stand). The water is on its +Z. Flag 1 hangs a storm lantern over it."),
    p("ferry", "Rope ferry", "⛵", RAFTS, Snap::Free, false, [22.0, 0.5, 2.4],
        "A flat punt pulled along a rope between a post on either landing, where a channel is too wide to bridge (x = the channel's width). The seed says where on the crossing it floats; the rope is a hand-over-hand way across for those who will not wait."),
    p("scum", "Scum mat", "⚫", RAFTS, Snap::Free, false, [5.0, 0.02, 3.0],
        "What lies on a sump's water, set down on it: flag 0 a mat of duckweed, 1 grey-brown scum, 2 an oil slick. The seed shapes it; it is not solid and casts no shadow."),
    p("outfall", "Drain outfall", "⤵", RAFTS, Snap::Free, false, [0.4, 0.6, 1.6],
        "A lead drain pipe out of a deck's side with its trickle, its stain and the scum it feeds (y = the drop to the water, z = how far the scum reaches). Put it on a raft's edge at deck height, facing the water."),
    p("tan_pits", "Tanning pits", "🔲", RAFTS, Snap::Free, false, [9.2, 0.9, 4.6],
        "A timber stage of square tanning pits with plank walks along the walls between them: bark liquor weak to strong, milk of lime, rinse water, froth, hides hung over the walls and steps up at one end. Any size: about 2.3 m to a pit. The seed fills the pits."),
    p("flume", "Tannery flume", "🚰", RAFTS, Snap::Free, false, [5.0, 1.3, 0.45],
        "An open plank trough on trestles that carries spent liquor out over a quay's edge (x = its length, y = the height of its mouth, z = its width). It runs along its +z; set its last stride out over the water. Flag 1: the water draws the pour (give it a drain's waste and its mouth)."),
    p("anchor", "Anchor post", "⚓", RAFTS, Snap::Free, false, [1.3, 1.6, 1.3],
        "A low stone anchor post with an iron ring and a red-painted chain into the water: what keeps a raft where its seal says."),
    p("water_tower", "Water tower", "🗼", RAFTS, Snap::Free, false, [2.4, 4.6, 2.4],
        "A pale ceramic rain cistern on legs, for roofs and decks."),
    p("tank", "Rain tank", "💧", RAFTS, Snap::Free, false, [4.6, 8.0, 4.6],
        "A tall riveted rain tank on a timber cradle with a ladder, a hatch and an outlet: the Rainworks' skyline. Size sets its width and height."),
    p("awning", "Awning", "⛱", RAFTS, Snap::Free, false, [3.0, 2.6, 1.8],
        "A bright market awning on poles; seed picks the colour."),
    p("lantern", "Lantern pole", "🏮", RAFTS, Snap::Free, false, [0.6, 3.2, 0.6],
        "A pole with a hanging amber paper lantern."),
    p("market_tent", "Market tent", "⛺", RAFTS, Snap::Free, false, [3.4, 3.2, 3.4],
        "Cloth drawn up to a peak over four poles, blue, brick red or unbleached, with a trestle of goods and a lantern under it: a square full of them is a market. R rolls its cloth."),
    p("hide_frame", "Great hides", "🐂", RAFTS, Snap::Free, false, [11.4, 8.0, 0.0],
        "Hides as big as sails laced into a frame of poles as high as a house, to dry over a tanner's yard (x = its length, y = its height). With the beast: the yard's beast is painted on the middle one."),
    p("slipway", "Slipway", "⛵", RAFTS, Snap::Free, false, [5.0, 1.8, 11.0],
        "Ways of heavy timber from the edge of a deck down into the water, between two rows of piles (x = width, y = how far it drops, z = its length). With a hull: a boat stands on it, half planked."),
    p("hall_sign", "Hall name", "🔠", RAFTS, Snap::Free, false, [5.0, 0.8, 0.0],
        "A hall's name in gold capitals on a dark board, lit by two hooded lamps: hang it over the door. R rolls which hall: the Gilded Ledger, the Hall of Seals, the Fossil Exchange, the Raftworks and more."),
    // Layers and lines: the ways between a city's levels, sized for runners.
    p("gallery", "Gallery", "☰", LAYERS, Snap::Edge, true, [4.0, 1.0, 1.2],
        "A plank walk on brackets along the outside of a wall, with a red rail: run it round a storey for a street one floor up. Flag 1 leaves the rail off for an open edge to leap from."),
    p("long_gallery", "Long gallery", "🏠", LAYERS, Snap::Free, false, [5.6, 2.86, 1.05],
        "A heavy timber gallery along the front of a house, one floor up: braces, boards, a railing, washing, flowers, a net drying. Put it down at the wall's foot. R rolls the railing and what is kept there (x = length, y = how high it hangs, z = how far it stands out). Flag 1 gives it a roof on its posts. 2 / 4: it runs on past the wall's left / right end, open at the back, for an outside stair to come up. From 0x100 on: the bay with a door onto it."),
    p("outside_stair", "Outside stair", "📶", LAYERS, Snap::Free, false, [3.0, 2.86, 1.0],
        "Wooden steps up the outside of a wall to a gallery or a door (x = run, y = rise, z = width); a cask or sacks under it. Put it down at the wall's foot; it goes up to the right as one looks at the wall. Flag 1: to the left."),
    p("catwalk", "Catwalk", "⬌", LAYERS, Snap::Free, false, [6.0, 0.2, 0.9],
        "A plank bridge between two buildings, any length up to a running leap (8 m) and beyond with a rail. 0.5 m wide or less it is a bare balance beam."),
    p("scaffold", "Bamboo scaffold", "🔲", LAYERS, Snap::Edge, false, [4.0, 6.0, 1.2],
        "Lashed bamboo up the outside of a wall with a plank lift level with every storey: a climb from the deck to the roofs (y = height)."),
    p("ladder", "Wall ladder", "⬆", LAYERS, Snap::Free, false, [0.5, 3.0, 0.2],
        "A ladder fixed to the wall behind it (y = height). Characters climb it (an engine_world Climbable)."),
    p("roof_plank", "Roof plank", "⬈", LAYERS, Snap::Free, false, [4.0, 0.65, 0.0],
        "A pale plank with battens for the feet, laid from roof to roof on a lashed cross timber at each end, a red-capped post to hold beside each (x = length, y = width, z = how much higher the far end is). Flag 1 strings a hand rope along it; flag 2 makes it a roofer's ladder that lies on a slope, hooked over the ridge; flag 4 hangs a small lantern at its near end."),
    p("zip_gate", "Zip line gate", "Π", LAYERS, Snap::Free, false, [1.8, 2.3, 1.2],
        "Where a zip line starts or ends on a roof: a standing board out over the eave, two posts and a beam that carry the line over one's head, red strips to find it by (x = length of the board, y = height of the line over it, z = width). The line goes out along +x, made fast 0.6 m in from the board's outer end. Flag 1 hangs a lantern from the beam."),
    p("net", "Cargo net", "🕸", LAYERS, Snap::Free, false, [3.0, 6.0, 0.2],
        "A cargo net hung down the wall behind it, climbed anywhere across its width."),
    p("mast", "Mast", "⚑", LAYERS, Snap::Free, false, [2.0, 18.0, 2.0],
        "A tall mast with rungs, a railed crow's nest, lanterns and stays: the way up to the high lines and where they start (y = height)."),
    p("line", "Rope line", "➰", LAYERS, Snap::Free, false, [8.0, 0.3, 0.0],
        "A rope from one anchor to another (x = length, y = sag, z = how much higher the far end is). Flags: 0 a tightrope to walk, 1 a clothesline with washing, 2 a string of lanterns, 3 a zip line with a trolley."),
    p("pile", "Mooring pile", "📍", LAYERS, Snap::Free, false, [0.36, 1.4, 0.36],
        "A tarred post standing out of the water with a flat iron cap: a perch. A row of them 4 to 6 m apart is a way across a channel without a bridge."),
    p("crane", "Jib crane", "⚒", LAYERS, Snap::Free, false, [7.0, 9.0, 1.9],
        "A harbour crane: a braced post, a jib wide enough to run along, a counterweight, a red chain and hook, rungs and a winch (x = reach, y = height). Flag 1 hangs a crate on the hook."),
    // Arena City: a bowl of ring terraces round a floor.
    p("terrace", "Ring terrace", "◑", ARENA, Snap::Free, false, [70.0, 2.4, 13.0],
        "A sector of a ring terrace, its dressed face toward the arena's centre (x = how far its inner edge is from the centre, y = rise, z = depth; the flags' low bits are its angle in tenths of a degree). Flags: 0x1000 no balustrade, 0x2000 a quay with mooring rings, 0x4000 a rim parapet at the back."),
    p("ring_stair", "Great stair", "📶", ARENA, Snap::Free, false, [70.0, 2.4, 13.0],
        "A sector of a ring that is a stair: a flight up from the ring below, a landing and a cheek wall at either side (sizes and angle as the ring terrace)."),
    p("floor_quadrant", "Arena floor quarter", "◔", ARENA, Snap::Free, false, [62.0, 1.2, 13.5],
        "A quarter of a round arena floor, paved in ring courses between two channels that cross at the centre (x = outer radius, y = height, z = inner radius; flags = half the channels' width in tenths of a metre)."),
    p("round_stage", "Round stage", "◎", ARENA, Snap::Free, false, [10.0, 0.5, 10.0],
        "A round stone stage with steps all round (x = width across, y = height). Flag 1 makes it the Grand Exchange: a brass rail, trapdoors, a lifting plinth and bidding lanterns."),
    p("ward_wall", "Ward Wall", "▓", ARENA, Snap::Free, false, [6.0, 3.0, 1.2],
        "A run of the wall round an arena floor: dressed stone below, an open gallery above with brass ward posts and the ward between its piers (x = length, y = height of the solid wall, z = thickness). The arena is toward -Z."),
    p("stone_bridge", "Stone bridge", "🌉", ARENA, Snap::Free, false, [6.0, 0.5, 3.0],
        "A stone footbridge on one low arch with a solid parapet at either side (x = span, y = rise of the deck at its middle, z = width)."),
    p("bowl_wall", "Bowl wall", "▓", ARENA, Snap::Free, false, [11.5, 22.0, 1.5],
        "A run of an arena's outer wall: big dressed courses in tiers of blind arches between piers, a tier about every seven metres (x = length, y = height, z = thickness). Outside is toward +Z."),
    p("arena_banner", "Hanging banner", "⚑", ARENA, Snap::Free, false, [1.2, 3.8, 0.12],
        "A long red banner with gold borders, a gold star and a swallow tail, hung flat against a wall from a brass bar (x = width, y = drop, z = how far it hangs off the wall). The wall is toward -Z; the origin is the middle of the bar."),
    p("mud_terrace", "Mud terrace", "◑", BASIN, Snap::Free, false, [100.0, 6.0, 16.0],
        "A sector of a ring terrace in mud plaster, its buttressed face toward the hollow's centre (x = how far its inner edge is from the centre, y = rise, z = depth; the flags' low bits are its angle in tenths of a degree). Flags: 0x1000 no parapet, 0x2000 a dry sifting terrace of sand behind a low mud wall, 0x4000 a plain bank of open desert."),
    p("sail_baffle", "Sail baffle", "⛵", BASIN, Snap::Free, false, [4.0, 3.2, 1.6],
        "A canvas sail between two poles that turns the wind and drops its sand (x = width, y = height, z = how far its stays reach). Flag 1: one mast and a three-cornered sail."),
    p("wind_wall", "Windcatcher wall", "☰", BASIN, Snap::Free, false, [24.0, 16.0, 1.6],
        "A run of a windcatcher wall: a mud brick foot, tall masts and great canvas sails between them (x = length, y = height, z = thickness of the foot). The wind comes from +Z."),
    p("tiled_pool", "Tiled pool", "▣", BASIN, Snap::Free, false, [5.0, 0.6, 3.0],
        "A raised pool of turquoise water in a mud wall coped with blue tiles (x = width, y = height of the wall, z = depth)."),
    p("shade_cloth", "Shade cloth", "⛱", BASIN, Snap::Free, false, [4.0, 2.8, 3.0],
        "Canvas stretched over four poles and roped to pegs (x = width, y = height, z = depth). Flag 1: blue and cream stripes."),
    p("mud_stair", "Mud stair", "📶", BASIN, Snap::Free, false, [100.0, 8.0, 24.0],
        "A sector of a ring that is a stair in mud: packed-earth steps up to the ring's level, a landing behind them and a plastered wall at either side (x = how far its inner edge is from the centre, y = rise, z = depth; the flags' low bits are its angle in tenths of a degree)."),
    p("sand_road", "Caravan road", "🐪", BASIN, Snap::Free, false, [7.0, 0.35, 60.0],
        "A caravan road over sand: packed earth between two lines of marker stones (x = width, y = height of the stones, z = length)."),
    p("dune", "Dune", "🗻", BASIN, Snap::Free, false, [90.0, 9.0, 60.0],
        "A dune of open sand, sunk a hand into the ground (x = length across the wind, y = height, z = width along the wind). The wind comes from +Z: a long gentle back to windward and a short slip face to lee."),
    p("quarry_bench", "Quarry bench", "◑", VEYRHOLD, Snap::Free, false, [90.0, 15.0, 20.0],
        "A piece of a quarry terrace in dark hushstone: a sheer face cut in lifts, a dusty top and a parapet of spare blocks, its face toward +Z (x = how far its inner edge is from the centre, y = rise, z = depth; the flags' low bits are its angle in tenths of a degree). Flags: 0x1000 no parapet, 0x2000 a straight run with x its length, 0x4000 a working face with cutting ledges, scaffolds and ropes, 0x8000 a plain block with no face or parapet, 0x10000 heath on top."),
    p("quarry_stair", "Quarry stair", "📶", VEYRHOLD, Snap::Free, false, [26.0, 15.0, 3.0],
        "A stair cut along a quarry face, solid stone under every step and a timber rail on the open side (x = length along the face, y = rise, z = width). The face stands behind it at -Z and the flight rises toward +X. Flag 1: it rises toward -X."),
    p("spoil_heap", "Spoil heap", "🗻", VEYRHOLD, Snap::Free, false, [60.0, 9.0, 40.0],
        "A long lumpy heap of pale spent stone, sunk a hand into the ground (x = length, y = height, z = width). Flag 1: a grassed hill."),
    p("proving_floor", "Proving floor", "◎", VEYRHOLD, Snap::Free, false, [18.0, 0.1, 18.0],
        "The floor of a testing ground: rock fused to glass in overlapping rings of violet, cyan, amber and green, a long scar across them and two iron rails round it (x = radius)."),
    p("ward_arc", "Ward arc", "〰", VEYRHOLD, Snap::Free, false, [12.0, 1.5, 0.0],
        "An arc of ward light between two points, along X (x = length, y = how low it hangs in the middle, z = how much higher its far end is). Flag 1: violet instead of cyan."),
    p("crown_tier", "Crown terrace", "◑", ORATH, Snap::Free, false, [78.0, 5.5, 6.5],
        "A sector of one terrace of a ring temple or of a hill town, its face looking outward and down (x = how far its outer edge is from the centre, y = rise, z = depth; the flags' low bits its angle in tenths of a degree). Plain: an arcade of round arches, a cornice, flagstones and a balustrade. Flags: 0x1000 faces the centre, 0x2000 a street of the town (ochre retaining wall, cobbles, parapet), 0x4000 black foundation stone, 0x8000 nothing along the edge, 0x10000 banners in the arcade, 0x20000 a water channel with a fall, 0x40000 dry earth."),
    p("crown_stair", "Crown stair", "📶", ORATH, Snap::Free, false, [78.0, 5.5, 6.5],
        "A sector that is a flight of steps climbing back into its terrace between cheek walls (x, y, z and the angle as the crown terrace). Flag 0x2000: the town's ochre stone and cobbles."),
    p("crown_rib", "Crown rib", "👑", ORATH, Snap::Free, false, [1.6, 20.0, 5.0],
        "A tall blade of pale stone that curves in at its tip, one of the ribs of the Hollow Crown (x = thickness, y = height, z = how far the tip leans in). The centre is toward -Z."),
    p("crown_hub", "Bridge hub", "◎", ORATH, Snap::Free, false, [14.0, 0.8, 7.0],
        "The ring of paving where four bridges meet over a spring, with a parapet round its opening and rim (x = width across, y = thickness, z = width of the opening)."),
    p("spring_pit", "Spring pit", "⛲", ORATH, Snap::Free, false, [48.0, 14.0, 9.0],
        "A funnel of black foundation rock in rough steps with a pool at the bottom (x = width across at the top, y = depth, z = width of the pool). The origin is the middle of the top."),
    p("dam_step", "Dam terrace", "📶", KETH, Snap::Free, false, [40.0, 12.0, 14.0],
        "One terrace of a dam's stepped face: a wall of great weathered blocks, paving on top and a parapet (x = length, y = rise, z = depth; the face looks along +Z). Flag 0x1000: a gallery of arches along its foot. 0x2000: no parapet. 0x4000: meadow on top. 0x8000: the rough rock of the gorge."),
    p("dam_buttress", "Dam buttress", "📐", KETH, Snap::Free, false, [5.0, 60.0, 50.0],
        "A tall pier of a dam, its front leaning back as it rises (x = width, y = height, z = how far its foot runs out toward +Z)."),
    p("spillway", "Spillway", "🌊", KETH, Snap::Free, false, [16.0, 50.0, 60.0],
        "A chute of wet stone with white water running down it, from the gate at the top back to the foot at the front (x = width, y = height, z = run)."),
    p("dam_water", "Sheet of water", "≈", KETH, Snap::Free, false, [200.0, 3.0, 200.0],
        "Still deep water, its surface at the piece's height (x = length, y = depth, z = width). Flag 1: a river, flecked with foam. 2: the grey-green sea."),
    p("raft_farm", "Raft farm", "🌾", KETH, Snap::Free, false, [14.0, 0.4, 9.0],
        "A floating field: a raft of logs under soil, rows of crop, a fodder stack and mooring posts (x = length, y = how high it rides, z = width)."),
    p("valley_hill", "Green hill", "🌄", KETH, Snap::Free, false, [120.0, 20.0, 90.0],
        "A long green hill (x = length, y = height, z = width)."),
    p("dam_ramp", "Dam ramp", "↗", KETH, Snap::Free, false, [24.0, 12.0, 4.0],
        "A ramp for people and animals from one terrace up to the next, climbing toward +X between kerbs (x = length, y = rise, z = width)."),
    p("eaves_deck", "Rooftop street", "🌉", SECOND, Snap::Free, false, [44.0, 24.0, 12.0],
        "A stretch of street five floors up: dark boards on black iron arches and stone piers, railed along both edges (x = length, y = height of the walk, z = width). Flag 0x1000 / 0x2000: no railing along +Z / -Z. 0x4000: nothing under the deck. 0x8000: piers in a lane under the middle, brackets out to the edges. 0x10000: an open roof of lead. 0x20000: lanterns on the railing. 0x40000: a lattice girder under each edge."),
    p("eaves_pier", "Deck pier", "Π", SECOND, Snap::Free, false, [1.4, 25.0, 1.4],
        "A pier for a deck with none of its own: sooty stone, an iron column and four curved brackets (x = width, y = height to the deck's underside, z = depth)."),
    p("eaves_bridge", "Rooftop bridge", "⬌", SECOND, Snap::Free, false, [30.0, 5.0, 4.0],
        "A bridge from deck to deck on two iron arches; the origin is the middle of its walk (x = span, y = how far the arch drops at its ends, z = width). Flag 1: a glazed cabin on the middle. 0x1000 / 0x2000: no railing along +Z / -Z. 0x20000: lanterns."),
    p("glass_arcade", "Glass arcade", "🏪", SECOND, Snap::Free, false, [60.0, 13.0, 9.0],
        "The roof of a covered shopping street: iron columns, arched ribs and glass, gas lamps under the ridge (x = length, y = height of the ridge, z = width). Flag 1: the glass painted black. 2: a walk of boards along the ridge."),
    p("night_sail", "Night-sail", "⛵", SECOND, Snap::Free, false, [26.0, 13.0, 12.0],
        "Two old ships' masts and the great canvas spread between them to keep the sun off the roof street (x = mast to mast, y = the masts' height, z = the sail's width). Flag 1: furled for the night."),
    p("chimney_stack", "Chimney stack", "🏭", SECOND, Snap::Free, false, [1.6, 3.0, 0.8],
        "A stack of sooty brick with a corbelled cap and a row of clay pots (x = width, y = height, z = depth)."),
    p("cobbled_ground", "Cobbled ground", "▓", SECOND, Snap::Free, false, [40.0, 0.4, 40.0],
        "Paving, its top at the piece's height (x = length, y = thickness, z = width). Flag 1: pale flagstones. 2: the dark wet stone of a quay."),
    p("marble_terrace", "Marble terrace", "📶", TESSARA, Snap::Free, false, [40.0, 7.0, 14.0],
        "One step of a terraced hillside: a retaining wall of cream stone with pilasters, a cornice and the mosaic bands, paving on top and a balustrade (x = length, y = rise, z = depth; the face looks along +Z). Flag 0x2000: no balustrade. 0x4000: lawn on top. 0x8000: a pool on top. 0x10000: a hedge behind the balustrade. 0x20000: the pool spills down the face."),
    p("river_cascade", "River cascade", "🌊", TESSARA, Snap::Free, false, [50.0, 8.0, 14.0],
        "A fall of the river over ledges of pale rock, with white water and a boil at each foot (x = width, y = drop, z = run; the foot is at the origin and the water runs toward +Z)."),
    p("colonnade", "Colonnade", "🏯", TESSARA, Snap::Free, false, [24.0, 6.0, 5.0],
        "A stoa: two steps, marble columns front and back, beams and a flat roof (x = length, y = height, z = depth). Flag 1: a louvred roof of timber slats. 2: a strip of warm light under the front beam. 4: a wall with doors along the back."),
    p("sun_canopy", "Sun canopy", "⛱", TESSARA, Snap::Free, false, [12.0, 7.0, 10.0],
        "A tilting market sail: four bronze masts, cream canvas and stays (x = length, y = height of the high edge, z = width)."),
    p("tram_track", "Tram track", "➖", TESSARA, Snap::Free, false, [40.0, 0.2, 3.0],
        "The bed a tram runs on: pale slabs, two bronze rails and the amber route between them (x = length, y = thickness, z = width)."),
    p("mosaic_wall", "Mosaic wall", "▓", TESSARA, Snap::Free, false, [20.0, 3.2, 0.5],
        "A wall of cream stone with a coping, piers and the mosaic bands on both faces (x = length, y = height, z = thickness). Flag 1: the sealed black tile of the Closed Kilns."),
    p("landing_pad", "Landing pad", "◎", TESSARA, Snap::Free, false, [7.0, 0.3, 7.0],
        "Where a skiff or a cargo drone sets down: a round plate of white tile with a bronze rim and amber lights (x = diameter, y = height)."),
    p("vine_rows", "Vine rows", "🌱", TESSARA, Snap::Free, false, [20.0, 1.3, 8.0],
        "A bed of the Living Terraces: dark soil and rows of vine along its length, with the green band of tile that feeds them (x = length, y = height of the crop, z = width)."),
    p("arch_bridge", "Arched bridge", "🌉", TESSARA, Snap::Free, false, [44.0, 8.0, 6.0],
        "A bridge of pale stone on round arches, with parapets and the mosaic bands, that carries a tram over the river (x = span, y = height of the deck over the water, z = width). The origin is the middle of the deck's top."),
    p("pale_ground", "Pale paving", "⬛", TESSARA, Snap::Free, false, [40.0, 0.4, 40.0],
        "The city's paving, its top at the piece's height (x = length, y = thickness, z = width). Flag 1: a court of terracotta tile. 0x4000: lawn."),
];

pub fn find(key: &str) -> Option<&'static PieceInfo> {
    CATALOG.iter().find(|p| p.key == key)
}

/// Whether a piece runs from one point to another (a bridge, a walk on piles, a ferry on its
/// rope, a gangway, a catwalk, a roof plank, a rope line, a gutter, a palisade): the build tool draws these with
/// two clicks, as long as the gap between them ([`span_size`]).
pub fn spans(key: &str) -> bool {
    matches!(
        key,
        "rope_bridge"
            | "gangway"
            | "pile_bridge"
            | "pile_walk"
            | "quay_piles"
            | "ferry"
            | "catwalk"
            | "roof_plank"
            | "line"
            | "stone_bridge"
            | "rain_gutter"
            | "palisade"
    )
}

/// The shortest a spanning piece is drawn, meters (a ferry needs room for its punt).
pub fn span_min(key: &str) -> f32 {
    if key == "ferry" { 7.0 } else { 1.5 }
}

/// A spanning piece's size at `len` meters ([`spans`]): a longer rope bridge sags more and a
/// longer pile bridge humps higher, the rest keep their own width and height. A rope line's
/// and a roof plank's third number is how much higher its far end is (`rise`); the others
/// lie level.
pub fn span_size(key: &str, len: f32, rise: f32) -> [f32; 3] {
    let own = find(key).map_or([len, 0.0, 0.0], |p| p.size);
    match key {
        "rope_bridge" => [len, 0.2 + len * 0.03, own[2].max(1.5)],
        "pile_bridge" => [len, (0.5 + len * 0.055).min(1.9), own[2]],
        // A slack line hangs a twentieth of its length; one that climbs is hauled tighter.
        "line" => [len, (len * 0.05).clamp(0.1, 1.2), rise],
        "roof_plank" => [len, own[1], rise],
        _ => [len, own[1], own[2]],
    }
}

/// The kinds a piece comes in, each with the flags that build it (a rope line is a tightrope,
/// a washing line, a string of lanterns or a zip line). Empty for a piece of one kind.
pub fn kinds(key: &str) -> &'static [(&'static str, u32)] {
    match key {
        "long_gallery" => &[
            ("Open to the sky", 0),
            ("With a roof", 1),
            ("With a roof and a door", 1 | (2 << 8)),
            ("For a stair on the left", 2),
            ("For a stair on the right", 4),
        ],
        "outside_stair" => &[("Up to the right", 0), ("Up to the left", 1)],
        "line" => &[
            ("Tightrope", 0),
            ("Washing line", 1),
            ("Lantern string", 2),
            ("Zip line", 3),
        ],
        "catwalk" | "pile_walk" => &[
            ("Rail on one side", 0),
            ("No rail", 1),
            ("Rails on both sides", 2),
        ],
        "gallery" => &[("Railed", 0), ("No rail", 1)],
        "rope_bridge" | "pile_bridge" => &[("Plain", 0), ("With lanterns", 1)],
        "scum" => &[("Duckweed", 0), ("Foam", 1), ("Oil slick", 2)],
        "mast" => &[("Stayed", 0), ("No stays", 1)],
        "crane" => &[("Empty hook", 0), ("Loaded", 1)],
        "quay_piles" => &[("Plain", 0), ("With a lantern", 1)],
        "raft" => &[("Weathered", 0), ("New deck", 32)],
        "shop_sign" => &[("Plain", 0), ("With a lantern", 1)],
        "rain_barrel" => &[("Open", 0), ("With a lid", 1)],
        "barrel" | "crate" => &[("Oak", 0), ("Grey with weather", 1)],
        "garden_bed" => &[("Plain", 0), ("With a seat", 1)],
        "tree_tub" => &[("Plain", 0), ("With a bench", 1)],
        "hedge" => &[("Box", 0), ("Hawthorn", 1)],
        "tent" => &[("Closed", 0), ("Open", 1)],
        "pavilion" => &[("One colour", 0), ("Striped", 1)],
        "campfire" => &[("With a kettle", 0), ("Bare", 1)],
        "palisade" => &[("Stakes", 0), ("With a gate", 1)],
        "gravestone" => &[("Headstone", 0), ("Cross", 1), ("Slab", 2), ("Wooden", 3)],
        "market_tent" => &[("With goods", 0), ("Bare", 1)],
        "hide_frame" => &[("Hides", 0), ("With the beast", 1)],
        "slipway" => &[("Empty", 0), ("With a hull", 1)],
        "mill_sails" => &[("Turning", 0), ("Furled", 1)],
        "mill_race" => &[("Between arches", 0), ("Open", 1)],
        "rain_chain" => &[("Over a barrel", 0), ("With a bowl", 1)],
        "umbrella" => &[("Drying", 0), ("Up", 1), ("Shut, in a jar", 2)],
        "timber_stack" => &[("Stack", 0), ("With a sawhorse", 1)],
        "boat_lamp" => &[("Paper lantern", 0), ("Storm lantern", 1)],
        "fishing_boat" | "barge" => &[("With her mast up", 0), ("Mast down", 1)],
        "roof_plank" => &[
            ("Plank", 0),
            ("With a hand rope", 1),
            ("Roofer's ladder", 2),
            ("With a lantern", 4),
            ("With a hand rope and a lantern", 5),
            // (`layers::rope_step(1.0)`: legs a meter long.)
            ("Rope step on legs", 8 | (10 << 8)),
        ],
        "zip_gate" => &[
            ("Plain", 0),
            ("With a lantern", 1),
            // (`layers::gate_legs(1.0)`: its posts go a meter down past the board.)
            ("On legs, with a lantern", 1 | (10 << 8)),
        ],
        "tower" | "gatehouse" => &[("Battlements", 0), ("Spires", 1)],
        _ => &[],
    }
}

#[cfg(test)]
mod span_tests {
    use super::*;

    #[test]
    fn spanning_pieces_are_in_the_catalog_and_take_a_length() {
        for p in CATALOG.iter().filter(|p| spans(p.key)) {
            assert_eq!(p.snap, Snap::Free, "{}", p.key);
            let size = span_size(p.key, 17.0, 0.0);
            assert_eq!(size[0], 17.0, "{}", p.key);
            assert!(span_min(p.key) >= 1.5);
        }
        assert_eq!(CATALOG.iter().filter(|p| spans(p.key)).count(), 12);
        // A rope line and a roof plank climb; a bridge lies level whatever it is told.
        assert_eq!(span_size("line", 10.0, 2.5)[2], 2.5);
        assert_eq!(span_size("roof_plank", 4.0, -1.5)[2], -1.5);
        assert_eq!(
            span_size("pile_walk", 10.0, 2.5)[2],
            find("pile_walk").unwrap().size[2]
        );
    }

    #[test]
    fn kinds_name_pieces_of_the_catalog() {
        for p in CATALOG.iter() {
            let kinds = kinds(p.key);
            if let Some(first) = kinds.first() {
                assert_eq!(first.1, 0, "{}: the first kind is the plain one", p.key);
            }
        }
        assert_eq!(kinds("line").len(), 4);
        assert!(kinds("wall").is_empty());
    }
}
