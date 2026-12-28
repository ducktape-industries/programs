//! What another device put, changed or resealed while a form below a seal was open: read by the
//! clear names on this device, so no file is written over and nothing typed is lost.
use super::*;
use crate::tests::standing::network_answers;

fn planned() -> (Network, TestAppContext) {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    written_in(&mut cx, "plan.txt", "first");
    (net, cx)
}

#[test]
fn a_new_file_below_a_seal_never_goes_over_one_that_is_there() {
    let (net, mut cx) = planned();
    let stood = head(&net);
    written_in(&mut cx, "plan.txt", "mine");
    assert!(
        cx.has_text("A file of this name is here"),
        "{:?}",
        cx.texts()
    );
    assert_eq!(head(&net), stood);
    cx.simulate_input("files/write/name", "my plan.txt");
    press(&mut cx, "files/write/submit");
    assert_eq!(listed(&net, FOLDER).len(), 2);
    press(&mut cx, "files/entry/my plan.txt");
    assert!(cx.has_text("mine"), "{:?}", cx.texts());
}

#[test]
fn a_rename_below_a_seal_never_goes_over_a_file() {
    let (net, mut cx) = planned();
    written_in(&mut cx, "notes.txt", "second");
    let stood = head(&net);
    press(&mut cx, "files/entry/notes.txt");
    press(&mut cx, "files/begin/rename");
    cx.simulate_input("files/write/name", &format!("{FOLDER}/plan.txt"));
    press(&mut cx, "files/write/submit");
    assert!(
        cx.has_text("A file of this name is here"),
        "{:?}",
        cx.texts()
    );
    assert_eq!(head(&net), stood);
}

#[test]
fn a_rename_out_of_a_sealed_folder_says_what_is_sealed_stays_in_it() {
    let (net, mut cx) = planned();
    let stood = head(&net);
    press(&mut cx, "files/entry/plan.txt");
    press(&mut cx, "files/begin/rename");
    cx.simulate_input("files/write/name", "/shared/plan.txt");
    press(&mut cx, "files/write/submit");
    assert!(
        cx.has_text(say!(what_is_sealed_stays_in)),
        "{:?}",
        cx.texts()
    );
    assert!(!shows(&cx, "is not there any more"), "{:?}", cx.texts());
    assert_eq!(head(&net), stood);
}

#[test]
fn what_changed_under_a_removal_below_a_seal_is_said_and_the_next_press_removes_it() {
    let (net, mut cx) = planned();
    press(&mut cx, "files/entry/plan.txt");
    press(&mut cx, "files/begin/remove");
    let entry = listed(&net, FOLDER).remove(0);
    let Change::Put { exec, content, .. } = put(&net, &entry.path, &[9; 64]) else {
        panic!("a put");
    };
    let (path, meta) = (entry.path, entry.meta);
    written_elsewhere(
        &net,
        Change::Put {
            path,
            exec,
            meta,
            content,
        },
    );
    let elsewhere = head(&net);
    press(&mut cx, "files/write/submit");
    let said = "changed plan.txt after you opened this, so it was not deleted.";
    assert!(shows(&cx, said), "{:?}", cx.texts());
    assert_eq!(head(&net), elsewhere);
    press(&mut cx, "files/write/submit");
    assert!(listed(&net, FOLDER).is_empty(), "{:?}", cx.texts());
}

fn ada_reads_it_too(net: &Network) -> Member {
    let ada = net.person("ada");
    let theirs = phone(net, ada);
    let edit = ownership::Op::Edit {
        policy: sealed_state(net, FOLDER).sealed.read,
        name: "Finance".into(),
        write: ownership::Writers::Listed(vec![ownership::Party::Account(ada)]),
    };
    net.submit(net.me(), ownership::PROGRAM, &edit).unwrap();
    assert!(sealed_state(net, FOLDER).behind.is_some());
    theirs
}

#[test]
fn a_save_brings_the_readers_up_to_date_first() {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    press(&mut cx, "files/begin/new-file");
    cx.simulate_input("files/write/name", "plan.txt");
    cx.simulate_input("files/write/text", "typed");
    let _theirs = ada_reads_it_too(&net);
    press(&mut cx, "files/write/submit");
    let state = sealed_state(&net, FOLDER);
    assert_eq!(state.behind, None, "{:?}", cx.texts());
    assert_eq!(state.group.leaves.iter().flatten().count(), 2, "{state:?}");
    assert_eq!(listed(&net, FOLDER).len(), 1, "{:?}", cx.texts());
}

#[test]
fn readers_changed_as_the_save_was_sent_keep_what_was_typed() {
    let net = seeded();
    let mut cx = sealed_finance(&net);
    cx.host().never::<Submit<files::Files>>();
    written_in(&mut cx, "plan.txt", "typed");
    let _theirs = ada_reads_it_too(&net);
    network_answers(&net, &mut cx);
    assert!(
        shows(&cx, say!(who_may_read_this_folder)),
        "{:?}",
        cx.texts()
    );
    assert!(listed(&net, FOLDER).is_empty());
    press(&mut cx, "files/write/submit");
    assert_eq!(sealed_state(&net, FOLDER).behind, None, "{:?}", cx.texts());
    press(&mut cx, "files/entry/plan.txt");
    assert!(cx.has_text("typed"), "{:?}", cx.texts());
}
