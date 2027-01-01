//! Which requests, and which ops of one request, are alike: the same act in everything that will
//! run but one thing, which the group then lists whole. What differs anywhere else, or cannot be
//! read, stands alone, so nothing different hides among similar ones.
use std::collections::HashMap;
use std::hash::Hash;

use approvals_contract::Response;
use serde_json::Value as Json;
use view::accounts::Names;

use crate::describe::{Said, Told};
use crate::read::{Asked, Given};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) members: Vec<usize>,
    pub(crate) varies: Option<usize>,
    pub(crate) why: String,
}

impl Group {
    pub(crate) fn first(&self) -> usize {
        self.members.first().copied().unwrap_or_default()
    }

    pub(crate) fn is_alone(&self) -> bool {
        self.varies.is_none()
    }
}

pub(crate) fn requests(names: &Names, asked: &[Asked]) -> Vec<Group> {
    let asked: Vec<&Asked> = asked.iter().collect();
    let act = |at: usize| act_and_origin(asked[at]);
    let gathered = gather(asked.len(), act, |group, at| group.takes(names, &asked, at));
    gathered.into_iter().map(|group| group.of(&asked)).collect()
}

pub(crate) fn answers(
    names: &Names,
    given: &[Given],
    day: impl Fn(&Given) -> Option<String>,
) -> Vec<Group> {
    let asked: Vec<&Asked> = given.iter().map(|given| &given.asked).collect();
    let mut gathered: Vec<Gathered> = Vec::new();
    for (at, answer) in given.iter().enumerate() {
        let joined = gathered.last_mut().is_some_and(|group| {
            let above = &given[group.first()];
            let same_answer = same_kind(&above.answered, &answer.answered);
            let same_act = act_and_origin(&above.asked) == act_and_origin(&answer.asked);
            same_answer && same_act && day(above) == day(answer) && group.takes(names, &asked, at)
        });
        if !joined {
            gathered.push(Gathered::alone(at));
        }
    }
    gathered.into_iter().map(|group| group.of(&asked)).collect()
}

pub(crate) fn ops(ops: &[Said]) -> Vec<Group> {
    let act = |at: usize| ops[at].told().map(Act::of);
    let gathered = gather(ops.len(), act, |group, at| {
        let varies = group.varies_with(|at| ops[at].told(), at);
        varies.is_some_and(|varies| group.join(at, varies))
    });
    let mut groups: Vec<Group> = gathered.into_iter().map(Gathered::worded).collect();
    groups.sort_by_key(|group| !group.is_alone());
    groups
}

/// The act an op is, as far as one look tells: only two of one act can be alike.
#[derive(PartialEq, Eq, Hash)]
struct Act<'a> {
    program: &'a str,
    vote: Option<&'a str>,
    title: &'a str,
}

impl<'a> Act<'a> {
    fn of(told: &'a Told) -> Act<'a> {
        Act {
            program: &told.program,
            vote: told.vote.as_deref(),
            title: &told.title,
        }
    }
}

fn act_and_origin(asked: &Asked) -> Option<(u64, Option<&str>, Act<'_>)> {
    let told = asked.told()?;
    Some((asked.asker, asked.from.as_deref(), Act::of(told)))
}

fn same_kind(one: &Response, other: &Response) -> bool {
    std::mem::discriminant(one) == std::mem::discriminant(other)
}

fn gather<A: Eq + Hash>(
    count: usize,
    act: impl Fn(usize) -> Option<A>,
    mut takes: impl FnMut(&mut Gathered, usize) -> bool,
) -> Vec<Gathered> {
    let mut gathered: Vec<Gathered> = Vec::new();
    let mut of_act: HashMap<A, Vec<usize>> = HashMap::new();
    for at in 0..count {
        let Some(act) = act(at) else {
            gathered.push(Gathered::alone(at));
            continue;
        };
        let of_this_act = of_act.entry(act).or_default();
        let joined = (of_this_act.iter()).any(|group| takes(&mut gathered[*group], at));
        if !joined {
            of_this_act.push(gathered.len());
            gathered.push(Gathered::alone(at));
        }
    }
    gathered
}

/// A group as its members join it one by one.
struct Gathered {
    members: Vec<usize>,
    varies: Option<usize>,
    why: Vec<Line>,
}

impl Gathered {
    fn alone(at: usize) -> Gathered {
        Gathered {
            members: vec![at],
            varies: None,
            why: Vec::new(),
        }
    }

    fn first(&self) -> usize {
        self.members.first().copied().unwrap_or_default()
    }

    fn join(&mut self, at: usize, varies: usize) -> bool {
        self.members.push(at);
        self.varies = Some(varies);
        true
    }

    fn varies_with<'a>(
        &self,
        told: impl Fn(usize) -> Option<&'a Told>,
        at: usize,
    ) -> Option<usize> {
        let varies = only_difference(told(self.first())?, told(at)?)?;
        let one_thing = self.varies.is_none_or(|held| held == varies);
        one_thing.then_some(varies)
    }

    fn takes(&mut self, names: &Names, asked: &[&Asked], at: usize) -> bool {
        let Some(varies) = self.varies_with(|at| asked[at].told(), at) else {
            return false;
        };
        let said = |at: usize| {
            let fact = asked[at].told().map(|told| &told.facts[varies]);
            let value = fact.map(|fact| fact.text_so_far(names));
            (asked[at].why.as_str(), value.unwrap_or_default())
        };
        let (why, value) = said(at);
        let is_one_of_many = self.varies.is_some();
        let reads_as_the_others = is_one_of_many && reads_as(&self.why, why, &value);
        if !reads_as_the_others {
            let every = self.members.iter().copied().chain([at]).map(said);
            let Some(why) = one_why(&every.collect::<Vec<_>>()) else {
                return false;
            };
            self.why = why;
        }
        self.join(at, varies)
    }

    fn worded(self) -> Group {
        let lines: Vec<String> = self.why.iter().map(Line::text).collect();
        Group {
            members: self.members,
            varies: self.varies,
            why: lines.join("\n"),
        }
    }

    fn of(self, asked: &[&Asked]) -> Group {
        let own = (self.varies.is_none()).then(|| asked[self.first()].why.clone());
        let group = self.worded();
        match own {
            Some(why) => Group { why, ..group },
            None => group,
        }
    }
}

fn only_difference(one: &Told, other: &Told) -> Option<usize> {
    let mut facts = one.facts.iter().zip(&other.facts);
    let same_labels =
        one.facts.len() == other.facts.len() && facts.all(|(one, other)| one.label == other.label);
    let told_whole = one.in_full.is_none() && other.in_full.is_none();
    let may_be_alike = same_labels && told_whole && Act::of(one) == Act::of(other);
    if !may_be_alike {
        return None;
    }
    let runs_apart_in = leaves_apart(one.decoded.as_ref()?, other.decoded.as_ref()?);
    if runs_apart_in != 1 {
        return None;
    }
    let mut said_apart = (0..one.facts.len()).filter(|at| one.facts[*at] != other.facts[*at]);
    let varies = said_apart.next()?;
    said_apart.next().is_none().then_some(varies)
}

const OTHER_SHAPE: usize = 2;

fn leaves_apart(one: &Json, other: &Json) -> usize {
    match (one, other) {
        (Json::Object(one), Json::Object(other)) => match one.keys().eq(other.keys()) {
            true => (one.values().zip(other.values()))
                .map(|(one, other)| leaves_apart(one, other))
                .sum(),
            false => OTHER_SHAPE,
        },
        (Json::Array(one), Json::Array(other)) => match one.len() == other.len() {
            true => (one.iter().zip(other))
                .map(|(one, other)| leaves_apart(one, other))
                .sum(),
            false => OTHER_SHAPE,
        },
        (Json::Object(_) | Json::Array(_), _) | (_, Json::Object(_) | Json::Array(_)) => {
            OTHER_SHAPE
        }
        (one, other) => usize::from(one != other),
    }
}

/// One line of the why a group shares, whole or around what each member's own value accounts for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    Same(String),
    Around { head: String, tail: String },
}

impl Line {
    fn text(&self) -> String {
        match self {
            Line::Same(line) => line.clone(),
            Line::Around { head, tail } => format!("{head}…{tail}"),
        }
    }

    fn reads(&self, line: &str, value: &str) -> bool {
        match self {
            Line::Same(same) => same == line,
            Line::Around { head, tail } => {
                let own = line.strip_prefix(head.as_str());
                let own = own.and_then(|rest| rest.strip_suffix(tail.as_str()));
                own.is_some_and(|own| value.contains(own))
            }
        }
    }
}

fn reads_as(lines: &[Line], why: &str, value: &str) -> bool {
    let said: Vec<&str> = approvals_contract::lines(why).collect();
    let mut each = lines.iter().zip(&said);
    said.len() == lines.len() && each.all(|(line, said)| line.reads(said, value))
}

fn one_why(whys: &[(&str, impl AsRef<str>)]) -> Option<Vec<Line>> {
    let lines = |why| approvals_contract::lines(why).collect::<Vec<&str>>();
    let whys: Vec<(Vec<&str>, &str)> = whys
        .iter()
        .map(|(why, value)| (lines(why), value.as_ref()))
        .collect();
    let count = whys.first()?.0.len();
    if whys.iter().any(|(lines, _)| lines.len() != count) {
        return None;
    }
    let each = (0..count).map(|at| {
        let line = whys.iter().map(|(lines, value)| (lines[at], *value));
        one_sentence(&line.collect::<Vec<_>>())
    });
    each.collect()
}

fn one_sentence(whys: &[(&str, &str)]) -> Option<Line> {
    let (first, _) = *whys.first()?;
    if whys.iter().all(|(why, _)| *why == first) {
        return Some(Line::Same(first.to_owned()));
    }
    let head = whys.iter().fold(first, |head, (why, _)| shared(head, why));
    let rest = |why: &str| why[head.len()..].chars().rev().collect::<String>();
    let backwards = whys.iter().fold(rest(first), |tail, (why, _)| {
        shared(&tail, &rest(why)).to_owned()
    });
    let tail: String = backwards.chars().rev().collect();
    let accounted = |head: &str, tail: &str| {
        whys.iter()
            .all(|(why, value)| value.contains(&why[head.len()..why.len() - tail.len()]))
    };
    if !accounted(head, &tail) {
        return None;
    }
    let shorter = head.char_indices().rev().map(|(at, _)| &head[..at]);
    let shorter = shorter.take_while(|head| accounted(head, &tail));
    let head = shorter.last().unwrap_or(head);
    let later = tail.char_indices();
    let later = later.map(|(at, letter)| &tail[at + letter.len_utf8()..]);
    let later = later.take_while(|tail| accounted(head, tail));
    let tail = later.last().unwrap_or(&tail);
    Some(Line::Around {
        head: head.to_owned(),
        tail: tail.to_owned(),
    })
}

fn shared<'a>(one: &'a str, other: &str) -> &'a str {
    let same = one
        .chars()
        .zip(other.chars())
        .take_while(|(one, other)| one == other);
    let length: usize = same.map(|(letter, _)| letter.len_utf8()).sum();
    &one[..length]
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use serde_json::json;
    use view::methods::Value;

    use super::*;
    use crate::describe::{Asks, Fact};

    const TASK: &str = "duck://example-0a1b2c3d/@ducktape-industries/task/";

    fn archiving(n: u64, room: &str, why: String, from: String) -> Asked {
        let told = Told {
            program: "chat".into(),
            vote: None,
            title: "Archive a room".into(),
            facts: vec![Fact {
                label: "room".into(),
                value: Value::Text(room.into()),
            }],
            in_full: None,
            decoded: Some(json!({"archive": {"room": room}})),
            sent: None,
        };
        Asked {
            n,
            asker: 21,
            why,
            from: Some(from),
            at: None,
            asks: Rc::new(Asks::One(Said::Described(told))),
        }
    }

    fn of_one_task(rooms: &[&str]) -> Vec<Asked> {
        let each = rooms.iter().enumerate().map(|(at, room)| {
            let why = format!("Archive {room}\nYou can open {room} again.");
            archiving(at as u64, room, why, format!("{TASK}7"))
        });
        each.collect()
    }

    fn looks(asked: &[Asked]) -> usize {
        let asked: Vec<&Asked> = asked.iter().collect();
        let looks = Cell::new(0);
        gather(
            asked.len(),
            |at| act_and_origin(asked[at]),
            |group, at| {
                looks.set(looks.get() + 1);
                group.takes(&Names::empty(), &asked, at)
            },
        );
        looks.get()
    }

    #[test]
    fn a_request_is_looked_at_beside_a_group_of_its_own_origin_and_no_other() {
        let of_tasks = |count: u64| -> Vec<Asked> {
            let each = (0..count).map(|n| {
                let room = format!("room-{n}");
                archiving(n, &room, format!("Archive {room}"), format!("{TASK}{n}"))
            });
            each.collect()
        };
        assert_eq!((looks(&of_tasks(20)), looks(&of_tasks(800))), (0, 0));
        let of_one = |count: u64| -> Vec<Asked> {
            let rooms: Vec<String> = (0..count).map(|n| format!("room-{n}")).collect();
            of_one_task(&rooms.iter().map(String::as_str).collect::<Vec<_>>())
        };
        assert_eq!((looks(&of_one(20)), looks(&of_one(800))), (19, 799));
    }

    #[test]
    fn a_group_joined_one_by_one_says_what_its_members_say_read_all_at_once() {
        let rooms = ["lab-1", "lab-2", "attic", "l", "lab-10"];
        for upto in 2..=rooms.len() {
            let asked = of_one_task(&rooms[..upto]);
            let groups = requests(&Names::empty(), &asked);
            let whys: Vec<(&str, &str)> = (asked.iter().zip(rooms))
                .map(|(asked, room)| (asked.why.as_str(), room))
                .collect();
            let at_once: Vec<String> = one_why(&whys).unwrap().iter().map(Line::text).collect();
            assert_eq!(groups.len(), 1, "{upto}");
            assert_eq!(groups[0].why, at_once.join("\n"), "{upto}");
        }
    }

    #[test]
    fn a_why_that_holds_the_mark_of_a_gap_is_read_as_its_own_words() {
        let mut asked = of_one_task(&["alpha", "beta"]);
        for request in &mut asked {
            request.why = "Archive … now".into();
        }
        let gamma = "Archive gamma now".to_owned();
        asked.push(archiving(2, "gamma", gamma, format!("{TASK}7")));
        let groups = requests(&Names::empty(), &asked);
        let members: Vec<&[usize]> = groups.iter().map(|group| &group.members[..]).collect();
        assert_eq!(members, [&[0, 1][..], &[2]]);
    }

    fn text(line: Option<Line>) -> Option<String> {
        line.map(|line| line.text())
    }

    fn texts(lines: Option<Vec<Line>>) -> Option<String> {
        let lines: Vec<String> = lines?.iter().map(Line::text).collect();
        Some(lines.join("\n"))
    }

    #[test]
    fn one_leaf_apart_is_told_from_two_and_from_another_shape() {
        let transfer = |key: &str, to: Json| json!({"transfer": {"key": key, "to": to}});
        let group = |n: u64| json!({"group": n});
        let one = transfer("6b", group(1));
        assert_eq!(leaves_apart(&one, &one), 0);
        assert_eq!(leaves_apart(&one, &transfer("6c", group(1))), 1);
        assert_eq!(leaves_apart(&one, &transfer("6c", group(2))), 2);
        let to_account = transfer("6b", json!({"account": 1}));
        assert_eq!(leaves_apart(&one, &to_account), OTHER_SHAPE);
        let longer = json!({"add": [1, 2]});
        assert_eq!(leaves_apart(&longer, &json!({"add": [1]})), OTHER_SHAPE);
    }

    #[test]
    fn sentences_are_one_only_where_the_listed_value_accounts_for_what_differs() {
        let auth = ("auth 저장소를 옮깁니다", "k/auth");
        let ccs = ("ccs 저장소를 옮깁니다", "k/ccs");
        let said = text(one_sentence(&[auth, ccs]));
        assert_eq!(said.as_deref(), Some("… 저장소를 옮깁니다"));
        let same = text(one_sentence(&[("Move it", "a"), ("Move it", "b")]));
        assert_eq!(same.as_deref(), Some("Move it"));
        let more = ("ccs 저장소를 옮기고 지웁니다", "k/ccs");
        assert_eq!(one_sentence(&[auth, more]), None);
    }

    #[test]
    fn whys_of_several_lines_are_one_only_line_by_line() {
        let auth = (
            "auth 저장소를 옮깁니다\nauth는 되돌릴 수 있습니다",
            "k/auth",
        );
        let ccs = ("ccs 저장소를 옮깁니다\nccs는 되돌릴 수 있습니다", "k/ccs");
        let said = texts(one_why(&[auth, ccs]));
        let told = "… 저장소를 옮깁니다\n…는 되돌릴 수 있습니다";
        assert_eq!(said.as_deref(), Some(told));
        let warns = ("ccs 저장소를 옮깁니다\nccs는 되돌릴 수 없습니다", "k/ccs");
        assert_eq!(one_why(&[auth, warns]), None);
        let more = ("ccs 저장소를 옮깁니다", "k/ccs");
        assert_eq!(one_why(&[auth, more]), None);
    }

    #[test]
    fn a_run_shared_from_both_ends_is_counted_once() {
        let said = text(one_sentence(&[("move aa", "aa"), ("move aaa", "aaa")]));
        assert_eq!(said.as_deref(), Some("move …"));
    }

    #[test]
    fn letters_two_values_share_stay_with_the_value() {
        let closed = [("alpha를 닫습니다", "alpha"), ("beta를 닫습니다", "beta")];
        let said = text(one_sentence(&closed));
        assert_eq!(said.as_deref(), Some("…를 닫습니다"));
        let closed = [("Close lab-1 now", "lab-1"), ("Close lab-2 now", "lab-2")];
        let said = text(one_sentence(&closed));
        assert_eq!(said.as_deref(), Some("Close … now"));
    }
}
