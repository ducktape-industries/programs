//! What harness notes of the frames a test keeps, and answers of them: the moments a person follows a
//! conversation by, the steps it had taken by a time, and the frame that said how a call ended.
use super::*;
use harness::{GistPart, GistTold, Moment, MomentKind, RefusedCall, StepsBy, WhenNoted};

type Kept<T> = abi::open::Open<T>;

fn kind_of(told: &GistTold) -> Option<MomentKind> {
    match told {
        GistTold::Asked(_) => Some(MomentKind::Asked),
        GistTold::Posted { .. } => Some(MomentKind::Posted),
        GistTold::CameBack { links, .. } => (!links.is_empty()).then_some(MomentKind::Made),
        GistTold::Refused { .. } => Some(MomentKind::Refused),
        GistTold::Ended { text } => text.is_some().then_some(MomentKind::Ended),
        GistTold::Called { .. } => None,
    }
}

fn frames(net: &Net, thread: u64) -> impl DoubleEndedIterator<Item = &Frame> {
    let own = net.frames.iter().filter(move |(of, _)| *of == thread);
    own.map(|(_, frame)| frame)
}

fn told(frame: &Frame) -> Vec<GistTold> {
    let gist = gist(frame).read().expect("a gist");
    gist.told.iter().filter_map(Kept::read).collect()
}

fn refused(net: &Net, thread: u64, frame: &Frame) -> Vec<RefusedCall> {
    let Body::Result {
        call,
        text,
        failed: true,
        ..
    } = &frame.body
    else {
        return Vec::new();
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
    let is_asked_for = |told: &GistTold| kind_of(told).is_some_and(|kind| kinds.contains(&kind));
    let newest = frames(net, thread).rev().filter(|frame| frame.seq < before);
    let every = newest.filter_map(|frame| {
        let told: Vec<GistTold> = told(frame).into_iter().filter(is_asked_for).collect();
        (!told.is_empty()).then(|| Moment {
            seq: frame.seq,
            time: frame.time,
            told: told.iter().map(Kept::of).collect(),
            refused: match kinds.contains(&MomentKind::Refused) {
                true => refused(net, thread, frame),
                false => Vec::new(),
            },
        })
    });
    let every: Vec<Moment> = every.collect();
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
            match told(frame).into_iter().filter(is_a_step).count() as u64 {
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
    let mut ends = frames(net, thread).filter(|frame| frame.body.ends() == Some(call));
    ends.next().cloned()
}
