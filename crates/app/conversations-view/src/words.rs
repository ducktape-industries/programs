//! What chat says, once: every sentence, status word, title and label
//! more than one place shows, in either tree. The model keeps the
//! sentences only it says (`names.rs`, `room.rs`, `actions.rs`, `search.rs`).

use view::nobody::Nobody;
use view::prelude::*;
use view::{design, particle};

use crate::session::Gate;
pub(crate) const UNFINISHED: Words = Words::new(
    "Unfinished work linked in this thread",
    "이 스레드에 연결된 미완료 작업",
);
pub(crate) const UNFOLD_UNFINISHED: Words =
    Words::new("Show all unfinished work", "미완료 작업 모두 보기");
pub(crate) const FOLD_UNFINISHED: Words = Words::new("Show only the first", "첫 번째만 보기");
pub(crate) const UNDER_WAY: Words = Words::new("Under way here", "여기서 진행 중");
pub(crate) const THIS_MESSAGE: Words = Words::new("This message", "이 메시지");
pub(crate) const SEND: Words = Words::new("Send", "보내기");
pub(crate) const SAVE: Words = Words::new("Save", "저장");
pub(crate) const CANCEL: Words = Words::new("Cancel", "취소");
pub(crate) const DISMISS: Words = Words::new("Dismiss", "닫기");
pub(crate) const RESTORE: Words = Words::new("Restore", "복원");
pub(crate) const QUOTE_MARK: Words = Words::as_is("Quoted message");
pub(crate) const QUOTED: Words = Words::new("Quoted message", "인용한 메시지");
pub(crate) const QUOTED_IS_GONE: Words =
    Words::new("Quoted message · unavailable", "인용한 메시지 · 볼 수 없음");
pub(crate) const UNNAMED_PLACE: Words = Words::new("Comments", "댓글");
pub(crate) const UNNAMED_ROOM: Words = Words::new("a room", "대화방");
pub(crate) const EDITED: Words = Words::new("edited", "수정됨");
pub(crate) const NEW_MESSAGES: Words = Words::new("New messages", "새 메시지");
pub(crate) const LATEST: Words = Words::new("Latest", "맨 아래로");
pub(crate) const SHOWS_ITS_ACTIONS: Words = Words::new(
    "Enter shows a message’s actions",
    "Enter를 누르면 메시지 메뉴가 열립니다",
);
pub(crate) const NEW_TOPIC: Words = Words::new("New", "새 글");
pub(crate) const OPENS_ITS_TOPIC: Words = Words::new(
    "Enter opens a topic beside the list",
    "Enter를 누르면 주제가 목록 옆에 열립니다",
);
pub(crate) const SENT: Words = Words::new("Sent", "보냈습니다");
const AGENT: Words = Words::new("agent", "에이전트");

/// What the way to the newest message shows, and its name: how many are `new` below the reader.
pub(crate) fn latest(new: usize) -> [String; 2] {
    if new == 0 {
        return [LATEST.into(), LATEST.into()];
    }
    says!(
        {
            let messages = design::plural(new as u64, "message", "messages");
            let messages = messages.replacen(' ', " new ", 1);
            [format!("{new} new"), format!("Go to {messages}")]
        },
        [
            format!("새 메시지 {new}개"),
            format!("새 메시지 {new}개로 가기"),
        ]
    )
}

pub(crate) fn said_by(author: &str, is_agent: bool, said: &str) -> String {
    match is_agent {
        true => format!("{author}, {AGENT}: {said}"),
        false => format!("{author}: {said}"),
    }
}

pub(crate) fn file_heard(file: &conversations_contract::message::Attachment) -> String {
    use view::file_preview::{Preview, Shows, of_type};
    let name = &file.name;
    match of_type(&file.content_type, name, Shows { svg: true }) {
        Preview::Sound if name == crate::voice::NAME => VOICE.to_owned(),
        Preview::Picture => says!(format!("Picture {name}"), format!("사진 {name}")),
        Preview::Video => says!(format!("Video {name}"), format!("동영상 {name}")),
        Preview::Sound => says!(format!("Sound {name}"), format!("오디오 {name}")),
        _ => says!(format!("File {name}"), format!("파일 {name}")),
    }
}

pub(crate) fn reactions(reactions: &[conversations_contract::Reaction]) -> Option<String> {
    let each = reactions.iter().map(|reaction| {
        let yours = match reaction.reacted_by_me {
            true => says!(" with yours", " (내 반응 포함)"),
            false => "",
        };
        format!("{} {}{yours}", reaction.count, reaction.emoji)
    });
    let each: Vec<String> = each.collect();
    (!each.is_empty()).then(|| {
        says!(
            format!("Reactions: {}", each.join(", ")),
            format!("반응: {}", each.join(", "))
        )
    })
}

pub(crate) fn replies_heard(replies: &str, is_unread: bool) -> String {
    match is_unread {
        true => says!(
            format!("{replies}, unread"),
            format!("{replies}, 읽지 않음")
        ),
        false => replies.to_owned(),
    }
}

pub(crate) fn unsent(count: usize, why: &str) -> String {
    match count {
        1 => not_sent(why),
        count => says!(
            format!("{count} messages not sent: {why}"),
            format!("보내지 못한 메시지 {count}개: {why}")
        ),
    }
}

pub(crate) fn files_attached(names: &[&str]) -> Option<String> {
    match names {
        [] => None,
        [name] => Some(says!(format!("{name} attached"), format!("{name} 첨부됨"))),
        names => Some(says!(
            format!("{} files attached", names.len()),
            format!("파일 {}개 첨부됨", names.len())
        )),
    }
}

pub(crate) fn typing(name: &str) -> String {
    says!(format!("{name} is {TYPING}"), format!("{name} {TYPING}"))
}

pub(crate) const APPROVE: Words = Words::new("Approve", "승인");
pub(crate) const DECLINE: Words = Words::new("Decline", "거절");
pub(crate) const DECLINED: Words = Words::as_is("Declined");
const APPROVED: Words = Words::as_is("Approved: ");
const APPLIED: Words = Words::as_is("applied");
const REFUSED: Words = Words::as_is("refused");
const UNANSWERED: Words = Words::as_is("sent, no answer yet");
const FRAME: Words = Words::as_is("frame");
pub(crate) const POST_OUTCOME: Words = Words::new("Post the outcome", "결과 올리기");
pub(crate) const ARGUMENTS: Words = Words::new("Arguments", "입력값");
pub(crate) const PROGRAM: Words = Words::new("Program", "프로그램");
pub(crate) const READING_PROPOSAL: Words =
    Words::new("Reading the proposed op", "제안한 작업을 불러오는 중");
pub(crate) const PROPOSAL_ABSENT: Words = Words::new(
    "The proposal's file is not in files.",
    "Files에 제안 파일이 없습니다.",
);
pub(crate) const PROPOSAL_NOT_TEXT: Words = Words::new(
    "The proposal's file does not read as text.",
    "제안 파일을 텍스트로 읽을 수 없습니다.",
);
pub(crate) const PROPOSAL_NO_PROGRAM: Words = Words::new(
    "The proposal names no program and no role.",
    "제안에 프로그램과 역할이 모두 빠져 있습니다.",
);

pub(crate) fn and_others(count: u64, more: bool) -> String {
    match (count, more) {
        (0, _) => says!("more", "더 보기").to_owned(),
        (_, true) => format!("{count}+"),
        (_, false) => format!("+{count}"),
    }
}

pub(crate) fn asked_ago(ago: &str) -> String {
    says!(format!("asked {ago} ago"), format!("{ago} 전에 요청"))
}

pub(crate) fn asked(when: &str) -> String {
    says!(format!("asked {when}"), format!("{when}에 요청"))
}

pub(crate) fn as_vote(role: &str) -> String {
    says!(
        format!("Sent as the validators' vote for the {role} role"),
        format!("{role} 역할에 대한 검증인 투표로 보냅니다")
    )
}

pub(crate) fn role_unbound(role: &str) -> String {
    says!(
        format!("No program fills the {role} role on this network."),
        format!("이 네트워크에는 {role} 역할을 맡은 프로그램이 없습니다.")
    )
}

pub(crate) fn role_fills(role: &str, program: &str) -> String {
    says!(
        format!("The {role} role is filled by {program}, not the program the proposal names."),
        format!("{role} 역할은 제안에 적힌 프로그램이 아니라 {program} 프로그램이 맡고 있습니다.")
    )
}

pub(crate) fn proposal_not_json(why: &str) -> String {
    says!(
        format!("The proposal is not {{program, op, why}} JSON: {why}"),
        format!("제안이 {{program, op, why}} 형식의 JSON이 아닙니다: {why}")
    )
}

pub(crate) fn proposed_op(program: &str, op: &str) -> String {
    says!(format!("{op} on {program}"), format!("{program}의 {op}"))
}

pub(crate) fn fact_label(label: &str) -> String {
    format!("{label}:")
}

pub(crate) fn named_account(name: &str, number: u64) -> String {
    format!("{name} (#{number})")
}

pub(crate) fn signed_as(name: &str, account: u64) -> String {
    says!(
        format!("Signed as you ({name}, #{account})"),
        format!("내 계정으로 서명 ({name}, #{account})")
    )
}

pub(crate) fn proposed_by(name: &str) -> String {
    says!(
        format!("Proposed by {name}"),
        format!("{} 제안", particle::subject(name))
    )
}

pub(crate) fn outcome_unposted(said: &str, why: &str) -> String {
    says!(
        format!("Sent, but its outcome did not post ({why}): {said}"),
        format!("보냈지만 결과를 올리지 못했습니다({why}): {said}")
    )
}

pub(crate) fn answers_unread(why: &str) -> String {
    says!(
        format!("Who answered is not read: {why}"),
        format!("누가 답했는지 확인하지 못했습니다: {why}")
    )
}

pub(crate) fn approved_vote(result: &str, frame: &str) -> String {
    format!("{APPROVED}{result} ({FRAME} {frame})")
}

fn carried_in(frame: Option<&str>) -> String {
    frame.map_or_else(String::new, |frame| format!(" ({FRAME} {frame})"))
}

pub(crate) fn approved_applied(frame: Option<&str>) -> String {
    format!("{APPROVED}{APPLIED}{}", carried_in(frame))
}

pub(crate) fn approved_refused(refusal: &Error) -> String {
    let why = Tongue::English.saying(|| design::sentence(refusal));
    format!("{APPROVED}{REFUSED}: {why}")
}

pub(crate) fn approved_in_doubt(frame: Option<&str>) -> String {
    format!("{APPROVED}{UNANSWERED}{}", carried_in(frame))
}

pub(crate) fn is_outcome(line: &str) -> bool {
    line == DECLINED.said() || line.starts_with(APPROVED.said())
}

pub(crate) const TODAY: Words = Words::new("Today", "오늘");
pub(crate) const STARTED_AGAIN: Words = Words::new("Started again", "다시 시작함");
pub(crate) const STARTED_AGAIN_CAPTION: Words = Words::new(
    "Closed messages above open once a device of yours that had them is back.",
    "위에서 열리지 않는 메시지는 해당 메시지가 저장된 내 기기가 다시 연결되면 열립니다.",
);
pub(crate) const YESTERDAY: Words = Words::new("Yesterday", "어제");
pub(crate) const NOTICE_MARK: &str = "●";
pub(crate) const COPY_CODE: Words = Words::new("Copy code", "코드 복사");
pub(crate) const COPIED_CODE: Words = Words::new("Code copied", "코드를 복사했습니다");
pub(crate) const RESIZE_THREAD: Words = Words::new("Resize the thread", "스레드 크기 조절");
pub(crate) const NOTICE_FOR: Words = Words::new("for", "받는 사람");

pub(crate) const CHAT: Words = Words::new("Chat", "채팅");

// someone answering in a room before they post: who, and what they say they are doing
pub(crate) const ANSWERING: Words = Words::new("is answering", "답하는 중");
pub(crate) const TYPING: Words = Words::new("typing", "입력 중");

pub(crate) fn answering(name: &str) -> String {
    format!("{name} {ANSWERING}")
}

// who is answering under a root, on its reply row in the channel
pub(crate) fn answering_under(names: &[String]) -> Option<(String, &'static str)> {
    match names {
        [] => None,
        [name] => Some((name.clone(), says!("is answering", "답하는 중"))),
        [names @ .., last] => Some((
            says!(
                format!("{} and {last}", names.join(", ")),
                format!("{}, {last}", names.join(", "))
            ),
            says!("are answering", "답하는 중"),
        )),
    }
}

pub(crate) fn busy(name: Option<&str>, height: Option<u64>) -> String {
    match (name, height) {
        (Some(name), Some(height)) => says!(
            format!("{name} is answering here since block {height}"),
            format!(
                "{} 블록 {height}부터 여기서 답하는 중",
                particle::subject(name)
            )
        ),
        (Some(name), None) => answering(name),
        (None, Some(height)) => says!(
            format!("since block {height}"),
            format!("블록 {height}부터")
        ),
        (None, None) => says!("Answering here", "여기서 답하는 중").to_owned(),
    }
}

pub(crate) const BREAK: Words = Words::new("Break", "‘답하는 중’ 해제");

pub(crate) fn account(number: u64) -> String {
    says!(format!("account {number}"), format!("계정 {number}"))
}

pub(crate) const THREAD: Words = Words::new("Thread", "스레드");
pub(crate) const LOADING_MESSAGES: Words = Words::new("Reading messages", "메시지를 불러오는 중");
pub(crate) const LOADING_THREAD: Words = Words::new("Reading the thread", "스레드를 불러오는 중");
pub(crate) const READING_REPLIES: Words = Words::new("Reading replies", "답글을 불러오는 중");
pub(crate) const LOADING_OLDER: Words =
    Words::new("Reading older messages", "이전 메시지를 불러오는 중");
pub(crate) const SHOW_OLDER: Words = Words::new("Show older messages", "이전 메시지 보기");
pub(crate) const SHOW_OLDER_REPLIES: Words = Words::new("Show older replies", "이전 답글 보기");
pub(crate) const NO_REPLIES: Words = Words::new("No replies yet", "아직 답글이 없습니다");
pub(crate) const NO_MESSAGES: Words = Words::new("No messages yet", "아직 메시지가 없습니다");
pub(crate) const SAY_THE_FIRST_THING: Words =
    Words::new("Say the first thing.", "첫 메시지를 남겨 보세요.");
pub(crate) const NOTHING_SAID: Words = Words::new(
    "Nobody has said anything here.",
    "아직 아무도 메시지를 남기지 않았습니다.",
);

pub(crate) fn no_tagged(tag: &str) -> String {
    says!(
        format!("No #{tag} posts yet"),
        format!("아직 #{tag} 태그가 달린 글이 없습니다")
    )
}

pub(crate) fn unreadable_room(why: &str) -> String {
    says!(
        format!("Couldn’t read this room: {why}"),
        format!("이 대화방을 불러오지 못했습니다: {why}")
    )
}

pub(crate) fn unreadable_thread(why: &str) -> String {
    says!(
        format!("Couldn’t read this thread: {why}"),
        format!("이 스레드를 불러오지 못했습니다: {why}")
    )
}

pub(crate) fn unreadable_session(why: &str) -> String {
    says!(
        format!("Couldn’t read the session: {why}"),
        format!("세션을 읽지 못했습니다: {why}")
    )
}

pub(crate) fn unreadable_names(why: &str) -> String {
    says!(
        format!("Couldn’t read who’s who, so people show without their names: {why}"),
        format!("사용자 정보를 불러오지 못해 이름이 표시되지 않습니다: {why}")
    )
}

pub(crate) const MESSAGE_DELETED: Words = Words::new("Message deleted", "지워진 메시지");

pub(crate) const NO_CONVERSATION: Words = Words::new("No conversation", "대화 없음");

pub(crate) const OPEN_A_CONVERSATION: Words = Words::new(
    "Open a conversation's link to read it here.",
    "대화 링크를 열면 여기에서 대화를 읽을 수 있습니다.",
);

pub(crate) fn gate(gate: &Gate) -> String {
    let said = match gate {
        Gate::Closed => says!(
            "This conversation takes no new messages. It keeps its history.",
            "이 대화에는 새 메시지를 보낼 수 없습니다. 이전 메시지는 그대로 남습니다."
        ),
        Gate::Sealed => SEALED_UNHEARD.said(),
        Gate::Nobody(Nobody::NoAccount) => {
            says!(
                "To send messages, create or join an account in Account. You can read this channel without an account.",
                "메시지를 보내려면 ‘계정’에서 새 계정을 만들거나 기존 계정에 참여하세요. 이 채널은 계정 없이도 읽을 수 있습니다."
            )
        }
        Gate::Nobody(Nobody::Locked) => {
            says!(
                "This device's key is locked. Unlock it to send messages. You can read this channel meanwhile.",
                "이 기기의 키가 잠겨 있습니다. 메시지를 보내려면 잠금을 해제하세요. 잠긴 상태에서도 이 채널은 읽을 수 있습니다."
            )
        }
        Gate::Nobody(Nobody::KeyFailed(why)) => {
            return says!(
                format!(
                    "This device's key could not be opened: {why}. You can read this channel meanwhile."
                ),
                format!(
                    "이 기기의 키를 열지 못했습니다: {why}. 그래도 이 채널은 읽을 수 있습니다."
                )
            );
        }
        Gate::Opening => "",
    };
    said.to_owned()
}

pub(crate) fn open_in(program: &str) -> String {
    says!(format!("Open in {program}"), format!("{program}에서 열기"))
}

pub(crate) fn open_thread(replies: &str) -> String {
    format!("{OPEN_THREAD}, {replies}")
}

pub(crate) fn with_unread_replies(name: &str) -> String {
    says!(
        format!("{name}, unread replies"),
        format!("{name}, 읽지 않은 답글")
    )
}

pub(crate) const NEW_MESSAGE: Words = Words::new("New message", "새 메시지");
pub(crate) const REPLY: Words = Words::new("Reply", "답글");
pub(crate) const EDITED_MESSAGE: Words = Words::new("Edited message", "수정한 메시지");
pub(crate) const UNSENT: Words = Words::new(
    "An earlier message wasn’t sent",
    "앞서 쓴 메시지를 보내지 못했습니다",
);

pub(crate) const MESSAGE_ACTIONS: Words = Words::new("Message actions", "메시지 메뉴");
pub(crate) const CLOSE_ACTIONS: Words = Words::new("Close message actions", "메시지 메뉴 닫기");
pub(crate) const WHO_REACTED: Words = Words::new("Who reacted", "반응한 사람");

pub(crate) fn who_chose(named: &[String], others: u64) -> String {
    let named = named.join(", ");
    match others {
        0 => named,
        _ if named.is_empty() => String::new(),
        others => says!(
            format!("{named} and {others} more"),
            format!("{named} 외 {others}명")
        ),
    }
}

pub(crate) fn open(name: &str) -> String {
    says!(format!("Open {name}"), format!("{name} 열기"))
}
pub(crate) const ADD_REACTION: Words = Words::new("Add reaction", "반응 추가");
pub(crate) const SAVE_MESSAGE: Words = Words::new("Save message", "메시지 저장");
pub(crate) const REMOVE_FROM_SAVED: Words = Words::new("Remove from saved", "저장 취소");
pub(crate) const SAVED: Words = Words::new("Saved", "저장됨");
pub(crate) const ADD_EMOJI: Words = Words::new("Add emoji", "이모지 추가");
pub(crate) const CUSTOM_EMOJI: Words = Words::new("Custom", "사용자 지정");
pub(crate) const NO_CUSTOM_EMOJI: Words =
    Words::new("No custom emoji yet", "아직 사용자 지정 이모지가 없습니다");
pub(crate) const SEALED_CUSTOM_EMOJI: Words = Words::new(
    "A sealed room takes standard emoji only",
    "봉인된 대화방에서는 기본 이모지만 쓸 수 있습니다",
);
pub(crate) const EMOJI_NAME: Words = Words::new("Emoji name", "이모지 이름");
pub(crate) const NOT_A_PICTURE: Words =
    Words::new("That file is not a picture", "이미지 파일이 아닙니다");
pub(crate) const NO_PICTURE: Words =
    Words::new("The picture could not be read", "이미지를 읽지 못했습니다");
pub(crate) const REPLY_IN_THREAD: Words = Words::new("Reply in thread", "스레드에 답글 쓰기");
pub(crate) const ALSO_TO_CHANNEL: Words = Words::new("Share to channel", "채널에도 보내기");
pub(crate) const IN_A_THREAD: Words = Words::new("Replied in a thread", "스레드에 답글을 남김");
pub(crate) const COPY_LINK: Words = Words::new("Copy link", "링크 복사");
pub(crate) const OPEN_SEPARATELY: Words = Words::new("Open separately", "따로 열기");
pub(crate) const HIDE: Words = Words::new("Hide", "접기");
pub(crate) const OPEN_THREAD: Words = Words::new("Open thread", "스레드 열기");
pub(crate) const HIDE_THREAD: Words = Words::new("Hide thread", "스레드 접기");

pub(crate) fn replies(count: u64) -> String {
    match count {
        0 => THREAD.to_owned(),
        count => says!(
            design::plural(count, "reply", "replies"),
            format!("답글 {}개", design::grouped(count))
        ),
    }
}

pub(crate) fn hide_replies(count: u64) -> String {
    match count {
        0 => HIDE_THREAD.to_owned(),
        count => does_to(&HIDE, &replies(count)),
    }
}

pub(crate) const EDIT_MESSAGE: Words = Words::new("Edit message", "메시지 수정");
pub(crate) const DELETE_MESSAGE: Words = Words::new("Delete message", "메시지 지우기");
pub(crate) const SLIDE_TO_DELETE: Words = Words::new("Slide to delete", "밀어서 지우기");
pub(crate) const DELETING: Words = Words::new("Deleting", "지우는 중");
pub(crate) const DELETE_QUESTION: Words =
    Words::new("Delete this message?", "이 메시지를 지울까요?");
pub(crate) const DELETE_LEAVES: Words = Words::new(
    "It leaves the room for everyone.",
    "대화방에서 누구도 이 메시지를 볼 수 없게 됩니다.",
);
pub(crate) const DELETE_ASKED: Words = Words::new(
    "Delete this message? It leaves the room for everyone.",
    "이 메시지를 지울까요? 대화방에서 누구도 이 메시지를 볼 수 없게 됩니다.",
);
pub(crate) const MESSAGE_LINK: Words = Words::new("message link", "메시지 링크");

pub(crate) fn copied(what: &str) -> String {
    says!(
        format!("Copied {what}"),
        format!("{} 복사했습니다", particle::object(what))
    )
}

pub(crate) const COPY: Words = Words::new("Copy", "복사");
pub(crate) const WRITTEN_COPIED: Words =
    Words::new("What you wrote is copied", "쓰신 내용을 복사했습니다");
pub(crate) const COPY_TEXT: Words = Words::new("Copy text", "텍스트 복사");
pub(crate) const COPY_QUOTE: Words = Words::new("Copy quote", "인용문 복사");
pub(crate) const QUOTE: Words = Words::new("Quote", "인용");
pub(crate) const QUOTE_MESSAGE: Words = Words::new("Quote message", "메시지 인용");
pub(crate) const EDIT: Words = Words::new("Edit", "수정");
pub(crate) const MORE: Words = Words::new("More", "더 보기");
pub(crate) const COPY_IMAGE: Words = Words::new("Copy image", "이미지 복사");
pub(crate) const IMAGE: Words = Words::new("image", "이미지");
pub(crate) const MESSAGE_TEXT: Words = Words::new("message text", "메시지 본문");
pub(crate) const EMOJI_CATEGORIES: Words = Words::new("Emoji categories", "이모지 종류");
pub(crate) const RECENT_EMOJI: Words = Words::new("Recent", "최근");
pub(crate) const SEARCH_EMOJI: Words = Words::new("Search emoji", "이모지 검색");
pub(crate) const SKIN_TONE: Words = Words::new("Skin tone", "피부색");
pub(crate) const FIND_EMOJI: Words =
    Words::new("Find an emoji to react with", "반응할 이모지 찾기");
pub(crate) const SKIN_TONES: [Words; 6] = [
    Words::new("No skin tone", "피부색 지정 안 함"),
    Words::new("Light skin tone", "밝은 피부색"),
    Words::new("Medium-light skin tone", "조금 밝은 피부색"),
    Words::new("Medium skin tone", "중간 피부색"),
    Words::new("Medium-dark skin tone", "조금 어두운 피부색"),
    Words::new("Dark skin tone", "어두운 피부색"),
];
pub(crate) const EMOJI: Words = Words::new("Emoji", "이모지");

pub(crate) const NO_EMOJI_MATCHES: Words = Words::new("No emoji matches", "검색 결과가 없습니다");

pub(crate) fn emoji_matching(count: usize) -> String {
    match count {
        0 => NO_EMOJI_MATCHES.to_owned(),
        count => says!(
            design::plural(count as u64, "match", "matches"),
            format!("{count}개 찾음")
        ),
    }
}

pub(crate) fn add_named(name: &str) -> String {
    says!(
        format!("Add :{name}: as custom emoji"),
        format!(":{name}: 사용자 지정 이모지로 추가")
    )
}

pub(crate) fn react_with(emoji: &str) -> String {
    says!(
        format!("React with {emoji}"),
        format!("{emoji} 반응 남기기")
    )
}

pub(crate) const ATTACH: Words = Words::new("Attach files", "파일 첨부");
pub(crate) const FROM_THIS_DEVICE: Words = Words::new("From this device", "이 기기에서");
pub(crate) const ALREADY_HERE: Words =
    Words::new("Already in this conversation", "이 대화에 있는 파일");
pub(crate) const NO_FILES_HERE: Words = Words::new("No files here yet", "아직 파일이 없습니다");
pub(crate) const DOWNLOAD: Words = Words::new("Download", "내려받기");
pub(crate) const DOWNLOADED: Words = Words::new("Downloaded", "내려받음");
pub(crate) const DETAILS: Words = Words::new("Details", "자세히 보기");
pub(crate) const SHOW_LESS: Words = Words::new("Show less", "접기");

fn lines(count: usize) -> String {
    match count {
        1 => says!("1 line", "1줄").to_owned(),
        count => says!(format!("{count} lines"), format!("{count}줄")),
    }
}

pub(crate) fn show_all_lines(count: usize) -> String {
    says!(
        format!("Show all {}", lines(count)),
        format!("{} 모두 보기", lines(count))
    )
}

pub(crate) fn snippet(count: usize, bytes: u64) -> String {
    format!("{} · {}", lines(count), size(bytes))
}

pub(crate) fn snippet_cut(count: usize, bytes: u64) -> String {
    says!(
        format!(
            "The first {} of {}: Download for the whole file",
            lines(count),
            size(bytes)
        ),
        format!(
            "전체 {} 중 첫 {}만 표시됩니다. 전체 파일을 보려면 내려받으세요",
            size(bytes),
            lines(count)
        )
    )
}

pub(crate) const PLAY: Words = Words::new("Play", "재생");
pub(crate) const STOP: Words = Words::new("Stop", "정지");
pub(crate) const PLAYING: Words = Words::new("Playing", "재생 중");
pub(crate) const PAUSE: Words = Words::new("Pause", "일시정지");
pub(crate) const VOICE: Words = Words::new("Voice message", "음성 메시지");
pub(crate) const SAY_A_VOICE: Words = Words::new("Record a voice message", "음성 메시지 녹음");
pub(crate) const RECORDING: Words =
    Words::new("Recording a voice message", "음성 메시지를 녹음하는 중");
pub(crate) const IS_RECORDING: Words = Words::new("Recording", "녹음 중");
pub(crate) const KEEP_VOICE: Words = Words::new("Stop and keep it", "녹음 멈추고 보관하기");
pub(crate) const DISCARD_VOICE: Words =
    Words::new("Discard the voice message", "음성 메시지 버리기");
pub(crate) const AWAITING_MICROPHONE: Words =
    Words::new("Waiting for the microphone", "마이크 사용 대기 중");
pub(crate) const MICROPHONE_OFF: Words = Words::new(
    "The microphone is off for this app.",
    "이 앱에 마이크 사용 권한이 없습니다.",
);
pub(crate) const MICROPHONE_BUSY: Words = Words::new(
    "Another app is using the microphone.",
    "다른 앱이 마이크를 사용하고 있습니다.",
);
pub(crate) const NO_MICROPHONE: Words =
    Words::new("No microphone is connected.", "연결된 마이크가 없습니다.");
pub(crate) const MICROPHONE_GONE: Words = Words::new(
    "The microphone was disconnected.",
    "마이크 연결이 끊어졌습니다.",
);
pub(crate) const MICROPHONE_FAILED: Words =
    Words::new("The microphone did not start.", "마이크를 켜지 못했습니다.");
pub(crate) const OPEN_SETTINGS: Words = Words::new("Open settings", "설정 열기");
pub(crate) const NOTHING_HEARD: Words =
    Words::new("Nothing was recorded.", "녹음된 내용이 없습니다.");
pub(crate) const VOICE_FAILED: Words = Words::new(
    "This sound can’t be played here.",
    "여기서는 이 오디오를 재생할 수 없습니다.",
);
pub(crate) const VOICE_LOST: Words = Words::new(
    "The recording is gone. Record it again.",
    "녹음한 내용이 사라졌습니다. 다시 녹음하세요.",
);
pub(crate) const WRITE_DOWN: Words = Words::new("Write down the words", "글로 옮기기");
pub(crate) const WRITING_DOWN: Words = Words::new("Writing down the words", "글로 옮기는 중");
pub(crate) const NO_WORDS: Words = Words::new("No words in it", "말소리가 없습니다");
pub(crate) const NOT_WRITTEN_DOWN: Words = Words::new(
    "The words could not be written down.",
    "글로 옮기지 못했습니다.",
);

pub(crate) fn lasted(ms: u64) -> String {
    let seconds = ms / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub(crate) fn lasts(ms: u64) -> String {
    lasted(ms.next_multiple_of(1000))
}
pub(crate) const VIDEO_UNSUPPORTED: Words = Words::new(
    "This device doesn't play videos here yet: Download it to watch it.",
    "이 기기에서는 아직 대화 안에서 동영상을 재생할 수 없습니다. 내려받아 시청하세요.",
);
pub(crate) const VIDEO_FAILED: Words =
    Words::new("The video didn't play.", "동영상을 재생하지 못했습니다.");
pub(crate) const OPEN_IN_FILES: Words = Words::new("Open in Files", "Files에서 열기");
pub(crate) const UPLOADING: Words = Words::new("Uploading", "올리는 중");
pub(crate) const PUT_CLOSED: Words = Words::new(
    "The upload stopped before the network held the file",
    "네트워크에 파일이 저장되기 전에 업로드가 중단됐습니다",
);
pub(crate) const NOT_THERE: Words = Words::new("The file isn’t there", "파일이 없습니다");
/// Drawn while a pick is open, which covers it, and after that until the files are on this device: a
/// photo may still have to come from the cloud.
pub(crate) const GETTING_PICKED: Words =
    Words::new("Getting what you picked", "고른 파일을 가져오는 중");
pub(crate) const OPENING: Words = Words::new("Opening", "여는 중");
pub(crate) const OPENING_THE_THREAD: Words = Words::new("Opening the thread", "스레드를 여는 중");
pub(crate) const FILE_FAILED: Words =
    Words::new("Couldn’t read the file", "파일을 읽지 못했습니다");
pub(crate) const FILE_MISSING: Words = Words::new("Missing from files", "Files에 없음");
pub(crate) const NOT_LANDED: Words = Words::new(
    "No block took the upload in time: remove it and attach it again",
    "업로드가 제때 블록에 반영되지 않았습니다. 파일을 빼고 다시 첨부하세요",
);

pub(crate) fn does_to(does: &str, name: &str) -> String {
    says!(format!("{does} {name}"), format!("{name} {does}"))
}

pub(crate) fn with_state(name: &str, state: Option<&str>) -> String {
    match state {
        Some(state) => format!("{name}, {state}"),
        None => name.to_owned(),
    }
}

pub(crate) fn uploading((sent, all): (u64, u64)) -> String {
    let percent = match all {
        0 => 100,
        all => sent.min(all) * 100 / all,
    };
    says!(
        format!("Uploading {percent}%"),
        format!("올리는 중 {percent}%")
    )
}

pub(crate) fn remove_file(name: &str) -> String {
    says!(format!("Remove {name}"), format!("{name} 빼기"))
}

pub(crate) fn attach_files_again(files: usize) -> String {
    match files {
        1 => says!("Attach again", "다시 첨부").to_owned(),
        files => says!(
            format!("Attach {files} files again"),
            format!("파일 {files}개 다시 첨부")
        ),
    }
}

const ATTACHES: Words = Words::as_is("Attach");
const TO_A_MESSAGE: Words = Words::as_is("to a chat message");
const TAKES: Words = Words::as_is("Take");
const OUT_OF_A_DRAFT: Words = Words::as_is("out of a chat draft");

pub(crate) fn attached(name: &str) -> String {
    format!("{ATTACHES} {name} {TO_A_MESSAGE}")
}

pub(crate) fn refused_beside(refused: &conversations_contract::Refused) -> String {
    let names: Vec<&str> = (refused.files.iter())
        .map(|path| path.rsplit('/').next().unwrap_or(path))
        .collect();
    match names.is_empty() {
        true => says!(
            format!("No one was told of this message: {}", refused.why),
            format!(
                "이 메시지의 알림을 아무에게도 보내지 못했습니다: {}",
                refused.why
            )
        ),
        false => says!(
            format!("{} is still in Files: {}", names.join(", "), refused.why),
            format!(
                "{} 파일이 Files에 남아 있습니다: {}",
                names.join(", "),
                refused.why
            )
        ),
    }
}

pub(crate) fn unattached(name: &str) -> String {
    format!("{TAKES} {name} {OUT_OF_A_DRAFT}")
}

pub(crate) fn not_up(name: &str, why: &str) -> String {
    says!(
        format!("{name} didn’t upload: {why}"),
        format!("{name} 업로드 실패: {why}")
    )
}

pub(crate) fn not_up_because(why: &str, path: &str) -> String {
    why.replace(path, says!("this file", "이 파일"))
}

pub(crate) const SENDING: Words = Words::new("Sending", "보내는 중");
pub(crate) const SENT_ENCRYPTED: Words = Words::new("Sent · Encrypted", "보냄 · 암호화됨");
pub(crate) const ENCRYPTED: Words = Words::new("Encrypted", "암호화됨");
pub(crate) const ENCRYPTION: Words = Words::new("Encryption details", "암호화 정보");
pub(crate) const DOES_NOT_OPEN: Words = Words::new(
    "🔒 This message doesn't open on this device",
    "🔒 이 기기에서는 이 메시지를 열 수 없습니다",
);
pub(crate) const YOU_WROTE: Words = Words::new("You wrote", "내가 쓴 글");
pub(crate) const ENCRYPTED_MESSAGE: Words = Words::new("Encrypted message", "암호화된 메시지");
pub(crate) const ENCRYPTED_NOT_FOUND: Words = Words::new(
    "Encrypted message not found.",
    "암호화된 메시지를 찾지 못했습니다.",
);
pub(crate) const LOADING_ENCRYPTED: Words =
    Words::new("Loading encrypted message", "암호화된 메시지를 불러오는 중");
pub(crate) const PUBLIC_KEYS: Words =
    Words::new("Public keys in this conversation", "이 대화의 공개 키");

pub(crate) fn public_key_of(who: &str) -> String {
    says!(format!("public key of {who}"), format!("{who}의 공개 키"))
}

pub(crate) fn wrote(author: &str) -> String {
    says!(
        format!("{author} wrote"),
        format!("{} 씀", particle::subject(author))
    )
}

pub(crate) fn opens_the_card_of(spoken: &str) -> String {
    says!(
        format!("Open {spoken}’s card"),
        format!("{spoken} 카드 열기")
    )
}

pub(crate) const ATTACHING: Words = Words::new("Attaching files", "파일을 첨부하는 중");
pub(crate) const CHECKING: Words = Words::new("Checking it went through", "전송 여부 확인 중");
pub(crate) const NOT_SENT: Words = Words::new("Not sent", "보내지 못함");
pub(crate) const NOT_CONFIRMED: Words = Words::new("Not confirmed", "확인되지 않음");
pub(crate) const MAY_BE_SENT: Words = Words::new(
    "Nothing can say whether this post went out. Sending it again never posts it twice.",
    "메시지 전송 여부를 알 수 없습니다. 다시 보내도 같은 메시지가 두 번 올라가지는 않습니다.",
);
pub(crate) const NEVER_TWICE: Words = Words::new(
    "Sending it again never posts it twice.",
    "다시 보내도 같은 메시지가 두 번 올라가지는 않습니다.",
);
pub(crate) const SEND_AGAIN: Words = Words::new("Send again", "다시 보내기");
pub(crate) const DISCARD: Words = Words::new("Discard", "버리기");
pub(crate) const PICK_AGAIN: Words = Words::new("Choose the file again.", "파일을 다시 고르세요.");
pub(crate) const STOPPED_BEFORE_SENDING: Words = Words::new(
    "Sending stopped before the post went out.",
    "메시지를 보내기 전에 전송이 중단됐습니다.",
);
pub(crate) const ATTACHED_SEND_AGAIN: Words = Words::new(
    "The files are attached. Send it again.",
    "파일을 첨부했습니다. 다시 보내세요.",
);
pub(crate) const ACCOUNT_CHANGED: Words = Words::new(
    "The account changed before the post went out.",
    "메시지를 보내기 전에 계정이 바뀌었습니다.",
);
pub(crate) const NOT_REGISTERED: Words = Words::new(
    "The post wasn’t registered in time.",
    "메시지가 제때 등록되지 않았습니다.",
);

pub(crate) fn not_sent(why: &str) -> String {
    says!(
        format!("Not sent: {why}"),
        format!("보내지 못했습니다: {why}")
    )
}

pub(crate) fn attach_again(name: &str) -> String {
    says!(format!("Attach {name} again"), format!("{name} 다시 첨부"))
}

pub(crate) fn pick_file(name: &str) -> String {
    says!(
        format!("Choose {name}."),
        format!("{} 고르세요.", particle::object(name))
    )
}

pub(crate) fn link_sized(status: u16, content_type: Option<&str>, total: Option<u64>) -> String {
    let kind = content_type.unwrap_or(says!("Unknown type", "알 수 없는 종류"));
    let answered = (200..300).contains(&status);
    match (answered, total) {
        (true, Some(total)) => format!("{kind} · {}", size(total)),
        (true, None) => kind.to_owned(),
        (false, _) => says!(
            format!("The link answered {status}"),
            format!("링크 응답 코드: {status}")
        ),
    }
}

const KILO: Words = Words::as_is("KB");
const MEGA: Words = Words::as_is("MB");

pub(crate) fn size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    match bytes {
        1 => says!("1 byte", "1바이트").to_owned(),
        bytes if bytes < KB => says!(format!("{bytes} bytes"), format!("{bytes}바이트")),
        bytes if bytes < MB => format!("{:.1} {KILO}", bytes as f64 / KB as f64),
        bytes => format!("{:.1} {MEGA}", bytes as f64 / MB as f64),
    }
}

pub(crate) fn program_burst(
    program: &str,
    count: usize,
    failures: usize,
    expanded: bool,
) -> String {
    if expanded {
        return says!("Hide messages", "메시지 접기").into();
    }
    let failed = match failures {
        0 => String::new(),
        count => says!(format!(" · {count} failed"), format!(" · {count}개 실패")),
    };
    says!(
        format!("{program} · {count} messages{failed}"),
        format!("{program} · 메시지 {count}개{failed}")
    )
}

pub(crate) fn agents_burst(names: &[String], count: usize) -> String {
    let messages = says!(
        design::plural(count as u64, "message", "messages"),
        format!("메시지 {count}개")
    );
    format!("{}, {messages}", design::listed(names))
}

pub(crate) const PREVIOUS_FILE: Words = Words::new("Previous", "이전");
pub(crate) const NEXT_FILE: Words = Words::new("Next", "다음");
pub(crate) const ZOOM_IN: Words = Words::new("Zoom in (+)", "확대(+)");
pub(crate) const ZOOM_OUT: Words = Words::new("Zoom out (-)", "축소(-)");
pub(crate) const FIT: Words = Words::new("Fit", "화면에 맞추기");
pub(crate) const CLOSE_GALLERY: Words = Words::new("Close gallery", "갤러리 닫기");
pub(crate) fn of_files(at: usize, files: usize) -> String {
    says!(format!("{at} of {files}"), format!("{files}개 중 {at}번째"))
}

pub(crate) const FILE_SHOWN: Words = Words::new("File shown", "보고 있는 파일");

pub(crate) fn zoomed(factor: f32) -> String {
    says!(
        format!("Zoom {:.0}%", factor * 100.),
        format!("배율 {:.0}%", factor * 100.)
    )
}

pub(crate) fn not_drawn(name: &str) -> String {
    says!(
        format!("{name} can't be shown here. Download it to open it elsewhere."),
        format!("{name}: 여기서는 볼 수 없습니다. 내려받아 다른 곳에서 여세요.")
    )
}

pub(crate) fn downloaded(name: &str) -> String {
    says!(
        format!("{DOWNLOADED} {name}"),
        format!("{name} {DOWNLOADED}")
    )
}

pub(crate) const SEALED_NO_FILES: Words = Words::new(
    "Files can't be sent in a sealed conversation yet",
    "봉인된 대화에는 아직 파일을 보낼 수 없습니다",
);

pub(crate) const HANDED_UNSENT: Words = Words::new(
    "This message wasn't sent: what sends this conversation's posts didn't answer. Try again.",
    "이 대화의 전송 요청에 응답이 없어 메시지를 보내지 못했습니다. 다시 시도하세요.",
);

pub(crate) const SEALED_UNHEARD: Words = Words::new(
    "This conversation is sealed, and this view writes no sealed message.",
    "봉인된 대화입니다. 이 화면에서는 봉인된 메시지를 쓸 수 없습니다.",
);
pub(crate) const SEAL_UNREAD: Words = Words::new(
    "Couldn't check whether this conversation is sealed, so nothing was sent. Try again.",
    "봉인된 대화인지 확인하지 못해 보내지 않았습니다. 다시 시도하세요.",
);
pub(crate) const SEALED_NO_EDIT: Words = Words::new(
    "Sealed messages can't be edited",
    "봉인된 메시지는 수정할 수 없습니다",
);

pub(crate) fn joined(by: Option<&str>) -> String {
    match by {
        Some(by) => says!(
            format!("joined the channel, added by {by}"),
            format!("채널에 들어왔습니다 ({} 추가함)", particle::subject(by))
        ),
        None => says!("joined the channel", "채널에 들어왔습니다").to_owned(),
    }
}

pub(crate) const REPORTS: Words = Words::new("Reports", "신고");
pub(crate) const READING_REPORTS: Words = Words::new("Reading the reports", "신고를 불러오는 중");
pub(crate) const NO_REPORTS: Words = Words::new("No reports", "신고가 없습니다");
pub(crate) const NEW: Words = Words::new("New", "새 신고");
pub(crate) const SETTLED: Words = Words::new("Settled", "처리됨");
pub(crate) const OPEN_MESSAGE: Words = Words::new("Open message", "메시지 열기");
pub(crate) const DELETE_THIS_MESSAGE: Words =
    Words::new("Delete this message?", "이 메시지를 지울까요?");
pub(crate) const REPORTED_DELETED: Words =
    Words::new("The message is deleted.", "메시지가 지워졌습니다.");
pub(crate) const REPORTED_IS_DELETED: Words = Words::new("Message deleted", "지워진 메시지");
pub(crate) const MARK_SETTLED: Words = Words::new("Mark settled", "처리 완료로 표시");
pub(crate) const WHAT_SETTLING_DOES: Words = Words::new(
    "Settling it clears the notice for everyone.",
    "처리하면 모두의 알림에서 이 신고가 사라집니다.",
);

pub(crate) fn no_reports(network: &str) -> String {
    says!(
        format!("What people report on {network} shows here, and you are told when it does."),
        format!("{network}에 새 신고가 들어오면 여기에 표시되고 알림이 옵니다.")
    )
}

pub(crate) fn report_heard(title: &str, stands: &str, by: &str, ago: &str) -> String {
    format!("{title}, {stands}, {by}, {ago}")
}

pub(crate) fn as_reported(by: &str) -> String {
    says!(
        format!("As it stood when {by} reported it"),
        format!("{} 신고했을 때의 내용", particle::subject(by))
    )
}

pub(crate) fn note_of(by: &str) -> String {
    says!(format!("{by}’s note"), format!("{by}의 메모"))
}

pub(crate) fn reported(by: &str, ago: &str, place: Option<&str>) -> String {
    let place = place.map_or_else(String::new, |place| {
        says!(format!(" · in {place}"), format!(" · {place}"))
    });
    says!(
        format!("Reported by {by} · {ago}{place}"),
        format!("{} 신고 · {ago}{place}", particle::subject(by))
    )
}

pub(crate) fn settled(by: &str, ago: &str) -> String {
    says!(
        format!("Settled by {by} · {ago}"),
        format!("{} 처리 · {ago}", particle::subject(by))
    )
}

pub(crate) fn what_the_delete_does(network: &str, name: &str) -> String {
    says!(
        format!(
            "You run {network}, so this takes {name}’s message down for everyone. Its place in the room stays."
        ),
        format!(
            "{network} 운영자로서 {name}의 메시지를 지우면 모두의 화면에서 내용이 사라지고 대화방에는 자리만 남습니다."
        )
    )
}

pub(crate) const WRITING: Words = Words::new("Writing", "쓰는 중");
pub(crate) const WORKING: Words = Words::new("Working", "작업 중");
pub(crate) const WAITING: Words = Words::new("Waiting", "기다리는 중");
pub(crate) const STOPPED: Words = Words::new("Stopped", "멈춤");
pub(crate) const MODEL_DID_NOT_ANSWER: Words =
    Words::new("The model did not answer.", "모델이 답하지 않았습니다.");
pub(crate) const TRY_AGAIN: Words = Words::new("Try again", "다시 시도");

pub(crate) fn working_since(time: u64) -> String {
    says!(
        format!("Working since {}", design::clock(time)),
        format!("{}부터 작업 중", design::clock(time))
    )
}

pub(crate) fn waiting(hold: &str) -> String {
    says!(format!("{WAITING} {hold}"), format!("{hold} {WAITING}"))
}

pub(crate) fn more_made(count: usize) -> String {
    says!(format!("Show {count} more"), format!("{count}개 더 보기"))
}
