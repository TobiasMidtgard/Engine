//! Subtitles: what the listener hears said now ([`engine_world::Subtitles`], which Audio
//! writes from the [`engine_world::SpokenLine`]s), at the bottom of the screen. The two newest
//! lines show, each with its speaker's name; quiet lines (far barks, through walls) are dimmer
//! and the quietest are dropped; a line whose speaker is off screen gets an arrow toward them.
//! Narration has no name and is set in italics.

use crate::UiViewport;
use bevy_ecs::prelude::*;
use engine_core::math::Vec3;
use engine_world::{HeardLine, LineKind, Subtitles};

use crate::color::Color;
use crate::el::{self, El};
use crate::node::*;
use crate::screens;
use crate::style::{Align, Corners, Justify, Pick, Position, Val};
use crate::theme::Theme;

/// Lines heard more quietly than this are not shown.
pub const QUIET: f32 = 0.12;
/// How many lines show at once.
pub const LINES: usize = 2;

const KEY: &str = "subtitles";

/// What is on screen now (rebuilt when it changes).
#[derive(Resource, Debug, Default)]
pub struct SubtitleState {
    shown: Vec<(u64, String, i8)>,
}

/// The lines worth showing, oldest first.
pub fn pick(subs: &Subtitles) -> Vec<HeardLine> {
    let mut lines: Vec<HeardLine> = subs
        .lines
        .iter()
        .filter(|l| l.loudness >= QUIET && !l.text.is_empty() && l.age_s < l.secs.max(0.1))
        .cloned()
        .collect();
    lines.sort_by(|a, b| a.age_s.total_cmp(&b.age_s));
    lines.truncate(LINES);
    lines.reverse();
    lines
}

/// Fades in over 0.15 s, out over the last 0.35 s, dimmer when quiet.
pub fn opacity(l: &HeardLine) -> f32 {
    let fade = (l.age_s / 0.15)
        .min((l.secs - l.age_s) / 0.35)
        .clamp(0.0, 1.0);
    fade * (0.4 + 0.6 * l.loudness.clamp(0.0, 1.0))
}

/// -1 when the speaker is off screen to the left, 1 to the right, 0 in view (or unknown).
fn side(world: &mut World, dir: Vec3) -> i8 {
    if dir.length_squared() < 1e-6 {
        return 0;
    }
    let Some((_, rot, fov, _)) = crate::layout::active_camera(world) else {
        return 0;
    };
    let aspect = world
        .get_resource::<UiViewport>()
        .map(|v| v.width / v.height.max(1.0))
        .unwrap_or(16.0 / 9.0);
    let right = rot * Vec3::X;
    let fwd = rot * Vec3::NEG_Z;
    let d = dir.normalize();
    let (x, z) = (d.dot(right), d.dot(fwd));
    let half = if fov > 0.0 {
        ((fov * 0.5).tan() * aspect).atan()
    } else {
        std::f32::consts::FRAC_PI_2
    };
    if x.atan2(z).abs() <= half * 0.92 {
        0
    } else if x < 0.0 {
        -1
    } else {
        1
    }
}

fn line_el(l: &HeardLine, side: i8, theme: &Theme, gilt: bool) -> El {
    if gilt {
        return line_el_gilt(l, side);
    }
    let p = &theme.palette;
    let narration = l.kind == LineKind::Narration || l.speaker_name.is_empty();
    let arrow = |icon: &str| {
        El::icon(icon)
            .with_style(|s| s.size(20.0, 20.0).color(p.accent_light))
            .pick_ignore()
    };
    let mut row = El::new().class("row").with_style(|s| {
        s.gap(10.0)
            .padding([7.0, 16.0])
            .radius(Corners::all(8.0))
            .background(Color::hexa(0x070b12b4))
            .align_items(Align::Center)
            .max_width(1100.0)
            .pick(Pick::Ignore)
    });
    if side < 0 {
        row = row.child(arrow("ui_arrow_left"));
    }
    if !narration {
        row = row.child(
            El::text(format!("{}:", l.speaker_name))
                .text_style(|t| t.bold().nowrap().shadow())
                .with_style(|s| s.font_size(20.0).color(p.accent_light))
                .pick_ignore(),
        );
    }
    let italic = narration || l.kind == LineKind::Bark;
    row = row.child(
        El::text(l.text.clone())
            .text_style(move |t| {
                let t = t.shadow();
                if italic { t.italic() } else { t }
            })
            .with_style(|s| s.font_size(20.0).color(Color::WHITE).max_width(980.0))
            .pick_ignore(),
    );
    if side > 0 {
        row = row.child(arrow("ui_arrow_right"));
    }
    row
}

/// A heard line in the gilt look (the RPG's Meridian preset): a soft band of smoke with
/// no box edge, the speaker in the gilt capitals after a small jewel, the words in the book
/// serif, and gold arrows toward a voice off to the side.
fn line_el_gilt(l: &HeardLine, side: i8) -> El {
    use crate::gilt::{GiltSmoke, gold, gold_light, ivory};
    use crate::text::{BOOK_FONT, TITLE_FONT};
    let narration = l.kind == LineKind::Narration || l.speaker_name.is_empty();
    let arrow = |icon: &str| {
        El::icon(icon)
            .with_style(|s| s.size(18.0, 18.0).color(gold()))
            .pick_ignore()
    };
    let mut row = El::new().class("row").with_style(|s| {
        s.gap(10.0)
            .padding([6.0, 22.0])
            .align_items(Align::Center)
            .max_width(1100.0)
            .pick(Pick::Ignore)
    });
    // The smoke reaches past the words on every side and thins out, so the line reads on
    // a bright sky without a box round it.
    row = row.child(
        El::new()
            .paint("gilt_smoke")
            .attach("GiltSmoke", &GiltSmoke::new(0, 0.62, 0))
            .with_style(|s| {
                s.position(Position::Absolute)
                    .left(-70.0)
                    .right(-70.0)
                    .top(-16.0)
                    .bottom(-16.0)
                    .pick(Pick::Ignore)
            }),
    );
    if side < 0 {
        row = row.child(arrow("ui_arrow_left"));
    }
    if !narration {
        row = row
            .child(
                El::icon("gilt_bullet_diamond")
                    .with_style(|s| s.size(12.0, 12.0).color(Color::WHITE))
                    .pick_ignore(),
            )
            .child(
                El::text(l.speaker_name.to_uppercase())
                    .text_style(|t| t.nowrap().caps(0.12).shadow())
                    .with_style(|s| {
                        s.font_size(17.0)
                            .font_family(TITLE_FONT)
                            .color(gold_light())
                    })
                    .pick_ignore(),
            );
    }
    let italic = narration || l.kind == LineKind::Bark;
    row = row.child(
        El::text(l.text.clone())
            .text_style(move |t| {
                let t = t.shadow();
                if italic { t.italic() } else { t }
            })
            .with_style(|s| {
                s.font_size(23.0)
                    .font_family(BOOK_FONT)
                    .color(ivory())
                    .max_width(980.0)
            })
            .pick_ignore(),
    );
    if side > 0 {
        row = row.child(arrow("ui_arrow_right"));
    }
    row
}

/// Keeps the subtitle screen in step with [`Subtitles`] (in the UI's screen pass).
pub fn subtitles_system(world: &mut World) {
    let lines = world
        .get_resource::<Subtitles>()
        .map(pick)
        .unwrap_or_default();
    let root = screens::find_screen(world, KEY);
    if lines.is_empty() {
        if let Some(r) = root {
            screens::close_screen(world, r, false);
        }
        if let Some(mut st) = world.get_resource_mut::<SubtitleState>() {
            st.shown.clear();
        }
        return;
    }
    let sides: Vec<i8> = lines.iter().map(|l| side(world, l.direction)).collect();
    let want: Vec<(u64, String, i8)> = lines
        .iter()
        .zip(&sides)
        .map(|(l, s)| (l.run, l.text.clone(), *s))
        .collect();
    let root = match root {
        Some(r) => r,
        None => {
            let el = El::new()
                .class("screen")
                .with_style(|s| s.pick(Pick::Ignore))
                .child(El::new().id("subtitle_lines").class("col").with_style(|s| {
                    s.position(Position::Absolute)
                        .left(0.0)
                        .right(0.0)
                        .bottom(118.0)
                        .gap(6.0)
                        .align_items(Align::Center)
                        .justify(Justify::End)
                        .pick(Pick::Ignore)
                }));
            let spawned = screens::spawn_screen(
                world,
                Screen {
                    key: KEY.into(),
                    modal: false,
                    layer: 9,
                    closable: false,
                    ..Default::default()
                },
                &el,
            );
            match spawned.ok().and_then(|s| s.root) {
                Some(r) => {
                    world.init_resource::<SubtitleState>();
                    world.resource_mut::<SubtitleState>().shown.clear();
                    r
                }
                None => return,
            }
        }
    };
    let Some(list) = screens::find_in(world, root, "subtitle_lines") else {
        return;
    };
    // While a conversation is open its box holds the bottom of the screen: the other voices
    // go under the top edge instead of over its choices.
    let talking = {
        let mut q = world.query::<&crate::dialogue::DialogueScreen>();
        q.iter(world).next().is_some()
    };
    // Under another modal screen (a sheet, a bench) the lines would show through its scrim
    // across its key hints: they wait, unseen, until it closes.
    let covered = !talking && crate::screens::sheet_open(world);
    if let Some(mut n) = world.get_mut::<Node>(list) {
        let want_op = if covered { Some(0.0) } else { None };
        if n.style.opacity != want_op {
            n.style.opacity = want_op;
        }
        let (top, bottom) = if talking {
            (Some(Val::Px(84.0)), Some(Val::Auto))
        } else {
            (Some(Val::Auto), Some(Val::Px(118.0)))
        };
        if n.style.top != top || n.style.bottom != bottom {
            n.style.top = top;
            n.style.bottom = bottom;
        }
    }
    world.init_resource::<SubtitleState>();
    if world.resource::<SubtitleState>().shown != want {
        let theme = world.resource::<Theme>().clone();
        let gilt = crate::kit::active(world) == crate::kit::Preset::Meridian;
        let els: Vec<El> = lines
            .iter()
            .zip(&sides)
            .map(|(l, s)| line_el(l, *s, &theme, gilt))
            .collect();
        if el::replace_children(world, list, &els).is_ok() {
            world.resource_mut::<SubtitleState>().shown = want;
        }
    }
    let kids: Vec<Entity> = world
        .get::<Children>(list)
        .map(|c| c.iter().collect())
        .unwrap_or_default();
    for (e, l) in kids.into_iter().zip(&lines) {
        let a = opacity(l);
        if let Some(mut n) = world.get_mut::<Node>(e)
            && n.style.opacity != Some(a)
        {
            n.style.opacity = Some(a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(text: &str, age: f32, loud: f32) -> HeardLine {
        HeardLine {
            text: text.into(),
            speaker_name: "Kit Fenn".into(),
            age_s: age,
            secs: 3.0,
            loudness: loud,
            ..Default::default()
        }
    }

    #[test]
    fn the_two_newest_audible_lines_show_oldest_first() {
        let subs = Subtitles {
            lines: vec![
                heard("first", 2.5, 1.0),
                heard("too quiet", 0.1, 0.05),
                heard("second", 1.0, 0.8),
                heard("third", 0.2, 0.9),
            ],
            version: 1,
        };
        let shown: Vec<String> = pick(&subs).into_iter().map(|l| l.text).collect();
        assert_eq!(shown, ["second", "third"]);
    }

    #[test]
    fn lines_fade_in_and_out_and_dim_when_quiet() {
        assert_eq!(opacity(&heard("a", 0.0, 1.0)), 0.0);
        assert!((opacity(&heard("a", 1.0, 1.0)) - 1.0).abs() < 1e-5);
        assert!(opacity(&heard("a", 1.0, 0.2)) < 0.6);
        assert!(opacity(&heard("a", 2.9, 1.0)) < 0.5);
    }
}
