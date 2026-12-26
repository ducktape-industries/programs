//! A view told a new size builds again only where an answer it measured moved, and a pane beside
//! another goes to the host as the hold that moved, with nothing built.
use super::*;
use crate::design::{self, SidePane};

const TALL: f32 = 600.;
const COMPACT: f32 = 640.;

#[derive(Default, Serialize, Deserialize)]
struct Still;

impl View for Still {
    const NAME: &'static str = "Still";
}

impl Render for Still {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child("the same at any size")
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Classed;

impl View for Classed {
    const NAME: &'static str = "Classed";
}

impl Render for Classed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wide = cx.measure(|size| size.width >= px(COMPACT));
        div().child(if wide { "two panes" } else { "one pane" })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Paged;

impl View for Paged {
    const NAME: &'static str = "Paged";
}

impl Render for Paged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().child(match design::one_page(design::rem(240.), cx) {
            true => "one page",
            false => "list and pane",
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Exact;

impl View for Exact {
    const NAME: &'static str = "Exact";
}

impl Render for Exact {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(format!("{} wide", f32::from(window.viewport_size().width)))
    }
}

fn dragged(cx: &mut TestAppContext, widths: Range<u32>) -> u64 {
    let renders = cx.renders();
    for width in widths {
        cx.simulate_resize(width as f32, TALL);
    }
    cx.renders() - renders
}

#[test]
fn a_view_that_reads_no_size_builds_nothing_while_its_pane_is_resized() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(500., TALL);
    cx.open::<Still>();
    assert_eq!(dragged(&mut cx, 501..900), 0);
    assert!(cx.last_frame().unchanged);
}

#[test]
fn a_view_that_measures_a_width_class_builds_once_as_it_changes() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(500., TALL);
    cx.open::<Classed>();
    assert_eq!(dragged(&mut cx, 501..640), 0, "inside one class");
    cx.simulate_resize(COMPACT, TALL);
    assert!(cx.has_text("two panes"), "right in the frame it changes in");
    assert_eq!(dragged(&mut cx, 641..900), 0, "inside the other");
    assert_eq!(dragged(&mut cx, 639..640), 1);
    assert!(cx.has_text("one pane"));
}

fn paged(width: f32, touch: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(width, TALL);
    cx.open::<Paged>();
    cx.simulate_touch(touch);
    cx.run_until_parked();
    cx
}

#[test]
fn a_list_and_its_pane_that_do_not_fit_are_one_page_and_a_finger_always_has_one() {
    let least = 240. + design::width::PHONE as f32;
    assert!(paged(least, false).has_text("list and pane"));
    assert!(paged(least - 1., false).has_text("one page"));
    assert!(paged(1100., true).has_text("one page"));
}

#[test]
fn a_view_that_reads_the_exact_size_follows_it() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(500., TALL);
    cx.open::<Exact>();
    assert_eq!(dragged(&mut cx, 501..511), 10);
    assert!(cx.has_text("510 wide"));
}

#[test]
fn a_size_that_moves_and_moves_back_in_one_tick_builds_nothing() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(500., TALL);
    cx.open::<Classed>();
    let renders = cx.renders();
    let rem = f32::from(cx.rem_size());
    let to = |width| wire::Event::Viewport {
        width,
        height: TALL,
        rem,
    };
    cx.tick(vec![to(900.), to(510.)]);
    assert_eq!(cx.renders(), renders);
}

#[test]
fn a_uniform_list_builds_when_the_rows_it_holds_no_longer_cover_the_pane() {
    let (mut cx, _) = opened::<Scrolled>();
    let row = f32::from(design::size::ROW.to_pixels(cx.rem_size()));
    cx.simulate_resize(500., 20. * row);
    cx.simulate_range("rows", 100..120);
    let renders = cx.renders();
    for rows in 21..(20 + crate::list::MARGIN_ROWS) {
        cx.simulate_resize(500., rows as f32 * row);
    }
    assert_eq!(
        cx.renders(),
        renders,
        "the rows past the pane already cover it"
    );
    let shows = 20 + 2 * crate::list::MARGIN_ROWS;
    cx.simulate_resize(500., shows as f32 * row);
    assert_eq!(cx.renders(), renders + 1);
    let (_, rows, _) = uniform_rows(&cx);
    assert_eq!(missing(&rows, 100..100 + shows as u32), [0u32; 0]);
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    noted: usize,
}

impl View for Kept {
    const NAME: &'static str = "Kept";
}

impl Render for Kept {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let class = memo("class", (), |_, app: &mut App| {
            let wide = app.measure(|size| size.width >= px(COMPACT));
            let words = if wide { "wide" } else { "narrow" };
            div().id("class").child(words)
        });
        let rows = memo("rows", (), |_, _| div().id("rows").child("rows"));
        let tall = cx.measure(|size| size.height >= px(TALL));
        let noted = format!("noted {} tall {tall}", self.noted);
        div().child(class).child(rows).child(noted)
    }
}

#[test]
fn a_memo_stands_while_what_it_measured_stands() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(500., TALL);
    let view = cx.open::<Kept>();
    cx.memo_checks(false);
    cx.simulate_resize(510., TALL - 10.);
    assert_eq!(cx.memos_lowered(), [""; 0], "the height is not theirs");
    assert_eq!(cx.memos_kept(), ["class", "rows"]);
    let renders = cx.renders();
    cx.update(&view, |view, _, cx| {
        view.noted += 1;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.renders(), renders + 1);
    cx.simulate_resize(900., TALL - 10.);
    assert_eq!(
        cx.renders(),
        renders + 2,
        "a kept memo's answer is its frame's"
    );
    assert_eq!(cx.memos_lowered(), ["class"]);
    assert_eq!(cx.memos_kept(), [""; 0], "no other is so much as reached");
    assert!(cx.has_text("wide"));
}

#[derive(Default, Serialize, Deserialize)]
struct Split {
    wanted: f32,
    noted: usize,
    folded: bool,
}

const LEAST: f32 = 200.;
const KEEPS: f32 = 300.;

impl Split {
    fn list(&self) -> SidePane {
        SidePane::before(LEAST, KEEPS).wants(self.wanted)
    }
}

impl View for Split {
    const NAME: &'static str = "Split";
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self {
            wanted: 400.,
            ..Self::default()
        }
    }
}

impl Render for Split {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = self.list();
        let docks = cx.measure(move |size| list.docks(size.width));
        if !docks {
            return div().child("the list alone");
        }
        let read = (self.folded, self.wanted.to_bits());
        let held = cx.memo("held", read, |view, _, cx| {
            let line = design::divider(
                "split",
                "Resize the list",
                |view: &Self, size| view.list().held(size),
                &Theme::light(),
                cx,
                |view, width| view.wanted = width,
            );
            div().id("held").when(!view.folded, |held| held.child(line))
        });
        div()
            .child(self.list().pane(div().id("list")))
            .child(held)
            .child(
                self.list()
                    .rest(div())
                    .child(format!("noted {}", self.noted)),
            )
    }
}

fn hold(cx: &TestAppContext) -> (f32, f32, f32) {
    let hold = cx.hold("split").expect("the line and the pane it holds");
    (hold.size, hold.min, hold.max)
}

#[test]
fn a_pane_beside_another_is_held_to_the_new_size_with_nothing_built() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(900., TALL);
    let view = cx.open::<Split>();
    assert_eq!(hold(&cx), (400., LEAST, 600.));
    let renders = cx.renders();
    cx.simulate_resize(1000., TALL);
    assert_eq!(hold(&cx), (400., LEAST, 700.));
    cx.simulate_resize(650., TALL);
    assert_eq!(hold(&cx), (350., LEAST, 350.), "squeezed by its neighbour");
    assert_eq!(cx.renders(), renders);

    cx.update(&view, |view, _, cx| {
        view.noted += 1;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(hold(&cx), (350., LEAST, 350.), "kept as it was last sent");
    cx.simulate_drag("split", -50., 0.);
    view.read(|view| assert_eq!(view.wanted, 300.));
    cx.simulate_drag("split", 900., 0.);
    view.read(|view| assert_eq!(view.wanted, 350.));
    cx.simulate_resize(499., TALL);
    assert!(cx.has_text("the list alone"));
}

#[derive(Default, Serialize, Deserialize)]
struct Capped {
    noted: usize,
}

impl View for Capped {
    const NAME: &'static str = "Capped";
}

impl Render for Capped {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let words = div().id("words").child("words");
        let words = fitted(words, |size, style| style.w(size.width * 0.5)).p(px(4.));
        let card = div().id("card").overflow_y_scroll().child(words);
        let card = fitted(card, |size, style| style.max_h(size.height * 0.5));
        let rows = fitted(
            uniform_list(
                "rows",
                3,
                cx.processor(|_, range: Range<usize>, _, _| {
                    range
                        .map(|row| div().id(row).child("row"))
                        .collect::<Vec<_>>()
                }),
            ),
            |size, style| style.max_h(size.height * 0.25),
        );
        div()
            .child(card)
            .child(rows)
            .child(format!("noted {}", self.noted))
    }
}

fn capped(cx: &TestAppContext) -> [Option<gpui::Length>; 3] {
    [
        cx.style("words").size.width,
        cx.style("card").max_size.height,
        cx.style("rows").max_size.height,
    ]
}

#[test]
fn a_style_fitted_to_the_pane_follows_it_with_nothing_built() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(500., 600.);
    let view = cx.open::<Capped>();
    let at = |width: f32, height: f32| -> [Option<gpui::Length>; 3] {
        [width * 0.5, height * 0.5, height * 0.25].map(|length| Some(px(length).into()))
    };
    assert_eq!(capped(&cx), at(500., 600.));
    let renders = cx.renders();
    cx.simulate_resize(500., 400.);
    assert_eq!(capped(&cx), at(500., 400.));
    cx.simulate_resize(800., 700.);
    assert_eq!(capped(&cx), at(800., 700.), "one inside another as well");
    assert_eq!(cx.renders(), renders);
    assert_eq!(
        cx.style("words").padding.left,
        Some(px(4.).into()),
        "the rest of the style stands"
    );
    cx.update(&view, |view, _, cx| {
        view.noted += 1;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(capped(&cx), at(800., 700.));
    cx.simulate_resize(500., 600.);
    assert_eq!(capped(&cx), at(500., 600.));
}

#[test]
fn a_kept_line_is_lowered_again_where_a_build_and_its_hold_meet() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(900., TALL);
    let view = cx.open::<Split>();
    cx.memo_checks(false);
    cx.update(&view, |view, _, cx| {
        view.noted += 1;
        cx.notify();
    });
    let rem = f32::from(cx.rem_size());
    cx.tick(vec![wire::Event::Viewport {
        width: 1000.,
        height: TALL,
        rem,
    }]);
    assert_eq!(cx.memos_lowered(), ["held"]);
    assert_eq!(hold(&cx), (400., LEAST, 700.));
}

#[derive(Default, Serialize, Deserialize)]
struct Tall;

impl View for Tall {
    const NAME: &'static str = "Tall";
}

impl Render for Tall {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let list = div().id("list").overflow_y_scroll().child("words");
        div().child(fitted(list, |size, style| style.max_h(size.height * 0.5)))
    }
}

#[test]
fn a_size_no_part_moves_at_is_not_looked_for_in_the_tree() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(500., 600.);
    cx.open::<Tall>();
    for width in 501..900 {
        cx.simulate_resize(width as f32, 600.);
    }
    assert_eq!(cx.looks(), 0, "the list goes by the height alone");
    cx.simulate_resize(900., 400.);
    assert_eq!(cx.looks(), 2, "the root and the list");
    assert_eq!(cx.style("list").max_size.height, Some(px(200.).into()));
    cx.simulate_resize(900., 600.);
    assert_eq!(cx.style("list").max_size.height, Some(px(300.).into()));
    assert_eq!(cx.renders(), 1);
}

#[test]
fn a_fitted_style_a_whole_frame_numbered_anew_follows_the_next_size() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(500., 600.);
    cx.open::<Tall>();
    cx.simulate_resize(500., 400.);
    cx.simulate_resync();
    assert_eq!(cx.style("list").max_size.height, Some(px(200.).into()));
    cx.simulate_resize(500., 500.);
    assert_eq!(cx.style("list").max_size.height, Some(px(250.).into()));
    assert_eq!(cx.looks(), 4);
}

#[derive(Default, Serialize, Deserialize)]
struct Long {
    rows: usize,
}

impl Long {
    fn list(&self) -> SidePane {
        SidePane::before(LEAST, KEEPS)
    }
}

impl View for Long {
    const NAME: &'static str = "Long";
}

impl Render for Long {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = (0..self.rows).map(|row| div().id(row).child(div().id("name").child("a name")));
        let line = design::divider(
            "split",
            "Resize the list",
            |view: &Self, size| view.list().held(size),
            &Theme::light(),
            cx,
            |_, _| {},
        );
        div()
            .id("page")
            .child(self.list().pane(div().id("list")).children(rows))
            .child(line)
    }
}

#[test]
fn a_part_that_moved_is_found_at_the_same_cost_however_long_the_list_beside_it() {
    let looked = |rows| {
        let mut cx = TestAppContext::new();
        cx.simulate_resize(900., TALL);
        let view = cx.open::<Long>();
        cx.update(&view, |view, _, cx| {
            view.rows = rows;
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(hold(&cx), (LEAST, LEAST, 600.));
        cx.simulate_resize(901., TALL);
        assert_eq!(hold(&cx), (LEAST, LEAST, 601.));
        cx.looks()
    };
    assert_eq!(looked(500), looked(1));
}
