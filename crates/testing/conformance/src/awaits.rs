//! The awaits role: a ticket for each call a parked frame waits on, and the answer each ticket
//! hands back to its frame through the host's resume. [`run`] checks every rule below.

use abi::Refusal;
use abi::kernel::awaits::{Call, FrameId, Read, TicketRow};
use abi::open::Open;
use awaits_role::{
    Answer, Awaited, AwaitedCall, BringTo, GoesOnAs, Op, OpenCall, Query, Reply, Ticket, WorkEnd,
};
use program::kernel::error_from;
use program::{Env, Error, MockHost, Origin, Principal, Program, Resumed, code};

use crate::{ask, env, execute, kernel, same_bytes};

pub trait Fixture {
    type Program: Program;

    fn host(&self) -> MockHost;
}

pub fn run(fixture: &impl Fixture) {
    the_role_is_the_first_variants(fixture);
    a_park_opens_a_ticket_for_each_call(fixture);
    only_the_called_program_resolves_its_ticket(fixture);
    a_resolve_hands_the_answer_to_the_frame(fixture);
    a_resolve_of_a_ticket_no_longer_open_does_nothing(fixture);
    a_close_drops_the_frames_tickets_alone(fixture);
    a_work_is_waited_for_from_its_first_answer_to_its_end(fixture);
}

const CALLER: &str = "caller";
const ASKED: &str = "oracle";
const OTHER: &str = "other";
const HEIGHT: u64 = 10;
const ABOUT: &str = "@ducktape-industries/forge/programs/change/7";

fn program() -> String {
    MockHost::role(abi::role::AWAITS)
}

fn from(origin: Origin, height: u64) -> Env {
    let sender = match origin {
        Origin::Root => Principal::Root,
        _ => Principal::Account(7),
    };
    env(&program(), height, origin, Some(sender))
}

fn by(sender: &str) -> Origin {
    Origin::Program(sender.into())
}

fn signed() -> Origin {
    Origin::Signed(b"anyone".to_vec())
}

fn park_op(frame: FrameId, calls: &[(Ticket, &str)]) -> abi::kernel::awaits::Ask {
    let calls = calls
        .iter()
        .map(|(ticket, target)| Call {
            ticket: *ticket,
            target: (*target).into(),
        })
        .collect();
    abi::kernel::awaits::Ask::Park {
        frame,
        program: CALLER.into(),
        calls,
    }
}

fn send<F: Fixture>(host: &MockHost, origin: Origin, height: u64, op: &Op) -> Result<(), Error> {
    host.attempt(|| execute::<F::Program>(host, from(origin, height), op))
}

fn kernel_send<F: Fixture>(
    host: &MockHost,
    height: u64,
    ask: abi::kernel::awaits::Ask,
) -> Result<(), Error> {
    let ask = abi::kernel::Ask::Awaits(ask);
    host.attempt(move || kernel::<F::Program>(host, from(Origin::Root, height), ask))
}

fn park<F: Fixture>(host: &MockHost, height: u64, frame: FrameId, calls: &[(Ticket, &str)]) {
    kernel_send::<F>(host, height, park_op(frame, calls))
        .unwrap_or_else(|e| panic!("awaits: the kernel parks frame {frame}: {e:?}"));
}

fn resolve<F: Fixture>(
    host: &MockHost,
    origin: Origin,
    ticket: Ticket,
    answer: Answer,
) -> Result<(), Error> {
    send::<F>(host, origin, HEIGHT, &Op::Resolve { ticket, answer })
}

fn row<F: Fixture>(host: &MockHost, ticket: Ticket) -> Option<TicketRow> {
    let read = abi::kernel::Read::Awaits(Read::Ticket { ticket });
    let env = from(Origin::Root, HEIGHT);
    let answer = <F::Program as Program>::kernel_read(&host.query(env), read)
        .unwrap_or_else(|e| panic!("awaits: the kernel reads ticket {ticket}: {e:?}"));
    let abi::kernel::awaits::Reply::Ticket(row) = abi::decode(&answer)
        .unwrap_or_else(|e| panic!("awaits: the answer to the kernel is no reply of its own: {e}"));
    assert_eq!(
        waiting::<F>(host, Awaited::Call(ticket)).is_some_and(|call| call.parked),
        row.is_some(),
        "awaits: whoever asks reads of ticket {ticket} what the kernel does"
    );
    row
}

fn waiting<F: Fixture>(host: &MockHost, on: Awaited) -> Option<OpenCall> {
    let asked = Query::Waiting { on };
    match ask::<F::Program, Reply>(host, &program(), HEIGHT, &asked) {
        Ok(Reply::Waiting(call)) => {
            call.map(|call| call.read().expect("awaits: a call reads as an OpenCall"))
        }
        other => panic!("awaits: {asked:?} answers Waiting, not {other:?}"),
    }
}

fn resumed(frame: FrameId, ticket: Ticket, answer: Answer) -> Resumed {
    Resumed {
        frame,
        ticket,
        answer: answer.map_err(error_from),
    }
}

#[track_caller]
fn refused_as(result: Result<(), Error>, code: &str, what: &str) {
    assert_eq!(
        result.map_err(|e| e.code),
        Err(code.into()),
        "awaits: {what} is refused {code}"
    );
}

pub fn the_role_is_the_first_variants<F: Fixture>(_: &F) {
    type M<F> = <F as Fixture>::Program;
    let m = program();
    for op in [
        Op::Resolve {
            ticket: 1,
            answer: Ok(b"42".to_vec()),
        },
        Op::Resolve {
            ticket: 2,
            answer: Err(Refusal::new(code::NOT_FOUND, "no such pair")),
        },
    ] {
        same_bytes::<<M<F> as Program>::Op>(&m, "Op", &op);
    }
    for query in [
        Query::Waiting {
            on: Awaited::Call(1),
        },
        Query::Waiting {
            on: Awaited::Work {
                target: ASKED.into(),
                work: vec![1],
            },
        },
    ] {
        same_bytes::<<M<F> as Program>::Query>(&m, "Query", &query);
    }
    let call = OpenCall {
        ticket: 1,
        caller: CALLER.into(),
        target: ASKED.into(),
        opened: HEIGHT,
        parked: true,
        later: None,
    };
    for reply in [Reply::Waiting(Some(Open::of(&call))), Reply::Waiting(None)] {
        same_bytes::<<M<F> as Program>::Reply>(&m, "Reply", &reply);
    }
}

pub fn a_park_opens_a_ticket_for_each_call<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    park::<F>(&host, HEIGHT, 4, &[(1, ASKED), (2, OTHER)]);
    for (ticket, target) in [(1, ASKED), (2, OTHER)] {
        let opened = TicketRow {
            ticket,
            frame: 4,
            caller: CALLER.into(),
            target: target.into(),
            opened: HEIGHT,
        };
        assert_eq!(
            row::<F>(&host, ticket),
            Some(opened),
            "awaits: Park opens ticket {ticket} at the parking height"
        );
    }
    assert_eq!(
        row::<F>(&host, 3),
        None,
        "awaits: Park opens no other ticket"
    );
    assert_eq!(host.take_resumes(), [], "awaits: Park resumes nothing");
}

pub fn only_the_called_program_resolves_its_ticket<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    park::<F>(&host, HEIGHT, 4, &[(1, ASKED)]);
    for origin in [by(OTHER), by(CALLER), signed()] {
        let answered = resolve::<F>(&host, origin.clone(), 1, Ok(b"no".to_vec()));
        refused_as(
            answered,
            code::UNAUTHORIZED,
            &format!("Resolve from {origin:?}"),
        );
    }
    assert!(
        row::<F>(&host, 1).is_some(),
        "awaits: a refused Resolve keeps the ticket open"
    );
}

pub fn a_resolve_hands_the_answer_to_the_frame<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    park::<F>(&host, HEIGHT, 4, &[(1, ASKED), (2, ASKED)]);
    resolve::<F>(&host, by(ASKED), 1, Ok(b"42".to_vec()))
        .unwrap_or_else(|e| panic!("awaits: the called program resolves its ticket: {e:?}"));
    assert_eq!(
        host.take_resumes(),
        [resumed(4, 1, Ok(b"42".to_vec()))],
        "awaits: Resolve resumes the frame with the answer"
    );
    assert_eq!(
        row::<F>(&host, 1),
        None,
        "awaits: Resolve closes the ticket"
    );
    assert!(
        row::<F>(&host, 2).is_some(),
        "awaits: Resolve leaves the frame's other tickets open"
    );
    let refusal = Refusal::new(code::NOT_FOUND, "no such pair");
    resolve::<F>(&host, by(ASKED), 2, Err(refusal.clone()))
        .unwrap_or_else(|e| panic!("awaits: a refusal is an answer too: {e:?}"));
    assert_eq!(
        host.take_resumes(),
        [resumed(4, 2, Err(refusal))],
        "awaits: Resolve hands a refusal back as the call's refusal"
    );
}

pub fn a_resolve_of_a_ticket_no_longer_open_does_nothing<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    resolve::<F>(&host, by(ASKED), 7, Ok(vec![])).unwrap_or_else(|e| {
        panic!("awaits: a Resolve of a ticket never opened is no refusal: {e:?}")
    });
    park::<F>(&host, HEIGHT, 4, &[(1, ASKED)]);
    resolve::<F>(&host, by(ASKED), 1, Ok(vec![])).unwrap();
    host.take_resumes();
    resolve::<F>(&host, by(ASKED), 1, Ok(vec![]))
        .unwrap_or_else(|e| panic!("awaits: a second Resolve is no refusal: {e:?}"));
    assert_eq!(
        host.take_resumes(),
        [],
        "awaits: a Resolve of a ticket no longer open resumes nothing"
    );
}

pub fn a_close_drops_the_frames_tickets_alone<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    park::<F>(&host, HEIGHT, 4, &[(1, ASKED), (2, OTHER)]);
    park::<F>(&host, HEIGHT, 5, &[(3, ASKED)]);
    kernel_send::<F>(&host, HEIGHT, abi::kernel::awaits::Ask::Close { frame: 4 })
        .unwrap_or_else(|e| panic!("awaits: the kernel closes a frame: {e:?}"));
    assert_eq!(
        row::<F>(&host, 1),
        None,
        "awaits: Close drops the frame's tickets"
    );
    assert_eq!(
        row::<F>(&host, 2),
        None,
        "awaits: Close drops the frame's tickets"
    );
    assert!(
        row::<F>(&host, 3).is_some(),
        "awaits: Close keeps another frame's tickets"
    );
    assert_eq!(host.take_resumes(), [], "awaits: Close resumes nothing");
}

fn waits_for<F: Fixture>(host: &MockHost, work: &[u8]) -> Option<Ticket> {
    let on = Awaited::Work {
        target: ASKED.into(),
        work: work.to_vec(),
    };
    waiting::<F>(host, on).map(|call| call.ticket)
}

pub fn a_work_is_waited_for_from_its_first_answer_to_its_end<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    let work = b"merge 7".to_vec();
    let later = |ticket| Op::Later {
        ticket,
        work: work.clone(),
        about: Some(ABOUT.into()),
    };
    park::<F>(&host, HEIGHT, 4, &[(1, ASKED), (2, ASKED)]);
    send::<F>(&host, by(ASKED), HEIGHT, &later(1))
        .unwrap_or_else(|e| panic!("awaits: a call nobody asked the end of is let be: {e:?}"));
    assert_eq!(
        waits_for::<F>(&host, &work),
        None,
        "awaits: a work no call waits for is not waited for"
    );
    let hold = Op::Hold {
        call: AwaitedCall {
            program: ASKED.into(),
            ticket: 2,
        },
        to: BringTo::Me(vec![9]),
    };
    send::<F>(&host, by(CALLER), HEIGHT, &hold)
        .unwrap_or_else(|e| panic!("awaits: a program asks for the end of a call: {e:?}"));
    send::<F>(&host, by(ASKED), HEIGHT, &later(2)).unwrap();
    assert_eq!(
        waits_for::<F>(&host, &work),
        Some(2),
        "awaits: a call waits for the work its answer goes on with"
    );
    let goes_on = OpenCall {
        ticket: 2,
        caller: CALLER.into(),
        target: ASKED.into(),
        opened: HEIGHT,
        parked: true,
        later: Some(GoesOnAs {
            work: work.clone(),
            about: Some(ABOUT.into()),
        }),
    };
    assert_eq!(
        waiting::<F>(&host, Awaited::Call(2)),
        Some(goes_on.clone()),
        "awaits: a call says who called whom, when, and the work it goes on as"
    );
    resolve::<F>(&host, by(ASKED), 2, Ok(vec![])).unwrap();
    let answered = OpenCall {
        parked: false,
        ..goes_on
    };
    assert_eq!(
        waiting::<F>(&host, Awaited::Call(2)),
        Some(answered),
        "awaits: once answered, it waits for its end alone"
    );
    let end = Op::End {
        work: work.clone(),
        outcome: WorkEnd::done("merged"),
    };
    send::<F>(&host, by(ASKED), HEIGHT, &end)
        .unwrap_or_else(|e| panic!("awaits: the program that said later ends its work: {e:?}"));
    assert_eq!(
        waits_for::<F>(&host, &work),
        None,
        "awaits: a work that ended is waited for no longer"
    );
}
