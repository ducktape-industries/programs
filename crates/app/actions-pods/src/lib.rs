//! The `actions-pods` program: an `actions` runner that runs each check it claims as one compute
//! run, hears that run's events, records its outputs, reports the check and lets the run go;
//! `Sweep` settles the runs a check left (`rules.rs`).
mod kept;
mod program;
mod rules;
#[cfg(test)]
mod tests;

pub use actions_pods_contract::*;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::ActionsPods;

// The tag actions offers checks under, and the one compute delivers a check's run events under.
pub fn offered_as() -> Vec<u8> {
    vec![0]
}

pub fn heard_as(check: u64) -> Vec<u8> {
    let mut tag = vec![2];
    tag.extend(abi::encode(&check));
    tag
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub labels: Vec<String>,
    pub wants: Vec<(String, compute::Want)>,
    pub lines: Vec<String>,
}

impl Config {
    pub fn registered(&self) -> Vec<String> {
        let mut labels = self.labels.clone();
        for (label, _) in &self.wants {
            if !labels.contains(label) {
                labels.push(label.clone());
            }
        }
        labels
    }

    pub fn want_for(&self, runs_on: &[String]) -> compute::Want {
        self.wants
            .iter()
            .find(|(label, _)| runs_on.contains(label))
            .map(|(_, want)| want.clone())
            .unwrap_or_default()
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Offer(offer) => (
            format!("Take check {}", offer.check),
            vec![field("check", Value::count(offer.check))],
        ),
        Op::Run { check } => (
            format!("Run check {check} on a compute machine"),
            vec![field("check", Value::count(*check))],
        ),
        Op::Heard { check, event } => (
            format!("Hear check {check}'s run {} event {}", event.id, event.seq),
            vec![
                field("check", Value::count(*check)),
                field("data", Value::count(event.data.len() as u64)),
            ],
        ),
        Op::Sweep => ("Settle the runs of checks".to_owned(), Vec::new()),
        Op::Register => ("Register with actions again".to_owned(), Vec::new()),
        Op::Migrate { limit } => (
            format!("Delete up to {limit} time-limit rows"),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
    };
    describe::Description { title, fields }
}

#[test]
fn the_tags_are_the_ops_own() {
    let offer = Op::Offer(actions::Offer { check: 1 });
    let event = Event {
        id: 1,
        seq: 0,
        data: Vec::new(),
    };
    let heard = Op::Heard { check: 9, event };
    let tags = [
        Op::Run { check: 1 },
        Op::Sweep,
        Op::Register,
        Op::Migrate { limit: 1 },
    ];
    assert_eq!(abi::encode(&offer)[..1], offered_as());
    assert_eq!(abi::encode(&heard)[..9], heard_as(9));
    let firsts: Vec<u8> = tags.iter().map(|op| abi::encode(op)[0]).collect();
    assert_eq!(firsts, [1, 3, 6, 7]);
    assert!(
        Op::try_from_slice(&[5]).is_err(),
        "SetConcurrent's tag stays retired"
    );
}
