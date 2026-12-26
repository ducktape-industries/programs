//! A toggle is folded and unfolded by each reader for themselves: the page keeps how it starts, and
//! what leads to a block inside one unfolds it.
use pages::Kind;
use view::methods::HostRoute;

use super::left::goes_to;
use super::two_writers::{ADA, BO, Desk, Net, SHARED, put};
use crate::hand::field_id;

const TOGGLE: &str = "pages-toggle-5";

fn with_a_toggle(open: bool) -> Net {
    Net::holding(vec![
        put(5, None, None, Kind::Toggle { open }, "What goes last"),
        put(6, Some(5), None, Kind::Paragraph, "the kettle"),
        put(7, None, Some(5), Kind::Paragraph, "call the van"),
    ])
}

impl Desk {
    fn presses_the_toggle(&mut self) {
        self.cx.simulate_click(TOGGLE);
        self.cx.run_until_parked();
    }

    fn sees_inside(&self) -> bool {
        self.cx.find(&field_id(6)).is_some()
    }
}

#[test]
fn a_reader_who_unfolds_a_toggle_edits_nothing_and_unfolds_it_for_nobody_else() {
    let net = with_a_toggle(false);
    let [mut ada, mut bo] = [ADA, BO].map(|by| Desk::of(&net, by));
    let kept = || {
        let page = net.tree();
        let block = &page.nodes()[&5];
        (block.kind.clone(), block.rev)
    };
    let stood = kept();
    ada.presses_the_toggle();
    bo.hears();
    assert_eq!([ada.sees_inside(), bo.sees_inside()], [true, false]);
    ada.types(7, "call the van at nine");
    assert_eq!(kept(), stood);
    bo.hears();
    assert_eq!([ada.sees_inside(), bo.sees_inside()], [true, false]);
    ada.presses_the_toggle();
    assert!(!ada.sees_inside());
}

#[test]
fn a_toggle_starts_as_the_page_keeps_it_and_stands_as_its_reader_left_it() {
    let net = with_a_toggle(true);
    let mut ada = Desk::of(&net, ADA);
    assert!(ada.sees_inside());
    ada.presses_the_toggle();
    let pages = ada.pages.clone();
    ada.cx.update(&pages, |view, _, cx| view.close(cx));
    ada.cx.run_until_parked();
    goes_to(&mut ada.cx, &pages, SHARED);
    assert!(!ada.sees_inside());
}

#[test]
fn a_toggle_made_here_is_unfolded_for_its_writer_and_starts_folded_for_a_reader() {
    let net = Net::of(&["one"]);
    let mut ada = Desk::of(&net, ADA);
    ada.types(5, "/");
    ada.types(5, "/toggle");
    ada.presses(5, "enter");
    assert_eq!(net.tree().nodes()[&5].kind, Kind::Toggle { open: false });
    ada.types(5, "What goes last");
    ada.presses(5, "enter");
    let inside = net.tree().children(Some(5)).to_vec();
    let [first] = inside[..] else {
        panic!("Enter in an unfolded toggle goes on inside it: {inside:?}");
    };
    assert!(ada.cx.find(&field_id(first)).is_some());
    let bo = Desk::of(&net, BO);
    assert!(bo.cx.find(&field_id(first)).is_none());
}

#[test]
fn a_link_to_a_block_in_a_folded_toggle_unfolds_it() {
    let net = Net::holding(vec![
        put(
            5,
            None,
            None,
            Kind::Toggle { open: false },
            "What goes last",
        ),
        put(
            8,
            Some(5),
            None,
            Kind::Toggle { open: false },
            "From the kitchen",
        ),
        put(6, Some(8), None, Kind::Paragraph, "the kettle"),
    ]);
    let mut ada = Desk::of(&net, ADA);
    assert!(!ada.sees_inside());
    let routes = ada.cx.host().stream::<HostRoute>();
    routes.send(format!("{SHARED}/6"));
    ada.cx.run_until_parked();
    assert!(ada.sees_inside());
}
