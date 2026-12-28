//! What chat says, once: every sentence, status word, title and label
//! more than one place shows, in either tree. The model keeps the
//! sentences only it says (`names.rs`, `room.rs`, `actions.rs`, `search.rs`).
use chat_contract::ChannelRow;
use chat_sealed::Awaits;
use conversations_sealed::{Afar, PeerKeys};
use view::design::{grouped, plural};
use view::{Words, particle, says};

use crate::choices::Choice;

pub(crate) const CANCEL: Words = Words::new("Cancel", "취소");
pub(crate) const DISMISS: Words = Words::new("Dismiss", "닫기");
pub(crate) const UNNAMED_PLACE: Words = Words::new("Comments", "댓글");

pub(crate) const SENT_ON_MARK: Words = Words::as_is("↗");
pub(crate) const SENT_ON: Words = Words::new(
    "The other network took this message",
    "상대 네트워크가 이 메시지를 받았습니다",
);
pub(crate) fn sent_on_to(network: &str) -> String {
    format!("{SENT_ON_MARK} {network}")
}
pub(crate) fn taken_by(network: &str) -> String {
    says!(
        format!("{network} took this message"),
        format!("{} 이 메시지를 받았습니다", particle::subject(network))
    )
}
pub(crate) const OWED_MARK: Words = Words::as_is("◷");
pub(crate) const OWED: Words = Words::new(
    "Waiting for the other network to take this message",
    "상대 네트워크가 메시지를 받기를 기다리는 중",
);
pub(crate) const NOT_DELIVERED: Words = Words::new("Not delivered", "전달되지 않음");
pub(crate) const NOT_DELIVERED_HINT: Words = Words::new(
    "The other network did not take this message",
    "상대 네트워크가 이 메시지를 받지 않았습니다",
);
pub(crate) const SHOW_REASON: Words = Words::new("Show reason", "이유 보기");
pub(crate) const HIDE_REASON: Words = Words::new("Hide reason", "이유 숨기기");
pub(crate) const NAME: Words = Words::new("Name", "이름");
pub(crate) const RENAME: Words = Words::new("Rename", "이름 바꾸기");
pub(crate) const CLOSE: Words = Words::new("Close", "닫기");
pub(crate) const PEOPLE: Words = Words::new("People", "사람");
pub(crate) const NEW_CHANNEL: Words = Words::new("New channel", "새 채널");
pub(crate) const JOIN: Words = Words::new("Join", "들어가기");
pub(crate) const JOINED: Words = Words::new("Joined", "참여 중");
pub(crate) const LEAVE: Words = Words::new("Leave", "나가기");
pub(crate) const LEAVE_CHANNEL: Words = Words::new("Leave channel", "채널 나가기");
pub(crate) fn done_to(what: Words, room: &str) -> String {
    says!(format!("{what} {room}"), format!("{room} {what}"))
}

pub(crate) const BROWSE_CHANNELS: Words = Words::new("Browse channels", "채널 둘러보기");
pub(crate) const FIND_CHANNEL: Words = Words::new("Find a channel", "채널 찾기");
pub(crate) const SEARCH_CHANNELS: Words = Words::new("Search channels", "채널 검색");
pub(crate) const NO_CHANNEL_MATCHES: Words =
    Words::new("No open channel matches.", "일치하는 공개 채널이 없습니다.");
pub(crate) const INVITE_PEOPLE: Words = Words::new("Invite people", "사람 초대");
pub(crate) const DONE: Words = Words::new("Done", "완료");

pub(crate) fn reading(room: &str) -> String {
    says!(
        format!(
            "You’re reading #{room}. Join to keep it in your list; posting here joins you too."
        ),
        format!(
            "#{room} 채널을 읽고 있습니다. 채널에 들어가면 내 목록에 남습니다. 글을 올려도 자동으로 참여하게 됩니다."
        )
    )
}

pub(crate) fn members(count: u64) -> String {
    says!(
        plural(count, "member", "members"),
        format!("멤버 {}명", grouped(count))
    )
}

pub(crate) fn has_joined(room: &str, joined: bool) -> String {
    match joined {
        true => says!(format!("Joined {room}"), format!("{room}에 참여했습니다")),
        false => says!(format!("Left {room}"), format!("{room}에서 나왔습니다")),
    }
}

pub(crate) fn renamed(name: &str) -> String {
    says!(
        format!("Renamed to {name}"),
        format!("이름을 {} 바꿨습니다", particle::toward(name))
    )
}

pub(crate) fn is_archived(archived: bool) -> &'static str {
    match archived {
        true => says!("Channel archived", "채널을 보관했습니다"),
        false => says!("Channel unarchived", "채널 보관을 해제했습니다"),
    }
}

pub(crate) fn is_member(name: &str, member: bool) -> String {
    match member {
        true => says!(
            format!("{name} added"),
            format!("{} 추가했습니다", particle::object(name))
        ),
        false => says!(
            format!("{name} removed"),
            format!("{} 뺐습니다", particle::object(name))
        ),
    }
}

pub(crate) fn chosen(what: &str, choice: &str) -> String {
    format!("{what}: {choice}")
}

pub(crate) fn text_saved(what: &str, cleared: bool) -> String {
    match cleared {
        true => says!(
            format!("{what} cleared"),
            format!("{} 비웠습니다", particle::object(what))
        ),
        false => says!(
            format!("{what} saved"),
            format!("{} 저장했습니다", particle::object(what))
        ),
    }
}

pub(crate) fn invited(names: &[String]) -> String {
    says!(
        format!("Invited: {}", names.join(", ")),
        format!("초대함: {}", names.join(", "))
    )
}

pub(crate) fn first_match(name: &str, of: usize) -> String {
    says!(
        format!("{name}, 1 of {of}"),
        format!("{name}, {of}개 중 1번째")
    )
}

pub(crate) fn matches(count: usize) -> String {
    let count = count as u64;
    says!(
        plural(count, "match", "matches"),
        format!("{}개 찾음", grouped(count))
    )
}

pub(crate) fn found(messages: usize, rooms: usize, query: &str) -> String {
    let messages = says!(
        plural(messages as u64, "message", "messages"),
        format!("메시지 {}개", grouped(messages as u64))
    );
    match rooms {
        0 => says!(
            format!("{messages} for “{query}”"),
            format!("“{query}” 검색 결과: {messages}")
        ),
        rooms => {
            let rooms = matched_rooms(rooms);
            says!(
                format!("{rooms} and {messages} for “{query}”"),
                format!("“{query}” 검색 결과: {rooms}, {messages}")
            )
        }
    }
}

pub(crate) fn matched_rooms(count: usize) -> String {
    let count = count as u64;
    says!(
        plural(count, "room", "rooms"),
        format!("방 {}개", grouped(count))
    )
}

pub(crate) fn results(count: usize) -> String {
    let count = count as u64;
    says!(
        plural(count, "result", "results"),
        format!("{}개", grouped(count))
    )
}

pub(crate) fn widget_rows(count: usize) -> String {
    let count = count as u64;
    says!(
        plural(count, "row", "rows"),
        format!("{}행", grouped(count))
    )
}

pub(crate) const CHAT_SETTINGS: Words = Words::new("Chat settings", "채팅 설정");
pub(crate) const FOLD_LONG_MESSAGES: Words = Words::new("Fold long messages", "긴 메시지 접기");
pub(crate) const FOLD_LONG_MESSAGES_ABOUT: Words = Words::new(
    "Messages over ten lines of text show ten, with Show more. Pictures, files and quotes always show whole.",
    "글이 10줄을 넘으면 첫 10줄만 표시됩니다. ‘더 보기’를 누르면 나머지도 보입니다. 사진, 파일, 인용문은 항상 전부 표시됩니다.",
);
pub(crate) const FULL_WIDTH_MESSAGES: Words =
    Words::new("Full-width messages (Beta)", "메시지 넓게 보기 (베타)");
pub(crate) const FULL_WIDTH_MESSAGES_ABOUT: Words = Words::new(
    "Words take the whole width, and yours stand in a box on the right. Off, each message stands beside its face.",
    "글이 화면 너비에 맞게 펼쳐지고 내 메시지는 오른쪽 말풍선에 표시됩니다. 끄면 각 메시지가 프로필 사진 옆에 표시됩니다.",
);
pub(crate) const FULL_WIDTH_MESSAGES_ABOUT_ON_DESKTOPS: Words = Words::new(
    "Words take the whole width, and yours stand in a box on the right. A room’s name lists your rooms. Off, each message stands beside its face.",
    "글이 화면 너비에 맞게 펼쳐지고 내 메시지는 오른쪽 말풍선에 표시됩니다. 방 이름을 누르면 내 방 목록이 열립니다. 끄면 각 메시지가 프로필 사진 옆에 표시됩니다.",
);
pub(crate) const THREADS_BELOW: Words = Words::new(
    "Open threads below their message",
    "스레드를 메시지 아래에 열기",
);
pub(crate) const THREADS_BELOW_ABOUT: Words = Words::new(
    "A thread unfolds under its message in the room. Off, it opens in a pane beside the room.",
    "방에서 원래 메시지 아래에 스레드가 펼쳐집니다. 끄면 방 옆의 패널에서 열립니다.",
);
pub(crate) const THREADS_BELOW_ABOUT_ON_PHONES: Words = Words::new(
    "A thread unfolds under its message in the room. Off, it opens on a page of its own.",
    "방에서 원래 메시지 아래에 스레드가 펼쳐집니다. 끄면 별도 페이지에서 열립니다.",
);

pub(crate) const CHAT: Words = Words::new("Chat", "채팅");
pub(crate) const OWNER: Words = Words::new("owner", "소유자");
pub(crate) const YOU: Words = Words::new("you", "나");
pub(crate) const CHANNELS: Words = Words::new("Channels", "채널");
pub(crate) const INBOX: Words = Words::new("Inbox", "받은함");
pub(crate) const DIRECT_MESSAGES: Words = Words::new("Direct messages", "다이렉트 메시지");
pub(crate) const NOT_IN_A_FOLDER: Words = Words::new("Not in a folder", "폴더 없음");
pub(crate) const YOUR_ROOMS: Words = Words::new("Your rooms", "내 방");
// search's head over the rooms whose names match
pub(crate) const ROOMS: Words = Words::new("Rooms", "방");
pub(crate) const LOADING_ROOMS: Words = Words::new("Reading the rooms", "방을 불러오는 중");
pub(crate) const LOADING_CHANNEL: Words = Words::new("Reading the channel", "채널을 불러오는 중");
pub(crate) const LOADING_CHANNELS: Words = Words::new("Reading the channels", "채널을 불러오는 중");
pub(crate) const SEARCH_MESSAGES: Words = Words::new("Search messages", "메시지 검색");
pub(crate) const SEARCHING: Words = Words::new("Searching", "찾는 중");
pub(crate) const AGENT: Words = Words::new("Agent", "에이전트");

// someone answering in a room before they post: who, and what they say they are doing

// who is answering under a root, on its reply row in the channel

pub(crate) const FIND_SOMEONE: Words =
    Words::new("Find a person or agent", "사람이나 에이전트 찾기");
pub(crate) const SEARCH_PEOPLE: Words =
    Words::new("Search by name or number", "이름이나 번호로 검색");
pub(crate) const OPEN_PROFILE: Words = Words::new("Open profile", "프로필 열기");

pub(crate) fn profile_of(name: &str) -> String {
    says!(format!("Profile of {name}"), format!("{name}의 프로필"))
}

pub(crate) const NO_ONE_MATCHES: Words = Words::new(
    "Nobody matches that name or number",
    "일치하는 이름이나 번호가 없습니다",
);
pub(crate) const ALL_SIT_HERE: Words = Words::new(
    "Everyone who matches is a member already",
    "검색된 계정은 모두 멤버입니다",
);
pub(crate) const LOADING_PEOPLE: Words =
    Words::new("Reading the people", "사용자 목록을 불러오는 중");
pub(crate) const TO_JOIN: Words = Words::new("join a channel", "채널에 들어가려면");
pub(crate) const TO_MESSAGE: Words = Words::new("message someone", "메시지를 보내려면");
pub(crate) const TO_CREATE: Words = Words::new("create a channel", "채널을 만들려면");

pub(crate) const OPEN: Words = Words::new("Open", "누구나 글쓰기 가능");
pub(crate) const MEMBERS_ONLY: Words = Words::new("Members only", "소유자와 멤버만 글쓰기 가능");

/// A room's huddle control, the line under its name while one is live, and the mark beside a
/// room in the list holding one.
pub(crate) const HUDDLE: Words = Words::new("Huddle", "허들");
pub(crate) fn join_huddle(joined: u64) -> String {
    says!(
        format!("Join huddle \u{b7} {joined}"),
        format!("허들 참여 \u{b7} {joined}명")
    )
}
pub(crate) const RETURN_TO_HUDDLE: Words = Words::new("Return to huddle", "허들로 돌아가기");
pub(crate) fn huddle_live(joined: u64) -> String {
    says!(
        format!("A huddle is live \u{b7} {joined} in it"),
        format!("허들 진행 중 \u{b7} {joined}명")
    )
}
pub(crate) fn in_this_huddle(joined: u64) -> String {
    says!(
        format!("You're in this huddle \u{b7} {joined} in it"),
        format!("이 허들에 참여 중 \u{b7} {joined}명")
    )
}
pub(crate) fn in_this_thread(verb: &str) -> String {
    says!(
        format!("{verb} in this thread"),
        format!("이 스레드에서 {verb}")
    )
}
pub(crate) const HUDDLE_LIVE: Words = Words::new("Huddle live", "허들 진행 중");
pub(crate) const ARCHIVED: Words = Words::new("Archived", "보관됨");
pub(crate) const WHO_MAY_POST: Words = Words::new("Who may post", "글을 쓸 수 있는 사람");

pub(crate) fn policy(channel: &ChannelRow) -> &'static str {
    match (channel.archived, channel.members_only()) {
        (true, _) => ARCHIVED.said(),
        (false, true) => MEMBERS_ONLY.said(),
        (false, false) => OPEN.said(),
    }
}

pub(crate) fn unfiled(problem: &str) -> String {
    says!(
        format!("The room was made, but not put in the folders you typed. {problem}"),
        format!("방은 만들었지만 입력한 폴더에 넣지 못했습니다. {problem}")
    )
}

pub(crate) fn folder(name: &str) -> String {
    says!(format!("{name} folder"), format!("{name} 폴더"))
}

pub(crate) fn unread(count: &str) -> String {
    says!(
        format!("{count} unread"),
        format!("읽지 않은 메시지 {count}개")
    )
}

pub(crate) fn unread_rooms(count: usize) -> String {
    match count {
        1 => says!("1 unread room", "안 읽은 메시지가 있는 방 1개").to_owned(),
        count => says!(
            format!("{count} unread rooms"),
            format!("안 읽은 메시지가 있는 방 {count}개")
        ),
    }
}

pub(crate) fn drops_your_rooms(room: &str) -> String {
    says!(format!("{room}, your rooms"), format!("{room}, 내 방"))
}

pub(crate) const FEWER_ROOMS: Words = Words::new("Fewer rooms", "방 목록 접기");

/// Never of one: the board shows a list that short whole.
pub(crate) fn all_rooms(count: usize) -> String {
    says!(
        format!("All {count} rooms"),
        format!("방 {count}개 모두 보기")
    )
}

pub(crate) fn more_unread_rooms(count: usize) -> String {
    match count {
        1 => says!("1 more unread room", "안 읽은 메시지가 있는 방 1개 더").to_owned(),
        count => says!(
            format!("{count} more unread rooms"),
            format!("안 읽은 메시지가 있는 방 {count}개 더")
        ),
    }
}

pub(crate) fn folder_described(unread: usize) -> Option<String> {
    (unread > 0).then(|| unread_rooms(unread))
}

const ACCOUNT: Words = Words::as_is("account");

pub(crate) fn handle(number: u64) -> String {
    format!("{ACCOUNT} {number}")
}

pub(crate) fn account(number: u64) -> String {
    says!(format!("account {number}"), format!("계정 {number}"))
}

pub(crate) const CHANNEL_DETAILS: Words = Words::new("Channel details", "채널 정보");
pub(crate) const CONVERSATION_DETAILS: Words = Words::new("Conversation details", "대화 정보");
pub(crate) const THREAD: Words = Words::new("Thread", "스레드");

/// What the details of a room chat does not hold say: a direct room is made by its first message,
/// any other was only ever a link.
pub(crate) fn unheld(dm: bool) -> &'static str {
    match dm {
        true => says!("No messages here yet.", "아직 메시지가 없습니다."),
        false => says!(
            "There's nothing at this link.",
            "이 링크에 연결된 내용이 없습니다."
        ),
    }
}

pub(crate) const NO_SUCH_CHANNEL: Words = Words::new(
    "This network has no channel at that address.",
    "이 네트워크에는 그 주소의 채널이 없습니다.",
);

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

pub(crate) const IS_ARCHIVED: Words = Words::new(
    "This channel is archived. It keeps its history and takes no new messages.",
    "보관된 채널입니다. 이전 메시지는 남아 있지만 새 메시지는 보낼 수 없습니다.",
);

pub(crate) const NEW_MESSAGE: Words = Words::new("New message", "새 메시지");
pub(crate) const OPENING_DM: Words = Words::new("Opening the conversation", "대화를 여는 중");

pub(crate) const COPY_LINK: Words = Words::new("Copy link", "링크 복사");
pub(crate) const ROOM_ACTIONS: Words = Words::new("Room actions", "방 메뉴");
pub(crate) const LINK_COPIED: Words = Words::new("Link copied", "링크를 복사했습니다");

pub(crate) const MEMBERS: Words = Words::new("Members", "멤버");
pub(crate) const NO_MEMBERS: Words = Words::new(
    "No members added. An open channel needs none.",
    "추가한 멤버가 없습니다. 공개 채널은 멤버를 따로 추가하지 않아도 됩니다.",
);
pub(crate) const READING_MEMBERS: Words = Words::new("Reading the members", "멤버를 불러오는 중");
pub(crate) const ARCHIVE_CHANNEL: Words = Words::new("Archive channel", "채널 보관");
pub(crate) const UNARCHIVE_CHANNEL: Words = Words::new("Unarchive channel", "채널 보관 해제");
pub(crate) const UNARCHIVE: Words = Words::new("Unarchive", "보관 해제");
pub(crate) const RENAME_CHANNEL: Words = Words::new("Rename channel", "채널 이름 바꾸기");
pub(crate) const NAME_OR_NUMBER: Words = Words::new("Name or account number", "이름이나 계정 번호");
pub(crate) const RULES: Words = Words::new("Agent instructions", "에이전트 지침");
pub(crate) const DESCRIPTION: Words = Words::new("Description", "설명");
pub(crate) const NO_DESCRIPTION: Words = Words::new("No description", "설명 없음");
pub(crate) const DESCRIPTION_HINT: Words = Words::new("What this channel is for", "이 채널의 용도");
pub(crate) const INSTRUCTIONS_HINT: Words = Words::new(
    "Guidance for agents, or a files path",
    "에이전트 지침 또는 Files의 파일 경로",
);
pub(crate) const INSTRUCTIONS_DELIVERY: Words = Words::new(
    "Agents read a change before they next answer in this channel.",
    "에이전트는 이 채널에서 다음 답변을 보내기 전에 변경 사항을 읽습니다.",
);
pub(crate) const NO_RULES: Words = Words::new("No agent instructions", "에이전트 지침 없음");
pub(crate) const SET_RULES: Words = Words::new("Save instructions", "지침 저장");
pub(crate) const SET_DESCRIPTION: Words = Words::new("Save description", "설명 저장");
pub(crate) const HAS_RULES: Words = Words::new("Agent instructions", "에이전트 지침");
pub(crate) const RULES_READING: Words =
    Words::new("Reading agent instructions", "에이전트 지침을 불러오는 중");

pub(crate) fn rules_from(path: &str) -> String {
    says!(format!("From {path}"), format!("{path}에서 가져옴"))
}
pub(crate) const NOTIFICATIONS: Words = Words::new("Notifications", "알림");
pub(crate) const NOTICES: Words = Words::new("About this room", "이 방의 알림");
pub(crate) const READING_DETAILS: Words = Words::new("Reading the details", "정보를 불러오는 중");
pub(crate) const AGENTS_NOTICES: Words = Words::new("Your agents", "내 에이전트");
pub(crate) const ALL_AGENTS: Words = Words::new("All agents", "모든 에이전트");
pub(crate) const ALL_AGENTS_HEAR: Words =
    Words::new("What your agents hear", "내 에이전트가 듣는 메시지");
pub(crate) const MIXED: Words = Words::new("Mixed", "설정이 서로 다름");

pub(crate) fn choice(choice: Choice, dm: bool) -> (&'static str, &'static str) {
    match choice {
        Choice::All => (
            says!("All", "전체"),
            says!(
                "Every new message, in every thread too",
                "모든 새 메시지(모든 스레드 포함)"
            ),
        ),
        Choice::Mentions if dm => (says!("On", "켬"), says!("Every message", "모든 메시지")),
        Choice::Mentions => (
            says!("Mentions", "멘션"),
            says!(
                "The default: @you, @channel, @here, @all and threads you're in",
                "기본값: 나를 멘션한 메시지, @channel, @here, @all, 내가 참여 중인 스레드의 새 메시지"
            ),
        ),
        Choice::Off => (
            says!("Off", "끔"),
            says!("Nothing from here", "이 방에서는 알리지 않음"),
        ),
    }
}

pub(crate) fn managed_choice(choice: Choice) -> (&'static str, &'static str) {
    match choice {
        Choice::All => (
            says!("All", "전체"),
            says!(
                "Every new message, in every thread too",
                "모든 새 메시지(모든 스레드 포함)"
            ),
        ),
        Choice::Mentions => (
            says!("Mentions", "멘션"),
            says!(
                "The default: mentions, a person's @here and @agents, and threads it is in",
                "기본값: 해당 에이전트를 멘션한 메시지, 사람이 쓴 @here와 @agents, 해당 에이전트가 참여 중인 스레드의 새 메시지"
            ),
        ),
        Choice::Off => (
            says!("Off", "끔"),
            says!("Nothing from here", "이 방에서는 알리지 않음"),
        ),
    }
}

pub(crate) fn held_choice(label: &str, about: &str) -> String {
    says!(
        format!("{label}, chosen, {about}"),
        format!("{label}, 선택됨, {about}")
    )
}

pub(crate) fn managed_notices(name: &str) -> String {
    says!(
        format!("What {name} hears"),
        format!("{} 듣는 메시지", particle::subject(name))
    )
}

pub(crate) const WIDGET: Words = Words::new("Widget", "위젯");
pub(crate) const WIDGET_LOADING: Words = Words::new("Reading", "불러오는 중");
pub(crate) const WIDGET_EMPTY: Words = Words::new("Nothing to show.", "표시할 내용이 없습니다.");
pub(crate) const WIDGET_NOT_TEXT: Words = Words::new(
    "The widget’s file is not text: save the widget file as UTF-8 text",
    "위젯 파일이 텍스트가 아닙니다. UTF-8 텍스트로 저장하세요",
);

pub(crate) fn widget_not_a_file(path: &str) -> String {
    says!(
        format!("No widget file at {path}."),
        format!("{path}에 위젯 파일이 없습니다.")
    )
}

pub(crate) fn widget_unreadable(why: &str) -> String {
    says!(
        format!("The widget’s file doesn’t read: {why}"),
        format!("위젯 파일을 읽지 못했습니다: {why}")
    )
}

pub(crate) fn widget_reply(why: &str) -> String {
    says!(
        format!("The reply doesn’t read: {why}"),
        format!("응답을 읽지 못했습니다: {why}")
    )
}

pub(crate) fn widget_asked(program: &str, why: &str) -> String {
    says!(
        format!("Asking {program}: {why}"),
        format!("{program} 쿼리 실패: {why}")
    )
}

pub(crate) fn widget_no_next(path: &str) -> String {
    says!(
        format!(
            "there is no `{path}` to read the next page from: point the widget at the reply field containing the next cursor"
        ),
        format!(
            "응답에 다음 페이지를 불러올 `{path}` 값이 없습니다. 다음 커서가 담긴 응답 필드를 위젯에 지정하세요"
        )
    )
}

pub(crate) fn widget_misfit(program: &str, why: &str) -> String {
    says!(
        format!("The widget doesn’t fit {program}’s schema: {why}"),
        format!("위젯이 {program}의 스키마와 맞지 않습니다: {why}")
    )
}

pub(crate) fn widget_rows_misfit(why: &str) -> String {
    says!(
        format!("`rows` names no part of the reply: {why}"),
        format!("응답에 `rows`로 지정한 경로가 없습니다: {why}")
    )
}

pub(crate) fn widget_cursor_misfit(why: &str) -> String {
    says!(
        format!("`cursor` is a path in the query, from the query’s own variant: {why}"),
        format!("`cursor`에는 쿼리 이름으로 시작하는 경로를 지정하세요: {why}")
    )
}

// the file a widget reads beside its source, not there
pub(crate) fn widget_no_text(path: &str) -> String {
    says!(
        format!("Nothing at {path} yet."),
        format!("{path}에 아직 아무것도 없습니다.")
    )
}

pub(crate) fn widget_not_a_list(path: &str) -> String {
    says!(
        format!("`{path}` is not a list"),
        format!("`{path}` 값이 목록이 아닙니다")
    )
}

pub(crate) fn widget_nothing_at(path: &str) -> String {
    says!(
        format!("there is nothing at `{path}`"),
        format!("`{path}`에 값이 없습니다")
    )
}

pub(crate) fn close_widget(title: &str) -> String {
    says!(format!("Close {title}"), format!("{title} 닫기"))
}

pub(crate) fn checked(item: &str, done: bool) -> String {
    match done {
        true => says!(format!("{item}, done"), format!("{item}, 완료")),
        false => says!(format!("{item}, not done"), format!("{item}, 미완료")),
    }
}

pub(crate) const ALL: Words = Words::new("All", "전체");
pub(crate) const ROOM_FILTER: Words = Words::new("Room filter", "방 필터");

pub(crate) const SEAL_WAITS: Words = Words::new(
    "🔒 This device hasn't joined this conversation yet. Send a message to join. Older messages open once a device of yours that has them is back.",
    "🔒 이 기기는 아직 이 대화에 참여하지 않았습니다. 참여하려면 메시지를 보내세요. 이전 메시지는 해당 메시지가 저장된 내 기기가 다시 연결되면 열립니다.",
);

pub(crate) fn not_in_the_account(why: &str) -> String {
    says!(
        format!(
            "🔒 This device couldn't join your sealed conversations. Sending a message tries again. {why}"
        ),
        format!(
            "🔒 이 기기에서 내 봉인된 대화에 참여하지 못했습니다. 메시지를 보내면 참여를 다시 시도합니다. {why}"
        )
    )
}
pub(crate) const SETTINGS_STARTED_AGAIN: Words = Words::new(
    "Your chat settings started again. No device of yours could open the old ones, so what only they held is gone.",
    "채팅 설정이 초기화됐습니다. 어느 기기에서도 이전 설정을 열지 못해 그 설정에만 있던 내용은 사라졌습니다.",
);
pub(crate) const SEALED_UNOPENED: Words =
    Words::as_is("🔒 This message doesn't open on this device");
pub(crate) const CANT_SEAL_YET: Words = Words::new(
    "This app can't seal conversations yet: update it first",
    "이 앱은 아직 대화를 봉인할 수 없습니다. 먼저 업데이트하세요",
);
pub(crate) const PEER_CANT_SEAL: Words = Words::new(
    "The other person hasn't opened chat on a device that can seal yet. This conversation seals by itself once they do; your message waits here until then.",
    "상대방이 아직 봉인을 지원하는 기기에서 채팅을 열지 않았습니다. 해당 기기에서 채팅을 열면 대화가 자동으로 봉인됩니다. 그때까지 메시지는 여기에서 전송을 기다립니다.",
);
pub(crate) const DEVICE_NOT_LIVE: Words = Words::new(
    "This device's key isn't on the network yet. Your message waits here and goes sealed once it is.",
    "이 기기의 키가 아직 네트워크에 등록되지 않았습니다. 메시지는 여기에서 대기하다가 키가 등록되면 봉인되어 전송됩니다.",
);

pub(crate) fn awaits(awaits: &Awaits) -> String {
    match awaits {
        Awaits::ThisDevice => DEVICE_NOT_LIVE.to_owned(),
        Awaits::TheirDevice => PEER_CANT_SEAL.to_owned(),
        Awaits::TheirNetwork(afar) => waits_for(afar),
    }
}

pub(crate) const SEAL_PENDING: Words = Words::new(
    "🔓 Not sealed yet: this conversation seals by itself once you both have opened chat on a device that can seal. Nothing is sent until then.",
    "🔓 아직 봉인되지 않았습니다. 두 사람 모두 봉인을 지원하는 기기에서 채팅을 열면 대화가 자동으로 봉인됩니다. 그때까지 아무것도 보내지 않습니다.",
);
pub(crate) const NO_BLOCK: Words = Words::new(
    "the network didn’t take it in time.",
    "네트워크가 제때 받지 못했습니다.",
);
pub(crate) const SEAL_NOT_LANDED: Words = Words::new(
    "No block took this conversation's seal in time. Send again to seal it.",
    "이 대화의 봉인이 제때 블록에 반영되지 않았습니다. 봉인하려면 메시지를 다시 보내세요.",
);

pub(crate) fn not_sealed(agent: &str) -> String {
    says!(
        format!(
            "Not encrypted. {agent} runs on the network, so anyone who reads the network can read this conversation, and {agent}'s model provider receives what {agent} reads."
        ),
        format!(
            "암호화되지 않습니다. {} 네트워크에서 실행되므로 네트워크를 읽을 수 있는 사람은 누구나 이 대화를 읽을 수 있습니다. {agent}의 모델 제공업체도 {} 읽는 내용을 받습니다.",
            particle::topic(agent),
            particle::subject(agent)
        )
    )
}

pub(crate) fn sealing_with(afar: &Afar) -> Option<String> {
    let network = &afar.network;
    Some(match &afar.keys {
        PeerKeys::Untaken => says!(
            format!(
                "🔓 Not sealed yet: {network} runs a version that can't seal messages with other networks. Nothing is sent until it updates."
            ),
            format!(
                "🔓 아직 봉인되지 않았습니다. {network}의 현재 버전은 네트워크 간 메시지 봉인을 지원하지 않습니다. 업데이트될 때까지 아무것도 보내지 않습니다."
            )
        ),
        PeerKeys::Closed => {
            says!(
                format!("🔓 Not sealed: the link to {network} is closed, so nothing is sent."),
                format!(
                    "🔓 봉인되지 않았습니다. {network} 쪽 연결이 닫혀 있어 아무것도 보내지 않습니다."
                )
            )
        }
        PeerKeys::Asked => says!(
            format!(
                "🔓 Not sealed yet: waiting for {network} to answer. Nothing is sent until it does."
            ),
            format!(
                "🔓 아직 봉인되지 않았습니다. {network}의 응답을 기다리고 있습니다. 응답이 올 때까지 아무것도 보내지 않습니다."
            )
        ),
        PeerKeys::Held | PeerKeys::Unasked | PeerKeys::Refused(_) => return None,
    })
}

pub(crate) fn waits_for(afar: &Afar) -> String {
    let network = &afar.network;
    match afar.keys {
        PeerKeys::Untaken => says!(
            format!("Your message waits here and goes sealed once {network} updates."),
            format!(
                "메시지는 여기에서 대기하다가 {} 업데이트되면 봉인되어 전송됩니다.",
                particle::subject(network)
            )
        ),
        _ => says!(
            format!("Your message waits here and goes sealed once {network} answers."),
            format!(
                "메시지는 여기에서 대기하다가 {} 응답하면 봉인되어 전송됩니다.",
                particle::subject(network)
            )
        ),
    }
}

pub(crate) fn link_closed(network: &str) -> String {
    says!(
        format!("The link to {network} is closed, so nothing can be sent there."),
        format!("{network} 쪽 연결이 닫혀 있어 아무것도 보낼 수 없습니다.")
    )
}

pub(crate) fn keys_refused(network: &str, why: &str) -> String {
    says!(
        format!(
            "{network} gave no key to seal this message with, so it wasn't sent: {why}. Send it again to ask once more."
        ),
        format!(
            "{} 봉인에 필요한 키를 제공하지 않아 메시지를 보내지 않았습니다: {why}. 메시지를 다시 보내면 키를 다시 요청합니다.",
            particle::subject(network)
        )
    )
}

pub(crate) const DONT_SEND: Words = Words::new("Don't send", "보내지 않기");
pub(crate) const STOPPED: Words =
    Words::new("You stopped it before it went", "전송 전에 취소했습니다");

pub(crate) fn press_not_to_send(why: &str) -> String {
    says!(
        format!("{why} Press to stop it."),
        format!("{why} 누르면 전송을 취소합니다.")
    )
}

pub(crate) const NEVER_SEALED: Words = Words::new(
    "This is an agent, and a conversation with an agent isn't sealed, so your message wasn't sent. Send it again to send it unsealed.",
    "상대방이 에이전트입니다. 에이전트와의 대화는 봉인되지 않아 메시지를 보내지 않았습니다. 다시 보내면 메시지가 봉인되지 않은 상태로 전송됩니다.",
);
pub(crate) const SEALED_NO_FILES: Words = Words::new(
    "Files can't be sent in a sealed conversation yet",
    "봉인된 대화에는 아직 파일을 보낼 수 없습니다",
);
pub(crate) const SEALING: Words = Words::new("Sealing", "봉인");
pub(crate) const SEAL_CHANNEL: Words = Words::new("Seal this channel", "이 채널 봉인");
pub(crate) const SEAL_CHANNEL_CAPTION: Words = Words::new(
    "From then on only members' devices read its messages, and someone removed reads nothing new. It can't be undone, and sealed messages can't be edited or carry files.",
    "봉인한 뒤부터는 멤버의 기기에서만 새 메시지를 읽을 수 있습니다. 멤버에서 제외된 사람은 그 이후의 메시지를 읽을 수 없습니다. 봉인은 되돌릴 수 없습니다. 봉인된 메시지는 수정할 수 없고 파일도 첨부할 수 없습니다.",
);
pub(crate) const SEALED_GROUP: Words = Words::new(
    "🔒 Messages are sealed: only members' devices read them. The channel's name, description and rules stay public.",
    "🔒 이 채널은 봉인됐습니다. 봉인된 메시지는 멤버의 기기에서만 읽을 수 있습니다. 채널 이름, 설명, 에이전트 지침은 계속 공개됩니다.",
);
