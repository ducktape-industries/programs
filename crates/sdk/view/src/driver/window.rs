//! What the host says of the window a view stands in: its theme, its size, a finger or a pointer, the
//! keys its shortcuts are heard by, the reader's hours and languages. All that a tick says of it is taken
//! in before `root`, the view, is told, once; what else the tick says is handed back.
use crate::{App, Theme, px, wire};

pub(super) fn hear(app: &mut App, root: u64, events: Vec<wire::Event>) -> Vec<wire::Event> {
    let mut others = Vec::with_capacity(events.len());
    app.update(|app| {
        let mut is_moved = false;
        for event in events {
            is_moved |= learn(app, root, event, &mut others);
        }
        if is_moved {
            app.notified(root);
        }
    });
    others
}

fn learn(app: &mut App, root: u64, event: wire::Event, others: &mut Vec<wire::Event>) -> bool {
    match event {
        wire::Event::Theme {
            dark,
            colours,
            strong,
        } => app.set_global(Theme::from_host(dark, &colours, strong)),
        wire::Event::InCard => {
            app.inner.in_card.set(true);
            app.inner.forget_kept();
        }
        wire::Event::Pointer { touch } => {
            if app.inner.touch.replace(touch) == touch {
                return false;
            }
            app.inner.forget_kept();
        }
        wire::Event::Viewport { width, height, rem } => {
            let side = |v: f32| px(if v.is_finite() { v.max(0.) } else { 0. });
            let viewport = gpui::size(side(width), side(height));
            let rem_is_a_size = rem.is_finite() && rem > 0.;
            let rem = px(if rem_is_a_size {
                rem
            } else {
                crate::design::ROOT as f32
            });
            let was_narrow = app.inner.is_narrow();
            app.inner.viewport.set(viewport);
            if app.inner.is_narrow() != was_narrow {
                app.inner.scopes.borrow_mut().everything_moved();
            }
            if app.inner.rem.replace(rem) == rem {
                return false;
            }
            app.inner.forget_kept();
        }
        wire::Event::Offset { minutes } => {
            crate::design::set_utc_offset(minutes);
            app.inner.forget_kept();
        }
        wire::Event::Locale { tags } => app.is_read_in(root, tags),
        wire::Event::Keys {
            command,
            shortcuts,
            mac,
        } => {
            let is_as_it_was = (app.inner.command_keys.replace(Some(command)) == Some(command))
                & (app.inner.mac_signs.replace(mac) == mac)
                & (app.inner.shortcuts.replace(shortcuts.clone()) == shortcuts);
            if is_as_it_was {
                return false;
            }
            app.inner.forget_kept();
        }
        other => {
            others.push(other);
            return false;
        }
    }
    true
}
