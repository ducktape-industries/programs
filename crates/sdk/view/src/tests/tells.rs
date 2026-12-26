//! What a part asked of an entity: it is drawn again once the answer is another, in a memo, in a row
//! that stands and beside a part that reads the entity whole, and stays while the entity moves for
//! something else.
use std::collections::BTreeMap;

use super::*;
use crate::testing::TickReport;

#[derive(Default)]
struct Marks {
    under: BTreeMap<u64, &'static str>,
    more: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct Room {
    rows: Vec<u64>,
    reads_whole: bool,
    #[serde(skip)]
    marks: Option<Entity<Marks>>,
    #[serde(skip)]
    state: ListState,
}

impl Room {
    fn marks(&self) -> &Entity<Marks> {
        self.marks.as_ref().expect("attached")
    }

    fn row(&self, seq: u64) -> AnyElement {
        let mark = (self.marks()).tells(move |marks| marks.under.get(&seq).copied());
        let more = self
            .reads_whole
            .then(|| self.marks().read(|marks| marks.more));
        div()
            .id(format!("row-{seq}"))
            .child(format!("row {seq}"))
            .children(mark)
            .children(more.map(|more| format!("more {more}")))
            .into_any_element()
    }
}

impl View for Room {
    const NAME: &'static str = "Room";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marks = Some(cx.new(|_| Marks::default()));
        self.state = ListState::new(3, gpui::ListAlignment::Top, px(0.)).lower_every_row();
        self.rows = vec![1, 2, 3];
    }
}

impl Render for Room {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let memos = self.rows.iter().map(|&seq| {
            let deps = (seq, self.reads_whole);
            cx.memo(format!("row-{seq}"), deps, move |room, _, _| room.row(seq))
        });
        let standing = cx.processor(|room: &mut Self, at: usize, _, _| room.row(room.rows[at]));
        let moved = |_: (Rc<bool>, Rc<bool>), _: &mut Window, _: &mut App| RowsMoved::Rows(vec![]);
        let standing = list("standing", self.state.clone(), standing);
        div()
            .id("room")
            .children(memos)
            .child(standing.rows_read(self.reads_whole, moved))
    }
}

struct Opened {
    cx: TestAppContext,
    room: Entity<Room>,
    marks: Entity<Marks>,
}

impl Opened {
    fn new() -> Self {
        let mut cx = TestAppContext::new();
        let room = cx.open::<Room>();
        cx.run_until_parked();
        let marks = room.read(|room| room.marks().clone());
        Self { cx, room, marks }
    }

    fn hears<R>(&mut self, news: impl FnOnce(&mut Marks) -> R) -> TickReport {
        self.cx.update(&self.marks, |marks, _, cx| {
            news(marks);
            cx.notify();
        });
        self.cx.tick(vec![])
    }
}

#[test]
fn an_answer_that_moved_draws_the_row_that_asked_for_it() {
    let mut at = Opened::new();
    at.hears(|marks| marks.under.insert(2, "works"));
    let lowered = at.cx.memos_lowered_for();
    let moved = lowered.iter().filter(|name| name.starts_with("row-"));
    assert_eq!(moved.count(), 1, "{lowered:?}");
    assert!(lowered[0].contains("Marks moved"), "{lowered:?}");
    let drawn_twice = ["row 1", "row 2", "works", "row 3"].repeat(2);
    assert_eq!(at.cx.texts(), drawn_twice);
    at.hears(|marks| marks.under.remove(&2));
    assert_eq!(at.cx.texts(), ["row 1", "row 2", "row 3"].repeat(2));
}

#[test]
fn an_entity_that_moved_for_something_else_draws_nothing() {
    let mut at = Opened::new();
    at.cx.memo_checks(false);
    let heard = at.hears(|marks| {
        marks.more = true;
        marks.under.insert(9, "works");
    });
    assert_eq!((heard.lowered, heard.patches), (0, 0));
    at.hears(|marks| marks.under.insert(3, "works"));
    assert_eq!(
        at.cx.texts().iter().filter(|said| *said == "works").count(),
        2
    );
}

#[test]
fn a_part_that_reads_the_entity_whole_too_is_drawn_at_each_move() {
    let mut at = Opened::new();
    at.cx.update(&at.room, |room, _, cx| {
        room.reads_whole = true;
        room.state.reset(3);
        cx.notify();
    });
    at.cx.run_until_parked();
    at.hears(|marks| marks.more = true);
    let told = at.cx.texts().into_iter().filter(|said| said == "more true");
    assert_eq!(told.count(), 6);
}

#[test]
#[should_panic(expected = "was kept, but lowering it again draws something else")]
fn an_answer_that_moved_with_nobody_told_fails_the_test() {
    let mut at = Opened::new();
    at.cx.update(&at.marks, |marks, _, _| {
        marks.under.insert(2, "works");
    });
    at.cx.update(&at.room, |_, _, cx| cx.notify());
    at.cx.run_until_parked();
}

/// Two rooms' marks, and one line that asks both whether they agree.
#[derive(Default, Serialize, Deserialize)]
struct Pair {
    #[serde(skip)]
    both: Option<(Entity<Marks>, Entity<Marks>)>,
}

impl View for Pair {
    const NAME: &'static str = "Pair";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let mut marks = || cx.new(|_| Marks::default());
        self.both = Some((marks(), marks()));
    }
}

impl Render for Pair {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        cx.memo("agree", (), |pair, _, _| {
            let (one, other) = pair.both.as_ref().expect("attached");
            let agree = one.tells_with(other, |one, other| one.more == other.more);
            div().id("agree").child(format!("agree {agree}"))
        })
    }
}

#[test]
fn an_answer_of_two_entities_is_drawn_again_as_either_makes_it_another() {
    let mut cx = TestAppContext::new();
    let pair = cx.open::<Pair>();
    cx.run_until_parked();
    cx.memo_checks(false);
    let (one, other) = pair.read(|pair| pair.both.clone().expect("attached"));
    let mut hears = |marks: &Entity<Marks>, news: fn(&mut Marks)| {
        cx.update(marks, |marks, _, cx| {
            news(marks);
            cx.notify();
        });
        (cx.tick(vec![]).lowered, cx.texts())
    };
    let stands = |marks: &mut Marks| {
        marks.under.insert(2, "works");
    };
    for (marks, says) in [(&one, "agree false"), (&other, "agree true")] {
        assert_eq!(hears(marks, stands).0, 0);
        assert_eq!(hears(marks, |marks| marks.more = true).1, [says]);
    }
}
