//! A setup or a name another writer changed while its form was open here: a save lays only what was
//! changed in the form on what stands, and a refused one keeps the words for the next press.
use super::setup::{PINNED, commit_of, open_setup, pinned};
use super::*;

const READ: &str = "+++\nmodel = \"claude-sonnet-5-5\"\nmax_tokens = 4096\nprovider = \"anthropic\"\n+++\n\nYou are Scout.\n\n  Kept as it is.\n";

fn scout() -> String {
    path_of(EDDY, "Scout")
}

fn writes_beside(net: &Shared, text: &str) {
    net.borrow_mut().files = vec![(scout(), text.into())];
}

fn save(cx: &mut TestAppContext) {
    cx.simulate_click("setup-save");
    cx.run_until_parked();
}

#[test]
fn a_field_saved_beside_another_writers_field_keeps_both() {
    let (mut cx, net) = seated(pinned(), EDDY);
    files_take(&cx);
    open_setup(&mut cx);
    let compacts = "max_tokens = 4096\ncompact_at = 650000\n";
    let beside = (PINNED.replace("max_tokens = 4096\n", compacts))
        .replace("Kept as it is.", "Kept as he wrote it.");
    writes_beside(&net, &beside);
    cx.simulate_input("setup-max-tokens", "8192");
    save(&mut cx);
    let both = (READ.replace(
        "max_tokens = 4096\n",
        "max_tokens = 8192\ncompact_at = 650000\n",
    ))
    .replace("Kept as it is.", "Kept as he wrote it.");
    assert_eq!(commits(&cx), [commit_of(&scout(), &both)]);
}

#[test]
fn a_save_leaves_the_files_mode_and_meta_as_they_stand() {
    let marked = BTreeMap::from([("kept".to_owned(), "yes".to_owned())]);
    let open = Net {
        files_stand_with: (true, marked.clone()),
        ..pinned()
    };
    let (mut cx, _net) = seated(open, EDDY);
    files_take(&cx);
    open_setup(&mut cx);
    cx.simulate_input("setup-max-tokens", "8192");
    save(&mut cx);
    let sent = commits(&cx);
    let [files_trait::Op::Commit(files_trait::Commit { changes, .. })] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    let [files_trait::Change::Put { exec, meta, .. }] = changes.as_slice() else {
        panic!("{changes:?}");
    };
    assert_eq!((exec, meta), (&true, &marked));
}

#[test]
fn a_tool_and_a_room_put_to_a_setup_stand_beside_what_another_put_and_took_off() {
    let listed = |lists: &str| {
        let all = format!("max_tokens = 4096\n{lists}");
        READ.replace("max_tokens = 4096\n", &all)
    };
    let mut open = pinned();
    open.files = vec![(scout(), listed("listen = [\"general\"]\n"))];
    let Configured::Provided { config, .. } = &mut open.setups[0].configured else {
        panic!("Scout's file is one harness runs");
    };
    config.listen = vec!["general".into()];
    let (mut cx, net) = seated(open, EDDY);
    files_take(&cx);
    open_setup(&mut cx);
    writes_beside(
        &net,
        &listed("server_tools = [\"web_fetch\"]\nlisten = [\"design\"]\n"),
    );
    cx.simulate_click("setup-tool-web_search");
    cx.simulate_input("setup-rooms", "dep");
    cx.run_until_parked();
    cx.simulate_click("setup-room-deploys");
    save(&mut cx);
    let both = listed(
        "server_tools = [\"web_fetch\", \"web_search\"]\nlisten = [\"design\", \"deploys\"]\n",
    );
    assert_eq!(commits(&cx), [commit_of(&scout(), &both)]);
}

#[test]
fn a_save_and_a_rename_with_nothing_changed_send_nothing_and_close_the_form() {
    let (mut cx, _) = seated(pinned(), EDDY);
    files_take(&cx);
    identity_takes(&cx);
    open_setup(&mut cx);
    save(&mut cx);
    assert!(commits(&cx).is_empty(), "{:?}", commits(&cx));
    assert!(cx.find("setup-save").is_none(), "{:?}", cx.texts());

    cx.simulate_click("agent-rename");
    cx.run_until_parked();
    cx.simulate_click("agent-rename-save");
    cx.run_until_parked();
    let named = cx.host().requests::<Submit<Identity>>();
    assert!(named.is_empty(), "{named:?}");
    assert!(cx.find("agent-rename-save").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_save_refused_as_another_wrote_first_keeps_the_words_and_goes_on_the_next_press() {
    let (mut cx, net) = seated(pinned(), EDDY);
    cx.host()
        .refuse::<Submit<files_trait::Asked>>("stale", "the file changed since the base snapshot");
    open_setup(&mut cx);
    cx.simulate_input("setup-max-tokens", "8192");
    save(&mut cx);
    let said = "That didn’t go through: the file changed since the base snapshot";
    assert!(cx.has_text(said), "{:?}", cx.texts());

    writes_beside(
        &net,
        &PINNED.replace("You are Scout.", "You are the scout."),
    );
    files_take(&cx);
    save(&mut cx);
    let both = (READ.replace("4096", "8192")).replace("You are Scout.", "You are the scout.");
    let sent = commits(&cx);
    assert_eq!(sent.last(), Some(&commit_of(&scout(), &both)), "{sent:?}");
    assert!(cx.find("setup-save").is_none(), "{:?}", cx.texts());
}
