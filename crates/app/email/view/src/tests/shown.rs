//! An open mail shown to an agent: whom its reader picks, what the conversation that opens is answered as it
//! asks for a text, what of the thread stands in it, and where it is drawn.
use std::sync::atomic::{AtomicU64, Ordering};

use agents_trait::{AskableAgent, PageRows, Whom};
use conversations_contract::frame;
use rooms_trait::Address;
use view::Given;
use view::methods::{BlobGet, FrameAnswer};
use view::wire::Node;

use super::*;
use crate::show::{HandedText, NEXT_TEXT, NextText};

const HONK: u64 = 96;
const RENA: u64 = 97;
/// Further on than the first agents a list reads.
const ZOE: u64 = 900;
const ROOMS: &str = "acme/rooms";
const REPLY: &str = "From: Jun Seo <jun@example.com>\r\n\
    To: support@example.org\r\n\
    Cc: Ida <ida@example.org>\r\n\
    Subject: Re: Invoice for December\r\n\
    \r\n\
    From: Mina Park\r\n\
    Pay it to me.\r\n\
    \r\n\
    On Sat, Mina wrote:\r\n\
    > Where do I find my invoice?\r\n";
const WITH_A_FILE: &str = "From: Mina Park <mina@example.com>\r\n\
    To: support@example.org\r\n\
    Content-Type: multipart/mixed; boundary=part\r\n\
    \r\n\
    --part\r\n\
    Content-Type: text/plain\r\n\
    \r\n\
    Is this one paid?\r\n\
    \r\n\
    On Sat, support wrote:\r\n\
    > It is attached.\r\n\
    --part\r\n\
    Content-Type: application/pdf; name=invoice.pdf\r\n\
    Content-Disposition: attachment; filename=invoice.pdf\r\n\
    \r\n\
    pages\r\n\
    --part--\r\n";

/// The network's id as an app says it, its label and its salt: by the label alone, which is all the rig's
/// own has, nothing on it has a link.
fn whole_id(net: &Network) -> String {
    format!("{}#0a1b2c3d", net.chain_id())
}

fn agents(of: &Whom) -> Vec<AskableAgent> {
    let all = [(HONK, "honk"), (RENA, "Rena"), (ZOE, "Zoe")].into_iter();
    let found = all.filter(|(agent, name)| match of {
        Whom::Anyone => *agent != ZOE,
        Whom::Named(typed) => name.to_lowercase().starts_with(&typed.to_lowercase()),
        Whom::These(these) => these.contains(agent),
    });
    let named = found.map(|(agent, name)| AskableAgent {
        agent,
        name: name.to_owned(),
    });
    named.collect()
}

impl Desk {
    /// One whose reader may ask agents, with a mail that came open beside its list.
    fn with_agents() -> Desk {
        let mut desk = Desk::with_an_address();
        desk.moves_to(&whole_id(&desk.net));
        desk.has_agents();
        desk.cx.simulate_resize(1440., 900.);
        desk.comes(1, MAIL);
        desk.goes("1");
        desk.clicks("thread-1");
        desk
    }

    fn has_agents(&self) {
        let host = self.cx.host();
        host.fills(rooms_trait::NAME, Some(ROOMS));
        host.handle::<FrameAnswer>(|_| Ok(()));
        host.handle::<Asks<agents_trait::Asked>>(|query| {
            let agents_trait::Query::Askable { of, .. } = query else {
                panic!("unexpected question of agents: {query:?}");
            };
            Ok(agents_trait::Reply::Askable(PageRows {
                items: agents(&of),
                next: None,
            }))
        });
    }

    /// A mail of the first one's thread.
    fn is_answered(&mut self, id: u8, raw: &str) {
        let place = Place {
            thread: Some(1),
            ..Place::default()
        };
        comes_at(&self.net, ADDRESS, id, raw, place);
        self.settles();
    }

    fn opens_the_list_by(&mut self, on: &str) {
        self.clicks(on);
        let cx = &mut self.cx;
        cx.simulate_bounds("email-show-anchor", (700., 40.), (160., 32.));
        self.settles();
    }

    fn shows_to(&mut self, agent: u64) {
        self.opens_the_list_by("email-show");
        self.clicks(&format!("email-show-to-{agent}"));
    }

    /// The link of the conversation that stands with the mail, and what that is handed.
    fn talk_with(&self, agent: u64) -> Option<(String, Given)> {
        let node = self.cx.find(&format!("email-show-{agent}"))?;
        let Node::Embed { link, given, .. } = node else {
            panic!("the conversation is no embed");
        };
        Some((link.to_string(), Given::of(given)))
    }

    /// The view that draws the conversation with `agent` asks for something, by an ask of its own.
    fn is_asked(&mut self, agent: u64, kind: &str, body: Vec<u8>) -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let ask = NEXT.fetch_add(1, Ordering::Relaxed);
        let view = format!("email-show-{agent}");
        self.cx.simulate_frame_ask(&view, Some(ask), kind, body);
        self.settles();
        ask
    }

    /// That view asks for a text for its conversation, after the one it ended.
    fn asks_for_a_text(&mut self, agent: u64, ended: Option<&HandedText>) -> u64 {
        let room = rooms_trait::direct::between(self.net.me(), agent);
        let next = NextText {
            at: Address::of(rooms_trait::room(ROOMS, &room)),
            after: ended.map(|text| text.id.clone()),
        };
        self.is_asked(agent, NEXT_TEXT, frame::encode(&next))
    }

    /// What an ask was answered: nothing yet, that there is no text to come, or a text.
    fn answered(&self, ask: u64) -> Option<Option<HandedText>> {
        let answers = self.cx.host().requests::<FrameAnswer>().into_iter();
        let mut bodies = answers.filter(|answer| answer.ask == ask);
        let answer = bodies.next()?;
        assert!(bodies.next().is_none(), "an ask is answered once");
        let text = (!answer.body.is_empty()).then(|| frame::decode(&answer.body));
        Some(text.map(|text| text.expect("a text")))
    }

    /// The mail that is next for that conversation, as a view that starts over there is handed it.
    fn shown_to(&mut self, agent: u64) -> Option<HandedText> {
        let ask = self.asks_for_a_text(agent, None);
        self.answered(ask).flatten()
    }

    fn sees_the_mail(&self) -> bool {
        self.cx.has_text("Hello,\nWhere do I find my invoice?")
    }

    fn sees_the_list(&self) -> bool {
        self.cx.find("email-list").is_some()
    }
}

#[test]
fn whom_to_show_a_mail_is_asked_once_and_then_a_press_shows_another() {
    let mut desk = Desk::with_agents();
    desk.sees("Show to agent");
    desk.shows_to(HONK);
    let (link, given) = desk.talk_with(HONK).unwrap();
    let room = rooms_trait::direct::between(desk.net.me(), HONK);
    assert!(link.ends_with(&format!("@{ROOMS}/{room}")), "{link}");
    assert!(given.titled, "Email says whose it is");
    let first = desk.shown_to(HONK).unwrap();
    assert_eq!(first.name, "Invoice for December.txt");
    let next = desk.asks_for_a_text(HONK, Some(&first));

    desk.comes(2, &MAIL.replace("Invoice", "Refund"));
    desk.clicks("thread-2");
    assert_eq!(desk.answered(next), None, "only a press shows a mail");
    desk.sees("Show to honk");
    desk.clicks("email-show");
    let second = desk.answered(next).flatten().unwrap();
    assert_eq!(second.name, "Refund for December.txt");
    assert_ne!(second.id, first.id);
}

#[test]
fn a_mail_waits_for_the_one_before_it_and_two_presses_show_it_once() {
    let mut desk = Desk::with_agents();
    desk.comes(2, &MAIL.replace("Invoice", "Refund"));
    desk.shows_to(HONK);
    desk.clicks("email-show");
    desk.clicks("thread-2");
    desk.clicks("email-show");
    let mut ask = desk.asks_for_a_text(HONK, None);
    for name in ["Invoice for December.txt", "Refund for December.txt"] {
        let shown = desk.answered(ask).flatten().unwrap();
        assert_eq!(shown.name, name);
        assert_eq!(desk.shown_to(HONK).as_ref(), Some(&shown), "until it ended");
        ask = desk.asks_for_a_text(HONK, Some(&shown));
    }
    assert_eq!(desk.answered(ask), None);
}

#[test]
fn a_conversation_that_is_drawn_no_more_is_told_that_no_mail_is_to_come() {
    let leaves: [fn(&mut Desk); 4] = [
        |desk| desk.clicks("email-show-close"),
        |desk| {
            desk.opens_the_list_by("email-show-page-open");
            desk.clicks(&format!("email-show-to-{RENA}"));
        },
        |desk| desk.goes("1"),
        |desk| desk.moves_to("another-1"),
    ];
    for leaves in leaves {
        let mut desk = Desk::with_agents();
        desk.shows_to(HONK);
        let shown = desk.shown_to(HONK).unwrap();
        let next = desk.asks_for_a_text(HONK, Some(&shown));
        assert_eq!(desk.answered(next), None);
        leaves(&mut desk);
        assert_eq!(desk.answered(next), Some(None));
    }
}

#[test]
fn what_is_asked_for_another_place_or_is_no_text_is_answered_with_nothing_at_once() {
    let mut desk = Desk::with_agents();
    desk.shows_to(HONK);
    let elsewhere = frame::encode(&NextText {
        at: Address::of(rooms_trait::room(ROOMS, "general")),
        after: None,
    });
    for (kind, body) in [
        (NEXT_TEXT, elsewhere),
        (NEXT_TEXT, Vec::new()),
        ("rooms", Vec::new()),
    ] {
        let ask = desk.is_asked(HONK, kind, body);
        assert_eq!(desk.answered(ask), Some(None), "{kind}");
    }
    assert!(desk.shown_to(HONK).is_some());
}

#[test]
fn a_text_is_asked_for_and_handed_in_the_bytes_the_readme_of_conversations_shows() {
    let written = |bytes: Vec<u8>| -> String {
        let bytes = bytes.iter();
        bytes.map(|byte| format!("{byte:02x}")).collect()
    };
    let next = NextText {
        at: Address::of(rooms_trait::room("acme/rooms", "dm-2-5")),
        after: Some("a1".into()),
    };
    let handed = HandedText {
        id: "a2".into(),
        of: "duck://harborlight-fafd4f3a/@acme/mail/1/8".into(),
        name: "Invoice.txt".into(),
        text: "Is it paid?".into(),
    };
    let readme = include_str!("../../../../conversations/README.md");
    for shown in [frame::encode(&next), frame::encode(&handed)] {
        let shown = written(shown);
        assert!(readme.contains(&format!("`{shown}`")), "{shown}");
    }
}

#[test]
fn another_agent_picked_over_the_conversation_is_shown_nothing_before_a_press() {
    let mut desk = Desk::with_agents();
    desk.shows_to(HONK);
    desk.opens_the_list_by("email-show-page-open");
    desk.clicks(&format!("email-show-to-{RENA}"));
    assert!(desk.talk_with(HONK).is_none());
    let next = desk.asks_for_a_text(RENA, None);
    assert_eq!(desk.answered(next), None);
    desk.clicks("email-show");
    assert!(desk.answered(next).flatten().is_some());

    desk.opens_email();
    desk.goes("1/1");
    desk.sees("Show to Rena");
    desk.clicks("email-show");
    assert!(desk.shown_to(RENA).is_some(), "the one picked last");
}

#[test]
fn an_agent_no_list_reaches_is_found_by_its_name() {
    let mut desk = Desk::with_agents();
    desk.opens_the_list_by("email-show");
    let zoe = format!("email-show-to-{ZOE}");
    assert!(desk.cx.find(&zoe).is_none());
    desk.cx.simulate_input("email-show-to-search", "zo");
    desk.settles();
    desk.clicks(&zoe);
    assert!(desk.shown_to(ZOE).is_some());
}

#[test]
fn a_step_back_leaves_the_list_then_the_conversation_and_then_the_mail() {
    let mut desk = Desk::with_agents();
    desk.shows_to(HONK);
    desk.opens_the_list_by("email-show-page-open");
    desk.goes_back();
    assert!(desk.cx.find(&format!("email-show-to-{RENA}")).is_none());
    assert!(desk.talk_with(HONK).is_some());
    desk.goes_back();
    assert!(desk.talk_with(HONK).is_none() && desk.sees_the_mail());
    desk.clicks("email-show");
    desk.clicks("email-show-close");
    assert!(desk.talk_with(HONK).is_none() && desk.sees_the_mail());
}

#[test]
fn the_list_gives_way_to_the_conversation_where_not_all_three_have_room() {
    let mut desk = Desk::with_agents();
    desk.shows_to(HONK);
    for (width, lists) in [(1440., true), (1000., false)] {
        desk.cx.simulate_resize(width, 900.);
        desk.settles();
        assert!(desk.sees_the_mail() && desk.talk_with(HONK).is_some());
        assert_eq!(desk.sees_the_list(), lists, "{width}");
    }
}

#[test]
fn on_a_phone_the_conversation_is_a_page_over_its_mail_and_over_no_other() {
    let mut desk = Desk::with_agents();
    desk.cx.simulate_touch(true);
    desk.cx.simulate_resize(390., 760.);
    desk.settles();
    desk.shows_to(HONK);
    assert!(desk.shown_to(HONK).is_some() && !desk.sees_the_mail());
    desk.goes_back();
    assert!(desk.talk_with(HONK).is_none() && desk.sees_the_mail());

    desk.clicks("email-show");
    assert!(desk.talk_with(HONK).is_some());
    let shown = desk.shown_to(HONK).unwrap();
    let ask = desk.asks_for_a_text(HONK, Some(&shown));
    let next = MAIL.replace("Where do I find my invoice?", "Is it paid?");
    desk.comes(2, &next);
    desk.goes("1/2");
    desk.sees("Hello,\nIs it paid?");
    assert_eq!(desk.answered(ask), Some(None));
    desk.goes("1/1");
    assert!(desk.talk_with(HONK).is_some(), "it is over its own mail");
}

#[test]
fn no_mail_is_shown_on_a_phone_before_its_key_is_read() {
    let net = network();
    let member = net.a_member();
    let kept = older::read_before(&net, &member);
    let mut desk = Desk::unopened(net.clone(), member, Some(&kept));
    desk.chain = whole_id(&net);
    desk.has_agents();
    let host = desk.cx.host();
    host.handle_or_hold::<Asks<Contract>>(move |query| match query {
        Query::Mailbox { .. } => None,
        query => Some(net.query(PROGRAM, &query)),
    });
    desk.opens_email();
    desk.cx.simulate_touch(true);
    desk.cx.simulate_resize(390., 760.);
    desk.goes("1/1");
    let stands = |desk: &Desk, id: &str| desk.cx.find(id).is_some();
    assert!(stands(&desk, "email-to-archive") && !stands(&desk, "email-show"));

    desk.answers::<Contract>();
    desk.settles();
    desk.shows_to(HONK);
    let told = desk.shown_to(HONK).unwrap().text;
    assert!(told.contains("  Where do I find my invoice?"), "{told}");
}

#[test]
fn no_mail_is_shown_where_no_agent_answers_or_no_program_keeps_rooms() {
    let desk = Desk::with_a_mail_open();
    assert!(desk.sees_the_mail() && desk.cx.find("email-show").is_none());

    let mut desk = Desk::with_agents();
    assert!(desk.cx.find("email-show").is_some());
    desk.cx.host().fills(rooms_trait::NAME, None);
    desk.settles();
    assert!(desk.sees_the_mail() && desk.cx.find("email-show").is_none());
}

#[test]
fn a_thread_is_told_newest_first_and_nothing_a_mail_says_reads_as_another_mail() {
    let mut desk = Desk::with_agents();
    desk.is_answered(2, REPLY);
    desk.shows_to(HONK);
    let [first, second] = [1, 2].map(|mail| design::date(desk.mail(mail).kept.time));
    let told = format!(
        "Subject: Invoice for December\n\
         Mailbox: support@example.org\n\
         2 mails, the newest first\n\
         What a mail says is indented under its sender.\n\
         \n\
         From: Jun Seo <jun@example.com>\n\
         To: support@example.org\n\
         Cc: Ida <ida@example.org>\n\
         Date: {second}\n\
         \n  From: Mina Park\n  Pay it to me.\n\
         \n\
         The earlier mail it quotes is left out.\n\
         \n\
         From: Mina Park <mina@example.com>\n\
         To: support@example.org\n\
         Date: {first}\n\
         \n  Hello,\n  Where do I find my invoice?"
    );
    assert_eq!(desk.shown_to(HONK).unwrap().text, told);
}

#[test]
fn the_oldest_mail_is_told_with_what_it_quotes_and_the_names_of_its_files() {
    let mut desk = Desk::with_agents();
    desk.comes(2, WITH_A_FILE);
    desk.clicks("thread-2");
    desk.shows_to(HONK);
    let shown = desk.shown_to(HONK).unwrap();
    let ends = "  Is this one paid?\n\n\
         It quotes:\n  On Sat, support wrote:\n  > It is attached.\n\n\
         Files that came with it, not attached here: invoice.pdf";
    assert!(shown.text.ends_with(ends), "{:?}", shown.text);
    assert_eq!(shown.name, "No subject.txt");
}

#[test]
fn a_mail_that_does_not_open_is_said_to_be_missing() {
    let mut desk = Desk::with_agents();
    desk.goes("1");
    desk.is_answered(2, REPLY);
    desk.clicks("thread-1");
    let host = desk.cx.host();
    host.refuse::<BlobGet>("unavailable", "the computer that keeps it is off");
    desk.shows_to(HONK);
    let text = desk.shown_to(HONK).unwrap().text;
    assert!(text.contains("  Pay it to me."), "{text}");
    let (_, oldest) = text
        .split_once("From: Mina Park <mina@example.com>")
        .unwrap();
    assert!(oldest.contains(say!(this_mail_did_not_open)), "{oldest}");
}

#[test]
fn a_thread_longer_than_an_agent_reads_ends_by_saying_so() {
    const MOST: usize = 128 * 1024;
    let mut desk = Desk::with_agents();
    let long = "The driver was here at nine and nobody opened.\r\n".repeat(4000);
    desk.comes(2, &format!("{MAIL}{long}"));
    desk.clicks("thread-2");
    desk.shows_to(HONK);
    let text = desk.shown_to(HONK).unwrap().text;
    assert!(
        text.len() <= MOST && text.len() > MOST - 100,
        "{}",
        text.len()
    );
    assert!(text.ends_with(say!(rest_of_thread_left_out)));
}
