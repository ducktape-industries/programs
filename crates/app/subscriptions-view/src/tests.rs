//! Now's screen against the fake network `newest_view::testing` keeps, with a program that says who
//! works: who stands above the rule and who under it, and what a hand, an end and a call move.
use std::cell::RefCell;
use std::rc::Rc;

use agents_trait::mock::{Agents, turned};
use agents_trait::{AskedIn, Now as Does, Stood, ToolKind, Work};
use messaging_trait::{Address, Principal, Resource};
use newest_view::testing::{
    ADA, BEN, CLO, COMPUTE, DOV, DOVS_THREAD, DOVS_THREAD_ANSWERED, Kept, READER, TALKS,
    a_busy_network, a_room, answered, did, posted, serve, who,
};
use subscriptions::Subscriptions;
use view::methods::{
    BlobSection, ChainHeads, Head, HostRoute, HostSession, HostShowing, HostTitle, LinkPlace,
    NamedQuery, Session, StoreGet,
};
use view::motion::Timing;
use view::prelude::Query as Asked;
use view::testing::{TestAppContext, drawn_px};
use view::wire::{Enter, Node};

use super::*;

mod waits;

const HAL: u64 = 77;
const MERGED: &str = "@ducktape-industries/forge/programs/change/9";
const KEPT_FILE: &str = "@ducktape-industries/files/home/dov/kept";
const THE_FILM: &str = "duck://testnet-0a1b2c3d/@ducktape-industries/task/12";

#[derive(Clone, Default)]
struct Net {
    kept: Kept,
    works: Rc<RefCell<Vec<Work>>>,
    now: Rc<RefCell<Vec<Does>>>,
}

impl Net {
    fn of(kept: Kept) -> Self {
        Self {
            kept,
            ..Self::default()
        }
    }

    fn begins(&self, work: Work) {
        self.works.borrow_mut().push(work);
    }

    fn ends(&self, conversation: u64) {
        let mut works = self.works.borrow_mut();
        works.retain(|work| work.conversation != conversation);
    }

    fn uses(&self, conversation: u64, latest: &str, kind: ToolKind, icon: Option<&str>) {
        let mut now = self.now.borrow_mut();
        now.retain(|now| now.conversation != conversation);
        let mut does = turned(conversation, 1, latest);
        let turn = does.turn.as_mut().expect("a turn that called a tool");
        turn.kind = Some(kind);
        turn.icon = icon.map(str::to_owned);
        now.push(does);
    }

    fn serve(&self, cx: &TestAppContext) {
        serve(cx, &self.kept);
        cx.host().handle::<Asked<notifications_trait::Asked>>(|_| {
            Ok(notifications_trait::Reply::Asks(Vec::new()))
        });
        self.serve_agents(cx);
    }

    fn serve_agents(&self, cx: &TestAppContext) {
        let net = self.clone();
        cx.host()
            .handle::<Asked<agents_trait::Asked>>(move |asked| {
                let agents = Agents {
                    works: net.works.borrow().clone(),
                    now: net.now.borrow().clone(),
                    ..Agents::default()
                };
                let answer = agents.answer(&asked);
                Ok(answer.unwrap_or_else(|| panic!("Now asked of the agents {asked:?}")))
            });
    }
}

fn work(conversation: u64, agent: u64, topic: &str) -> Work {
    Work {
        topic: Some(topic.into()),
        ..Work::of(agent, conversation)
    }
}

fn on_the_film(conversation: u64, agent: u64) -> Work {
    let task = Resource::new("ducktape-industries/task", "task", "12");
    Work {
        held_for: Some(Stood {
            at: Address::of(task),
            is_a_room: false,
        }),
        ..work(conversation, agent, "a note to itself")
    }
}

fn ada_at_three_things() -> Net {
    let net = Net::of(a_busy_network());
    net.begins(on_the_film(10, ADA));
    net.begins(work(11, ADA, "A calmer sidebar"));
    net.begins(work(12, ADA, "Faster lists"));
    net
}

const OF_TWO_LINES: &str = "A calmer sidebar that says which rooms wait for an answer";

fn ada_at_titles_of_one_line_and_two() -> Net {
    let net = Net::of(a_busy_network());
    net.begins(on_the_film(10, ADA));
    net.begins(work(11, ADA, OF_TWO_LINES));
    net.begins(work(12, ADA, "Faster lists"));
    net
}

const FIRST_OF_MANY: u64 = 100;

fn ada_at_many_things(count: u64) -> Net {
    let net = Net::of(a_busy_network());
    for conversation in FIRST_OF_MANY..FIRST_OF_MANY + count {
        net.begins(work(conversation, ADA, &format!("Thing {conversation}")));
    }
    net
}

fn at_rest_under(hal: Kept) -> Net {
    let net = Net::of(hal);
    net.begins(work(9, HAL, "Keeps the lights on"));
    net
}

fn opened(net: &Net) -> TestAppContext {
    let cx = TestAppContext::new();
    net.serve(&cx);
    shown(cx)
}

fn the_readers() -> Session {
    Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(READER),
        ..Session::default()
    }
}

fn shown(cx: TestAppContext) -> TestAppContext {
    let mut cx = folded(cx);
    cx.simulate_click("now-history");
    cx.run_until_parked();
    cx
}

fn folded(mut cx: TestAppContext) -> TestAppContext {
    let session = cx.host().stream::<HostSession>();
    cx.open::<Now>();
    cx.simulate_resize(862., 800.);
    session.send(the_readers());
    cx.run_until_parked();
    cx
}

#[test]
fn now_lends_the_middle_to_whoever_keeps_tasks_and_folds_recent_activity_below() {
    for (width, touch) in [(970., false), (330., false), (390., true)] {
        let cx = TestAppContext::new();
        ada_at_three_things().serve(&cx);
        cx.host().fills(tasks_trait::NAME, Some("acme/chores"));
        let mut cx = folded(cx);
        cx.simulate_touch(touch);
        cx.simulate_resize(width, 792.);
        cx.run_until_parked();
        let Node::Embed {
            link,
            body,
            fits,
            shares_layer,
            flows,
            ..
        } = cx.node("now-tasks")
        else {
            panic!("the tasks root owns its lines")
        };
        assert_eq!(link, "duck://testnet-0a1b2c3d/@acme/chores");
        assert!(*body && *fits && *shares_layer && !*flows);
        assert_eq!(rows(&cx), [vec![ADA], vec![]]);
        let keys = line_keys(cx.node("now-lines"));
        let at = |id: &str| keys.iter().position(|key| *key == id).unwrap();
        assert!(at(&format!("now-{ADA}")) < at("now-panel"));
        assert!(at("now-panel") < at("now-history"));
        cx.simulate_click("now-history");
        cx.run_until_parked();
        assert_eq!(at_rest(&cx), [READER, BEN, CLO]);
        cx.simulate_click("now-history");
        cx.run_until_parked();
        assert!(at_rest(&cx).is_empty());
    }
}

fn measure_history(cx: &mut TestAppContext, resize: usize, width: f32, height: f32, through: f32) {
    cx.simulate_resize(width, height);
    cx.run_until_parked();
    cx.simulate_bounds("now-history-pane", (52., 97.), (width, height));
    cx.run_until_parked();
    let top = format!("now-through-heading-{resize}");
    cx.simulate_bounds(&top, (52., 97.), (width, through));
    cx.run_until_parked();
}

#[test]
fn the_room_below_the_heading_opens_history_only_at_opening_and_on_resize() {
    for (width, touch) in [(970., false), (360., false), (390., true)] {
        let net = ada_at_three_things();
        let cx = TestAppContext::new();
        net.serve(&cx);
        let mut cx = folded(cx);
        cx.simulate_touch(touch);
        measure_history(&mut cx, 1, width, 820., 730.);
        assert!(at_rest(&cx).is_empty());
        measure_history(&mut cx, 2, width + 1., 820., 420.);
        assert_eq!(at_rest(&cx), [READER, BEN, CLO]);
        assert_eq!(cx.interactivity("now-history").aria.expanded, Some(true));
        net.begins(work(40, BEN, "a new job"));
        work_moves(&mut cx);
        assert_eq!(at_rest(&cx), [READER, CLO]);
        assert!(cx.find("now-through-heading-2").is_none());
        measure_history(&mut cx, 3, width + 1., 450., 700.);
        assert!(at_rest(&cx).is_empty());
        cx.simulate_click("now-history");
        cx.run_until_parked();
        cx.simulate_resize(width, 300.);
        cx.run_until_parked();
        assert_eq!(at_rest(&cx), [READER, CLO]);
        assert!(cx.find("now-history-pane").is_none());
    }
}

#[test]
fn room_follows_the_fitted_tasks_frame_until_the_reader_scrolls() {
    let cx = TestAppContext::new();
    ada_at_three_things().serve(&cx);
    cx.host().fills(tasks_trait::NAME, Some("acme/chores"));
    let mut cx = folded(cx);
    assert!(cx.find("now-tasks").is_some());
    measure_history(&mut cx, 1, 862., 800., 340.);
    assert!(!at_rest(&cx).is_empty());
    cx.simulate_bounds("now-through-heading-1", (52., 97.), (862., 760.));
    cx.run_until_parked();
    assert!(at_rest(&cx).is_empty());
    cx.simulate_bounds("now-through-heading-1", (52., 97.), (862., 380.));
    cx.run_until_parked();
    assert!(!at_rest(&cx).is_empty());
    cx.simulate_resize(862., 300.);
    cx.run_until_parked();
    cx.simulate_bounds("now-history-pane", (52., 97.), (862., 300.));
    cx.run_until_parked();
    cx.simulate_bounds("now-lines-at-2", (52., -303.), (862., 740.));
    cx.run_until_parked();
    assert!(cx.find("now-through-heading-2").is_none());
    assert!(cx.find("now-lines-at-2").is_none());
    assert!(!at_rest(&cx).is_empty());
    measure_history(&mut cx, 3, 862., 305., 380.);
    assert!(at_rest(&cx).is_empty());
}

#[test]
fn a_manual_fold_survives_a_slim_pane_and_reopening_but_automatic_room_does_not() {
    let net = ada_at_three_things();
    let cx = TestAppContext::new();
    net.serve(&cx);
    let mut cx = folded(cx);
    measure_history(&mut cx, 1, 862., 800., 310.);
    assert!(!at_rest(&cx).is_empty());
    let automatic = cx.snapshot().unwrap();
    cx.simulate_click("now-history");
    cx.run_until_parked();
    cx.simulate_resize(275., 800.);
    cx.run_until_parked();
    assert_eq!(cx.interactivity("now-history").aria.expanded, Some(false));
    assert!(at_rest(&cx).is_empty());
    let closed = cx.snapshot().unwrap();
    for (snapshot, follows) in [(automatic, true), (closed, false)] {
        let mut again = TestAppContext::new();
        net.serve(&again);
        again.simulate_resize(862., 800.);
        again.restore::<Now>(&snapshot).unwrap();
        again.run_until_parked();
        assert_eq!(again.find("now-history-pane").is_some(), follows);
        assert!(at_rest(&again).is_empty());
    }
}

#[test]
fn no_tasks_program_leaves_work_and_history_and_no_history_failure_hides_tasks() {
    for program in [None, Some("acme/chores")] {
        let cx = TestAppContext::new();
        ada_at_three_things().serve(&cx);
        cx.host().fills(tasks_trait::NAME, program);
        cx.host()
            .refuse::<Asked<subscriptions_trait::Asked>>("busy", "not at the moment");
        let cx = shown(cx);
        assert_eq!(cx.find("now-tasks").is_some(), program.is_some());
        assert!(cx.find("now-retry").is_some());
        assert_eq!(rows(&cx)[0], [ADA]);
    }
}

#[test]
fn agents_finishing_and_starting_do_not_move_the_tasks_under_a_hand() {
    let cx = TestAppContext::new();
    let net = ada_at_three_things();
    net.serve(&cx);
    cx.host().fills(tasks_trait::NAME, Some("acme/chores"));
    let mut cx = folded(cx);
    cx.simulate_hover("now-panel", true);
    cx.simulate_mouse_down("now-panel", MouseDownEvent::default());
    cx.simulate_hover("now-panel", false);
    for ended in [10, 11, 12] {
        net.ends(ended);
    }
    net.begins(work(91, HAL, "A new room"));
    work_moves(&mut cx);
    assert_eq!(rows(&cx)[0], [ADA]);
    assert!(cx.find("now-hand-11").is_some());
    cx.simulate_press_cancel("now-panel");
    cx.run_until_parked();
    assert_eq!(rows(&cx)[0], [HAL]);
}

#[test]
fn slimming_away_the_only_panel_releases_the_work_held_under_the_pointer() {
    let cx = TestAppContext::new();
    let net = ada_at_three_things();
    net.serve(&cx);
    cx.host().fills(tasks_trait::NAME, Some("acme/chores"));
    let mut cx = folded(cx);
    assert!(cx.find("now-tasks").is_some());
    assert!(cx.find("waits").is_none());
    cx.simulate_hover("now-panel", true);
    cx.run_until_parked();
    net.begins(work(91, HAL, "A new room"));
    work_moves(&mut cx);
    assert_eq!(rows(&cx)[0], [ADA]);
    cx.simulate_resize(275., 800.);
    cx.run_until_parked();
    assert!(cx.find("now-panel").is_none());
    assert!(cx.find("now-card-91").is_some());
}

fn on_a_phone(net: &Net) -> TestAppContext {
    let mut cx = opened(net);
    cx.simulate_touch(true);
    cx.simulate_resize(402., 874.);
    cx.run_until_parked();
    cx
}

fn laid(cx: &mut TestAppContext, lines_of_the_title: u8) {
    let tall = 24. * f32::from(lines_of_the_title);
    cx.simulate_bounds(&format!("now-title-{ADA}-room"), (76., 40.), (310., tall));
    let strip = format!("now-strip-{ADA}-places");
    cx.simulate_bounds(&strip, (76., 54. + tall), (90., 32.));
    cx.run_until_parked();
}

fn across_and_down(x: f32, y: f32) -> view::Point<Pixels> {
    view::Point { x: px(x), y: px(y) }
}

fn a_finger(cx: &mut TestAppContext, touch_phase: view::TouchPhase, by: f32) {
    let finger = ScrollEvent {
        position: across_and_down(80., 100.),
        delta: view::ScrollDelta::Pixels(across_and_down(by, 0.)),
        touch_phase,
        source: view::ScrollSource::Touch,
        ..Default::default()
    };
    cx.simulate_scroll_wheel(&format!("now-strip-{ADA}"), finger);
    cx.run_until_parked();
}

fn at(cx: &mut TestAppContext, seconds: u64) {
    cx.host().stream::<ChainHeads>().send(Head {
        height: seconds,
        time: 1_000 * seconds,
        id: [0; 32],
    });
    cx.run_until_parked();
}

#[test]
fn a_step_of_one_agents_work_and_a_hand_on_its_cards_draw_its_row_alone() {
    let net = ada_at_three_things();
    net.begins(work(20, DOV, "A quieter night"));
    let mut cx = opened(&net);
    cx.drawn_until_parked();
    let of_ada = [format!("now-{ADA}")];
    net.uses(10, "reading code", ToolKind::Looks, None);
    cx.host().stand::<agents_trait::Asked>().moved();
    let drawn: Vec<String> = cx.drawn_until_parked().into_iter().collect();
    assert_eq!(drawn, of_ada, "{:?}", cx.memos_lowered_for());
    cx.simulate_click("now-hand-11");
    assert_eq!(cx.memos_lowered(), of_ada, "{:?}", cx.memos_lowered_for());
    assert!(cx.drawn_until_parked().is_empty());
}

fn work_moves(cx: &mut TestAppContext) {
    cx.host().stand::<agents_trait::Asked>().moved();
    cx.run_until_parked();
}

fn hear(cx: &mut TestAppContext, net: &Net, newest: subscriptions_trait::Newest) {
    net.kept.borrow_mut().retain(|held| held.by != newest.by);
    net.kept.borrow_mut().push(newest);
    cx.host().stand::<Subscriptions>().moved();
    cx.run_until_parked();
}

fn line_keys(lines: &Node) -> Vec<&str> {
    let (top, rest) = lines.children().split_first().unwrap();
    top.children()
        .iter()
        .chain(rest)
        .filter_map(|row| row.key())
        .collect()
}

fn rows(cx: &TestAppContext) -> [Vec<u64>; 2] {
    let Some(lines) = cx.find("now-lines") else {
        return [Vec::new(), Vec::new()];
    };
    let keys = line_keys(lines);
    let split = keys.iter().position(|key| *key == "now-rule");
    let (above, under) = keys.split_at(split.unwrap_or(0));
    let accounts = |keys: &[&str]| {
        let named = keys.iter().filter_map(|key| key.strip_prefix("now-"));
        named.filter_map(|account| account.parse().ok()).collect()
    };
    [accounts(above), accounts(under)]
}

fn at_rest(cx: &TestAppContext) -> Vec<u64> {
    let [_, at_rest] = rows(cx);
    at_rest
}

fn texts_in(cx: &TestAppContext, key: &str) -> Vec<String> {
    let mut nodes = vec![cx.node(key)];
    let mut said = Vec::new();
    while let Some(node) = nodes.pop() {
        said.extend(node.text().map(str::to_owned));
        nodes.extend(node.children().iter().rev());
    }
    said.retain(|words| !words.is_empty());
    said
}

fn says(cx: &TestAppContext, account: u64) -> Vec<String> {
    texts_in(cx, &format!("now-{account}"))
}

fn told(cx: &TestAppContext, key: &str) -> String {
    let aria = cx.interactivity(key).aria.clone();
    aria.description
        .map(|description| description.to_string())
        .unwrap_or_default()
}

fn label(cx: &TestAppContext, key: &str) -> String {
    let aria = cx.interactivity(key).aria.clone();
    aria.label
        .map(|label| label.to_string())
        .unwrap_or_default()
}

fn title_of_the_picked(cx: &TestAppContext, agent: u64) -> String {
    label(cx, &format!("now-title-{agent}"))
}

fn title_over_the_cards(cx: &TestAppContext) -> Vec<String> {
    texts_in(cx, &format!("now-title-{ADA}"))
}

#[test]
fn a_pane_as_thin_as_the_sidebar_has_one_line_per_job_then_agents_then_people() {
    assert_eq!(Now::MIN_WINDOW_WIDTH, design::rem(200.));
    let net = ada_at_three_things();
    net.uses(10, "running a build", ToolKind::Runs, None);
    let cx = TestAppContext::new();
    net.serve(&cx);
    cx.host().fills(tasks_trait::NAME, Some("acme/chores"));
    let mut cx = folded(cx);
    for width in [200., 240., 275., 319., 320., 400., 559., 560., 320., 275.] {
        cx.simulate_resize(width, 800.);
        cx.run_until_parked();
        let cards = width >= 320.;
        let reaches_under_the_bar = cx.style("now-lines").margin.right.is_some();
        assert_eq!(reaches_under_the_bar, cards, "at {width}");
        for id in ["now-tasks", "now-history", "now-hand-11"] {
            assert_eq!(cx.find(id).is_some(), cards, "{id} at {width}");
        }
        if cards {
            assert_eq!(rows(&cx), [vec![ADA], vec![]]);
        } else {
            assert_eq!(rows(&cx), [vec![ADA], vec![BEN, READER, CLO]]);
            for (job, words, place) in [
                (10, "running a build", "Ship the film"),
                (11, "thinking", "A calmer sidebar"),
                (12, "thinking", "Faster lists"),
            ] {
                let line = texts_in(&cx, &format!("now-card-{job}"));
                assert!(
                    line.ends_with(&[words.to_owned(), place.to_owned()]),
                    "{line:?}"
                );
            }
            assert_eq!(
                told(&cx, &format!("now-{BEN}")),
                "Reviewed programs #7 · Faster lists · open"
            );
            assert!(says(&cx, BEN).contains(&"Forge".to_owned()));
        }
    }
    cx.simulate_click("now-card-10");
    cx.run_until_parked();
    cx.simulate_click(&format!("now-{CLO}"));
    cx.run_until_parked();
    assert_eq!(cx.host().visited(LinkPlace::Here), [THE_FILM, THE_FILM]);
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(cx.find("now-history").is_some());
    assert!(cx.find("now-tasks").is_some());
    assert!(cx.find("now-hand-11").is_some());
}

#[test]
fn words_and_the_room_stand_on_the_line_and_long_titles_keep_their_names() {
    let net = ada_at_titles_of_one_line_and_two();
    net.begins(Work {
        asked: Some(AskedIn {
            by: Principal::Account(READER),
            place: Stood {
                at: a_room(),
                is_a_room: true,
            },
            seq: 36,
        }),
        ..work(13, HAL, "a note to itself")
    });
    let mut cx = opened(&net);
    cx.simulate_resize(200., 800.);
    cx.run_until_parked();
    assert!(label(&cx, "now-card-11").contains(OF_TWO_LINES));
    let line = texts_in(&cx, "now-card-13");
    assert!(
        line.ends_with(&["said 36".to_owned(), "tf-alive".to_owned()]),
        "{line:?}"
    );
    cx.simulate_resize(560., 800.);
    cx.run_until_parked();
    assert_eq!(at_rest(&cx), [READER, BEN, CLO]);
}

#[test]
fn when_no_one_works_even_the_last_agent_has_a_line_in_large_letters() {
    let mut cx = opened(&Net::of(a_busy_network()));
    cx.simulate_resize(400., 800.);
    cx.simulate_rem_size(13. * 53. / 17.);
    cx.run_until_parked();
    assert_eq!(at_rest(&cx), [ADA, BEN, READER, CLO]);
    assert!(cx.find("now-asleep-said").is_none());
    cx.simulate_rem_size(13.);
    cx.run_until_parked();
    assert!(cx.find("now-asleep-said").is_some());
    assert_eq!(at_rest(&cx), [READER, CLO]);
}

#[test]
fn a_narrow_window_still_sets_the_running_work_in_body_not_the_phones_title() {
    for (touch, width, role) in [
        (false, 862., design::POINTER.body),
        (false, 402., design::POINTER.body),
        (true, 402., design::TOUCH.title),
    ] {
        let mut cx = opened(&ada_at_titles_of_one_line_and_two());
        cx.simulate_touch(touch);
        cx.simulate_resize(width, 874.);
        cx.run_until_parked();
        let mut nodes = vec![cx.node(&format!("now-title-{ADA}"))];
        let mut found = false;
        while let Some(node) = nodes.pop() {
            nodes.extend(node.children());
            if node.children().iter().any(|child| child.text().is_some()) {
                let text = &cx.styles()[node.style().expect("the running words have a size")].text;
                assert_eq!(text.font_size, Some(role.size.into()));
                assert_eq!(text.line_height, role.line.map(Into::into));
                found = true;
            }
        }
        assert!(found, "no running words at {width}, touch={touch}");
    }
}

fn lines_and_height_the_title_is_kept_at(cx: &TestAppContext) -> (usize, f32) {
    let mut nodes = vec![cx.node(&format!("now-title-{ADA}"))];
    let (mut lines, mut tall) = (0, 0.);
    while let Some(node) = nodes.pop() {
        nodes.extend(node.children());
        let Some(style) = node.style().map(|id| &cx.styles()[id]) else {
            continue;
        };
        lines = lines.max(style.text.line_clamp.unwrap_or(0));
        if let Some(view::Length::Definite(height)) = style.size.height {
            tall = f32::max(tall, height.to_pixels(px(0.).into(), cx.rem_size()).into());
        }
    }
    (lines, tall)
}

const AS_TALL_AS_ITS_WORDS: (usize, f32) = (2, 0.);
const ONE_LINE: (usize, f32) = (1, 24.);

fn opens_and_shuts(cx: &TestAppContext, agent: u64, part: &str) -> (Option<Timing>, bool) {
    let part = held(cx.node(&format!("now-{agent}")), part).expect("drawn open and shut");
    let motion = part.interactivity().and_then(|own| own.motion.as_ref());
    let height = motion.and_then(|motion| motion.height.clone());
    (height, !part.children().is_empty())
}

fn slides_by(cx: &TestAppContext, key: &str) -> Option<Timing> {
    let moves = cx.interactivity(key).motion.clone()?.moves;
    moves.map(|moves| moves.timing)
}

fn comes_in(cx: &TestAppContext, account: u64) -> bool {
    let motion = cx.interactivity(&format!("now-{account}")).motion.clone();
    let motion = motion.expect("a row slides");
    assert!(motion.moves.is_some());
    motion.enter.is_some()
}

fn drawn_wide(cx: &TestAppContext, key: &str) -> f32 {
    let Some(view::Length::Definite(wide)) = cx.style(key).size.width else {
        panic!("{key} says how wide it is")
    };
    f32::from(wide.to_pixels(px(0.).into(), cx.rem_size()))
}

fn holds(cx: &TestAppContext, inside: &str, key: &str) -> bool {
    let mut nodes = vec![cx.node(inside)];
    while let Some(node) = nodes.pop() {
        let id = format!("{:?}", node.identity());
        if id.contains(key) {
            return true;
        }
        nodes.extend(node.children());
    }
    false
}

fn held<'a>(node: &'a Node, part: &str) -> Option<&'a Node> {
    let is_it = format!("{:?}", node.identity()).contains(part);
    let within = || node.children().iter().find_map(|child| held(child, part));
    is_it.then_some(node).or_else(within)
}

fn enters(node: &Node) -> Enter {
    let motion = node.interactivity().and_then(|own| own.motion.as_ref());
    let enter = motion.and_then(|motion| motion.enter.clone());
    enter.expect("it comes in by a motion")
}

fn assert_drawn_within_its_row(cx: &TestAppContext, account: u64) {
    let in_px = |length: Option<view::Length>| drawn_px(length).unwrap_or(0.);
    let look = |node: &Node| &cx.styles()[node.style().expect("a look")];
    let row = cx.node(&format!("now-{account}"));
    let edge = in_px(look(row).padding.top.map(view::Length::Definite));
    let room = held(row, "room").expect("its row keeps room for the face");
    let keeps = enters(room);
    let kept = &cx.styles()[keeps.pose.style.expect("the room it keeps")];
    let row_ends = 2. * edge + in_px(kept.min_size.height) + in_px(kept.margin.bottom);
    let over = in_px(look(room).padding.top.map(view::Length::Definite));
    let face = held(row, "finished").expect("a face that finishes");
    let shrinks = enters(face);
    let side = in_px(look(face).size.height);
    let grown = shrinks.pose.scale.expect("as large as at work");
    let [_, down] = shrinks.pose.translate.expect("where it was at work");
    let reaches = |rim: design::Rim| f32::from(rim.reaches_past_the_face());
    let (line, mark) = (
        reaches(design::Rim::Runs),
        reaches(design::Rim::Finished(1)),
    );
    for left in [1., 0.75, 0.5, 0.25, 0.] {
        let middle = edge + over + side / 2. + down * left;
        let half = |reaches: f32| (side / 2. + reaches) * (1. + (grown - 1.) * left);
        let [starts, ends] = [middle - half(line), middle + half(mark)];
        assert!(
            starts >= 0.,
            "{account} stands over the row above: {starts}"
        );
        assert!(ends <= row_ends + 0.01, "{account}: {ends} of {row_ends}");
    }
    let small_after = shrinks.timing.delay_ms + shrinks.timing.duration_ms;
    assert!(keeps.timing.delay_ms >= small_after, "it is small first");
}

fn reads(cx: &TestAppContext) -> usize {
    cx.host()
        .requests::<Asked<subscriptions_trait::Asked>>()
        .len()
}

#[test]
fn who_works_stands_above_the_rule_with_what_they_are_at_and_everyone_else_under_it() {
    let net = ada_at_three_things();
    net.kept
        .borrow_mut()
        .push(did(6, COMPUTE, MERGED, "merged"));
    net.uses(10, "running a build", ToolKind::Runs, None);
    net.begins(Work {
        asked: Some(AskedIn {
            by: Principal::Account(READER),
            place: Stood {
                at: a_room(),
                is_a_room: true,
            },
            seq: 36,
        }),
        ..work(13, HAL, "a note to itself")
    });
    let mut cx = opened(&net);
    at(&mut cx, 65);
    assert_eq!(
        rows(&cx),
        [vec![ADA, HAL], vec![READER, BEN, CLO]],
        "nothing a program did by itself, nor what its program names to no one ({DOV})"
    );
    assert_eq!(title_of_the_picked(&cx, ADA), "Ship the film");
    assert_eq!(
        texts_in(&cx, &format!("now-count-{ADA}")),
        ["3 things at once"]
    );
    assert_eq!(
        texts_in(&cx, &format!("now-doing-{ADA}")),
        ["running a build"]
    );
    assert_eq!(title_of_the_picked(&cx, HAL), "“said 36”");
    assert!(says(&cx, HAL).contains(&"account 7 asked in tf-alive".to_owned()));
    assert!(cx.find(&format!("now-count-{HAL}")).is_none());
    assert_eq!(texts_in(&cx, &format!("now-doing-{HAL}")), ["thinking"]);
    let theirs = |account: u64, place: &str, words: &str| {
        [format!("account {account}").as_str(), place, "1m", words].map(str::to_owned)
    };
    assert_eq!(
        says(&cx, READER),
        theirs(READER, "Tasks", "Done: Ship the film")
    );
    let reviewed = "Reviewed programs #7 · Faster lists · open";
    assert_eq!(says(&cx, BEN), theirs(BEN, "Forge", reviewed));
}

#[test]
fn a_hand_picks_a_thing_and_a_press_on_the_picked_one_or_its_title_opens_it() {
    let net = ada_at_three_things();
    let mut cx = opened(&net);
    cx.simulate_click("now-hand-11");
    cx.run_until_parked();
    assert_eq!(title_of_the_picked(&cx, ADA), "A calmer sidebar");
    assert!(cx.host().visited(LinkPlace::Here).is_empty());

    let strip = format!("now-strip-{ADA}");
    cx.simulate_bounds(&format!("{strip}-places"), (0., 0.), (84., 32.));
    let over = |x: f32| MouseMoveEvent {
        position: view::Point {
            x: px(x),
            y: px(16.),
        },
        ..Default::default()
    };
    cx.simulate_mouse_move(&strip, over(70.));
    cx.simulate_hover(&strip, false);
    cx.run_until_parked();
    assert_eq!(
        title_of_the_picked(&cx, ADA),
        "Faster lists",
        "and it stays picked"
    );

    cx.simulate_click("now-hand-10");
    cx.simulate_click("now-hand-10");
    cx.simulate_click(&format!("now-title-{ADA}"));
    cx.simulate_click(&format!("now-under-{ADA}"));
    cx.run_until_parked();
    let opened = cx.host().visited(LinkPlace::Here);
    assert_eq!(opened, [THE_FILM, THE_FILM, THE_FILM]);
}

#[test]
fn the_cards_stand_right_under_a_title_of_one_line_and_stay_there_under_a_finger() {
    let mut cx = on_a_phone(&ada_at_titles_of_one_line_and_two());
    let film = "Ship the film";
    assert_eq!(title_over_the_cards(&cx), [film, film]);
    let kept = lines_and_height_the_title_is_kept_at;
    assert_eq!(kept(&cx), AS_TALL_AS_ITS_WORDS);

    laid(&mut cx, 1);
    a_finger(&mut cx, view::TouchPhase::Started, 40.);
    assert_eq!(title_over_the_cards(&cx), [OF_TWO_LINES, film]);
    assert_eq!(kept(&cx), ONE_LINE);
    a_finger(&mut cx, view::TouchPhase::Moved, 30.);
    assert_eq!(title_over_the_cards(&cx), ["Faster lists", OF_TWO_LINES]);
    assert_eq!(kept(&cx), ONE_LINE);
    a_finger(&mut cx, view::TouchPhase::Moved, -30.);
    a_finger(&mut cx, view::TouchPhase::Ended, 0.);
    assert_eq!(
        title_over_the_cards(&cx),
        [OF_TWO_LINES, OF_TWO_LINES, "Faster lists"]
    );
    assert_eq!(kept(&cx), AS_TALL_AS_ITS_WORDS);

    laid(&mut cx, 2);
    a_finger(&mut cx, view::TouchPhase::Started, 70.);
    assert_eq!(title_of_the_picked(&cx, ADA), "Faster lists");
    assert_eq!(kept(&cx), (2, 48.), "a shorter one leaves them there too");
}

#[test]
fn the_title_stands_by_its_own_words_again_however_the_hand_leaves_the_cards() {
    let net = ada_at_titles_of_one_line_and_two();
    let held = || {
        let mut cx = on_a_phone(&net);
        laid(&mut cx, 1);
        a_finger(&mut cx, view::TouchPhase::Started, 40.);
        assert_eq!(lines_and_height_the_title_is_kept_at(&cx), ONE_LINE);
        cx
    };
    let is_free = |cx: &TestAppContext, how: &str| {
        let kept = lines_and_height_the_title_is_kept_at(cx);
        assert_eq!(kept, AS_TALL_AS_ITS_WORDS, "{how}");
    };
    let mut cx = held();
    a_finger(&mut cx, view::TouchPhase::Cancelled, 0.);
    is_free(&cx, "the finger was called off");

    let mut cx = held();
    for _ in 0..2 {
        cx.simulate_click(&format!("now-count-{ADA}"));
        cx.run_until_parked();
    }
    is_free(&cx, "the cards were laid out and gathered");

    let mut cx = held();
    for ended in [10, 12] {
        net.ends(ended);
    }
    work_moves(&mut cx);
    net.begins(work(13, ADA, "Joined last"));
    work_moves(&mut cx);
    assert_eq!(title_of_the_picked(&cx, ADA), OF_TWO_LINES);
    is_free(&cx, "the cards went from under it");
}

#[test]
fn a_pointer_over_the_cards_of_a_narrow_pane_keeps_the_title_until_it_leaves_or_the_pane_widens() {
    let mut cx = opened(&ada_at_titles_of_one_line_and_two());
    let strip = format!("now-strip-{ADA}");
    let comes = |cx: &mut TestAppContext| {
        cx.simulate_resize(500., 800.);
        cx.run_until_parked();
        laid(cx, 1);
        let over = MouseMoveEvent {
            position: across_and_down(120., 80.),
            ..Default::default()
        };
        cx.simulate_mouse_move(&strip, over);
        cx.run_until_parked();
        assert_eq!(title_of_the_picked(cx, ADA), OF_TWO_LINES);
        assert_eq!(lines_and_height_the_title_is_kept_at(cx), ONE_LINE);
    };
    comes(&mut cx);
    cx.simulate_hover(&strip, false);
    cx.run_until_parked();
    let kept = lines_and_height_the_title_is_kept_at;
    assert_eq!(kept(&cx), AS_TALL_AS_ITS_WORDS);

    cx.simulate_click("now-hand-10");
    comes(&mut cx);
    cx.simulate_resize(862., 800.);
    cx.run_until_parked();
    assert_eq!(
        title_over_the_cards(&cx)[..3],
        ["Ship the film", OF_TWO_LINES, "Faster lists"],
        "beside the cards it has the room of the longest"
    );
    cx.simulate_resize(500., 800.);
    cx.run_until_parked();
    assert_eq!(kept(&cx), AS_TALL_AS_ITS_WORDS);
}

#[test]
fn the_cards_go_with_the_title_over_them_as_a_press_makes_it_taller() {
    let net = ada_at_titles_of_one_line_and_two();
    let mut cx = on_a_phone(&net);
    for picked in [10, 11] {
        cx.simulate_click(&format!("now-hand-{picked}"));
        assert_eq!(
            opens_and_shuts(&cx, ADA, "picked"),
            (Some(design::FOLD), true)
        );
        let title = held(cx.node(&format!("now-{ADA}")), "title").expect("a title");
        assert!(held(title, "now-strip").is_some(), "they stand under it");
    }
}

#[test]
fn a_card_goes_between_a_row_of_cards_and_standing_alone() {
    for is_a_phone in [false, true] {
        let net = Net::of(a_busy_network());
        net.begins(work(9, HAL, "Counts the stars"));
        let mut cx = match is_a_phone {
            true => on_a_phone(&net),
            false => opened(&net),
        };
        net.begins(work(10, HAL, "Keeps the lights on"));
        work_moves(&mut cx);
        assert!(cx.find(&format!("now-strip-{HAL}")).is_some());
        net.ends(9);
        work_moves(&mut cx);
        assert!(cx.find(&format!("now-strip-{HAL}")).is_none());
    }
}

#[test]
fn the_only_card_of_an_agent_is_named_and_a_press_on_it_opens_its_thing() {
    let net = Net::of(a_busy_network());
    net.begins(on_the_film(9, HAL));
    let mut cx = opened(&net);
    assert_eq!(label(&cx, "now-card-9"), "Ship the film: thinking");
    cx.simulate_click("now-card-9");
    cx.run_until_parked();
    assert_eq!(cx.host().visited(LinkPlace::Here), [THE_FILM]);
}

#[test]
fn a_press_on_the_face_or_the_name_of_who_works_opens_the_agent() {
    let ada = format!("duck://testnet-0a1b2c3d/identity/{ADA}");
    for part in ["face", "name"] {
        for mut cx in [
            opened(&ada_at_three_things()),
            on_a_phone(&ada_at_three_things()),
        ] {
            let part = format!("now-{part}-{ADA}");
            let carried = cx.interactivity(&part).resource.as_deref();
            assert_eq!(carried, Some(ada.as_str()), "{part}");
            cx.simulate_click(&part);
            cx.run_until_parked();
            assert_eq!(cx.host().visited(LinkPlace::Here), [ada.as_str()], "{part}");
        }
    }
}

#[test]
fn an_agent_opens_on_the_screen_of_whoever_keeps_the_accounts_here() {
    let cx = TestAppContext::new();
    ada_at_three_things().serve(&cx);
    cx.host().fills(abi::role::IDENTITY, Some("acme/people"));
    let cx = shown(cx);
    let face = format!("now-face-{ADA}");
    let there = format!("duck://testnet-0a1b2c3d/@acme/people/{ADA}");
    let carried = cx.interactivity(&face).resource.as_deref();
    assert_eq!(carried, Some(there.as_str()));
}

#[test]
fn a_title_that_opens_its_thing_says_so_under_a_pointer_as_a_line_does() {
    let cx = opened(&ada_at_three_things());
    let title = format!("now-title-{ADA}");
    assert!(cx.interactivity(&title).on_click.is_some());
    assert!(cx.interactivity(&title).hover.is_some());
}

#[test]
fn the_pick_stays_with_its_thing_and_goes_to_the_oldest_once_that_ends() {
    let net = ada_at_three_things();
    let mut cx = opened(&net);
    cx.simulate_click("now-hand-11");
    net.ends(10);
    net.begins(work(3, ADA, "Joined last"));
    work_moves(&mut cx);
    assert_eq!(title_of_the_picked(&cx, ADA), "A calmer sidebar");
    net.ends(11);
    work_moves(&mut cx);
    assert_eq!(title_of_the_picked(&cx, ADA), "Faster lists");
}

#[test]
fn a_press_on_the_count_lays_the_cards_out_and_another_gathers_them() {
    let net = ada_at_three_things();
    let mut cx = opened(&net);
    let count = format!("now-count-{ADA}");
    assert!(cx.find("now-line-10").is_none());
    cx.simulate_click(&count);
    assert!(cx.find(&format!("now-strip-{ADA}")).is_none());
    assert_eq!(label(&cx, "now-line-10"), "Ship the film: thinking");
    let closes_up = slides_by(&cx, "now-line-11");
    assert_eq!(closes_up, Some(design::CHANGE), "as a line over it ends");
    cx.simulate_click("now-line-10");
    cx.run_until_parked();
    assert_eq!(cx.host().visited(LinkPlace::Here), [THE_FILM]);
    cx.simulate_click(&count);
    assert!(cx.find("now-line-10").is_none());
    assert!(cx.find(&format!("now-strip-{ADA}")).is_some());
}

#[test]
fn the_lines_open_as_the_title_and_the_cards_shut_and_nothing_flies_from_one_to_the_other() {
    let net = ada_at_three_things();
    for (is_a_phone, gathered) in [(false, ["title", "cards"]), (true, ["title", "title"])] {
        let mut cx = match is_a_phone {
            true => on_a_phone(&net),
            false => opened(&net),
        };
        let goes = |cx: &TestAppContext| {
            let motion = cx.interactivity("now-card-11").motion.clone();
            motion.and_then(|motion| motion.moves).is_some()
        };
        for is_laid in [false, true, false] {
            for part in gathered {
                let shut = (Some(design::FOLD), !is_laid);
                assert_eq!(opens_and_shuts(&cx, ADA, part), shut, "{part}");
            }
            assert_eq!(
                opens_and_shuts(&cx, ADA, "lines"),
                (Some(design::FOLD), is_laid)
            );
            assert_eq!(goes(&cx), !is_laid, "a card in its line takes no name");
            cx.simulate_click(&format!("now-count-{ADA}"));
        }
    }
}

#[test]
fn however_many_things_an_agent_is_at_every_card_stays_in_the_room_and_the_picked_one_is_whole() {
    let a_phone = (true, 402., 310., 26.);
    let a_window = (false, 862., 407., 24.);
    for (count, (touch, width, room, card)) in [
        (5, a_phone),
        (11, a_phone),
        (49, a_phone),
        (49, a_window),
        (300, a_phone),
    ] {
        let mut cx = opened(&ada_at_many_things(count));
        cx.simulate_touch(touch);
        cx.simulate_resize(width, 874.);
        cx.run_until_parked();
        for picked in [1, count / 2, count - 1] {
            let hand = |place: u64| format!("now-hand-{}", FIRST_OF_MANY + place);
            cx.simulate_click(&hand(picked));
            cx.run_until_parked();
            let case = format!("{picked} of {count} in {width}");
            let thing = format!("Thing {}", FIRST_OF_MANY + picked);
            assert_eq!(title_of_the_picked(&cx, ADA), thing, "{case}");
            let apart = drawn_wide(&cx, &hand(picked)) - card;
            assert!((0. ..=4.01).contains(&apart), "{case}: {apart}");
            let across: f32 = (0..count).map(|place| drawn_wide(&cx, &hand(place))).sum();
            assert!(across - apart <= room + 0.1, "{case}: {across}");
            let has_icon =
                |place: u64| holds(&cx, &format!("now-card-{}", FIRST_OF_MANY + place), "tool");
            assert!(has_icon(picked) & has_icon(picked - 1), "{case}");
            let is_whole = drawn_wide(&cx, &hand(0)) >= 16. + apart;
            assert_eq!(has_icon(0), is_whole, "{case}");
        }
    }
}

#[test]
fn works_at_one_thing_share_its_line_and_one_alone_has_its_own() {
    let net = ada_at_three_things();
    net.begins(on_the_film(13, ADA));
    let mut cx = opened(&net);
    cx.simulate_click(&format!("now-count-{ADA}"));
    assert_eq!(texts_in(&cx, "now-line-10"), ["2", "Ship the film"]);
    assert_eq!(label(&cx, "now-line-10"), "Ship the film: 2 at once");
    for card in ["now-card-10", "now-card-13"] {
        assert!(holds(&cx, "now-line-10", card), "{card}");
    }
    assert!(cx.find("now-line-13").is_none());
    assert_eq!(label(&cx, "now-line-11"), "A calmer sidebar: thinking");
    cx.simulate_click("now-line-10");
    cx.run_until_parked();
    assert_eq!(cx.host().visited(LinkPlace::Here), [THE_FILM]);
    cx.simulate_click(&format!("now-count-{ADA}"));
    net.ends(10);
    work_moves(&mut cx);
    cx.simulate_click(&format!("now-count-{ADA}"));
    assert_eq!(label(&cx, "now-line-13"), "Ship the film: thinking");
}

#[test]
fn an_agent_that_ends_goes_down_as_its_rim_closes_and_one_called_goes_up() {
    let net = ada_at_three_things();
    net.begins(work(9, HAL, "Keeps the lights on"));
    let mut cx = opened(&net);
    let ada = format!("now-{ADA}");
    assert!(
        !holds(&cx, &ada, "called"),
        "she worked before the reader came"
    );
    for ended in [10, 11, 12] {
        net.ends(ended);
    }
    work_moves(&mut cx);
    assert_eq!(rows(&cx), [vec![HAL], vec![READER, ADA, BEN, CLO]]);
    assert!(holds(&cx, &ada, "finished"));
    for row in [ada.as_str(), "now-rule", "now-18"] {
        assert_eq!(slides_by(&cx, row), Some(design::CHANGE), "{row}");
    }
    assert!(!holds(&cx, "now-56", "finished"), "asleep all along");

    net.begins(work(14, ADA, "Called again"));
    work_moves(&mut cx);
    assert_eq!(rows(&cx), [vec![HAL, ADA], vec![READER, BEN, CLO]]);
    assert!(holds(&cx, &ada, "called"));
    assert!(!comes_in(&cx, ADA), "her row was there");
}

#[test]
fn a_face_that_finishes_is_drawn_within_its_row_until_it_is_small_whatever_moves_meanwhile() {
    for shown_on in [opened, on_a_phone] {
        let net = ada_at_three_things();
        net.begins(work(9, HAL, "Keeps the lights on"));
        net.begins(work(15, BEN, "Reads a change"));
        let mut cx = shown_on(&net);
        for ended in [10, 11, 12] {
            net.ends(ended);
        }
        work_moves(&mut cx);
        assert_eq!(rows(&cx), [vec![HAL, BEN], vec![READER, ADA, CLO]]);
        assert_drawn_within_its_row(&cx, ADA);
        net.ends(15);
        work_moves(&mut cx);
        hear(&mut cx, &net, posted(7, 300, 122));
        assert_eq!(rows(&cx), [vec![HAL], vec![300, READER, ADA, BEN, CLO]]);
        for finished in [ADA, BEN] {
            assert_drawn_within_its_row(&cx, finished);
        }
        for account in [300, READER, ADA, BEN, CLO] {
            let row = format!("now-{account}");
            assert_eq!(slides_by(&cx, &row), Some(design::CHANGE), "no row waits");
        }
        assert!(held(cx.node(&format!("now-{CLO}")), "room").is_none());
    }
}

#[test]
fn the_last_to_finish_joins_the_faces_asleep_once_the_list_made_room_and_its_rim_is_gone() {
    let net = ada_at_three_things();
    let mut cx = opened(&net);
    for ended in [10, 11, 12] {
        net.ends(ended);
    }
    work_moves(&mut cx);
    assert!(cx.has_text("Everyone is asleep"));
    let row = format!("now-{READER}");
    let made_room = slides_by(&cx, &row).expect("a row slides");
    let shows = enters(cx.node("now-everyone-asleep"));
    assert!(shows.joining, "it stands where a screen first shows it");
    assert!(shows.timing.delay_ms > 0);
    assert!(shows.timing.delay_ms + shows.timing.duration_ms > made_room.duration_ms);
    let hers = cx.node(&format!("now-asleep-{ADA}"));
    let ring = held(hers, "picked").expect("the picked one's ring");
    let rim = held(hers, "leaves").expect("the rim that closed");
    assert_eq!(enters(ring).timing, enters(rim).timing);
}

#[test]
fn nobody_at_work_shows_the_agents_asleep_in_a_row_and_people_under_it() {
    let net = Net::of(a_busy_network());
    let mut cx = opened(&net);
    assert!(cx.has_text("Everyone is asleep"), "{:?}", cx.texts());
    assert_eq!(at_rest(&cx), [READER, CLO]);
    let said = label(&cx, "now-asleep-said");
    assert!(said.starts_with("account 21, "), "{said}");
    assert_eq!(told(&cx, "now-asleep-said"), "said 121");
    cx.simulate_click(&format!("now-asleep-{BEN}"));
    cx.run_until_parked();
    assert_eq!(label(&cx, "now-asleep-said"), "account 56, Forge");
    let reviewed = "Reviewed programs #7 · Faster lists · open";
    assert_eq!(told(&cx, "now-asleep-said"), reviewed);

    cx.simulate_touch(true);
    cx.simulate_resize(180., 800.);
    cx.run_until_parked();
    assert_eq!(at_rest(&cx), [READER, CLO], "two fit across the width");
    cx.simulate_resize(120., 800.);
    cx.run_until_parked();
    assert_eq!(
        at_rest(&cx),
        [READER, BEN, CLO],
        "one that does not fit is not lost"
    );
}

type Identity = identity_role::Contract;

/// Whose an act is stays answered, as each line asks it of one account before it stands. The names and
/// faces the screen draws are asked together: held out, or refused with `refusal`.
fn names_wait(cx: &TestAppContext, refusal: Option<Error>) {
    let answer = move |query| match &query {
        identity_role::Query::Who { are } if are.len() > 1 => refusal.clone().map(Err),
        query => Some(Ok(who(query))),
    };
    cx.host().handle_or_hold::<Asked<Identity>>(answer);
}

/// Who is an agent comes with the names: drawn before them, the list stood first and was pushed down
/// as its agents went up into the row of those asleep.
#[test]
fn the_screen_first_stands_as_everyone_on_it_is_known() {
    let net = Net::of(a_busy_network());
    let cx = TestAppContext::new();
    net.serve(&cx);
    names_wait(&cx, None);
    let mut cx = shown(cx);
    assert!(cx.find("now-reading").is_some(), "{:?}", cx.texts());
    assert!(cx.is_reading("Reading what everyone does"));
    assert_eq!(rows(&cx), [Vec::<u64>::new(), Vec::new()]);
    net.serve(&cx);
    cx.host().answer_held::<Asked<Identity>>();
    cx.run_until_parked();
    assert!(!cx.is_reading("Reading what everyone does"));
    assert!(cx.has_text("Everyone is asleep"), "{:?}", cx.texts());
    assert_eq!(at_rest(&cx), [READER, CLO]);
}

#[test]
fn names_that_are_refused_leave_the_lines_to_be_read_without_them() {
    let cx = TestAppContext::new();
    Net::of(a_busy_network()).serve(&cx);
    names_wait(&cx, Some(Error::new("busy", "not at the moment")));
    let cx = shown(cx);
    assert_eq!(at_rest(&cx), [READER, ADA, BEN, CLO]);
    assert!(!waits_for_its_name(&cx, CLO));
}

fn waits_for_its_name(cx: &TestAppContext, account: u64) -> bool {
    fn is_unseen(cx: &TestAppContext, node: &Node) -> bool {
        let own = node
            .style()
            .is_some_and(|style| cx.styles()[style].opacity == Some(0.));
        own || node.children().iter().any(|child| is_unseen(cx, child))
    }
    is_unseen(cx, cx.node(&format!("now-{account}")))
}

#[test]
fn a_line_scrolled_to_says_who_at_once_or_waits_unseen_for_the_name() {
    let net = at_rest_under(Kept::default());
    let everyone = (1..=21).map(|n| did(n, 200 + n, MERGED, "merged"));
    net.kept.borrow_mut().extend(everyone);
    let mut cx = opened(&net);
    names_wait(&cx, None);
    cx.simulate_bounds("now-rest-20", (0., 560.), (800., 36.));
    cx.run_until_parked();
    assert_eq!(at_rest(&cx).len(), 21, "the lines read stay");
    let waits = |cx: &TestAppContext| [202, 201].map(|account| waits_for_its_name(cx, account));
    assert_eq!(waits(&cx), [false, true]);
    net.serve(&cx);
    cx.host().answer_held::<Asked<Identity>>();
    cx.run_until_parked();
    assert_eq!(waits(&cx), [false, false]);
}

#[test]
fn a_program_that_does_not_say_who_works_leaves_the_list_and_calls_nobody_asleep() {
    let net = Net::of(a_busy_network());
    let cx = TestAppContext::new();
    net.serve(&cx);
    cx.host()
        .refuse::<Asked<agents_trait::Asked>>("unknown_query", "no such query");
    let cx = shown(cx);
    assert!(!cx.has_text("Everyone is asleep"));
    assert_eq!(at_rest(&cx), [READER, ADA, BEN, CLO]);
}

#[test]
fn an_answer_under_ones_own_post_is_told_as_that_post_until_another_answers() {
    let net = at_rest_under(Kept::default());
    net.kept
        .borrow_mut()
        .push(answered(8, DOV, 205, Some(DOVS_THREAD)));
    let mut cx = opened(&net);
    assert!(says(&cx, DOV).contains(&format!("said {DOVS_THREAD}")));
    let opens = |cx: &mut TestAppContext| {
        cx.simulate_click(&format!("now-{DOV}"));
        cx.run_until_parked();
        cx.host().visited(LinkPlace::Here).pop()
    };
    let named = |root: u64, seq: u64| {
        let thread = Address::in_thread(a_room().resource, Some(root));
        view::talk::link_to("testnet#0a1b2c3d", TALKS, &thread, Some(seq))
    };
    assert_eq!(opens(&mut cx), named(DOVS_THREAD, DOVS_THREAD));
    hear(
        &mut cx,
        &net,
        answered(9, DOV, 215, Some(DOVS_THREAD_ANSWERED)),
    );
    assert!(says(&cx, DOV).contains(&"said 215".to_owned()));
    let its_thread = named(DOVS_THREAD_ANSWERED, 215);
    assert_eq!(opens(&mut cx), its_thread, "the room need not look for it");
}

#[test]
fn a_press_on_a_line_opens_what_was_done() {
    let mut cx = opened(&at_rest_under(a_busy_network()));
    let line = format!("now-{CLO}");
    assert_eq!(label(&cx, &line), "account 18, Tasks");
    assert_eq!(told(&cx, &line), "Done: Ship the film");
    cx.simulate_click(&line);
    cx.run_until_parked();
    assert_eq!(cx.host().visited(LinkPlace::Here), [THE_FILM]);
}

#[test]
fn the_list_is_one_tab_stop_its_arrows_walk_and_a_line_is_called_by_who_and_tells_what() {
    let mut cx = opened(&at_rest_under(a_busy_network()));
    at(&mut cx, 3_700);
    let [first, second] = [READER, ADA].map(|account| format!("now-{account}"));
    let stops = |cx: &TestAppContext| {
        let rows = at_rest(cx).into_iter();
        let stops = rows.filter(|account| {
            let row = cx.interactivity(&format!("now-{account}"));
            row.tab_stop == Some(true)
        });
        stops.collect::<Vec<_>>()
    };
    assert_eq!(stops(&cx), [READER]);
    cx.simulate_focus(&first);
    cx.simulate_key_down(&first, "down");
    cx.run_until_parked();
    let on = cx.focused().and_then(view::wire::Node::key);
    assert_eq!(on, Some(second.as_str()));
    assert_eq!(stops(&cx), [ADA], "Tab comes back to where the reader was");
    let heard = label(&cx, &second);
    let is_who = heard.starts_with("account 21, ") & heard.ends_with(", 1 hour ago");
    assert!(is_who, "{heard}");
    assert_eq!(told(&cx, &second), "said 121");
}

#[test]
fn the_arrows_go_to_the_row_that_stands_by_one_now_though_it_was_drawn_before() {
    let net = at_rest_under(a_busy_network());
    let mut cx = opened(&net);
    assert_eq!(at_rest(&cx), [READER, ADA, BEN, CLO]);
    hear(&mut cx, &net, did(6, BEN, MERGED, "merged"));
    assert_eq!(at_rest(&cx), [BEN, READER, ADA, CLO]);
    let from = format!("now-{ADA}");
    cx.simulate_focus(&from);
    cx.simulate_key_down(&from, "down");
    cx.run_until_parked();
    let on = cx.focused().and_then(view::wire::Node::key);
    assert_eq!(on, Some(format!("now-{CLO}").as_str()));
}

#[test]
fn who_acts_moves_to_the_top_and_only_an_account_not_seen_before_comes_in() {
    let net = at_rest_under(a_busy_network());
    let mut cx = opened(&net);
    for account in at_rest(&cx) {
        assert!(!comes_in(&cx, account), "what is first shown stands still");
    }
    hear(&mut cx, &net, did(6, BEN, MERGED, "merged"));
    assert_eq!(at_rest(&cx), [BEN, READER, ADA, CLO]);
    let merged = "Merged programs #9 · A calmer sidebar".to_owned();
    assert!(says(&cx, BEN).contains(&merged));
    assert!(!comes_in(&cx, BEN), "the row that stood there slides");

    hear(&mut cx, &net, posted(7, 300, 122));
    assert_eq!(at_rest(&cx), [300, BEN, READER, ADA, CLO]);
    assert!(comes_in(&cx, 300));
}

#[test]
fn how_long_ago_follows_the_chains_time_and_draws_only_where_it_reads_otherwise() {
    let net = at_rest_under(a_busy_network());
    net.kept.borrow_mut().retain(|newest| newest.by != CLO);
    let unrecorded = subscriptions_trait::Newest {
        time: Default::default(),
        ..did(1, CLO, MERGED, "merged")
    };
    net.kept.borrow_mut().push(unrecorded);
    let mut cx = opened(&net);
    at(&mut cx, 3_700);
    let ago = |cx: &TestAppContext, account: u64| says(cx, account).get(2).cloned();
    assert_eq!(ago(&cx, ADA).as_deref(), Some("1h"));
    assert_eq!(
        ago(&cx, CLO).as_deref(),
        Some("1h"),
        "kept with no time, by its height"
    );
    let (renders, asked) = (cx.renders(), reads(&cx));
    at(&mut cx, 3_760);
    assert_eq!(cx.renders(), renders, "an hour ago still");
    at(&mut cx, 7_300);
    assert_eq!(ago(&cx, ADA).as_deref(), Some("2h"));
    assert_eq!(reads(&cx), asked, "and nothing was asked again");
}

#[test]
fn a_block_by_which_only_one_at_work_acted_longer_ago_draws_nothing() {
    let mut cx = opened(&ada_at_three_things());
    at(&mut cx, 122);
    let renders = cx.renders();
    at(&mut cx, 123);
    assert_eq!(cx.renders(), renders, "her last act is in no line");
}

#[test]
fn the_end_of_the_list_reads_on_past_a_page_the_reader_may_see_nothing_of() {
    let net = at_rest_under(Kept::default());
    let everyone = (1..=20).map(|n| did(60 + n, 200 + n, MERGED, "merged"));
    let hidden = (1..=20).map(|n| did(30 + n, 400 + n, KEPT_FILE, "changed"));
    net.kept.borrow_mut().extend(everyone.chain(hidden));
    net.kept.borrow_mut().push(did(1, CLO, MERGED, "merged"));
    let mut cx = opened(&net);
    assert_eq!(at_rest(&cx).len(), 20, "the first page alone");
    assert_eq!(reads(&cx), 1);
    cx.simulate_bounds("now-rest-20", (0., 560.), (800., 36.));
    cx.run_until_parked();
    assert_eq!(at_rest(&cx).last(), Some(&CLO));
    assert_eq!(at_rest(&cx).len(), 21);
    assert_eq!(reads(&cx), 3);
    assert!(
        cx.find("now-rest-reading").is_none(),
        "and that is everyone"
    );
    for account in at_rest(&cx) {
        assert!(
            !comes_in(&cx, account),
            "a scroll moves nothing ({account})"
        );
    }
}

#[test]
fn a_page_refused_on_the_way_says_so_under_the_lines_and_is_asked_again() {
    let net = at_rest_under(Kept::default());
    let everyone = (1..=21).map(|n| did(n, 200 + n, MERGED, "merged"));
    net.kept.borrow_mut().extend(everyone);
    let mut cx = opened(&net);
    cx.host()
        .refuse::<Asked<subscriptions_trait::Asked>>("busy", "not at the moment");
    cx.simulate_bounds("now-rest-20", (0., 560.), (800., 36.));
    cx.run_until_parked();
    assert_eq!(at_rest(&cx).len(), 20, "the lines read stay");
    net.serve(&cx);
    cx.simulate_click("now-rest-retry");
    cx.run_until_parked();
    assert_eq!(at_rest(&cx).len(), 21);
}

#[test]
fn a_network_where_nobody_did_anything_says_so_until_someone_does() {
    let net = Net::default();
    let mut cx = opened(&net);
    assert!(cx.has_text("All quiet"), "{:?}", cx.texts());
    hear(&mut cx, &net, posted(1, CLO, 121));
    assert!(cx.find("now-quiet").is_none());
    assert_eq!(at_rest(&cx), [CLO]);
}

#[test]
fn a_refused_read_says_why_and_try_again_reads_it() {
    let net = at_rest_under(a_busy_network());
    let cx = TestAppContext::new();
    net.serve(&cx);
    cx.host()
        .refuse::<Asked<subscriptions_trait::Asked>>("busy", "not at the moment");
    let mut cx = shown(cx);
    assert!(at_rest(&cx).is_empty());
    net.serve(&cx);
    cx.simulate_click("now-retry");
    cx.run_until_parked();
    assert_eq!(at_rest(&cx), [READER, ADA, BEN, CLO]);
}

#[test]
fn a_phone_says_now_over_its_page_and_a_window_whose_bar_says_it_does_not() {
    let net = ada_at_three_things();
    let mut cx = opened(&net);
    let heads = |cx: &TestAppContext| {
        let texts = cx.texts();
        texts.iter().filter(|words| *words == "Now").count()
    };
    assert_eq!(heads(&cx), 0);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(heads(&cx) > 0);
    assert_eq!(rows(&cx), [vec![ADA], vec![READER, BEN, CLO]]);
    cx.simulate_click("now-hand-12");
    cx.run_until_parked();
    assert_eq!(title_of_the_picked(&cx, ADA), "Faster lists");
}

#[test]
fn a_finger_feels_every_row_it_passes_whoever_works() {
    let net = ada_at_three_things();
    let mut cx = opened(&net);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    let ticks = |cx: &TestAppContext, key: &str| cx.interactivity(key).detent;
    assert!(ticks(&cx, &format!("now-title-{ADA}")));
    cx.simulate_click(&format!("now-count-{ADA}"));
    cx.run_until_parked();
    assert!(ticks(&cx, "now-line-10"));
    for ended in [10, 11, 12] {
        net.ends(ended);
    }
    work_moves(&mut cx);
    assert!(ticks(&cx, "now-asleep-said"));
    assert!(ticks(&cx, &format!("now-{CLO}")));
}

#[test]
fn the_screen_says_where_it_is_so_desk_and_a_link_find_it_again() {
    let cx = opened(&Net::of(a_busy_network()));
    assert_eq!(cx.host().requests::<HostShowing>(), ["now"]);
    assert_eq!(cx.host().requests::<HostTitle>(), ["Now"]);
}

#[test]
fn another_reader_is_read_anew() {
    let mut cx = opened(&at_rest_under(a_busy_network()));
    let asked = reads(&cx);
    let session = cx.host().stream::<HostSession>();
    let seat = |account: u64| Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(account),
        ..Session::default()
    };
    session.send(seat(READER));
    cx.run_until_parked();
    assert_eq!(reads(&cx), asked, "the same reader asks nothing");
    session.send(seat(READER + 1));
    cx.run_until_parked();
    assert_eq!(reads(&cx), asked + 1);
}

#[test]
fn at_the_largest_letters_a_rows_words_go_under_its_face_and_none_are_cut() {
    let net = ada_at_three_things();
    let mut cx = opened(&net);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    let clo = format!("now-{CLO}");
    assert_eq!(cx.style(&clo).flex_wrap, None);
    assert_ne!(cx.cut(), Vec::<String>::new());
    cx.simulate_resize(125., 270.);
    cx.run_until_parked();
    let wraps = Some(view::wire::gpui::FlexWrap::Wrap);
    assert_eq!(cx.style(&clo).flex_wrap, wraps);
    assert_eq!(cx.cut(), Vec::<String>::new());
    cx.simulate_click(&format!("now-count-{ADA}"));
    cx.run_until_parked();
    assert_eq!(cx.cut(), Vec::<String>::new());
}

#[test]
fn now_opened_again_holds_what_it_left_in_its_first_picture_before_anything_answers() {
    let mut left = opened(&ada_at_three_things());
    at(&mut left, 10_000);
    let state = left.snapshot().unwrap();
    let mut cx = TestAppContext::new();
    cx.host().never::<Asked<messaging_trait::Asked>>();
    cx.host().never::<Asked<agents_trait::Asked>>();
    cx.host().never::<Asked<Identity>>();
    cx.host().never::<Asked<programs_role::Contract>>();
    cx.host().never::<Asked<notifications_trait::Asked>>();
    cx.host().never::<Asked<subscriptions_trait::Asked>>();
    cx.host().never::<NamedQuery>();
    cx.host().never::<BlobManifest>();
    cx.host().never::<BlobSection>();
    cx.host().never::<StoreGet>();
    cx.simulate_resize(862., 800.);
    cx.restore::<Now>(&state).unwrap();
    assert_eq!((rows(&cx), cx.texts()), (rows(&left), left.texts()));
    let moved_since: usize = cx.reports().iter().map(|tick| tick.patches).sum();
    assert_eq!(moved_since, 0, "it was the first picture");
}

/// The network says who acted and who works, and is slow with every word of what they did.
#[test]
fn now_opened_again_stands_as_it_was_left_before_the_network_has_said_it_all() {
    let net = ada_at_three_things();
    let left = opened(&net);
    let state = left.snapshot().unwrap();
    let mut cx = TestAppContext::new();
    net.serve(&cx);
    cx.host().never::<Asked<messaging_trait::Asked>>();
    cx.host().never::<NamedQuery>();
    let session = cx.host().stream::<HostSession>();
    cx.restore::<Now>(&state).unwrap();
    cx.simulate_resize(862., 800.);
    cx.run_until_parked();
    let as_it_was = (rows(&left), left.texts());
    assert_eq!((rows(&cx), cx.texts()), as_it_was, "ahead of the session");
    session.send(the_readers());
    cx.run_until_parked();
    assert_eq!((rows(&cx), cx.texts()), as_it_was);
}
