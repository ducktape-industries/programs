//! The reader's own words take the width there is and end at the right edge, on a phone and on a desktop
//! alike: the time stands at the left of their box where the line has room left for it, and under it
//! where it has none.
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
        root_key: Address::of(a_page()).root_key(),
        ..row(seq, author, text)
    }
}

fn opened_in(touch: bool, talk: Talk) -> (TestAppContext, Entity<Conversation>) {
    let works = Works::default();
    match touch {
        true => drawn(true, page_wide(), talk, |cx| works.serve(cx)),
        false => at_a_desk(true, talk, |cx| works.serve(cx)),
    }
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
    for touch in [false, true] {
        let talk = Talk::new();
        talk.rows
            .replace(vec![said(1, 8, "hello"), said(2, 7, &own_words())]);
        let (cx, _view) = opened_in(touch, talk);
        let own = |width: f32| {
            let row = row_at(&cx, "m2", width);
            let place = |name: &str| part(&row, "m2", name);
            let words = place("own").expect("the words stand in a box");
            (words, place("time").expect("the time is said"))
        };
        let (wide, time) = own(1000.);
        assert!(wide.width() >= LAUGHS as f32 * LETTER, "on one line");
        let is_beside = time.right <= wide.left && wide.left > 500.;
        assert!(is_beside, "touch {touch}: {time:?} {wide:?}");
        let takes = wide.left - time.left;
        let (narrowest, _) = own(120.);
        let edges = 120. - narrowest.width();
        let mut stood = [false, false];
        for width in widths() {
            let (words, time) = own(width);
            let line = width - edges;
            assert_eq!(words.width(), wide.width().min(line), "at {width}");
            let fits = line - wide.width() >= takes;
            stood[usize::from(fits)] = true;
            let is_beside = time.right <= words.left && time.top < words.bottom;
            let is_under = time.top >= words.bottom && time.right <= words.right;
            assert_eq!((is_beside, is_under), (fits, !fits), "at {width}: {time:?}");
        }
        assert_eq!(stood, [true, true], "both are walked");
    }
}

#[test]
fn a_post_on_its_way_is_laid_as_the_row_that_lands() {
    for touch in [false, true] {
        for (above, says_a_time) in [(8, true), (7, false)] {
            let talk = Talk::new();
            talk.rows.replace(vec![said(1, above, "hello")]);
            let (mut cx, view) = opened_in(touch, talk.clone());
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
            assert_eq!(stands(&cx), sent, "touch {touch}");
        }
    }
}
