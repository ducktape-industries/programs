//! Which requests, and which ops of one request, are alike: the same act in everything that will
//! run but one thing, which the group then lists whole. What differs anywhere else, or cannot be
//! read, stands alone, so nothing different hides among similar ones.
use approvals_contract::Answered;
use serde_json::Value as Json;
use view::accounts::Names;

use crate::describe::{Asks, Said};
use crate::read::{Asked, Given};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) members: Vec<usize>,
    pub(crate) varies: Option<usize>,
    pub(crate) why: String,
}

impl Group {
    fn alone(at: usize, why: &str) -> Group {
        Group {
            members: vec![at],
            varies: None,
            why: why.to_owned(),
        }
    }

    pub(crate) fn first(&self) -> usize {
        self.members.first().copied().unwrap_or_default()
    }

    pub(crate) fn is_alone(&self) -> bool {
        self.varies.is_none()
    }
}

pub(crate) fn requests(names: &Names, asked: &[Asked]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for (at, request) in asked.iter().enumerate() {
        let joined = groups
            .iter()
            .enumerate()
            .find_map(|(held, group)| Some((held, joined(names, asked, group, at)?)));
        match joined {
            Some((held, group)) => groups[held] = group,
            None => groups.push(Group::alone(at, &request.why)),
        }
    }
    groups
}

pub(crate) fn answers(
    names: &Names,
    given: &[Given],
    day: impl Fn(&Given) -> Option<String>,
) -> Vec<Group> {
    let asked: Vec<Asked> = given.iter().map(|given| given.asked.clone()).collect();
    let mut groups: Vec<Group> = Vec::new();
    for (at, answer) in given.iter().enumerate() {
        let above = groups.last().filter(|group| {
            let above = &given[group.first()];
            let same_answer = same_kind(&above.answered, &answer.answered);
            same_answer && day(above) == day(answer)
        });
        match above.and_then(|group| joined(names, &asked, group, at)) {
            Some(group) => {
                groups.pop();
                groups.push(group);
            }
            None => groups.push(Group::alone(at, &answer.asked.why)),
        }
    }
    groups
}

pub(crate) fn ops(ops: &[Said]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for at in 0..ops.len() {
        let joined = groups.iter().enumerate().find_map(|(held, group)| {
            let members = with(group, at);
            let varies = varies(&members.iter().map(|at| &ops[*at]).collect::<Vec<_>>())?;
            let group = Group {
                members,
                varies: Some(varies),
                why: String::new(),
            };
            Some((held, group))
        });
        match joined {
            Some((held, group)) => groups[held] = group,
            None => groups.push(Group::alone(at, "")),
        }
    }
    groups.sort_by_key(|group| !group.is_alone());
    groups
}

fn same_kind(one: &Answered, other: &Answered) -> bool {
    std::mem::discriminant(one) == std::mem::discriminant(other)
}

fn with(group: &Group, at: usize) -> Vec<usize> {
    let mut members = group.members.clone();
    members.push(at);
    members
}

fn joined(names: &Names, asked: &[Asked], group: &Group, at: usize) -> Option<Group> {
    let origin = |at: usize| (asked[at].asker, &asked[at].from);
    if origin(group.first()) != origin(at) {
        return None;
    }
    let members = with(group, at);
    let mut said = Vec::with_capacity(members.len());
    for member in &members {
        match &*asked[*member].asks {
            Asks::One(one) => said.push(one),
            Asks::Several { .. } => return None,
        }
    }
    let varies = varies(&said)?;
    let whys = members.iter().zip(&said).map(|(member, said)| {
        let value = match said {
            Said::Described(told) => told.facts[varies].text(names),
            Said::Unread(_) => String::new(),
        };
        (asked[*member].why.as_str(), value)
    });
    let whys: Vec<(&str, String)> = whys.collect();
    let whys: Vec<(&str, &str)> = (whys.iter())
        .map(|(why, value)| (*why, value.as_str()))
        .collect();
    Some(Group {
        why: one_why(&whys)?,
        members,
        varies: Some(varies),
    })
}

fn varies(said: &[&Said]) -> Option<usize> {
    let (first, rest) = said.split_first()?;
    let mut apart = rest.iter().map(|other| only_difference(first, other));
    let varies = apart.next()??;
    apart.all(|at| at == Some(varies)).then_some(varies)
}

fn only_difference(one: &Said, other: &Said) -> Option<usize> {
    let (Said::Described(one), Said::Described(other)) = (one, other) else {
        return None;
    };
    let act = |told: &crate::describe::Told| {
        let labels: Vec<String> = told.facts.iter().map(|fact| fact.label.clone()).collect();
        (
            told.program.clone(),
            told.vote.clone(),
            told.title.clone(),
            labels,
        )
    };
    if act(one) != act(other) {
        return None;
    }
    if one.in_full.is_some() || other.in_full.is_some() {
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

fn one_why(whys: &[(&str, &str)]) -> Option<String> {
    let lines = |why| approvals_contract::lines(why).collect::<Vec<&str>>();
    let whys: Vec<(Vec<&str>, &str)> = whys
        .iter()
        .map(|(why, value)| (lines(why), *value))
        .collect();
    let count = whys.first()?.0.len();
    if whys.iter().any(|(lines, _)| lines.len() != count) {
        return None;
    }
    let each = (0..count).map(|at| {
        let line = whys.iter().map(|(lines, value)| (lines[at], *value));
        one_sentence(&line.collect::<Vec<_>>())
    });
    let each: Option<Vec<String>> = each.collect();
    Some(each?.join("\n"))
}

fn one_sentence(whys: &[(&str, &str)]) -> Option<String> {
    let (first, _) = *whys.first()?;
    if whys.iter().all(|(why, _)| *why == first) {
        return Some(first.to_owned());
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
    Some(format!("{head}…{tail}"))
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
    use serde_json::json;

    use super::*;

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
        let said = one_sentence(&[auth, ccs]);
        assert_eq!(said.as_deref(), Some("… 저장소를 옮깁니다"));
        let same = one_sentence(&[("Move it", "a"), ("Move it", "b")]);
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
        let said = one_why(&[auth, ccs]);
        let told = "… 저장소를 옮깁니다\n…는 되돌릴 수 있습니다";
        assert_eq!(said.as_deref(), Some(told));
        let warns = ("ccs 저장소를 옮깁니다\nccs는 되돌릴 수 없습니다", "k/ccs");
        assert_eq!(one_why(&[auth, warns]), None);
        let more = ("ccs 저장소를 옮깁니다", "k/ccs");
        assert_eq!(one_why(&[auth, more]), None);
    }

    #[test]
    fn a_run_shared_from_both_ends_is_counted_once() {
        let said = one_sentence(&[("move aa", "aa"), ("move aaa", "aaa")]);
        assert_eq!(said.as_deref(), Some("move …"));
    }

    #[test]
    fn letters_two_values_share_stay_with_the_value() {
        let said = one_sentence(&[("alpha를 닫습니다", "alpha"), ("beta를 닫습니다", "beta")]);
        assert_eq!(said.as_deref(), Some("…를 닫습니다"));
        let said = one_sentence(&[("Close lab-1 now", "lab-1"), ("Close lab-2 now", "lab-2")]);
        assert_eq!(said.as_deref(), Some("Close … now"));
    }
}
