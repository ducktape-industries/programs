//! A draw reads the state: whatever else it does fails a debug build and is dropped by a released
//! one, what it finds missing is heard after it, and what follows from the state is brought in line
//! after the update that moved it.
use super::*;
use crate::methods::{Capability, HostShowing, HostTitle};
use ::design::wanted::Wanted;

type Act = fn(&mut Acting, &mut Window, &mut Context<Acting>);

#[derive(Default, Serialize, Deserialize)]
struct Acting {
    drawn: u32,
    #[serde(skip)]
    act: Option<Act>,
}
impl View for Acting {
    const NAME: &'static str = "Acting";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
}
impl Render for Acting {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(act) = self.act {
            act(self, window, cx);
        }
        div().id("acting").child(format!("drawn {}", self.drawn))
    }
}

fn drawn_doing(cx: &mut TestAppContext, act: Act) {
    let acting = cx.open::<Acting>();
    cx.update(&acting, |acting, _, cx| {
        acting.act = Some(act);
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn a_draw_that_does_more_than_read_fails_naming_what_it_did() {
    let acts: [(&str, Act); 6] = [
        ("cx.notify()", |_, _, cx| cx.notify()),
        ("a task started", |_, _, cx| {
            cx.spawn(async |_, _| {}).detach()
        }),
        ("a widget command", |_, window, _| window.focus_next()),
        ("host.title", |_, _, cx| cx.set_title("Drawn")),
        ("cx.defer", |_, _, cx| cx.defer(|_| {})),
        ("drawing the view changed its state", |acting, _, _| {
            acting.drawn += 1
        }),
    ];
    for (does, act) in acts {
        let failed = std::panic::catch_unwind(|| drawn_doing(&mut TestAppContext::new(), act));
        let failed = failed.expect_err(does);
        let said = failed.downcast_ref::<String>().cloned();
        let said = said.or_else(|| failed.downcast_ref::<&str>().map(|said| said.to_string()));
        let said = said.expect("an assertion says why");
        assert!(said.contains(does), "{does}: {said}");
    }
}

#[test]
fn a_released_build_drops_a_notify_made_in_a_draw() {
    let mut cx = TestAppContext::new();
    let acting = cx.open::<Acting>();
    cx.memo_checks(false);
    let renders = cx.renders();
    cx.update(&acting, |acting, _, cx| {
        acting.act = Some(|_, _, cx| cx.notify());
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.renders(), renders + 1, "it does not draw for ever");
}

thread_local! {
    static LOOKED_AT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn looked_at<S: serde::Serializer>(_: &(), s: S) -> Result<S::Ok, S::Error> {
    LOOKED_AT.set(LOOKED_AT.get() + 1);
    s.serialize_unit()
}

#[derive(Default, Serialize, Deserialize)]
struct Rows {
    #[serde(serialize_with = "looked_at")]
    state: (),
    #[serde(skip)]
    list: ListState,
}
impl View for Rows {
    const NAME: &'static str = "Rows";
}
impl Render for Rows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = cx.processor(|_: &mut Self, at: usize, _, _| div().child(at.to_string()));
        div().child(list("rows", self.list.clone(), move |at, window, cx| {
            row(at, window, cx).into_any_element()
        }))
    }
}

#[test]
fn a_debug_build_looks_at_the_state_as_often_whatever_rows_a_draw_asks_for() {
    let looks_in_a_draw_of = |count: usize| {
        let mut cx = TestAppContext::new();
        let rows = cx.open::<Rows>();
        LOOKED_AT.set(0);
        cx.update(&rows, |rows, _, cx| {
            rows.list = ListState::new(count, gpui::ListAlignment::Top, px(0.));
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.has_text(&(count - 1).to_string()));
        LOOKED_AT.get()
    };
    assert_eq!(looks_in_a_draw_of(20), looks_in_a_draw_of(2));
}

#[derive(Default, Serialize, Deserialize)]
struct Scrolled {
    #[serde(with = "crate::undrawn")]
    rests_at: std::cell::Cell<u32>,
}
impl View for Scrolled {
    const NAME: &'static str = "Scrolled";
}
impl Render for Scrolled {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.rests_at.set(self.rests_at.get() + 1);
        div().child("scrolled")
    }
}

#[test]
fn what_no_draw_reads_moves_unsaid_and_is_handed_to_new_code() {
    let mut cx = TestAppContext::new();
    let scrolled = cx.open::<Scrolled>();
    let renders = cx.renders();
    cx.update(&scrolled, |scrolled, _, _| scrolled.rests_at.set(40));
    cx.run_until_parked();
    assert_eq!(cx.renders(), renders, "nothing is drawn for it");
    let state = cx.snapshot().expect("its state");
    let taken_over = cx.restore::<Scrolled>(&state).expect("new code reads it");
    assert!(taken_over.read(|scrolled| scrolled.rests_at.get()) > 40);
}

#[derive(Default, Serialize, Deserialize)]
struct Shelf {
    wants: Vec<u32>,
    #[serde(skip)]
    held: Vec<u32>,
    #[serde(skip)]
    heard: Vec<Vec<u32>>,
    #[serde(skip)]
    wanted: Wanted<Vec<u32>>,
    #[serde(skip)]
    heeding: Option<Task<()>>,
}
impl View for Shelf {
    const NAME: &'static str = "Shelf";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let heeding = cx.heed(&self.wanted, |shelf, wants: Vec<u32>, cx| {
            shelf.held.extend(&wants);
            shelf.heard.push(wants);
            cx.notify();
        });
        self.heeding = Some(heeding);
    }
}
impl Render for Shelf {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rows = self.wants.iter().map(|want| {
            let held = self.held.contains(want);
            if !held {
                self.wanted.note(|wanted| {
                    let is_news = !wanted.contains(want);
                    if is_news {
                        wanted.push(*want);
                    }
                    is_news
                });
            }
            format!("{want} {}", if held { "held" } else { "coming" })
        });
        div().id("shelf").children(rows.collect::<Vec<_>>())
    }
}

#[test]
fn what_a_draw_finds_missing_is_heard_once_after_it_and_drawn() {
    let mut cx = TestAppContext::new();
    let shelf = cx.open::<Shelf>();
    cx.update(&shelf, |shelf, _, cx| {
        shelf.wants = vec![1, 2];
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["1 held", "2 held"]);
    shelf.read(|shelf| assert_eq!(shelf.heard, [[1, 2]], "one word for one draw"));
}

struct Letters {
    kept: Vec<char>,
}

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    typed: String,
    #[serde(skip)]
    settled: Vec<String>,
    #[serde(skip)]
    letters: Option<Entity<Letters>>,
    #[serde(skip)]
    heard: usize,
}
impl View for Desk {
    const NAME: &'static str = "Desk";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let letters = cx.new(|_| Letters { kept: Vec::new() });
        cx.observe(&letters, |desk, _, _| desk.heard += 1).detach();
        self.letters = Some(letters);
        cx.observe_self(|desk, _, cx| {
            desk.settled.push(desk.typed.clone());
            cx.set_title(desk.typed.clone());
            cx.set_showing("desk");
        })
        .detach();
    }
}
impl Render for Desk {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("desk").children(self.settled.last().cloned())
    }
}

#[test]
fn what_follows_from_the_state_is_settled_as_it_opens_and_after_each_update_before_it_is_drawn() {
    let mut cx = TestAppContext::new();
    let desk = cx.open::<Desk>();
    let settled = |desk: &Entity<Desk>| desk.read(|desk| desk.settled.len());
    let opened = settled(&desk);
    assert!(opened > 0, "as it opens, with nothing notified yet");
    cx.update(&desk, |desk, _, cx| {
        for letter in ["a", "b"] {
            desk.typed.push_str(letter);
            cx.notify();
        }
    });
    let renders = cx.renders();
    cx.run_until_parked();
    assert_eq!(cx.renders(), renders + 1);
    assert_eq!(cx.texts(), ["ab"]);
    assert_eq!(settled(&desk), opened + 1, "once an update");
}

#[test]
fn a_title_and_a_place_are_told_again_only_when_they_differ() {
    let mut cx = TestAppContext::new();
    let desk = cx.open::<Desk>();
    let typing = |cx: &mut TestAppContext, typed: &'static str| {
        cx.update(&desk, |desk, _, cx| {
            desk.typed = typed.into();
            cx.notify();
        });
        cx.run_until_parked();
    };
    typing(&mut cx, "Plans");
    typing(&mut cx, "Plans");
    typing(&mut cx, "Notes");
    assert_eq!(cx.host().requests::<HostTitle>(), ["", "Plans", "Notes"]);
    assert_eq!(cx.host().requests::<HostShowing>(), ["desk"]);
}

#[test]
fn an_observer_hears_an_entity_once_an_update_and_none_that_is_gone() {
    let mut cx = TestAppContext::new();
    let desk = cx.open::<Desk>();
    let letters = desk.read(|desk| desk.letters.clone()).expect("attached");
    cx.update(&letters, |letters, _, cx| {
        for letter in ['a', 'b', 'c'] {
            letters.kept.push(letter);
            cx.notify();
        }
    });
    cx.run_until_parked();
    desk.read(|desk| assert_eq!(desk.heard, 1));
    let kept = letters.read(|letters| letters.kept.len());
    assert_eq!(kept, 3);
}

#[test]
fn the_theme_and_the_text_size_are_heard_where_the_state_is_settled() {
    let mut cx = TestAppContext::new();
    let desk = cx.open::<Desk>();
    let settled = |desk: &Entity<Desk>| desk.read(|desk| desk.settled.len());
    let before = settled(&desk);
    cx.simulate_theme(true);
    assert_eq!(settled(&desk), before + 1);
    cx.simulate_touch(true);
    assert_eq!(settled(&desk), before + 2);
    cx.simulate_touch(true);
    assert_eq!(settled(&desk), before + 2, "it was one already");
}

#[derive(Default, Serialize, Deserialize)]
struct Doorway {
    #[serde(skip)]
    is_dark: bool,
    #[serde(skip)]
    settled: Vec<(bool, bool)>,
}

impl View for Doorway {
    const NAME: &'static str = "Doorway";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.observe_global::<Theme>(|doorway, cx| {
            doorway.is_dark = !doorway.is_dark;
            cx.notify();
        })
        .detach();
        cx.observe_self(|doorway, window, _| {
            doorway.settled.push((doorway.is_dark, window.touch()));
        })
        .detach();
    }
}

impl Render for Doorway {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child("doorway")
    }
}

#[test]
fn a_view_that_opens_or_comes_back_on_a_phone_is_never_settled_as_if_it_stood_on_a_desk() {
    let mut cx = TestAppContext::new();
    cx.simulate_touch(true);
    let on_a_phone = |doorway: &Doorway| {
        assert!(!doorway.settled.is_empty());
        assert!(doorway.settled.iter().all(|(_, touch)| *touch));
    };
    let opened = cx.open::<Doorway>();
    opened.read(on_a_phone);
    let kept = cx.snapshot().unwrap();
    let back = cx.restore::<Doorway>(&kept).unwrap();
    back.read(on_a_phone);
}

#[test]
fn the_frame_belongs_to_the_host_not_the_snapshot() {
    let mut cx = TestAppContext::new();
    let page = cx.open::<Doorway>();
    assert!(!cx.update(&page, |_, _, cx| cx.in_card()));
    cx.simulate_event(Event::InCard);
    assert!(cx.update(&page, |_, _, cx| cx.in_card()));
    let kept = cx.snapshot().unwrap();
    let back = cx.restore::<Doorway>(&kept).unwrap();
    assert!(!cx.update(&back, |_, _, cx| cx.in_card()));
}

#[test]
fn all_that_one_tick_says_of_the_window_is_settled_at_once() {
    let mut cx = TestAppContext::new();
    let doorway = cx.open::<Doorway>();
    let opened = doorway.read(|doorway| doorway.settled.len());
    let theme = Event::Theme {
        dark: true,
        colours: Vec::new(),
        strong: None,
    };
    cx.tick(vec![
        Event::Offset { minutes: 540 },
        theme,
        Event::Locale {
            tags: vec!["ko-KR".into()],
        },
        Event::Pointer { touch: true },
    ]);
    doorway.read(|doorway| assert_eq!(doorway.settled[opened..], [(true, true)]));
}

#[derive(Default, Serialize, Deserialize)]
struct Shelves {
    #[serde(skip)]
    settled: usize,
}

impl Shelves {
    fn fitting(cx: &App) -> u32 {
        cx.measure(|size| (f32::from(size.height) / 100.) as u32)
    }
}

impl View for Shelves {
    const NAME: &'static str = "Shelves";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.observe_self(|shelves, _, _| shelves.settled += 1)
            .detach();
    }
}

impl Render for Shelves {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().child(format!("{} shelves fit", Self::fitting(cx)))
    }
}

#[test]
fn a_window_that_moves_an_answer_a_draw_asked_for_is_settled_before_it_is_drawn() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(400., 450.);
    let shelves = cx.open::<Shelves>();
    let settled = |shelves: &Entity<Shelves>| shelves.read(|shelves| shelves.settled);
    let opened = settled(&shelves);
    cx.simulate_resize(400., 480.);
    cx.run_until_parked();
    assert_eq!(settled(&shelves), opened, "as many fit");
    cx.simulate_resize(400., 520.);
    cx.run_until_parked();
    assert_eq!(settled(&shelves), opened + 1);
    assert_eq!(cx.texts(), ["5 shelves fit"]);
}

#[derive(Default, Serialize, Deserialize)]
struct Stocked {
    #[serde(skip)]
    stocked: u32,
}

impl View for Stocked {
    const NAME: &'static str = "Stocked";
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.observe_self(|shop, _, cx| {
            let fit = Shelves::fitting(cx);
            if std::mem::replace(&mut shop.stocked, fit) != fit {
                cx.notify();
            }
        })
        .detach();
    }
}

impl Render for Stocked {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().child(format!("{} of {}", self.stocked, Shelves::fitting(cx)))
    }
}

#[test]
fn a_window_told_ahead_of_the_first_draw_is_settled_in_it() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(400., 520.);
    cx.open::<Stocked>();
    assert_eq!(cx.texts(), ["5 of 5"]);
}
