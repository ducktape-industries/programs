//! The stories of a conversation's work, folded from harness's gists one frame at a time, so what
//! was read is kept: each ask its agent was given, the steps it took for it, what it posted on the
//! way and the links it answered or gave. A story is the steps and posts of one ask, in order.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use conversations_contract::message::{Block, Mark, every_block};
use harness_contract::{Gist, GistPart, GistTold, Place, Principal, Spot, ToolKind};

const LINK: &str = "duck://";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub by: Option<u64>,
    pub name: Option<String>,
    pub text: String,
    pub time: u64,
    pub at: Option<Spot>,
    /// Where a post answers it, nowhere where no answer is owed.
    answered_at: Vec<Place>,
    seq: u64,
}

impl Asked {
    fn is_answered_in(&self, places: &[Place]) -> bool {
        self.answered_at.iter().any(|place| places.contains(place))
    }

    fn is_answered_by(&self, post: &Post) -> bool {
        self.is_answered_in(post.at.as_slice()) || self.is_answered_in(&post.linked)
    }
}

/// One call it made, in its tool's words. `over` once it came back, with the duck:// links it
/// answered where it writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    part: GistPart,
    pub doing: String,
    pub kind: Option<ToolKind>,
    over: bool,
    refused: bool,
    links: Vec<String>,
    /// When its frame was written, and how many steps the conversation took before it.
    time: u64,
    order: usize,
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

/// What it posted, by the message's id, and how many of the story's steps came before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Post {
    part: GistPart,
    pub message: String,
    pub at: Option<Place>,
    linked: Vec<Place>,
    pub text: String,
    pub time: u64,
    pub after: usize,
    seq: u64,
    /// How many steps the conversation took before it, whichever story they are of.
    order: usize,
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
        let doing = capital(&self.doing);
        match self.times {
            1 => doing,
            times => format!("{doing}, {times} times"),
        }
    }
}

pub(crate) fn capital(words: &str) -> String {
    let mut chars = words.chars();
    let first = chars.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(chars).collect()
}

/// What an answer says, where and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer<'a> {
    pub text: &'a str,
    pub at: Option<&'a Place>,
    pub time: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Story {
    /// The first frame it is folded from.
    pub seq: u64,
    pub asked: Vec<Asked>,
    pub steps: Vec<Step>,
    pub posts: Vec<Post>,
    closed: Option<(String, u64)>,
    /// When it last moved.
    pub until: u64,
}

impl Story {
    fn at(gist: &Gist) -> Story {
        Story {
            seq: gist.seq,
            asked: Vec::new(),
            steps: Vec::new(),
            posts: Vec::new(),
            closed: None,
            until: gist.time,
        }
    }

    fn made(&self, call: &str) -> bool {
        let steps = self.steps.iter().map(|step| &step.part);
        let posts = self.posts.iter().map(|post| &post.part);
        steps.chain(posts).any(|part| part.call == call)
    }

    fn answers(&self, post: &Post) -> bool {
        self.asked.iter().any(|asked| asked.is_answered_by(post))
    }

    /// What it said last for its asks: the last post where a post answers one of them, else its last
    /// post, else the words a turn of it ended on.
    pub fn answer(&self) -> Option<Answer<'_>> {
        let answers = self.posts.iter().rfind(|post| self.answers(post));
        if let Some(post) = answers.or(self.posts.last()) {
            return Some(Answer {
                text: &post.text,
                at: post.at.as_ref(),
                time: post.time,
            });
        }
        let (text, time) = self.closed.as_ref()?;
        Some(Answer {
            text,
            at: None,
            time: *time,
        })
    }

    /// When its asks were answered: `None` while an answer is owed at a place it has not posted at.
    pub fn answered(&self) -> Option<u64> {
        let is_owed = self.asked.iter().any(|asked| !asked.answered_at.is_empty());
        let is_answered = !is_owed || self.posts.iter().any(|post| self.answers(post));
        let answer = self.answer().filter(|_| is_answered)?;
        Some(answer.time)
    }

    /// When it was over: once answered, else as it last moved.
    pub fn over(&self) -> u64 {
        self.answered().unwrap_or(self.until)
    }

    /// How long it was from its first ask until it was over.
    pub fn took(&self) -> Option<u64> {
        let asked = self.asked.first()?;
        Some(self.over().saturating_sub(asked.time))
    }

    /// Lets go of the steps since its last post, as they led to one elsewhere.
    fn let_go(&mut self) -> Vec<Step> {
        let from = self.posts.last().map_or(0, |post| post.after);
        let steps = self.steps.split_off(from);
        let asked = self.asked.iter().map(|asked| asked.time);
        let posted = self.posts.iter().map(|post| post.time);
        let closed = self.closed.iter().map(|(_, time)| *time);
        let left = asked.chain(posted).chain(closed).max();
        self.until = left.unwrap_or(self.until);
        steps
    }

    /// The steps it took for the post at `nth`, since the one before it.
    pub fn toward(&self, nth: usize) -> &[Step] {
        let from = nth.checked_sub(1).and_then(|before| self.posts.get(before));
        let from = from.map_or(0, |before| before.after);
        let to = self
            .posts
            .get(nth)
            .map_or(self.steps.len(), |post| post.after);
        self.steps.get(from..to).unwrap_or_default()
    }

    pub fn came_to_anything(&self) -> bool {
        !self.asked.is_empty() || self.answer().is_some() || !self.steps.is_empty()
    }

    /// The duck:// links its writes answered and then the ones its posts give, each once.
    pub fn links(&self) -> Vec<String> {
        let given = self.posts.iter().flat_map(|post| given(&post.text));
        each_once(made(&self.steps).into_iter().chain(given))
    }
}

/// The steps between two moments of a conversation, in the order they were taken, and when the last
/// of them was over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Led {
    pub steps: Vec<Step>,
    pub until: u64,
}

fn each_once(links: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    links.filter(|link| seen.insert(link.clone())).collect()
}

/// The duck:// links these steps answered where they wrote, in order, each once.
pub fn made(steps: &[Step]) -> Vec<String> {
    each_once(steps.iter().flat_map(|step| step.links.iter().cloned()))
}

/// Whether each of `steps` has ended.
pub fn are_over(steps: &[Step]) -> bool {
    steps.iter().all(|step| step.over)
}

/// The duck:// links a post gives, in order.
pub fn given(text: &str) -> Vec<String> {
    let blocks = conversations_contract::parse_message(text);
    let spans = every_block(&blocks).flat_map(Block::spans);
    let links = spans.flat_map(|span| &span.marks).filter_map(link);
    links.cloned().collect()
}

fn link(mark: &Mark) -> Option<&String> {
    match mark {
        Mark::Link(target) => target.starts_with(LINK).then_some(target),
        _ => None,
    }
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

/// The stories of the frames folded so far, and the seq of the frame to fold next.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stories {
    pub all: Vec<Story>,
    pub next: u64,
    /// Its agent's last turn ended, and it has taken no step since.
    ended: bool,
    count: usize,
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
        self.posts().map(|post| &post.message)
    }

    pub fn has_posted(&self, message: &str) -> bool {
        self.post(message).is_some()
    }

    fn posts(&self) -> impl Iterator<Item = &Post> {
        self.all.iter().flat_map(|story| &story.posts)
    }

    fn post(&self, message: &str) -> Option<&Post> {
        self.posts().find(|post| post.message == message)
    }

    fn steps(&self) -> impl Iterator<Item = &Step> {
        self.all.iter().flat_map(|story| &story.steps)
    }

    /// The steps taken from its post `after` on, else, where no frame folded told of that, from
    /// `since` (ms) on, up to its post `to`, or to now where that is none. What it was asked or
    /// posted elsewhere on the way cuts nothing. None where no frame folded told of `to`.
    pub fn led(&self, after: Option<&str>, since: u64, to: Option<&str>) -> Option<Led> {
        let (to, until) = match to {
            Some(message) => {
                let post = self.post(message)?;
                (post.order, post.time)
            }
            None => {
                let moved = self.all.iter().map(|story| story.until);
                (self.count, moved.max().unwrap_or_default())
            }
        };
        let from = after.and_then(|message| self.post(message));
        let from = from.map(|post| post.order);
        let is_later = |step: &&Step| match from {
            Some(from) => step.order >= from,
            None => step.time >= since,
        };
        let within = self.steps().filter(|step| step.order < to);
        let mut steps: Vec<Step> = within.filter(is_later).cloned().collect();
        steps.sort_by_key(|step| step.order);
        Some(Led { steps, until })
    }

    /// Ends in `steps`, read earlier, the calls that a frame folded here says ended. One that was
    /// over may be refused yet, as a write is that was acknowledged before it landed.
    pub fn end(&self, steps: &mut [Step]) {
        for step in steps.iter_mut() {
            let held = self.steps().find(|held| held.part == step.part);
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
        let next = self.next;
        for gist in gists.iter().filter(|gist| gist.seq >= next) {
            self.next = gist.seq + 1;
            let told = gist.told.iter().filter_map(Open::read);
            told.for_each(|told| self.one(gist, told));
        }
    }

    fn one(&mut self, gist: &Gist, told: GistTold) {
        let time = gist.time;
        match told {
            GistTold::Asked(asked) => {
                let story = self.asked_in(gist);
                story.asked.push(Asked {
                    by: match asked.by {
                        Principal::Account(number) => Some(number),
                        Principal::Root => None,
                    },
                    name: asked.name,
                    text: asked.text,
                    time,
                    at: asked.at,
                    answered_at: asked.answered_at,
                    seq: gist.seq,
                });
            }
            GistTold::Called { part, doing, kind } => {
                self.ended = false;
                let order = self.count;
                self.count += 1;
                self.current(gist).steps.push(Step {
                    part,
                    doing,
                    kind,
                    over: false,
                    refused: false,
                    links: Vec::new(),
                    time,
                    order,
                });
            }
            GistTold::Posted {
                part,
                message,
                at,
                linked,
                text,
            } => {
                self.ended = false;
                let order = self.count;
                let story = self.posted_for(at.as_slice(), &linked, gist);
                let after = story.steps.len();
                story.posts.push(Post {
                    part,
                    message,
                    at,
                    linked,
                    text,
                    time,
                    after,
                    seq: gist.seq,
                    order,
                });
            }
            GistTold::Ended { text } => {
                self.ended = true;
                if let Some(text) = text {
                    self.current(gist).closed = Some((text, time));
                }
            }
            GistTold::CameBack { call, links } => {
                let mut links = links;
                if self.of_call(&call).next().is_none() {
                    self.made_before.entry(call).or_default().links = links;
                    return;
                }
                for story in self.of_call(&call) {
                    story.until = story.until.max(time);
                    let steps = story.steps.iter_mut();
                    for step in steps.filter(|step| step.part.call == call) {
                        step.over = true;
                        step.links.append(&mut links);
                    }
                }
            }
            GistTold::Refused { call, parts } => {
                self.ended = false;
                if self.of_call(&call).next().is_none() {
                    self.made_before.entry(call).or_default().refused = Some(parts);
                    return;
                }
                let refused = |part: &GistPart| part.call == call && is_refused(part.nth, &parts);
                for story in self.of_call(&call) {
                    story.until = story.until.max(time);
                    story.posts.retain(|post| !refused(&post.part));
                    let steps = story.steps.iter_mut();
                    steps
                        .filter(|step| refused(&step.part))
                        .for_each(|step| (step.over, step.refused) = (true, true));
                }
            }
        }
    }

    /// The story an ask belongs to: the last, while the turn it is in has not ended, else a new one.
    fn asked_in(&mut self, gist: &Gist) -> &mut Story {
        let last = self.all.last();
        let has_asks = last.is_some_and(|story| !story.asked.is_empty());
        let joins = has_asks && !self.ended;
        if !joins {
            self.ended = false;
            self.all.push(Story::at(gist));
        }
        self.current(gist)
    }

    /// The story a post is for: the newest with an open ask that is answered in a thread it links,
    /// else where it was made; with none open there, the newest of any ask, by the same two; else the
    /// last. The steps since the last post led to it, so they are that story's too.
    fn posted_for(&mut self, at: &[Place], linked: &[Place], gist: &Gist) -> &mut Story {
        let open = |places: &[Place]| {
            self.newest(|asked| asked.is_answered_in(places) && self.is_open(asked))
        };
        let any = |places: &[Place]| self.newest(|asked| asked.is_answered_in(places));
        let its = open(linked).or_else(|| open(at));
        let Some(nth) = its.or_else(|| any(linked)).or_else(|| any(at)) else {
            return self.current(gist);
        };
        let (its, later) = self.all[nth..].split_at_mut(1);
        if let Some(last) = later.last_mut() {
            its[0].steps.extend(last.let_go());
        }
        its[0].until = gist.time;
        &mut its[0]
    }

    fn newest(&self, is_it: impl Fn(&Asked) -> bool) -> Option<usize> {
        let mut stories = self.all.iter();
        stories.rposition(|story| story.asked.iter().any(&is_it))
    }

    /// No post since answers it, whichever story that is told in: one post closes every ask that is
    /// open at its place, as harness has it.
    fn is_open(&self, asked: &Asked) -> bool {
        let stories = self.all.iter().rev();
        let mut posts = stories.flat_map(|story| story.posts.iter().rev());
        !posts.any(|post| post.seq > asked.seq && asked.is_answered_by(post))
    }

    fn current(&mut self, gist: &Gist) -> &mut Story {
        if self.all.is_empty() {
            self.all.push(Story::at(gist));
        }
        let last = self.all.len() - 1;
        let story = &mut self.all[last];
        story.until = gist.time;
        story
    }

    /// The stories the parts of one call are of.
    fn of_call(&mut self, call: &str) -> impl Iterator<Item = &mut Story> {
        let stories = self.all.iter_mut();
        stories.filter(move |story| story.made(call))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harness_contract::Asked as Said;

    fn gist(seq: u64, told: Vec<GistTold>) -> Gist {
        Gist {
            seq,
            time: seq * 1_000,
            told: told.iter().map(Open::of).collect(),
        }
    }

    fn asked(text: &str) -> GistTold {
        owed(text, &[])
    }

    /// Asked, and answered in the threads of these roots.
    fn owed(text: &str, roots: &[u64]) -> GistTold {
        GistTold::Asked(Said {
            by: Principal::Account(7),
            name: Some("eddy".into()),
            at: None,
            text: text.into(),
            answered_at: roots.iter().map(|root| thread(*root)).collect(),
        })
    }

    fn thread(root: u64) -> Place {
        Place::Thread {
            channel: "general".into(),
            root,
        }
    }

    fn room() -> Place {
        Place::Channel {
            channel: "general".into(),
        }
    }

    /// Asked at the top level, so answered there and in its own thread.
    fn owed_above(text: &str, root: u64) -> GistTold {
        let mut above = owed(text, &[root]);
        if let GistTold::Asked(asked) = &mut above {
            asked.answered_at.push(room());
        }
        above
    }

    fn ends() -> GistTold {
        GistTold::Ended { text: None }
    }

    fn closes(text: &str) -> GistTold {
        GistTold::Ended {
            text: Some(text.into()),
        }
    }

    fn part(call: &str, nth: u32) -> GistPart {
        GistPart {
            call: call.into(),
            nth,
        }
    }

    fn does(call: &str, doing: &str) -> GistTold {
        GistTold::Called {
            part: part(call, 0),
            doing: doing.into(),
            kind: Some(ToolKind::Looks),
        }
    }

    fn posts(call: &str, nth: u32, text: &str) -> GistTold {
        GistTold::Posted {
            part: part(call, nth),
            message: format!("harness-1-{call}"),
            at: None,
            linked: Vec::new(),
            text: text.into(),
        }
    }

    fn posts_in(root: u64, call: &str, text: &str) -> GistTold {
        posts_at(thread(root), &[], call, text)
    }

    /// Posted there, with a link to the threads of these roots.
    fn posts_at(at: Place, roots: &[u64], call: &str, text: &str) -> GistTold {
        GistTold::Posted {
            part: part(call, 0),
            message: format!("harness-1-{call}"),
            at: Some(at),
            linked: roots.iter().map(|root| thread(*root)).collect(),
            text: text.into(),
        }
    }

    fn back(call: &str) -> GistTold {
        GistTold::CameBack {
            call: call.into(),
            links: Vec::new(),
        }
    }

    fn refused(call: &str, parts: &[u32]) -> GistTold {
        GistTold::Refused {
            call: call.into(),
            parts: parts.to_vec(),
        }
    }

    fn words(did: &[Did]) -> Vec<String> {
        did.iter().map(Did::words).collect()
    }

    /// What each story was answered, and when.
    fn answers(stories: &Stories) -> Vec<(&str, u64)> {
        let answer = |story| said(story).zip(story.answered()).expect("an answer");
        stories.all.iter().map(answer).collect()
    }

    fn said(story: &Story) -> Option<&str> {
        story.answer().map(|answer| answer.text)
    }

    #[test]
    fn an_ask_its_steps_and_the_post_that_answers_it_are_one_story() {
        let stories = Stories::of(&[
            gist(1, vec![asked("Relink the three repos")]),
            gist(
                2,
                vec![does("a", "reading code"), does("b", "reading code")],
            ),
            gist(3, vec![back("a")]),
            gist(4, vec![back("b"), posts("c", 0, "All three are sent.")]),
            gist(5, vec![closes("Done.")]),
        ]);
        let [story] = stories.all.as_slice() else {
            panic!("{stories:?}")
        };
        assert_eq!(story.asked[0].text, "Relink the three repos");
        assert_eq!(said(story), Some("All three are sent."));
        assert_eq!(story.posts[0].after, 2, "both steps came before the post");
        assert_eq!(words(&runs(&story.steps)), ["Reading code, 2 times"]);
        assert_eq!(stories.next, 6);
    }

    #[test]
    fn a_post_on_the_way_is_led_to_by_the_steps_since_the_one_before() {
        let stories = Stories::of(&[
            gist(1, vec![asked("go")]),
            gist(
                2,
                vec![does("a", "reading code"), posts("b", 0, "Looking.")],
            ),
            gist(3, vec![does("c", "searching code"), back("a"), back("c")]),
            gist(4, vec![posts("d", 0, "Found it.")]),
            gist(5, vec![does("e", "reading pages")]),
        ]);
        let story = &stories.all[0];
        let doing = |steps: &[Step]| -> Vec<String> {
            steps.iter().map(|step| step.doing.clone()).collect()
        };
        assert_eq!(doing(story.toward(0)), ["reading code"]);
        assert_eq!(doing(story.toward(1)), ["searching code"]);
        assert_eq!(doing(story.toward(2)), ["reading pages"], "since the last");
        assert_eq!(story.posts[1].message, "harness-1-d");
    }

    #[test]
    fn a_step_is_a_row_once_it_is_back_and_a_whole_story_counts_each_kind_of_step_once() {
        let steps = ["reading code", "searching code", "reading code"];
        let calls = ["a", "b", "c"];
        let made = calls
            .iter()
            .zip(steps)
            .map(|(call, doing)| does(call, doing));
        let mut stories = Stories::of(&[gist(1, vec![asked("go")]), gist(2, made.collect())]);
        assert!(runs(&stories.all[0].steps).is_empty(), "none is back yet");
        stories.fold(&[gist(3, calls.map(back).to_vec())]);
        let steps = &stories.all[0].steps;
        let runs = words(&runs(steps));
        assert_eq!(runs, ["Reading code", "Searching code", "Reading code"]);
        let totals = words(&totals(steps));
        assert_eq!(totals, ["Reading code, 2 times", "Searching code"]);
    }

    #[test]
    fn what_was_refused_is_no_step_and_answers_nobody() {
        let mut stories = Stories::of(&[
            gist(1, vec![asked("Tell both rooms")]),
            gist(2, vec![posts("g", 0, "One."), posts("g", 1, "Two.")]),
            gist(3, vec![does("a", "making a change in pages")]),
            gist(4, vec![refused("a", &[]), back("g"), refused("g", &[1])]),
        ]);
        let story = &stories.all[0];
        assert_eq!(said(story), Some("One."));
        assert_eq!(taken(&story.steps), 0);
        assert!(runs(&story.steps).is_empty() && totals(&story.steps).is_empty());
        stories.fold(&[gist(5, vec![refused("g", &[0])])]);
        assert_eq!(said(&stories.all[0]), None);
    }

    #[test]
    fn an_ask_joins_the_last_until_its_turn_ends_and_opens_another_after() {
        let stories = Stories::of(&[
            gist(1, vec![asked("one")]),
            gist(2, vec![asked("two")]),
            gist(3, vec![posts("a", 0, "On it."), does("b", "reading code")]),
            gist(4, vec![asked("three")]),
            gist(5, vec![back("b"), posts("c", 0, "All three."), ends()]),
            gist(6, vec![asked("four")]),
            gist(7, vec![does("d", "reading code"), ends()]),
            gist(8, vec![refused("d", &[]), asked("five")]),
        ]);
        let asked: Vec<usize> = stories.all.iter().map(|story| story.asked.len()).collect();
        assert_eq!(asked, [3, 2], "a refusal is heard, so the turn goes on");
    }

    #[test]
    fn a_call_that_comes_back_after_the_next_ask_is_the_earlier_storys() {
        let stories = Stories::of(&[
            gist(1, vec![asked("one")]),
            gist(2, vec![posts("a", 0, "One."), ends()]),
            gist(3, vec![asked("two")]),
            gist(4, vec![refused("a", &[])]),
        ]);
        assert_eq!(stories.all.len(), 2);
        assert_eq!(said(&stories.all[0]), None);
        assert_eq!(stories.all[0].until, 4_000);
    }

    #[test]
    fn a_record_left_elsewhere_after_the_answer_does_not_stand_for_it() {
        let stories = Stories::of(&[
            gist(1, vec![owed("Tidy the branches", &[4])]),
            gist(2, vec![does("a", "making a change in forge")]),
            gist(3, vec![back("a"), posts_in(4, "b", "They are gone.")]),
            gist(9, vec![posts_in(8, "c", "Evidence for <@18>"), ends()]),
        ]);
        let story = &stories.all[0];
        assert_eq!(said(story), Some("They are gone."));
        assert_eq!((story.answered(), story.took()), (Some(3_000), Some(2_000)));
    }

    #[test]
    fn an_ask_owed_an_answer_is_not_answered_by_a_post_elsewhere_or_by_closing_words() {
        let mut stories = Stories::of(&[
            gist(1, vec![owed("Tidy the branches", &[4])]),
            gist(2, vec![posts_in(8, "a", "A note"), ends()]),
            gist(5, vec![closes("Done.")]),
        ]);
        let story = &stories.all[0];
        assert_eq!(said(story), Some("A note"), "the last it said");
        assert_eq!((story.answered(), story.took()), (None, Some(4_000)));
        stories.fold(&[gist(6, vec![posts_in(4, "b", "They are gone.")])]);
        assert_eq!(stories.all[0].answered(), Some(6_000));
    }

    #[test]
    fn a_post_for_an_earlier_ask_is_that_asks_with_the_steps_that_led_to_it() {
        let link = "duck://t-00000000/@o/forge/app/change/7";
        let made = GistTold::CameBack {
            call: "b".into(),
            links: vec![link.into()],
        };
        let mut stories = Stories::of(&[
            gist(1, vec![owed("Build it", &[1])]),
            gist(2, vec![does("a", "running a build"), ends()]),
            gist(3, vec![owed("What time is it?", &[2])]),
            gist(4, vec![posts_in(2, "t", "Ten."), ends()]),
            gist(5, vec![back("a"), does("b", "opening a change")]),
            gist(6, vec![made]),
        ]);
        let later = &stories.all[1];
        assert_eq!((later.until, later.answered()), (6_000, Some(4_000)));
        let reads = |nth| GistTold::Called {
            part: part("g", nth),
            doing: "reading code".into(),
            kind: Some(ToolKind::Looks),
        };
        let built = posts_in(1, "p", "It is built.");
        stories.fold(&[
            gist(7, vec![reads(0), built, reads(1)]),
            gist(8, vec![back("g")]),
        ]);
        let [first, later] = stories.all.as_slice() else {
            panic!("{stories:?}")
        };
        assert_eq!(said(first), Some("It is built."));
        assert_eq!((first.answered(), first.took()), (Some(7_000), Some(6_000)));
        assert_eq!(first.toward(0).len(), 3);
        assert_eq!(first.links(), [link]);
        assert_eq!(said(later), Some("Ten."));
        assert!(later.links().is_empty());
        for story in [first, later] {
            let over = runs(&story.steps).iter().map(|did| did.times).sum::<u64>();
            assert_eq!(over, taken(&story.steps), "each part of a call is back");
        }
    }

    #[test]
    fn a_post_above_a_buried_thread_answers_the_ask_of_the_thread_it_links() {
        let stories = Stories::of(&[
            gist(1, vec![owed("Build it", &[1]), ends()]),
            gist(2, vec![owed_above("What time is it?", 2), ends()]),
            gist(3, vec![posts_at(room(), &[1], "a", "It is built.")]),
            gist(4, vec![posts_at(room(), &[], "b", "Ten."), ends()]),
        ]);
        assert_eq!(
            answers(&stories),
            [("It is built.", 3_000), ("Ten.", 4_000)]
        );
    }

    #[test]
    fn a_post_that_links_a_thread_answered_already_answers_the_ask_still_open() {
        let mut stories = Stories::of(&[
            gist(1, vec![owed("Which port?", &[1])]),
            gist(2, vec![posts_in(1, "a", "8080."), ends()]),
            gist(3, vec![owed_above("And the host?", 5)]),
            gist(4, vec![does("b", "reading code"), back("b")]),
            gist(5, vec![posts_at(room(), &[1], "c", "Local, as above.")]),
        ]);
        let answered = [("8080.", 2_000), ("Local, as above.", 5_000)];
        assert_eq!(answers(&stories), answered);
        assert_eq!(stories.all[1].steps.len(), 1, "its step stays with it");
        stories.fold(&[gist(6, vec![posts_at(room(), &[1], "d", "8081 now.")])]);
        let first = said(&stories.all[0]);
        assert_eq!(first, Some("8081 now."), "none is open, so the link says");
    }

    #[test]
    fn one_post_closes_every_ask_open_at_its_place_so_the_next_is_not_an_older_asks() {
        let stories = Stories::of(&[
            gist(1, vec![owed("Thanks!", &[1]), ends()]),
            gist(2, vec![owed("Fix the header", &[1])]),
            gist(
                3,
                vec![posts_in(1, "a", "On it."), does("b", "reading code")],
            ),
            gist(4, vec![back("b"), posts_in(1, "c", "Fixed."), ends()]),
        ]);
        let [thanks, fix] = stories.all.as_slice() else {
            panic!("{stories:?}")
        };
        assert_eq!((said(thanks), said(fix)), (None, Some("Fixed.")));
        assert_eq!(fix.posts.len(), 2);
    }

    #[test]
    fn frames_read_from_the_middle_open_with_a_story_of_no_known_ask() {
        let stories = Stories::of(&[
            gist(40, vec![does("a", "reading code")]),
            gist(41, vec![asked("next")]),
        ]);
        assert_eq!(stories.all.len(), 2);
        assert!(stories.all[0].asked.is_empty());
    }

    #[test]
    fn the_links_of_a_story_are_the_ones_its_writes_answered_and_its_posts_give_each_once() {
        let change = "duck://t-00000000/@o/forge/app/change/7";
        let page = "duck://t-00000000/@o/pages/42";
        let text = format!("[그림]({page})과 {change} 입니다. https://example.com");
        let made = GistTold::CameBack {
            call: "a".into(),
            links: vec![change.into()],
        };
        let stories = Stories::of(&[
            gist(1, vec![asked("go")]),
            gist(2, vec![does("a", "opening a change")]),
            gist(3, vec![made, posts("b", 0, &text)]),
        ]);
        assert_eq!(stories.all[0].links(), [change, page]);
    }

    fn done(led: Option<Led>) -> Vec<String> {
        let steps = led.expect("it was told").steps;
        steps.iter().map(|step| step.doing.clone()).collect()
    }

    #[test]
    fn steps_between_two_moments_are_cut_by_no_ask_and_no_post_elsewhere() {
        let mut stories = Stories::of(&[
            gist(1, vec![owed("Build it", &[1])]),
            gist(2, vec![does("a", "a"), posts_in(1, "on it", "On it.")]),
            gist(
                3,
                vec![does("b", "b"), posts_in(9, "elsewhere", "Is it up?")],
            ),
            gist(4, vec![does("c", "c"), ends()]),
            gist(5, vec![owed("It is", &[9])]),
            gist(6, vec![does("d", "d")]),
        ]);
        let after = "harness-1-on it";
        assert_eq!(done(stories.led(Some(after), 2_000, None)), ["b", "c", "d"]);
        stories.fold(&[
            gist(
                7,
                vec![posts_in(1, "built", "It is built."), does("e", "e")],
            ),
            gist(8, vec![back("e")]),
        ]);
        let built = Some("harness-1-built");
        let led = stories.led(Some(after), 2_000, built);
        assert_eq!(led.as_ref().map(|led| led.until), Some(7_000));
        assert_eq!(done(led), ["b", "c", "d"], "in the order they were taken");
        assert_eq!(done(stories.led(None, 4_000, built)), ["c", "d"]);
        assert_eq!(
            done(stories.led(Some("another conversation's"), 4_000, built)),
            ["c", "d"],
            "one it did not make begins them at the time it was made"
        );
        assert_eq!(stories.led(None, 0, Some("harness-1-never")), None);
        assert!(stories.has_posted("harness-1-elsewhere"));
    }

    #[test]
    fn steps_read_earlier_end_by_the_frames_folded_since() {
        let turn = vec![
            does("wrote", "wrote"),
            does("bad", "bad"),
            does("runs", "runs"),
            posts("p", 0, "Done."),
        ];
        let read = Stories::of(&[gist(4, turn.clone())]);
        let mut steps = read.led(None, 0, Some("harness-1-p")).unwrap().steps;
        assert!(!are_over(&steps));
        let link = "duck://t-00000000/@o/pages/42";
        let wrote = GistTold::CameBack {
            call: "wrote".into(),
            links: vec![link.into()],
        };
        let ends = [
            gist(5, vec![wrote]),
            gist(6, vec![back("bad"), refused("bad", &[])]),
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
