//! A bay of a house's wall by hand: which one a ray hits, and what else goes into it. The rest
//! of the house stays as its seed laid it out, so a swap moves nothing but its own bay.

use engine_core::math::Vec3;
use serde::{Deserialize, Serialize};

use super::{Lay, Side};

/// A bay of a house: the side (0 front, 1 right, 2 back, 3 left as one stands in its door
/// looking out), the floor, and the bay counted from the left of who looks at that side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Spot {
    pub side: u8,
    pub floor: u8,
    pub bay: u8,
}

impl Spot {
    fn beside(self, by: i32) -> Option<Self> {
        let bay = u8::try_from(self.bay as i32 + by).ok()?;
        Some(Self { bay, ..self })
    }
}

/// What can stand in a bay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Fill {
    Wall,
    Window,
    /// A window with a box of flowers before it.
    Flowers,
    /// A window with a balcony; a window where there is only the street under it.
    Balcony,
    Door,
    /// A shop's front over this bay and the next; upstairs a window.
    Shop,
}

/// One bay that somebody chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Swap {
    pub at: Spot,
    pub to: Fill,
    /// The kind of wall it is a piece of and which one of that kind, as the parts of its look
    /// are named ([`crate::house::Look::choices`]).
    pub kind: u32,
    pub variant: u32,
}

/// Where a bay is, in the house's frame before it is bent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bay {
    pub spot: Spot,
    /// Its lower left corner for who looks at it, the way across it, and how high it is.
    pub low: Vec3,
    pub across: Vec3,
    pub high: f32,
    pub out: Vec3,
    pub kind: u32,
}

impl Bay {
    /// How far along the ray it is hit from outside.
    pub fn hit(&self, from: Vec3, dir: Vec3) -> Option<f32> {
        let towards = dir.dot(self.out);
        if towards > -1e-4 {
            return None;
        }
        let t = (self.low - from).dot(self.out) / towards;
        let p = from + dir * t - self.low;
        let x = p.dot(self.across) / self.across.length_squared();
        (t > 0.0 && (0.0..1.0).contains(&x) && (0.0..self.high).contains(&p.y)).then_some(t)
    }
}

impl super::Plan {
    /// The bay of its walls a ray hits first.
    pub fn bay_under(&self, from: Vec3, dir: Vec3) -> Option<&Bay> {
        self.bays
            .iter()
            .filter_map(|b| Some((b.hit(from, dir)?, b)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, b)| b)
    }

    /// What stands in a bay now.
    pub fn fill(&self, at: Spot) -> Fill {
        let mut here = Fill::Wall;
        for p in &self.parts {
            // (A shop is over two bays.)
            let shop = p.part == "shop"
                && p.of.is_some_and(|o| {
                    (o.side, o.floor) == (at.side, at.floor) && o.bay + 1 == at.bay
                });
            if p.of != Some(at) && !shop {
                continue;
            }
            here = match (p.part, here) {
                ("shop", _) => return Fill::Shop,
                ("door", _) => return Fill::Door,
                ("balcony", _) => return Fill::Balcony,
                ("planter", _) => Fill::Flowers,
                ("window" | "window_low", Fill::Wall) => Fill::Window,
                (_, here) => here,
            };
        }
        here
    }
}

impl Lay<'_> {
    /// Empties a bay but for the beam under it.
    fn clear(&mut self, at: Spot) {
        self.out
            .parts
            .retain(|p| p.of != Some(at) || p.part == "band");
    }

    /// The post on the joint to the right of a bay, where the look has such posts.
    fn joint(&mut self, s: &Side, b: &Bay, there: bool) {
        if self.t.joints <= 0.0 {
            return;
        }
        let at = b.low + b.across - s.out * 0.06;
        self.out
            .parts
            .retain(|p| p.part != "post" || p.at.distance(at) > 0.05);
        if there {
            self.spot = None;
            self.post(at, self.t.joints);
        }
    }

    fn bay(&self, at: Spot) -> Option<Bay> {
        self.out.bays.iter().find(|b| b.spot == at).copied()
    }

    /// Makes two windows of the shop's front that goes over `at`, if there is one.
    fn split(&mut self, s: &Side, at: Spot) {
        let shop = |spot: Spot| {
            let mut parts = self.out.parts.iter();
            parts.any(|p| p.part == "shop" && p.of == Some(spot))
        };
        let Some(first) = [Some(at), at.beside(-1)]
            .into_iter()
            .flatten()
            .find(|spot| shop(*spot))
            .and_then(|spot| self.bay(spot))
        else {
            return;
        };
        let second = first.spot.beside(1).and_then(|spot| self.bay(spot));
        for half in [Some(first), second].into_iter().flatten() {
            self.clear(half.spot);
            self.put_in(s, &half, Fill::Window, half.kind, 0);
        }
        self.joint(s, &first, true);
    }

    /// Puts what somebody chose into its bay.
    pub(super) fn swap(&mut self, w: &Swap) {
        let Some(here) = self.bay(w.at) else {
            return;
        };
        let up = w.at.floor > 0;
        let s = self.side(w.at.side as usize, w.at.floor as usize);
        self.split(&s, w.at);
        let to = match w.to {
            Fill::Shop if up => Fill::Window,
            Fill::Balcony if !up => Fill::Window,
            to => to,
        };
        // A shop goes over this bay and the next, or the one before where this is the last.
        let next = [1, -1].map(|by| w.at.beside(by).and_then(|spot| self.bay(spot)));
        let next = next.into_iter().flatten().next();
        let Some(next) = next.filter(|_| to == Fill::Shop) else {
            self.clear(w.at);
            self.put_in(&s, &here, to, w.kind, w.variant);
            return;
        };
        self.split(&s, next.spot);
        let (a, b) = if next.spot.bay > w.at.bay {
            (here, next)
        } else {
            (next, here)
        };
        self.clear(a.spot);
        self.clear(b.spot);
        let both = Bay {
            across: a.across + b.across,
            ..a
        };
        self.put_in(&s, &both, Fill::Shop, w.kind, w.variant);
        self.joint(&s, &a, false);
    }

    /// Fills an empty bay.
    fn put_in(&mut self, s: &Side, b: &Bay, to: Fill, kind: u32, variant: u32) {
        let f = b.spot.floor as usize;
        let y = f as f32 * self.storey;
        let w = b.across.length();
        let x = (b.low + b.across * 0.5 - s.mid).dot(s.right);
        (self.spot, self.skin) = (Some(b.spot), kind);
        let window = if f == 0 { "window_low" } else { "window" };
        let part = match to {
            Fill::Wall => "wall",
            Fill::Window | Fill::Flowers | Fill::Balcony => window,
            Fill::Door => "door",
            Fill::Shop => "shop",
        };
        let lamp = match to {
            Fill::Wall => 0,
            Fill::Shop => 1,
            _ => self.lamp(),
        };
        let put = self.on(s, part, [x, y, 0.0], w, self.storey);
        (put.lamp, put.variant) = (lamp, variant);
        self.dress(f);
        match to {
            Fill::Flowers => {
                self.on(s, "planter", [x, y + 0.62, 0.12], 1.2, 0.5);
            }
            Fill::Balcony => {
                self.on(s, "balcony", [x, y + 0.1, 0.05], w * 1.05, 1.2);
            }
            Fill::Door if f == 0 => {
                let beside = if x > 0.0 { -1.0 } else { 1.0 };
                let at = [x + beside * w * 0.5, 2.05, 0.1];
                self.on(s, "lamp", at, 0.4, 0.8).lamp = 1;
            }
            Fill::Shop => {
                for by in [-0.25, 0.25] {
                    let at = [x + by * w, self.storey * 0.76, 0.12];
                    self.on(s, "awning", at, w * 0.5, 0.8);
                }
            }
            _ => {}
        }
        if f == 0 {
            if matches!(to, Fill::Door | Fill::Shop) {
                let step = self.on(s, "foot", [x, -0.02, 0.0], w * 0.96, 0.17);
                step.axes.z_axis *= 3.6;
            } else {
                self.on(s, "foot", [x, 0.0, 0.0], w, 0.6);
            }
        }
        self.spot = None;
    }
}
