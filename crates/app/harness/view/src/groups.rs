//! What a record is told by, in order: a group for each moment harness tells, or for several where
//! more than one program told of the same thing at once, and the work that followed it. The rows a
//! record is laid in come from these alone (`lines`): one for what a group tells, with its work
//! folded into it, and, where that work is open, one for each frame it was done in.
use std::rc::Rc;

use harness_contract::{Moment, Work};
use view::renamed::Renames;

use crate::entries::{Entry, Heard, Posted, Share, of_a_moment};
use crate::news::News;

/// What one frame told.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Told {
    pub seq: u64,
    pub time: u64,
    pub entries: Rc<Vec<Entry>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Group {
    /// The first leads; each after it told of the same thing in the words of another.
    pub told: Vec<Told>,
    /// What was done from here to the next group, none while harness has still to count it.
    pub work: Option<Work>,
    pub came_at_work: bool,
}

/// One row of a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    /// What a group tells, by the frame that led it.
    Told(u64),
    /// What a frame did, as far as it stands here.
    Did(u64, Share),
    /// The reply being written.
    Forming,
}

/// The network, the program under its full name and the path within it.
type Thing = (String, String, Vec<String>);

fn linked(renames: &Renames, link: &str) -> Option<Thing> {
    let link = ducklink::Link::parse(link).ok()?;
    let program = renames.now(&link.program).to_owned();
    Some((link.chain.authority(), program, link.tail))
}

/// Who told an entry, and of what: none where it was not told by a program of a thing of its own.
fn news_of<'a>(
    chain: &str,
    renames: &'a Renames,
    entry: &'a Entry,
) -> Option<(&'a str, Vec<Thing>)> {
    match entry {
        Entry::News(News { link, words, .. }) => {
            let bare = words.iter().flat_map(|words| words.bare.iter());
            let things = link.iter().chain(bare);
            let things = things.filter_map(|link| linked(renames, link));
            Some(("", things.collect()))
        }
        Entry::Heard(heard) => {
            let name = heard.program(renames)?;
            let at = heard.at.as_ref()?;
            let label = at.label.iter();
            let label = label.map(|label| (chain.to_owned(), name.to_owned(), label.path.clone()));
            let bare = heard.words.bare.iter();
            let bare = bare.filter_map(|link| linked(renames, link));
            Some((name, label.chain(bare).collect()))
        }
        _ => None,
    }
}

impl Told {
    /// The one thing it tells of, where it is news and nothing else.
    fn news<'a>(&'a self, chain: &str, renames: &'a Renames) -> Option<(&'a str, Vec<Thing>)> {
        match self.entries.as_slice() {
            [entry] => news_of(chain, renames, entry),
            _ => None,
        }
    }
}

impl Group {
    pub(crate) fn of(moment: &Moment) -> Group {
        let told = Told {
            seq: moment.seq,
            time: moment.time,
            entries: Rc::new(of_a_moment(moment)),
        };
        Group {
            told: vec![told],
            work: moment.work.0.as_ref().and_then(abi::open::Open::read),
            came_at_work: moment.came_at_work.0,
        }
    }

    pub(crate) fn seq(&self) -> u64 {
        self.told[0].seq
    }

    pub(crate) fn time(&self) -> u64 {
        self.told[0].time
    }

    /// The last of what it is told by, whose frame its work begins in.
    pub(crate) fn last(&self) -> &Told {
        &self.told[self.told.len() - 1]
    }

    pub(crate) fn entries(&self) -> impl DoubleEndedIterator<Item = &Entry> {
        self.told.iter().flat_map(|told| told.entries.iter())
    }

    fn is_turn(&self) -> bool {
        self.entries()
            .any(|entry| matches!(entry, Entry::Posted(_) | Entry::Nodded(_) | Entry::Wrote(_)))
    }

    pub(crate) fn did_something(&self) -> bool {
        self.work.is_some_and(|work| !work.is_none())
    }

    fn takes_in(&self, chain: &str, renames: &Renames, next: &Group) -> bool {
        if self.did_something() {
            return false;
        }
        let Some((by, mut things)) = next.told[0].news(chain, renames) else {
            return false;
        };
        for told in &self.told {
            let Some((other, of)) = told.news(chain, renames) else {
                return false;
            };
            if by == other {
                return false;
            }
            things.retain(|thing| of.contains(thing));
            if things.is_empty() {
                return false;
            }
        }
        true
    }

    pub(crate) fn holds(&self, seq: u64) -> bool {
        self.told.iter().any(|told| told.seq == seq)
    }
}

/// The groups in order, from the first moment held to the last.
pub(crate) fn grouped(
    chain: &str,
    renames: &Renames,
    moments: impl Iterator<Item = Group>,
) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for next in moments {
        match groups
            .last_mut()
            .filter(|above| above.takes_in(chain, renames, &next))
        {
            Some(above) => {
                above.told.extend(next.told);
                above.work = next.work;
            }
            None => groups.push(next),
        }
    }
    groups
}

/// Which of what was said `above`, the nearest first, a post answers, and whether that is the nearest
/// thing said there.
pub(crate) fn asked_by<'a>(
    above: impl Iterator<Item = &'a Entry>,
    post: &Posted,
) -> Option<(&'a Heard, bool)> {
    let mut asks = above.filter_map(|entry| match entry {
        Entry::Heard(heard) if !heard.is_a_notice() => Some(heard),
        _ => None,
    });
    let said_at = || post.at.iter().chain(&post.linked);
    let answered = |ask: &Heard| {
        let here = said_at().any(|place| ask.answered_at.contains(place));
        let named = &post.with.owed;
        here && (named.is_empty() || ask.owed().is_some_and(|id| named.contains(&id)))
    };
    let nearest = asks.next()?;
    match answered(nearest) {
        true => Some((nearest, true)),
        false => asks.find(|ask| answered(ask)).map(|ask| (ask, false)),
    }
}

/// What decides which frames of a record have a row of their own.
pub(crate) struct Laid<'a> {
    pub groups: &'a [Group],
    /// Whether the first of `groups` is the first there is.
    pub is_from_the_first: bool,
    /// How many frames the record is laid through.
    pub through: u64,
    pub is_open: &'a dyn Fn(&Group) -> bool,
    /// Frames held after the last group that tell something no moment says yet.
    pub tells: &'a dyn Fn(u64) -> Vec<u64>,
}

impl Laid<'_> {
    pub(crate) fn lines(&self) -> Vec<Line> {
        let every = |seq: u64| Line::Did(seq, Share::All);
        let first = self.groups.first().map(Group::seq);
        let before = first.unwrap_or(self.through + 1);
        let mut lines: Vec<Line> = match self.is_from_the_first {
            true => (1..before).map(every).collect(),
            false => Vec::new(),
        };
        let start = self.groups.first().filter(|_| self.is_from_the_first);
        if let Some(group) = start.filter(|group| group.is_turn()) {
            lines.push(Line::Did(group.seq(), Share::Before));
        }
        for (at, group) in self.groups.iter().enumerate() {
            lines.push(Line::Told(group.seq()));
            let last = group.last().seq;
            let next = self.groups.get(at + 1);
            let end = next.map_or(self.through + 1, Group::seq);
            let between = (last + 1..end).map(every);
            match (self.is_open)(group) {
                true => {
                    if group.is_turn() {
                        lines.push(Line::Did(last, Share::After));
                    }
                    lines.extend(between);
                    if let Some(turn) = next.filter(|group| group.is_turn()) {
                        lines.push(Line::Did(turn.seq(), Share::Before));
                    }
                }
                false if next.is_none() => {
                    lines.extend((self.tells)(last).into_iter().map(every));
                }
                false => {}
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use abi::open::{Later, Open};
    use harness_contract::{
        Asked, GistTold, HarnessNotice, HeardAs, HeardWhy, Principal, Spot, UnderWay, Waiter,
    };
    use resource_trait::{Label, Resource};

    use super::*;

    const CHANGE: &str = "duck://example-0a1b2c3d/@ada/forge/payments/change/7";

    #[test]
    fn answering_by_a_link_names_the_earlier_ask_unless_the_post_answers_the_nearer_one_too() {
        use crate::spoken::Words;
        use harness_contract::Place;

        let to = |root| Place::at("general", Some(root)).unwrap();
        let ask = |by, root| {
            Entry::Heard(Heard {
                by: Some(by),
                name: None,
                at: None,
                words: Words::of("When?"),
                delivery: Some(Box::new(HeardAs {
                    why: HeardWhy::Mention,
                    seq: None,
                    thread: None,
                    names: None,
                    owed: Some(by + 10),
                    settled: Later(None),
                })),
                answered_at: vec![to(root)],
            })
        };
        let asks = [ask(7, 30), ask(8, 12)];
        let mut post = Posted {
            at: Some(to(35)),
            linked: vec![to(12)],
            with: Default::default(),
            words: Words::of("Now."),
        };
        let who =
            |post: &Posted| asked_by(asks.iter(), post).map(|(ask, nearest)| (ask.by, nearest));
        assert_eq!(who(&post), Some((Some(8), false)));
        post.at = Some(to(30));
        assert_eq!(who(&post), Some((Some(7), true)));
        post.with.owed = vec![18];
        assert_eq!(who(&post), Some((Some(8), false)));
        post.with.owed = vec![19];
        assert_eq!(who(&post), None);
        post.with.owed.clear();
        post.at = None;
        post.linked.clear();
        assert_eq!(who(&post), None);
    }

    fn moment(seq: u64, told: GistTold, work: Work) -> Moment {
        Moment {
            seq,
            time: seq * 1_000,
            told: vec![Open::of(&told)],
            refused: Vec::new(),
            work: Later(Some(Open::of(&work))),
            came_at_work: Later(false),
        }
    }

    fn told_by(program: &str, text: &str) -> GistTold {
        let resource = Resource::new(program, "change", "payments:7");
        let heard = HeardAs {
            why: HeardWhy::Notice,
            seq: None,
            thread: None,
            names: None,
            owed: None,
            settled: Later(None),
        };
        GistTold::Asked(Asked {
            by: Principal::Account(9),
            name: Some(program.to_owned()),
            at: Some(Spot {
                resource,
                post: None,
                label: Some(Label {
                    title: "payments #7".to_owned(),
                    path: vec!["payments".into(), "change".into(), "7".into()],
                }),
            }),
            text: text.to_owned(),
            answered_at: Vec::new(),
            heard: Later(Some(Box::new(heard))),
        })
    }

    fn work_ended() -> GistTold {
        let outcome = awaits_role::WorkEnd {
            went: awaits_role::WorkWent::Done,
            said: "payments #7 merged".to_owned(),
            link: Some(CHANGE.to_owned()),
            data: None,
        };
        let of = UnderWay {
            ticket: 1,
            program: "ada/forge".to_owned(),
            waiter: Waiter::Run { entry: 1 },
            agent: 7,
            conversation: None,
            tool: None,
            about: Some(CHANGE.to_owned()),
            since: 0,
        };
        let notice = HarnessNotice::WorkEnded { of, outcome };
        GistTold::Noticed { notice }
    }

    fn some() -> Work {
        Work {
            runs: 2,
            ..Work::default()
        }
    }

    fn groups(moments: &[Moment]) -> Vec<Group> {
        let groups = moments.iter().map(Group::of);
        grouped("example-0a1b2c3d", &Renames::default(), groups)
    }

    #[test]
    fn two_that_tell_of_one_thing_right_after_each_other_are_one_row_and_two_things_never_are() {
        let forge = moment(4, told_by("ada/forge", "merged"), Work::default());
        let ended = moment(5, work_ended(), some());
        let other = moment(4, told_by("bert/forge", "merged"), Work::default());
        assert_eq!(groups(&[other, ended.clone()]).len(), 2);
        let joined = groups(&[forge.clone(), ended.clone()]);
        assert_eq!(joined.len(), 1);
        assert_eq!((joined[0].seq(), joined[0].last().seq), (4, 5));
        assert_eq!(joined[0].work, Some(some()));

        let twice = [
            forge.clone(),
            moment(5, told_by("ada/forge", "closed"), some()),
        ];
        assert_eq!(groups(&twice).len(), 2, "one program told of two events");
        let first = moment(5, work_ended(), Work::default());
        let again = moment(6, told_by("ada/forge", "reopened"), some());
        assert_eq!(groups(&[forge.clone(), first, again]).len(), 2);
        let elsewhere = CHANGE.replace("example-0a1b2c3d", "another-1a2b3c4d");
        let renames = Renames::default();
        assert_ne!(linked(&renames, CHANGE), linked(&renames, &elsewhere));
        let worked = moment(4, told_by("ada/forge", "merged"), some());
        assert_eq!(groups(&[worked, ended]).len(), 2, "it worked between them");
    }

    #[test]
    fn a_place_kept_under_a_programs_earlier_id_is_still_told_by_that_program() {
        let renames: Renames = [("forge".to_owned(), "ada/forge".to_owned())]
            .into_iter()
            .collect();
        let at_the_earlier_id = |program: &str| {
            let GistTold::Asked(mut told) = told_by(program, "merged") else {
                unreachable!()
            };
            told.at.as_mut().expect("a place").resource.program = "forge".to_owned();
            moment(4, GistTold::Asked(told), Work::default())
        };
        let rows = |program: &str| {
            let moments = [at_the_earlier_id(program), moment(5, work_ended(), some())];
            let groups = moments.iter().map(Group::of);
            grouped("example-0a1b2c3d", &renames, groups).len()
        };
        assert_eq!(rows("ada/forge"), 1);
        assert_eq!(rows("bert/forge"), 2);
    }

    #[test]
    fn only_an_open_stretch_has_a_row_for_each_frame_and_what_no_moment_says_yet_stands_too() {
        let groups = groups(&[
            moment(3, work_ended(), some()),
            moment(6, work_ended(), some()),
        ]);
        let lines = |open: u64, tells: &dyn Fn(u64) -> Vec<u64>| {
            let laid = Laid {
                groups: &groups,
                is_from_the_first: true,
                through: 9,
                is_open: &|group| group.seq() == open,
                tells,
            };
            laid.lines()
        };
        let every = |seq| Line::Did(seq, Share::All);
        let before = [every(1), every(2), Line::Told(3)];
        let folded = [&before[..], &[Line::Told(6)]].concat();
        assert_eq!(lines(0, &|_| Vec::new()), folded);
        let first_open = [every(4), every(5), Line::Told(6)];
        assert_eq!(
            lines(3, &|_| Vec::new()),
            [&before[..], &first_open].concat()
        );
        let last_open = [every(7), every(8), every(9)];
        assert_eq!(
            lines(6, &|_| Vec::new()),
            [&folded[..], &last_open].concat()
        );
        assert_eq!(lines(0, &|_| vec![8]), [&folded[..], &[every(8)]].concat());
    }
}
