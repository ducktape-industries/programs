//! Every word Pages shows, in one place.
use pages_contract::Kind;
use view::design;
use view::host::Ended;
use view::{Words, particle, says};

use crate::history::Content;

pub(crate) const PAGES: Words = Words::new("Pages", "페이지");
pub(crate) const NEW_PAGE: Words = Words::new("New page", "새 페이지");
pub(crate) const SEARCH: Words = Words::new("Search pages", "페이지 검색");
pub(crate) const CLEAR_SEARCH: Words = Words::new("Clear search", "검색어 지우기");
pub(crate) const SHARED: Words = Words::new("Shared", "공유 페이지");
pub(crate) const MINE: Words = Words::new("Mine", "내 페이지");
pub(crate) const NONE_YET: Words = Words::new("No pages here yet", "아직 페이지가 없습니다");
pub(crate) const READING_PAGES: Words =
    Words::new("Reading the pages", "페이지 목록을 불러오는 중");
pub(crate) const READING_PAGE: Words = Words::new("Reading the page", "페이지를 불러오는 중");
pub(crate) const SEARCHING: Words = Words::new("Searching", "찾는 중");
pub(crate) const NO_PAGES_MATCH: Words = Words::new("No pages match", "일치하는 페이지가 없습니다");
pub(crate) const MORE_PAGES: Words = Words::new("Show more pages", "페이지 더 보기");
pub(crate) const TRY_AGAIN: Words = Words::new("Try again", "다시 시도");
pub(crate) const UNTITLED: Words = Words::new(pages_contract::UNTITLED, "제목 없음");

pub(crate) fn shown_title(title: &str) -> String {
    match title.trim().is_empty() {
        true => UNTITLED.to_owned(),
        false => title.to_owned(),
    }
}

pub(crate) const SAVED: Words = Words::new("Saved", "저장됨");
pub(crate) const EDITED: Words = Words::new("Edited", "수정됨");
pub(crate) const SAVING: Words = Words::new("Saving", "저장 중");
pub(crate) const COMMENTS: Words = Words::new("Comments", "댓글");
pub(crate) const CLOSE: Words = Words::new("Close", "닫기");
pub(crate) const REMOVED: Words = Words::new("Removed", "지워짐");
pub(crate) const ADDED: Words = Words::new("Added", "추가됨");
pub(crate) const ADDED_AND_REMOVED: Words = Words::new("Added, then removed", "추가 후 지워짐");
pub(crate) const COMMENT: Words = Words::new("Comment", "댓글");
pub(crate) const HISTORY: Words = Words::new("History", "기록");
pub(crate) const NO_HISTORY: Words = Words::new("No edits yet", "아직 수정 기록이 없습니다");
pub(crate) const FREEZE_NOTE: Words = Words::new(
    "What this version is, @name to tell someone",
    "버전 설명 입력 · @이름으로 멘션",
);
pub(crate) const NEW: Words = Words::new("New", "새 변경 사항");
pub(crate) const BACK: Words = Words::new("Back", "뒤로");
pub(crate) const TURN_INTO: Words = Words::new("Turn into", "블록 종류 바꾸기");
pub(crate) const BOLD: Words = Words::new("Bold", "굵게");
pub(crate) const ITALIC: Words = Words::new("Italic", "기울임");
pub(crate) const STRIKE: Words = Words::new("Strikethrough", "취소선");
pub(crate) const CODE: Words = Words::new("Code", "코드");
pub(crate) const LINK: Words = Words::new("Link", "링크");
pub(crate) const LINK_ADDRESS: Words = Words::new("Link address", "링크 주소");
pub(crate) const COPY_LINK: Words = Words::new("Copy link address", "링크 주소 복사");
pub(crate) const CHANGE_LINK: Words = Words::new("Change link", "링크 바꾸기");
pub(crate) const UNLINK: Words = Words::new("Remove link", "링크 해제");
pub(crate) const LIST: Words = Words::new("Bulleted list", "글머리 기호 목록");
pub(crate) const TODO: Words = Words::new("To-do", "할 일");
pub(crate) const ADD_BLOCK: Words = Words::new("Add a block", "블록 추가");
pub(crate) const ADD_ROW: Words = Words::new("Add row", "행 추가");
pub(crate) const ADD_COLUMN: Words = Words::new("Add column", "열 추가");
pub(crate) const DELETE_ROW: Words = Words::new("Delete row", "행 지우기");
pub(crate) const DELETE_COLUMN: Words = Words::new("Delete column", "열 지우기");
pub(crate) const UNDO_DELETE: Words = Words::new("Undo delete", "지우기 취소");
pub(crate) const UNDO: Words = Words::new("Undo", "실행 취소");
pub(crate) const BLOCKS: Words = Words::new("Blocks", "블록");
pub(crate) const DRAG_TO_CHOOSE: Words = Words::new(
    "Drag from here to choose blocks",
    "여기서 드래그해 블록 선택",
);
pub(crate) const PAGES_TO_LINK: Words = Words::new("Pages to link", "연결할 페이지");
pub(crate) const PEOPLE: Words = Words::new("People", "사람");
pub(crate) const NO_MATCH: Words = Words::new("Nothing matches", "일치하는 항목이 없습니다");
pub(crate) const TYPE_HERE: Words = Words::new(
    "Type / for blocks, @ for people, [[ for pages",
    "/ 블록 추가 · @ 사람 멘션 · [[ 페이지 연결",
);
pub(crate) const IN_YOUR_OWN_WORDS: Words = Words::new("In your own words", "요청 내용 직접 쓰기");

pub(crate) fn ask_to_write_it(agent: &str) -> String {
    says!(
        format!("Or ask {agent} to write it"),
        format!("{agent}에게 페이지 작성을 요청해 보세요")
    )
}

pub(crate) fn say_what_to_keep(agent: &str) -> String {
    says!(
        format!("Write @{agent} and what you want on this page."),
        format!("@{agent} 뒤에 이 페이지에 담을 내용을 적으세요.")
    )
}

pub(crate) const TITLE: Words = Words::new("Title", "제목");
pub(crate) const RESIZE_COLUMN: Words = Words::new("Resize the column", "열 너비 조절");
pub(crate) const SCROLL_TABLE: Words =
    Words::new("Scroll the table sideways", "표를 옆으로 스크롤");
pub(crate) const GONE: Words =
    Words::new("This page no longer exists", "페이지를 찾을 수 없습니다");
pub(crate) const NOTHING_WRITTEN: Words =
    Words::new("Nothing is written here yet", "아직 작성된 내용이 없습니다");
pub(crate) const GONE_HINT: Words = Words::new(
    "It was deleted, or its link is wrong.",
    "페이지가 지워졌거나 링크가 잘못됐습니다.",
);
pub(crate) const NEVER_LANDED: Words = Words::new(
    "The last edit never reached the network",
    "마지막 수정 내용이 네트워크에 전달되지 않았습니다",
);
pub(crate) const MAY_HAVE_LANDED: Words = Words::new(
    "Someone changed the same words before it was known whether yours were saved, so look first",
    "내 수정 내용이 저장됐는지 확인하기 전에 다른 사람이 같은 부분을 고쳤습니다. 먼저 변경 사항을 확인하세요",
);

pub(crate) fn left_unsaved(title: &str, why: &str) -> String {
    let why = design::clause(why);
    says!(
        format!("{title} was not saved: {why}. Open it to find what you wrote and save it again."),
        format!(
            "{} 저장되지 않았습니다: {why}. 페이지를 열어 작성한 내용을 찾은 뒤 다시 저장하세요.",
            particle::subject(title)
        )
    )
}

/// Why what was asked of a program was not done, or that nobody can tell.
pub(crate) fn not_done(ended: &Ended) -> Option<String> {
    match ended {
        Ended::Refused(refusal) | Ended::Unsent(refusal) => Some(design::sentence(refusal)),
        ended => design::ended(ended),
    }
}

pub(crate) fn opens(name: &str) -> String {
    says!(format!("Open {name}"), format!("{name} 열기"))
}

pub(crate) const SUB_PAGE: Words = Words::new("Sub-page", "하위 페이지");
pub(crate) const EMBED: Words = Words::new("Embed", "임베드");
pub(crate) const COPY_MARKDOWN: Words = Words::new("Copy as markdown", "마크다운으로 복사");
pub(crate) const COPIED: Words = Words::new("Copied", "복사했습니다");
pub(crate) const NOTHING_TO_PASTE: Words = Words::new(
    "The clipboard gave no text or picture to paste",
    "클립보드에 붙여넣을 텍스트나 이미지가 없습니다",
);
pub(crate) const COPY_CODE: Words = Words::new("Copy code", "코드 복사");
pub(crate) const MORE_ACTIONS: Words = Words::new("More actions", "메뉴 더 보기");
pub(crate) const PAGE_ACTIONS: Words = Words::new("Page actions", "페이지 메뉴");

pub(crate) const WIDE: Words = Words::new("Wide page", "페이지 넓게 보기");
pub(crate) const DELETE_PAGE: Words = Words::new("Delete page", "페이지 지우기");
pub(crate) const DELETE_ASK: Words = Words::new(
    "Delete this page? You can bring it back later from Deleted pages. The pages under it are not deleted.",
    "이 페이지를 지울까요? 지운 뒤에도 ‘지운 페이지’에서 되살릴 수 있습니다. 하위 페이지는 지워지지 않습니다.",
);
pub(crate) const SLIDE_TO_DELETE: Words = Words::new("Slide to delete", "밀어서 지우기");
pub(crate) const DELETING: Words = Words::new("Deleting", "지우는 중");
pub(crate) const CANCEL: Words = Words::new("Cancel", "취소");
pub(crate) const DELETED_PAGES: Words = Words::new("Deleted pages", "지운 페이지");
pub(crate) const BRING_BACK: Words = Words::new("Bring back", "되살리기");
pub(crate) const OPEN: Words = Words::new("Open", "열기");

pub(crate) fn page_deleted(title: &str) -> String {
    says!(
        format!("“{title}” was deleted"),
        format!("‘{title}’ 페이지를 지웠습니다")
    )
}

pub(crate) fn page_is_back(title: &str) -> String {
    says!(
        format!("“{title}” is back"),
        format!("‘{title}’ 페이지를 되살렸습니다")
    )
}

pub(crate) fn brings_back(title: &str) -> String {
    says!(format!("Bring back {title}"), format!("{title} 되살리기"))
}

pub(crate) fn deleted_at(time: u64) -> String {
    let (day, clock) = (design::day(time), design::clock(time));
    says!(
        format!("Deleted {day}, {clock}"),
        format!("{day} {clock}에 지움")
    )
}

pub(crate) fn kind(kind: &Kind) -> String {
    match kind {
        Kind::Title => TITLE.to_owned(),
        Kind::Paragraph => says!("Text", "텍스트").to_owned(),
        Kind::Heading(level) => says!(format!("Heading {level}"), format!("제목 {level}")),
        Kind::Bullet { .. } => LIST.to_owned(),
        Kind::Numbered { number, .. } => says!(
            format!("Numbered list, {number}"),
            format!("번호 목록, {number}")
        ),
        Kind::Todo { .. } => TODO.to_owned(),
        Kind::Quote => says!("Quote", "인용").to_owned(),
        Kind::Callout(kind) if kind == "NOTE" => says!("Callout", "콜아웃").to_owned(),
        Kind::Callout(kind) => says!(
            format!("Callout, {}", kind.to_lowercase()),
            format!("콜아웃, {}", kind.to_lowercase())
        ),
        Kind::Toggle { .. } => says!("Toggle", "토글").to_owned(),
        Kind::Code { lang } if lang.is_empty() => CODE.to_owned(),
        Kind::Code { lang } => format!("{CODE}, {lang}"),
        Kind::Divider => says!("Divider", "구분선").to_owned(),
        Kind::Table { .. } | Kind::SizedTable { .. } | Kind::Row | Kind::Cell => TABLE.to_owned(),
        Kind::Image { .. } => IMAGE.to_owned(),
        Kind::Raw => says!("Markdown", "마크다운").to_owned(),
        Kind::Embed { .. } => EMBED.to_owned(),
    }
}

const TABLE: Words = Words::new("Table", "표");
pub(crate) const IMAGE: Words = Words::new("Image", "이미지");
pub(crate) const NOT_SHOWN: Words = Words::new(
    "This picture can't be shown here",
    "여기서는 이미지를 표시할 수 없습니다",
);
pub(crate) const NO_PICTURE_YET: Words =
    Words::new("No picture here yet", "아직 이미지가 없습니다");
pub(crate) const CHOOSE_PICTURE: Words = Words::new("Choose a picture", "이미지 선택");
pub(crate) const PUT_CLOSED: Words = Words::new(
    "The upload stopped before the network held the picture",
    "네트워크에 이미지가 저장되기 전에 업로드가 중단됐습니다",
);
pub(crate) const NO_PICTURE_HERE: Words = Words::new(
    "Pictures can't go in this page yet. Only you can open it, but everyone on the network could open the picture.",
    "이 페이지에는 아직 이미지를 넣을 수 없습니다. 페이지는 나만 열 수 있지만, 이미지를 넣으면 같은 네트워크에 있는 누구나 그 이미지를 열 수 있기 때문입니다.",
);
pub(crate) const NOT_YOUR_PAGE: Words = Words::new(
    "Only the person whose page this is can put a picture in it.",
    "이 페이지의 소유자만 이미지를 넣을 수 있습니다.",
);
const PUT: Words = Words::as_is("Put");
const IN_A_PAGE: Words = Words::as_is("in a page");
const TAKE_OUT: Words = Words::as_is("Take out");
const PLACE_GONE: Words = Words::as_is("whose place in its page is gone");

pub(crate) fn going_up(name: &str) -> String {
    says!(format!("{name} is going up"), format!("{name} 업로드 중"))
}

pub(crate) fn did_not_go_up(name: &str, why: &str) -> String {
    let why = design::clause(why);
    says!(
        format!("{name} did not go up: {why}."),
        format!("{name} 파일을 업로드하지 못했습니다. {why}.")
    )
}

pub(crate) fn did_not_go_up_to(title: &str, name: &str, why: &str) -> String {
    let why = design::clause(why);
    says!(
        format!("{name} did not go up to {title}: {why}."),
        format!("{title}에 {name} 파일을 업로드하지 못했습니다. {why}.")
    )
}

pub(crate) fn left_before(names: &[String]) -> String {
    let names = names.join(", ");
    says!(
        format!("The page was left before {names} could go in."),
        format!("페이지를 벗어나 다음 이미지를 넣지 못했습니다: {names}")
    )
}

pub(crate) fn not_pictures(names: &[String]) -> String {
    let every = names.join(", ");
    let are_none = match names {
        [name] => says!(
            format!("{name} is not a picture a page shows"),
            format!(
                "{} 페이지에서 지원하지 않는 파일 형식입니다",
                particle::topic(name)
            )
        ),
        _ => says!(
            format!("{every} are not pictures a page shows"),
            format!(
                "{} 페이지에서 지원하지 않는 파일 형식입니다",
                particle::topic(&every)
            )
        ),
    };
    says!(
        format!("{are_none}. A page shows PNG, JPEG, GIF, WebP and BMP."),
        format!("{are_none}. PNG, JPEG, GIF, WebP, BMP 이미지만 표시할 수 있습니다.")
    )
}

pub(crate) fn put_in_a_page(name: &str) -> String {
    format!("{PUT} {name} {IN_A_PAGE}")
}

pub(crate) fn out_of_a_page(name: &str) -> String {
    format!("{TAKE_OUT} {name}, {PLACE_GONE}")
}

pub(crate) fn block(kind: &str, text: &str) -> String {
    match text.trim() {
        "" => kind.to_owned(),
        text => format!("{kind}, {text}"),
    }
}

pub(crate) fn chosen(block: String, count: usize) -> String {
    match count {
        0 | 1 => block,
        many => design::heard([
            block,
            says!(
                format!("{} chosen", blocks(many)),
                format!("{} 선택됨", blocks(many))
            ),
        ]),
    }
}

pub(crate) fn changed(before: Option<&Content>, after: Option<&Content>) -> [String; 2] {
    let is_wordless = |held: &Content| held.text.trim().is_empty();
    let both = [before, after];
    if both.iter().flatten().all(|held| is_wordless(held)) {
        return both.map(|held| held.map(|held| wordless(&held.kind)).unwrap_or_default());
    }
    both.map(|held| held.map(|held| held.text.clone()).unwrap_or_default())
}

fn wordless(kind: &Kind) -> String {
    match kind {
        Kind::Paragraph => says!("Empty line", "빈 줄").to_owned(),
        Kind::Row => says!("Table row", "표 행").to_owned(),
        Kind::Cell => says!("Table cell", "표 셀").to_owned(),
        kind => self::kind(kind),
    }
}

pub(crate) fn or_kind(text: &str, kind: &Kind) -> String {
    match text.trim() {
        "" => self::kind(kind),
        text => text.to_owned(),
    }
}

pub(crate) fn table_row(line: usize, lines: usize) -> String {
    says!(
        format!("{TABLE}, row {} of {lines}", line + 1),
        format!("{TABLE}, {lines}행 중 {}행", line + 1)
    )
}

pub(crate) fn cell(line: usize, column: usize, head: &str) -> String {
    let (row, column) = (line + 1, column + 1);
    match (line, head.trim()) {
        (0, _) => says!(
            format!("Head of column {column}"),
            format!("{column}열 머리글")
        ),
        (_, "") => says!(
            format!("Row {row}, column {column}"),
            format!("{row}행 {column}열")
        ),
        (_, head) => says!(format!("{head}, row {row}"), format!("{head}, {row}행")),
    }
}

pub(crate) fn moved_under(above: Option<&str>) -> String {
    match above {
        Some(above) => says!(
            format!("Moved under {above}"),
            format!("{above} 아래로 옮겼습니다")
        ),
        None => says!("Moved to the top", "맨 위로 옮겼습니다").to_owned(),
    }
}
pub(crate) const WRITE_AT_END: Words =
    Words::new("Write at the end of the page", "페이지 끝에 쓰기");

pub(crate) fn pages_under(title: &str) -> String {
    says!(
        format!("Pages under {title}"),
        format!("{title}의 하위 페이지")
    )
}

pub(crate) const CONTENTS: Words = Words::new("Contents", "목차");

pub(crate) fn editing_here(name: &str) -> String {
    says!(
        format!("{name} is editing in this section"),
        format!("{} 이 섹션에서 편집 중입니다", particle::subject(name))
    )
}

pub(crate) fn written_by(name: &str) -> String {
    says!(format!("Written by {name}"), format!("{name} 작성"))
}

pub(crate) fn byline(author: &str, changer: Option<&str>) -> String {
    match changer {
        Some(changer) => says!(
            format!("Written by {author} · changed by {changer}"),
            format!("{author} 작성 · {changer} 수정")
        ),
        None => written_by(author),
    }
}

pub(crate) fn said_on(name: &str, block: &str, opening: &str) -> String {
    says!(
        format!("{name} commented on {block}: {opening}"),
        format!(
            "{} {block}에 댓글을 남겼습니다: {opening}",
            particle::subject(name)
        )
    )
}

pub(crate) fn commented(name: &str) -> String {
    says!(
        format!("{name} commented"),
        format!("{} 댓글을 남겼습니다", particle::subject(name))
    )
}

pub(crate) fn editing(name: &str) -> String {
    says!(
        format!("{name} is editing this block"),
        format!("{} 이 블록을 편집 중입니다", particle::subject(name))
    )
}

pub(crate) fn reading(name: &str) -> String {
    says!(
        format!("{name} is reading here"),
        format!("{} 이 부분을 읽고 있습니다", particle::subject(name))
    )
}

pub(crate) fn also_here(names: &[String]) -> String {
    says!(
        format!("Also here: {}", names.join(", ")),
        format!("함께 보는 사람: {}", names.join(", "))
    )
}

pub(crate) const HIDE_MY_PLACE: Words =
    Words::new("Hide where I am from others", "내가 보는 부분 숨기기");
pub(crate) const SHOW_MY_PLACE: Words =
    Words::new("Show others where I am", "내가 보는 부분 표시하기");

pub(crate) fn count(n: usize) -> String {
    n.to_string()
}

pub(crate) fn comments(n: usize) -> String {
    match n {
        1 => says!("1 comment", "댓글 1개").to_owned(),
        n => says!(format!("{n} comments"), format!("댓글 {n}개")),
    }
}

pub(crate) fn new_page_in(place: &str) -> String {
    says!(
        format!("{NEW_PAGE} in {place}"),
        format!("{place}에 {NEW_PAGE}")
    )
}

pub(crate) fn again_in(place: &str) -> String {
    says!(
        format!("{TRY_AGAIN} to read {place}"),
        format!("{place} 다시 불러오기")
    )
}

pub(crate) fn on(says: &str, block: &str) -> String {
    says!(format!("{says} on {block}"), format!("{block}의 {says}"))
}

pub(crate) fn version(n: u64) -> String {
    format!("v{n}")
}

pub(crate) fn view_version(n: u64) -> String {
    says!(
        format!("View {}", version(n)),
        format!("{} 보기", version(n))
    )
}

pub(crate) fn since_version(n: u64) -> String {
    says!(
        format!("Changes since {}", version(n)),
        format!("{} 이후 변경 사항", version(n))
    )
}

pub(crate) fn reading_since(n: u64) -> String {
    says!(
        format!("Reading what changed since {}", version(n)),
        format!("{} 이후 변경 사항을 불러오는 중", version(n))
    )
}

pub(crate) fn found_since(n: u64, changed: usize, is_edited: bool) -> String {
    let version = version(n);
    match (changed, is_edited) {
        (0, false) => says!(
            format!("Nothing has changed since {version}"),
            format!("{version} 이후 변경 사항이 없습니다")
        ),
        (0, true) => says!(
            format!("Nothing still on the page has changed since {version}"),
            format!("페이지에 남아 있는 내용은 {version} 이후 바뀌지 않았습니다")
        ),
        (some, _) => says!(
            format!("{} changed since {version}", blocks(some)),
            format!("{version} 이후 {} 변경됨", blocks(some))
        ),
    }
}

pub(crate) fn open_run(who: &str, blocks: &str) -> String {
    says!(
        format!("{who}, {blocks}: show what changed"),
        format!("{who}, {blocks}: 변경 사항 보기")
    )
}

pub(crate) fn go_to_change(said: &str) -> String {
    says!(
        format!("{said}: go to it in the page"),
        format!("{said}: 페이지에서 보기")
    )
}

pub(crate) fn freeze(n: u64) -> String {
    says!(format!("Freeze as v{n}"), format!("버전 저장: v{n}"))
}

pub(crate) fn blocks(n: usize) -> String {
    match n {
        1 => says!("1 block", "블록 1개").to_owned(),
        n => says!(format!("{n} blocks"), format!("블록 {n}개")),
    }
}

pub(crate) fn on_blocks(n: usize) -> String {
    match n {
        1 => says!("Nothing on the page yet. 1 comment on its blocks: open a block's count to read it.", "페이지 전체에 달린 댓글은 아직 없습니다. 블록에 댓글이 1개 있습니다. 해당 블록의 댓글 수를 눌러 읽어 보세요.")
            .to_owned(),
        n => says!(format!(
            "Nothing on the page yet. {n} comments on its blocks: open a block's count to read them."
        ), format!("페이지 전체에 달린 댓글은 아직 없습니다. 블록에 달린 댓글은 모두 {n}개입니다. 각 블록의 댓글 수를 눌러 읽어 보세요."
        )),
    }
}

pub(crate) const DISCUSSION: Words = Words::new("Discussion", "토론");
pub(crate) const RESIZE_SIDE: Words = Words::new("Resize the side panel", "옆 패널 크기 조절");
pub(crate) const RESIZE_COMMENTS: Words = Words::new("Resize the comments", "댓글 영역 높이 조절");
pub(crate) const FIND_IN_PAGE: Words = Words::new("Find in page", "페이지에서 찾기");
