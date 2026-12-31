//! An address of the web put in a page, on the screen of the one who puts it there and over the one pages
//! program: alone on a line it becomes the card of the thing it is outside, and nothing that was pasted is lost
//! on the way.
use pages::{BlockId, Kind, Query, Reply, Show};
use resource_trait::Readers;
use resource_trait::before::Access;
use view::methods::{LinkPage, LinkedPage};
use view::testing::applied;

use super::two_writers::{ADA, Desk, Net, SHELF};
use super::*;
use crate::edit::Choice;
use crate::focus::Focus;

type AsksOutside = view::methods::Query<outside_trait::Asked>;
type SendsOutside = Submit<outside_trait::Asked>;

const SITE: &str = "https://example.org/bread";
const ITS_LINK: &str = "duck://dognet-b5b6ea90/shelf/https%3A/example.org/bread";
const HINT: &str = "A loaf for Friday";

/// The page with these lines at Ada's screen, on a network that knows what stands outside, where nobody has said
/// yet what the page at any address says of itself.
fn at_a_shelf(lines: &[&str]) -> (Net, Desk) {
    let net = Net::of(lines).beside_a_shelf();
    let mut desk = Desk::of(&net, ADA);
    let host = desk.cx.host();
    host.runs(&[]);
    host.fills(outside_trait::NAME, Some(SHELF));
    host.handle::<AsksOutside>(|asked| {
        let waits = |address: &str| {
            Some(outside_trait::Thing {
                wants_page: true,
                ..outside_trait::mock::thing(address)
            })
        };
        Ok(outside_trait::mock::answered(&asked, waits))
    });
    host.handle::<LinkPage>(|_| {
        Ok(Some(LinkedPage {
            title: HINT.into(),
            description: None,
            picture: None,
        }))
    });
    host.handle::<SendsOutside>(|_| Ok(applied(Vec::new())));
    desk.cx.run_until_parked();
    (net, desk)
}

fn card(link: &str) -> Kind {
    let link = link.to_owned();
    Kind::Embed {
        link,
        show: Show::Live,
    }
}

fn stands(net: &Net, block: BlockId) -> (Kind, String) {
    let page = net.tree();
    let node = &page.nodes()[&block];
    (node.kind.clone(), node.text.clone())
}

/// The pages the app read, and the addresses they were shown at for everyone.
fn read_and_shown(desk: &Desk) -> (Vec<String>, Vec<String>) {
    let host = desk.cx.host();
    let shown = host.requests::<SendsOutside>().into_iter().map(|op| {
        let outside_trait::Op::Shows { address, .. } = op else {
            panic!("a view shows a page and tells nothing else: {op:?}");
        };
        address
    });
    (host.requests::<LinkPage>(), shown.collect())
}

/// What Embed would make of the block, asked from its menu.
fn embeds(desk: &mut Desk, block: BlockId) {
    desk.cx.update(&desk.pages, |view, window, cx| {
        view.open_page.focus = Focus::on(Some(block));
        view.turn_into_menu(window, cx);
    });
    desk.cx.run_until_parked();
    desk.cx.update(&desk.pages, |view, window, cx| {
        let mut choices = view.menu_choices().into_iter();
        let embed = choices.position(|choice| matches!(choice, Choice::Embed(_)));
        view.pick(embed.expect("an address embeds"), window, cx);
    });
    desk.cx.run_until_parked();
}

fn said(desk: &mut Desk) -> Option<String> {
    (desk.cx).update(&desk.pages, |view, _, _| view.said_once())
}

#[test]
fn an_address_pasted_alone_becomes_the_card_of_its_thing_and_one_undo_brings_the_line_back() {
    let (net, mut ada) = at_a_shelf(&["Baking", ""]);
    ada.pastes(6, 0, SITE);
    assert_eq!(stands(&net, 6).0, card(ITS_LINK));
    ada.stands_as(&net);
    let told = net.told_outside();
    assert_eq!(told.last().map(Vec::as_slice), Some(&[SITE.to_owned()][..]));
    let once = vec![SITE.to_owned()];
    assert_eq!(read_and_shown(&ada), (once.clone(), once));

    ada.undoes();
    assert_eq!(stands(&net, 6), (Kind::Paragraph, SITE.to_owned()));
    ada.stands_as(&net);
}

#[test]
fn an_address_among_words_stays_in_them_and_its_page_is_read_all_the_same() {
    let (net, mut ada) = at_a_shelf(&["Baking by "]);
    ada.pastes(5, 10, SITE);
    let line = format!("Baking by {SITE}");
    assert_eq!(stands(&net, 5), (Kind::Paragraph, line));
    ada.stands_as(&net);
    assert_eq!(read_and_shown(&ada).0, [SITE]);
}

#[test]
fn where_nothing_keeps_what_stands_outside_an_address_is_a_line() {
    let net = Net::of(&[""]);
    let mut ada = Desk::of(&net, ADA);
    ada.pastes(5, 0, SITE);
    assert_eq!(stands(&net, 5), (Kind::Paragraph, SITE.to_owned()));
    assert!(ada.cx.host().requests::<AsksOutside>().is_empty());
}

/// Markdown from elsewhere has a card for an address whose link here nobody has asked for yet.
#[test]
fn a_card_of_an_address_among_pasted_blocks_is_a_line_that_links_it() {
    let (net, mut ada) = at_a_shelf(&[""]);
    ada.pastes(5, 0, "Baking\n\n<https://example.org/bread>\n\nFriday");
    assert_eq!(net.words(), ["Baking", SITE, "Friday"]);
    ada.stands_as(&net);
}

#[test]
fn a_long_address_is_a_card_by_a_hash_and_the_program_has_it_whole() {
    let long = format!("{SITE}?{}", "loaf=rye&".repeat(30));
    let (net, mut ada) = at_a_shelf(&[&long]);
    embeds(&mut ada, 5);
    let hash = "duck://dognet-b5b6ea90/shelf/https%3A/%23hash";
    assert_eq!(stands(&net, 5).0, card(hash));
    assert_eq!(net.told_outside().last(), Some(&vec![long]));
    ada.stands_as(&net);
}

/// Nobody else is told of what a page of one's own links, so there a hash would be all that is left of it.
#[test]
fn on_a_page_of_ones_own_a_long_address_stays_a_line_and_embed_says_why() {
    let long = format!("{SITE}?{}", "loaf=rye&".repeat(30));
    let (net, mut ada) = at_a_shelf(&[&long]);
    let asked = net.clone();
    (ada.cx.host()).handle::<view::methods::Query<pages::Pages>>(move |query| match query {
        Query::Discussable { .. } => {
            let readers = Readers::Peers(vec![ADA]);
            let access = Access {
                readers,
                ..Access::OPEN
            };
            Ok(Reply::Discussable(Some(access)))
        }
        query => asked.tells(ADA, query),
    });
    ada.hears();
    embeds(&mut ada, 5);
    assert_eq!(stands(&net, 5), (Kind::Paragraph, long));
    let why = words::no_card(&words::TOO_LONG_FOR_A_PAGE_OF_YOURS);
    assert_eq!(said(&mut ada), Some(why));
}
