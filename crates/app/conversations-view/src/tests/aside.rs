//! The reader's own words take the width there is: the time, and in debug mode the block, stand beside
//! their box where the line has room left for them, and under it where it has none. Under a finger the box
//! ends at the right edge, under a pointer it begins at the left one.
use super::debug::debug;
use super::full_width::{at_a_desk, drawn, page_wide};
use super::linked::{NOW, Works};
use super::writing::post_at;
use super::*;
use view::testing::laid::{LETTER, Laid, Place, laid};

const LAUGHS: usize = 29;

fn own_words() -> String {
    "ㅋ".repeat(LAUGHS)
}

fn said(seq: u64, author: u64, text: &str) -> MsgRow {
    MsgRow {
        time: NOW,
        height: 6_027_538,
        root_key: Address::of(a_page()).root_key(),
        ..row(seq, author, text)
    }
}

fn opened_in(touch: bool, in_debug: bool, talk: Talk) -> (TestAppContext, Entity<Conversation>) {
    let works = Works::default();
    let (mut cx, view) = match touch {
        true => drawn(true, page_wide(), talk, |cx| works.serve(cx)),
        false => at_a_desk(true, talk, |cx| works.serve(cx)),
    };
    debug(&mut cx, in_debug);
    (cx, view)
}

fn row_at(cx: &TestAppContext, message: &str, width: f32) -> Laid {
    let row = cx.find(&format!("chat-message-{message}-row"));
    laid(row.expect("the message is drawn"), cx.styles(), width)
}

fn part(row: &Laid, message: &str, part: &str) -> Option<Place> {
    row.place(&format!("chat-message-{message}-{part}"))
}

fn widths() -> impl Iterator<Item = f32> {
    (120..=520).step_by(4).map(|width| width as f32)
}

#[test]
fn own_words_wrap_only_where_the_pane_ends_and_the_time_takes_what_they_leave() {
    for (touch, in_debug) in [(false, false), (false, true), (true, false), (true, true)] {
        let talk = Talk::new();
        talk.rows
            .replace(vec![said(1, 8, "hello"), said(2, 7, &own_words())]);
        let (cx, _view) = opened_in(touch, in_debug, talk);
        let own = |width: f32| {
            let row = row_at(&cx, "m2", width);
            let place = |name: &str| part(&row, "m2", name);
            let words = place("own").expect("the words stand in a box");
            (
                words,
                place("time").expect("the time is said"),
                place("height"),
            )
        };
        let (wide, time, block) = own(1000.);
        assert!(wide.width() >= LAUGHS as f32 * LETTER, "on one line");
        let last = block.unwrap_or(time);
        let takes = match touch {
            true => wide.left - time.left,
            false => last.right - wide.right,
        };
        let said_beside = match touch {
            true => time.right <= wide.left && wide.left > 500.,
            false => wide.right <= time.left && wide.left < 500.,
        };
        assert!(said_beside, "touch {touch}: {time:?} {wide:?}");
        let (narrowest, ..) = own(120.);
        let edges = 120. - narrowest.width();
        let mut stood = [false, false];
        for width in widths() {
            let (words, time, block) = own(width);
            let line = width - edges;
            assert_eq!(words.width(), wide.width().min(line), "at {width}");
            let fits = line - wide.width() >= takes;
            stood[usize::from(fits)] = true;
            assert_eq!(block.is_some(), in_debug && !touch);
            for aside in [Some(time), block].into_iter().flatten() {
                let on_their_line = aside.top < words.bottom;
                let (is_past_them, is_at_their_edge) = match touch {
                    true => (aside.right <= words.left, aside.right <= words.right),
                    false => (words.right <= aside.left, words.left <= aside.left),
                };
                let is_beside = on_their_line && is_past_them;
                let is_under = !on_their_line && is_at_their_edge;
                assert_eq!(
                    (is_beside, is_under),
                    (fits, !fits),
                    "at {width}: {aside:?}"
                );
            }
        }
        assert_eq!(stood, [true, true], "both are walked");
    }
}

#[test]
fn a_post_on_its_way_is_laid_as_the_row_that_lands() {
    let on_each = [false, true].map(|touch| [(touch, false), (touch, true)]);
    for (touch, in_debug) in on_each.into_iter().flatten() {
        for (above, says_a_time) in [(8, true), (7, false)] {
            let talk = Talk::new();
            talk.rows.replace(vec![said(1, above, "hello")]);
            let (mut cx, view) = opened_in(touch, in_debug, talk.clone());
            let place = Address::of(a_page()).place_key();
            post_at(&mut cx, &view, &place, None, &own_words());
            let id = waiting_id(&view);
            let dots = format!("delivery-{id}-sending");
            let stands = |cx: &TestAppContext| {
                let at = |width| {
                    let row = row_at(cx, &id, width);
                    let words = part(&row, &id, "own").expect("the words stand in a box");
                    (words, part(&row, &id, "row").expect("the row").bottom)
                };
                widths().map(at).collect::<Vec<_>>()
            };
            let sent = stands(&cx);
            for (width, (words, _)) in widths().zip(&sent) {
                let dots = row_at(&cx, &id, width).place(&dots);
                let dots = dots.expect("dots say that it is on its way");
                let within = words.left <= dots.left && dots.right <= words.right;
                assert!(within && dots.bottom <= words.bottom, "{dots:?} {words:?}");
            }
            let landed = MsgRow {
                message_id: id.clone(),
                ..said(2, 7, &own_words())
            };
            talk.rows.borrow_mut().push(landed);
            moved(&mut cx);
            assert!(cx.find(&dots).is_none());
            let time = format!("chat-message-{id}-time");
            assert_eq!(cx.find(&time).is_some(), says_a_time);
            assert_eq!(stands(&cx), sent, "touch {touch}, debug {in_debug}");
        }
    }
}
