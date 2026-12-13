//! The Comms tab: a day of talking to the ground ([`engine_vehicles::craft::comms_day`]). A
//! world map shows the chosen network's stations (or relay satellites) with the reach of each
//! round it, and the craft's ground track over 24 hours coloured by who hears it; below, the
//! data the day brings down, the silences, the light delay and each station's share.

use engine::prelude::*;
use engine_ui::draw::DrawCtx;
use engine_ui::node::Rect;
use engine_ui::style::Val;
use engine_ui::{Color, El};
use engine_vehicles::craft::comms_day::{self, CASES, CommsDay, DAY_S, NETWORKS, fmt_bytes};
use engine_vehicles::craft::systems::fmt_rate;

use crate::editor::Editor;
use crate::entry::{axis, chart, legend, strip};
use crate::panel::{CreatorUi, chips, heading};
use crate::sections::{caption, row};

/// Colours for the stations, in order.
const PALETTE: [u32; 8] = [
    0x4fb3ff, 0xf2c14e, 0x5ad18b, 0xe0679a, 0xb38cff, 0xff8a4c, 0x4fd1c5, 0xd6d65a,
];
const QUIET: u32 = 0x5c6370;
const HIDDEN: u32 = 0xc8452c;
const CLOUD: u32 = 0x9aa3b5;
const MAP_W: f32 = 380.0;
const MAP_H: f32 = 190.0;

fn colour(i: usize) -> u32 {
    PALETTE[i % PALETTE.len()]
}

/// The Comms tab's choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommsUi {
    pub case: usize,
    pub network: usize,
}

impl CommsUi {
    /// `--comms-case 3 --network 2`: the choices to start with (shots).
    pub fn from_args() -> Self {
        let arg = |n: &str| std::env::args().skip_while(|a| a != n).nth(1);
        Self {
            case: arg("--comms-case")
                .and_then(|a| a.parse().ok())
                .unwrap_or(0usize)
                .min(CASES.len() - 1),
            network: arg("--network")
                .and_then(|a| a.parse().ok())
                .unwrap_or(0usize)
                .min(NETWORKS.len() - 1),
        }
    }
}

/// The last day flown, for the map painter: (design build, choices, the day).
#[derive(Resource, Default)]
pub struct CommsCache(Option<(u64, CommsUi, CommsDay)>);

pub fn run(ed: &Editor, ui: &CommsUi) -> CommsDay {
    comms_day::simulate(&ed.placed, &CASES[ui.case], ui.network)
}

fn hm(s: f32) -> String {
    if s >= 3_600.0 {
        format!(
            "{:.0} h {:02.0} min",
            (s / 3_600.0).floor(),
            (s % 3_600.0) / 60.0
        )
    } else {
        format!("{:.0} min", s / 60.0)
    }
}

fn delay(s: f32) -> String {
    if s >= 60.0 {
        format!("{:.1} minutes", s / 60.0)
    } else if s >= 0.5 {
        format!("{s:.2} s")
    } else {
        format!("{:.0} ms", s * 1_000.0)
    }
}

pub fn section(ed: &Editor, ui: &CommsUi) -> Vec<El> {
    let mut out = Vec::new();
    out.push(heading("Where it flies"));
    out.extend(chips(CASES.iter().enumerate().map(|(i, c)| {
        (c.name.to_string(), format!("vc.ccase:{i}"), i == ui.case)
    })));
    out.push(heading("Who listens"));
    out.extend(chips(NETWORKS.iter().enumerate().map(|(i, n)| {
        (n.to_string(), format!("vc.cnet:{i}"), i == ui.network)
    })));
    let d = run(ed, ui);
    out.push(El::new().paint("vc.comms_map").with_style(|s| {
        s.size(engine_ui::pct(97.0), Val::Auto)
            .aspect_ratio(MAP_W / MAP_H)
            .shrink(0.0)
            .margin([4.0, 4.0, 2.0, 4.0])
    }));
    let behind = format!(
        "behind {}",
        d.case.far.map_or("the planet".into(), |f| the(f.0))
    );
    let mut keys: Vec<(&str, u32)> = vec![("out of reach", QUIET)];
    if d.samples.iter().any(|s| s.hidden) {
        keys.push((&behind, HIDDEN));
    }
    if d.samples.iter().any(|s| s.clouded) {
        keys.push(("clouds over the telescope", CLOUD));
    }
    out.push(legend(&keys));
    let far = d.case.far.map(|f| f.0);
    out.push(caption(match far {
        None => format!(
            "The craft's path over the ground for a whole day ({} orbits), coloured by the \
             station that hears it. The rings show how far each one reaches at this height.",
            (DAY_S as f32 / d.period_s).round()
        ),
        Some(body) => {
            let the = the(body);
            format!(
                "The point on the Earth under {the} drifts west as the Earth turns. A station \
                 hears the craft while that point is inside its ring ({the} above its horizon) \
                 and the craft is not behind {the}."
            )
        }
    }));
    if let Some(n) = d.note {
        out.push(verdict(n.to_string(), false));
        return out;
    }

    // Verdicts.
    out.push(verdict(
        format!(
            "Brings down {} a day, at up to {}.",
            fmt_bytes(d.data_bits),
            fmt_rate(d.best_bps)
        ),
        d.data_bits > 8.0e9,
    ));
    let share = d.contact_share();
    out.push(verdict(
        if share > 0.99 {
            "Never out of touch.".to_string()
        } else {
            format!(
                "In touch {:.0}% of the day over {} contacts. The longest silence is {}.",
                share * 100.0,
                d.contacts,
                hm(d.longest_gap_s)
            )
        },
        d.longest_gap_s < 3_600.0,
    ));
    out.push(row(
        "Light delay, one way",
        if (d.delay_s.1 - d.delay_s.0) / d.delay_s.1.max(1e-6) < 0.05 {
            delay(d.delay_s.1)
        } else {
            format!("{} to {}", delay(d.delay_s.0), delay(d.delay_s.1))
        },
    ));
    if let Some(body) = far {
        let hidden = d.samples.iter().filter(|s| s.hidden).count() as f32 * 30.0;
        out.push(row(
            &format!("Behind {}", the(body)),
            format!("{} a day", hm(hidden)),
        ));
    }

    // Over the day.
    const N: usize = 108;
    let n = d.samples.len().max(1);
    let at = |i: usize| &d.samples[(i * n / N).min(n - 1)];
    let tint = |s: &comms_day::Sample| match s.via {
        Some(v) => colour(v as usize),
        None if s.hidden => HIDDEN,
        None if s.clouded => CLOUD,
        None => 0x2a2f38,
    };
    out.push(heading("Contact over the day"));
    out.push(strip(
        &(0..N).map(|i| (4.0, tint(at(i)))).collect::<Vec<_>>(),
        12.0,
    ));
    out.push(heading("Data rate (log scale, 1 kb/s to 1 Gb/s)"));
    out.push(chart(
        &(0..N)
            .map(|i| {
                // Each bar shows its slice's best moment.
                let lo = i * n / N;
                let hi = ((i + 1) * n / N).max(lo + 1).min(n);
                let s = d.samples[lo..hi]
                    .iter()
                    .max_by(|a, b| a.bps.total_cmp(&b.bps))
                    .unwrap_or(at(i));
                let v = if s.bps > 1.0 {
                    ((s.bps.log10() - 3.0) as f32).max(0.15)
                } else {
                    0.0
                };
                (v, tint(s))
            })
            .collect::<Vec<_>>(),
        6.2,
        44.0,
    ));
    out.push(axis("0 h".into(), "24 h".into()));

    // Stations.
    out.push(heading("Who carried the link"));
    let mut used: Vec<(usize, f32)> = d
        .per_station_s
        .iter()
        .enumerate()
        .filter(|(_, s)| **s > 0.0)
        .map(|(i, s)| (i, *s))
        .collect();
    used.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (i, s) in used.iter().take(8) {
        let col = colour(*i);
        out.push(
            El::new()
                .with_style(|st| st.row())
                .child(El::new().with_style(move |st| {
                    st.size(Val::Px(10.0), Val::Px(10.0))
                        .shrink(0.0)
                        .radius(5.0)
                        .margin([9.0, 0.0, 0.0, 6.0])
                        .bg(Color::hex(col))
                }))
                .child(
                    row(
                        d.stations[*i].name,
                        format!("{} ({:.0}%)", hm(*s), s / d.contact_s.max(1.0) * 100.0),
                    )
                    .with_style(|st| st.grow(1.0)),
                ),
        );
    }
    out.push(caption(match d.network {
        0 => {
            "Ground stations hear a low orbit only in passes of a few minutes, mostly near \
              the poles where they cluster: Svalbard sees every polar orbit. Real satellites \
              store their data and dump it over the stations."
        }
        1 => {
            "Three relays in geostationary orbit see almost the whole sky round the Earth, \
              so a low orbit stays in touch all day, the way the ISS talks through TDRS."
        }
        _ => {
            "The Deep Space Network's three sites sit about 120° apart round the world, so \
              one of them always sees the Moon or a planet. Their 34 m dishes hear far \
              fainter signals than an 11 m station."
        }
    }));
    out
}

/// A body's name as it reads in a sentence: "the Moon", "Mars".
fn the(body: &str) -> String {
    if body == "Moon" {
        "the Moon".into()
    } else {
        body.into()
    }
}

fn verdict(text: String, ok: bool) -> El {
    El::text(text).class("caption").with_style(move |s| {
        s.margin([6.0, 4.0, 2.0, 4.0])
            .bg(Color::hex(if ok { 0x173524 } else { 0x3d1a16 }))
    })
}

/// A point `rho` degrees from (`lat`, `lon`) toward bearing `b` (radians), degrees.
fn destination(lat: f32, lon: f32, rho: f32, b: f32) -> (f32, f32) {
    let (la, lo, d) = (lat.to_radians(), lon.to_radians(), rho.to_radians());
    let la2 = (la.sin() * d.cos() + la.cos() * d.sin() * b.cos()).asin();
    let lo2 = lo + (b.sin() * d.sin() * la.cos()).atan2(d.cos() - la.sin() * la2.sin());
    (la2.to_degrees(), lo2.to_degrees())
}

fn wrap(deg: f32) -> f32 {
    (deg + 540.0).rem_euclid(360.0) - 180.0
}

/// Paints the Comms tab's world map from the cached day.
pub fn paint_map(world: &mut World, _e: Entity, ctx: &mut DrawCtx) {
    let Some(ui) = world.get_resource::<CreatorUi>().map(|u| u.comms) else {
        return;
    };
    let built = world.resource::<Editor>().built;
    let fresh = world
        .get_resource::<CommsCache>()
        .and_then(|c| c.0.as_ref())
        .is_some_and(|(b, u, _)| *b == built && *u == ui);
    if !fresh {
        let day = run(world.resource::<Editor>(), &ui);
        world.insert_resource(CommsCache(Some((built, ui, day))));
    }
    let cache = world.resource::<CommsCache>();
    let Some((_, _, d)) = cache.0.as_ref() else {
        return;
    };
    draw_map(ctx, d);
}

fn draw_map(ctx: &mut DrawCtx, d: &CommsDay) {
    let r = ctx.rect;
    let px = ctx.px;
    let xy = |lat: f32, lon: f32| {
        Vec2::new(
            r.x + (wrap(lon) + 180.0) / 360.0 * r.w,
            r.y + (90.0 - lat) / 180.0 * r.h,
        )
    };
    ctx.rect(r, Color::hex(0x0e2236), 0.0, 0.0, Color::TRANSPARENT);
    // The land, a run at a time.
    let (cw, ch) = (r.w / crate::land::W as f32, r.h / crate::land::H as f32);
    let land = Color::hex(0x36473c);
    for &(row, a, b) in crate::land::RUNS {
        ctx.rect(
            Rect::new(
                r.x + a as f32 * cw,
                r.y + row as f32 * ch,
                (b - a) as f32 * cw + 0.4,
                ch + 0.4,
            ),
            land,
            0.0,
            0.0,
            Color::TRANSPARENT,
        );
    }
    // A graticule every 30°.
    let grid = Color::hex(0xffffff).with_alpha(0.06);
    for k in 1..12 {
        let x = r.x + r.w * k as f32 / 12.0;
        ctx.line(Vec2::new(x, r.y), Vec2::new(x, r.y + r.h), px, grid, 0.0);
    }
    for k in 1..6 {
        let y = r.y + r.h * k as f32 / 6.0;
        ctx.line(Vec2::new(r.x, y), Vec2::new(r.x + r.w, y), px, grid, 0.0);
    }

    // Each station's reach.
    let used: Vec<bool> = d.per_station_s.iter().map(|s| *s > 0.0).collect();
    for (i, st) in d.stations.iter().enumerate() {
        let rho = d.reach_deg[i];
        if rho <= 0.0 || (st.optical && !used[i]) {
            continue;
        }
        let col = Color::hex(colour(i)).with_alpha(if used[i] { 0.55 } else { 0.18 });
        let mut prev: Option<(f32, f32)> = None;
        for k in 0..=72 {
            let p = destination(
                st.lat as f32,
                st.lon as f32,
                rho,
                k as f32 / 72.0 * std::f32::consts::TAU,
            );
            if let Some(q) = prev
                && (wrap(p.1) - wrap(q.1)).abs() < 180.0
            {
                ctx.line(xy(q.0, q.1), xy(p.0, p.1), 1.2 * px, col, 0.0);
            }
            prev = Some(p);
        }
    }

    // The ground track: short passes drawn bold, a link all day finer.
    let linked = if d.contact_share() > 0.5 { 1.8 } else { 3.0 };
    for w in d.samples.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if (a.lon - b.lon).abs() > 180.0 {
            continue;
        }
        let (col, width) = match b.via {
            Some(v) => (Color::hex(colour(v as usize)), linked),
            None if b.hidden => (Color::hex(HIDDEN).with_alpha(0.8), 1.6),
            None if b.clouded => (Color::hex(CLOUD).with_alpha(0.8), 1.4),
            None => (Color::hex(QUIET).with_alpha(0.7), 1.3),
        };
        ctx.line(xy(a.lat, a.lon), xy(b.lat, b.lon), width * px, col, 0.0);
    }
    if let Some(s) = d.samples.first() {
        let p = xy(s.lat, s.lon);
        ctx.rect(
            Rect::new(p.x - 3.5 * px, p.y - 3.5 * px, 7.0 * px, 7.0 * px),
            Color::hex(0xffffff),
            3.5 * px,
            1.0 * px,
            Color::hex(0x0e2236),
        );
    }

    // The stations, labelled when they carried the link.
    for (i, st) in d.stations.iter().enumerate() {
        if st.optical && !used[i] {
            continue;
        }
        let p = xy(st.lat as f32, st.lon as f32);
        let s = if st.relay { 5.0 } else { 3.5 } * px;
        ctx.rect(
            Rect::new(p.x - s, p.y - s, 2.0 * s, 2.0 * s),
            Color::hex(colour(i)),
            if st.relay { 1.0 * px } else { s },
            1.0 * px,
            Color::hex(0x0b0d10),
        );
        if used[i] && st.relay {
            // Relays sit on the equator: their longitude above the marker.
            let name = st.name.rsplit("over ").next().unwrap_or(st.name);
            ctx.text(
                name,
                10.0 * px,
                600,
                Color::hex(0xe8ecf2),
                Vec2::new(
                    p.x.clamp(r.x + 24.0 * px, r.x + r.w - 24.0 * px),
                    p.y - 8.0 * px,
                ),
                Vec2::new(0.5, 1.0),
            );
        } else if used[i] {
            let name = st.name;
            let right = p.x < r.x + r.w * 0.7;
            ctx.text(
                name,
                10.0 * px,
                600,
                Color::hex(0xe8ecf2),
                Vec2::new(p.x + if right { 6.0 } else { -6.0 } * px, p.y),
                Vec2::new(if right { 0.0 } else { 1.0 }, 0.5),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_station_talks_through_relays_all_day() {
        let ed = Editor::new("orbital_station");
        let ground = run(
            &ed,
            &CommsUi {
                case: 0,
                network: 0,
            },
        );
        let relays = run(
            &ed,
            &CommsUi {
                case: 0,
                network: 1,
            },
        );
        assert!(ground.contact_share() < 0.5);
        assert!(relays.contact_share() > 0.95);
        // Rings close on themselves.
        let (la, lo) = destination(40.0, -100.0, 12.0, std::f32::consts::TAU);
        let (lb, lb2) = destination(40.0, -100.0, 12.0, 0.0);
        assert!((la - lb).abs() < 1e-3 && (lo - lb2).abs() < 1e-3);
    }
}
