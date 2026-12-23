//! The `wake` program: an account arms a wake on one event (a block's height, a forge ref, change
//! or commit check, a files path, a program's code, a clear chat place), and the first time it
//! happens wake tells that account, through attribution, as a `Result` on its object `wake/<id>` (`rules.rs`).
mod kept;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod upgrade;

pub use program::Wake;
pub use wake_contract::*;

pub fn pod_event_as(id: u64) -> Vec<u8> {
    let mut deliver = vec![4];
    deliver.extend(id.to_le_bytes());
    deliver
}

pub fn announced_as() -> Vec<u8> {
    vec![12]
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let wake = |id: &u64| field("wake", Value::count(*id));
    let armed_for = |listener: &Option<u64>| {
        let named = listener.map(|listener| field("listener", Value::count(listener)));
        named.into_iter().collect::<Vec<_>>()
    };
    let (title, fields) = match op {
        Op::WakeOn { event } => (format!("Wake on {}", rules::what(event)), Vec::new()),
        Op::Cancel { id } => (format!("Cancel wake {id}"), vec![wake(id)]),
        Op::Due => ("A wake's block has come".to_owned(), Vec::new()),
        Op::PodWait { id } => (format!("End wake {id}, a pod wake"), vec![wake(id)]),
        Op::PodEvent { id, .. } => (format!("End wake {id}, a pod wake"), vec![wake(id)]),
        Op::Forged(_) => ("Hear a ref or a change forge moved".to_owned(), Vec::new()),
        Op::Filed(_) => ("Hear a files commit".to_owned(), Vec::new()),
        Op::Fan { firing } => (format!("End the next wake up to {}", firing.hi), Vec::new()),
        Op::Placed(_) => ("Hear a place's hold or draft end".to_owned(), Vec::new()),
        Op::Announced(activity) => (format!("Hear activity {}", activity.n), Vec::new()),
        Op::CarryOn => ("Move wake's older rows on by a page".to_owned(), Vec::new()),
        Op::Subscribe { limit } => (
            format!("Subscribe the places of {limit} clear wakes"),
            Vec::new(),
        ),
        Op::WakeListener { listener, event } => (
            format!("Wake on {}", rules::what(event)),
            vec![field("listener", Value::count(*listener))],
        ),
        Op::WakeSince {
            listener, event, ..
        }
        | Op::WakeMarked {
            listener,
            event,
            seen: Some(_),
            ..
        } => (
            format!("Wake on {} since it was last read", rules::what(event)),
            armed_for(listener),
        ),
        Op::WakeMarked {
            listener, event, ..
        } => (
            format!("Wake on {}", rules::what(event)),
            armed_for(listener),
        ),
    };
    describe::Description { title, fields }
}

#[test]
fn the_tags_are_the_ops_own() {
    let event = Event {
        id: 1,
        seq: 0,
        data: Vec::new(),
    };
    let heard = Op::PodEvent { id: 9, event };
    assert_eq!(abi::encode(&heard)[..9], pod_event_as(9));
    let activity = subscriptions_contract::Announcement {
        n: 1,
        addresses: vec!["@ducktape-industries/forge/notes".into()],
        kind: "moved".into(),
        by: None,
        height: 1,
        text: String::new(),
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    };
    assert_eq!(abi::encode(&Op::Announced(activity))[..1], announced_as());
}
