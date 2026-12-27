//! The menu a right press, the Menu key, Shift+F10 or assistive tech's "show menu" opens on a
//! sidebar room: Open, Copy link and its details (`ui/room_menu.rs` draws it). Where a room
//! sits is moved in the sidebar's Workspace.
use view::Point;
use view::prelude::*;

use crate::{Chat, RoomMenu, links, words};

pub(crate) const ROOM_MENU: &str = "chat-room-menu";
const ROOMS_LIST: &str = "chat-sidebar-rooms-list";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RoomItem {
    Open,
    CopyLink(String),
    Details,
}

impl Chat {
    // What the menu of `room` offers, in order: the room, its link once
    // the session names a chain, and its details.
    pub(crate) fn room_items(&self, room: &str) -> Vec<RoomItem> {
        let link = links::channel_link(&self.session.chain_id, room, None);
        let mut items = vec![RoomItem::Open];
        items.extend(link.map(RoomItem::CopyLink));
        items.push(RoomItem::Details);
        items
    }

    pub(crate) fn open_room_menu(
        &mut self,
        room: String,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if at.is_some() {
            window.focus(ROOM_MENU);
        }
        self.room_menu = Some(RoomMenu {
            room,
            at,
            active: 0,
        });
        cx.notify();
    }

    pub(crate) fn place_room_menu(
        &mut self,
        row: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = &mut self.room_menu else {
            return;
        };
        if menu.at.is_none() {
            menu.at = Some(row.bottom_left());
            window.focus(ROOM_MENU);
            cx.notify();
        }
    }

    pub(crate) fn move_in_room_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.room_menu {
            menu.active = index;
            cx.notify();
        }
    }

    pub(crate) fn close_room_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.room_menu.take().is_some() {
            window.focus(ROOMS_LIST);
            cx.notify();
        }
    }

    pub(crate) fn run_room_item(
        &mut self,
        room: String,
        item: RoomItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match item {
            RoomItem::Open | RoomItem::Details => {
                self.room_menu = None;
                cx.notify();
            }
            _ => self.close_room_menu(window, cx),
        }
        match item {
            RoomItem::Open => self.choose(room, cx),
            RoomItem::CopyLink(link) => self.copy_room_link(link, cx),
            RoomItem::Details => {
                self.choose(room, cx);
                if self.details.is_none() {
                    self.toggle_details(cx);
                }
            }
        }
    }

    fn copy_room_link(&mut self, link: String, cx: &mut Context<Self>) {
        self.notice.clear();
        cx.notify();
        let copy = cx.host().ask::<ClipboardWrite>(link);
        cx.land(copy, |chat, copied, cx| {
            match copied {
                Ok(()) => chat.answers.give(words::LINK_COPIED, cx),
                Err(refusal) => chat.notice = design::sentence(&refusal),
            }
            cx.notify();
        })
        .detach();
    }
}

impl RoomItem {
    pub(crate) fn slug(&self) -> &'static str {
        match self {
            RoomItem::Open => "open",
            RoomItem::CopyLink(_) => "copy-link",
            RoomItem::Details => "details",
        }
    }

    pub(crate) fn label(&self) -> Words {
        match self {
            RoomItem::Open => Words::new("Open", "열기"),
            RoomItem::CopyLink(_) => words::COPY_LINK,
            RoomItem::Details => words::CHANNEL_DETAILS,
        }
    }

    pub(crate) fn glyph(&self) -> &'static str {
        match self {
            RoomItem::Open => "message-square",
            RoomItem::CopyLink(_) => "link",
            RoomItem::Details => "info",
        }
    }
}
