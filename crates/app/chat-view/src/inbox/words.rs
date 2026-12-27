//! Every sentence the desk shows.
use view::{Words, says};

pub(crate) const DESK: Words = Words::new("Inbox", "받은함");
pub(crate) const SAVED_MESSAGES: Words = Words::new("Saved messages", "저장한 메시지");
pub(crate) const SAVED_ACTIONS: Words = Words::new("Saved message actions", "저장한 메시지 메뉴");
pub(crate) const LOADING_SAVED: Words =
    Words::new("Reading what you saved", "저장한 메시지를 불러오는 중");
pub(crate) const NOTHING_SAVED: Words = Words::new("Nothing saved", "저장한 메시지가 없습니다");
pub(crate) const NOTHING_SAVED_DETAIL: Words = Words::new(
    "Save a message from its menu in any room, and it waits for you here.",
    "어느 방에서든 메뉴를 열어 메시지를 저장하면 여기에 모입니다.",
);
pub(crate) const WHAT_YOU_SAVED: Words = Words::new("what you saved", "저장한 메시지");
pub(crate) const REMOVED: Words = Words::new("Removed from Saved", "저장을 취소했습니다");
pub(crate) const UNDO: Words = Words::new("Undo", "실행 취소");
pub(crate) const REMOVE_FROM_SAVED: Words = Words::new("Remove from saved", "저장 취소");
pub(crate) const COPY_LINK: Words = Words::new("Copy link", "링크 복사");
pub(crate) const LINK_COPIED: Words = Words::new("Link copied", "링크를 복사했습니다");
pub(crate) const DELETED: Words = Words::new("This message was deleted.", "지워진 메시지입니다.");
pub(crate) const AGENT: Words = Words::new("Agent", "에이전트");

pub(crate) fn saved_ago(now: u64, then: u64) -> String {
    saved(&view::design::ago(now, then))
}

fn saved(ago: &str) -> String {
    says!(format!("Saved {ago}"), format!("{ago} 저장"))
}

pub(crate) fn saved_label(author: &str, place: &str, ago: &str) -> String {
    says!(
        format!("{author} in {place}, {}", saved(ago)),
        format!("{place}, 작성자 {author}, {}", saved(ago))
    )
}

pub(crate) fn saved_words(said: &str, file: Option<&str>) -> String {
    let file = file.map(|name| says!(format!("File {name}"), format!("파일 {name}")));
    view::design::heard([said.to_owned(), file.unwrap_or_default()])
}

pub(crate) fn open_in(place: &str) -> String {
    says!(format!("Open in {place}"), format!("{place}에서 열기"))
}

pub(crate) fn not_saved(said: &str) -> String {
    says!(
        format!("Saved didn't change: {said}"),
        format!("저장 목록을 변경하지 못했습니다: {said}")
    )
}
