//! A view-wire scenario played for one seat over the fake host: the host's items go to the view's
//! subscriptions, the seat's calls are looked for, in order, among the requests it sent, and what
//! the recorded host did not list is refused `unknown_request`.
use super::TestAppContext;
use crate::methods;
use crate::wire::scenario::{self, Line, Scenario, Seat};

pub struct Replay<'a> {
    scenario: &'a Scenario,
    seat: Seat,
    next: usize,
    sent: usize,
}

impl<'a> Replay<'a> {
    pub fn new(cx: &TestAppContext, scenario: &'a Scenario, seat: Seat) -> Self {
        let hosted = scenario.hosted(seat).unwrap_or_else(|| {
            panic!(
                "{}: no `methods` line records what the host answered {seat:?}",
                scenario.name
            )
        });
        cx.host().refuse_unlisted(&hosted);
        cx.host()
            .handle::<methods::HostMethods>(move |()| Ok(hosted.clone()));
        Self {
            scenario,
            seat,
            next: 0,
            sent: 0,
        }
    }

    pub fn until(&mut self, cx: &mut TestAppContext, kind: &str) {
        let scenario = self.scenario;
        while let Some(line) = scenario.lines.get(self.next) {
            let due = matches!(line, Line::Call { seat, kind: called, .. } if *seat == self.seat && called.kind == kind);
            if due {
                return;
            }
            self.play(cx, line);
        }
        panic!(
            "{}: {:?} makes no call `{kind}` past where the replay is",
            scenario.name, self.seat
        );
    }

    pub fn rest(&mut self, cx: &mut TestAppContext) {
        let scenario = self.scenario;
        while let Some(line) = scenario.lines.get(self.next) {
            self.play(cx, line);
        }
        cx.run_until_parked();
        let sent = cx.host().sent();
        let unlisted: Vec<&str> = (sent[self.sent.min(sent.len())..].iter())
            .map(|asked| asked.kind.as_str())
            .filter(|kind| scenario::kind(kind).is_some())
            .collect();
        assert!(
            unlisted.is_empty(),
            "{}: {:?} called {unlisted:?} after the scenario's last call",
            scenario.name,
            self.seat
        );
    }

    fn play(&mut self, cx: &mut TestAppContext, line: &Line) {
        self.next += 1;
        let name = &self.scenario.name;
        match line {
            Line::Item { seat, kind, item } if *seat == self.seat => {
                let payload = kind
                    .item(item, &|window| window)
                    .expect("a scenario's item encodes");
                assert!(
                    cx.host().send_raw(kind.kind, None, payload),
                    "{name}: no subscription of {seat:?} to `{}` is open to hear {item}",
                    kind.kind
                );
                cx.run_until_parked();
            }
            Line::Call {
                seat,
                kind,
                request,
            } if *seat == self.seat => {
                cx.run_until_parked();
                let payload = kind.request(request).expect("a scenario's request encodes");
                let sent = cx.host().sent();
                let after = &sent[self.sent.min(sent.len())..];
                let found = after
                    .iter()
                    .position(|asked| asked.kind == kind.kind && asked.payload == payload);
                let Some(at) = found else {
                    let kinds: Vec<&str> = after.iter().map(|asked| asked.kind.as_str()).collect();
                    panic!(
                        "{name}: {seat:?} did not call `{} {request}`; after its last call it sent {kinds:?}",
                        kind.kind
                    );
                };
                let unlisted: Vec<&str> = (after[..at].iter())
                    .map(|asked| asked.kind.as_str())
                    .filter(|kind| scenario::kind(kind).is_some())
                    .collect();
                assert!(
                    unlisted.is_empty(),
                    "{name}: {seat:?} called {unlisted:?} before `{} {request}`, and the scenario lists none",
                    kind.kind
                );
                self.sent += at + 1;
            }
            _ => {}
        }
    }
}
