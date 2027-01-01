//! The panel against a fake host: what a press, a key and a tick do to what is drawn, and when the
//! clock is asked for.
use view::methods::{self, HostMethods, Hosted};
use view::testing::{StreamSender, TestAppContext};
use view::wire;

use super::*;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Pane {
    #[serde(skip)]
    game: Option<Entity<Hurdles>>,
}

impl View for Pane {
    const NAME: &'static str = "Pane";
    const CAPABILITIES: &'static [Capability] = &[Capability::Clock, Capability::Host];
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self::default()
    }
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.game = Some(cx.new(|cx| Hurdles::new("testpond#0a1b2c3d", cx)));
    }
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.game.clone())
    }
}

struct Played {
    cx: TestAppContext,
    pane: Entity<Pane>,
    ticks: StreamSender<ClockTicks>,
    sight: StreamSender<HostVisible>,
    network: StreamSender<HostNetworkAway>,
}

fn opened() -> Played {
    opened_in(TestAppContext::new())
}

fn opened_in(mut cx: TestAppContext) -> Played {
    cx.host()
        .handle::<HostRandom>(|_| Ok(0x99aa_3d15_79f1_e2c5_u64.to_le_bytes().to_vec()));
    let ticks = cx.host().stream::<ClockTicks>();
    let sight = cx.host().stream::<HostVisible>();
    let network = cx.host().stream::<HostNetworkAway>();
    let pane = cx.open::<Pane>();
    cx.run_until_parked();
    Played {
        cx,
        pane,
        ticks,
        sight,
        network,
    }
}

impl Played {
    fn press(&mut self) {
        self.cx.simulate_focus("hurdles");
        self.cx.simulate_key_down("hurdles", "space");
        self.cx.run_until_parked();
    }

    fn ticks(&mut self, many: usize) {
        for _ in 0..many {
            self.ticks.send(());
            self.cx.run_until_parked();
        }
    }

    fn ticks_until_it_rests(&mut self) {
        while self.ticks.subscribed() {
            self.ticks(1);
        }
    }

    fn is_aloft(&self) -> bool {
        let is_aloft = |game: &Hurdles| game.round.share_of_a_jump_flown().is_some();
        self.pane
            .read(|pane| pane.game.as_ref().is_some_and(|game| game.read(is_aloft)))
    }

    fn clocks(&self) -> usize {
        self.cx.host().requests::<ClockTicks>().len()
    }
}

#[test]
fn it_says_what_a_press_does_and_follows_no_clock_until_one() {
    let mut played = opened();
    assert!(played.cx.has_text("Press to jump"));
    assert_eq!(played.clocks(), 0);
    let drawn_before_it = played.cx.texts().len();
    played.press();
    assert_eq!(played.clocks(), 1);
    assert_eq!(
        played.cx.texts().len(),
        drawn_before_it,
        "the course stood there"
    );
    assert!(!played.cx.has_text("Press to jump"));
    assert!(played.cx.has_text("00000"), "{:?}", played.cx.texts());
    played.ticks(30);
    assert!(played.cx.has_text("00010"), "{:?}", played.cx.texts());
}

#[test]
fn once_the_duck_lies_down_the_count_stays_and_the_clock_is_let_go() {
    let mut played = opened();
    played.press();
    played.ticks_until_it_rests();
    assert!(!played.cx.has_text("Press to jump"));
    assert!(!played.cx.has_text("00000"), "{:?}", played.cx.texts());
    let (renders, texts) = (played.cx.renders(), played.cx.texts());
    played.cx.run_until_parked();
    assert_eq!(played.cx.renders(), renders);
    assert_eq!(played.cx.texts(), texts);
    played.press();
    assert!(played.cx.has_text("00000"), "{:?}", played.cx.texts());
    assert_eq!(played.clocks(), 2);
}

#[test]
fn a_press_is_one_press_whether_a_key_a_pointer_or_a_screen_reader_makes_it() {
    let by_space = |cx: &mut TestAppContext| {
        cx.simulate_focus("hurdles");
        cx.simulate_key_down("hurdles", "space");
        let handler = cx.interactivity("hurdles").on_click;
        let comes_up = gpui::ClickEvent::Keyboard(gpui::KeyboardClickEvent {
            button: KeyboardButton::Space,
            bounds: Bounds::default(),
        });
        cx.simulate_event(wire::Event::Click {
            handler: handler.expect("the panel hears clicks"),
            event: (&comes_up).into(),
        });
    };
    let by_enter = |cx: &mut TestAppContext| {
        cx.simulate_focus("hurdles");
        cx.simulate_key_down("hurdles", "enter");
        cx.simulate_enter("hurdles");
    };
    let by_a_pointer = |cx: &mut TestAppContext| cx.simulate_press("hurdles");
    let by_ear = |cx: &mut TestAppContext| cx.simulate_enter("hurdles");
    let ways: [&dyn Fn(&mut TestAppContext); 4] = [&by_space, &by_enter, &by_a_pointer, &by_ear];
    for (nth, press) in ways.into_iter().enumerate() {
        let mut played = opened();
        press(&mut played.cx);
        played.cx.run_until_parked();
        assert_eq!(played.clocks(), 1, "way {nth} starts a round");
        assert!(!played.is_aloft(), "way {nth} pressed twice");
        press(&mut played.cx);
        played.cx.run_until_parked();
        assert!(played.is_aloft(), "way {nth} jumps");
    }
}

#[test]
fn by_ear_it_is_a_game_for_the_eye_and_a_fall_is_said_once_with_its_count() {
    let mut played = opened();
    let named = |played: &Played| {
        let panel = played.cx.interactivity("hurdles");
        panel
            .aria
            .label
            .clone()
            .expect("the panel is named")
            .to_string()
    };
    assert_eq!(named(&played), "A small game played by eye. Press to jump.");
    played.cx.simulate_enter("hurdles");
    played.cx.run_until_parked();
    assert_eq!(played.clocks(), 1, "a screen reader's press starts a round");
    let still = named(&played);
    played.ticks(30);
    assert_eq!(named(&played), still);
    let quiet = played.cx.heard();
    assert!(
        !quiet.iter().any(|line| line.contains("fn next_work")),
        "nobody hears the letters the duck is printed in: {quiet:?}"
    );
    played.ticks_until_it_rests();
    let said = played.cx.heard();
    assert_ne!(said, quiet);
    assert!(
        said.iter()
            .any(|line| line.starts_with("The duck fell at ")),
        "{said:?}"
    );
}

#[test]
fn a_round_waits_while_its_pane_is_off_screen() {
    let mut played = opened();
    played.press();
    played.ticks(30);
    played.sight.send(false);
    played.cx.run_until_parked();
    assert!(
        !played.ticks.subscribed(),
        "nobody sees it, so no clock runs"
    );
    assert!(played.cx.has_text("00010"), "{:?}", played.cx.texts());
    played.sight.send(true);
    played.cx.run_until_parked();
    played.ticks(15);
    assert!(played.cx.has_text("00016"), "{:?}", played.cx.texts());
}

#[test]
fn it_says_which_network_is_away_and_what_comes_next_in_the_readers_language() {
    let mut played = opened();
    for (locale, said) in [
        (
            "en-US",
            [
                "Press to jump",
                "Can't connect to testpond right now",
                "It opens by itself once it connects.",
            ],
        ),
        (
            "ko-KR",
            [
                "누르면 점프합니다",
                "지금 testpond에 연결할 수 없습니다",
                "연결되면 자동으로 열립니다.",
            ],
        ),
    ] {
        played.cx.simulate_locale(&[locale]);
        played.cx.run_until_parked();
        for line in said {
            assert!(played.cx.has_text(line), "{:?}", played.cx.texts());
        }
    }
}

#[test]
fn an_app_that_says_nothing_of_the_network_is_never_asked_nor_called_old() {
    let cx = TestAppContext::new();
    cx.host().handle::<HostMethods>(|()| {
        let is_known = |kind: &&&str| **kind != HostNetworkAway::KIND;
        let known = methods::ALL.iter().filter(is_known);
        Ok(Hosted {
            level: HostNetworkAway::SINCE - 1,
            kinds: known.map(|kind| (*kind).to_owned()).collect(),
        })
    });
    let played = opened_in(cx);
    assert!(
        (played.cx.host().requests::<HostNetworkAway>()).is_empty(),
        "a refusal has the view call the app old"
    );
    let general = "Can't connect to testpond right now";
    assert!(played.cx.has_text(general), "{:?}", played.cx.texts());
}

#[test]
fn what_the_app_found_out_of_the_network_is_said_in_its_words_until_the_pane_has_rows() {
    let mut played = opened();
    let says = |played: &mut Played, away: Option<[&str; 2]>| {
        let away = away.map(|[title, note]| NetworkAway {
            title: title.into(),
            note: note.into(),
        });
        played.network.send(away);
        played.cx.run_until_parked();
    };
    says(&mut played, None);
    let general = "Can't connect to testpond right now";
    assert!(played.cx.has_text(general), "{:?}", played.cx.texts());
    let sleeps = [
        "testpond's computer doesn't answer",
        "It is asleep, off or not on the internet.",
    ];
    let blocked = [
        "No way through to testpond",
        "Try another Wi-Fi or mobile data.",
    ];
    for said in [sleeps, blocked] {
        says(&mut played, Some(said));
        assert!(!played.cx.has_text(general), "{:?}", played.cx.texts());
        for line in said {
            assert!(played.cx.has_text(line), "{:?}", played.cx.texts());
        }
    }
    says(&mut played, None);
    for line in blocked {
        assert!(played.cx.has_text(line), "{:?}", played.cx.texts());
    }
}

fn paths(cx: &TestAppContext) -> Vec<Vec<[f32; 2]>> {
    cx.node("hurdles")
        .children()
        .iter()
        .flat_map(wire::Node::children)
        .filter_map(|node| match node {
            wire::Node::Canvas { commands, .. } => Some(commands),
            _ => None,
        })
        .flatten()
        .filter_map(|command| match command {
            wire::CanvasCommand::Draw {
                shape: wire::CanvasShape::Path(path),
                fill: Some(_),
                ..
            } => Some(
                path.iter()
                    .filter_map(|segment| match segment {
                        wire::CanvasSegment::Move(point) | wire::CanvasSegment::Line(point) => {
                            Some(*point)
                        }
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

#[test]
fn the_pond_leaves_room_ahead_and_the_reeds_sway_from_their_roots() {
    for (touch, wide) in [(true, 320.), (true, 390.), (false, 900.)] {
        let mut cx = TestAppContext::new();
        cx.simulate_touch(touch);
        cx.simulate_resize(wide, 844.);
        let mut played = opened_in(cx);
        let ready = paths(&played.cx);
        let body = ready
            .iter()
            .find(|path| path.iter().any(|[x, _]| *x < wide / 6.))
            .expect("printed duck");
        let (left, right) = body
            .iter()
            .fold((wide, 0_f32), |(l, r), [x, _]| (l.min(*x), r.max(*x)));
        assert!(left > 0. && right < wide / 3. && (60. ..66.).contains(&(right - left)));
        let tip_from_root = |cx: &TestAppContext| {
            let paths = paths(cx);
            let reeds = paths
                .iter()
                .find(|path| path.iter().any(|[x, y]| *x > right && *y == 156.))
                .expect("first double reed");
            let tip = reeds.iter().min_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
            let root = reeds.iter().max_by(|a, b| a[1].total_cmp(&b[1])).unwrap();
            assert_eq!(root[1], 156.);
            assert!((34. ..37.).contains(&(root[1] - tip[1])));
            tip[0] - root[0]
        };
        let before = tip_from_root(&played.cx);
        played.cx.simulate_press("hurdles");
        played.cx.run_until_parked();
        played.ticks(36);
        assert!((tip_from_root(&played.cx) - before).abs() > 3.);
        played.ticks(24);
        played.cx.simulate_press("hurdles");
        played.cx.run_until_parked();
        played.ticks(25);
        assert!(played.is_aloft());
        played.ticks(25);
        assert!(!played.is_aloft());
        assert!(played.cx.has_text("00039"));
        assert!(played.ticks.subscribed());
        assert!(played.cx.has_text("It opens by itself once it connects."));
    }
}
