//! Chat's placeholders while a read is out: the room list's rows and a pane's messages as the
//! SDK's static shapes, laid out as the rows that replace them, on the desktop and the phone.
use view::design::placeholder::{self, ROWS, TITLE};
use view::design::{Ladder, Type};
use view::prelude::*;
use view::{Div, Stateful};

use crate::words;

// The room list's rows while the rooms are read, as a channel's row lays out
// (`sidebar.rs` `channel_button`): the lead column, then the name's bar, on the sidebar's ground.
pub(crate) fn sidebar_rooms(theme: &Theme) -> Stateful<Div> {
    let fill = theme.sidebar_raised;
    let body = Type::size(design::text::BODY);
    let shapes = div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .children((0..ROWS).map(move |_| {
            div()
                .flex()
                .w_full()
                .items_center()
                .gap(design::space::XXS)
                .min_h(design::size::CONTROL)
                .px(design::space::XXS)
                .child(design::lead(placeholder::bar(fill).size(body.size)))
                .child(placeholder::line(body, TITLE, fill).flex_1().min_w_0())
        }));
    placeholder::region("chat-sidebar-loading", words::LOADING_ROOMS, shapes)
}

// A pane's messages while they are read, as a message lays out (`message.rs` `card`): the
// author's face, then the author's line over the body's, the newest at the foot.
pub(crate) fn phone_rooms(theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let fill = theme.surface_raised;
    let (theme, ladder) = (*theme, *ladder);
    let shapes = div().flex().flex_col().children((0..ROWS).map(move |row| {
        design::row(format!("chat-rooms-loading-{row}"), &ladder, &theme)
            .child(design::lead(placeholder::bar(fill).size(ladder.icon_row)))
            .child(
                placeholder::line(ladder.body, TITLE, fill)
                    .flex_1()
                    .min_w_0(),
            )
    }));
    placeholder::region("chat-rooms-loading", words::LOADING_ROOMS, shapes)
}

// The phone's messages while they are read, as its rows lay out (`phone/message.rs`): the
// author's face in its column, then the author's line over the body's, the newest at the foot.
