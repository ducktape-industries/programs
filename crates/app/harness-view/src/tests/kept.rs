//! What harness notes of the frames a test keeps, and answers of them: the moments a person follows a
//! conversation by, the steps it had taken by a time, and the frame that said how a call ended.
use super::*;
use harness::{GistPart, GistTold, Moment, MomentKind, RefusedCall, StepsBy, WhenNoted};

type Kept<T> = abi::open::Open<T>;

fn kind_of(told: &GistTold) -> Option<MomentKind> {
    match told {
        GistTold::Asked(_) => Some(MomentKind::Asked),
        GistTold::Posted { .. } | GistTold::Nodded { .. } => Some(MomentKind::Posted),
        GistTold::Noted { .. } | GistTold::Noticed { .. } | GistTold::SummedUp => {
            Some(MomentKind::News)
        }
        GistTold::CameBack { ended_badly, .. } if !ended_badly.0.is_empty() => {
            Some(MomentKind::Refused)
        }
        GistTold::CameBack { links, .. } => (!links.is_empty()).then_some(MomentKind::Made),
        GistTold::Refused { .. } => Some(MomentKind::Refused),
        GistTold::Ended { text, .. } => text.is_some().then_some(MomentKind::Ended),
        GistTold::Called { .. } | GistTold::Unsent { .. } => None,
    }
}

fn frames(net: &Net, thread: u64) -> impl DoubleEndedIterator<Item = &Frame> {
    let own = net.frames.iter().filter(move |(of, _)| *of == thread);
    own.map(|(_, frame)| frame)
}

fn told(net: &Net, thread: u64, frame: &Frame) -> Vec<GistTold> {
    let gist = gist(net, thread, frame).read().expect("a gist");
    gist.told.iter().filter_map(Kept::read).collect()
}

fn refused(net: &Net, thread: u64, frame: &Frame) -> Vec<RefusedCall> {
    let (call, text) = match &frame.body {
        Body::Harness {
            notice: harness::HarnessNotice::Call { call, .. },
        } => {
            let Some(why) = net.stream_failures.get(call) else {
                return Vec::new();
            };
            (call, why)
        }
        Body::Result {
            call,
            text,
            failed: true,
            ..
        }
        | Body::Arrived {
            call,
            text,
            failed: true,
            ..
        }
        | Body::Refused {
            call,
            problem: text,
            ..
        } => (call, text),
        _ => return Vec::new(),
    };
    let said = frames(net, thread).flat_map(|frame| match &frame.body {
        Body::Turn { said, .. } => &said[..],
        _ => &[],
    });
    let made = said.filter_map(|said| match said {
        Said::ToolUse { id, name, .. } if id == call => Some(name.clone()),
        _ => None,
    });
    let refused = made.map(|tool| RefusedCall {
        part: GistPart {
            call: call.clone(),
            nth: 0,
        },
        doing: tool.replace('_', " "),
        tool,
        kind: None,
        why: text.clone(),
    });
    refused.collect()
}

pub(super) fn when_noted<T>(net: &Net, thread: u64, answer: T) -> WhenNoted<T> {
    match net.unnoted.contains(&thread) {
        true => WhenNoted::NotYet,
        false => WhenNoted::Noted(answer),
    }
}

pub(super) fn moments(
    net: &Net,
    thread: u64,
    kinds: &[MomentKind],
    asked: &harness::PageRequest,
) -> harness::PageRows<Kept<Moment>> {
    let before = asked.after.as_ref().map_or(u64::MAX, |after| {
        abi::decode(after).expect("a cursor of Moments")
    });
    let selected_kind = |told: &GistTold| kind_of(told).is_some_and(|kind| kinds.contains(&kind));
    let mut every = Vec::<Moment>::new();
    let mut work = harness::Work::default();
    let mut at_work = false;
    for frame in frames(net, thread) {
        let all = told(net, thread, frame);
        let alarm = matches!(frame.body, Body::Refused { .. }) && kinds.contains(&MomentKind::News);
        let is_asked_for = |one: &GistTold| alarm || selected_kind(one);
        let attempted = |at: usize| {
            matches!(
                all.get(at + 1),
                Some(GistTold::Unsent { .. } | GistTold::Nodded { .. })
            )
        };
        let first = (0..all.len())
            .find(|&at| is_asked_for(&all[at]) || attempted(at))
            .unwrap_or(all.len());
        let calls = |range: std::ops::Range<usize>| {
            range
                .filter(|&at| matches!(all[at], GistTold::Called { .. }) && !attempted(at))
                .count() as u64
        };
        if !every.is_empty() {
            work.until = frame.time;
            for one in &all {
                if let GistTold::CameBack { ended_badly, .. } = one {
                    work.failed += ended_badly.0.len() as u64;
                }
            }
            work.others += calls(0..first);
            match &frame.body {
                Body::Turn { said, stop, .. } => {
                    for piece in said {
                        match piece {
                            Said::Thinking { text, .. } if !text.trim().is_empty() => {
                                work.thoughts += 1
                            }
                            Said::Text(_) if *stop != Stop::EndTurn => work.thoughts += 1,
                            _ => {}
                        }
                    }
                }
                Body::Harness { notice } if notice.guides() => work.guided += 1,
                Body::Result { failed: true, .. } | Body::Arrived { failed: true, .. } => {
                    work.refused += 1
                }
                _ => {}
            }
        }
        let selected: Vec<_> = all
            .iter()
            .filter(|one| is_asked_for(one))
            .map(Kept::of)
            .collect();
        if !selected.is_empty() {
            if let Some(last) = every.last_mut() {
                last.work.0 = Some(Kept::of(&work));
            }
            work = harness::Work::default();
            every.push(Moment {
                seq: frame.seq,
                time: frame.time,
                told: selected,
                refused: refused(net, thread, frame),
                work: abi::open::Later(None),
                came_at_work: abi::open::Later(at_work),
            });
        }
        if !every.is_empty() {
            work.others += calls(first..all.len());
        }
        at_work = match &frame.body {
            Body::Turn { stop, .. } => *stop != Stop::EndTurn,
            Body::Heard { .. } | Body::Post { .. } => true,
            _ => at_work,
        };
    }
    if let Some(last) = every.last_mut() {
        last.work.0 = Some(Kept::of(&work));
    }
    let every: Vec<_> = every
        .into_iter()
        .rev()
        .filter(|one| one.seq < before)
        .collect();
    let limit = asked.limit() as usize;
    let page = &every[..limit.min(every.len())];
    let is_more = every.len() > page.len();
    harness::PageRows {
        items: page.iter().map(Kept::of).collect(),
        next: page
            .last()
            .filter(|_| is_more)
            .map(|last| abi::encode(&last.seq)),
    }
}

pub(super) fn steps_at(net: &Net, thread: u64, times: &[u64]) -> Vec<Kept<StepsBy>> {
    let by = |time: u64| {
        let then = frames(net, thread).filter(|frame| frame.time <= time);
        then.fold(StepsBy::default(), |by, frame| {
            let is_a_step =
                |told: &GistTold| matches!(told, GistTold::Called { .. } | GistTold::Posted { .. });
            match told(net, thread, frame)
                .into_iter()
                .filter(is_a_step)
                .count() as u64
            {
                0 => by,
                taken => StepsBy {
                    steps: by.steps + taken,
                    frame: frame.seq,
                },
            }
        })
    };
    times.iter().map(|time| Kept::of(&by(*time))).collect()
}

pub(super) fn call_end(net: &Net, thread: u64, call: &str) -> Option<Frame> {
    frames(net, thread)
        .rfind(|frame| match &frame.body {
            Body::Harness {
                notice:
                    harness::HarnessNotice::Call {
                        call: of,
                        said: harness::CallSaid::Ended { .. },
                        ..
                    },
            } => of == call,
            body => body.ends() == Some(call),
        })
        .cloned()
}
