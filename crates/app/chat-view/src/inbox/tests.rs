//! The desk against a fake host: chat's `Asks` answered here, each ask a card whose pick, words or
//! ask back posts in the ask's thread.
use chat::{AskPlace, ChannelInfo, MsgRow, Op, PostPolicy, Principal, Query, Reply};
use view::methods::Query as Ask;
use view::methods::{HostId, HostSession, Session, Submit};
use view::testing::TestAppContext;
use view::{Entity, Theme};

use super::*;

fn page<T>(items: Vec<T>) -> chat::PageResponse<T> {
    chat::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn channel(id: &str, name: &str, head_seq: u64) -> ChannelInfo {
    ChannelInfo {
        channel: chat::ChannelRow {
            id: id.into(),
            name: name.into(),
            created_at: 0,
            post_policy: PostPolicy::Open,
            owner: Principal::Account(7),
            archived: false,
        },
        head_seq,
        meta: Default::default(),
    }
}

fn row(seq: u64, author: u64) -> MsgRow {
    MsgRow {
        channel_id: "general".into(),
        seq,
        message_id: format!("m{seq}"),
        height: 1,
        ..MsgRow::by(Principal::Account(author))
    }
}

fn ask_row(seq: u64, author: u64, question: &str, options: [&str; 2]) -> MsgRow {
    let choice = |label: &str| chat::asking::Choice {
        label: label.into(),
        detail: String::new(),
    };
    let ask = chat::asking::Ask {
        to: vec![7],
        question: question.into(),
        options: options.map(choice).into(),
        default: Some(1),
    };
    let blocks = chat::asking::blocks(&ask);
    MsgRow {
        text: chat::plain_text(&blocks),
        blocks,
        thread: (seq != 3).then_some(3),
        ..row(seq, author)
    }
}

fn ask_place() -> AskPlace {
    let root = ask_row(
        3,
        8,
        "Which cache size should the node use?",
        ["64 MB", "128 MB"],
    );
    AskPlace {
        channel_id: "general".into(),
        thread: 3,
        since: root.time,
        asks: vec![root.clone()],
        root: Some(root),
        rows: Vec::new(),
    }
}

fn second_ask(author: u64) -> MsgRow {
    ask_row(4, author, "Which disk?", ["SSD", "HDD"])
}

fn waiting_on(places: Vec<AskPlace>) -> (TestAppContext, Entity<Inbox>) {
    waiting_in(places, Vec::new())
}

fn waiting_in(
    places: Vec<AskPlace>,
    sealed: Vec<(String, u64)>,
) -> (TestAppContext, Entity<Inbox>) {
    desk_with(places, sealed, Vec::new())
}

fn desk_with(
    places: Vec<AskPlace>,
    sealed: Vec<(String, u64)>,
    saved: Vec<chat::SavedMessage>,
) -> (TestAppContext, Entity<Inbox>) {
    desk_answering(places, sealed, saved, two_answers())
}

fn desk_answering(
    places: Vec<AskPlace>,
    sealed: Vec<(String, u64)>,
    saved: Vec<chat::SavedMessage>,
    answers: Vec<Vec<chat::Answer>>,
) -> (TestAppContext, Entity<Inbox>) {
    let mut cx = TestAppContext::new();
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    cx.host()
        .handle::<Submit<chat::Chat>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().handle::<Ask<chat::Chat>>(move |query| {
        Ok(match query {
            Query::Asks { .. } => Reply::Asks(page(places.clone())),
            Query::Sealing { .. } => Reply::Sealing(sealed.clone()),
            Query::Saved { .. } => Reply::Saved(page(saved.clone())),
            Query::Answered { page, .. } => Reply::Answered(a_page_of(&answers, page.after)),
            Query::Peer { .. } => Reply::Peer(None),
            query => panic!("unexpected chat query: {query:?}"),
        })
    });
    let view = cx.open::<Inbox>();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(7),
        connected: true,
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    let names = chat::view::Names::from_roster([(7, "eddy"), (8, "reviewer"), (9, "ada")].map(
        |(number, name)| chat::Profile {
            number,
            name: name.into(),
            kind: chat::Kind::User,
        },
    ));
    let rooms = [channel("general", "General", 9)];
    cx.update(&view, |desk, _, cx| {
        desk.take_from_chat(&rooms, Some(&names), Faces::default(), cx)
    });
    cx.run_until_parked();
    (cx, view)
}

fn a_page_of(
    pages: &[Vec<chat::Answer>],
    after: Option<Vec<u8>>,
) -> chat::PageResponse<chat::Answer> {
    let at = after.map_or(0, |cursor| usize::from(cursor[0]));
    let next = (at + 1 < pages.len()).then(|| vec![(at + 1) as u8]);
    chat::PageResponse {
        height: 1,
        items: pages.get(at).cloned().unwrap_or_default(),
        next,
    }
}

fn answer(ask: MsgRow, seq: u64, text: &str) -> chat::Answer {
    let blocks = chat::parse_message(text);
    chat::Answer {
        channel_id: "general".into(),
        thread: 3,
        root: None,
        asks: vec![ask],
        answer: MsgRow {
            text: chat::plain_text(&blocks),
            blocks,
            thread: Some(3),
            time: seq * 1_000,
            ..row(seq, 7)
        },
    }
}

fn two_answers() -> Vec<Vec<chat::Answer>> {
    let cache = ask_row(
        3,
        8,
        "Which cache size should the node use?",
        ["64 MB", "128 MB"],
    );
    vec![
        vec![answer(second_ask(9), 6, "SSD")],
        vec![answer(cache, 5, "128 MB")],
    ]
}

fn posted_in_thread(cx: &TestAppContext) -> Vec<Vec<chat::Block>> {
    let posted = cx.host().requests::<Submit<chat::Chat>>();
    (posted.into_iter())
        .filter_map(|op| match op {
            Op::PostMessage {
                channel_id,
                thread: Some(3),
                blocks,
                ..
            } if channel_id == "general" => Some(blocks),
            _ => None,
        })
        .collect()
}

fn posted_lines(cx: &TestAppContext) -> Vec<Vec<String>> {
    (posted_in_thread(cx).iter())
        .map(|blocks| {
            (blocks.iter())
                .map(|block| chat::plain_text(std::slice::from_ref(block)))
                .collect()
        })
        .collect()
}

fn export(cx: &mut TestAppContext, name: &str) {
    let Some(out) = view::testing::screens("DESK_SCREEN_EXPORT", "desk/fixtures") else {
        return;
    };
    let (width, height) = match (name.contains("phone"), name.contains("narrow")) {
        (true, _) => (390., 844.),
        (false, true) => (440., 760.),
        (false, false) => (1100., 760.),
    };
    cx.simulate_resize(width, height);
    for (theme, look) in [(Theme::dark(), "dark"), (Theme::light(), "light")] {
        cx.set_global(theme);
        cx.run_until_parked();
        std::fs::write(
            out.join(format!("{name}-{look}.json")),
            serde_json::to_vec(&cx.whole_frame()).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn the_list_beside_a_card_drags_wider_and_keeps_its_width() {
    let (mut cx, view) = waiting_on(vec![ask_place()]);
    cx.simulate_resize(1100., 760.);
    cx.run_until_parked();
    cx.simulate_drag("desk-side-resize", 60., 0.);
    view.read(|desk| assert_eq!(desk.side, Some(360.)));
    cx.simulate_drag("desk-side-resize", -1000., 0.);
    view.read(|desk| assert_eq!(desk.side, Some(180.)));
    view.read(|desk| assert_eq!(desk.side_width(1100.), 180.));
    assert_eq!(Inbox::default().side_width(500.), 250.);
}

#[test]
fn a_thread_the_reader_asked_back_on_waits_on_its_asker_not_on_the_reader() {
    let mut asked_back = ask_place();
    asked_back.rows = vec![MsgRow {
        thread: Some(3),
        ..row(5, 7)
    }];
    let (_cx, view) = waiting_on(vec![asked_back]);
    view.read(|desk| {
        assert_eq!(desk.stacks.len(), 1);
        assert_eq!(desk.threads_waiting_on_reader(), 0);
    });
    let (_cx, view) = waiting_on(vec![ask_place()]);
    view.read(|desk| assert_eq!(desk.threads_waiting_on_reader(), 1));
}

#[test]
fn an_ask_in_a_reply_shows_the_post_it_answers() {
    let said = |seq: u64, author: u64, text: &str| MsgRow {
        blocks: vec![chat::Block::Paragraph(vec![chat::Span::plain(text)])],
        text: text.into(),
        thread: (seq != 3).then_some(3),
        ..row(seq, author)
    };
    let asked = "Can the node run in less memory?";
    let root = said(3, 9, "The node keeps restarting.");
    let place = AskPlace {
        channel_id: "general".into(),
        thread: 3,
        since: root.time,
        asks: vec![ask_row(5, 8, "Which cache?", ["64 MB", "128 MB"])],
        root: Some(root),
        rows: vec![said(4, 7, asked)],
    };
    let (mut cx, view) = waiting_on(vec![place]);
    cx.simulate_resize(1100., 760.);
    cx.run_until_parked();
    let quoted = view.read(|desk| desk.stacks[0].cards[0].in_reply_to.clone());
    let quoted = quoted.expect("the post the ask answers");
    assert!(cx.has_text(asked), "{:?}", cx.texts());
    let heading = crate::inbox::words::in_reply_to(&quoted.author);
    assert!(cx.has_text(&heading), "{:?}", cx.texts());
}

#[test]
fn a_reply_under_an_ask_names_its_mentions() {
    let mut place = ask_place();
    let blocks = chat::parse_message("<@8> In Korean please");
    place.rows = vec![MsgRow {
        text: chat::plain_text(&blocks),
        blocks,
        thread: Some(3),
        ..row(4, 7)
    }];
    let (mut cx, _view) = waiting_on(vec![place]);
    cx.simulate_resize(1100., 760.);
    cx.run_until_parked();
    assert!(
        cx.has_text("@reviewer In Korean please"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_reply_keeps_its_lines_and_its_list() {
    let mut place = ask_place();
    let line = |text: &str| chat::Block::Paragraph(vec![chat::Span::plain(text)]);
    let blocks = vec![line("Two things:"), line("- first"), line("- second")];
    place.rows = vec![MsgRow {
        text: chat::plain_text(&blocks),
        blocks,
        thread: Some(3),
        ..row(4, 7)
    }];
    let (mut cx, _view) = waiting_on(vec![place]);
    cx.simulate_resize(1100., 760.);
    cx.run_until_parked();
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    for said in ["Two things:", "first", "second"] {
        assert!(cx.has_text(said), "{said:?} in {:?}", cx.texts());
    }
}

#[test]
fn a_long_reply_and_its_nested_list_show_whole_in_the_card() {
    let mut place = ask_place();
    let long = "맥락부터 설명할게요. 파일 내용을 암호화해도 경로는 그대로 보여요. 예를 들어 `/acme/hr/salaries/2026-ceo.xlsx`라면 내용은 못 봐도 \"CEO 연봉 파일이 있다\"는 건 다 보여요. P3는 이 이름을 어떻게 가릴지예요.";
    let item = "- 이름 한 칸마다 폴더의 이름 키로 HMAC을 씌워요. 그러면 `/acme/x7f3/k29a/q81b`처럼 돼요. 진짜 이름은 암호화해서 옆에 붙여요.";
    let english = "- Every name segment gets an HMAC under its folder's name key, so the path reads `/acme/x7f3/k29a/q81b` and the real name rides beside it, sealed.";
    let text = format!("{long}\n1. 정해진 id\n   {item}\n2. A random id\n   {english}");
    let blocks = chat::parse_message(&text);
    place.rows = vec![MsgRow {
        text: chat::plain_text(&blocks),
        blocks,
        thread: Some(3),
        ..row(4, 8)
    }];
    let (mut cx, view) = waiting_on(vec![place]);
    cx.simulate_resize(1100., 760.);
    cx.run_until_parked();
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    assert!(cx.has_text("정해진 id"), "{:?}", cx.texts());
    view.read(|desk| {
        let said = &desk.stacks[0].cards[0].replies[0].said;
        let [
            _,
            markdown::Block::Item(_, fixed),
            markdown::Block::Item(_, random),
        ] = said.as_slice()
        else {
            panic!("a paragraph and two items: {said:?}");
        };
        for item in [fixed, random] {
            let nests = matches!(
                item.as_slice(),
                [markdown::Block::Paragraph(_), markdown::Block::Item(..)]
            );
            assert!(nests, "{item:?}");
        }
    });
    export(&mut cx, "desk-card-long-reply-desktop");
    export(&mut cx, "desk-card-long-reply-narrow");
    cx.simulate_touch(true);
    export(&mut cx, "desk-card-long-reply-phone");
}

#[test]
fn a_lone_ask_sends_what_its_field_holds_from_its_one_row() {
    let (mut cx, _view) = waiting_on(vec![ask_place()]);
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    assert!(cx.find("desk-general-3-answer-with").is_none());
    assert!(cx.find("desk-general-3-next").is_none());
    cx.simulate_input("desk-general-3-answer", "Whatever fits in 64 MB");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-send");
    cx.run_until_parked();
    assert_eq!(posted_lines(&cx), [["Whatever fits in 64 MB"]]);
}

#[test]
fn an_answer_takes_a_line_break_and_sends_it_as_its_own_line() {
    let (mut cx, _view) = waiting_on(vec![ask_place()]);
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    let many_lines = matches!(
        cx.find("desk-general-3-answer"),
        Some(view::wire::Node::Field {
            multiline: true,
            ..
        })
    );
    assert!(many_lines, "the answer is a many-line field");
    cx.simulate_input("desk-general-3-answer", "Whatever fits\nin 64 MB");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-send");
    cx.run_until_parked();
    assert_eq!(posted_lines(&cx), [["Whatever fits", "in 64 MB"]]);
}

#[test]
fn keeping_the_last_answer_sends_nothing_until_send_answers() {
    let mut place = ask_place();
    place.asks.push(second_ask(8));
    let (mut cx, _view) = waiting_on(vec![place]);
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-card-3-option-1");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-next");
    cx.run_until_parked();
    cx.simulate_input("desk-general-3-answer", "NVMe");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-answer-with");
    cx.run_until_parked();
    assert!(
        posted_lines(&cx).is_empty(),
        "keeping an answer sends nothing"
    );
    cx.simulate_click("desk-general-3-send");
    cx.run_until_parked();
    assert_eq!(
        posted_lines(&cx),
        [[
            "Which cache size should the node use?: 128 MB",
            "Which disk?: NVMe"
        ]]
    );
}

#[test]
fn a_reply_holding_only_a_file_shows_its_name() {
    let mut place = ask_place();
    let blocks = vec![chat::Block::Attachment(chat::message::Attachment {
        path: "/shared/notes.txt".into(),
        snapshot: [0; 32],
        name: "notes.txt".into(),
        size: 3,
        content_type: "text/plain".into(),
    })];
    place.rows = vec![MsgRow {
        text: chat::plain_text(&blocks),
        blocks,
        thread: Some(3),
        ..row(4, 7)
    }];
    let (mut cx, _view) = waiting_on(vec![place]);
    cx.simulate_resize(1100., 760.);
    cx.run_until_parked();
    assert!(cx.has_text("notes.txt"), "{:?}", cx.texts());
}

#[test]
fn an_ask_after_a_deleted_reply_quotes_nothing() {
    let root = row(3, 9);
    let place = AskPlace {
        channel_id: "general".into(),
        thread: 3,
        since: root.time,
        asks: vec![ask_row(5, 8, "Which cache?", ["64 MB", "128 MB"])],
        root: Some(root),
        rows: vec![MsgRow {
            deleted: true,
            thread: Some(3),
            ..row(4, 7)
        }],
    };
    let (mut cx, view) = waiting_on(vec![place]);
    cx.run_until_parked();
    let quoted = view.read(|desk| desk.stacks[0].cards[0].in_reply_to.clone());
    assert_eq!(quoted, None);
}

#[test]
fn an_asks_card_shows_what_its_message_says_after_the_ask() {
    let mut place = ask_place();
    let mut root = place.asks[0].clone();
    let context = "The node runs out of memory at 64 MB.";
    root.blocks
        .push(chat::Block::Paragraph(vec![chat::Span::plain(context)]));
    place.asks = vec![root.clone()];
    place.root = Some(root);
    let (mut cx, _view) = waiting_on(vec![place]);
    cx.simulate_resize(1100., 760.);
    cx.run_until_parked();
    assert!(cx.has_text(context), "{:?}", cx.texts());
}

#[test]
fn nothing_waiting_says_so() {
    let (mut cx, _view) = waiting_on(Vec::new());
    assert!(cx.has_text("Nothing waiting"), "{:?}", cx.texts());
    export(&mut cx, "desk-empty-desktop");
}

#[test]
fn an_open_ask_is_a_card_whose_pick_posts_in_its_thread() {
    let (mut cx, view) = waiting_on(vec![ask_place()]);
    view.read(|desk| assert_eq!(desk.stacks.len(), 1));
    assert!(cx.has_text("Waiting on you"), "{:?}", cx.texts());
    assert!(cx.has_text("reviewer · 1 ask"), "{:?}", cx.texts());
    assert!(cx.has_text("#General"), "{:?}", cx.texts());
    export(&mut cx, "desk-desktop");
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    view.read(|desk| assert!(desk.card_open));
    assert!(cx.has_text("Which cache size should the node use?"));
    export(&mut cx, "desk-card-desktop");
    cx.simulate_click("desk-general-3-card-3-option-0");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-send");
    cx.run_until_parked();
    assert_eq!(posted_lines(&cx), [["64 MB"]]);
    view.read(|desk| assert!(!desk.card_open));
}

#[test]
fn a_phone_opens_an_asks_card_over_the_list_and_back_returns_to_it() {
    let (mut cx, view) = waiting_on(vec![ask_place()]);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(cx.has_text("Waiting on you"), "{:?}", cx.texts());
    export(&mut cx, "desk-phone");
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    view.read(|desk| assert!(desk.card_open));
    export(&mut cx, "desk-card-phone");
    cx.simulate_back();
    cx.run_until_parked();
    view.read(|desk| assert!(!desk.card_open));
    assert!(cx.has_text("Waiting on you"));
}

#[test]
fn a_stack_sends_one_reply_only_once_every_card_is_answered() {
    let mut place = ask_place();
    place.asks.push(second_ask(8));
    let (mut cx, view) = waiting_on(vec![place]);
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    view.read(|desk| {
        let cards = desk.selected_stack().map(|stack| stack.cards.len());
        assert_eq!(cards, Some(2));
    });
    cx.simulate_click("desk-general-3-card-3-option-1");
    cx.run_until_parked();
    cx.update(&view, |desk, _, cx| {
        desk.send_desk_answers(cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(posted_lines(&cx).is_empty(), "one card of two is no reply");
    cx.simulate_click("desk-general-3-next");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-card-4-option-0");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-send");
    cx.run_until_parked();
    assert_eq!(
        posted_lines(&cx),
        [[
            "Which cache size should the node use?: 128 MB",
            "Which disk?: SSD"
        ]]
    );
}

#[test]
fn ask_back_asks_the_open_cards_asker_and_names_every_other_asker_of_the_thread() {
    let mut place = ask_place();
    place.asks.push(second_ask(9));
    let (mut cx, view) = waiting_on(vec![place]);
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-next");
    cx.run_until_parked();
    cx.update(&view, |desk, _, cx| {
        desk.draft = view::TextField::new("Which zone is it for?");
        desk.ask_desk_back(cx);
        cx.notify();
    });
    cx.run_until_parked();
    let mentioned: Vec<Vec<u64>> = (posted_in_thread(&cx).iter())
        .map(|blocks| {
            (blocks.iter())
                .filter_map(|block| match block {
                    chat::Block::Paragraph(spans) => Some(spans),
                    _ => None,
                })
                .flatten()
                .flat_map(|span| &span.marks)
                .filter_map(|mark| match mark {
                    chat::Mark::Mention(Principal::Account(asker)) => Some(*asker),
                    _ => None,
                })
                .collect()
        })
        .collect();
    assert_eq!(
        mentioned,
        [vec![9, 8]],
        "the open card's asker first, then the thread's other asker so their ask stays open"
    );
}

#[test]
fn a_refused_answer_stays_on_its_card_with_the_reason() {
    let (mut cx, view) = waiting_on(vec![ask_place()]);
    cx.host()
        .refuse::<Submit<chat::Chat>>("unauthorized", "not a member");
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-card-3-option-0");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-send");
    cx.run_until_parked();
    view.read(|desk| {
        let stack = desk.selected_stack().expect("the refused stack stays");
        assert_eq!(
            stack.cards[0].picked,
            Some(0),
            "the pick is kept to send again"
        );
        assert!(desk.card_open);
        assert!(desk.sending.is_empty());
    });
    assert!(
        cx.find("desk-general-3-card-3-not-sent").is_some(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_refused_ask_back_gives_its_words_back() {
    let (mut cx, view) = waiting_on(vec![ask_place()]);
    cx.host()
        .refuse::<Submit<chat::Chat>>("unauthorized", "not a member");
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    cx.update(&view, |desk, _, cx| {
        desk.draft = view::TextField::new("Which zone is it for?");
        desk.ask_desk_back(cx);
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|desk| {
        assert_eq!(desk.draft.text(), "Which zone is it for?");
        assert!(desk.refused.contains_key("general-3"));
    });
}

#[test]
fn a_sealed_room_sends_the_reader_to_its_thread() {
    let (mut cx, view) = waiting_in(vec![ask_place()], vec![("general".into(), 1)]);
    view.read(|desk| assert!(desk.stacks[0].sealed));
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-card-3-option-0");
    cx.run_until_parked();
    cx.update(&view, |desk, _, cx| {
        desk.send_desk_answers(cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        posted_lines(&cx).is_empty(),
        "a plain post is refused in a sealed room"
    );
    assert!(
        cx.has_text("This conversation is sealed, so Inbox can't answer it: answer in the thread."),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("desk-general-3-open-thread").is_some());
}

fn saved_message(seq: u64, author: u64, text: &str, saved_at: u64) -> chat::SavedMessage {
    let blocks = chat::parse_message(text);
    chat::SavedMessage {
        saved_at,
        message: MsgRow {
            text: chat::plain_text(&blocks),
            blocks,
            ..row(seq, author)
        },
    }
}

fn two_saved() -> Vec<chat::SavedMessage> {
    vec![
        saved_message(5, 9, "The runbook is ops/disk.md", 2_000),
        saved_message(2, 8, "Inbox is live", 1_000),
    ]
}

fn saves(cx: &TestAppContext) -> Vec<(u64, bool)> {
    let sent = cx.host().requests::<Submit<chat::Chat>>();
    (sent.into_iter())
        .filter_map(|op| match op {
            Op::SaveMessage { seq, saved, .. } => Some((seq, saved)),
            _ => None,
        })
        .collect()
}

fn shown(desk: &Inbox) -> Vec<(u64, bool)> {
    (desk.saved_shown().iter())
        .map(|shown| match shown {
            crate::inbox::saved::Shown::Kept(saved) => (saved.message.seq, true),
            crate::inbox::saved::Shown::Removed(saved) => (saved.message.seq, false),
        })
        .collect()
}

#[test]
fn the_saved_tab_lists_saved_messages_newest_saved_first() {
    let (mut cx, view) = desk_with(Vec::new(), Vec::new(), two_saved());
    assert!(!cx.has_text("Inbox is live"));
    cx.simulate_click("desk-tab-saved");
    cx.run_until_parked();
    assert!(
        cx.has_text("The runbook is ops/disk.md"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Inbox is live"));
    assert!(cx.has_text("#General"));
    view.read(|desk| assert_eq!(shown(desk), [(5, true), (2, true)]));
    export(&mut cx, "desk-saved-desktop");
}

#[test]
fn a_message_taken_out_of_saved_shows_undo_which_saves_it_again() {
    let (mut cx, view) = desk_with(Vec::new(), Vec::new(), two_saved());
    cx.simulate_click("desk-tab-saved");
    cx.run_until_parked();
    cx.simulate_click("desk-saved-general-5-unsave");
    cx.run_until_parked();
    assert_eq!(saves(&cx), [(5, false)]);
    assert!(cx.has_text("Removed from Saved"), "{:?}", cx.texts());
    view.read(|desk| assert_eq!(shown(desk), [(5, false), (2, true)]));
    export(&mut cx, "desk-saved-removed-desktop");
    cx.simulate_click("desk-saved-general-5-removed-undo");
    cx.run_until_parked();
    assert_eq!(saves(&cx), [(5, false), (5, true)]);
    assert!(!cx.has_text("Removed from Saved"));
}

#[test]
fn leaving_the_saved_tab_lets_a_removed_row_go() {
    let (mut cx, view) = desk_with(Vec::new(), Vec::new(), two_saved());
    cx.simulate_click("desk-tab-saved");
    cx.run_until_parked();
    cx.simulate_click("desk-saved-general-5-unsave");
    cx.run_until_parked();
    cx.simulate_click("desk-tab-waiting");
    cx.run_until_parked();
    cx.simulate_click("desk-tab-saved");
    cx.run_until_parked();
    view.read(|desk| assert!(desk.removed.is_empty()));
    assert!(!cx.has_text("Removed from Saved"));
}

#[test]
fn nothing_saved_says_so() {
    let (mut cx, _view) = desk_with(Vec::new(), Vec::new(), Vec::new());
    cx.simulate_click("desk-tab-saved");
    cx.run_until_parked();
    assert!(cx.has_text("Nothing saved"), "{:?}", cx.texts());
    export(&mut cx, "desk-saved-empty-desktop");
}

#[test]
fn a_phone_shows_the_saved_tab_beside_waiting_on_you() {
    let (mut cx, _view) = desk_with(vec![ask_place()], Vec::new(), two_saved());
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(cx.has_text("Waiting on you"), "{:?}", cx.texts());
    cx.simulate_click("desk-tab-saved");
    cx.run_until_parked();
    assert!(cx.has_text("Inbox is live"), "{:?}", cx.texts());
    export(&mut cx, "desk-saved-phone");
}

#[test]
fn a_saved_row_names_its_mentions_and_finds_a_file_in_a_fold() {
    let file = chat::message::Attachment {
        path: "/shared/notes.txt".into(),
        snapshot: [0; 32],
        name: "notes.txt".into(),
        size: 3,
        content_type: "text/plain".into(),
    };
    let mut saved = saved_message(5, 9, "<@8> the runbook is ops/disk.md", 2_000);
    saved.message.blocks.push(chat::Block::Details {
        summary: Vec::new(),
        blocks: vec![chat::Block::Attachment(file)],
    });
    let (mut cx, view) = desk_with(Vec::new(), Vec::new(), vec![saved]);
    view.read(|desk| assert!(matches!(desk.saved, Loadable::Idle)));
    cx.simulate_click("desk-tab-saved");
    cx.run_until_parked();
    assert!(
        cx.has_text("@reviewer the runbook is ops/disk.md"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("notes.txt"), "{:?}", cx.texts());
}

#[test]
fn the_answered_tab_lists_answers_newest_first_a_page_at_a_time() {
    let (mut cx, _view) = desk_with(Vec::new(), Vec::new(), Vec::new());
    cx.simulate_click("desk-tab-answered");
    cx.run_until_parked();
    assert!(cx.has_text("Which disk?"), "{:?}", cx.texts());
    assert!(cx.has_text("Your answer: SSD"));
    assert!(
        !cx.has_text("Which cache size should the node use?"),
        "the older answer waits for the next page"
    );
    cx.simulate_click("desk-answered-more");
    cx.run_until_parked();
    assert!(
        cx.has_text("Which cache size should the node use?"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Your answer: 128 MB"));
    assert!(cx.find("desk-answered-more").is_none(), "the listing ended");
    export(&mut cx, "desk-answered-desktop");
}

#[test]
fn nothing_answered_says_so() {
    let (mut cx, _view) = desk_answering(Vec::new(), Vec::new(), Vec::new(), Vec::new());
    cx.simulate_click("desk-tab-answered");
    cx.run_until_parked();
    assert!(cx.has_text("Nothing answered"), "{:?}", cx.texts());
}

#[test]
fn a_phone_shows_the_answered_tab() {
    let (mut cx, _view) = desk_with(vec![ask_place()], Vec::new(), Vec::new());
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx.simulate_click("desk-tab-answered");
    cx.run_until_parked();
    assert!(cx.has_text("Your answer: SSD"), "{:?}", cx.texts());
    export(&mut cx, "desk-answered-phone");
}

#[test]
fn a_page_whose_answers_are_all_out_of_reach_still_offers_the_next() {
    let pages = vec![Vec::new(), two_answers().remove(1)];
    let (mut cx, _view) = desk_answering(Vec::new(), Vec::new(), Vec::new(), pages);
    cx.simulate_click("desk-tab-answered");
    cx.run_until_parked();
    assert!(!cx.has_text("Nothing answered"), "{:?}", cx.texts());
    cx.simulate_click("desk-answered-more");
    cx.run_until_parked();
    assert!(cx.has_text("Your answer: 128 MB"), "{:?}", cx.texts());
}

fn dismissed(cx: &TestAppContext) -> Vec<(String, u64)> {
    (cx.host().requests::<Submit<chat::Chat>>().into_iter())
        .filter_map(|op| match op {
            Op::DismissAsk { channel_id, seq } => Some((channel_id, seq)),
            _ => None,
        })
        .collect()
}

fn cards_shown(view: &Entity<Inbox>) -> Option<Vec<u64>> {
    view.read(|desk| {
        (desk.selected_stack()).map(|stack| stack.cards.iter().map(|card| card.seq).collect())
    })
}

#[test]
fn dismiss_takes_the_open_card_off_the_desk_without_a_reply() {
    let mut place = ask_place();
    place.asks.push(second_ask(8));
    let (mut cx, view) = waiting_on(vec![place]);
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-dismiss");
    cx.run_until_parked();
    assert_eq!(dismissed(&cx), [("general".to_owned(), 3)]);
    assert_eq!(cards_shown(&view), Some(vec![4]));
    view.read(|desk| assert!(desk.card_open));
    cx.simulate_click("desk-general-3-dismiss");
    cx.run_until_parked();
    assert_eq!(
        dismissed(&cx),
        [("general".to_owned(), 3), ("general".to_owned(), 4)]
    );
    view.read(|desk| {
        assert!(desk.stacks.is_empty());
        assert!(!desk.card_open);
        assert!(desk.sending.is_empty());
    });
    assert!(
        posted_in_thread(&cx).is_empty(),
        "a dismissal posts nothing"
    );
}

#[test]
fn a_refused_dismissal_keeps_the_card_with_the_reason() {
    let (mut cx, view) = waiting_on(vec![ask_place()]);
    cx.host()
        .refuse::<Submit<chat::Chat>>("unauthorized", "not a member");
    cx.simulate_click("desk-general-3");
    cx.run_until_parked();
    cx.simulate_click("desk-general-3-dismiss");
    cx.run_until_parked();
    assert_eq!(cards_shown(&view), Some(vec![3]));
    view.read(|desk| {
        assert!(desk.card_open);
        assert!(desk.sending.is_empty());
    });
    let note = cx.find("desk-general-3-card-3-not-sent");
    assert!(note.is_some(), "{:?}", cx.texts());
    assert!(
        (cx.texts().iter()).any(|text| text.starts_with("Not dismissed")),
        "{:?}",
        cx.texts()
    );
}
