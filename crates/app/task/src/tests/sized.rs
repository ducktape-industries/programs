//! How much there is to work out in a task: said as it opens or later, told with what was said first and the most it ever
//! was, and answered for its link to whoever gives the work to somebody by it.
use Size::{Large, Middle, Small};

use super::*;

const OPENED: TaskId = 1104;

fn opened(size: Option<Size>) -> MockHost {
    let host = host_numbered_from(OPENED);
    let title = "The opening hours are the winter ones".to_owned();
    let now = "reading the page".to_owned();
    let (owner, requester) = (Some(TECH), Some(ORTHORY));
    let (links, brief) = (vec![PAGE.to_owned()], String::new());
    let op = match size {
        Some(size) => Op::OpenSized {
            title,
            owner,
            requester,
            now,
            links,
            brief,
            parent: None,
            size,
        },
        None => Op::Open {
            title,
            owner,
            requester,
            now,
            links,
            brief,
        },
    };
    send(&host, ORTHORY, op).unwrap();
    host
}

fn set(host: &MockHost, by: u64, size: Size) {
    send(host, by, Op::SetSize { task: OPENED, size }).unwrap();
}

fn first_most_now_and_by(host: &MockHost) -> Option<(Size, Size, Size, u64)> {
    let asked = Query::Sizes {
        tasks: vec![1, OPENED],
        page: page(),
    };
    let Reply::Sizes(listed) = ask(host, asked) else {
        panic!("how much there is to work out in tasks");
    };
    let (told, sizing) = listed.items.into_iter().next()?;
    assert_eq!(told, OPENED);
    let sizing = sizing.read().unwrap();
    Some((sizing.first, sizing.most, sizing.now, sizing.at.by))
}

fn by_its_link(host: &MockHost, tail: &str) -> Option<Size> {
    let asked = Query::LinkSizes(::store::sizes::LinkSizes {
        paths: vec![vec![tail.to_owned()]],
        page: page(),
    });
    let Reply::LinkSizes(told) = ask(host, asked) else {
        panic!("the size of what a link names");
    };
    let [(_, size)] = told.items.try_into().unwrap();
    size
}

#[test]
fn a_task_opened_with_a_size_is_the_task_open_makes_and_says_it_by_its_link() {
    let (sized, plain) = (opened(Some(Small)), opened(None));
    assert_eq!(task(&sized, OPENED), task(&plain, OPENED));
    assert_eq!(steps(&sized, OPENED), steps(&plain, OPENED));
    assert_eq!(
        first_most_now_and_by(&sized),
        Some((Small, Small, Small, ORTHORY))
    );
    assert_eq!(by_its_link(&sized, "1104"), Some(Small));
    assert_eq!(first_most_now_and_by(&plain), None);
    for unsaid in ["1104", "9", "a room"] {
        assert_eq!(by_its_link(&plain, unsaid), None, "{unsaid}");
    }
}

#[test]
fn a_size_said_again_keeps_the_first_and_the_most_and_is_no_step() {
    let host = opened(None);
    let before = steps(&host, OPENED);
    for (size, stands) in [
        (Middle, (Middle, Middle, Middle, TECH)),
        (Large, (Middle, Large, Large, TECH)),
        (Small, (Middle, Large, Small, TECH)),
    ] {
        set(&host, TECH, size);
        assert_eq!(first_most_now_and_by(&host), Some(stands));
        assert_eq!(by_its_link(&host, "1104"), Some(size));
    }
    set(&host, ORTHORY, Small);
    let still = Some((Middle, Large, Small, TECH));
    assert_eq!(first_most_now_and_by(&host), still, "said so already");
    assert_eq!(steps(&host, OPENED), before);
}
