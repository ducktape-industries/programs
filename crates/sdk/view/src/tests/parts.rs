//! A screen in parts: each drawn again when it, or an entity it read, moves and kept otherwise, a
//! list in it included; and a snapshot that carries a part by value, or that an older build wrote.
use super::*;
use crate::{Input, ListAlignment, ListState, TextField, wire};

struct Roster {
    names: Vec<&'static str>,
}

struct Seats {
    roster: Entity<Roster>,
    rows: ListState,
    drawn: Rc<Cell<usize>>,
}
impl Render for Seats {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.drawn.set(self.drawn.get() + 1);
        let names = self.roster.read(|roster| roster.names.clone());
        let rows = crate::list("seats", self.rows.clone(), move |index, _, _| {
            div()
                .id(format!("seat-{index}"))
                .child(names[index])
                .into_any_element()
        });
        div().id("seated").child(rows)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct House {
    heading: String,
    #[serde(skip)]
    roster: Option<Entity<Roster>>,
    #[serde(skip)]
    seats: Option<Entity<Seats>>,
}
impl View for House {
    const NAME: &'static str = "House";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let roster = cx.new(|_| Roster {
            names: vec!["ada", "bo"],
        });
        self.seats = Some(cx.new(|_| Seats {
            roster: roster.clone(),
            rows: ListState::new(2, ListAlignment::Top, px(160.)),
            drawn: Rc::default(),
        }));
        self.roster = Some(roster);
    }
}
impl Render for House {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("house")
            .children((!self.heading.is_empty()).then(|| self.heading.clone()))
            .children(self.seats.clone())
    }
}

fn opened() -> (
    TestAppContext,
    Entity<House>,
    Entity<Seats>,
    Rc<Cell<usize>>,
) {
    let mut cx = TestAppContext::new();
    let house = cx.open::<House>();
    cx.memo_checks(false);
    let seats = house.read(|house| house.seats.clone()).expect("attached");
    let drawn = seats.read(|seats| seats.drawn.clone());
    drawn.set(0);
    (cx, house, seats, drawn)
}

fn call_it(cx: &mut TestAppContext, house: &Entity<House>, heading: &'static str) {
    cx.update(house, |house, _, cx| {
        house.heading = heading.into();
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn a_part_with_a_list_is_kept_while_the_view_around_it_is_drawn_again() {
    let (mut cx, house, _, drawn) = opened();
    call_it(&mut cx, &house, "Council");
    assert_eq!(cx.texts(), ["Council", "ada", "bo"]);
    assert_eq!(drawn.get(), 0);
}

#[test]
fn a_part_is_drawn_again_once_what_it_read_or_its_list_moves() {
    let (mut cx, house, seats, drawn) = opened();
    let roster = house.read(|house| house.roster.clone()).expect("attached");
    cx.update(&roster, |roster, _, cx| {
        roster.names = vec!["ada", "cy", "di"];
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(
        cx.texts(),
        ["ada", "cy"],
        "the list says how many there are"
    );
    assert_eq!(drawn.get(), 1);
    cx.update(&seats, |seats, _, _| seats.rows.splice(2..2, 1));
    call_it(&mut cx, &house, "Council");
    assert_eq!(cx.texts(), ["Council", "ada", "cy", "di"]);
    assert_eq!(drawn.get(), 2);
}

#[test]
fn the_debug_check_finds_nothing_a_kept_part_should_have_drawn() {
    let (mut cx, house, seats, _) = opened();
    cx.memo_checks(true);
    call_it(&mut cx, &house, "Council");
    cx.update(&seats, |seats, _, _| seats.rows.splice(1..2, 0));
    call_it(&mut cx, &house, "Assembly");
    assert_eq!(cx.texts(), ["Assembly", "ada"]);
}

#[test]
fn a_kept_list_scrolled_past_its_rows_draws_them_and_nothing_beside_it() {
    let (mut cx, house, seats, drawn) = opened();
    let roster = house.read(|house| house.roster.clone()).expect("attached");
    cx.update(&roster, |roster, _, cx| {
        roster.names = vec!["ada"; 400];
        cx.notify();
    });
    cx.update(&seats, |seats, _, _| seats.rows.reset(400));
    call_it(&mut cx, &house, "Council");
    call_it(&mut cx, &house, "Assembly");
    let shown = cx.texts().len();
    drawn.set(0);
    let wire::Node::List {
        request_handler: handler,
        ..
    } = *cx.node("seats")
    else {
        panic!("a list")
    };
    cx.tick(vec![wire::Event::ListRequest {
        handler,
        request: wire::ListRequest {
            start: 0,
            end: shown + 5,
        },
    }]);
    assert_eq!(
        cx.texts().len(),
        shown + 6,
        "the heading and every row asked for"
    );
    assert_eq!(drawn.get(), 1);
}

#[derive(Default, Serialize, Deserialize)]
struct Reply {
    words: TextField,
    #[serde(skip)]
    drawn: usize,
}
impl Render for Reply {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.drawn += 1;
        div()
            .id("reply")
            .child(Input::new("words", &self.words, "Reply"))
            .child(format!("{} letters", self.words.text().len()))
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Room {
    reply: Option<Entity<Reply>>,
}
impl View for Room {
    const NAME: &'static str = "Room";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.reply = Some(cx.new(|_| Reply::default()));
    }
}
impl Render for Room {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("thread").children(self.reply.clone())
    }
}

#[test]
fn what_is_typed_in_a_part_draws_that_part_again() {
    let mut cx = TestAppContext::new();
    let room = cx.open::<Room>();
    cx.memo_checks(false);
    let reply = room.read(|room| room.reply.clone()).expect("attached");
    let before = reply.read(|reply| reply.drawn);
    cx.simulate_input("words", "yes");
    cx.run_until_parked();
    assert!(cx.has_text("3 letters"), "{:?}", cx.texts());
    assert_eq!(reply.read(|reply| reply.drawn), before + 1);
}

#[derive(Default, Serialize, Deserialize)]
struct Note {
    words: String,
}
impl Render for Note {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("note").child(self.words.clone())
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    note: Option<Entity<Note>>,
}
impl View for Desk {
    const NAME: &'static str = "Desk";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.note.get_or_insert_with(|| cx.new(|_| Note::default()));
    }
}
impl Render for Desk {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("desk").children(self.note.clone())
    }
}

fn write(cx: &mut TestAppContext, desk: &Entity<Desk>, words: &'static str) {
    let note = desk.read(|desk| desk.note.clone()).expect("attached");
    cx.update(&note, |note, _, cx| {
        note.words = words.into();
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn a_part_crosses_a_redeploy_with_what_it_holds() {
    let mut cx = TestAppContext::new();
    let desk = cx.open::<Desk>();
    write(&mut cx, &desk, "Half a");
    let left = cx.snapshot().expect("a part is written by value");
    let mut cx = TestAppContext::new();
    let desk = cx.restore::<Desk>(&left).expect("and read back");
    assert_eq!(cx.texts(), ["Half a"]);
    write(&mut cx, &desk, "Half a sentence");
    assert_eq!(
        cx.texts(),
        ["Half a sentence"],
        "it is one of the new app's"
    );
}

#[derive(Default, Serialize, Deserialize)]
struct Before {
    typed: String,
}
impl View for Before {
    const NAME: &'static str = "Draft";
}
impl Render for Before {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("draft").child(self.typed.clone())
    }
}

#[derive(Serialize, Deserialize)]
struct After {
    typed: String,
    tone: String,
}
impl Default for After {
    fn default() -> Self {
        Self {
            typed: String::new(),
            tone: "plain".into(),
        }
    }
}
impl View for After {
    const NAME: &'static str = "Draft";
}
impl Render for After {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("draft")
            .child(self.typed.clone())
            .child(self.tone.clone())
    }
}

#[test]
fn what_was_typed_outlives_an_update_that_adds_a_field() {
    let mut cx = TestAppContext::new();
    let before = cx.open::<Before>();
    cx.update(&before, |before, _, cx| {
        before.typed = "Not sent yet".into();
        cx.notify();
    });
    cx.run_until_parked();
    let left = cx.snapshot().expect("the older build's");
    let mut cx = TestAppContext::new();
    cx.restore::<After>(&left).expect("read by the newer one");
    assert_eq!(cx.texts(), ["Not sent yet", "plain"]);
}

#[derive(Default, Serialize, Deserialize)]
struct Letter {
    subject: String,
    note: Option<Entity<Note>>,
    #[serde(skip)]
    subjects_drawn: usize,
    #[serde(skip)]
    notes_drawn: usize,
}
impl View for Letter {
    const NAME: &'static str = "Letter";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.note = Some(cx.new(|_| Note::default()));
    }
}
impl Render for Letter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("letter")
            .child(cx.part("subject", |letter, _, _| {
                letter.subjects_drawn += 1;
                div().id("subject").child(format!("Re: {}", letter.subject))
            }))
            .child(cx.part("note", |letter, _, _| {
                letter.notes_drawn += 1;
                let words = letter.note.as_ref().map(|note| note.get().words.clone());
                div()
                    .id("note")
                    .child(format!("Dear {}", words.unwrap_or_default()))
            }))
    }
}

#[test]
fn a_part_of_a_view_is_drawn_again_for_what_it_read_and_for_the_view_alone() {
    let mut cx = TestAppContext::new();
    let letter = cx.open::<Letter>();
    cx.memo_checks(false);
    let drawn =
        |letter: &Entity<Letter>| letter.read(|letter| (letter.subjects_drawn, letter.notes_drawn));
    let (subjects, notes) = drawn(&letter);
    let note = letter.read(|letter| letter.note.clone()).expect("attached");
    for words in ["A", "Ada"] {
        cx.update(&note, |note, _, cx| {
            note.words = words.into();
            cx.notify();
        });
        cx.run_until_parked();
    }
    assert_eq!(cx.texts(), ["Re: ", "Dear Ada"]);
    assert_eq!(drawn(&letter), (subjects, notes + 2));
    cx.update(&letter, |letter, _, cx| {
        letter.subject = "Tuesday".into();
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["Re: Tuesday", "Dear Ada"]);
    assert_eq!(drawn(&letter), (subjects + 1, notes + 3));
}

#[derive(Default, Serialize, Deserialize)]
struct Guests {
    names: Vec<String>,
    #[serde(skip)]
    arrivals: crate::design::Arrivals<String>,
}
impl Render for Guests {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let turns = self.arrivals.turns(self.names.iter().cloned(), cx);
        let came = |name: &String| match turns.get(name) {
            Some(turn) => format!("{name} comes in at {turn}"),
            None => format!("{name} stands"),
        };
        div().id("guests").children(self.names.iter().map(came))
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Party {
    toasts: u32,
    is_over: bool,
    guests: Option<Entity<Guests>>,
}
impl View for Party {
    const NAME: &'static str = "Party";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.guests = Some(cx.new(|_| Guests {
            names: vec!["Ada".into()],
            ..Guests::default()
        }));
    }
}
impl Render for Party {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(format!("{} toasts", self.toasts))
            .children(self.guests.clone().filter(|_| !self.is_over))
    }
}

#[test]
fn a_list_kept_through_other_renders_has_stood_and_one_taken_away_has_not() {
    let mut cx = TestAppContext::new();
    let party = cx.open::<Party>();
    let guests = party.read(|party| party.guests.clone()).expect("attached");
    let moves = |cx: &mut TestAppContext, change: fn(&mut Party)| {
        cx.update(&party, |party, _, cx| {
            change(party);
            cx.notify();
        });
        cx.run_until_parked();
    };
    let joins = |cx: &mut TestAppContext, name: &str| {
        cx.update(&guests, |guests, _, cx| {
            guests.names.push(name.into());
            cx.notify();
        });
        cx.run_until_parked();
    };
    cx.memo_checks(false);
    for _ in 0..3 {
        moves(&mut cx, |party| party.toasts += 1);
    }
    joins(&mut cx, "Grace");
    assert_eq!(
        cx.texts(),
        ["3 toasts", "Ada stands", "Grace comes in at 0"]
    );
    moves(&mut cx, |party| party.is_over = true);
    joins(&mut cx, "Alan");
    moves(&mut cx, |party| party.is_over = false);
    let standing = ["3 toasts", "Ada stands", "Grace stands", "Alan stands"];
    assert_eq!(cx.texts(), standing);
}

#[derive(Default, Serialize, Deserialize)]
struct Shelf {
    books: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Loans {
    lent: usize,
}

#[derive(Default, Serialize, Deserialize)]
struct Library {
    shelf: Option<Entity<Shelf>>,
    loans: Option<Entity<Loans>>,
    unread: Option<Entity<Loans>>,
    #[serde(skip)]
    books_drawn: [usize; 2],
}
impl Library {
    fn book(&self, at: usize) -> String {
        let shelf = self.shelf.as_ref().expect("attached");
        shelf.get().books[at].clone()
    }

    fn lent(&self) -> usize {
        self.loans.as_ref().expect("attached").get().lent
    }
}
impl View for Library {
    const NAME: &'static str = "Library";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let books = ["Emma", "Ulysses"].map(String::from).to_vec();
        self.shelf = Some(cx.new(|_| Shelf { books }));
        self.loans = Some(cx.new(|_| Loans::default()));
        self.unread = Some(cx.new(|_| Loans::default()));
    }
}
impl Render for Library {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let book = |at: usize| {
            let id = format!("book-{at}");
            let kept = cx.memo(
                id.clone(),
                self.book(at),
                move |library: &mut Self, _, _| {
                    library.books_drawn[at] += 1;
                    let lent = library.lent();
                    div()
                        .id(id.clone())
                        .child(format!("{} {lent}", library.book(at)))
                },
            );
            kept.by_deps_of(self.shelf.as_ref().expect("attached"))
        };
        div().id("library").children([book(0), book(1)])
    }
}

#[test]
fn a_row_names_the_entity_its_deps_hold_and_any_other_it_reads_still_lowers_it() {
    let mut cx = TestAppContext::new();
    let library = cx.open::<Library>();
    cx.memo_checks(false);
    let before = library.read(|library| library.books_drawn);
    let shelf = library.read(|library| library.shelf.clone().expect("attached"));
    cx.update(&shelf, |shelf, _, cx| {
        shelf.books[1] = "Dubliners".into();
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["Emma 0", "Dubliners 0"]);
    let after = library.read(|library| library.books_drawn);
    assert_eq!(after, [before[0], before[1] + 1]);
    assert_eq!(cx.memos_lowered_for(), ["book-1: its deps moved"]);
    let loans = library.read(|library| library.loans.clone().expect("attached"));
    cx.update(&loans, |loans, _, cx| {
        loans.lent = 1;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["Emma 1", "Dubliners 1"]);
}

#[test]
fn an_entity_kept_in_the_snapshot_that_no_draw_read_lowers_no_part_as_it_moves() {
    let mut cx = TestAppContext::new();
    let library = cx.open::<Library>();
    cx.memo_checks(false);
    let before = library.read(|library| library.books_drawn);
    let unread = library.read(|library| library.unread.clone().expect("attached"));
    cx.update(&unread, |unread, _, cx| {
        unread.lent = 1;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(library.read(|library| library.books_drawn), before);
}

#[derive(Default, Serialize, Deserialize)]
struct Slip {
    words: TextField,
}
impl Render for Slip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let words = Input::new("words", &self.words, "Words").quiet();
        div().id("slip").child(words)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Counter {
    called: usize,
    slip: Option<Entity<Slip>>,
}
impl View for Counter {
    const NAME: &'static str = "Counter";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.slip = Some(cx.new(|_| Slip::default()));
    }
}
impl Render for Counter {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("counter")
            .child(format!("{} called", self.called))
            .children(self.slip.clone())
    }
}

#[test]
fn what_is_typed_in_a_quiet_field_is_the_hosts_and_leaves_its_kept_part_right() {
    let mut cx = TestAppContext::new();
    let counter = cx.open::<Counter>();
    cx.simulate_input("words", "two of these");
    cx.update(&counter, |counter, _, cx| {
        counter.called += 1;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text("1 called"), "{:?}", cx.texts());
    assert_eq!(cx.field_text("words").as_deref(), Some("two of these"));
}

struct Commit;
struct Landed;
impl EventEmitter<Landed> for Commit {}

#[derive(Default, Serialize, Deserialize)]
struct Page {
    landed: usize,
}
impl View for Page {
    const NAME: &'static str = "Page";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let commit = cx.new(|_| Commit);
        cx.subscribe(&commit, |page, _, _: &Landed, cx| {
            page.landed += 1;
            cx.notify();
        })
        .detach();
        commit.update(cx, |_, cx| {
            cx.see_out(async {}, |_, (), cx| cx.emit(Landed));
        });
    }
}
impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(format!("{} landed", self.landed))
    }
}

#[test]
fn work_seen_out_is_heard_though_its_part_was_let_go_of_before_it_ended() {
    let mut cx = TestAppContext::new();
    let _page = cx.open::<Page>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["1 landed"]);
}
