//! A frame lowers what moved and nothing around or beside it: the part that drew it is put in the
//! tree where it stood, its routes the ones the host painted, and what the host shows is what a view
//! drawn whole would show.
use super::*;
use crate::design::Arrivals;
use crate::{BackEvent, Role, design};

struct Clock {
    now: u64,
}

struct Age {
    clock: Entity<Clock>,
    since: u64,
    is_told: bool,
    pressed: u32,
    drawn: Rc<Cell<usize>>,
}
impl Render for Age {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn.set(self.drawn.get() + 1);
        let now = self.clock.read(|clock| clock.now);
        let press = cx.listener(|age: &mut Self, _: &ClickEvent, _, cx| {
            age.pressed += 1;
            cx.notify();
        });
        let button = div()
            .id("exact")
            .role(Role::Button)
            .focusable()
            .on_click(press)
            .child(format!("asked {}", self.pressed));
        div()
            .id("age")
            .child(format!("{} ago", now - self.since))
            .children(self.is_told.then_some(button))
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Feed {
    heading: String,
    came: Vec<String>,
    is_shown: bool,
    #[serde(skip)]
    arrivals: Arrivals<String>,
    #[serde(skip)]
    clock: Option<Entity<Clock>>,
    #[serde(skip)]
    age: Option<Entity<Age>>,
    #[serde(skip)]
    drawn: usize,
}
impl View for Feed {
    const NAME: &'static str = "Feed";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let clock = cx.new(|_| Clock { now: 5 });
        self.age = Some(cx.new(|_| Age {
            clock: clock.clone(),
            since: 0,
            is_told: true,
            pressed: 0,
            drawn: Rc::default(),
        }));
        (self.clock, self.is_shown) = (Some(clock), true);
        self.came = vec!["Ada".into()];
    }
}
impl Render for Feed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn += 1;
        let turns = self.arrivals.turns(self.came.iter().cloned(), cx);
        let came = self.came.iter().map(|name| match turns.contains_key(name) {
            true => format!("{name} comes in"),
            false => format!("{name} stands"),
        });
        let wide = window.viewport_size().width >= px(700.);
        div()
            .id("feed")
            .child(format!("{} wide {wide}", self.heading))
            .children(came)
            .child(cx.memo("around", self.is_shown, move |feed, _, _| {
                let age = feed.age.clone().filter(|_| feed.is_shown);
                div().id("around").child("posted").children(age)
            }))
    }
}

struct Opened {
    cx: TestAppContext,
    feed: Entity<Feed>,
    clock: Entity<Clock>,
    age: Entity<Age>,
}

impl Opened {
    fn new() -> Self {
        let mut cx = TestAppContext::new();
        cx.simulate_resize(800., 600.);
        let feed = cx.open::<Feed>();
        cx.run_until_parked();
        let (clock, age) = feed.read(|feed| (feed.clock.clone(), feed.age.clone()));
        let (clock, age) = (clock.expect("attached"), age.expect("attached"));
        Self {
            cx,
            feed,
            clock,
            age,
        }
    }

    fn passes(&mut self) {
        self.cx.update(&self.clock, |clock, _, cx| {
            clock.now += 1;
            cx.notify();
        });
    }

    fn drawn(&self) -> (usize, usize) {
        let feed = self.feed.read(|feed| feed.drawn);
        (feed, self.age.read(|age| age.drawn.get()))
    }
}

#[test]
fn a_part_that_moves_is_drawn_and_nothing_around_it() {
    let mut at = Opened::new();
    at.cx.memo_checks(false);
    let (feed, age) = at.drawn();
    let frames = at.cx.renders();
    for now in 6..9 {
        at.passes();
        let tick = at.cx.tick(vec![]);
        assert!(at.cx.has_text(&format!("{now} ago")), "{:?}", at.cx.texts());
        assert_eq!(
            tick.lowered, 4,
            "the age, its words, its button and its words"
        );
        assert_eq!(tick.patches, 1);
    }
    assert_eq!(at.drawn(), (feed, age + 3));
    assert_eq!(at.cx.renders(), frames + 3);
    assert_eq!(at.cx.memos_kept(), [""; 0]);
    let moved = at.cx.memos_lowered_for();
    assert!(moved[0].ends_with("Clock moved"), "{moved:?}");
}

#[test]
fn an_entity_nothing_drawn_read_draws_nothing() {
    let mut at = Opened::new();
    at.cx.update(&at.feed, |feed, _, cx| {
        feed.is_shown = false;
        cx.notify();
    });
    at.cx.run_until_parked();
    let frames = at.cx.renders();
    at.passes();
    at.cx.run_until_parked();
    assert_eq!(at.cx.renders(), frames);
    assert!(at.cx.last_frame().unchanged);
}

#[test]
fn a_button_answers_by_the_route_that_was_painted_however_its_part_is_drawn() {
    let mut at = Opened::new();
    let painted = at.cx.interactivity("exact").on_click.expect("a button");
    for whole in [false, true, false] {
        at.passes();
        if whole {
            at.cx.update(&at.feed, |feed, _, cx| {
                feed.heading.push('!');
                cx.notify();
            });
        }
        at.cx.run_until_parked();
        assert_eq!(at.cx.interactivity("exact").on_click, Some(painted));
        at.cx.simulate_click("exact");
    }
    assert!(at.cx.has_text("asked 3"));
    at.cx.update(&at.age, |age, _, cx| {
        age.is_told = false;
        cx.notify();
    });
    at.cx.run_until_parked();
    let event = (&gpui::ClickEvent::default()).into();
    let handler = painted;
    at.cx.tick(vec![wire::Event::Click { handler, event }]);
    let pressed = at.age.read(|age| age.pressed);
    assert_eq!(pressed, 3, "what no frame draws answers nothing");
}

#[test]
fn what_came_in_stands_through_the_frames_of_parts_after_it() {
    let mut at = Opened::new();
    for _ in 0..3 {
        at.passes();
        at.cx.run_until_parked();
    }
    let comes = |at: &mut Opened, name: &str| {
        at.cx.update(&at.feed, |feed, _, cx| {
            feed.came.push(name.into());
            cx.notify();
        });
        at.cx.run_until_parked();
    };
    comes(&mut at, "Grace");
    assert!(at.cx.has_text("Ada stands") & at.cx.has_text("Grace comes in"));
    at.passes();
    at.cx.run_until_parked();
    comes(&mut at, "Alan");
    let texts = at.cx.texts();
    let came = ["Ada stands", "Grace stands", "Alan comes in"];
    assert_eq!(texts[1..4], came);
}

#[test]
fn a_part_moves_in_the_frame_that_moves_the_size_and_after_a_resync() {
    let mut at = Opened::new();
    at.passes();
    let rem = f32::from(at.cx.rem_size());
    at.cx.tick(vec![wire::Event::Viewport {
        width: 600.,
        height: 600.,
        rem,
    }]);
    assert!(at.cx.has_text("6 ago") & at.cx.has_text(" wide false"));
    at.passes();
    at.cx.tick(vec![wire::Event::Resync]);
    assert!(at.cx.last_frame().root.is_some());
    assert!(at.cx.has_text("7 ago"));
    at.passes();
    at.cx.run_until_parked();
    assert!(at.cx.has_text("8 ago") & at.cx.last_frame().root.is_none());
}

#[test]
fn a_part_gone_while_its_pane_rested_is_drawn_no_more() {
    let mut at = Opened::new();
    at.cx.simulate_drawn(false);
    at.passes();
    at.cx.update(&at.feed, |feed, _, cx| {
        feed.age = None;
        cx.notify();
    });
    let age = at.age.downgrade();
    let Opened {
        mut cx,
        clock,
        age: held,
        ..
    } = at;
    drop(held);
    cx.update(&clock, |clock, _, cx| {
        clock.now += 1;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(age.upgrade().is_none(), "what drew it holds it no longer");
    cx.simulate_drawn(true);
    assert!(cx.has_text("posted") & !cx.texts().iter().any(|text| text.ends_with("ago")));
}

#[derive(Default, Serialize, Deserialize)]
struct Fits {
    #[serde(skip)]
    clock: Option<Entity<Clock>>,
    #[serde(skip)]
    drawn: usize,
}
impl View for Fits {
    const NAME: &'static str = "Fits";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.clock = Some(cx.new(|_| Clock { now: 1 }));
    }
}
impl Render for Fits {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn += 1;
        div().id("fits").child(cx.part("told", |fits, _, cx| {
            let clock = fits.clock.clone().expect("attached");
            let now = clock.update(cx, |clock, _| clock.now);
            div().id("told").child(format!("at {now}"))
        }))
    }
}

#[test]
fn what_a_draw_asks_of_an_entity_by_an_update_it_read() {
    let (mut cx, view) = opened::<Fits>();
    let clock = view.read(|view| view.clock.clone()).expect("attached");
    let drawn = view.read(|view| view.drawn);
    cx.memo_checks(false);
    cx.update(&clock, |clock, _, cx| {
        clock.now = 2;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["at 2"]);
    assert_eq!(view.read(|view| view.drawn), drawn);
}

// A child whose own node is another child's, one beside it, and what each does on Back.
struct Sheet {
    name: &'static str,
    depth: u32,
}
impl Render for Sheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let back = cx.listener(|sheet: &mut Self, _: &BackEvent, _, cx| {
            sheet.depth -= 1;
            cx.notify();
        });
        div()
            .id(format!("{}-{}", self.name, self.depth))
            .when(self.depth > 0, |sheet| sheet.on_back(back))
            .child(format!("{} {}", self.name, self.depth))
    }
}

struct Holder {
    held: Entity<Sheet>,
}
impl Render for Holder {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.held.clone()
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    #[serde(skip)]
    held: Option<Entity<Holder>>,
    #[serde(skip)]
    beside: Option<Entity<Sheet>>,
    #[serde(skip)]
    drawn: usize,
}
impl View for Desk {
    const NAME: &'static str = "Desk";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let held = cx.new(|_| Sheet {
            name: "held",
            depth: 0,
        });
        self.held = Some(cx.new(|_| Holder { held }));
        self.beside = Some(cx.new(|_| Sheet {
            name: "beside",
            depth: 0,
        }));
    }
}
impl Render for Desk {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.drawn += 1;
        let (held, beside) = (self.held.clone(), self.beside.clone());
        div().id("desk").children(held).children(beside)
    }
}

#[test]
fn a_part_drawn_alone_says_what_back_does_and_takes_another_name() {
    for checks in [true, false] {
        let (mut cx, desk) = opened::<Desk>();
        cx.memo_checks(checks);
        back_goes_up_from_the_deepest(&mut cx, &desk);
        let drawn = desk.read(|desk| desk.drawn);
        assert!(checks | (drawn == 1), "{drawn} for frames of parts");
    }
}

fn back_goes_up_from_the_deepest(cx: &mut TestAppContext, desk: &Entity<Desk>) {
    let held = desk.read(|desk| desk.held.clone()).expect("attached");
    let held = held.read(|holder| holder.held.clone());
    let beside = desk.read(|desk| desk.beside.clone()).expect("attached");
    let deepens = |cx: &mut TestAppContext, sheet: &Entity<Sheet>| {
        cx.update(sheet, |sheet, _, cx| {
            sheet.depth += 1;
            cx.notify();
        });
        cx.run_until_parked();
    };
    assert_eq!(cx.back_handler(), None);
    deepens(cx, &beside);
    let besides = cx.back_handler();
    assert!(besides.is_some());
    deepens(cx, &held);
    assert_eq!(cx.texts(), ["held 1", "beside 1"]);
    assert!(cx.back_handler().is_some() && cx.back_handler() != besides);
    cx.simulate_back();
    assert_eq!(cx.texts(), ["held 0", "beside 1"]);
    assert_eq!(cx.back_handler(), besides);
    cx.simulate_back();
    assert_eq!(cx.texts(), ["held 0", "beside 0"]);
    assert_eq!(cx.back_handler(), None);
}

struct Branch {
    id: usize,
    words: u32,
    pressed: u32,
    is_open: bool,
    twigs: Vec<Entity<Branch>>,
}
impl Branch {
    fn says(&self) -> String {
        format!("{} {} {}", self.id, self.words, self.pressed)
    }

    fn shows(&self, texts: &mut Vec<String>) {
        texts.push(self.says());
        for twig in self.twigs.iter().filter(|_| self.is_open) {
            twig.read(|twig| twig.shows(texts));
        }
    }
}
impl Render for Branch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let press = cx.listener(|branch: &mut Self, _: &ClickEvent, _, cx| {
            branch.pressed += 1;
            cx.notify();
        });
        let button = div()
            .id(format!("press-{}", self.id))
            .role(Role::Button)
            .focusable()
            .on_click(press)
            .child(self.says());
        let twigs = self.is_open.then(|| self.twigs.clone());
        div()
            .id(format!("branch-{}", self.id))
            .child(button)
            .children(twigs.map(|twigs| div().id("twigs").children(twigs)))
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Tree {
    #[serde(skip)]
    branches: Vec<Entity<Branch>>,
}
impl View for Tree {
    const NAME: &'static str = "Tree";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let branches = (0..13).map(|id| {
            cx.new(|_| Branch {
                id,
                words: 0,
                pressed: 0,
                is_open: true,
                twigs: Vec::new(),
            })
        });
        self.branches = branches.collect();
        for id in 1..self.branches.len() {
            let twig = self.branches[id].clone();
            self.branches[(id - 1) / 3].as_mut().twigs.push(twig);
        }
    }
}
impl Render for Tree {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("tree").children(self.branches.first().cloned())
    }
}

#[test]
fn whatever_moves_the_host_shows_the_tree_as_it_is_and_each_button_answers_for_itself() {
    let mut seed = 11_u64;
    let mut below = move |most: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % most
    };
    for checks in [true, false] {
        let (mut cx, tree) = opened::<Tree>();
        cx.memo_checks(checks);
        let branches = tree.read(|tree| tree.branches.clone());
        for _ in 0..300 {
            for _ in 0..below(4) {
                let branch = &branches[below(branches.len())];
                let leaf = branches[4 + below(branches.len() - 4)].clone();
                match below(5) {
                    0 => branch.as_mut().is_open ^= true,
                    1 => branch.as_mut().twigs.reverse(),
                    2 => {
                        let held = |branch: &&Entity<Branch>| {
                            branch.read(|branch| branch.twigs.contains(&leaf))
                        };
                        if let Some(from) = branches.iter().find(held) {
                            from.as_mut().twigs.retain(|twig| *twig != leaf);
                        }
                        branches[below(4)].as_mut().twigs.push(leaf);
                    }
                    _ => branch.as_mut().words += 1,
                }
            }
            cx.tick(vec![]);
            let mut texts = Vec::new();
            branches[0].read(|branch| branch.shows(&mut texts));
            assert_eq!(cx.texts(), texts);
            let shown = &texts[below(texts.len())];
            let id = shown.split(' ').next().expect("its number");
            let branch = &branches[id.parse::<usize>().expect("a number")];
            let pressed = branch.read(|branch| branch.pressed);
            cx.simulate_click(&format!("press-{id}"));
            assert_eq!(branch.read(|branch| branch.pressed), pressed + 1);
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Posts {
    at: Vec<u64>,
    #[serde(skip)]
    drawn: usize,
}
impl View for Posts {
    const NAME: &'static str = "Posts";
}
impl Render for Posts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn += 1;
        let day = cx.timed(|now| now / 86_400_000);
        let posts = self.at.iter().enumerate().map(|(post, at)| {
            let aged = design::aged("aged", *at, design::ago);
            div().id(format!("post-{post}")).child(aged)
        });
        div()
            .id("posts")
            .children(day.map(|day| format!("day {day}")))
            .children(posts)
    }
}

#[test]
fn a_block_draws_the_ages_that_read_otherwise_and_a_view_that_asks_the_time_only_as_it_answers() {
    let (mut cx, view) = opened::<Posts>();
    let hears = |cx: &mut TestAppContext, now: u64| {
        cx.update(&view, |_, _, cx| cx.time_is(now));
        cx.tick(vec![])
    };
    cx.update(&view, |view, _, cx| {
        view.at = vec![0, 100_000];
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["", ""], "no time is known yet");
    hears(&mut cx, 110_000);
    assert_eq!(cx.texts(), ["day 0", "1m", "10s"]);
    cx.memo_checks(false);
    let drawn = view.read(|view| view.drawn);
    let tick = hears(&mut cx, 111_000);
    assert_eq!(cx.texts(), ["day 0", "1m", "11s"]);
    assert_eq!((tick.lowered, tick.patches), (2, 1));
    let renders = cx.renders();
    hears(&mut cx, 111_500);
    assert_eq!(cx.renders(), renders, "nothing reads otherwise");
    assert_eq!(view.read(|view| view.drawn), drawn);
    cx.simulate_drawn(false);
    for now in [112_000, 113_000] {
        assert!(!hears(&mut cx, now).rendered);
    }
    cx.simulate_drawn(true);
    assert_eq!(cx.texts(), ["day 0", "1m", "13s"]);
    hears(&mut cx, 86_400_000);
    assert_eq!(cx.texts()[0], "day 1");
}

#[test]
fn a_view_opened_again_tells_its_ages_in_its_first_picture() {
    let (mut cx, view) = opened::<Posts>();
    cx.update(&view, |view, _, cx| {
        view.at = vec![0, 100_000];
        cx.time_is(110_000);
        cx.notify();
    });
    cx.run_until_parked();
    let left = cx.snapshot().unwrap();
    cx.restore::<Posts>(&left).unwrap();
    assert_eq!(cx.texts(), ["day 0", "1m", "10s"]);
}

#[derive(Default, Serialize, Deserialize)]
struct Bare {
    at: Vec<u64>,
}
impl View for Bare {
    const NAME: &'static str = "Bare";
}
impl Render for Bare {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rows = self.at.iter();
        let rows = rows.map(|at| div().child(design::aged("aged", *at, design::ago)));
        div().id("bare").children(rows)
    }
}

fn rows_with_no_id(came: [&[u64]; 2]) {
    let (mut cx, view) = opened::<Bare>();
    for at in came {
        cx.update(&view, |view, _, cx| {
            view.at = at.to_vec();
            cx.notify();
        });
        cx.run_until_parked();
    }
}

#[test]
#[should_panic(expected = "two memos at")]
fn two_parts_lowered_at_one_place_are_refused() {
    rows_with_no_id([&[], &[0, 100_000]]);
}

#[test]
#[should_panic(expected = "two memos at")]
fn a_part_lowered_where_one_stands_is_refused() {
    rows_with_no_id([&[0], &[0, 100_000]]);
}
