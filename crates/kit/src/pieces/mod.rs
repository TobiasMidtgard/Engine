//! The detailed pieces. Each builder lays its piece in the piece's own frame (see the crate
//! docs for the grid and each module for its origin).

pub mod aloft;
pub mod arena;
pub mod basin;
pub mod boats;
pub mod camp;
pub mod castle;
pub mod church;
pub mod crossings;
pub mod crown;
pub mod dam;
pub mod doorway;
pub mod eaves;
pub mod fields;
pub mod footing;
pub mod gallery;
pub mod garden;
pub mod hall;
pub mod home;
pub mod hung;
pub mod landmarks;
pub mod layers;
pub mod mill;
pub mod props;
pub mod quarry;
pub mod rain;
pub mod roofs;
pub mod shed;
pub mod square;
pub mod stonework;
pub mod street;
pub mod sump;
pub mod tessara;
pub mod walls;
pub mod water;
pub mod yard;

use crate::KitPiece;
use crate::build::Builder;

/// Build `p`. (A key nobody knows, from a newer scene perhaps, builds nothing.)
pub fn build(p: &KitPiece, b: &mut Builder) {
    match p.piece.as_str() {
        "house" => crate::house::stand_in(p, b),
        "floor" => walls::floor(p, b),
        k if walls::is_wall(k) => walls::wall(p, b),
        "corner" => walls::corner(p, b),
        "footing" => footing::footing(p, b),
        "door_steps" => footing::door_steps(p, b),
        "roof" => roofs::roof(p, b),
        "gable" => roofs::gable(p, b),
        "chimney" => roofs::chimney(p, b),
        "dormer" => roofs::dormer(p, b),
        "cone" => roofs::cone(p, b),
        "porch" => roofs::porch(p, b),
        "curtain" => castle::curtain(p, b),
        "tower" => castle::tower(p, b),
        "gatehouse" => castle::gatehouse(p, b),
        "battlement" => castle::battlement(p, b),
        "stairs" => home::stairs(p, b),
        "bed" => home::bed(p, b),
        "chair" => home::chair(p, b),
        "bench" => home::bench(p, b),
        "table" => home::table(p, b),
        "hearth" => home::hearth(p, b),
        "workbench" => home::workbench(p, b),
        "anvil" => home::anvil(p, b),
        "counter" => home::counter(p, b),
        "stall" => square::stall(p, b),
        "wares" => square::wares(p, b),
        "wall_things" => hung::wall_things(p, b),
        "roof_things" => aloft::roof_things(p, b),
        "long_gallery" => gallery::long_gallery(p, b),
        "outside_stair" => gallery::outside_stair(p, b),
        "barrel" => square::barrel(p, b),
        "crate" => square::crate_box(p, b),
        "lamp" => square::lamp(p, b),
        "fountain" => square::fountain(p, b),
        "altar" => square::altar(p, b),
        "signpost" => square::signpost(p, b),
        "brazier" => square::brazier(p, b),
        "plot" => square::plot(p, b),
        "shelf" => hall::shelf(p, b),
        "dresser" => hall::dresser(p, b),
        "bookcase" => hall::bookcase(p, b),
        "chest" => hall::chest(p, b),
        "rug" => hall::rug(p, b),
        "chandelier" => hall::chandelier(p, b),
        "candle_stand" => hall::candle_stand(p, b),
        "banner" => hall::banner(p, b),
        "arms_rack" => hall::arms_rack(p, b),
        "throne" => hall::throne(p, b),
        "well" => props::well(p, b),
        "fence" => props::fence(p, b),
        "cart" => props::cart(p, b),
        "hay" => yard::hay(p, b),
        "jetty" => yard::jetty(p, b),
        "paving" => yard::paving(p, b),
        "pond" => yard::pond(p, b),
        "bridge" => yard::bridge(p, b),
        "woodpile" => props::woodpile(p, b),
        "lean_to" => shed::lean_to(p, b),
        "plinth" => props::plinth(p, b),
        "raft" => water::raft(p, b),
        "rope_bridge" => water::rope_bridge(p, b),
        "gangway" => water::gangway(p, b),
        "anchor" => water::anchor(p, b),
        "water_tower" => water::water_tower(p, b),
        "tank" => water::tank(p, b),
        "awning" => water::awning(p, b),
        "lantern" => water::lantern(p, b),
        "boat_lamp" => water::boat_lamp(p, b),
        "skiff" => water::skiff(p, b),
        "fishing_boat" => boats::fishing_boat(p, b),
        "barge" => boats::barge(p, b),
        "houseboat" => boats::houseboat(p, b),
        "market_boat" => boats::market_boat(p, b),
        "rowing_boat" => boats::rowing_boat(p, b),
        "pile_bridge" => crossings::pile_bridge(p, b),
        "pile_walk" => crossings::pile_walk(p, b),
        "quay_piles" => crossings::quay_piles(p, b),
        "ferry" => crossings::ferry(p, b),
        "punt" => crossings::punt(p, b),
        "scum" => sump::scum(p, b),
        "outfall" => sump::outfall(p, b),
        "tan_pits" => sump::tan_pits(p, b),
        "flume" => sump::flume(p, b),
        "door_pots" => doorway::door_pots(p, b),
        "shop_goods" => doorway::shop_goods(p, b),
        "stoop" => street::stoop(p, b),
        "wash_tub" => street::wash_tub(p, b),
        "eel_pots" => street::eel_pots(p, b),
        "net_rack" => street::net_rack(p, b),
        "timber_stack" => street::timber_stack(p, b),
        "cook_stand" => street::cook_stand(p, b),
        "shop_sign" => street::shop_sign(p, b),
        "rain_gutter" => rain::rain_gutter(p, b),
        "rain_chain" => rain::rain_chain(p, b),
        "rain_barrel" => rain::rain_barrel(p, b),
        "umbrella" => rain::umbrella(p, b),
        "garden_bed" => garden::garden_bed(p, b),
        "tree_tub" => garden::tree_tub(p, b),
        "flower_border" => garden::flower_border(p, b),
        "hedge" => garden::hedge(p, b),
        "tent" => camp::tent(p, b),
        "pavilion" => camp::pavilion(p, b),
        "campfire" => camp::campfire(p, b),
        "log_seat" => camp::log_seat(p, b),
        "palisade" => camp::palisade(p, b),
        "watch_tower" => camp::watch_tower(p, b),
        "gravestone" => church::gravestone(p, b),
        "high_cross" => church::high_cross(p, b),
        "cloister" => church::cloister(p, b),
        "market_tent" => landmarks::market_tent(p, b),
        "hide_frame" => landmarks::hide_frame(p, b),
        "slipway" => landmarks::slipway(p, b),
        "windmill" => mill::windmill(p, b),
        "mill_sails" => mill::mill_sails(p, b),
        "water_wheel" => mill::water_wheel(p, b),
        "mill_race" => mill::mill_race(p, b),
        "lighthouse" => mill::lighthouse(p, b),
        "beacon" => mill::beacon(p, b),
        "hall_sign" => landmarks::hall_sign(p, b),
        "catwalk" => layers::catwalk(p, b),
        "gallery" => layers::gallery(p, b),
        "scaffold" => layers::scaffold(p, b),
        "mast" => layers::mast(p, b),
        "line" => layers::line(p, b),
        "ladder" => layers::ladder(p, b),
        "roof_plank" => layers::roof_plank(p, b),
        "zip_gate" => layers::zip_gate(p, b),
        "net" => layers::net(p, b),
        "pile" => layers::pile(p, b),
        "crane" => layers::crane(p, b),
        "terrace" => arena::terrace(p, b),
        "ring_stair" => arena::ring_stair(p, b),
        "floor_quadrant" => arena::floor_quadrant(p, b),
        "round_stage" => arena::round_stage(p, b),
        "ward_wall" => arena::ward_wall(p, b),
        "stone_bridge" => arena::stone_bridge(p, b),
        "bowl_wall" => arena::bowl_wall(p, b),
        "arena_banner" => arena::arena_banner(p, b),
        "mud_terrace" => basin::mud_terrace(p, b),
        "sail_baffle" => basin::sail_baffle(p, b),
        "wind_wall" => basin::wind_wall(p, b),
        "tiled_pool" => basin::tiled_pool(p, b),
        "shade_cloth" => basin::shade_cloth(p, b),
        "dune" => basin::dune(p, b),
        "sand_road" => basin::sand_road(p, b),
        "mud_stair" => basin::mud_stair(p, b),
        "quarry_bench" => quarry::quarry_bench(p, b),
        "quarry_stair" => quarry::quarry_stair(p, b),
        "spoil_heap" => quarry::spoil_heap(p, b),
        "proving_floor" => quarry::proving_floor(p, b),
        "ward_arc" => quarry::ward_arc(p, b),
        "crown_tier" => crown::crown_tier(p, b),
        "crown_stair" => crown::crown_stair(p, b),
        "crown_rib" => crown::crown_rib(p, b),
        "crown_hub" => crown::crown_hub(p, b),
        "spring_pit" => crown::spring_pit(p, b),
        "dam_step" => dam::dam_step(p, b),
        "dam_buttress" => dam::dam_buttress(p, b),
        "spillway" => dam::spillway(p, b),
        "dam_water" => dam::dam_water(p, b),
        "raft_farm" => dam::raft_farm(p, b),
        "valley_hill" => dam::valley_hill(p, b),
        "dam_ramp" => dam::dam_ramp(p, b),
        "eaves_deck" => eaves::eaves_deck(p, b),
        "eaves_pier" => eaves::eaves_pier(p, b),
        "eaves_bridge" => eaves::eaves_bridge(p, b),
        "glass_arcade" => eaves::glass_arcade(p, b),
        "night_sail" => eaves::night_sail(p, b),
        "chimney_stack" => eaves::chimney_stack(p, b),
        "cobbled_ground" => eaves::cobbled_ground(p, b),
        "marble_terrace" => tessara::marble_terrace(p, b),
        "river_cascade" => tessara::river_cascade(p, b),
        "colonnade" => tessara::colonnade(p, b),
        "sun_canopy" => tessara::sun_canopy(p, b),
        "tram_track" => tessara::tram_track(p, b),
        "mosaic_wall" => tessara::mosaic_wall(p, b),
        "landing_pad" => tessara::landing_pad(p, b),
        "field" => fields::field(p, b),
        "vine_rows" => tessara::vine_rows(p, b),
        "pale_ground" => tessara::pale_ground(p, b),
        "arch_bridge" => tessara::arch_bridge(p, b),
        _ => {}
    }
}
