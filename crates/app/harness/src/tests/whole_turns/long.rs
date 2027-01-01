//! A turn of hundreds of steps: harness writes it down while it goes on, so no run takes in more of it
//! than a page, and whoever reads it sees one piece of work. What a run takes is counted in rows, each at
//! the fuel core asks for it.
use super::*;
use crate::GistTold;

const STEPS: u64 = 2_000;
const TIDY: &str = "The garden is tidy.";
const MORE_THAN_TWO_PAGES: u64 = 60;
const FUEL_TO_WRITE_A_ROW: u64 = 100_000;
const FUEL_TO_READ_A_ROW: u64 = 10_000;
const FUEL_TO_PASS_A_ROW: u64 = 2_000;

/// A turn Ada asked for with "tidy the garden", and the place of its next block.
struct Long<'a> {
    world: &'a World,
    turn: Turn,
    place: Cell<u64>,
}

impl<'a> Long<'a> {
    fn begun(world: &'a World) -> Self {
        mentions(world, "m1", "tidy the garden");
        Long::taken(world, turn(&world.chain))
    }

    fn taken(world: &'a World, turn: Turn) -> Self {
        begins(&world.chain, &turn);
        Long {
            world,
            turn,
            place: Cell::new(1),
        }
    }

    fn next(&self, block: Block) -> Vec<acp::Event> {
        let place = self.place.get();
        self.place.set(place + 1);
        whole(&self.turn, place, block)
    }

    fn says(&self, block: Block) {
        let said = self.next(block);
        by_the_computer(&self.world.chain, acp::Op::Events(said));
    }

    fn steps_on(&self, named: &str) {
        for step in 0..MORE_THAN_TWO_PAGES {
            self.takes_a_step_of_its_own(&format!("{named}{step}"));
        }
    }

    fn takes_a_step_of_its_own(&self, id: &str) {
        self.says(a_step(id));
        self.says(a_step_is_over(id));
    }

    fn calls(&self, call: &str) {
        self.says(a_call(call, A_LIST, json!({})));
    }

    fn the_dearest_run_of_a_step(&self, step: u64) -> u64 {
        let chain = &self.world.chain;
        let thought = Block::Reasoning {
            text: "I read on. ".repeat(30),
            sealed: None,
        };
        let mut said = self.next(thought);
        if calls_us(step) {
            let call = name_of_a_step(step);
            said.extend(self.next(a_call(&call, A_LIST, json!({}))));
            let costs = [
                fuel_for_the_rows_of(chain, || by_the_computer(chain, acp::Op::Events(said))),
                fuel_for_the_rows_of(chain, || runs(chain, &call)),
                fuel_for_the_rows_of(chain, || has(chain, &self.turn, &call)),
            ];
            return costs.into_iter().max().unwrap();
        }
        let id = name_of_a_step(step);
        said.extend(self.next(a_step(&id)));
        said.extend(self.next(a_step_is_over(&id)));
        fuel_for_the_rows_of(chain, || by_the_computer(chain, acp::Op::Events(said)))
    }

    fn ends_saying(&self, words: &str) {
        let last = self.next(text(words));
        super::ends_saying(&self.world.chain, &self.turn, last, Usage::default(), None);
    }

    fn pages(&self) -> usize {
        let kept = kept(self.world).into_iter();
        kept.filter(Body::is_a_turn_that_goes_on_in_a_later_frame)
            .count()
    }
}

fn calls_us(step: u64) -> bool {
    step.is_multiple_of(3)
}

fn name_of_a_step(step: u64) -> String {
    match calls_us(step) {
        true => format!("c{step}"),
        false => format!("s{step}"),
    }
}

fn fuel_for_the_rows_of(chain: &MockChain, act: impl FnOnce()) -> u64 {
    let so_far = || {
        let of_each = [PROGRAM, acp::PROGRAM].map(|program| {
            let work = chain.host(program).borrow().work;
            (work.sets + work.deletes) * FUEL_TO_WRITE_A_ROW
                + work.gets * FUEL_TO_READ_A_ROW
                + work.scanned * FUEL_TO_PASS_A_ROW
        });
        of_each.into_iter().sum::<u64>()
    };
    let before = so_far();
    act();
    so_far() - before
}

fn kept(world: &World) -> Vec<Body> {
    use crate::state::FRAMES;
    let chain = &world.chain;
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let of_the_talk = FRAMES.prefix_of(&the_thread(world));
    let frames = FRAMES.walk(&ctx, of_the_talk).unwrap().frames();
    frames.map(|frame| frame.unwrap().body).collect()
}

fn steps_in(kept: &[Body]) -> Vec<String> {
    let said = kept.iter().filter_map(|body| match body {
        Body::Turn { said, .. } => Some(said),
        _ => None,
    });
    let steps = said.flatten().filter_map(|said| match said {
        Said::ToolUse { id, .. } | Said::ServerToolUse { id, .. } => Some(id.clone()),
        _ => None,
    });
    steps.collect()
}

fn results_in(kept: &[Body]) -> Vec<String> {
    let over = kept.iter().filter_map(Body::ends);
    over.map(str::to_owned).collect()
}

fn each_call_is_at_its_place(world: &World) {
    use crate::state::{CALL_POSITIONS, FRAMES};
    let chain = &world.chain;
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let thread = the_thread(world);
    let forming = crate::replies::read(&ctx, thread).unwrap();
    let forming = forming.map_or(Vec::new(), |partial| partial.said);
    let of_the_talk = FRAMES.prefix_of(&thread);
    let frames = FRAMES.walk(&ctx, of_the_talk).unwrap().frames();
    let frames: Vec<(u64, Body)> = frames
        .map(|frame| frame.unwrap())
        .map(|frame| (frame.seq, frame.body))
        .collect();
    let next = frames.last().map_or(1, |(seq, _)| seq + 1);
    let written = frames.into_iter().filter_map(|(seq, body)| match body {
        Body::Turn { said, .. } => Some((seq, said)),
        _ => None,
    });
    for (frame, said) in written.chain([(next, forming)]) {
        for (block, said) in (0u64..).zip(said) {
            let Said::ToolUse { id: call, .. } = said else {
                continue;
            };
            for call in [
                vec![call.clone()],
                crate::gather::calls_within(&ctx, thread, &call).unwrap(),
            ]
            .concat()
            {
                let at = CALL_POSITIONS.get(&ctx, &(thread, call.clone())).unwrap();
                assert_eq!(at, Some((frame, block)), "{call}");
            }
        }
    }
}

fn reads_as_the_answer(world: &World, words: &str) {
    let chain = &world.chain;
    let answer = posted(chain, the_thread(world));
    let words = ::conversations::parse_message(words);
    assert_eq!((answer.thread, answer.blocks), (Some(1), words));
    next_block(chain);
    assert!(turns_open(chain).is_empty(), "nothing is asked again");
    assert!(owed_lines(chain, world.agent).is_empty());
}

fn its_last_words_are_posted(chain: &MockChain) -> bool {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let calls = crate::state::CALLS.all(&ctx).unwrap();
    let mut calls = calls.iter().map(|((_, call), _)| call);
    calls.any(|call| crate::light::is_answer(call))
}

#[test]
fn no_run_takes_in_more_of_a_turn_however_long_it_goes_on() {
    let world = brought(&[A_LIST]);
    let chain = &world.chain;
    let long = Long::begun(&world);
    let of_a_hundred = |from: u64| {
        let steps = from..from + 100;
        steps
            .map(|step| long.the_dearest_run_of_a_step(step))
            .max()
            .unwrap()
    };
    let costs: Vec<u64> = (0..STEPS).step_by(100).map(of_a_hundred).collect();
    let end = fuel_for_the_rows_of(chain, || long.ends_saying(TIDY));
    let behind_it = fuel_for_the_rows_of(chain, || reads_as_the_answer(&world, TIDY));
    let as_at_first = costs[0] + costs[0] / 10;
    assert!(
        costs.iter().all(|cost| *cost <= as_at_first),
        "a step costs more as the turn goes on: {costs:?}"
    );
    assert!(end <= as_at_first, "{end} to end it, {costs:?} a step");
    assert!(behind_it <= as_at_first, "{behind_it} to answer");

    each_call_is_at_its_place(&world);
    let kept = kept(&world);
    let steps: Vec<String> = (0..STEPS).map(name_of_a_step).collect();
    assert!(steps_in(&kept) == steps, "each step once, in its order");
    let calls: Vec<String> = (0..STEPS)
        .filter(|step| calls_us(*step))
        .map(name_of_a_step)
        .collect();
    assert!(results_in(&kept) == calls, "each result once, in its order");
    in_thread(&world, "m2", 1, "and the pond?");
    let second = turn(chain);
    assert!(!second.told().contains(LISTED), "its agent had them all");
}

#[test]
fn a_long_turn_that_failed_keeps_what_it_did_and_says_why() {
    const WHY: &str = "Free usage limit reached";
    let world = brought(&[A_LIST]);
    let chain = &world.chain;
    let long = Long::begun(&world);
    long.steps_on("s");
    let failure = Failure::new(Class::Provider, WHY);
    let last = vec![event(&long.turn, &Says::Failed(failure))];
    let over = Over {
        model: acp::ITS_OWN_CHOICE.into(),
        stop: Stops::EndTurn,
        usage: Usage::default(),
        context: None,
    };
    ends_at(chain, &long.turn, last, over);
    assert_eq!(steps_in(&kept(&world)).len() as u64, MORE_THAN_TWO_PAGES);
    assert_eq!(notices(chain, the_thread(&world)), [WHY]);
}

#[test]
fn a_result_its_agent_takes_pages_later_or_never_is_told_once() {
    for takes_it in [true, false] {
        let world = brought(&[A_LIST]);
        let chain = &world.chain;
        let long = Long::begun(&world);
        long.calls("c1");
        long.steps_on("before");
        assert!(long.pages() > 1);
        assert!(!may_end(chain, &long.turn), "its call runs");
        runs(chain, "c1");
        assert!(returned(chain, &long.turn, "c1").is_some());
        assert!(!may_end(chain, &long.turn), "its result is to be taken");
        if takes_it {
            has(chain, &long.turn, "c1");
            assert!(may_end(chain, &long.turn));
        }
        long.steps_on("behind");
        long.ends_saying(TIDY);
        assert_eq!(results_in(&kept(&world)), ["c1"]);
        if takes_it {
            reads_as_the_answer(&world, TIDY);
            in_thread(&world, "m2", 1, "and the pond?");
        }
        let second = turn(chain);
        let told = second.told();
        assert_eq!(told.contains(LISTED), !takes_it, "{told}");
    }
}

#[test]
fn a_call_behind_the_end_of_a_page_is_waited_for_wherever_it_stands_then() {
    for (steps_before, beside_a_command) in [(20, true), (24, false), (25, false), (25, true)] {
        let world = brought(&[A_LIST, GATHER]);
        let chain = &world.chain;
        let long = Long::begun(&world);
        for step in 0..steps_before {
            long.takes_a_step_of_its_own(&format!("s{step}"));
        }
        if beside_a_command {
            long.says(a_step("a command left running"));
        }
        long.calls("c1");
        let two = [A_LIST, A_LIST].map(|tool| json!({ "tool": tool, "input": {} }));
        long.says(a_call("c2", GATHER, json!({ "calls": two })));
        next_block(chain);
        for more in ["second", "third"] {
            long.steps_on(more);
            each_call_is_at_its_place(&world);
            assert!(!may_end(chain, &long.turn), "its calls run");
        }
        assert!(long.pages() > 1);
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        let gathered = crate::gather::calls_within(&ctx, the_thread(&world), "c2").unwrap();
        assert_eq!(gathered.len(), 2);
    }
}

#[test]
fn parts_of_one_answer_stand_in_one_page() {
    for steps_before in 23..=25 {
        let world = brought(&[A_LIST, "post"]);
        let chain = &world.chain;
        let long = Long::begun(&world);
        for step in 0..steps_before {
            long.takes_a_step_of_its_own(&format!("s{step}"));
        }
        for call in ["c1", "c2", "c3"] {
            long.says(a_call(call, "post", in_its_thread()));
            runs(chain, call);
            has(chain, &long.turn, call);
        }
        long.steps_on("behind");
        let with_a_post = kept(&world).into_iter().filter(|body| match body {
            Body::Turn { said, .. } => said.iter().any(|said| matches!(said, Said::ToolUse { .. })),
            _ => false,
        });
        assert_eq!(with_a_post.count(), 1, "{steps_before} steps before");
    }
}

#[test]
fn a_piece_of_a_long_text_costs_no_more_for_those_before_it() {
    let world = brought(&[]);
    let chain = &world.chain;
    let long = Long::begun(&world);
    long.steps_on("s");
    let index = long.place.get();
    let opens = Says::Block {
        index,
        block: text("The garden"),
    };
    let lands = |says: &Says| {
        let piece = acp::Op::Events(vec![event(&long.turn, says)]);
        next_block(chain);
        fuel_for_the_rows_of(chain, || by_the_computer(chain, piece))
    };
    lands(&opens);
    let grows = Says::Delta {
        index,
        text: " is tidy, and so are its paths.".into(),
    };
    let costs: Vec<u64> = (0..300).map(|_| lands(&grows)).collect();
    let as_at_first = costs[1] + costs[1] / 10;
    assert!(
        costs[1..].iter().all(|cost| *cost <= as_at_first),
        "{costs:?}"
    );
}

#[test]
fn a_post_of_an_early_page_is_the_answer_unless_it_was_refused() {
    for (tools, is_refused) in [(&[A_LIST, "post"][..], false), (&[A_LIST][..], true)] {
        let world = brought(tools);
        let chain = &world.chain;
        let long = Long::begun(&world);
        long.says(a_call("c1", "post", in_its_thread()));
        if !is_refused {
            runs(chain, "c1");
        }
        has(chain, &long.turn, "c1");
        long.steps_on("s");
        assert!(long.pages() > 1);
        long.ends_saying(TIDY);
        assert_eq!(its_last_words_are_posted(chain), is_refused);
    }
}

#[test]
fn words_somebody_reads_stay_one_message_while_pages_are_written() {
    let world = brought(&[]);
    let chain = &world.chain;
    let long = Long::begun(&world);
    for step in 0..MORE_THAN_TWO_PAGES {
        long.says(text(&format!("I look at bed {step}.")));
        let note = written(chain, the_thread(&world)).expect("it is written");
        long.says(a_step(&format!("s{step}")));
        stands(&world, &note);
        long.says(a_step_is_over(&format!("s{step}")));
        stands(&world, &note);
    }
    assert!(long.pages() > 1);
    let note = written(chain, the_thread(&world)).expect("it is written");
    long.steps_on("quiet");
    assert!(long.pages() > 4);
    stands(&world, &note);
    long.ends_saying(TIDY);
    reads_as_the_answer(&world, TIDY);
}

#[test]
fn a_long_turn_that_broke_off_goes_on_from_its_pages() {
    let world = brought(&[]);
    let chain = &world.chain;
    let long = Long::begun(&world);
    long.says(text("I look at the beds."));
    let note = written(chain, the_thread(&world)).expect("it is written");
    long.steps_on("s");
    breaks_off(chain, &long.turn, long.place.get());
    let left = written(chain, the_thread(&world)).expect("its words stand");
    assert_eq!((&left.text, &left.place), (&note.text, &note.place));
    let second = Long::taken(&world, turn(chain));
    let told = second.turn.told();
    assert!(told.contains(GOES_ON), "{told}");
    assert!(!told.contains("tidy the garden"), "it heard that: {told}");
    second.ends_saying(TIDY);
    reads_as_the_answer(&world, TIDY);
}

#[test]
fn a_page_is_no_end_of_the_work() {
    let world = brought(&[]);
    let chain = &world.chain;
    let long = Long::begun(&world);
    long.steps_on("s");
    let ends = || {
        let told = super::super::gists::told(chain, the_thread(&world), 0);
        let told = told.into_iter().flatten();
        told.filter(|told| matches!(told, GistTold::Ended { .. }))
            .count()
    };
    assert!(long.pages() > 1);
    assert_eq!(ends(), 0);
    long.ends_saying(TIDY);
    assert_eq!(ends(), 1);
}
