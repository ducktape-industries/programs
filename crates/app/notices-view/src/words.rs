//! What the list says, in the reader's tongue.
use view::design;
use view::methods::{HeldNotice, Session};
use view::prelude::*;

pub(crate) const NAME: Words = Words::new("Notifications", "알림");
pub(crate) const READ_ALL: Words = Words::new("Mark all read", "모두 읽음으로 표시");
pub(crate) const ALL_READ: Words = Words::new("All read", "모두 읽음");
pub(crate) const CLEAR_READ: Words = Words::new("Clear read", "읽은 알림 지우기");
pub(crate) const CLEARED: Words =
    Words::new("Read notifications cleared", "읽은 알림을 지웠습니다");
pub(crate) const LESS: Words = Words::new("Show less", "접기");
pub(crate) const SETTINGS: Words = Words::new("Notification settings", "알림 설정");
pub(crate) const TODAY: Words = Words::new("Today", "오늘");
pub(crate) const EARLIER: Words = Words::new("Earlier", "이전");
pub(crate) const NONE: Words = Words::new("No new notifications", "새 알림이 없어요");
pub(crate) const HERE: Words = Words::new("I’ll be here.", "전 여기 있을게요.");
pub(crate) const ELSEWHERE: Words = Words::new(
    "Your notifications aren’t listed here",
    "알림은 이 화면에 나오지 않아요",
);
pub(crate) const ELSEWHERE_HINT: Words = Words::new(
    "They are under the bell, or in the Notifications tab on a phone.",
    "종 아래에 있고, 폰에서는 알림 탭에 있어요.",
);

pub(crate) fn unread(count: usize) -> String {
    says!(format!("{count} unread"), format!("읽지 않음 {count}개"))
}

/// What a phone says under the name of the list: whose notices they are, and how many wait to be read
/// or that the network is out of reach.
pub(crate) fn caption(session: &Session, count: usize) -> String {
    let network = session.chain_id.split('#').next().unwrap_or_default();
    let stands = match (session.connected, count) {
        (false, _) => says!("reconnecting", "다시 연결하는 중").to_owned(),
        (true, 0) => String::new(),
        (true, count) => unread(count),
    };
    let said = [network, &stands];
    let said = said.into_iter().filter(|part| !part.is_empty());
    said.collect::<Vec<_>>().join(" · ")
}

/// Which day of the reader's a time in milliseconds is on.
pub(crate) fn day(at: u64) -> u64 {
    design::local(at) / 86_400_000
}

/// How long before `now` a time was: `now`, `3m`, `4h` of the same day, `Yesterday`, `5d`.
pub(crate) fn age(now: u64, at: u64) -> String {
    let nights = day(now).saturating_sub(day(at));
    match (now.saturating_sub(at) / 60_000, nights) {
        (0, _) => says!("now", "방금").to_owned(),
        (1..60, _) | (_, 0) => design::ago(now, at),
        (_, 1) => says!("Yesterday", "어제").to_owned(),
        (_, nights) => says!(format!("{nights}d"), format!("{nights}일")),
    }
}

/// [`age`] in a line of its own words: `5m ago`.
pub(crate) fn ago(now: u64, at: u64) -> String {
    let age = age(now, at);
    let nights = day(now).saturating_sub(day(at));
    match (now.saturating_sub(at) / 60_000, nights) {
        (0, _) => age,
        (60.., 1) => says!("yesterday", "어제").to_owned(),
        _ => says!(format!("{age} ago"), format!("{age} 전")),
    }
}

/// What the line under the newest of a thing's notices says, which shows the `more` others.
pub(crate) fn more(more: usize) -> String {
    says!(format!("{more} more"), format!("{more}개 더 보기"))
}

pub(crate) fn more_heard(more: usize, thing: &str) -> String {
    says!(
        format!("{more} more in {thing}"),
        format!("{more}개 더 보기, {thing}")
    )
}

pub(crate) fn less_heard(thing: &str) -> String {
    says!(format!("Show less in {thing}"), format!("접기, {thing}"))
}

/// A notice's title as a screen reader says it, `is_read` with all its line stands for.
pub(crate) fn heard(notice: &HeldNotice, is_read: bool) -> String {
    let title = &notice.title;
    match is_read {
        true => title.clone(),
        false => says!(format!("Unread. {title}"), format!("읽지 않음. {title}")),
    }
}

pub(crate) fn stands_for(count: u32) -> Option<String> {
    (count > 1).then(|| says!(format!("{count} notifications"), format!("알림 {count}개")))
}
