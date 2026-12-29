//! What people read of tasks: a task's NOW lines, everyone's finished tasks by when they finished,
//! and a task found by its number and words, each kept as it is written and found again after an
//! upgrade over rows kept before.
use super::*;
use store::said::LinkSaid;

fn says(host: &MockHost, task: TaskId, now: &str) {
    let now = now.to_owned();
    send(host, TECH, Op::SetNow { task, now }).unwrap();
}

fn ends(host: &MockHost, task: TaskId, status: Status, time: u64) {
    send_at(host, TECH, time, Op::SetStatus { task, status }).unwrap();
}

fn one_at_a_time(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest::resume(after, 1)
}

fn read_through<T>(
    mut read: impl FnMut(PageRequest) -> PageResponse<T>,
    whole: impl Fn(T) -> String,
) -> Vec<String> {
    let mut found = Vec::new();
    let mut after = None;
    loop {
        let page = read(one_at_a_time(after));
        found.extend(page.items.into_iter().map(&whole));
        after = page.next;
        if after.is_none() {
            return found;
        }
    }
}

fn said_of(host: &MockHost, tail: &str) -> Vec<String> {
    let read = |page| {
        let path = vec![tail.to_owned()];
        match ask(host, Query::LinkSaid(LinkSaid { path, page })) {
            Reply::LinkSaid(said) => said,
            other => panic!("{other:?}"),
        }
    };
    read_through(read, |line| {
        let line = line.read().unwrap();
        format!("{} {} {}", line.seq, line.by, line.text)
    })
}

fn finished_between(host: &MockHost, from: u64, until: u64) -> Vec<String> {
    let read = |page| match ask(host, Query::FinishedBetween { from, until, page }) {
        Reply::FinishedAt(finished) => finished,
        other => panic!("{other:?}"),
    };
    read_through(read, |(task, status, time)| {
        format!("{task} {} {}", status.word(), time - env().time)
    })
}

fn found(host: &MockHost, text: &str) -> Vec<TaskId> {
    let read = |page| {
        let text = text.to_owned();
        match ask(host, Query::Search { text, page }) {
            Reply::Tasks(tasks) => tasks,
            other => panic!("{other:?}"),
        }
    };
    let ids = read_through(read, |task| task.id.to_string());
    ids.iter().map(|id| id.parse().unwrap()).collect()
}

fn walk_again(host: &MockHost) {
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
}

#[test]
fn what_was_said_of_a_task_is_read_newest_first_without_the_steps_between() {
    let host = host_numbered_from(1104);
    open(&host, "a").unwrap();
    let note = Op::Note {
        task: 1104,
        text: "a note".into(),
    };
    send(&host, TECH, note).unwrap();
    says(&host, 1104, "building it");
    says(&host, 1104, "");
    says(&host, 1104, "it is live");
    let story = [
        "6 21 it is live",
        "4 21 building it",
        "1 15 reading the spec",
    ];
    assert_eq!(said_of(&host, "1104"), story);
    assert!(said_of(&host, "1105").is_empty(), "no such task");
    assert!(said_of(&host, "general").is_empty(), "no task's number");

    let ctx = host.exec(env());
    for kept in state::NOWS.all(&ctx).unwrap() {
        state::NOWS.remove(&ctx, &kept);
    }
    assert!(said_of(&host, "1104").is_empty());
    walk_again(&host);
    assert_eq!(said_of(&host, "1104"), story);
}

#[test]
fn what_finished_in_a_stretch_is_told_with_how_and_when_the_last_first() {
    let host = host_numbered_from(1104);
    for title in ["before", "first", "dropped", "open", "at its end"] {
        open(&host, title).unwrap();
    }
    let hour = env().time;
    ends(&host, 1104, Status::Done, hour - 1);
    ends(&host, 1105, Status::Done, hour);
    ends(&host, 1106, Status::Cancelled, hour + 5);
    ends(&host, 1108, Status::Done, hour + 9);
    assert_eq!(
        finished_between(&host, hour, hour + 9),
        ["1106 cancelled 5", "1105 done 0"]
    );
    assert!(finished_between(&host, hour + 9, hour).is_empty());

    ends(&host, 1106, Status::Done, hour + 7);
    ends(&host, 1105, Status::Active, hour + 8);
    let stands = ["1108 done 9", "1106 done 5"];
    assert_eq!(
        finished_between(&host, hour, u64::MAX),
        stands,
        "one done after it was cancelled finished once, and one opened again has not"
    );

    let ctx = host.exec(env());
    for (kept, _) in state::FINISHED_BY_TIME.all(&ctx).unwrap() {
        state::FINISHED_BY_TIME.remove(&ctx, &kept);
    }
    assert!(finished_between(&host, hour, u64::MAX).is_empty());
    walk_again(&host);
    assert_eq!(finished_between(&host, hour, u64::MAX), stands);
}

#[test]
fn a_task_is_found_by_its_number_and_by_every_word_of_its_title_and_now() {
    let host = host_numbered_from(1104);
    for title in ["Phone runs hot", "Phone call drops", "전화 화면이 멈춤"] {
        open(&host, title).unwrap();
    }
    ends(&host, 1104, Status::Done, env().time);
    says(&host, 1105, "the call is kept while the phone sleeps");
    for number in ["1105", "#1105", "task 1105", "T-1105", "t-1105"] {
        assert_eq!(found(&host, number), [1105], "{number}");
    }
    assert_eq!(found(&host, "task"), [1106, 1105, 1104]);
    assert_eq!(found(&host, "task sle"), [1105]);
    assert_eq!(found(&host, "phone"), [1105, 1104], "finished ones too");
    assert_eq!(found(&host, "phone ho"), [1104], "the last word is begun");
    assert_eq!(found(&host, "sle"), [1105]);
    assert_eq!(found(&host, "화면"), [1106]);
    assert!(found(&host, "phone screen").is_empty());
    assert_eq!(found(&host, "p"), [1105, 1104], "each once, whatever words");

    says(&host, 1105, "done");
    assert!(found(&host, "sle").is_empty(), "a word its NOW let go");
    let title = "A call that drops".to_owned();
    send(&host, TECH, Op::Retitle { task: 1105, title }).unwrap();
    assert_eq!(found(&host, "phone"), [1104]);

    let nothing = Query::Search {
        text: " ".into(),
        page: page(),
    };
    assert!(Task::query(&host.query(env()), nothing).is_err());

    let ctx = host.exec(env());
    for kept in state::WORDS.all(&ctx).unwrap() {
        state::WORDS.remove(&ctx, &kept);
    }
    assert!(found(&host, "call").is_empty());
    walk_again(&host);
    assert_eq!(found(&host, "call"), [1105]);
}

#[test]
fn a_search_over_more_words_than_one_read_lists_tells_each_task_once() {
    let host = host_numbered_from(1);
    let titles: Vec<String> = (0..30).map(|n| format!("w{n:02} w{:02}", n + 1)).collect();
    for title in &titles {
        open(&host, title).unwrap();
    }
    let mut all = found(&host, "w");
    assert_eq!(all.len(), titles.len());
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), titles.len());
}

fn links(host: &MockHost, text: &str) -> Vec<[String; 3]> {
    links_by(host, text, store::found::FoundBy::Name)
}

fn links_by(host: &MockHost, text: &str, by: store::found::FoundBy) -> Vec<[String; 3]> {
    let mut links = Vec::new();
    let mut after = None;
    loop {
        let asked = Query::LinksFound(store::found::LinksFound {
            text: text.to_owned(),
            page: one_at_a_time(after),
        });
        let Reply::LinksFound(page) = ask(host, asked) else {
            panic!("LinksFound answers links");
        };
        let found = page.items.iter().map(|link| link.read().unwrap());
        let found = found.filter(|link| link.by == by);
        links.extend(found.map(|link| [link.address, link.name, link.beside]));
        after = page.next;
        if after.is_none() {
            return links;
        }
    }
}

#[test]
fn whoever_looks_for_a_task_finds_it_by_its_number_and_title_and_then_by_what_its_now_says() {
    let host = host_numbered_from(1104);
    for title in ["Phone runs hot", "Phone call drops", "전화 화면이 멈춤"] {
        open(&host, title).unwrap();
    }
    ends(&host, 1104, Status::Done, env().time);
    says(&host, 1105, "the screen sleeps");
    let row = |id: TaskId, title: &str, beside: &str| {
        let address = ducklink::path(PROGRAM, &[&id.to_string()]).unwrap();
        [address, format!("{id} · {title}"), beside.to_owned()]
    };
    let [hot, drops, stuck] = [
        row(1104, "Phone runs hot", "Done"),
        row(1105, "Phone call drops", "Todo"),
        row(1106, "전화 화면이 멈춤", "Todo"),
    ];
    let finds_all = || {
        for number in ["1105", "#1105", "task 1105", "T-1105", "t-1105"] {
            assert_eq!(
                links(&host, number),
                std::slice::from_ref(&drops),
                "{number}"
            );
        }
        assert_eq!(links(&host, "phone"), [drops.clone(), hot.clone()]);
        assert_eq!(links(&host, "화면"), std::slice::from_ref(&stuck));
        for nothing in ["sleeps", "task", "", "->"] {
            assert_eq!(
                links(&host, nothing),
                Vec::<[String; 3]>::new(),
                "{nothing}"
            );
        }
    };
    finds_all();
    let said = |text: &str| links_by(&host, text, store::found::FoundBy::Words);
    let mut sleeps = drops.clone();
    sleeps[2] = format!("{} · {}", sleeps[1], sleeps[2]);
    sleeps[1] = "…sleeps".to_owned();
    assert_eq!(said("sleeps"), [sleeps]);
    assert_eq!(said("phone"), Vec::<[String; 3]>::new(), "told by its name");

    let ctx = host.exec(env());
    for kept in state::TITLE_WORDS.all(&ctx).unwrap() {
        state::TITLE_WORDS.remove(&ctx, &kept);
    }
    ctx.delete(b"titles-whole".to_vec());
    let asked = Query::LinksFound(store::found::LinksFound {
        text: "phone".to_owned(),
        page: page(),
    });
    let half_read = Task::query(&host.query(env()), asked);
    assert_eq!(half_read.unwrap_err().code, ::program::code::WRONG_STATE);
    walk_again(&host);
    finds_all();
}
