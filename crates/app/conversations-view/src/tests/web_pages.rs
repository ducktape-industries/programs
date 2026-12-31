//! A web page a message links: read by the host as the message goes, shown under it once the
//! network holds it, and drawn from what the network keeps, on a desktop and on a phone. Where the network
//! knows the address as a thing outside, the card is that thing's.
use super::two_writers::{editing, saves, writes};
use super::*;
use conversations::frame::POST;
use conversations::{Block, LinkedPage, Mark, Op, PagePicture, Span, WebPage};
use view::methods::{
    self, ClipboardWrite, FrameAsk, HostMethods, Hosted, LinkPage, LinkPlace, Method, OpPut,
    Putting,
};
use view::testing::laid::laid;
use view::wire::Node;

const LINK: &str = "https://example.com/blog/a-post?from=a-friend#comments";
const TITLE: &str = "How the post came about";
const SAID: &str = "What the post is about.";

fn a_page_says() -> WebPage {
    WebPage {
        title: TITLE.into(),
        description: Some(SAID.into()),
        picture: Some(PagePicture {
            blob: abi::BlobId::Sha256([7; 32]),
            width: 720,
            height: 378,
        }),
    }
}

fn read_by_the_host() -> methods::LinkedPage {
    methods::LinkedPage {
        title: TITLE.into(),
        description: Some(SAID.into()),
        picture: Some(methods::PagePicture {
            jpeg: vec![0xff, 0xd8],
            width: 720,
            height: 378,
        }),
    }
}

fn linking(text: &str, marks: Vec<Mark>) -> Talk {
    let talk = Talk::new();
    talk.rows.borrow_mut().push(MsgRow {
        blocks: vec![Block::Paragraph(vec![Span {
            text: text.into(),
            marks,
        }])],
        ..row(4, 8, text)
    });
    talk
}

fn showing(page: WebPage) -> Talk {
    let talk = linking(LINK, vec![Mark::Link(LINK.into())]);
    talk.web_pages.borrow_mut().push(LinkedPage {
        seq: 4,
        address: LINK.into(),
        page,
    });
    talk
}

fn part(name: &str) -> String {
    format!("chat-message-m4-link-0-{name}")
}

fn holds(node: &Node, key: &str) -> bool {
    node.key() == Some(key) || node.children().iter().any(|child| holds(child, key))
}

fn pictures_in(node: &Node) -> usize {
    let within = node.children().iter().map(pictures_in);
    usize::from(matches!(node, Node::Image { .. })) + within.sum::<usize>()
}

fn pictures(cx: &TestAppContext) -> usize {
    cx.find(&part("page")).map_or(0, pictures_in)
}

fn shown_under(talk: &Talk) -> Vec<(u64, String, WebPage)> {
    let posted = talk.posted.borrow();
    let shown = posted.iter().filter_map(|op| match op {
        Op::ShowWebPage {
            seq, address, page, ..
        } => Some((*seq, address.clone(), page.as_ref()?.read()?)),
        _ => None,
    });
    shown.collect()
}

fn reads_pages(cx: &mut TestAppContext) {
    cx.host()
        .handle::<LinkPage>(|_| Ok(Some(read_by_the_host())));
}

fn send(cx: &mut TestAppContext, words: &str) {
    let key = format!("draft-{}", place());
    cx.simulate_input(&format!("{key}/editor"), words);
    cx.simulate_click(&format!("{key}/send"));
    cx.run_until_parked();
}

fn posts(talk: &Talk) -> usize {
    let posted = talk.posted.borrow();
    let posts = posted.iter().filter(|op| matches!(op, Op::Post { .. }));
    posts.count()
}

fn the_network_holds(cx: &mut TestAppContext, talk: &Talk, message_id: String) {
    talk.rows.borrow_mut().push(MsgRow {
        message_id,
        ..row(9, 7, LINK)
    });
    moved(cx);
}

#[test]
fn a_sent_message_waits_for_no_page_and_the_page_is_shown_under_it_once_it_is_held() {
    let (mut cx, view, talk) = open_on(Talk::new(), |cx| cx.host().never::<LinkPage>());
    let held = cx.host().stream::<OpPut>();
    send(&mut cx, &format!("look {LINK}"));
    assert_eq!(cx.host().requests::<LinkPage>(), [LINK]);
    assert_eq!(posts(&talk), 1, "the message went while the site is read");
    let message_id = waiting_id(&view);
    the_network_holds(&mut cx, &talk, message_id);
    reads_pages(&mut cx);
    cx.host().answer_held::<LinkPage>();
    cx.run_until_parked();
    assert!(shown_under(&talk).is_empty(), "its picture goes up first");
    held.send(Putting::Held(vec![[7; 32]]));
    cx.run_until_parked();
    assert_eq!(shown_under(&talk), [(9, LINK.to_owned(), a_page_says())]);
}

#[test]
fn a_picture_that_does_not_go_up_leaves_the_words() {
    let (mut cx, view, talk) = open_on(Talk::new(), reads_pages);
    cx.host().refuse::<OpPut>("unavailable", "no node answered");
    send(&mut cx, LINK);
    let message_id = waiting_id(&view);
    the_network_holds(&mut cx, &talk, message_id);
    let words_alone = WebPage {
        picture: None,
        ..a_page_says()
    };
    assert_eq!(shown_under(&talk), [(9, LINK.to_owned(), words_alone)]);
}

#[test]
fn a_page_the_host_reads_nothing_of_is_not_shown() {
    let (mut cx, view, talk) = open_on(Talk::new(), |cx| {
        cx.host().handle::<LinkPage>(|_| Ok(None));
    });
    send(&mut cx, LINK);
    let message_id = waiting_id(&view);
    the_network_holds(&mut cx, &talk, message_id);
    assert!(shown_under(&talk).is_empty());
}

#[test]
fn no_page_is_read_for_a_sealed_room_or_a_plain_address_or_by_a_host_that_reads_none() {
    let sealed = Talk::new();
    sealed.sealing.borrow_mut().push(at().resource);
    let (mut cx, _view, _) = open_on(sealed, |cx| {
        reads_pages(cx);
        cx.host().never::<FrameAsk>();
    });
    super::seals::hears(&mut cx);
    send(&mut cx, LINK);
    let asked = cx.host().requests::<FrameAsk>();
    let posted = asked.iter().filter(|asking| asking.kind == POST).count();
    assert_eq!(posted, 1, "the message went to be sealed");
    assert!(cx.host().requests::<LinkPage>().is_empty(), "sealed");

    let (mut cx, _view, _) = open_on(Talk::new(), reads_pages);
    send(
        &mut cx,
        "http://example.com/plain and `https://example.com/code`",
    );
    assert!(cx.host().requests::<LinkPage>().is_empty(), "plain or code");

    let (mut cx, _view, _) = open_on(Talk::new(), |cx| {
        reads_pages(cx);
        cx.host().handle::<HostMethods>(|()| {
            let kinds = methods::ALL.iter().filter(|kind| **kind != LinkPage::KIND);
            Ok(Hosted {
                level: 106,
                kinds: kinds.map(|kind| (*kind).to_owned()).collect(),
            })
        });
    });
    send(&mut cx, LINK);
    assert!(cx.host().requests::<LinkPage>().is_empty(), "older host");
}

#[test]
fn an_edit_reads_only_the_pages_it_adds() {
    let before = "see https://example.com/one";
    let (mut cx, _view, talk) = editing(false, before);
    reads_pages(&mut cx);
    cx.host().refuse::<OpPut>("unavailable", "no node answered");
    writes(&mut cx, &format!("{before} and {LINK}"));
    saves(&mut cx, false);
    assert_eq!(cx.host().requests::<LinkPage>(), [LINK]);
    let shown: Vec<_> = (shown_under(&talk).into_iter())
        .map(|(seq, address, _)| (seq, address))
        .collect();
    assert_eq!(shown, [(1, LINK.to_owned())]);
}

#[test]
fn a_page_shows_its_title_site_words_and_picture_and_opens_where_it_is_pressed() {
    for touch in [false, true] {
        let (mut cx, _view) = beside_faces(touch, showing(a_page_says()));
        for shown in [TITLE, "example.com", SAID] {
            assert!(cx.has_text(shown), "{shown}, touch {touch}");
        }
        assert_eq!(pictures(&cx), 1);
        let pressed = cx.node(&part("open"));
        assert!(
            holds(pressed, &part("page")),
            "one press for the whole card"
        );
        cx.simulate_click(&part("open"));
        cx.run_until_parked();
        assert_eq!(cx.host().visited(LinkPlace::Here), [LINK]);
    }
}

#[test]
fn a_menu_opened_on_a_page_copies_its_link_among_several() {
    for (touch, copies) in [
        (false, "chat-menu-copy-link-address"),
        (true, "chat-actions-copy-link-address"),
    ] {
        let talk = showing(a_page_says());
        let another = Span {
            text: "the tape".into(),
            marks: vec![Mark::Link("https://example.com/tape".into())],
        };
        for row in talk.rows.borrow_mut().iter_mut() {
            row.blocks.push(Block::Paragraph(vec![another.clone()]));
        }
        let (mut cx, _view) = beside_faces(touch, talk);
        cx.host().handle::<ClipboardWrite>(|_| Ok(()));
        again::opens_the_menu(&mut cx, &part("open"), touch);
        again::clicks(&mut cx, copies);
        assert_eq!(cx.host().requests::<ClipboardWrite>(), [LINK]);
    }
}

type Opened = (TestAppContext, Entity<Conversation>);
type Opens = fn(Talk) -> Opened;

fn beside_faces(touch: bool, talk: Talk) -> Opened {
    let (mut cx, view, _) = open_on(talk, |_| {});
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 640.);
        cx.run_until_parked();
    }
    (cx, view)
}

fn page_wide_on_a_phone(talk: Talk) -> Opened {
    full_width::drawn(true, full_width::page_wide(), talk, |_| {})
}

fn picturing((width, height): (u32, u32), said_by: u64) -> Talk {
    let picture = PagePicture {
        blob: abi::BlobId::Sha256([7; 32]),
        width,
        height,
    };
    let talk = showing(WebPage {
        picture: Some(picture),
        ..a_page_says()
    });
    for row in talk.rows.borrow_mut().iter_mut() {
        row.author = Principal::Account(said_by);
    }
    talk
}

#[test]
fn a_card_ends_right_under_its_picture_in_a_pane_of_any_width() {
    const LAID_IN_WHOLE_PIXELS: f32 = 2.;
    let opens: [(u64, Opens); 5] = [
        (8, |talk| beside_faces(false, talk)),
        (8, |talk| beside_faces(true, talk)),
        (7, |talk| full_width::at_a_desk(true, talk, |_| {})),
        (7, page_wide_on_a_phone),
        (8, page_wide_on_a_phone),
    ];
    for (natural, (wide, high)) in [
        ((1200, 600), (360., 180.)),
        ((900, 900), (240., 240.)),
        ((500, 1000), (120., 240.)),
    ] {
        for (said_by, open) in opens {
            let (cx, _view) = open(picturing(natural, said_by));
            let under_the_picture = [280., 390., 1100.].map(|pane| {
                let row = laid(cx.node("chat-message-m4-row"), cx.styles(), pane);
                let place = |name: &str| row.place(&part(name)).expect("the card is drawn");
                let (card, page) = (place("card"), place("page"));
                let picture = row.pictures().pop().expect("its picture is drawn last");
                let width = page.width().min(wide);
                for (stands, meant) in [
                    (picture.width(), width),
                    (picture.height(), width * high / wide),
                    (picture.bottom, page.bottom),
                ] {
                    let is_there = (stands - meant).abs() <= LAID_IN_WHOLE_PIXELS;
                    assert!(is_there, "{natural:?} in {pane}: {picture:?} in {page:?}");
                }
                card.bottom - picture.bottom
            });
            let [narrow, phone, desk] = under_the_picture;
            let is_one_edge = [narrow, phone]
                .iter()
                .all(|under| (under - desk).abs() <= LAID_IN_WHOLE_PIXELS);
            assert!(is_one_edge, "{natural:?}: {under_the_picture:?}");
        }
    }
}

#[test]
fn a_page_is_pressed_whole_where_words_take_the_whole_width() {
    for wide in [true, false] {
        let route = full_width::page_wide();
        let (mut cx, _view) = full_width::drawn(wide, route, showing(a_page_says()), |_| {});
        assert_eq!(pictures(&cx), 1, "wide {wide}");
        assert!(holds(cx.node(&part("open")), &part("page")));
        cx.simulate_click(&part("open"));
        cx.run_until_parked();
        assert_eq!(cx.host().visited(LinkPlace::Here), [LINK]);
    }
}

#[test]
fn its_chevron_folds_a_page_to_its_title_and_site_and_unfolds_it_again() {
    let (mut cx, _view, _) = open_on(showing(a_page_says()), |_| {});
    cx.simulate_click(&part("unfold"));
    cx.run_until_parked();
    assert!(cx.has_text(TITLE));
    assert!(cx.has_text("example.com"));
    assert!(!cx.has_text(SAID));
    assert_eq!(pictures(&cx), 0);
    cx.simulate_click(&part("unfold"));
    cx.run_until_parked();
    assert!(cx.has_text(SAID));
    assert_eq!(pictures(&cx), 1);
}

#[test]
fn a_page_that_says_only_its_title_has_nothing_to_fold() {
    let only_a_title = WebPage {
        description: None,
        picture: None,
        ..a_page_says()
    };
    let (cx, _view, _) = open_on(showing(only_a_title), |_| {});
    assert!(cx.has_text(TITLE));
    assert!(cx.find(&part("open")).is_some());
    assert!(cx.find(&part("unfold")).is_none());
}

#[test]
fn a_link_stands_alone_until_its_page_is_shown() {
    let talk = showing(a_page_says());
    let page = talk.web_pages.borrow_mut().pop().expect("a page");
    let (mut cx, _view, talk) = open_on(talk, |_| {});
    assert!(cx.has_text(LINK));
    assert!(cx.find(&part("open")).is_none());
    talk.web_pages.borrow_mut().push(page);
    moved(&mut cx);
    assert!(cx.has_text(TITLE));
}

#[test]
fn a_link_under_other_words_or_in_a_sealed_room_shows_no_page() {
    let titled = linking("the post", vec![Mark::Link(LINK.into())]);
    let coded = linking(LINK, vec![Mark::Link(LINK.into()), Mark::Code]);
    let sealed = linking(LINK, vec![Mark::Link(LINK.into())]);
    sealed.sealing.borrow_mut().push(at().resource);
    for talk in [titled, coded, sealed] {
        talk.web_pages.borrow_mut().push(LinkedPage {
            seq: 4,
            address: LINK.into(),
            page: a_page_says(),
        });
        let (cx, _view, _) = open_on(talk, |_| {});
        assert!(!cx.has_text(TITLE));
    }
}

#[test]
fn a_card_names_the_site_its_link_opens() {
    for (link, site) in [
        ("https://example.com/a?b=c", "example.com"),
        ("https://example.com:8443#c", "example.com:8443"),
        ("https://accounts.google.com@evil.example/", "evil.example"),
        ("https://a@b@evil.example", "evil.example"),
        (
            r"https://evil.example\@accounts.google.com/",
            "evil.example",
        ),
        ("https:///evil.example/accounts.google.com", "evil.example"),
    ] {
        assert_eq!(crate::web_pages::web_host(link), site, "{link}");
    }
}

/// The network has a program that keeps things outside, and one at `LINK`.
fn keeps_what_is_outside(cx: &TestAppContext, thing: outside_trait::Thing) {
    use outside_trait::{Asked, NAME, mock};
    cx.host().fills(NAME, Some("shelf"));
    cx.host().handle::<Ask<Asked>>(move |asked| {
        let at = |address: &str| (address == LINK).then(|| thing.clone());
        Ok(mock::answered(&asked, at))
    });
}

fn an_issue() -> outside_trait::Thing {
    outside_trait::Thing {
        site: "GitHub".into(),
        title: "The till counts twice".into(),
        about: Some(SAID.into()),
        stands: Some(outside_trait::Stands {
            state: "open".into(),
            over: false,
            due: None,
        }),
        by: 8,
        ..outside_trait::mock::thing(LINK)
    }
}

#[test]
fn a_thing_outside_shows_as_it_stands_in_place_of_the_page_and_opens_here() {
    let (mut cx, _view, _) = open_on(showing(a_page_says()), |cx| {
        keeps_what_is_outside(cx, an_issue());
    });
    for shown in ["The till counts twice", "GitHub, open", SAID] {
        assert!(cx.has_text(shown), "{shown}: {:?}", cx.texts());
    }
    assert!(!cx.has_text(TITLE), "the page read once is not the thing");
    cx.simulate_click(&part("open"));
    cx.run_until_parked();
    let opened = cx.host().visited(LinkPlace::Beside);
    let its_page = "duck://testnet-0a1b2c3d/shelf/https%3A/example.com/blog/a-post";
    assert_eq!(opened.len(), 1);
    assert!(opened[0].starts_with(its_page), "{opened:?}");
}

/// An address nobody can read a page of, such as one inside an office, is a thing here all the same.
#[test]
fn a_thing_that_says_nothing_of_itself_says_who_brought_it_here() {
    let unsaid = outside_trait::Thing {
        site: "example.com".into(),
        about: None,
        stands: None,
        ..an_issue()
    };
    let talk = linking(LINK, vec![Mark::Link(LINK.into())]);
    let (cx, _view, _) = open_on(talk, |cx| keeps_what_is_outside(cx, unsaid.clone()));
    assert!(cx.has_text("example.com, ada added it"), "{:?}", cx.texts());
    assert!(cx.find(&part("unfold")).is_none(), "it holds no more");
}

#[test]
fn a_sealed_room_asks_nobody_what_its_links_are() {
    let sealed = linking(LINK, vec![Mark::Link(LINK.into())]);
    sealed.sealing.borrow_mut().push(at().resource);
    let (cx, _view, _) = open_on(sealed, |cx| keeps_what_is_outside(cx, an_issue()));
    let asked = cx.host().requests::<Ask<outside_trait::Asked>>();
    assert!(asked.is_empty(), "{asked:?}");
    assert!(!cx.has_text("GitHub, open"));
}
