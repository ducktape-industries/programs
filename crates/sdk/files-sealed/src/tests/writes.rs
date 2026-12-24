//! What is written below a sealed folder reads back opened, holds only envelopes on the chain, and a
//! folder closed is sealed again under a group of its own.
use files::Layout;
use mls_groups::generation_of;
use view::methods::Query as Ask;

use super::*;
use crate::Held;

const FOLDER: &str = "/shared/finance";

fn submit(net: &Network, op: Op) -> Vec<u8> {
    net.submit(net.me(), files::PROGRAM, &op).unwrap()
}

fn guard(net: &Network) -> u64 {
    submit(
        net,
        Op::Commit {
            base: None,
            message: "Make a folder".into(),
            changes: vec![Change::Mkdir {
                path: FOLDER.into(),
            }],
        },
    );
    submit(
        net,
        Op::Guard {
            path: FOLDER.into(),
        },
    );
    let mine = ownership::Op::Create {
        name: "Finance".into(),
        write: ownership::Writers::Owner,
    };
    abi::decode(&net.submit(net.me(), ownership::PROGRAM, &mine).unwrap()).unwrap()
}

struct Finance {
    laptop: Laptop,
    held: Rc<Held<Host>>,
}

impl Finance {
    fn new(net: &Network) -> Self {
        let mut laptop = Laptop::new(net);
        let (me, signer) = (laptop.seat.account, laptop.seat.signer.clone());
        let held = laptop
            .run(async move |host| {
                let slot = Slot::<Host>::default();
                let held = mls_view::ready(&host, &slot, me).await?;
                mls_view::enroll(&host, &held, &signer).await?;
                Ok(held)
            })
            .unwrap();
        Self { laptop, held }
    }

    fn seal(&mut self, policy: u64) {
        let held = self.held.clone();
        let policies = (policy, policy, policy);
        self.laptop
            .run(async move |host| seal(&host, &held, FOLDER, policies, Layout::Shared).await)
            .unwrap();
    }

    fn sealed(&mut self) -> SealedState {
        let sealed = self
            .laptop
            .run(async move |host| state(&host, FOLDER).await)
            .unwrap();
        sealed.expect("the folder is sealed")
    }

    fn write(
        &mut self,
        change: impl AsyncFnOnce(&Host, &Opened<'_, Host>) -> Vec<Change> + 'static,
    ) {
        let held = self.held.clone();
        self.laptop
            .run(async move |host| {
                let sealed = state(&host, FOLDER).await?.expect("the folder is sealed");
                let opened = opened(&host, &held, &sealed).await?.expect("a member");
                let changes = change(&host, &opened).await;
                let head = host.query(ask::Head).await?;
                let op = opened.op(head.map(|row| row.id), "A sealed change", changes);
                host.submit_files(op).await
            })
            .unwrap();
    }

    fn shown(&mut self, below: &[&str]) -> Vec<(String, Option<String>)> {
        let held = self.held.clone();
        let below: Vec<String> = below.iter().map(|name| (*name).to_owned()).collect();
        self.laptop
            .run(async move |host| {
                let sealed = state(&host, FOLDER).await?.expect("the folder is sealed");
                let opened = opened(&host, &held, &sealed).await?.expect("a member");
                let listed = opened.list(&host, &below).await?;
                let mut shown = Vec::new();
                for named in listed {
                    let text = match &named.entry.node {
                        NodeRow::Dir { .. } => None,
                        _ => {
                            let (bytes, _) = opened.read(&host, &named, 100).await?;
                            Some(String::from_utf8(bytes).unwrap())
                        }
                    };
                    shown.push((named.name, text));
                }
                Ok(shown)
            })
            .unwrap()
    }
}

fn file(name: &str, text: &str) -> (String, Option<String>) {
    (name.to_owned(), Some(text.to_owned()))
}

fn dir(name: &str) -> (String, Option<String>) {
    (name.to_owned(), None)
}

fn text(text: &str) -> Source {
    Source::Bytes(text.as_bytes().to_vec())
}

async fn found(host: &Host, opened: &Opened<'_, Host>, name: &str) -> Named {
    let listed = opened.list(host, &[]).await.unwrap();
    let mut listed = listed.into_iter().filter(|named| named.name == name);
    listed.next().expect("what is moved")
}

#[test]
fn what_is_written_moved_and_removed_below_a_sealed_folder_reads_back_opened() {
    let net = network();
    let policy = guard(&net);
    let mut finance = Finance::new(&net);
    finance.seal(policy);
    let archive = ["archive".to_owned()];
    finance.write(async move |host, opened| {
        let mut changes = opened.mkdir(host, &[], "archive").await.unwrap();
        let budget = opened.put(host, &[], "budget.md", &text("Q4: 12k")).await;
        let notes = opened
            .put(host, &archive, "notes.md", &text("reviewed"))
            .await;
        changes.extend([budget.unwrap(), notes.unwrap()]);
        changes
    });
    let budget = file("budget.md", "Q4: 12k");
    let notes = file("notes.md", "reviewed");
    assert_eq!(finance.shown(&[]), [dir("archive"), budget]);
    assert_eq!(finance.shown(&["archive"]), std::slice::from_ref(&notes));
    let asked = ask::List {
        path: FOLDER.into(),
        at: None,
        page: files::PageRequest::every(),
    };
    let listed = finance
        .laptop
        .run(async move |host| host.query(asked).await);
    let kept = format!("{:?}", listed.unwrap());
    for word in ["budget", "archive", "notes"] {
        assert!(!kept.contains(word), "the chain holds {word}");
    }

    finance.write(async move |host, opened| {
        let budget = found(host, opened, "budget.md").await;
        let archive = found(host, opened, "archive").await;
        let mut changes = opened.moved(host, &budget, &[], "2026.md").await.unwrap();
        changes.extend(opened.moved(host, &archive, &[], "old").await.unwrap());
        changes
    });
    assert_eq!(finance.shown(&[]), [file("2026.md", "Q4: 12k"), dir("old")]);
    assert_eq!(finance.shown(&["old"]), [notes]);

    finance.write(async move |_, opened| {
        let mut changes = opened.remove(&[], "2026.md", false).unwrap();
        changes.extend(opened.remove(&[], "old", true).unwrap());
        changes
    });
    assert_eq!(finance.shown(&[]), []);
}

impl Finance {
    fn searched(&mut self, asked: &'static str) -> (Vec<Vec<String>>, usize) {
        let folders_read = |finance: &Finance| {
            let asked = finance.laptop.cx.host().requests::<Ask<files::Files>>();
            let read = |query: &&files::Query| matches!(query, files::Query::Folder { .. });
            asked.iter().filter(read).count()
        };
        let before = folders_read(self);
        let held = self.held.clone();
        let hits = self
            .laptop
            .run(async move |host| {
                let sealed = state(&host, FOLDER).await?.expect("the folder is sealed");
                let opened = opened(&host, &held, &sealed).await?.expect("a member");
                let mut index = index::load(&host, &held, FOLDER).await?;
                if index.bring_up(&host, &opened).await? {
                    index::keep(&host, &held, FOLDER, &index).await?;
                }
                Ok(index.find(asked))
            })
            .unwrap();
        let named = hits.into_iter().map(|hit| hit.names).collect();
        (named, folders_read(self) - before)
    }
}

#[test]
fn a_search_reads_again_only_the_folders_that_changed_since_the_last() {
    let net = network();
    let policy = guard(&net);
    let mut finance = Finance::new(&net);
    finance.seal(policy);
    let (old, new) = (["old".to_owned()], ["new".to_owned()]);
    finance.write(async move |host, opened| {
        let mut changes = opened.mkdir(host, &[], "old").await.unwrap();
        changes.extend(opened.mkdir(host, &[], "new").await.unwrap());
        let plan = opened.put(host, &old, "plan.md", &text("a budget")).await;
        let note = opened.put(host, &new, "note.md", &text("a budget")).await;
        changes.extend([plan.unwrap(), note.unwrap()]);
        changes
    });
    let named = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    let (plan, note): (Vec<String>, _) = (named(&["old", "plan.md"]), named(&["new", "note.md"]));
    assert_eq!(finance.searched("budget"), (vec![note.clone(), plan], 3));
    assert_eq!(finance.searched("budget").1, 0, "nothing changed");

    let new = ["new".to_owned()];
    finance.write(async move |host, opened| {
        let more = opened.put(host, &new, "more.md", &text("a budget")).await;
        let mut changes = vec![more.unwrap()];
        changes.extend(opened.remove(&[], "old", true).unwrap());
        changes
    });
    let more: Vec<String> = named(&["new", "more.md"]);
    let (found, read) = finance.searched("budget");
    assert_eq!(found, [more, note]);
    assert_eq!(
        read, 2,
        "the folder itself and the one below it that changed"
    );
}

#[test]
fn a_folder_closed_is_sealed_again_under_a_group_of_its_own() {
    let net = network();
    let policy = guard(&net);
    let mut finance = Finance::new(&net);
    finance.seal(policy);
    finance.write(async move |host, opened| {
        let old = opened.put(host, &[], "old.md", &text("before")).await;
        vec![old.unwrap()]
    });
    let first = finance.sealed().group.group_id;
    let key = first.clone();
    finance
        .laptop
        .run(async move |host| close(&host, FOLDER, key).await)
        .unwrap();
    let gone = finance
        .laptop
        .run(async move |host| state(&host, FOLDER).await)
        .unwrap();
    assert_eq!(gone, None);

    let policy = guard(&net);
    finance.seal(policy);
    let second = finance.sealed().group.group_id;
    assert_eq!((generation_of(&first), generation_of(&second)), (0, 1));
    assert_eq!(finance.shown(&[]), []);
    finance.write(async move |host, opened| {
        let new = opened.put(host, &[], "new.md", &text("after")).await;
        vec![new.unwrap()]
    });
    assert_eq!(finance.shown(&[]), [file("new.md", "after")]);
    let refused = finance
        .laptop
        .run(async move |host| close(&host, FOLDER, first).await);
    assert!(refused.is_err(), "the folder sealed after it stands");
    assert_eq!(finance.shown(&[]), [file("new.md", "after")]);
}

#[test]
fn a_folder_started_beside_another_takes_its_name_and_the_next_free_number() {
    let net = network();
    for path in [
        "/shared/finance",
        "/shared/finance-2",
        "/shared/report-2025",
    ] {
        let change = Change::Mkdir { path: path.into() };
        let make = Op::Commit {
            base: None,
            message: "Make a folder".into(),
            changes: vec![change],
        };
        net.submit(net.me(), files::PROGRAM, &make).unwrap();
    }
    let mut laptop = Laptop::new(&net);
    for (lost, started) in [
        ("/shared/finance", "/shared/finance-3"),
        ("/shared/finance-2", "/shared/finance-3"),
        ("/shared/report-2025", "/shared/report-2025-2"),
    ] {
        let named = laptop.run(async move |host| beside(&host, lost).await);
        assert_eq!(named.unwrap(), started);
    }
}
