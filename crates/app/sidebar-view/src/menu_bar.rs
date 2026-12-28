//! What the app's item in the computer's menu bar lists of the notices this device holds: whoever
//! rings the reader and what waits for them first, then what is unread, by the thing it is about.
//! The app draws the rows and opens the notice a press names.
use std::cmp::Reverse;

use view::methods::{
    HeldNotice, HeldNotices, HostMethods, Method as _, NoticeMenu, NoticeMenuPart, NoticeMenuRow,
    SetNotifyMenu, WatchNotifyHeld,
};
use view::prelude::*;

use crate::notifier::{SidebarNotices, log_refused};

#[cfg(test)]
mod tests;

const NEEDING_SHOWN: usize = 3;
const THINGS_SHOWN: usize = 4;
/// How many letters a row holds; the whole of it is its tip.
const LETTERS: usize = 40;

#[derive(Default)]
pub(crate) struct MenuBar {
    held: Vec<HeldNotice>,
    said: NoticeMenu,
}

/// Follows what is held where the computer has a menu bar, and nowhere else.
pub(crate) fn follow(cx: &mut Context<SidebarNotices>) {
    let hosted = cx.host().ask::<HostMethods>(());
    let answered = cx.hear(hosted, |_: &mut SidebarNotices, hosted, cx| {
        if !hosted.is_ok_and(|hosted| hosted.has(SetNotifyMenu::KIND)) {
            return;
        }
        cx.follow::<WatchNotifyHeld>((), |notices, item, cx| match item {
            Ok(item) => notices.menu_bar.hear(item, cx),
            Err(refused) => log_refused(cx, "what this device holds", &refused),
        })
        .detach();
    });
    answered.detach();
}

impl MenuBar {
    fn hear(&mut self, item: HeldNotices, cx: &Context<SidebarNotices>) {
        let is_replaced = |row: &HeldNotice| item.put.iter().any(|put| put.id == row.id);
        (self.held).retain(|row| !item.gone.contains(&row.id) & !is_replaced(row));
        self.held.extend(item.put);
        self.held.sort_by_key(|row| Reverse((row.at, row.id)));
        let menu = menu(&self.held);
        if self.said != menu {
            self.said = menu.clone();
            cx.host().notify::<SetNotifyMenu>(menu);
        }
    }
}

/// The menu of what is held, the newest first. What needs the reader stands apart from whatever is
/// under it, the app's own row too.
fn menu(held: &[HeldNotice]) -> NoticeMenu {
    let (needing, unread) = (needing(held), unread(held));
    let parts = match (needing.rows.is_empty(), unread.rows.is_empty()) {
        (true, true) => Vec::new(),
        (true, false) => vec![unread],
        (false, true) => vec![needing, NoticeMenuPart::default()],
        (false, false) => vec![needing, unread],
    };
    NoticeMenu { parts }
}

/// Who rings, the last to ring first, in the words of who they are; then what waits, the longest
/// waiting first, in the words of what it asks.
fn needing(held: &[HeldNotice]) -> NoticeMenuPart {
    let rings = held.iter().filter(|notice| notice.rings);
    let rings = rings.map(|notice| (notice, &notice.title));
    let waits = held.iter().rev();
    let waits = waits.filter(|notice| notice.waits & !notice.rings);
    let waits = waits.map(|notice| match notice.body.is_empty() {
        true => (notice, &notice.title),
        false => (notice, &notice.body),
    });
    let needing: Vec<_> = rings.chain(waits).collect();
    let more = needing.len().saturating_sub(NEEDING_SHOWN);
    let more = (more > 0).then(|| NoticeMenuRow {
        words: says!(format!("{more} more…"), format!("{more}개 더…")),
        ..NoticeMenuRow::default()
    });
    let rows = needing.into_iter().take(NEEDING_SHOWN);
    let rows = rows.map(|(notice, words)| NoticeMenuRow {
        since: Some(notice.at),
        ..row_of(notice, words)
    });
    NoticeMenuPart {
        title: says!("Needs you", "확인이 필요한 것").to_owned(),
        rows: rows.chain(more).collect(),
    }
}

/// What is unread of one thing, or of the notice itself where it is about none or asks for the reader.
fn is_about(one: &HeldNotice, other: &HeldNotice) -> bool {
    let of = |notice: &HeldNotice| {
        let is_of_a_thing = !notice.item.is_empty() & !notice.item_title.is_empty();
        is_of_a_thing & !notice.attention
    };
    let is_the_same = (&one.program, &one.item) == (&other.program, &other.item);
    of(one) & of(other) & is_the_same
}

fn unread(held: &[HeldNotice]) -> NoticeMenuPart {
    let mut things: Vec<(&HeldNotice, u32)> = Vec::new();
    for notice in held {
        if notice.read | notice.waits | notice.rings {
            continue;
        }
        let stands_for = notice.count.max(1);
        let thing = (things.iter_mut()).find(|(newest, _)| is_about(newest, notice));
        match thing {
            Some((_, count)) => *count += stands_for,
            None => things.push((notice, stands_for)),
        }
    }
    let rows = things.into_iter().take(THINGS_SHOWN);
    let rows = rows.map(|(newest, count)| {
        let words = match is_about(newest, newest) {
            true => &newest.item_title,
            false => &newest.title,
        };
        NoticeMenuRow {
            count,
            ..row_of(newest, words)
        }
    });
    NoticeMenuPart {
        title: says!("Unread", "읽지 않음").to_owned(),
        rows: rows.collect(),
    }
}

fn row_of(notice: &HeldNotice, words: &str) -> NoticeMenuRow {
    let said = [&notice.title, &notice.body];
    let said = said.into_iter().filter(|part| !part.is_empty());
    NoticeMenuRow {
        opens: Some(notice.id),
        words: clipped(words),
        tip: said.map(String::as_str).collect::<Vec<_>>().join(": "),
        ..NoticeMenuRow::default()
    }
}

fn clipped(words: &str) -> String {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    match words.chars().nth(LETTERS) {
        None => words,
        Some(_) => {
            let kept: String = words.chars().take(LETTERS - 1).collect();
            format!("{}…", kept.trim_end())
        }
    }
}
