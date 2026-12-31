use super::*;
use arena::game::{GOAL, Game, Rush, VALUE};
use arena_contract::Reply;
use view::testing::TestAppContext;

fn answers(cx: &mut TestAppContext, court: Court, failure: Option<abi::session::Failure>) {
    cx.host().handle::<Query<Arena>>(move |asked| {
        assert!(matches!(asked, arena::Query::Lobby));
        let failure = failure.clone();
        Ok(Reply::Lobby(Lobby { court, failure }))
    });
}

#[test]
fn joining_is_explicit_and_recovery_replaces_the_entire_picture() {
    let mut cx = TestAppContext::new();
    let court = cx.host().stand::<Arena>();
    answers(&mut cx, Court::Opening, None);
    cx.host().handle::<SessionSendInput>(|_| {
        Ok(Queued {
            key: vec![8; 32],
            seq: 7,
        })
    });
    let pulse = cx.open::<Pulse>();
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        account: Some(23),
        ..Session::default()
    });
    cx.run_until_parked();
    assert_eq!(court.standing(), 1);
    assert!(cx.host().requests::<SessionWatch>().is_empty());
    answers(&mut cx, Court::Ready, None);
    court.moved();
    cx.run_until_parked();
    assert!(cx.host().requests::<SessionWatch>().is_empty());
    cx.simulate_click("Join public");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<SessionWatch>(), [ROOM]);
    let aim = cx.interactivity("court");
    assert_eq!(aim.role, Some(Role::Group));
    assert_eq!(
        aim.aria.label.as_deref(),
        Some("Court. Hold a point or a key that aims to fire. Release after five shots to dash.")
    );
    let mut game = Game::default();
    game.join(23);
    let reset = |tick| SessionItem::Reset {
        tick,
        at_micros: 0,
        state: {
            let mut snapshot = vec![SessionEntry {
                key: COURT.to_vec(),
                value: abi::encode(&game),
            }];
            if tick != 0 {
                let mut rush = Rush::default();
                rush.captures.insert(23, 1);
                let mut relays = arena::relays::Relays::default();
                relays.twin = Some(23);
                snapshot.push(SessionEntry {
                    key: RELAYS.to_vec(),
                    value: abi::encode(&relays),
                });
                snapshot.push(SessionEntry {
                    key: RUSH.to_vec(),
                    value: abi::encode(&rush),
                });
            }
            snapshot
        },
    };
    cx.host().stream::<SessionWatch>().send(reset(10));
    cx.run_until_parked();
    assert!(cx.texts().iter().any(|line| line == "Yours: Twin"));
    cx.simulate_key_down("arena", "right");
    cx.simulate_key_down("arena", "right");
    cx.update(&pulse, |v, _, _| {
        let play = v.ui.stage.play().unwrap();
        assert_eq!(play.picture.game.shots.len(), 2);
        assert!(play.received.game.shots.is_empty());
        assert_eq!(play.picture.rush.captures[&23], 1);
    });
    cx.run_until_parked();
    cx.host()
        .stream::<SessionWatch>()
        .send(SessionItem::Reopening);
    cx.host().stream::<SessionWatch>().send(reset(0));
    cx.run_until_parked();
    cx.update(&pulse, |v, w, cx| {
        let play = v.ui.stage.play().unwrap();
        assert_eq!(play.picture.game, game);
        assert!(play.picture.rush.captures.is_empty());
        assert_eq!(play.picture.relays.twin, None);
        assert!(play.controls.is_empty());
        v.key("escape", w, cx);
        assert!(matches!(v.ui.stage, Stage::Lobby));
    });
    assert_eq!(cx.host().requests::<SessionSendInput>().len(), 1);
}

#[test]
fn a_new_stay_forgets_controls_sent_before_it_and_takes_the_key_again() {
    let mut cx = TestAppContext::new();
    let court = cx.host().stand::<Arena>();
    answers(&mut cx, Court::Ready, None);
    cx.host().handle::<SessionSendInput>(|_| {
        Ok(Queued {
            key: vec![8; 32],
            seq: 11,
        })
    });
    let pulse = cx.open::<Pulse>();
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        account: Some(23),
        ..Session::default()
    });
    cx.run_until_parked();
    assert_eq!(court.standing(), 1);
    cx.simulate_click("Join public");
    cx.run_until_parked();
    let mut game = Game::default();
    game.join(23);
    let state = vec![SessionEntry {
        key: COURT.to_vec(),
        value: abi::encode(&game),
    }];
    cx.host().stream::<SessionWatch>().send(SessionItem::Reset {
        tick: 10,
        at_micros: 0,
        state,
    });
    cx.run_until_parked();
    cx.simulate_key_down("arena", "right");
    cx.run_until_parked();
    let stay = |event| SessionInput { account: 23, event };
    cx.host().stream::<SessionWatch>().send(SessionItem::Tick {
        tick: 12,
        inputs: vec![stay(SessionEvent::Left), stay(SessionEvent::Joined)],
        writes: Vec::new(),
        at_micros: 0,
    });
    cx.run_until_parked();
    cx.update(&pulse, |v, _, _| {
        let play = v.ui.stage.play().unwrap();
        assert!(play.controls.is_empty());
        assert_eq!(play.picture.game, game);
    });
    cx.simulate_key_down("arena", "right");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<SessionSendInput>().len(), 2);
}

fn assert_solo_at_foot(cx: &TestAppContext) {
    let [scroll, solo] = cx.node("lobby-panel").children() else {
        panic!("the lobby scrolls above Play solo");
    };
    assert!(std::ptr::eq(scroll, cx.node("lobby")));
    assert!(std::ptr::eq(solo, cx.node("practice")));
    let panel = cx.style("lobby-panel");
    let mut column = div().flex().flex_col().items_center();
    assert_eq!(panel.flex_direction, column.style().flex_direction);
    assert_eq!(panel.align_items, column.style().align_items);
    let mut above = div().id("above").flex_1().overflow_y_scroll();
    assert_eq!(cx.style("lobby").flex_grow, above.style().flex_grow);
    assert_eq!(cx.style("lobby").overflow.y, above.style().overflow.y);
}

fn checking_court(phone: bool, language: &str) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let _ = cx.host().stand::<Arena>();
    cx.host().never::<Query<Arena>>();
    cx.simulate_locale(&[language]);
    cx.open::<Pulse>();
    cx.simulate_touch(phone);
    let (width, height) = if phone { (390., 844.) } else { (1200., 800.) };
    cx.simulate_resize(width, height);
    sit(&mut cx, 23, "near");
    assert!(cx.find("spinner").is_some());
    assert!(cx.find("play").is_none());
    assert_solo_at_foot(&cx);
    cx
}

#[test]
fn the_court_answer_does_not_move_play_solo() {
    for phone in [true, false] {
        for language in ["en", "ko"] {
            for court in [Court::Closed, Court::Ready] {
                let mut cx = checking_court(phone, language);
                answers(&mut cx, court, None);
                cx.host().answer_held::<Query<Arena>>();
                cx.run_until_parked();
                assert!(cx.find("play").is_some());
                assert_solo_at_foot(&cx);
            }
        }
    }
}

#[test]
fn practice_starts_before_the_court_answers_and_stays_local() {
    let mut cx = checking_court(true, "en");
    cx.simulate_click("Play solo");
    cx.run_until_parked();
    assert!(cx.find("leave").is_some());
    answers(&mut cx, Court::Closed, None);
    cx.host().answer_held::<Query<Arena>>();
    cx.run_until_parked();
    assert!(cx.find("leave").is_some());
    assert!(cx.host().requests::<Submit<Arena>>().is_empty());
    assert!(cx.host().requests::<SessionWatch>().is_empty());
}

#[test]
fn practice_runs_in_the_view_with_no_court_and_no_seat() {
    let mut cx = TestAppContext::new();
    let pulse = cx.open::<Pulse>();
    cx.run_until_parked();
    cx.update(&pulse, |v, w, cx| {
        v.practice(w, cx);
        assert_eq!(v.ui.stage.cue().as_deref(), Some("Move or fire to start"));
        v.holds((controls::MOVE, 2), true, w, cx);
        let Stage::Practice(solo) = &mut v.ui.stage else {
            panic!("practice did not start");
        };
        let player = &solo.practice.round.game.pilots[&practice::PLAYER];
        assert_eq!(player.control.horizontal, 1);
        let start = *solo.start.get_or_insert(0);
        solo.sample(start + 500_000);
        assert_eq!(solo.practice.round.game.step, 50);
        assert_eq!(v.ui.stage.standing().unwrap().0.game.pilots.len(), 4);
        v.key("escape", w, cx);
        assert!(matches!(v.ui.stage, Stage::Lobby));
    });
    assert!(cx.host().requests::<SessionWatch>().is_empty());
    assert!(cx.host().requests::<SessionSendInput>().is_empty());
}

#[test]
fn solo_win_has_a_keyboard_rematch_without_opening_the_public_room() {
    let mut cx = TestAppContext::new();
    let pulse = cx.open::<Pulse>();
    cx.run_until_parked();
    cx.update(&pulse, |v, w, cx| {
        v.practice(w, cx);
        let Stage::Practice(solo) = &mut v.ui.stage else {
            panic!()
        };
        let race = &mut solo.practice.round;
        let ship = race.game.pilots.get_mut(&practice::PLAYER).unwrap();
        ship.score = GOAL - VALUE;
        ship.pos = race.rush.core;
        race.rush.armor = 0;
        v.holds((controls::MOVE, 1), true, w, cx);
        let Stage::Practice(solo) = &mut v.ui.stage else {
            panic!()
        };
        let start = *solo.start.get_or_insert(0);
        solo.sample(start + 50_000);
        assert_eq!(v.ui.stage.result(), Some(Victory::Core(practice::PLAYER)));
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(&pulse, |v, w, cx| {
        v.key("enter", w, cx);
        assert!(v.ui.stage.result().is_none());
        let (round, me) = v.ui.stage.standing().unwrap();
        assert_eq!(round.game.pilots[&me].score, 0);
        assert!(round.rush.captures.is_empty());
        v.key("escape", w, cx);
    });
    assert!(cx.host().requests::<SessionWatch>().is_empty());
    assert!(cx.host().requests::<SessionSendInput>().is_empty());
}

#[test]
fn enter_on_play_solo_starts_solo_and_the_score_and_the_win_are_said() {
    let mut cx = TestAppContext::new();
    let _ = cx.host().stand::<Arena>();
    answers(&mut cx, Court::Ready, None);
    let pulse = cx.open::<Pulse>();
    sit(&mut cx, 23, "near");
    let named = cx.interactivity("arena").aria.label.clone();
    assert!(named.is_some_and(|name| name.contains("played by eye")));
    cx.simulate_focus("practice");
    cx.simulate_key_down("arena", "enter");
    cx.simulate_click("practice");
    cx.run_until_parked();
    assert!(cx.host().requests::<SessionWatch>().is_empty());
    let score = |cx: &mut TestAppContext, score: u64| {
        cx.update(&pulse, |v, _, cx| {
            let Stage::Practice(solo) = &mut v.ui.stage else {
                panic!("Play solo did not start solo");
            };
            let round = &mut solo.practice.round;
            let me = practice::PLAYER;
            round.game.pilots.get_mut(&me).unwrap().score = score;
            round.rush.champion = (score == GOAL).then_some(Victory::Knockout(me));
            cx.notify();
        });
        cx.run_until_parked();
        cx.heard()
    };
    let said = score(&mut cx, 1);
    let news = format!("You 1 of {GOAL}, Guard 0");
    assert!(said.contains(&news), "{said:?}");
    let said = score(&mut cx, GOAL);
    let won = "You won by KO.".to_owned();
    assert!(said.contains(&won), "{said:?}");
}

#[test]
fn larger_letters_make_the_arena_scroll_where_its_lobby_does_not_fit() {
    let mut cx = TestAppContext::new();
    let _ = cx.host().stand::<Arena>();
    answers(&mut cx, Court::Ready, None);
    let _pulse = cx.open::<Pulse>();
    sit(&mut cx, 23, "near");
    let scrolled = div().id("any").overflow_y_scroll().style().overflow.y;
    let scrolls = |cx: &TestAppContext| cx.style("arena").overflow.y == scrolled;
    assert!(!scrolls(&cx));
    cx.simulate_resize(353., 420.);
    cx.run_until_parked();
    assert!(scrolls(&cx));
}

#[test]
fn keyboard_and_touch_can_take_warp_without_starting_a_public_watch() {
    use std::time::Duration;
    for phone in [false, true] {
        let mut cx = TestAppContext::new();
        let _pulse = cx.open::<Pulse>();
        cx.run_until_parked();
        cx.simulate_touch(phone);
        if phone {
            assert!(cx.find("arena-page-title").is_some());
            assert!(cx.find("leave").is_none(), "nothing to leave in the lobby");
            cx.simulate_click("Play solo");
            assert!(cx.find("leave").is_some());
            cx.simulate_click("Down");
        } else {
            cx.simulate_focus("arena");
            cx.simulate_key_down("arena", "p");
            cx.simulate_key_down("arena", "s");
        }
        cx.simulate_animation_frame(Duration::ZERO);
        let travel = Duration::from_secs(1);
        cx.advance_input_clock(travel);
        cx.simulate_animation_frame(travel);
        assert!(cx.texts().iter().any(|line| line == "Yours: Warp"));
        assert!(cx.host().requests::<SessionWatch>().is_empty());
    }
}

#[test]
fn a_failed_court_says_why_and_try_again_opens_it_once_more() {
    for court in [Court::Opening, Court::Recovering] {
        let mut cx = TestAppContext::new();
        cx.host().never::<Submit<Arena>>();
        let _ = cx.host().stand::<Arena>();
        let failure = abi::session::Failure {
            code: abi::BlobId::Sha256([3; 32]),
            by: vec![7; 32],
            height: 9,
            reason: "code_missing".into(),
            detail: "no such blob".into(),
        };
        answers(&mut cx, court, Some(failure));
        let _pulse = cx.open::<Pulse>();
        cx.host().stream::<HostSession>().send(Session {
            connected: true,
            account: Some(23),
            ..Session::default()
        });
        cx.run_until_parked();
        let shown = cx.texts();
        let says = |line: &str| shown.iter().any(|text| text == line);
        assert!(says("The court could not open"));
        assert_solo_at_foot(&cx);
        assert!(says("This network no longer holds the game's code"));
        assert!(!says("Waiting for a computer to host the court"));
        cx.simulate_click("Try again");
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<Submit<Arena>>().len(), 1);
        assert!(cx.host().requests::<SessionWatch>().is_empty());
    }
}

#[test]
fn a_court_no_computer_hosts_says_what_it_waits_for_and_what_to_do_meanwhile() {
    let mut cx = at_the_court(Court::Opening);
    assert!(says(&cx, "Waiting for a computer to host the court"));
    assert!(says(&cx, "It opens here by itself."), "{:?}", cx.texts());
    cx.simulate_click("Play solo");
    cx.run_until_parked();
    assert!(cx.find("leave").is_some(), "{:?}", cx.texts());
}

#[test]
fn on_a_phone_a_ship_at_the_edge_and_every_name_are_in_sight_and_no_name_lies_on_another() {
    use arena::game::{HEIGHT, Point, WIDTH};
    const PANE: [f32; 2] = [354., 300.];
    let pane = Bounds {
        origin: view::Point::default(),
        size: Size {
            width: px(PANE[0]),
            height: px(PANE[1]),
        },
    };
    let field = paint::Field::fit(&pane);
    let mut round = Round::default();
    let me = practice::PLAYER;
    for (id, x, y) in [
        (me, 0, 0),
        (1, WIDTH, HEIGHT),
        (2, WIDTH / 2, HEIGHT / 4),
        (3, WIDTH / 2, HEIGHT / 4 + HEIGHT / 32),
    ] {
        round.game.join(id);
        round.game.pilots.get_mut(&id).unwrap().pos = Point { x, y };
    }
    let ([left, top], [right, _]) = (field.screen([0., 0.]), field.screen([1., 0.]));
    let ring = 31. * (right - left);
    assert!(left >= ring && top >= ring, "{left} {top} for {ring}");

    let accounts = Accounts::default();
    let labels = paint::labels(&round, me, accounts.names(), &Theme::light());
    let patches = field.set_down(&labels, 11.);
    assert_eq!(patches.len(), 7, "three powers and four pilots");
    let ends = |patch: &paint::Patch, i: usize| patch.at[i] + patch.size[i];
    for (n, patch) in patches.iter().enumerate() {
        for i in [0, 1] {
            let is_seen = patch.at[i] >= 0. && ends(patch, i) <= PANE[i];
            assert!(is_seen, "{n}: {patch:?}");
        }
        for other in &patches[n + 1..] {
            let apart = |i| ends(patch, i) <= other.at[i] || ends(other, i) <= patch.at[i];
            assert!(apart(0) || apart(1), "{patch:?} on {other:?}");
        }
    }
}

fn at_the_court(court: Court) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let _ = cx.host().stand::<Arena>();
    answers(&mut cx, court, None);
    cx.open::<Pulse>();
    sit(&mut cx, 23, "http://10.0.0.7:9000");
    cx
}

fn sit(cx: &mut TestAppContext, account: u64, endpoint: &str) {
    told(cx, Some(account), endpoint);
}

fn told(cx: &mut TestAppContext, account: Option<u64>, endpoint: &str) {
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        account,
        endpoint: endpoint.into(),
        ..Session::default()
    });
    cx.run_until_parked();
}

fn says(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|line| line.contains(words))
}

#[test]
fn the_page_says_offline_only_once_it_is_told_so() {
    let mut cx = TestAppContext::new();
    let _ = cx.host().stand::<Arena>();
    cx.open::<Pulse>();
    cx.run_until_parked();
    assert!(says(&cx, "Checking the court"), "{:?}", cx.texts());
    assert!(!says(&cx, "Offline"), "{:?}", cx.texts());
    cx.host().stream::<HostSession>().send(Session::default());
    cx.run_until_parked();
    assert!(says(&cx, "Offline"), "{:?}", cx.texts());
    assert_solo_at_foot(&cx);
}

#[test]
fn reaching_the_network_through_another_node_keeps_the_public_court() {
    let mut cx = at_the_court(Court::Ready);
    cx.simulate_click("Join public");
    cx.run_until_parked();
    sit(&mut cx, 23, "http://10.0.0.9:9000");
    assert!(cx.find("leave").is_some(), "{:?}", cx.texts());
    assert_eq!(cx.host().requests::<SessionWatch>(), [ROOM]);
    sit(&mut cx, 24, "http://10.0.0.9:9000");
    assert!(cx.find("leave").is_none(), "{:?}", cx.texts());
}

#[test]
fn an_open_refused_after_the_court_moved_is_told_and_never_to_the_next_pilot() {
    for is_next in [false, true] {
        let mut cx = at_the_court(Court::Closed);
        cx.host().never::<Submit<Arena>>();
        cx.simulate_click("Open court");
        cx.run_until_parked();
        assert!(says(&cx, "Opening the court"), "{:?}", cx.texts());
        answers(&mut cx, Court::Opening, None);
        cx.host().stand::<Arena>().moved();
        cx.run_until_parked();
        if is_next {
            sit(&mut cx, 24, "http://10.0.0.7:9000");
        }
        cx.host()
            .refuse::<Submit<Arena>>("refused", "no room for another court");
        cx.host().answer_held::<Submit<Arena>>();
        cx.run_until_parked();
        told(&mut cx, None, "http://10.0.0.7:9000");
        let is_told = says(&cx, "o room for another court");
        assert_eq!(is_told, !is_next, "{:?}", cx.texts());
    }
}

#[test]
fn an_open_in_doubt_is_under_way_until_a_block_tells() {
    let mut cx = at_the_court(Court::Closed);
    let heads = cx.host().stream::<ChainHeads>();
    let _wrote = cx.host().stream::<NamedChanges>();
    cx.host().handle::<ChainTx>(|_| Ok(None));
    cx.host().handle::<Submit<Arena>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [7; 32],
            until: 5,
        })
    });
    cx.simulate_click("Open court");
    cx.run_until_parked();
    assert!(says(&cx, "Opening the court"), "{:?}", cx.texts());
    heads.send(Head {
        height: 6,
        ..Head::default()
    });
    cx.run_until_parked();
    assert!(!says(&cx, "Opening the court"), "{:?}", cx.texts());
    assert!(cx.find("play").is_some(), "{:?}", cx.texts());
}

#[test]
fn another_player_is_called_by_name() {
    let mut cx = TestAppContext::new();
    let _court = cx.host().stand::<Arena>();
    answers(&mut cx, Court::Ready, None);
    cx.host().handle::<Query<identity_role::Contract>>(|query| {
        let ada = identity_role::Profile {
            number: 24,
            name: "Ada".into(),
            kind: identity_role::Kind::User,
        };
        let answer = identity_role::mock::found(&[ada.into()], &query);
        Ok(answer.unwrap_or_else(|| panic!("unexpected identity query: {query:?}")))
    });
    cx.host().handle::<SessionSendInput>(|_| {
        Ok(Queued {
            key: vec![8; 32],
            seq: 11,
        })
    });
    cx.open::<Pulse>();
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        account: Some(23),
        ..Session::default()
    });
    cx.run_until_parked();
    cx.simulate_click("Join public");
    cx.run_until_parked();
    let mut game = Game::default();
    game.join(23);
    game.join(24);
    let state = vec![SessionEntry {
        key: COURT.to_vec(),
        value: abi::encode(&game),
    }];
    cx.host().stream::<SessionWatch>().send(SessionItem::Reset {
        tick: 10,
        at_micros: 0,
        state,
    });
    cx.run_until_parked();
    let rival = cx.texts().into_iter().find(|line| line.contains("Ada 0"));
    assert!(rival.is_some(), "{:?}", cx.texts());
}

#[test]
fn the_windows_back_leads_from_a_round_to_the_lobby() {
    use view::methods::{HostNavigate, HostReturn, Navigation};
    let last = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    let mut cx = at_the_court(Court::Ready);
    for (press, place) in [("Play solo", "solo"), ("Join public", "public")] {
        cx.simulate_click(press);
        cx.run_until_parked();
        assert_eq!(last(&cx), Some(Navigation::Visit(place.into())));
        cx.host().stream::<HostReturn>().send(Vec::new());
        cx.run_until_parked();
        assert!(cx.find("leave").is_none(), "{:?}", cx.texts());
        assert_eq!(last(&cx), Some(Navigation::Replace(Vec::new())));
    }
    cx.simulate_click("Play solo");
    cx.simulate_click("leave");
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Replace(Vec::new())));
}

#[test]
fn a_ship_goes_on_the_key_the_person_gave_it_until_that_key_comes_up() {
    let mut cx = TestAppContext::new();
    let pulse = cx.open::<Pulse>();
    cx.run_until_parked();
    cx.simulate_shortcut(controls::SHORTCUTS[3], &["l"]);
    let helps = |cx: &TestAppContext, help: &str| {
        let texts = cx.texts();
        assert!(texts.iter().any(|text| text.starts_with(help)), "{texts:?}");
    };
    helps(&cx, "P solo · Enter public · ");
    cx.simulate_focus("arena");
    cx.simulate_key_down("arena", "p");
    helps(&cx, "W A S L move · Hold mouse or ↑ ← ↓ → · ");
    let goes = |cx: &mut TestAppContext| {
        cx.update(&pulse, |v, _, _| {
            let (round, me) = v.ui.stage.standing().unwrap();
            round.game.pilots[&me].control.horizontal
        })
    };
    cx.simulate_key_down("arena", "d");
    assert_eq!(goes(&mut cx), 0, "D is no key of the ship's now");
    cx.simulate_key_down("arena", "l");
    assert_eq!(goes(&mut cx), 1);
    cx.simulate_key_up("arena", "shift-l");
    assert_eq!(goes(&mut cx), 0);
    for shortcut in controls::SHORTCUTS {
        cx.simulate_shortcut(*shortcut, &[]);
    }
    helps(&cx, "Hold mouse · Release after ");
}

#[test]
fn a_pilot_without_an_account_is_told_why_and_led_to_one_where_one_can_be() {
    let mut cx = TestAppContext::new();
    let _ = cx.host().stand::<Arena>();
    answers(&mut cx, Court::Ready, None);
    cx.open::<Pulse>();
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(says(&cx, "Checking the court"), "{:?}", cx.texts());
    let unlock = "Unlock this device's key to join the public court";
    let create = "Create an account to join the public court";
    let stands = [
        (KeyState::Locked, unlock, true),
        (KeyState::Open("0102".into()), create, true),
        (KeyState::Absent, "You can only read here.", false),
    ];
    for (key, said, leads) in stands {
        cx.host().stream::<WatchKey>().send(key);
        cx.run_until_parked();
        assert!(says(&cx, said), "{:?}", cx.texts());
        assert_eq!(cx.find("arena-account").is_some(), leads, "{said}");
        assert_solo_at_foot(&cx);
        assert!(cx.find("play").is_none(), "{said}");
    }
}
