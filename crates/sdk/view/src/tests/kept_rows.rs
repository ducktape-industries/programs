//! A list whose rows stand: a frame lowers and sends the rows that moved and no other, whatever the
//! list holds; what stands goes on answering; and what the host shows is what a view that lowers
//! every row in every frame would show.
use super::*;

const SCREENFUL: usize = 24;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Line {
    id: u64,
    words: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Document {
    lines: Vec<Line>,
    next: u64,
    selected: Option<u64>,
    pressed: Vec<u64>,
    wrapped: bool,
    hidden: bool,
    forgets: bool,
    #[serde(skip)]
    clock: Option<Entity<Clock>>,
    #[serde(skip)]
    state: ListState,
    #[serde(skip)]
    drawn: Rc<RefCell<Vec<u64>>>,
}

#[derive(Default, Serialize, Deserialize)]
struct Clock(u64);

#[derive(PartialEq)]
struct Read {
    lines: Vec<Line>,
    selected: Option<u64>,
}

impl Document {
    fn moved(&self, was: &Read, now: &Read) -> RowsMoved {
        let is_moved = |line: &Line| {
            let stood = was.lines.iter().find(|each| each.id == line.id);
            let turned = (was.selected == Some(line.id)) != (now.selected == Some(line.id));
            stood.is_none_or(|stood| stood.words != line.words) | turned
        };
        let moved = (now.lines.iter().enumerate()).filter(|(_, line)| is_moved(line));
        match self.forgets {
            true => RowsMoved::Rows(Vec::new()),
            false => RowsMoved::Rows(moved.map(|(at, _)| at).collect()),
        }
    }

    fn row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Line { id, words } = self.lines[index].clone();
        self.drawn.borrow_mut().push(id);
        let press = cx.listener(move |view: &mut Self, _: &ClickEvent, _, cx| {
            view.pressed.push(id);
            cx.notify();
        });
        let clock = self.clock.as_ref().filter(|_| id == 7);
        let is_wide = cx.measure(move |pane| pane.width > px(500. + id as f32));
        div()
            .id(format!("line-{id}"))
            .role(Role::Button)
            .focusable()
            .on_click(press)
            .when(self.selected == Some(id), |row| row.pt(px(9.)))
            .child(words)
            .when(is_wide, |row| row.child(format!("wide {id}")))
            .children(clock.map(|clock| format!("clock {}", clock.read(|clock| clock.0))))
            .into_any_element()
    }

    fn put(&mut self, at: usize, count: usize) {
        let lines = (0..count).map(|_| {
            self.next += 1;
            let id = self.next;
            let words = format!("words {id}");
            Line { id, words }
        });
        let lines: Vec<Line> = lines.collect();
        self.lines.splice(at..at, lines);
        self.state.splice(at..at, count);
    }

    fn take(&mut self, at: Range<usize>) {
        self.state.splice(at.clone(), 0);
        self.lines.drain(at);
    }
}

impl View for Document {
    const NAME: &'static str = "Document";
}

impl Render for Document {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let read = Read {
            lines: self.lines.clone(),
            selected: self.selected,
        };
        let row = cx.processor(|view: &mut Self, index: usize, _, cx| view.row(index, cx));
        let moved = cx.processor(|view: &mut Self, (was, now): (Rc<Read>, Rc<Read>), _, _| {
            view.moved(&was, &now)
        });
        self.state.set_scroll_handler(|_, _, _| {});
        let rows = list("rows", self.state.clone(), row).rows_read(read, moved);
        let page = div().id("page").child(self.pressed.len().to_string());
        match (self.hidden, self.wrapped) {
            (true, _) => page,
            (false, true) => page.child(div().child("a bar")).child(div().child(rows)),
            (false, false) => page.child(rows),
        }
    }
}

fn opened(count: usize) -> (TestAppContext, Entity<Document>) {
    let mut cx = TestAppContext::new();
    let view = cx.open::<Document>();
    cx.update(&view, |view, _, cx| {
        view.state = ListState::new(0, gpui::ListAlignment::Top, px(0.)).lower_every_row();
        view.put(0, count);
        cx.notify();
    });
    cx.run_until_parked();
    (cx, view)
}

fn rows(root: &wire::Node) -> Option<(usize, &Vec<wire::Node>)> {
    match root {
        wire::Node::List {
            range_start,
            children,
            ..
        } => Some((*range_start, children)),
        node => node.children().iter().find_map(rows),
    }
}

fn held(cx: &TestAppContext) -> Range<usize> {
    let (start, rows) = rows(cx.root()).expect("the list");
    start..start + rows.len()
}

fn names(cx: &TestAppContext) -> Vec<String> {
    let (_, rows) = rows(cx.root()).expect("the list");
    let name = |row: &wire::Node| row.identity().and_then(|id| id.name()).unwrap().to_owned();
    rows.iter().map(name).collect()
}

fn drawn_by(
    cx: &mut TestAppContext,
    view: &Entity<Document>,
    change: impl FnOnce(&mut Document),
) -> Vec<u64> {
    view.read(|view| view.drawn.borrow_mut().clear());
    cx.update(view, |view, _, cx| {
        change(view);
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|view| view.drawn.take())
}

fn scrolls_to(cx: &mut TestAppContext, seen: Range<usize>, count: usize) {
    fn heard(node: &wire::Node) -> Option<u32> {
        match node {
            wire::Node::List { scroll_handler, .. } => *scroll_handler,
            node => node.children().iter().find_map(heard),
        }
    }
    let handler = heard(cx.root()).expect("the list hears scrolls");
    let event = wire::ListScroll {
        visible_start: seen.start,
        visible_end: seen.end,
        count,
        is_scrolled: true,
        is_following_tail: false,
        offset: wire::ListOffset {
            item_ix: seen.start,
            offset_in_item: 0.,
        },
    };
    cx.tick(vec![Event::ListScroll { handler, event }]);
}

#[test]
fn a_changed_line_costs_itself_whatever_the_document_holds() {
    for count in [300, 3_000] {
        let (mut cx, view) = opened(count);
        cx.memo_checks(false);
        assert_eq!(held(&cx), 0..count);
        let drawn = drawn_by(&mut cx, &view, |view| {
            view.lines[100].words = "typed".into()
        });
        assert_eq!(drawn, [101], "of {count}");
        let tick = cx.reports()[0];
        assert_eq!((cx.reports().len(), tick.patches), (1, 1), "of {count}");
        assert!(tick.lowered < 10, "{} of {count}", tick.lowered);
        assert!(cx.has_text("typed"));
        let drawn = drawn_by(&mut cx, &view, |view| view.pressed.push(0));
        assert!(drawn.is_empty(), "nothing the lines read moved: {drawn:?}");
    }
}

#[test]
fn a_line_put_or_taken_is_sent_alone_and_none_below_it() {
    let (mut cx, view) = opened(3_000);
    cx.memo_checks(false);
    let drawn = drawn_by(&mut cx, &view, |view| view.put(10, 1));
    assert_eq!(drawn, [3_001]);
    let inserted = |patch: &&wire::Patch| matches!(patch, wire::Patch::Insert { .. });
    let inserts = |cx: &TestAppContext| cx.last_frame().patches.iter().filter(inserted).count();
    assert_eq!(inserts(&cx), 1);
    assert!(cx.reports()[0].bytes < 2_000, "{}", cx.reports()[0].bytes);
    assert_eq!(names(&cx)[9..12], ["line-10", "line-3001", "line-11"]);
    let drawn = drawn_by(&mut cx, &view, |view| view.take(5..7));
    assert!(drawn.is_empty(), "{drawn:?}");
    assert!(cx.reports()[0].bytes < 2_000);
    assert_eq!(names(&cx)[4..6], ["line-5", "line-8"]);
}

#[test]
fn a_document_opens_on_a_screenful_and_the_next_frame_holds_every_line() {
    for count in [300, 3_000] {
        let mut cx = TestAppContext::new();
        let view = cx.open::<Document>();
        cx.memo_checks(false);
        cx.update(&view, |view, _, cx| {
            view.state = ListState::new(0, gpui::ListAlignment::Top, px(0.)).lower_every_row();
            view.put(0, count);
            view.state.scroll_to(ListOffset {
                item_ix: 100,
                offset_in_item: px(0.),
            });
            cx.notify();
        });
        let first = cx.tick(vec![]);
        assert_eq!(held(&cx), 100..100 + SCREENFUL);
        assert!(
            first.lowered < 4 * SCREENFUL,
            "{} of {count}",
            first.lowered
        );
        assert!(first.busy, "the rest follows");
        let second = cx.tick(vec![]);
        assert_eq!(held(&cx), 0..count);
        assert!(!second.busy, "of {count} none waits for a third frame");
        let drawn = view.read(|view| view.drawn.take());
        assert_eq!(drawn.len(), count, "each line once");
    }
}

#[test]
fn a_line_the_host_asks_for_before_its_turn_comes_at_once() {
    let mut cx = TestAppContext::new();
    let view = cx.open::<Document>();
    cx.update(&view, |view, _, cx| {
        view.state = ListState::new(0, gpui::ListAlignment::Top, px(0.)).lower_every_row();
        view.put(0, 1_000);
        cx.notify();
    });
    cx.tick(vec![]);
    fn asks(node: &wire::Node) -> Option<u32> {
        match node {
            wire::Node::List {
                request_handler, ..
            } => Some(*request_handler),
            node => node.children().iter().find_map(asks),
        }
    }
    let handler = asks(cx.root()).unwrap();
    let request = wire::ListRequest {
        start: 900,
        end: 930,
    };
    cx.tick(vec![Event::ListRequest { handler, request }]);
    let now = held(&cx);
    assert!((now.start <= 900) & (now.end >= 930), "{now:?}");
    cx.run_until_parked();
    assert_eq!(held(&cx), 0..1_000);
}

#[test]
fn a_line_that_stands_answers_and_one_taken_leaves_no_route() {
    let (mut cx, view) = opened(300);
    cx.memo_checks(false);
    let press = |cx: &TestAppContext, line: &str| cx.interactivity(line).on_click.unwrap();
    let (kept, gone) = (press(&cx, "line-200"), press(&cx, "line-201"));
    for at in 0..5 {
        drawn_by(&mut cx, &view, |view| view.lines[at].words = "typed".into());
    }
    drawn_by(&mut cx, &view, |view| view.take(200..201));
    assert_eq!(press(&cx, "line-200"), kept);
    let click = |handler| Event::Click {
        handler,
        event: (&gpui::ClickEvent::default()).into(),
    };
    cx.tick(vec![click(kept), click(gone)]);
    view.read(|view| assert_eq!(view.pressed, [200]));
}

#[test]
fn what_every_line_reads_moves_those_on_screen_first_and_the_rest_in_the_next_frame() {
    for count in [300, 3_000] {
        let (mut cx, view) = opened(count);
        cx.memo_checks(false);
        scrolls_to(&mut cx, 150..170, count);
        view.read(|view| view.drawn.borrow_mut().clear());
        let theme = Event::Theme {
            dark: true,
            colours: Vec::new(),
            strong: None,
        };
        let first = cx.tick(vec![theme]);
        let drawn = view.read(|view| view.drawn.take());
        let on_screen: Vec<u64> = (150 - 25 + 1..=170 + 25).collect();
        assert_eq!(drawn, on_screen, "the lines shown, and their margin");
        assert!(first.busy, "the rest follows");
        cx.update(&view, |view, _, cx| {
            view.lines[160].words = "typed".into();
            cx.notify();
        });
        let second = cx.tick(vec![]);
        let rest = view.read(|view| view.drawn.take());
        let others = count - on_screen.len();
        assert_eq!(rest.len(), others + 1, "with the letter, each once");
        assert!(!second.busy, "of {count} none waits for a third frame");
    }
}

#[test]
fn a_change_that_moves_a_few_lines_off_the_screen_is_one_frame() {
    let (mut cx, view) = opened(3_000);
    cx.memo_checks(false);
    scrolls_to(&mut cx, 150..170, 3_000);
    let drawn = drawn_by(&mut cx, &view, |view| {
        for at in [10, 160, 2_900] {
            view.lines[at].words = "typed".into();
        }
    });
    assert_eq!(drawn, [11, 161, 2_901]);
    assert_eq!(cx.reports().len(), 1);
}

#[test]
fn a_new_size_moves_the_lines_whose_answer_it_moves() {
    let (mut cx, view) = opened(300);
    cx.simulate_resize(600.5, 800.);
    assert!(cx.has_text("wide 100") & !cx.has_text("wide 101"));
    cx.memo_checks(false);
    view.read(|view| view.drawn.borrow_mut().clear());
    cx.simulate_resize(602.5, 800.);
    assert_eq!(view.read(|view| view.drawn.take()), [101, 102]);
    assert!(cx.has_text("wide 102"));
}

#[test]
fn a_line_that_read_an_entity_moves_with_it() {
    let (mut cx, view) = opened(300);
    let clock = cx.update(&view, |view, _, cx| {
        let clock = cx.new(|_| Clock::default());
        view.clock = Some(clock.clone());
        view.lines[6].words = "with a clock".into();
        cx.notify();
        clock
    });
    cx.run_until_parked();
    cx.memo_checks(false);
    view.read(|view| view.drawn.borrow_mut().clear());
    cx.update(&clock, |clock, _, cx| {
        clock.0 = 5;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(view.read(|view| view.drawn.take()), [7]);
    assert!(cx.has_text("clock 5"));
}

#[test]
fn a_list_drawn_elsewhere_or_again_shows_every_line() {
    for checks in [true, false] {
        let (mut cx, view) = opened(100);
        cx.memo_checks(checks);
        let whole = names(&cx);
        drawn_by(&mut cx, &view, |view| view.wrapped = true);
        assert_eq!(names(&cx), whole);
        drawn_by(&mut cx, &view, |view| view.hidden = true);
        assert!(rows(cx.root()).is_none());
        drawn_by(&mut cx, &view, |view| view.hidden = false);
        assert_eq!(names(&cx), whole);
        cx.tick(vec![Event::Resync]);
        cx.run_until_parked();
        assert_eq!(names(&cx), whole);
        cx.simulate_click("line-50");
        view.read(|view| assert_eq!(view.pressed, [50]));
    }
}

#[test]
fn a_list_drawn_where_another_was_answers_once_that_one_is_gone() {
    for checks in [true, false] {
        let (mut cx, view) = opened(100);
        cx.memo_checks(checks);
        cx.update(&view, |view, _, cx| {
            view.state = ListState::new(0, gpui::ListAlignment::Top, px(0.)).lower_every_row();
            (view.lines, view.next) = (Vec::new(), 0);
            view.put(0, 60);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(held(&cx), 0..60);
        for line in ["line-1", "line-24", "line-50"] {
            cx.simulate_click(line);
        }
        view.read(|view| assert_eq!(view.pressed, [1, 24, 50]));
    }
}

#[test]
#[should_panic(expected = "`rows_read` leaves out something it reads")]
fn a_line_that_moved_unnamed_fails_a_debug_build() {
    let (mut cx, view) = opened(30);
    drawn_by(&mut cx, &view, |view| {
        view.forgets = true;
        view.lines[3].words = "typed".into();
    });
}

#[test]
fn whatever_edits_come_the_host_shows_the_lines_as_they_are() {
    let mut seed = 7_u64;
    let mut below = move |most: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % most.max(1)
    };
    for checks in [true, false] {
        let (mut cx, view) = opened(120);
        cx.memo_checks(checks);
        for _ in 0..200 {
            cx.update(&view, |view, _, cx| {
                for _ in 0..below(4) {
                    let count = view.lines.len();
                    let at = below(count + 1);
                    match below(4) {
                        0 => view.put(at, below(40)),
                        1 => view.take(at..(at + below(30)).min(count)),
                        2 if at < count => view.lines[at].words.push('!'),
                        _ => view.selected = view.lines.get(at).map(|line| line.id),
                    }
                }
                cx.notify();
            });
            cx.tick(vec![]);
            let (held, shown) = rows(cx.root()).expect("the list");
            let texts = view.read(|view| {
                let shown = view.lines[held..held + shown.len()].iter();
                shown.map(|line| line.words.clone()).collect::<Vec<_>>()
            });
            let drawn: Vec<&str> = shown.iter().filter_map(first_text).collect();
            assert_eq!(drawn, texts);
        }
        cx.run_until_parked();
        assert_eq!(held(&cx).len(), view.read(|view| view.lines.len()));
    }
}

fn first_text(node: &wire::Node) -> Option<&str> {
    match node {
        wire::Node::Text(text) => Some(&text.content),
        node => node.children().iter().find_map(first_text),
    }
}
