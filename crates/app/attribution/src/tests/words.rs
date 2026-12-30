//! A notice reads finished: in the words the program that reported it gives it now.
use ::program::within::Sealed;

use super::*;
use abi::open::{Later, Open};

const WORDER: &str = "worder";
const RENAMED: &str = "worder-now";
const SAID: Item<String> = Item::new("said");
const THREAD: u64 = 12;

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Act {
    Tell(Box<::notifications_contract::Report>),
    Say(String),
    Draw(Box<::notifications_contract::Report>),
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Asked {
    Nothing,
    Words(Box<Change>),
    Drawn(Box<Change>),
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Answered {
    Words(Option<Words>),
    Drawn(Option<Open<Drawn>>),
}

struct Worder;

impl Program for Worder {
    const NAME: &'static str = WORDER;
    type Op = Act;
    type Query = Asked;
    type Reply = Answered;

    fn execute(ctx: &ExecCtx, op: Act) -> Result<(), Error> {
        match op {
            Act::Tell(report) => {
                let ask = WordsAsk { query: 1, reply: 0 };
                let told = Op::ReportWorded {
                    report: *report,
                    ask,
                };
                ctx.emit(PROGRAM, &told, Wanted::None);
            }
            Act::Say(said) => SAID.put(ctx, &said),
            Act::Draw(report) => {
                let ask = WordsAsk { query: 2, reply: 1 };
                let told = Op::ReportDrawn {
                    report: *report,
                    ask,
                };
                ctx.emit(PROGRAM, &told, Wanted::None);
            }
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Asked) -> Result<Answered, Error> {
        match query {
            Asked::Words(change) => Ok(Answered::Words(words_of(ctx, &change)?)),
            Asked::Drawn(change) => Ok(Answered::Drawn(words_of(ctx, &change)?.map(|words| {
                Open::from(Drawn {
                    said: Some(Open::from(made_of(words.title.clone()))),
                    words: Open::from(words),
                    thread: Later(Some(THREAD)),
                })
            }))),
            Asked::Nothing => Err(::program::invalid("only words")),
        }
    }
}

fn words_of(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    Ok(SAID.get(ctx)?.map(|title| Words {
        title,
        body: change.reason.said(),
        link: Some(format!("worder/{}", change.source.object.id())),
        filed: Some(Filed {
            program: WORDER.into(),
            item: change.source.object.id().to_owned(),
            title: "t".into(),
            conversation: None,
        }),
        leave: None,
        waits: false,
    }))
}

fn made_of(text: String) -> Said {
    Said {
        by: Some(2),
        room: None,
        text,
        picture: None,
        answer: Some(vec![7]),
        sealed: Later(None),
    }
}

fn worders() -> MockChain {
    let mut chain = chain();
    chain.seat::<Worder>(WORDER);
    chain.register(WORDER, 905);
    chain
}

fn act(chain: &MockChain, op: &Act) {
    chain.submit(signed(ADA), WORDER, op).unwrap();
}

fn worded(chain: &MockChain, seq: u64) -> Option<Worded> {
    let asked = asked_by(chain, signed(ADA), Query::Worded { seq });
    let Reply::Worded(worded) = asked.unwrap() else {
        panic!()
    };
    worded.map(|worded| *worded)
}

fn rung(revision: u64, relations: Vec<Noted>) -> Act {
    Act::Tell(Box::new(telling("t", revision, Actor::System, relations)))
}

#[test]
fn a_notice_reads_in_its_programs_words_as_they_are_when_it_is_read() {
    let chain = worders();
    act(&chain, &rung(1, vec![noted(1, Some(Strength::Alert))]));
    let read = worded(&chain, 1).unwrap();
    assert!(read.stands);
    assert_eq!(read.words, None, "its program has nothing to say of it");
    for title in ["first", "second"] {
        act(&chain, &Act::Say(title.into()));
        let words = worded(&chain, 1).unwrap().words.unwrap();
        assert_eq!(words.title, title);
        assert_eq!(words.link.as_deref(), Some("worder/t"));
    }
    let refused = asked_by(&chain, signed(b"nobody"), Query::Worded { seq: 1 });
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
}

fn made(chain: &MockChain, seq: u64) -> Option<(ProgramId, Said)> {
    let asked = asked_by(chain, signed(ADA), Query::Told { seq });
    let Reply::Told(Some(told)) = asked.unwrap() else {
        panic!("Told answers the notice");
    };
    let said = told.read().unwrap().said.0;
    said.map(|(program, said)| (program, said.read().unwrap()))
}

#[test]
fn a_notice_says_what_it_is_made_of_once_its_program_does() {
    let chain = worders();
    act(&chain, &Act::Say("first".into()));
    act(&chain, &rung(1, vec![noted(1, Some(Strength::Alert))]));
    assert_eq!(made(&chain, 1), None, "words alone");
    let later = telling("u", 1, Actor::System, vec![noted(1, Some(Strength::Alert))]);
    act(&chain, &Act::Draw(Box::new(later)));
    for seq in [1, 2] {
        let said = (WORDER.to_owned(), made_of("first".into()));
        assert_eq!(made(&chain, seq), Some(said));
        let words = worded(&chain, seq).unwrap().words.unwrap();
        assert_eq!(words.title, "first", "a reader of words alone reads them");
    }
}

#[test]
fn a_notice_its_program_words_nothing_of_still_reads_finished() {
    let chain = worders();
    let alert = vec![noted(1, Some(Strength::Alert))];
    let told = telling("t", 1, Actor::System, alert);
    let (kind, id) = (told.object.kind().to_owned(), told.object.id().to_owned());
    tell(&chain, told);
    let read = worded(&chain, 1).unwrap();
    assert!(read.stands);
    let source = read.notice.change.source.program.clone();
    let words = read
        .words
        .expect("the role words what its program does not");
    assert!(source.ends_with(&words.title), "{source}: {}", words.title);
    assert!(!words.title.contains('/') && !words.title.is_empty());
    assert!(
        words.body.ends_with(&format!(": {kind} {id}")),
        "{}",
        words.body
    );
    assert_eq!((words.link, words.filed), (None, None));
    assert_eq!(worded(&chain, 9), None);
}

#[test]
fn a_notice_whose_program_does_not_answer_reads_finished_too() {
    let chain = worders();
    let ask = WordsAsk { query: 9, reply: 0 };
    let report = telling("t", 1, Actor::System, vec![noted(1, Some(Strength::Alert))]);
    chain
        .submit(
            ::program::Origin::Program(WORDER.into()),
            PROGRAM,
            &Op::ReportWorded { report, ask },
        )
        .unwrap();
    let words = worded(&chain, 1).unwrap().words.unwrap();
    assert_eq!(words.title, WORDER);
}

#[test]
fn what_takes_a_notice_back_names_the_change_that_added_it() {
    let chain = worders();
    act(&chain, &Act::Say("Ada is calling".into()));
    act(&chain, &rung(1, vec![noted(1, Some(Strength::Ring))]));
    act(&chain, &rung(2, Vec::new()));
    assert!(!worded(&chain, 1).unwrap().stands);
    assert_eq!(worded(&chain, 1).unwrap().ends, None);
    assert_eq!(worded(&chain, 2).unwrap().ends, Some(1));
}

#[test]
fn a_renamed_programs_older_notices_are_asked_of_it_under_its_new_name() {
    let mut chain = worders();
    act(&chain, &Act::Say("before".into()));
    let told = telling("t", 1, Actor::System, vec![noted(1, Some(Strength::Alert))]);
    act(&chain, &Act::Draw(Box::new(told)));
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::words::renamed(&ctx, WORDER, "again").unwrap();
    crate::words::renamed(&ctx, "again", RENAMED).unwrap();
    chain.seat::<Worder>(RENAMED);
    chain.register(RENAMED, 906);
    chain
        .submit(signed(ADA), RENAMED, &Act::Say("after".into()))
        .unwrap();
    assert_eq!(worded(&chain, 1).unwrap().words.unwrap().title, "after");
    let (takes_the_answer, _) = made(&chain, 1).unwrap();
    assert_eq!(takes_the_answer, RENAMED);
}

#[test]
fn a_reader_built_before_a_new_kind_of_notice_still_reads_its_words() {
    let chain = worders();
    act(&chain, &rung(1, vec![noted(1, Some(Strength::Alert))]));
    act(&chain, &Act::Say("first".into()));
    let asked = asked_by(&chain, signed(ADA), Query::Told { seq: 1 });
    let Reply::Told(Some(told)) = asked.unwrap() else {
        panic!("Told answers the notice");
    };
    let today = told.read().unwrap();
    let whole = worded(&chain, 1).unwrap();
    let recorded = Told {
        at: Later(Some(0)),
        ..Told::from(whole.clone())
    };
    assert_eq!(today, recorded);
    let grown = |bytes: Vec<u8>| [bytes, abi::encode(&"a field added later")].concat();
    let words = grown(abi::encode(&whole.words.unwrap()));
    let later = Told {
        notice: Open::carried(vec![250; 3]),
        words: Some(Open::carried(words)),
        ..today
    };
    let told = Open::carried(grown(abi::encode(&later)));
    let answered = abi::encode(&Reply::Told(Some(told)));
    let Reply::Told(Some(read)) = abi::decode(&answered).unwrap() else {
        panic!("the answer still reads");
    };
    let read = read.read().unwrap();
    assert_eq!(read.notice.read(), None);
    assert!(read.stands);
    assert_eq!(read.words.unwrap().read().unwrap().title, "first");
}

fn draws(chain: &MockChain, id: &str, revision: u64, strength: Option<Strength>) {
    let relations = strength.map(|strength| noted(1, Some(strength)));
    let told = telling(id, revision, Actor::System, relations.into_iter().collect());
    act(chain, &Act::Draw(Box::new(told)));
}

/// The notices after `after`, how far the page went through them and whether there are more.
fn since(chain: &MockChain, after: u64, limit: Option<u64>) -> (Vec<Told>, u64, bool) {
    let asked = Query::ToldSince {
        recipient: 1,
        after,
        limit,
    };
    let Reply::ToldSince(page) = asked_by(chain, signed(ADA), asked).unwrap() else {
        panic!("ToldSince answers a page");
    };
    let told = page.items.into_iter().map(|told| told.read().unwrap());
    (told.collect(), page.through, page.more)
}

fn seqs(told: &[Told]) -> Vec<u64> {
    let seq = |told: &Told| told.notice.read().unwrap().change.seq;
    told.iter().map(seq).collect()
}

#[test]
fn what_an_account_was_told_is_read_finished_in_one_ask() {
    let chain = worders();
    act(&chain, &Act::Say("first".into()));
    draws(&chain, "taken-back", 1, Some(Strength::Alert));
    draws(&chain, "quiet", 1, Some(Strength::Quiet));
    draws(&chain, "stands", 1, Some(Strength::Ring));
    draws(&chain, "taken-back", 2, None);
    draws(&chain, "quiet-too", 1, Some(Strength::Quiet));
    let (told, through, more) = since(&chain, 0, None);
    assert_eq!(seqs(&told), [1, 3, 4], "a quiet one is told nowhere");
    assert_eq!((through, more), (5, false));
    let asked = asked_by(&chain, signed(ADA), Query::Told { seq: 3 });
    let Reply::Told(Some(alone)) = asked.unwrap() else {
        panic!("Told answers the notice");
    };
    assert_eq!(told[1], alone.read().unwrap(), "as it is answered alone");
    assert_eq!(told[1].thread.0, Some(THREAD));
    for ended in [&told[0], &told[2]] {
        assert!(!ended.stands);
        assert_eq!((&ended.words, &ended.said.0), (&None, &None));
    }
    assert_eq!(told[2].ends, Some(1));
    let nobody = Query::ToldSince {
        recipient: 1,
        after: 0,
        limit: None,
    };
    let refused = asked_by(&chain, signed(b"nobody"), nobody);
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn a_notice_says_when_its_change_was_recorded_however_late_it_is_read() {
    const EVENING: u64 = 1_700_000_000_000;
    const NIGHT: u64 = EVENING + 60_000;
    let chain = worders();
    act(&chain, &Act::Say("first".into()));
    chain.at(5, EVENING);
    draws(&chain, "taken-back", 1, Some(Strength::Alert));
    draws(&chain, "stands", 1, Some(Strength::Alert));
    chain.at(6, NIGHT);
    draws(&chain, "taken-back", 2, None);
    chain.at(9, EVENING + 40_000_000);
    let times = |told: &[Told]| -> Vec<Option<u64>> { told.iter().map(|told| told.at.0).collect() };
    let (told, ..) = since(&chain, 0, None);
    assert_eq!(times(&told), [Some(EVENING), Some(EVENING), Some(NIGHT)]);

    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::state::TIMES.remove(&ctx, &5);
    let (told, ..) = since(&chain, 0, None);
    assert_eq!(
        times(&told),
        [None, None, Some(NIGHT)],
        "a change recorded before its time was kept has none"
    );
}

#[test]
fn a_page_of_what_was_told_ends_at_its_limit_and_the_next_goes_on_from_there() {
    let chain = worders();
    for (id, strength) in [
        ("a", Strength::Alert),
        ("b", Strength::Quiet),
        ("c", Strength::Alert),
    ] {
        draws(&chain, id, 1, Some(strength));
    }
    let page = |after| {
        let (told, through, more) = since(&chain, after, Some(1));
        (seqs(&told), through, more)
    };
    assert_eq!(page(0), (vec![1], 1, true));
    assert_eq!(page(1), (vec![3], 3, false));
    assert_eq!(page(3), (vec![], 3, false));
}

#[test]
fn a_page_of_quiet_notices_alone_says_how_far_it_went() {
    let chain = worders();
    let walked = crate::words::WALKED;
    for n in 0..=walked {
        draws(&chain, &n.to_string(), 1, Some(Strength::Quiet));
    }
    assert_eq!(since(&chain, 0, None), (Vec::new(), walked, true));
    assert_eq!(since(&chain, walked, None), (Vec::new(), walked + 1, false));
}

fn by_the_trait(
    chain: &MockChain,
    origin: Origin,
    asked: &notifications_trait::Query,
) -> Result<notifications_trait::Reply, Error> {
    let sealed = Sealed::of::<notifications_trait::Op>(asked);
    chain.query_as(origin, PROGRAM, &sealed)
}

#[test]
fn whoever_begins_to_follow_an_account_reads_what_stands_and_the_number_to_go_on_after() {
    let chain = worders();
    act(&chain, &Act::Say("first".into()));
    draws(&chain, "taken-back", 1, Some(Strength::Alert));
    draws(&chain, "quiet", 1, Some(Strength::Quiet));
    draws(&chain, "stands", 1, Some(Strength::Ring));
    draws(&chain, "taken-back", 2, None);
    let asked = |after| notifications_trait::Query::Told {
        account: 1,
        after,
        limit: None,
    };
    let told = |after| {
        let notifications_trait::Reply::Told(page) =
            by_the_trait(&chain, signed(ADA), &asked(after)).unwrap()
        else {
            panic!("Told answers a page")
        };
        let told = page.items.into_iter().map(|told| told.read().unwrap());
        (seqs(&told.collect::<Vec<_>>()), page.through)
    };
    assert_eq!(told(None), (vec![3], 4));
    assert_eq!(told(Some(4)), (Vec::new(), 4));
    draws(&chain, "after", 1, Some(Strength::Alert));
    assert_eq!(told(Some(4)), (vec![5], 5));
    assert_eq!(told(Some(0)), since_by_its_own(&chain));
    for after in [None, Some(0)] {
        let refused = by_the_trait(&chain, signed(b"nobody"), &asked(after));
        assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    }
}

fn since_by_its_own(chain: &MockChain) -> (Vec<u64>, u64) {
    let (told, through, _) = since(chain, 0, None);
    (seqs(&told), through)
}
