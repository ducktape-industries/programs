use super::*;
use agents_trait::Work as There;
use resource_trait::{Address, Resource};
use store::standings::{On, Stage, Standing};
use view::faces::Wearer;
use view::sentence::Speech;

mod at_work;
mod heard;
mod waits;
mod widths;

/// The tests' own chat, and a room of it.
fn a_room(id: &str) -> Resource {
    Resource::new("ducktape-industries/chat", "room", id)
}

fn work(conversation: u64, root: Option<u64>) -> Mark {
    Mark {
        at: Some(Address::in_thread(a_room("general"), root)),
        ..Mark::of(21, conversation)
    }
}

fn turn(tools: u64, latest: &str, kind: Option<ToolKind>) -> Turn {
    Turn {
        tools,
        latest: latest.into(),
        kind,
        icon: None,
        is_on_its_way: false,
        computer: None,
    }
}

fn runs_a_tool(turn: Turn) -> Now {
    Now {
        turn: Some(turn),
        ..Now::of(4, ActivityState::Tools)
    }
}

fn holding(now: Now) -> Turns {
    let does = Does {
        now,
        unanswered: None,
    };
    Turns {
        does: Loadable::Ready(vec![does]).into(),
        ..Turns::default()
    }
}

fn shown_by(work: &Mark, turns: &Turns) -> Shown {
    let mut shown = None;
    view::testing::lower(|cx: &mut Context<()>| {
        shown = Some(Shown::of(work, turns, "tech".into(), cx));
        div()
    });
    shown.expect("a mark")
}

#[test]
fn a_mark_stands_beside_the_message_it_answers_when_the_pane_draws_it() {
    let answering = work(1, Some(7));
    let drawn = |seq| seq == 7;
    assert_eq!(spot(&answering, None, drawn), Some(Spot::Beside(7)));
}

#[test]
fn a_mark_with_no_message_or_one_not_drawn_stands_at_the_end() {
    let fresh = work(1, None);
    let far = work(2, Some(3));
    let drawn = |seq| seq == 7;
    assert_eq!(spot(&fresh, None, drawn), Some(Spot::End));
    assert_eq!(spot(&far, None, drawn), Some(Spot::End));
}

#[test]
fn a_thread_pane_shows_only_its_own_thread_at_its_end() {
    let in_it = work(1, Some(7));
    let elsewhere = work(2, Some(8));
    let whole = work(3, None);
    let drawn = |_| true;
    assert_eq!(spot(&in_it, Some(7), drawn), Some(Spot::End));
    assert_eq!(spot(&elsewhere, Some(7), drawn), None);
    assert_eq!(spot(&whole, Some(7), drawn), None);
}

#[test]
fn each_state_of_a_turn_reads_as_its_own_words() {
    let read = |state| Doing::of(&state, None).words();
    assert_eq!(read(ActivityState::Preparing), "thinking");
    assert_eq!(read(ActivityState::Answering), "writing");
    assert_eq!(read(ActivityState::Waiting), "waiting");
    assert_eq!(read(ActivityState::Retrying), "retrying");
    assert_eq!(read(ActivityState::Stopped), "stopped");
}

#[test]
fn every_state_but_stopped_is_under_way_and_moves() {
    let under_way = |state| Doing::of(&state, None).under_way();
    assert!(under_way(ActivityState::Preparing));
    assert!(under_way(ActivityState::Tools));
    assert!(under_way(ActivityState::Held));
    assert!(!under_way(ActivityState::Stopped));
}

#[test]
fn a_running_tool_reads_as_it_is_said_with_how_many_tools_the_turn_called() {
    let so_far = turn(9, "searching code", Some(ToolKind::Looks));
    let doing = Doing::of(&ActivityState::Tools, Some(&so_far));
    assert_eq!(
        doing,
        Doing::Tool {
            words: "searching code".into(),
            nth: 9,
            kind: Some(ToolKind::Looks),
            icon: None,
        }
    );
    assert_eq!(doing.words(), "searching code · tool 9");
    assert_eq!(doing.kind(), Some(ToolKind::Looks));
}

#[test]
fn running_tools_before_the_turn_is_told_reads_as_running_a_tool() {
    assert_eq!(
        Doing::of(&ActivityState::Tools, None).words(),
        "running a tool"
    );
}

#[test]
fn a_turn_no_computer_has_taken_says_so_with_and_without_its_mark() {
    let says = |computer: Option<&str>| {
        let on_its_way = Turn {
            is_on_its_way: true,
            computer: computer.map(str::to_owned),
            ..turn(0, "reaching its computer", None)
        };
        let by_its_mark = Doing::of(&ActivityState::Preparing, Some(&on_its_way));
        assert_eq!(by_its_mark, Doing::at_work(Some(&on_its_way)));
        by_its_mark.words()
    };
    assert_eq!(says(None), "reaching its computer");
    let named = says(Some("Ada's laptop"));
    assert_eq!(named, "waiting for its computer, Ada's laptop");
    let begun = turn(0, "", None);
    let begun = Doing::of(&ActivityState::Preparing, Some(&begun));
    assert_eq!(begun, Doing::Thinking);
}

#[test]
fn a_kind_named_later_keeps_the_words_and_draws_no_picture() {
    let later = turn(3, "weighing a parcel", Some(ToolKind::Other(9)));
    let doing = Doing::of(&ActivityState::Tools, Some(&later));
    assert_eq!(doing.words(), "weighing a parcel · tool 3");
    let picture = doing
        .kind()
        .map(|kind| picture::of(kind, view::Rems(1.), &Theme::light()));
    assert!(matches!(picture, Some(None)));
}

#[test]
fn a_mark_says_whose_it_is_and_what_it_does() {
    let working = work(4, Some(7));
    let so_far = holding(runs_a_tool(turn(1, "reading a file", None)));
    let shown = shown_by(&working, &so_far);
    assert_eq!(shown.said(), "tech · reading a file · tool 1");
    assert_eq!((shown.conversation, shown.agent), (4, 21));
}

#[test]
fn a_post_being_written_shows_the_pencil_and_thinking_shows_no_picture() {
    let kind = |state| Doing::of(&state, None).kind();
    assert_eq!(kind(ActivityState::Answering), Some(ToolKind::Writes));
    assert_eq!(kind(ActivityState::Preparing), None);
    assert_eq!(kind(ActivityState::Tools), None);
}

#[test]
fn a_mark_wider_than_its_row_wraps_its_words_instead_of_running_past_it() {
    let running = turn(
        9,
        "reading every program this network runs and what each is for",
        None,
    );
    let calls = work(4, Some(7));
    let shown = shown_by(&calls, &holding(runs_a_tool(running)));
    let (node, styles, _) = view::testing::lower(|_: &mut Context<()>| {
        under(
            "row",
            [mark("mark", &shown, &Theme::light(), &design::TOUCH)],
        )
    });
    let mut whole = div().max_w_full().min_w_0().flex_wrap();
    let whole = whole.style().clone();
    let look = |node: &view::wire::Node| styles[node.style().expect("a styled node")].clone();
    assert_eq!(look(&node).flex_wrap, whole.flex_wrap);
    let mark = &node.children()[0];
    assert_eq!(look(mark).max_size.width, whole.max_size.width);
    assert_eq!(look(mark).flex_shrink, None, "it shrinks to its row");
    assert_eq!(look(mark).text.white_space, None);
    let said = &mark.children()[1];
    assert_eq!(look(said).min_size.width, whole.min_size.width);
    let words = shown.doing.words();
    let mut holders = Vec::new();
    assert!(
        around(mark, &words, &mut holders),
        "the mark says {words:?}"
    );
    for holder in holders {
        let Some(style) = holder.style().map(|id| &styles[id]) else {
            continue;
        };
        let at = holder.key().unwrap_or("a box with no name");
        assert_eq!(style.size.height, None, "{at} cuts a second line");
        assert_eq!(style.max_size.height, None, "{at} cuts a second line");
        assert_eq!(style.text.white_space, None, "{at} keeps one line");
    }
}

fn around<'a>(
    node: &'a view::wire::Node,
    words: &str,
    holders: &mut Vec<&'a view::wire::Node>,
) -> bool {
    let holds = (node.text() == Some(words))
        | (node.children().iter()).any(|child| around(child, words, holders));
    if holds {
        holders.push(node);
    }
    holds
}

#[test]
fn a_work_link_names_the_conversation_by_its_number() {
    let link = work_link("garage#0a1b2c3d", "acme/agents", 21, 5280).unwrap();
    let parsed = ducklink::Link::parse(&link).unwrap();
    assert_eq!(parsed.program, "acme/agents");
    assert_eq!(agents_trait::link::of(&parsed.tail), Some((21, 5280)));
    assert_eq!(work_link("", "acme/agents", 21, 5280), None);
}

#[test]
fn a_held_message_reads_as_received_and_waiting_its_turn() {
    assert_eq!(Doing::of(&ActivityState::Held, None), Doing::Held);
    assert_eq!(Doing::Held.words(), "received, waiting its turn");
}

#[test]
fn a_turn_writes_only_where_its_post_goes_and_a_held_message_waits_beside_it() {
    let (here, elsewhere) = (work(4, Some(7)), work(4, Some(8)));
    let held = Mark {
        is_held: true,
        ..here.clone()
    };
    let turns = holding(Now {
        writes_at: here.at.clone(),
        ..runs_a_tool(turn(2, "reading a file", None))
    });
    assert_eq!(turns.doing(&here), Doing::Writing);
    assert_eq!(turns.doing(&elsewhere).words(), "reading a file · tool 2");
    assert_eq!(turns.doing(&held), Doing::Held);
}

#[test]
fn one_conversation_in_two_places_is_two_marks_and_in_one_place_is_one() {
    let working = work(4, None);
    let held = Mark {
        is_held: true,
        ..work(4, Some(7))
    };
    let moved_on = Mark {
        topic: Some("the next thing".into()),
        ..working.clone()
    };
    let another = work(5, None);
    assert_ne!(mark_key(&working), mark_key(&held));
    assert_eq!(mark_key(&working), mark_key(&moved_on));
    assert_ne!(mark_key(&working), mark_key(&another));
    assert_eq!(shown_by(&held, &Turns::default()).key, mark_key(&held));
}

fn works(conversation: u64) -> There {
    There::of(21, conversation)
}

fn rests(conversation: u64, waits_on: Option<On>) -> There {
    There {
        is_at_work: false,
        rests_since: Some(1_000 * conversation),
        waits_on,
        ..works(conversation)
    }
}

#[test]
fn a_session_waiting_on_a_stream_says_what_runs_but_not_that_it_began_when_last_heard_of() {
    let running = works(4);
    let now = Now {
        moved: Some(9_000),
        ..runs_a_tool(turn(1, "running a build", None))
    };
    assert_eq!(holding(now.clone()).since(&running), Some(9_000));
    let turns = holding(Now {
        does: Some(ActivityState::Waiting),
        ..now
    });
    assert_eq!(turns.in_session(&running).act(), "running a build");
    assert_eq!(turns.moved(&running), Some(9_000));
    assert_eq!(turns.since(&running), None);
    assert_eq!(turns.since(&rests(4, None)), Some(4_000));
}

fn standing(stage: Stage) -> Standing {
    Standing { stage, since: 500 }
}

fn said(owner: Option<Stage>, there: &[There]) -> Option<String> {
    let owner = owner.map(standing);
    let there: Vec<&There> = there.iter().collect();
    stood_as(owner.as_ref(), Some(&there))
}

fn stood_as(owner: Option<&Standing>, there: Option<&[&There]>) -> Option<String> {
    let stood = Stood::of(owner, there, &Turns::default())?;
    Some(line_of(&stood).words())
}

fn line_of(stood: &Stood) -> Line {
    let mut names = Names {
        account: &mut |account| match account {
            18 => "eddy".into(),
            _ => "tech".into(),
        },
        waits: &Waits::default(),
    };
    Line::of(stood, &mut names, |_| Wearer::unknown(), None)
}

#[test]
fn what_a_wait_is_on_said_anew_is_no_move_in_any_language_nor_is_the_language() {
    let stands = |stands| {
        line_of(&Stood {
            stands,
            since: Some(500),
        })
    };
    let waits_on = |hold| stands(Stands::Held(hold));
    for language in ["en", "ko"] {
        Speech::brought(language).saying(|| {
            let by_its_path = waits_on(Hold::Words("payments/12".into()));
            let by_its_title = waits_on(Hold::Words("payments #12 · Refunds".into()));
            assert!(by_its_title.stands_as(&by_its_path));
            assert!(waits_on(Hold::Account(18)).stands_as(&by_its_path));
            assert!(waits_on(Hold::Until(60_000)).stands_as(&by_its_path));
            assert!(!stands(Stands::Stopped).stands_as(&by_its_path));
        });
    }
    let read_in = |language| Speech::brought(language).saying(|| waits_on(Hold::Account(18)));
    assert!(read_in("ko").stands_as(&read_in("en")));
}

fn a_change() -> On {
    On::Words("programs #2024".into())
}

#[test]
fn a_thing_under_way_stands_as_whoever_works_there_then_what_it_waits_on_then_stopped() {
    let under_way = || Some(Stage::UnderWay);
    let working = works(1);
    let asked = rests(2, Some(On::Account(18)));
    let both = [working, asked.clone()];
    assert_eq!(said(under_way(), &both).unwrap(), "tech · thinking");
    assert_eq!(said(under_way(), &[asked]).unwrap(), "Waiting on eddy");
    let resting = rests(3, None);
    assert_eq!(
        said(under_way(), &[resting]).unwrap(),
        "Stopped Nothing says what this waits on."
    );
}

#[test]
fn what_a_program_says_holds_it_comes_before_an_idle_agents_wait_and_over_before_all() {
    let on_eddy = Stage::Waiting {
        on: On::Account(18),
    };
    let idle = [rests(1, Some(a_change()))];
    assert_eq!(said(Some(on_eddy), &idle).unwrap(), "Waiting on eddy");
    assert_eq!(
        said(Some(Stage::UnderWay), &idle).unwrap(),
        "Waiting on programs #2024"
    );
    let done = Stage::Over {
        word: "Done".into(),
        tone: store::standings::Tone::Good,
    };
    let working = [works(1)];
    assert_eq!(said(Some(done), &working).unwrap(), "Done");
}

#[test]
fn until_it_is_said_who_is_there_a_thing_under_way_stands_as_nothing() {
    let stands = |stage| stood_as(Some(&standing(stage)), None);
    assert_eq!(stands(Stage::UnderWay), None);
    let on_eddy = Stage::Waiting {
        on: On::Account(18),
    };
    assert_eq!(stands(on_eddy).unwrap(), "Waiting on eddy");
}

#[test]
fn a_link_whose_program_says_no_standing_stands_only_while_an_agent_works_there() {
    let working = [works(1)];
    assert_eq!(said(None, &working).unwrap(), "tech · thinking");
    let waiting = [rests(1, Some(a_change()))];
    assert_eq!(said(None, &waiting), None);
    assert_eq!(said(None, &[]), None);
}

#[test]
fn a_session_alone_can_name_a_wait_but_cannot_establish_a_stop() {
    let turns = Turns::default();
    let on = |row: There| Stood::sessions(None, Some(&[&row]), &turns);
    assert_eq!(on(rests(1, None)), None);
    let waiting = on(rests(1, Some(On::Account(18)))).unwrap();
    assert!(waiting.waits_on(18));
    let owner = standing(Stage::UnderWay);
    assert_eq!(Stood::sessions(Some(&owner), None, &turns), None);
}

#[test]
fn a_standing_waits_on_the_account_whose_move_it_is() {
    let stood = |on| {
        let row = rests(1, Some(on));
        let under_way = standing(Stage::UnderWay);
        Stood::of(Some(&under_way), Some(&[&row]), &Turns::default()).unwrap()
    };
    assert!(stood(On::Accounts(vec![15, 18])).waits_on(18));
    assert!(!stood(a_change()).waits_on(18));
    let on_eddy = standing(Stage::Waiting {
        on: On::Account(18),
    });
    let stood = Stood::of(Some(&on_eddy), Some(&[]), &Turns::default()).unwrap();
    assert!(stood.waits_on(18));
    assert!(!stood.waits_on(15));
}

#[test]
fn a_card_holds_the_icon_its_tool_says_or_one_for_the_kind_of_act() {
    let runs = |kind, icon: Option<&str>| Doing::Tool {
        words: String::new(),
        nth: 1,
        kind,
        icon: icon.map(str::to_owned),
    };
    assert_eq!(Doing::Thinking.drawn_as(), "brain");
    assert_eq!(runs(Some(ToolKind::Looks), None).drawn_as(), "search");
    assert_eq!(runs(Some(ToolKind::Writes), None).drawn_as(), "pencil");
    assert_eq!(runs(None, None).drawn_as(), "square-terminal");
    let its_own = runs(Some(ToolKind::Looks), Some("git-branch"));
    assert_eq!(its_own.drawn_as(), "git-branch");
}
