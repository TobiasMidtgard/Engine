//! The toll book (Round 60, research §65). A medieval market asked who warranted what a
//! stranger sold: Edgar's laws had a buyer name the witnesses of every bargain, a man found
//! with stolen goods "vouched to warranty" (named the one who sold them to him, who had to come
//! and answer in turn), and the horse fairs' toll books (1555, 1589) wrote buyer, seller and
//! the goods, and made the seller bring a voucher who knew them unless the toll-gatherer did.
//! So nobody at the Valley's market will buy a stranger's goods through the steward's book
//! until someone warrants them:
//!
//! * **Known.** Born here, received at the reeve's court, or known to the steward (regard
//!   Known and up): the steward writes the sale and the buyer pays the full price.
//! * **Vouched.** Somebody who knows the player warrants the goods: the house that answers
//!   for a stranger ([`crate::stranger`]), whoever said so today (`<<toll_vouch>>`), or
//!   anyone who knows them standing by at the steward's table.
//! * **Unwarranted.** Refused. Tobb Lowe, who asks nothing, buys anything at a third
//!   ([`BookDef::fence_cut`]) and sells it on at the next market under the fence's own name,
//!   so the book shows the fence as its seller.
//!
//! Goods later found stolen are vouched back along the book: the steward reads who sold them
//! and who warranted the sale, and a fence named as seller names whoever sold to them (the
//! player too). What the player sold through the book that was stolen is traced by its owner
//! the next day, and the word goes round. The reeve can hold a seller the book names for the
//! court ([`crate::case::open_by_charge`], "receiving"), and a quest can lay a witness's charge
//! the same way (the lamplighter's night).
//!
//! The places files' `warrant`: each market's book (`market` a fair.rs market id, its
//! `keeper`, the `fence` and their cut, and the `goods` the book prices: item, words, price,
//! who buys). The lines are in `toll.yarn` (STAND-IN). Facts (`<item>` the item id):
//! `warrant_sold_<item>`, `warrant_refused_<item>`, `warrant_fenced_<item>`,
//! `warrant_traced_<item>`, `warrant_seller_<item>` (who the book names), and
//! `warrant_charged_<item>`. Save key "warrant".

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::RegardTier;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::case::{PLAYER, flat, has_api, name_of, place_at, set_fact};
use crate::fair::{alive, give, where_is};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const TOLL_FILE: &str = "dialogue/shared/toll";
/// Anyone who knows the player this near them at the steward's table warrants their goods.
pub const VOUCH_M: f64 = 6.0;
/// A voucher's word holds for the rest of the market day (game hours).
pub const VOUCH_H: f64 = 12.0;
/// What the player sold through the book that was stolen is traced by its owner this long
/// after (game hours).
pub const TRACE_H: f64 = 24.0;
const KEEP: usize = 24;

// ------------------------------------------------------------------------- the places files

/// Goods the book prices: who buys them at the market, and for how much; and who comes
/// asking after them (`asked`, `asked_h` game hours after a sale: the book is read back for
/// them, a fence's seller named).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GoodsDef {
    pub item: String,
    pub words: String,
    pub price: u64,
    pub buyer: String,
    pub asked: String,
    pub asked_h: f64,
}

/// A market's toll book: the market (fair.rs's id), who keeps it, the fence who buys what it
/// won't write (and the share of the price they give: a third is 3), and the goods.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BookDef {
    pub market: String,
    pub keeper: String,
    pub fence: String,
    pub fence_cut: u64,
    pub goods: Vec<GoodsDef>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WarrantDefs {
    pub books: Vec<BookDef>,
}

impl WarrantDefs {
    pub fn is_empty(&self) -> bool {
        self.books.is_empty()
    }

    pub fn extend(&mut self, o: WarrantDefs) {
        self.books.extend(o.books);
    }

    /// The book of `market` (any book for "").
    pub fn book(&self, market: &str) -> Option<&BookDef> {
        self.books
            .iter()
            .find(|b| b.market == market)
            .or_else(|| self.books.first().filter(|_| market.is_empty()))
    }

    pub fn kept_by(&self, who: &str) -> Option<&BookDef> {
        self.books.iter().find(|b| b.keeper == who)
    }

    pub fn fenced_by(&self, who: &str) -> Option<&BookDef> {
        self.books.iter().find(|b| b.fence == who)
    }

    /// The goods of any book for an item.
    pub fn goods(&self, item: &str) -> Option<&GoodsDef> {
        self.books
            .iter()
            .flat_map(|b| b.goods.iter())
            .find(|g| g.item == item)
    }
}

fn defs(world: &World) -> WarrantDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.warrant.clone())
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------ the state

/// A line of the toll book.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: u32,
    /// When it was written (game hours).
    pub day_h: f64,
    pub market: String,
    pub seller: String,
    pub buyer: String,
    pub item: String,
    pub words: String,
    pub count: u32,
    pub price: u64,
    /// Who warranted it ("" the steward knew the seller), and how: known, vouched.
    pub voucher: String,
    pub how: String,
    /// Whose it was, if stolen.
    pub stolen_from: String,
    /// The seller is the fence, who bought it of this one.
    pub fenced_from: String,
    /// Vouched back along the book: who it names (the last seller), and the charge laid.
    pub traced: bool,
    pub named: String,
    pub charged: String,
}

/// Something the fence bought of the player, to be sold on at the next market.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fenced {
    pub item: String,
    pub words: String,
    pub count: u32,
    pub h: f64,
    pub market: String,
    pub stolen_from: String,
    pub sold_on: bool,
}

/// Someone who said they'd warrant the player's goods, till when.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voucher {
    pub who: String,
    pub until_h: f64,
}

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Warrant {
    pub entries: Vec<Entry>,
    pub fenced: Vec<Fenced>,
    pub vouchers: Vec<Voucher>,
    /// The last sale refused: its goods and why.
    pub refused: String,
    /// The last entry traced (its id; 0 none).
    pub last_traced: u32,
    pub next_id: u32,
    pub notes: Vec<String>,
    /// Nothing traced or sold on by itself (the editor's shots trace through the API).
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Warrant {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    fn write(&mut self, mut e: Entry) -> u32 {
        self.next_id += 1;
        e.id = self.next_id;
        let id = e.id;
        self.entries.push(e);
        self.version += 1;
        id
    }

    /// The newest entry of an item (any for "").
    pub fn last_of(&self, item: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .rev()
            .find(|e| item.is_empty() || e.item == item)
    }
}

// ----------------------------------------------------------------------------- the helpers

fn fact(world: &World, name: &str) -> Option<Json> {
    world
        .get_resource::<crate::story::StoryFacts>()
        .and_then(|f| f.values.get(name).cloned())
}

fn quest_event(world: &mut World, kind: &str, actor: &str, data: Json) {
    let now = game_hours(world);
    crate::quest_world::push_event(
        world,
        crate::quest_world::StoryEvent {
            kind: kind.into(),
            actor: actor.into(),
            target: PLAYER.into(),
            data,
            at: now,
            ..Default::default()
        },
    );
}

fn regard(world: &mut World, who: &str) -> RegardTier {
    crate::story::named(world, who)
        .and_then(|e| crate::standing::regard_of(world, e))
        .map(|r| r.tier)
        .unwrap_or_default()
}

fn grudge(world: &World, who: &str) -> bool {
    crate::case::grudges_of(world, who)
        .iter()
        .any(|g| g.against == PLAYER || g.against == "player")
}

/// An item's words: the book's, else its id in words.
fn words_of(world: &World, item: &str) -> String {
    defs(world)
        .goods(item)
        .map(|g| g.words.clone())
        .filter(|w| !w.is_empty())
        .unwrap_or_else(|| item.replace('_', " "))
}

/// What the player carries: (item, count, stolen from, worth in chits each). From the RPG's
/// sheet; without one, the book's goods the facts say they have (`has_<item>`).
fn carried(world: &mut World) -> Vec<(String, u32, String, u64)> {
    if has_api(world, "rpg.describe")
        && let Ok(sheet) = call_api(world, "rpg.describe", json!({}))
        && let Some(stacks) = sheet["belongings"]["stacks"].as_array()
    {
        return stacks
            .iter()
            .filter_map(|s| {
                let item = s["item"].as_str()?.to_string();
                let count = s["count"].as_u64().unwrap_or(1) as u32;
                let value = s["value_chits"].as_u64().unwrap_or(0) / u64::from(count.max(1));
                Some((
                    item,
                    count,
                    s["stolen_from"].as_str().unwrap_or_default().to_string(),
                    value,
                ))
            })
            .collect();
    }
    defs(world)
        .books
        .iter()
        .flat_map(|b| b.goods.iter())
        .filter(|g| {
            fact(world, &format!("has_{}", g.item))
                .is_some_and(|v| v == json!(true) || v.as_f64().is_some_and(|n| n > 0.0))
        })
        .map(|g| (g.item.clone(), 1, String::new(), g.price))
        .collect()
}

/// The first of a book's goods the player carries (its id).
pub fn goods_carried(world: &mut World) -> Option<String> {
    let d = defs(world);
    let have = carried(world);
    d.books
        .iter()
        .flat_map(|b| b.goods.iter())
        .find(|g| have.iter().any(|(i, n, ..)| *i == g.item && *n > 0))
        .map(|g| g.item.clone())
}

/// Whether the steward of `book` knows the player: born here, received at the reeve's court,
/// or known to them.
fn known(world: &mut World, book: &BookDef) -> bool {
    let stranger = world
        .get_resource::<crate::stranger::Strangers>()
        .is_some_and(|s| s.stranger && !s.received);
    !stranger || regard(world, &book.keeper) >= RegardTier::Known
}

/// Who'd warrant the player's goods at `book` now, and how: ("", "known") the steward knows
/// them; (who, "vouched") their host first, then who said so today, then anyone who knows
/// them standing by; ("", "") nobody.
pub fn voucher_for(world: &mut World, book: &BookDef) -> (String, String) {
    if known(world, book) {
        return (String::new(), "known".into());
    }
    let host = crate::stranger::host_of_player(world);
    if !host.is_empty() && alive(world, &host) {
        return (host, "vouched".into());
    }
    let now = game_hours(world);
    let vouchers: Vec<String> = world
        .resource::<Warrant>()
        .vouchers
        .iter()
        .filter(|v| v.until_h > now)
        .map(|v| v.who.clone())
        .collect();
    for v in vouchers {
        if alive(world, &v) {
            return (v, "vouched".into());
        }
    }
    // Anyone who knows them standing by.
    if let Some(at) = player(world).and_then(|e| pos_of(world, e)) {
        let folk = crate::fair::near(world, at, VOUCH_M, &[book.keeper.as_str(), &book.fence]);
        for who in folk {
            if !grudge(world, &who) && regard(world, &who) >= RegardTier::Known {
                return (who, "vouched".into());
            }
        }
    }
    (String::new(), String::new())
}

/// Why `who` won't warrant the player's goods ("" they will): known (no need: the steward
/// knows them), keeper / fence (it's their book, or their trade), stranger (they don't know
/// the player), grudge, vouching (they already do).
pub fn warrant_why(world: &mut World, who: &str) -> String {
    let d = defs(world);
    if d.kept_by(who).is_some() {
        return "keeper".into();
    }
    if d.fenced_by(who).is_some() {
        return "fence".into();
    }
    if d.book("").is_some_and(|b| {
        let b = b.clone();
        known(world, &b)
    }) {
        return "known".into();
    }
    let now = game_hours(world);
    if world
        .resource::<Warrant>()
        .vouchers
        .iter()
        .any(|v| v.who == who && v.until_h > now)
    {
        return "vouching".into();
    }
    if grudge(world, who) {
        return "grudge".into();
    }
    if regard(world, who) < RegardTier::Known {
        return "stranger".into();
    }
    String::new()
}

// ------------------------------------------------------------------------------- the sales

/// The player sells `item` through the steward's book: the entry's id, or why not
/// ("unwarranted" nobody warrants it).
pub fn sell(world: &mut World, item: &str, market: &str) -> Result<u32, String> {
    let d = defs(world);
    let book = d
        .book(market)
        .cloned()
        .ok_or("There's no toll book here.")?;
    let item = if item.is_empty() {
        goods_carried(world).ok_or("You've nothing the book prices.")?
    } else {
        item.to_string()
    };
    let have = carried(world);
    let Some((_, count, stolen_from, worth)) = have.into_iter().find(|(i, ..)| *i == item) else {
        return Err(format!("You've no {}.", words_of(world, &item)));
    };
    let words = words_of(world, &item);
    let (voucher, how) = voucher_for(world, &book);
    if how.is_empty() {
        {
            let mut w = world.resource_mut::<Warrant>();
            w.refused = item.clone();
            w.note(format!(
                "the steward wouldn't write {words}: nobody warrants it"
            ));
        }
        set_fact(world, &format!("warrant_refused_{item}"), json!(true));
        quest_event(
            world,
            "warrant_refused",
            &book.keeper,
            json!({"item": item}),
        );
        return Err("unwarranted".into());
    }
    let goods = book.goods.iter().find(|g| g.item == item).cloned();
    let price = goods.as_ref().map_or(worth.max(1), |g| g.price);
    let buyer = goods
        .as_ref()
        .map(|g| g.buyer.clone())
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| book.keeper.clone());
    let count = count.max(1);
    if has_api(world, "rpg.take") {
        let _ = call_api(world, "rpg.take", json!({"item": item, "count": count}));
    }
    give(world, price * u64::from(count));
    let now = game_hours(world);
    let id = {
        let mut w = world.resource_mut::<Warrant>();
        let id = w.write(Entry {
            day_h: now,
            market: book.market.clone(),
            seller: PLAYER.into(),
            buyer: buyer.clone(),
            item: item.clone(),
            words: words.clone(),
            count,
            price,
            voucher: voucher.clone(),
            how: how.clone(),
            stolen_from: stolen_from.clone(),
            ..Default::default()
        });
        w.refused.clear();
        w.note(if voucher.is_empty() {
            format!("sold {words} to {buyer} through the book: the steward knows you")
        } else {
            format!("sold {words} to {buyer} through the book, {voucher} warranting it")
        });
        id
    };
    set_fact(world, &format!("warrant_sold_{item}"), json!(true));
    quest_event(
        world,
        "warrant_sold",
        &book.keeper,
        json!({"item": item, "how": how, "voucher": voucher, "buyer": buyer,
               "stolen": !stolen_from.is_empty()}),
    );
    Ok(id)
}

/// The fence buys `item` of the player at their cut: the chits given.
pub fn fence(world: &mut World, who: &str, item: &str) -> Result<u64, String> {
    let d = defs(world);
    let book = d
        .fenced_by(who)
        .or_else(|| d.book("").filter(|_| who.is_empty()))
        .cloned()
        .ok_or_else(|| format!("{who} doesn't buy what the book won't."))?;
    let item = if item.is_empty() {
        goods_carried(world).ok_or("You've nothing to sell.")?
    } else {
        item.to_string()
    };
    let have = carried(world);
    let Some((_, count, stolen_from, worth)) = have.into_iter().find(|(i, ..)| *i == item) else {
        return Err(format!("You've no {}.", words_of(world, &item)));
    };
    let words = words_of(world, &item);
    let price = book
        .goods
        .iter()
        .find(|g| g.item == item)
        .map_or(worth.max(1), |g| g.price);
    let paid = (price / book.fence_cut.max(1)).max(1) * u64::from(count.max(1));
    if has_api(world, "rpg.take") {
        let _ = call_api(
            world,
            "rpg.take",
            json!({"item": item, "count": count.max(1)}),
        );
    }
    give(world, paid);
    let now = game_hours(world);
    {
        let mut w = world.resource_mut::<Warrant>();
        w.fenced.push(Fenced {
            item: item.clone(),
            words: words.clone(),
            count: count.max(1),
            h: now,
            market: book.market.clone(),
            stolen_from,
            sold_on: false,
        });
        w.refused.clear();
        w.note(format!(
            "sold {words} to {} for {paid} chits, no questions",
            book.fence
        ));
    }
    set_fact(world, &format!("warrant_fenced_{item}"), json!(true));
    quest_event(
        world,
        "warrant_fenced",
        &book.fence,
        json!({"item": item, "paid": paid}),
    );
    Ok(paid)
}

/// The fence sells on what they bought at the next market's bell, under their own name.
fn sell_on_step(world: &mut World) {
    let now = game_hours(world);
    let w = world.resource::<Warrant>().clone();
    if w.quiet {
        return;
    }
    let fair = world
        .get_resource::<StoryWorld>()
        .map(|s| s.fair.clone())
        .unwrap_or_default();
    for (i, f) in w.fenced.iter().enumerate() {
        if f.sold_on {
            continue;
        }
        let bell = fair
            .markets
            .iter()
            .find(|m| m.id == f.market)
            .map_or(8.0, |m| m.bell);
        // The next bell after it was bought.
        let mut at = (f.h / 24.0).floor() * 24.0 + bell;
        if at <= f.h {
            at += 24.0;
        }
        if now < at {
            continue;
        }
        sell_on(world, i);
    }
}

fn sell_on(world: &mut World, i: usize) {
    let f = world.resource::<Warrant>().fenced[i].clone();
    let d = defs(world);
    let Some(book) = d.book(&f.market).cloned() else {
        return;
    };
    let goods = book.goods.iter().find(|g| g.item == f.item).cloned();
    let now = game_hours(world);
    let mut w = world.resource_mut::<Warrant>();
    w.fenced[i].sold_on = true;
    w.write(Entry {
        day_h: now,
        market: f.market.clone(),
        seller: book.fence.clone(),
        buyer: goods
            .as_ref()
            .map(|g| g.buyer.clone())
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| book.keeper.clone()),
        item: f.item.clone(),
        words: f.words.clone(),
        count: f.count,
        price: goods.map_or(1, |g| g.price),
        how: "known".into(),
        stolen_from: f.stolen_from.clone(),
        fenced_from: PLAYER.into(),
        ..Default::default()
    });
    w.note(format!("{} sold {} on at the market", book.fence, f.words));
}

// ----------------------------------------------------------------------------- the tracing

/// Vouched back along the book: the newest untraced entry of `item` (`asked_by` its owner, or
/// whoever asks): who the book names as its seller (a fence names who sold to them).
pub fn trace(world: &mut World, item: &str, asked_by: &str) -> Result<Entry, String> {
    let i = {
        let w = world.resource::<Warrant>();
        w.entries
            .iter()
            .rposition(|e| e.item == item && !e.traced)
            .or_else(|| w.entries.iter().rposition(|e| e.item == item))
            .ok_or_else(|| format!("There's no {} in the book.", item.replace('_', " ")))?
    };
    let e = world.resource::<Warrant>().entries[i].clone();
    if e.traced {
        return Ok(e);
    }
    let named = if e.fenced_from.is_empty() {
        e.seller.clone()
    } else {
        e.fenced_from.clone()
    };
    let e = {
        let mut w = world.resource_mut::<Warrant>();
        w.entries[i].traced = true;
        w.entries[i].named = named.clone();
        w.last_traced = w.entries[i].id;
        let words = e.words.clone();
        let line = match (e.fenced_from.is_empty(), named == PLAYER) {
            (true, true) => format!("the book names you as the seller of {words}"),
            (true, false) => format!("the book names {named} as the seller of {words}"),
            (false, true) => format!(
                "the book names {} as the seller of {words}; {} names you",
                e.seller, e.seller
            ),
            (false, false) => format!(
                "the book names {} as the seller of {words}; {} names {named}",
                e.seller, e.seller
            ),
        };
        w.note(line);
        w.entries[i].clone()
    };
    set_fact(world, &format!("warrant_traced_{item}"), json!(true));
    set_fact(
        world,
        &format!("warrant_seller_{item}"),
        json!(if named == PLAYER { "player" } else { &named }),
    );
    quest_event(
        world,
        "warrant_traced",
        if asked_by.is_empty() {
            &e.seller
        } else {
            asked_by
        },
        json!({"item": item, "seller": e.seller, "named": named, "voucher": e.voucher,
               "buyer": e.buyer, "fenced": !e.fenced_from.is_empty()}),
    );
    if named == PLAYER {
        named_player(world, &e);
    }
    Ok(e)
}

/// The book named the player: the word goes round (stolen goods sold, or sold to the fence)
/// and the house that warranted it is shamed.
fn named_player(world: &mut World, e: &Entry) {
    let place = market_place(world, &e.market);
    let (kind, holders) = if !e.stolen_from.is_empty() {
        ("receiving", vec![e.buyer.clone(), e.stolen_from.clone()])
    } else if !e.fenced_from.is_empty() {
        ("fenced", vec![e.seller.clone(), e.buyer.clone()])
    } else {
        return;
    };
    crate::rumour::court_word(
        world,
        format!("warrant_{}_{}", e.item, e.id),
        kind,
        PLAYER,
        &e.words,
        place,
        &holders,
    );
    if !e.stolen_from.is_empty() && !e.voucher.is_empty() {
        let _ = call_api(
            world,
            "story.stranger",
            json!({"act": "fault", "crime": "receiving"}),
        );
    }
}

fn market_place(world: &World, market: &str) -> String {
    world
        .get_resource::<StoryWorld>()
        .and_then(|s| {
            s.fair
                .markets
                .iter()
                .find(|m| m.id == market)
                .map(|m| m.place.clone())
        })
        .unwrap_or_default()
}

fn region_of(world: &World, place: &str) -> String {
    world
        .get_resource::<StoryWorld>()
        .and_then(|s| s.place(place).map(|p| p.region.clone()))
        .unwrap_or_default()
}

/// The owner traces what the player sold them through the book that was stolen; whoever the
/// goods' `asked` is comes asking after them.
fn trace_step(world: &mut World) {
    let now = game_hours(world);
    let w = world.resource::<Warrant>().clone();
    if w.quiet {
        return;
    }
    let d = defs(world);
    for e in &w.entries {
        let Some(g) = d.goods(&e.item).filter(|g| !g.asked.is_empty()) else {
            continue;
        };
        if e.traced || now < e.day_h + g.asked_h {
            continue;
        }
        let _ = trace(world, &e.item, &g.asked);
        return;
    }
    for e in &w.entries {
        if e.traced || e.seller != PLAYER || e.stolen_from.is_empty() || now < e.day_h + TRACE_H {
            continue;
        }
        if !alive(world, &e.stolen_from) {
            continue;
        }
        let _ = trace(world, &e.item, &e.stolen_from);
        break;
    }
}

/// The reeve holds the seller a traced entry names for the court (`by` whose word): the
/// case's id.
pub fn charge(world: &mut World, item: &str, by: &str) -> Result<String, String> {
    let i = {
        let w = world.resource::<Warrant>();
        if item.is_empty() {
            w.entries.iter().position(|e| e.id == w.last_traced)
        } else {
            w.entries.iter().rposition(|e| e.item == item && e.traced)
        }
        .ok_or("Find out who sold it first.")?
    };
    let item = world.resource::<Warrant>().entries[i].item.clone();
    let item = item.as_str();
    let e = world.resource::<Warrant>().entries[i].clone();
    if !e.charged.is_empty() {
        return Ok(e.charged);
    }
    if e.named == PLAYER {
        return Err("The book names you.".into());
    }
    let place = market_place(world, &e.market);
    let keeper = defs(world)
        .book(&e.market)
        .map(|b| b.keeper.clone())
        .unwrap_or_default();
    let id = crate::case::open_by_charge(
        world,
        crate::case::Charge {
            prefix: "receiving".into(),
            title: format!("{} sold at the market", capital(&e.words)),
            crime: "receiving".into(),
            what: e.words.clone(),
            victim: e.stolen_from.clone(),
            region: region_of(world, &place),
            place,
            when_h: e.day_h,
            named: e.named.clone(),
            did_it: true,
            by: if by.is_empty() {
                keeper
            } else {
                by.to_string()
            },
        },
    );
    {
        let mut w = world.resource_mut::<Warrant>();
        w.entries[i].charged = id.clone();
        w.note(format!(
            "{} held for the reeve's court for selling {}",
            e.named, e.words
        ));
    }
    set_fact(world, &format!("warrant_charged_{item}"), json!(true));
    quest_event(
        world,
        "warrant_charged",
        &e.named,
        json!({"item": item, "named": e.named, "case": id}),
    );
    Ok(id)
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

// ----------------------------------------------------------------------------------- step

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Warrant::default);
    if defs(world).is_empty() {
        return;
    }
    let now = game_hours(world);
    if world
        .resource::<Warrant>()
        .vouchers
        .iter()
        .any(|v| v.until_h <= now)
    {
        let mut w = world.resource_mut::<Warrant>();
        w.vouchers.retain(|v| v.until_h > now);
        w.version += 1;
    }
    sell_on_step(world);
    trace_step(world);
}

// ----------------------------------------------------------------------------- what's asked

pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Warrant::default);
    let Some(e) = owner else {
        return global(world, what);
    };
    let me = name_of(world, e);
    match what {
        "is_toll_keeper" => json!(defs(world).kept_by(&me).is_some()),
        "is_toll_fence" => json!(defs(world).fenced_by(&me).is_some()),
        "warrant_why" => json!(warrant_why(world, &me)),
        // What the book says the speaker bought (the newest; "" nothing).
        "toll_bought" => json!(
            world
                .resource::<Warrant>()
                .entries
                .iter()
                .rev()
                .find(|x| x.buyer == me)
                .map(|x| x.words.clone())
                .unwrap_or_default()
        ),
        _ => global(world, what),
    }
}

fn global(world: &mut World, what: &str) -> Json {
    let d = defs(world);
    let book = d.book("").cloned();
    let goods = goods_carried(world);
    // How many of them the player carries (what the book and the fence pay for).
    let count = goods.as_ref().map_or(0, |g| {
        carried(world)
            .iter()
            .find(|(i, ..)| i == g)
            .map_or(1, |c| u64::from(c.1.max(1)))
    });
    let each =
        |g: &Option<String>| -> u64 { g.as_ref().and_then(|i| d.goods(i)).map_or(0, |x| x.price) };
    let price = |g: &Option<String>| each(g) * count;
    match what {
        "toll_item" => json!(goods.unwrap_or_default()),
        "toll_goods" => json!(
            goods
                .as_ref()
                .map(|i| words_of(world, i))
                .unwrap_or_default()
        ),
        "toll_price" => json!(price(&goods)),
        "toll_fence_price" => {
            let cut = book.as_ref().map_or(3, |b| b.fence_cut.max(1));
            json!(if goods.is_some() {
                (each(&goods) / cut).max(1) * count
            } else {
                0
            })
        }
        "toll_buyer" => json!(
            goods
                .as_ref()
                .and_then(|i| d.goods(i))
                .map(|g| g.buyer.clone())
                .unwrap_or_default()
        ),
        "toll_fence" => json!(book.map(|b| b.fence).unwrap_or_default()),
        // How the player's goods would be warranted now: known, vouched, "" not at all.
        "warrant_how" => match book {
            Some(b) => json!(voucher_for(world, &b).1),
            None => json!(""),
        },
        "toll_voucher" => match book {
            Some(b) => json!(voucher_for(world, &b).0),
            None => json!(""),
        },
        "toll_refused" => json!(world.resource::<Warrant>().refused),
        "toll_entries" => json!(world.resource::<Warrant>().entries.len()),
        _ => {
            // The last entry traced: what, its seller, who the book names in the end, the
            // voucher, the buyer.
            let w = world.resource::<Warrant>();
            let t = w.entries.iter().find(|e| e.id == w.last_traced);
            let who = |s: &str| {
                if s == PLAYER {
                    "you".to_string()
                } else {
                    s.to_string()
                }
            };
            match what {
                "toll_traced" => json!(t.map(|e| e.words.clone()).unwrap_or_default()),
                "toll_seller" => json!(t.map(|e| who(&e.seller)).unwrap_or_default()),
                "toll_named" => json!(t.map(|e| who(&e.named)).unwrap_or_default()),
                "toll_traced_voucher" => json!(t.map(|e| e.voucher.clone()).unwrap_or_default()),
                "toll_traced_buyer" => json!(t.map(|e| e.buyer.clone()).unwrap_or_default()),
                "toll_charged" => json!(t.is_some_and(|e| !e.charged.is_empty())),
                _ => Json::Null,
            }
        }
    }
}

pub fn state(world: &World) -> Json {
    let Some(w) = world.get_resource::<Warrant>() else {
        return json!({"entries": [], "fenced": [], "vouchers": [], "notes": []});
    };
    json!({"entries": w.entries, "fenced": w.fenced, "vouchers": w.vouchers,
           "refused": w.refused, "last_traced": w.last_traced, "notes": w.notes})
}

/// A save's toll book put back.
pub fn restore(world: &mut World, saved: Warrant) {
    let mut w = world.get_resource_or_insert_with(Warrant::default);
    let quiet = w.quiet;
    *w = saved;
    w.quiet = quiet;
    w.version += 1;
}

pub fn after_load(world: &mut World) {
    if let Some(mut w) = world.get_resource_mut::<Warrant>() {
        w.version += 1;
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<Warrant>();
    app.register_api(
        "story.warrant",
        "The market steward's toll book: who warrants what a stranger sells. {act: \"sell\", \
         item?, market?} the player sells through the book (refused, why \"unwarranted\", if \
         nobody warrants it); {act: \"fence\", who, item?} the fence buys it at their cut; \
         {act: \"vouch\", who} who warrants the player's goods for the market day; {act: \
         \"enter\", item, seller, buyer, voucher?, how?, stolen_from?, words?, price?, count?, \
         hours_ago?, market?} a quest writes a line; {act: \"trace\", item, by?} vouched back \
         along the book; {act: \"charge\", item, by?} the reeve holds the seller it names; \
         {act: \"lay\", named, crime, what, victim?, place, by, hours_ago?} a witness's charge \
         laid before the reeve; {act: \"quiet\", quiet} nothing traced or sold on by itself. \
         Returns the book, what the fence holds, the vouchers and notes.",
        r#"{"act": "trace", "item": "cloth"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Warrant::default);
            let res = |r: Result<Json, String>| match r {
                Ok(v) => {
                    let mut o = json!({"ok": true});
                    if let (Json::Object(o), Json::Object(v)) = (&mut o, v) {
                        o.extend(v);
                    }
                    o
                }
                Err(why) => json!({"ok": false, "why": why}),
            };
            let out = match s("act").as_str() {
                "sell" => res(sell(world, &s("item"), &s("market")).map(|id| json!({"entry": id}))),
                "fence" => res(fence(world, &s("who"), &s("item")).map(|n| json!({"paid": n}))),
                "vouch" => {
                    let who = s("who");
                    let force = args.get("force").and_then(Json::as_bool).unwrap_or(false);
                    let why = if force {
                        String::new()
                    } else {
                        warrant_why(world, &who)
                    };
                    if why.is_empty() || why == "vouching" {
                        let until = game_hours(world) + VOUCH_H;
                        let mut w = world.resource_mut::<Warrant>();
                        w.vouchers.retain(|v| v.who != who);
                        w.vouchers.push(Voucher {
                            who: who.clone(),
                            until_h: until,
                        });
                        w.note(format!("{who} warrants your goods at the market today"));
                        json!({"ok": true})
                    } else {
                        json!({"ok": false, "why": why})
                    }
                }
                "enter" => {
                    let now = game_hours(world);
                    let item = s("item");
                    let words = if s("words").is_empty() {
                        words_of(world, &item)
                    } else {
                        s("words")
                    };
                    let market = if s("market").is_empty() {
                        defs(world)
                            .book("")
                            .map(|b| b.market.clone())
                            .unwrap_or_default()
                    } else {
                        s("market")
                    };
                    let hours_ago = args["hours_ago"].as_f64().unwrap_or(0.0);
                    let voucher = s("voucher");
                    let how = if !s("how").is_empty() {
                        s("how")
                    } else if voucher.is_empty() {
                        "known".into()
                    } else {
                        "vouched".into()
                    };
                    let mut w = world.resource_mut::<Warrant>();
                    let id = w.write(Entry {
                        day_h: now - hours_ago,
                        market,
                        seller: s("seller"),
                        buyer: s("buyer"),
                        item: item.clone(),
                        words: words.clone(),
                        count: args["count"].as_u64().unwrap_or(1) as u32,
                        price: args["price"].as_u64().unwrap_or(0),
                        voucher,
                        how,
                        stolen_from: s("stolen_from"),
                        fenced_from: s("fenced_from"),
                        ..Default::default()
                    });
                    w.note(format!(
                        "the book: {} sold {words} to {}",
                        s("seller"),
                        s("buyer")
                    ));
                    json!({"ok": true, "entry": id})
                }
                "trace" => {
                    let item = if s("item").is_empty() {
                        world
                            .resource::<Warrant>()
                            .last_of("")
                            .map(|e| e.item.clone())
                            .unwrap_or_default()
                    } else {
                        s("item")
                    };
                    res(trace(world, &item, &s("by")).map(|e| json!({"traced": e})))
                }
                "charge" => res(charge(world, &s("item"), &s("by")).map(|id| json!({"case": id}))),
                "lay" => {
                    let now = game_hours(world);
                    let place = s("place");
                    let region = if s("region").is_empty() {
                        region_of(world, &place)
                    } else {
                        s("region")
                    };
                    let prefix = if s("prefix").is_empty() {
                        "seen".to_string()
                    } else {
                        s("prefix")
                    };
                    let title = if s("title").is_empty() {
                        format!("{} taken", capital(&s("what")))
                    } else {
                        s("title")
                    };
                    let id = crate::case::open_by_charge(
                        world,
                        crate::case::Charge {
                            prefix,
                            title,
                            crime: if s("crime").is_empty() {
                                "theft".into()
                            } else {
                                s("crime")
                            },
                            what: s("what"),
                            victim: s("victim"),
                            place,
                            region,
                            when_h: now - args["hours_ago"].as_f64().unwrap_or(0.0),
                            named: s("named"),
                            did_it: args.get("did_it").and_then(Json::as_bool).unwrap_or(true),
                            by: s("by"),
                        },
                    );
                    world
                        .resource_mut::<Warrant>()
                        .note(format!("{} held for the reeve's court", s("named")));
                    if !s("fact").is_empty() {
                        set_fact(world, &s("fact"), json!(true));
                    }
                    json!({"ok": true, "case": id})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Warrant>().quiet = q;
                    json!({"ok": true})
                }
                "" => json!({"ok": true}),
                other => json!({"ok": false, "why": format!("no act '{other}'")}),
            };
            let mut o = out;
            if let (Json::Object(o), Json::Object(st)) = (&mut o, state(world)) {
                for (k, v) in st {
                    o.entry(k).or_insert(v);
                }
            }
            Ok(o)
        },
    );
}

/// Where the player stands, for the editor's panel.
pub fn at_table(world: &mut World) -> Option<(String, f64)> {
    let book = defs(world).book("").cloned()?;
    let me = player(world).and_then(|e| pos_of(world, e))?;
    let at = where_is(world, &book.keeper).or_else(|| {
        let place = market_place(world, &book.market);
        place_at(world, &place)
    })?;
    Some((book.keeper, flat(me, at)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_book_finds_its_goods_and_keepers() {
        let d = WarrantDefs {
            books: vec![BookDef {
                market: "valley".into(),
                keeper: "Aldous Penn".into(),
                fence: "Tobb Lowe".into(),
                fence_cut: 3,
                goods: vec![GoodsDef {
                    item: "nest_metal".into(),
                    words: "the nest-metal".into(),
                    price: 18,
                    buyer: "Garr Holm".into(),
                    ..Default::default()
                }],
            }],
        };
        assert!(d.book("").is_some());
        assert!(d.book("elsewhere").is_none());
        assert_eq!(d.kept_by("Aldous Penn").unwrap().market, "valley");
        assert_eq!(d.fenced_by("Tobb Lowe").unwrap().fence_cut, 3);
        assert_eq!(d.goods("nest_metal").unwrap().price, 18);
        assert_eq!(capital("a bolt of cloth"), "A bolt of cloth");
    }
}
