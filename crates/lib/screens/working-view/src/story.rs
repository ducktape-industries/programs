//! What a conversation's agent did, folded from the gists `agents` tells one frame at a time, so what was read
//! is kept: the steps it took and what it posted on the way, and the story of any stretch of them.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use agents_trait::{CallPart, Gist, Told, ToolKind};

use crate::Doing;

/// One call it made, in its tool's words. `over` once it came back, with the duck:// links it
/// answered where it writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    seq: u64,
    part: CallPart,
    pub doing: String,
    pub kind: Option<ToolKind>,
    over: bool,
    refused: bool,
    links: Vec<String>,
    time: u64,
}

impl Step {
    fn ends(&mut self, is_refused: bool, links: &[String]) {
        if !self.over {
            self.links = links.to_vec();
        }
        self.over = true;
        self.refused |= is_refused;
    }
}

/// What it posted, by the message's id, and how many steps came before it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Post {
    seq: u64,
    part: CallPart,
    message: String,
    time: u64,
    after: usize,
}

/// A thing it did, and how many times.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Did {
    pub doing: String,
    pub kind: Option<ToolKind>,
    pub times: u64,
}

impl Did {
    pub fn words(&self) -> String {
        let doing = view::design::capital(&self.doing);
        match self.times {
            1 => doing,
            times => say!(doing_times_times, doing, times),
        }
    }
}

/// The steps between two moments of a conversation, in the order they were taken, and when the last
/// of them was over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Led {
    pub steps: Vec<Step>,
    pub until: u64,
}

/// The duck:// links these steps answered where they wrote, in order, each once.
pub fn made(steps: &[Step]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let links = steps.iter().flat_map(|step| &step.links);
    links.filter(|link| seen.insert(*link)).cloned().collect()
}

/// Whether each of `steps` has ended.
pub fn are_over(steps: &[Step]) -> bool {
    steps.iter().all(|step| step.over)
}

/// When the call was made that still runs and that `doing` says, the newest of them where it runs more
/// than once.
pub fn began(steps: &[Step], doing: &Doing) -> Option<u64> {
    let Doing::Tool { words, .. } = doing else {
        return None;
    };
    let mut newest_first = steps.iter().rev();
    let running = newest_first.find(|step| !step.over && step.doing == *words)?;
    Some(running.time)
}

/// How many of `steps` were taken, a refused one left out.
pub fn taken(steps: &[Step]) -> u64 {
    steps.iter().filter(|step| !step.refused).count() as u64
}

/// The steps that are over, one made again right after itself counted on the same row.
pub fn runs(steps: &[Step]) -> Vec<Did> {
    let mut runs: Vec<Did> = Vec::new();
    for step in steps.iter().filter(|step| step.over && !step.refused) {
        let again = runs.last_mut().filter(|last| last.doing == step.doing);
        match again {
            Some(last) => last.times += 1,
            None => runs.push(first(step)),
        }
    }
    runs
}

/// Every step by what it did, in the order each was first done.
pub fn totals(steps: &[Step]) -> Vec<Did> {
    let mut totals: Vec<Did> = Vec::new();
    for step in steps.iter().filter(|step| !step.refused) {
        let known = totals.iter_mut().find(|did| did.doing == step.doing);
        match known {
            Some(did) => did.times += 1,
            None => totals.push(first(step)),
        }
    }
    totals
}

fn first(step: &Step) -> Did {
    Did {
        doing: step.doing.clone(),
        kind: step.kind,
        times: 1,
    }
}

/// What the frames folded so far tell, and the seq of the frame to fold next.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stories {
    pub next: u64,
    steps: Vec<Step>,
    posts: Vec<Post>,
    /// When it last moved.
    until: u64,
    made_before: BTreeMap<String, End>,
}

/// How a call ended that no frame folded told of, as it was made before the first of them: the links
/// it answered, and which of its parts were refused where any was, no part named where all were.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct End {
    links: Vec<String>,
    refused: Option<Vec<u32>>,
}

fn is_refused(part: u32, parts: &[u32]) -> bool {
    parts.is_empty() || parts.contains(&part)
}

impl Stories {
    pub fn of(gists: &[Gist]) -> Stories {
        let mut stories = Stories::default();
        stories.fold(gists);
        stories
    }

    /// The message ids of everything it posted, wherever it did.
    pub fn posted(&self) -> impl Iterator<Item = &String> {
        self.posts.iter().map(|post| &post.message)
    }

    pub fn has_posted(&self, message: &str) -> bool {
        self.post(message).is_some()
    }

    fn post(&self, message: &str) -> Option<&Post> {
        self.posts.iter().find(|post| post.message == message)
    }

    /// The steps taken from its post `after` on, else, where no frame folded told of that, from
    /// `since` (ms) on, up to its post `to`, or to now where that is none. What it was asked or
    /// posted elsewhere on the way cuts nothing. None where no frame folded told of `to`.
    pub fn led(&self, after: Option<&str>, since: u64, to: Option<&str>) -> Option<Led> {
        let (to, until) = match to {
            Some(message) => {
                let post = self.post(message)?;
                (post.after, post.time)
            }
            None => (self.steps.len(), self.until),
        };
        let from = self.from(after, since);
        let steps = self.steps.get(from..to).unwrap_or_default().to_vec();
        Some(Led { steps, until })
    }

    fn from(&self, after: Option<&str>, since: u64) -> usize {
        match after.and_then(|message| self.post(message)) {
            Some(post) => post.after,
            None => self.steps.partition_point(|step| step.time < since),
        }
    }

    pub fn since(&self, after: Option<&str>, since: u64) -> &[Step] {
        &self.steps[self.from(after, since)..]
    }

    /// Ends in `steps`, read earlier, the calls that a frame folded here says ended. One that was
    /// over may be refused yet, as a write is that was acknowledged before it landed.
    pub fn end(&self, steps: &mut [Step]) {
        for step in steps.iter_mut() {
            let held = self.steps.iter().find(|held| held.part == step.part);
            if let Some(held) = held.filter(|held| held.over) {
                step.ends(held.refused, &held.links);
            }
            if let Some(end) = self.made_before.get(&step.part.call) {
                let refused = end.refused.as_ref();
                let is_refused = refused.is_some_and(|parts| is_refused(step.part.nth, parts));
                step.ends(is_refused, &end.links);
            }
        }
    }

    pub fn fold(&mut self, gists: &[Gist]) {
        self.extend(gists);
    }

    fn extend(&mut self, gists: &[Gist]) -> bool {
        let mut changed = false;
        let next = self.next;
        for gist in gists.iter().filter(|gist| gist.seq >= next) {
            self.next = gist.seq + 1;
            let told = gist.told.iter().filter_map(Open::read);
            for told in told {
                changed |= !matches!(told, Told::Asked | Told::Spoke);
                self.one(gist.seq, gist.time, told);
            }
        }
        changed
    }

    /// Keep one page and the calls still out, and say whether anything but the time and cursor moved.
    pub fn fold_latest(&mut self, gists: &[Gist], page: u64) -> bool {
        let changed = self.extend(gists);
        let first = self.next.saturating_sub(page);
        let before = self.steps.len();
        self.steps.retain(|step| step.seq >= first || !step.over);
        let dropped = before - self.steps.len();
        let posts = self.posts.len();
        self.posts.retain(|post| post.seq >= first);
        for post in &mut self.posts {
            post.after -= dropped;
        }
        self.made_before.clear();
        changed || dropped > 0 || self.posts.len() != posts
    }

    fn one(&mut self, seq: u64, time: u64, told: Told) {
        match told {
            Told::Asked | Told::Spoke => {}
            Told::Called { part, doing, kind } => self.steps.push(Step {
                seq,
                part,
                doing,
                kind,
                over: false,
                refused: false,
                links: Vec::new(),
                time,
            }),
            Told::Posted { part, message } => self.posts.push(Post {
                seq,
                part,
                message,
                time,
                after: self.steps.len(),
            }),
            Told::CameBack { call, links } => {
                if !self.has_made(&call) {
                    self.made_before
                        .entry(call)
                        .or_default()
                        .links
                        .extend(links);
                    return;
                }
                let mut links = links;
                let steps = self.steps.iter_mut();
                for step in steps.filter(|step| step.part.call == call) {
                    step.over = true;
                    step.links.append(&mut links);
                }
            }
            Told::Refused { call, parts } => {
                if !self.has_made(&call) {
                    self.made_before.entry(call).or_default().refused = Some(parts);
                    return;
                }
                let refused = |part: &CallPart| part.call == call && is_refused(part.nth, &parts);
                self.posts.retain(|post| !refused(&post.part));
                for step in self.steps.iter_mut().filter(|step| refused(&step.part)) {
                    (step.over, step.refused) = (true, true);
                }
            }
        }
        self.until = time;
    }

    fn has_made(&self, call: &str) -> bool {
        let steps = self.steps.iter().map(|step| &step.part);
        let posts = self.posts.iter().map(|post| &post.part);
        steps.chain(posts).any(|part| part.call == call)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn gist(seq: u64, told: Vec<Told>) -> Gist {
        Gist {
            seq,
            time: seq * 1_000,
            told: told.iter().map(Open::of).collect(),
        }
    }

    fn part(call: &str, nth: u32) -> CallPart {
        CallPart {
            call: call.into(),
            nth,
        }
    }

    fn does(call: &str, doing: &str) -> Told {
        Told::Called {
            part: part(call, 0),
            doing: doing.into(),
            kind: Some(ToolKind::Looks),
        }
    }

    fn posts(call: &str, nth: u32) -> Told {
        Told::Posted {
            part: part(call, nth),
            message: format!("harness-1-{call}-{nth}"),
        }
    }

    fn back(call: &str) -> Told {
        Told::CameBack {
            call: call.into(),
            links: Vec::new(),
        }
    }

    fn refused(call: &str, parts: &[u32]) -> Told {
        Told::Refused {
            call: call.into(),
            parts: parts.to_vec(),
        }
    }

    fn words(did: &[Did]) -> Vec<String> {
        did.iter().map(Did::words).collect()
    }

    fn all(stories: &Stories) -> Vec<Step> {
        stories.led(None, 0, None).expect("to now").steps
    }

    #[test]
    fn a_step_is_a_row_once_it_is_back_and_each_kind_of_step_is_counted_once() {
        let steps = ["reading code", "searching code", "reading code"];
        let calls = ["a", "b", "c"];
        let made = calls.iter().zip(steps);
        let made = made.map(|(call, doing)| does(call, doing));
        let mut stories = Stories::of(&[gist(2, made.collect())]);
        assert!(runs(&all(&stories)).is_empty(), "none is back yet");
        stories.fold(&[gist(3, calls.map(back).to_vec())]);
        let steps = all(&stories);
        let runs = words(&runs(&steps));
        assert_eq!(runs, ["Reading code", "Searching code", "Reading code"]);
        let totals = words(&totals(&steps));
        assert_eq!(totals, ["Reading code, 2 times", "Searching code"]);
        assert_eq!(stories.next, 4);
    }

    #[test]
    fn what_was_refused_is_no_step_and_no_post() {
        let mut stories = Stories::of(&[
            gist(2, vec![posts("g", 0), posts("g", 1)]),
            gist(3, vec![does("a", "making a change in pages")]),
            gist(4, vec![refused("a", &[]), back("g"), refused("g", &[1])]),
        ]);
        let steps = all(&stories);
        assert_eq!(taken(&steps), 0);
        assert!(runs(&steps).is_empty() && totals(&steps).is_empty());
        let posted: Vec<&String> = stories.posted().collect();
        assert_eq!(posted, ["harness-1-g-0"]);
        stories.fold(&[gist(5, vec![refused("g", &[0])])]);
        assert!(!stories.has_posted("harness-1-g-0"));
    }

    fn done(led: Option<Led>) -> Vec<String> {
        let steps = led.expect("it was told").steps;
        steps.iter().map(|step| step.doing.clone()).collect()
    }

    #[test]
    fn steps_between_two_moments_are_cut_by_no_ask_and_no_post_elsewhere() {
        let mut stories = Stories::of(&[
            gist(1, vec![Told::Asked]),
            gist(2, vec![does("a", "a"), posts("on it", 0)]),
            gist(3, vec![does("b", "b"), posts("elsewhere", 0)]),
            gist(4, vec![does("c", "c")]),
            gist(5, vec![Told::Asked]),
            gist(6, vec![does("d", "d")]),
        ]);
        let after = "harness-1-on it-0";
        assert_eq!(done(stories.led(Some(after), 2_000, None)), ["b", "c", "d"]);
        stories.fold(&[
            gist(7, vec![posts("built", 0), does("e", "e")]),
            gist(8, vec![back("e")]),
        ]);
        let built = Some("harness-1-built-0");
        let led = stories.led(Some(after), 2_000, built);
        assert_eq!(led.as_ref().map(|led| led.until), Some(7_000));
        assert_eq!(done(led), ["b", "c", "d"], "in the order they were taken");
        assert_eq!(done(stories.led(None, 4_000, built)), ["c", "d"]);
        assert_eq!(
            done(stories.led(Some("another conversation's"), 4_000, built)),
            ["c", "d"],
            "one it did not make begins them at the time it was made"
        );
        let to_now = stories.led(built, 0, None);
        assert_eq!(to_now.as_ref().map(|led| led.until), Some(8_000));
        assert_eq!(done(to_now), ["e"]);
        assert_eq!(stories.led(None, 0, Some("harness-1-never")), None);
        assert!(stories.has_posted("harness-1-elsewhere-0"));
    }

    #[test]
    fn the_latest_page_keeps_earlier_calls_only_while_they_run() {
        let mut latest = Stories::of(&[
            gist(1, vec![does("a", "reading"), does("b", "building")]),
            gist(2, vec![back("a"), posts("first", 0)]),
        ]);
        let posted = gist(3, vec![posts("next", 0), does("c", "looking")]);
        latest.fold_latest(&[posted, gist(4, vec![back("c")])], 2);
        assert!(!latest.has_posted("harness-1-first-0"));
        let after = latest.since(Some("harness-1-next-0"), 0);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].doing, "looking");
        let steps = latest.since(None, 0);
        assert_eq!(steps.len(), 2);
        assert!(!are_over(steps));
        latest.fold_latest(&[gist(5, vec![back("b")])], 2);
        assert!(latest.since(None, 0).is_empty());
        assert!(latest.posted().next().is_none());
        assert!(!latest.fold_latest(&[gist(6, vec![Told::Asked])], 2));
        assert_eq!(latest.next, 7);
    }

    #[test]
    fn steps_read_earlier_end_by_the_frames_folded_since() {
        let turn = vec![
            does("wrote", "wrote"),
            does("bad", "bad"),
            does("runs", "runs"),
            posts("p", 0),
        ];
        let read = Stories::of(&[gist(4, turn.clone())]);
        let mut steps = read.led(None, 0, Some("harness-1-p-0")).unwrap().steps;
        assert!(!are_over(&steps));
        let link = "duck://t-00000000/@o/pages/42";
        let wrote = Told::CameBack {
            call: "wrote".into(),
            links: vec![link.into()],
        };
        let ends = [
            gist(5, vec![wrote]),
            gist(6, vec![back("wrote"), back("bad"), refused("bad", &[])]),
        ];
        let from_the_post = Stories::of(&[gist(4, turn), ends[0].clone(), ends[1].clone()]);
        for since in [Stories::of(&ends), from_the_post] {
            let mut steps = steps.clone();
            since.end(&mut steps);
            assert_eq!(made(&steps), [link]);
            assert_eq!(taken(&steps), 2, "the refused one is no step");
            assert!(!are_over(&steps), "one still runs");
        }
        Stories::of(&[gist(7, vec![back("runs"), back("wrote"), back("bad")])]).end(&mut steps);
        assert!(are_over(&steps));
        assert_eq!(taken(&steps), 3);
        Stories::of(&[gist(8, vec![refused("wrote", &[])])]).end(&mut steps);
        assert_eq!(taken(&steps), 2, "acknowledged, and then refused");
    }
}
