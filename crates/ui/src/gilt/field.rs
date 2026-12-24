//! A gilt text field: words the player types (a weaving's name, a save's name).
//!
//! `field(id, placeholder, bind, submit)` builds one; clicking it starts typing. While typing
//! the field takes the keyboard: typed text goes in, Backspace takes the last letter out,
//! Enter keeps the words (and sends `submit` as a [`UiEvent::Action`] with the field's id),
//! Escape puts back what was there. Keys pressed while typing reach neither the menus nor
//! the game's own keys (W, P, Space...), since [`typing_system`] runs between the input
//! events and the actions and forgets them. The words are kept in [`TextField::value`] and,
//! when `bind` is set, in [`UiData`] at that path.

use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use engine_core::prelude::*;
use engine_input::{ButtonInput, KeyCode, MouseButton, TextInput};
use serde::{Deserialize, Serialize};

use super::{bright, gold, gold_light, serif, tan, umber};
use crate::data::UiData;
use crate::draw::DrawCtx;
use crate::el::El;
use crate::input::{UiEvent, UiInputState};

/// The action a field's click sends (the field starts typing).
pub const EDIT: &str = "text_field.edit";

/// A field's words and how it takes them (`paint: "gilt_field"`).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TextField {
    pub value: String,
    /// Shown in italic while the field is empty.
    pub placeholder: String,
    /// The most letters it takes (0: 40).
    pub max_len: usize,
    /// A [`UiData`] path kept equal to the value ("" none).
    pub bind: String,
    /// Sent on Enter as an action, with the field's id ("" none).
    pub submit: String,
}

/// The field being typed in, what it held before, and the caret's clock.
#[derive(Resource, Debug, Default)]
pub struct Typing {
    pub field: Option<Entity>,
    before: String,
    pub blink: f32,
}

/// A field is taking the keyboard now (a game's own keys should wait).
pub fn typing(world: &World) -> bool {
    world
        .get_resource::<Typing>()
        .is_some_and(|t| t.field.is_some())
}

/// Starts typing in `e` (any entity with a [`TextField`], such as a slider whose value was
/// clicked): the keys go to it until Enter, Escape or a click elsewhere.
pub(crate) fn start_typing(world: &mut World, e: Entity) {
    let before = world
        .get::<TextField>(e)
        .map(|t| t.value.clone())
        .unwrap_or_default();
    let mut t = world.resource_mut::<Typing>();
    t.before = before;
    t.field = Some(e);
    t.blink = 0.0;
}

/// A text field of `width` x 46 px: `id` for its events, the words in italic while empty,
/// `bind` a data path to keep the words in, `submit` an action sent on Enter.
pub fn field(id: &str, width: f32, placeholder: &str, bind: &str, submit: &str) -> El {
    El::new()
        .id(id)
        .paint("gilt_field")
        .attach(
            "TextField",
            &TextField {
                placeholder: placeholder.into(),
                bind: bind.into(),
                submit: submit.into(),
                ..Default::default()
            },
        )
        .on_click(EDIT)
        .focusable(true)
        .with_style(move |s| s.size(width, 46.0))
}

/// Starts and ends typing, and takes the keys while it lasts (`PreUpdate`, after the input
/// events are applied and before the actions are read).
#[allow(clippy::too_many_arguments)]
pub fn typing_system(
    mut clicks: Local<MessageCursor<UiEvent>>,
    mut texts: Local<MessageCursor<TextInput>>,
    mut events: Option<ResMut<Messages<UiEvent>>>,
    text_in: Option<Res<Messages<TextInput>>>,
    mut typing: ResMut<Typing>,
    mut fields: Query<(&mut TextField, Option<&crate::node::UiId>)>,
    mut data: ResMut<UiData>,
    mut keys: Option<ResMut<ButtonInput<KeyCode>>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    hit: Option<Res<UiInputState>>,
    time: Option<Res<Time>>,
) {
    // A click on a field starts typing in it (the click came through last frame's UI).
    let started: Option<Entity> = events.as_deref().and_then(|m| {
        clicks
            .read(m)
            .filter_map(|e| match e {
                UiEvent::Action { action, entity, .. } if action == EDIT => *entity,
                _ => None,
            })
            .last()
    });
    let typed: String = text_in
        .as_deref()
        .map(|m| texts.read(m).map(|t| t.0.as_str()).collect())
        .unwrap_or_default();
    if let Some(f) = started
        && let Ok((t, _)) = fields.get(f)
    {
        typing.before = t.value.clone();
        typing.field = Some(f);
        typing.blink = 0.0;
        // What was typed with the click itself belongs to whatever had the keys then.
        return;
    }
    let Some(f) = typing.field else {
        return;
    };
    let Ok((mut t, ui_id)) = fields.get_mut(f) else {
        typing.field = None;
        return;
    };
    let (enter, escape, backspace) = keys.as_deref().map_or((false, false, false), |k| {
        (
            k.just_pressed(KeyCode::Enter) || k.just_pressed(KeyCode::NumpadEnter),
            k.just_pressed(KeyCode::Escape),
            k.just_pressed(KeyCode::Backspace),
        )
    });
    // A click somewhere else keeps the words and ends typing.
    let clicked_away = mouse
        .as_deref()
        .is_some_and(|b| b.just_pressed(MouseButton::Left))
        && hit.as_deref().is_none_or(|s| s.hit != Some(f));
    let dt = time
        .as_deref()
        .map_or(1.0 / 60.0, |t| t.real_delta_secs())
        .min(0.1);
    let max_len = if t.max_len == 0 { 40 } else { t.max_len };
    let mut value = t.value.clone();
    for c in typed.chars() {
        // Control characters (Enter's, Backspace's, Tab's) are handled as keys.
        if !c.is_control() && value.chars().count() < max_len {
            value.push(c);
        }
    }
    if backspace {
        value.pop();
    }
    let mut done = enter || clicked_away;
    if escape {
        value = typing.before.clone();
        done = true;
    }
    if t.value != value {
        t.value = value.clone();
    }
    if !t.bind.is_empty() && data.get_str(&t.bind) != Some(value.as_str()) {
        data.set(&t.bind, value);
    }
    typing.blink += dt;
    if done {
        typing.field = None;
    }
    if enter
        && !t.submit.is_empty()
        && let Some(m) = events.as_deref_mut()
    {
        m.write(UiEvent::Action {
            action: t.submit.clone(),
            id: ui_id.map(|i| i.0.clone()),
            alt: false,
            entity: Some(f),
        });
    }
    // The keys were the field's: nothing else sees them this frame (held ones stay quiet
    // until let go and pressed again).
    if let Some(k) = keys.as_deref_mut() {
        k.release_all();
        k.clear_frame();
    }
}

pub(super) fn paint_field(world: &mut World, e: Entity, ctx: &mut DrawCtx) {
    let Some(t) = world.get::<TextField>(e).cloned() else {
        return;
    };
    let (editing, blink) = world
        .get_resource::<Typing>()
        .map_or((false, 0.0), |ty| (ty.field == Some(e), ty.blink));
    let r = ctx.rect;
    let px = ctx.px;
    // The well: dark, a hairline round it, a gold rule along its foot.
    ctx.rect(
        r,
        umber().with_alpha(0.88),
        2.0 * px,
        1.0 * px,
        gold().with_alpha(0.35),
    );
    if editing {
        ctx.glow(
            Vec2::new(r.x + r.w * 0.5, r.y + r.h),
            r.w * 0.45,
            gold().with_alpha(0.12),
            1.2,
        );
    }
    let foot = r.y + r.h - 2.0 * px;
    ctx.line(
        Vec2::new(r.x + 2.0 * px, foot),
        Vec2::new(r.x + r.w - 2.0 * px, foot),
        if editing { 1.8 } else { 1.2 } * px,
        if editing { gold_light() } else { gold() },
        0.0,
    );
    let size = (r.h * 0.48).max(10.0 * px);
    let pad = 14.0 * px;
    let at = Vec2::new(r.x + pad, r.y + r.h * 0.5);
    let end = if t.value.is_empty() {
        if !editing && !t.placeholder.is_empty() {
            let mut spec = serif(&t.placeholder, size, 400, tan().with_alpha(0.6));
            spec.italic = true;
            let h = ctx.measure(&spec).y;
            ctx.label(&spec, at - Vec2::new(0.0, h * 0.5));
        }
        at.x
    } else {
        let spec = serif(&t.value, size, 400, bright());
        let wh = ctx.measure(&spec);
        ctx.label(&spec, at - Vec2::new(0.0, wh.y * 0.5));
        at.x + wh.x
    };
    // The caret: a fine gold upright, blinking.
    if editing && (blink * 1.9).fract() < 0.6 {
        let x = (end + 2.0 * px).min(r.x + r.w - pad * 0.5);
        ctx.line(
            Vec2::new(x, r.y + r.h * 0.24),
            Vec2::new(x, r.y + r.h * 0.76),
            1.6 * px,
            gold_light(),
            0.0,
        );
    }
}
