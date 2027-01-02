//! The page where the network runs release: what the networks it follows sent, brought here and put to
//! the vote by the reader's own press.
use view::testing::laid::{LETTER, laid};

use super::*;

const NOTE: &str = "Drafts are kept for each thread.";
const BOTH_NOTES: &str =
    "Accounts: Drafts are kept for each thread.\nCrosspond: Drafts are kept for each thread.";
const RELEASED_THERE: u8 = 41;
pub(super) const RELEASE_RUNS: u8 = 8;

impl Default for Releases {
    fn default() -> Self {
        Self {
            program: release::PROGRAM,
            follows: vec![by_hand()],
            wanted: Vec::new(),
            may_update: false,
            arrivals: Vec::new(),
            coming: Vec::new(),
            held_up: None,
            origins: None,
            checksums: Some(Vec::new()),
            ring: READER,
        }
    }
}

fn by_hand() -> release::Follow {
    release::Follow {
        link: SEALPOND,
        channel: release::STABLE.into(),
        auto: false,
        ring: Some(READER),
        state: release::Following::Following,
    }
}

fn automatic() -> release::Follow {
    release::Follow {
        auto: true,
        ..by_hand()
    }
}

pub(super) fn on_release(releases: Releases) -> Network {
    Network {
        runs: vec![
            ("identity", 5),
            (CROSSPOND, 6),
            ("files", 7),
            (release::PROGRAM, RELEASE_RUNS),
        ],
        accounts_offered: NEEDS_NEWER,
        crosspond_offered: NEEDS_NEWER,
        releases: Some(releases),
        ..Network::default()
    }
}

fn code_sent(byte: u8) -> release::Code {
    release::Code {
        blob: blob(byte),
        len: 3,
    }
}

pub(super) fn new_code(app: &str, byte: u8) -> release::What {
    release::What::Program {
        name: app.into(),
        code: code_sent(byte),
        params: release::Params::Kept,
    }
}

pub(super) fn arrival(n: u64, what: release::What, state: release::State) -> release::Arrival {
    release::Arrival {
        n,
        link: SEALPOND,
        released: release::Released {
            channel: release::STABLE.into(),
            n: 40 + n,
            what,
            note: NOTE.into(),
            source: None,
            tag: None,
        },
        height: 9,
        fetches: Vec::new(),
        state,
        revision: 1,
    }
}

/// A release that is here, with what its publisher says of it.
pub(super) fn noted(n: u64, what: release::What, note: &str) -> release::Arrival {
    let mut arrival = arrival(n, what, release::State::ReadyToSet);
    arrival.released.note = note.into();
    arrival
}

pub(super) fn web_app() -> release::What {
    release::What::Web {
        code: code_sent(WEB),
    }
}

pub(super) fn two_came() -> Releases {
    let was_held = release::State::Review {
        why: "! op::Carry: a field moved".into(),
        over: blob(LIVE),
    };
    let accounts = new_code("identity", IDENTITY);
    let crosspond = new_code(CROSSPOND, NEW_CROSSPOND);
    Releases {
        arrivals: vec![
            arrival(1, accounts, release::State::ReadyToSet),
            arrival(2, crosspond, was_held),
        ],
        ..Releases::default()
    }
}

fn over_accounts_that_are(origin: release::Origin) -> Network {
    Network {
        ran: vec![("identity", RELEASED_THERE, LIVE)],
        ..on_release(Releases {
            origins: Some(vec![(blob(RELEASED_THERE), origin)]),
            ..two_came()
        })
    }
}

pub(super) fn released_on(channel: &str, n: u64) -> release::Origin {
    let channel = channel.into();
    release::Origin::Released(vec![release::Issued { channel, n }])
}

pub(super) fn told(cx: &TestAppContext) -> Vec<release::Op> {
    cx.host().requests::<Submit<Release>>()
}

fn failed() -> release::State {
    release::State::Failed {
        why: "the link was away".into(),
    }
}

#[test]
fn what_a_followed_network_sent_goes_to_the_vote_in_its_own_words_and_release_is_told_nothing() {
    let (mut cx, chain) = on_chain(on_release(two_came()));
    reads(&cx, &["4 apps run · 2 to add", "2 new versions"]);
    press(&mut cx, "apps-update-all");
    reads(&cx, &[NOTE]);
    press(&mut cx, "apps-update-checked");
    assert_eq!(started(&cx), [(vote(both()), BOTH_NOTES.to_owned())]);
    assert!(put(&cx).is_empty());

    agreed(&mut cx, &chain);
    press(&mut cx, "app-identity");
    reads(&cx, &["Updates around 3:41 PM"]);
    press(&mut cx, "apps-take-back");
    let back = takes_back(&[CROSSPOND, "identity"]);
    assert_eq!(asked(&cx).last(), Some(&back));
    assert!(told(&cx).is_empty());
}

#[test]
fn an_update_its_network_cannot_call_newer_says_so_wherever_its_vote_starts() {
    let another = released_on("beta", 3);
    let may_be_older = |what: &str| {
        format!(
            "{what} may be older than what runs here: the workspace that sent it does not say it ever released that on this channel. An older version may not read what a newer one wrote."
        )
    };
    for origin in [release::Origin::Never, another] {
        let mut cx = network(over_accounts_that_are(origin));
        press(&mut cx, "app-identity");
        reads(&cx, &[&may_be_older("This")]);
        press(&mut cx, "apps-update-all");
        reads(&cx, &[&may_be_older("Accounts")]);
        press(&mut cx, "apps-update-checked");
        let accounts = Step {
            expected: Some(blob(RELEASED_THERE)),
            ..after(&[CROSSPOND], to("identity", IDENTITY, 5))
        };
        let crosspond = to(CROSSPOND, NEW_CROSSPOND, 6);
        assert_eq!(asked(&cx), [vote(vec![accounts, crosspond])]);
    }
}

#[test]
fn an_update_that_takes_on_a_role_says_so_and_whoever_approves_it_reads_it() {
    let accounts = new_code("identity", TAKES_ON_A_ROLE);
    let mut cx = network(on_release(Releases {
        arrivals: vec![arrival(1, accounts, release::State::ReadyToSet)],
        ..Releases::default()
    }));
    press(&mut cx, "app-identity");
    let takes_on = "Accounts takes on the notifications role too. No app here fills it yet.";
    reads(&cx, &[takes_on]);
    press(&mut cx, "apps-update");
    assert_eq!(notes(&cx), [format!("Accounts: {NOTE}\n{takes_on}")]);
    let motions = asked(&cx);
    let goes: Vec<Change> = motions
        .iter()
        .flat_map(steps)
        .map(|step| step.change)
        .collect();
    let [Change::Publish { entry, roles }] = goes.as_slice() else {
        panic!("{goes:?}");
    };
    assert_eq!(entry.code, blob(TAKES_ON_A_ROLE));
    assert_eq!(roles, &["identity", NEW_ROLE]);
}

#[test]
fn a_release_older_than_the_code_that_runs_is_no_new_version() {
    let later = released_on(release::STABLE, 60);
    let cx = network(over_accounts_that_are(later));
    reads(&cx, &["1 new version"]);
}

#[test]
fn what_is_not_here_yet_is_brought_by_a_press_of_its_own_and_the_rest_can_go() {
    let accounts = new_code("identity", IDENTITY);
    let crosspond = new_code(CROSSPOND, NEW_CROSSPOND);
    let mut cx = network(on_release(Releases {
        arrivals: vec![
            arrival(1, accounts, failed()),
            arrival(2, crosspond, release::State::ReadyToSet),
        ],
        ..Releases::default()
    }));
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "2 new versions",
            "Update failed",
            "Bringing it here failed: the link was away",
            "Try again",
        ],
    );
    has_none(&cx, &["apps-update", "apps-update-all"]);
    press(&mut cx, "apps-fetch");
    assert_eq!(told(&cx), [release::Op::Go { arrival: 1 }]);
    reads(&cx, &["Fetching"]);

    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-update");
    let crosspond = to(CROSSPOND, NEW_CROSSPOND, 6);
    assert_eq!(asked(&cx), [vote(vec![crosspond])]);
}

fn with_files(params: release::Params, state: release::State) -> Network {
    let files = release::What::Program {
        name: "files".into(),
        code: code_sent(NEEDS_RANK),
        params,
    };
    let mut came = two_came();
    came.arrivals.push(arrival(3, files, state));
    on_release(came)
}

#[test]
fn what_the_one_vote_leaves_out_is_named_with_why() {
    let away = with_files(release::Params::Kept, release::State::Announced);
    let otherwise = with_files(release::Params::Changed, release::State::ReadyToSet);
    for (network_of, says) in [
        (away, "Not here yet: Files."),
        (
            otherwise,
            "Files, whose own settings change too: whoever holds the name does that.",
        ),
    ] {
        let mut cx = network(network_of);
        press(&mut cx, "apps-update-all");
        reads(&cx, &["Not in it", says]);
        press(&mut cx, "apps-update-checked");
        assert_eq!(asked(&cx), [vote(both())]);
    }
}

fn a_web_app_and_a_core_came(state: &release::State) -> Network {
    let core = release::What::Core {
        protocol: RUNNING + 1,
        platforms: Vec::new(),
    };
    Network {
        serves: Serves::NoneVoted,
        ..on_release(Releases {
            arrivals: vec![
                arrival(1, core, state.clone()),
                arrival(2, web_app(), state.clone()),
            ],
            ..Releases::default()
        })
    }
}

#[test]
fn a_web_app_that_came_goes_to_the_vote_and_a_core_is_no_app() {
    let mut cx = network(a_web_app_and_a_core_came(&release::State::ReadyToSet));
    reads(&cx, &["5 apps run · 2 to add", "1 new version"]);
    has_none(&cx, &["app-core"]);
    press(&mut cx, "app-web");
    reads(&cx, &[NOTE]);
    press(&mut cx, "apps-update");
    let web = Motion::WebUpdate(WebUpdate {
        previous: None,
        archive: blob(WEB),
    });
    assert_eq!(started(&cx), [(web, format!("Web app: {NOTE}"))]);
    assert!(told(&cx).is_empty());
    assert!(put(&cx).is_empty());
}

#[test]
fn a_web_app_that_is_not_here_yet_is_brought_first_and_not_put_to_the_vote() {
    let mut cx = network(a_web_app_and_a_core_came(&release::State::Announced));
    press(&mut cx, "app-web");
    reads(&cx, &[say!(its_new_code_has_to), "Bring it here"]);
    press(&mut cx, "apps-fetch");
    assert_eq!(told(&cx), [release::Op::Go { arrival: 2 }]);
    assert!(started(&cx).is_empty());
    reads(&cx, &["Its new code is being brought here."]);
    has_none(&cx, &["apps-update", "apps-fetch"]);
}

#[test]
fn an_update_says_who_sent_it_what_it_changes_and_why_it_was_not_installed_by_itself() {
    let mut cx = network(on_release(two_came()));
    press(&mut cx, "app-ducktape-industries/crosspond");
    reads(
        &cx,
        &[
            NOTE,
            "sealpond · release 42",
            "It was not installed by itself, because the new code may not fit what runs here.",
        ],
    );
    assert!(cx.find("apps-update").is_some(), "{:?}", cx.texts());
    press(&mut cx, "apps-code");
    reads(
        &cx,
        &[
            &code(LIVE),
            &code(NEW_CROSSPOND),
            "! op::Carry: a field moved",
        ],
    );
}

const COMMIT: &str = "duck://sealpond-0a1b2c3d/@example/forge/programs/commit/\
                      f7925aecad98b24b92e799f820155b91b4ffb213";

fn issued(what: release::What, validators: u8) -> release::Checksum {
    let released = release::Released {
        source: Some(COMMIT.into()),
        ..arrival(1, what, release::State::ReadyToSet).released
    };
    let keys = (0..validators).map(|key| vec![key; 32]).collect();
    release::Checksum::of(&released, "sealpond-0a1b2c3d", keys)
}

fn with_checksums(checksums: Vec<(u8, release::Checksum)>) -> TestAppContext {
    let mut cx = network(on_release(Releases {
        checksums: Some(checksums),
        ..two_came()
    }));
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-code");
    cx
}

#[test]
fn each_code_says_who_released_it_from_what_and_its_checksum_is_copied_whole() {
    let live = issued(new_code(CROSSPOND, LIVE), 2);
    let new = issued(new_code(CROSSPOND, NEW_CROSSPOND), 3);
    let mut cx = with_checksums(vec![(LIVE, live.clone()), (NEW_CROSSPOND, new.clone())]);
    reads(
        &cx,
        &[
            "sealpond-0a1b2c3d",
            COMMIT,
            "2 when it was released",
            "3 when it was released",
            &abi::hex(&live.sum),
            &abi::hex(&new.sum),
        ],
    );
    press(&mut cx, &format!("apps-copy-{}", code(NEW_CROSSPOND)));
    assert_eq!(cx.host().requests::<ClipboardWrite>(), [new.text()]);
    assert_eq!(cx.answers(), [(1, "Copied")]);
}

#[test]
fn the_address_a_code_was_built_from_ends_inside_a_pane_of_any_width() {
    let live = issued(new_code(CROSSPOND, LIVE), 1);
    let mut cx = with_checksums(vec![(LIVE, live.clone())]);
    cx.simulate_input("apps-given", &live.text());
    let code = cx.node("apps-code-held");
    for width in [320., 460., 660., 900.] {
        let said = laid(code, cx.styles(), width).said();
        let built_from: Vec<_> = said.iter().filter(|said| said.says == COMMIT).collect();
        assert_eq!(built_from.len(), 2, "the live code's and the given one's");
        for address in built_from {
            assert!(address.drawn.right <= width, "at {width}: {address:?}");
        }
    }
}

#[test]
fn what_is_said_of_a_code_stands_by_it_and_apart_from_the_code_above() {
    let new = issued(new_code(CROSSPOND, NEW_CROSSPOND), 2);
    let cx = with_checksums(vec![(NEW_CROSSPOND, new)]);
    let said = laid(cx.node("apps-code-held"), cx.styles(), 660.).said();
    let top = |label: &str| {
        let row = said.iter().find(|said| said.says == label);
        row.unwrap_or_else(|| panic!("{label}: {said:?}")).drawn.top
    };
    let (live, new, released_by) = (top("Live code"), top("New code"), top("Released by"));
    let apart = (new - live) - (released_by - new);
    assert!(apart >= LETTER, "{live} {new} {released_by}");
}

#[test]
fn a_checksum_someone_was_given_says_which_code_here_it_is_of() {
    let mut cx = with_checksums(Vec::new());
    assert!(!cx.has_text("Released by"), "{:?}", cx.texts());
    let live = issued(new_code(CROSSPOND, LIVE), 2).text();
    let new = issued(new_code(CROSSPOND, NEW_CROSSPOND), 2).text();
    let cases = [
        (
            live.clone(),
            "This is the live code, as sealpond-0a1b2c3d released it.",
        ),
        (
            new,
            "This is the new code, as sealpond-0a1b2c3d released it.",
        ),
        (
            issued(new_code(CROSSPOND, NEW_CHAT), 2).text(),
            "This checksum is of another file, not of the code here.",
        ),
        (
            live.replace("sealpond", "seapond"),
            "This text was changed after it was issued: the checksum is not of the lines under it.",
        ),
        (
            live.lines().next().unwrap().to_owned(),
            "This is not a whole checksum. Copy all of its lines.",
        ),
    ];
    for (given, says) in &cases {
        cx.simulate_input("apps-given", given);
        for (_, line) in &cases {
            assert_eq!(cx.has_text(line), line == says, "{given}: {:?}", cx.texts());
        }
    }
    press(&mut cx, "app-identity");
    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-code");
    for (_, line) in &cases {
        assert!(!cx.has_text(line), "{:?}", cx.texts());
    }
}

#[test]
fn the_code_an_update_replaced_says_whose_release_it_was() {
    let before = issued(new_code("identity", LIVE), 2);
    let mut cx = network(Network {
        ran: vec![("identity", RELEASED_THERE, LIVE)],
        ..on_release(Releases {
            checksums: Some(vec![(LIVE, before.clone())]),
            ..two_came()
        })
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-code");
    reads(&cx, &["Code before", &abi::hex(&before.sum)]);
    cx.simulate_input("apps-given", &before.text());
    let says = "This is the code before, as sealpond-0a1b2c3d released it.";
    assert!(cx.has_text(says), "{:?}", cx.texts());
}

#[test]
fn a_release_older_than_checksums_leaves_the_codes_as_they_were() {
    let mut cx = network(on_release(Releases {
        checksums: None,
        ..two_came()
    }));
    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-code");
    reads(&cx, &[&code(LIVE), &code(NEW_CROSSPOND)]);
    assert!(cx.find("apps-given").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_release_that_changes_an_apps_own_settings_is_not_put_to_the_vote_from_here() {
    let changed = release::What::Program {
        name: "identity".into(),
        code: code_sent(IDENTITY),
        params: release::Params::Changed,
    };
    let mut cx = network(on_release(Releases {
        arrivals: vec![arrival(1, changed, release::State::ReadyToSet)],
        ..Releases::default()
    }));
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "It also changes the app's own settings, which this page does not do. Whoever holds the app's name puts it on.",
        ],
    );
    has_none(&cx, &["apps-update", "apps-update-all"]);
}

#[test]
fn a_reader_release_does_not_tell_has_nothing_brought() {
    let accounts = new_code("identity", IDENTITY);
    let mut cx = network(on_release(Releases {
        arrivals: vec![arrival(1, accounts, failed())],
        ring: 15,
        ..Releases::default()
    }));
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "Whoever this workspace tells of its updates has it brought here, or whoever approves changes here does.",
        ],
    );
    has_none(&cx, &["apps-fetch", "apps-update"]);
}

#[test]
fn a_network_that_follows_none_is_offered_nothing_new_by_its_nodes_pack() {
    let mut cx = network(on_release(Releases {
        follows: Vec::new(),
        ..Releases::default()
    }));
    reads(
        &cx,
        &[
            "4 apps run · 2 to add",
            "All 8",
            "Running 6",
            "To add 2",
            "This workspace takes new versions of its apps from workspaces it follows, and it follows none yet.",
        ],
    );
    let settings = "duck://duckpond-725bcad1/valset/settings";
    assert_eq!(opens(&mut cx, "apps-follow"), settings);
    press(&mut cx, "app-identity");
    reads(&cx, &["Running"]);
    has_none(&cx, &["apps-update", "apps-update-all"]);
}

#[test]
fn a_network_not_linked_yet_with_the_one_it_follows_is_not_said_to_follow_none() {
    let mut cx = network(on_release(Releases {
        follows: Vec::new(),
        wanted: vec![release::Wanted {
            network: [7; 32],
            channel: release::STABLE.to_owned(),
            auto: true,
            ring: None,
        }],
        ..Releases::default()
    }));
    let not_yet = "This workspace takes new versions of its apps from a workspace it follows, but isn't linked with it yet.";
    reads(&cx, &[not_yet]);
    assert!(!says(&cx, "it follows none yet"), "{:?}", cx.texts());
    let settings = "duck://duckpond-725bcad1/valset/settings";
    assert_eq!(opens(&mut cx, "apps-follow"), settings);
}

#[test]
fn a_page_come_back_to_has_its_links_before_the_session_is_heard() {
    let mut cx = network(on_release(Releases {
        follows: Vec::new(),
        ..Releases::default()
    }));
    let left = cx.snapshot().unwrap();
    cx.restore::<Software>(&left).unwrap();
    assert!(cx.find("apps-follow").is_some(), "{:?}", cx.texts());
}

#[test]
fn what_a_network_sent_is_offered_no_more_once_it_is_unfollowed() {
    let (mut cx, chain) = on_chain(on_release(two_came()));
    reads(&cx, &["2 new versions"]);
    chain.borrow_mut().release().follows.clear();
    cx.host().stand::<Release>().moved();
    cx.run_until_parked();
    has_none(&cx, &["apps-update-all"]);
    assert!(!cx.has_text("2 new versions"), "{:?}", cx.texts());
}

#[test]
fn the_vote_for_what_came_removes_the_old_page_too() {
    let mut cx = network(Network {
        lists_the_old_page: true,
        ..on_release(two_came())
    });
    reads(&cx, &["3 new versions"]);
    press(&mut cx, "apps-update-all");
    press(&mut cx, "apps-update-checked");
    let goes = named(&["identity", CROSSPOND, OLD_PAGE]);
    assert_eq!(asked(&cx).iter().map(changed).collect::<Vec<_>>(), [goes]);
}

#[test]
fn an_update_not_here_yet_goes_on_by_itself_only_where_its_network_is_automatic() {
    let by_itself = "Its new code comes here first. It is then put on by itself.";
    for (follow, says) in [
        (by_hand(), say!(its_new_code_has_to)),
        (automatic(), by_itself),
    ] {
        let withdrawn = new_code("identity", IDENTITY);
        let mut cx = network(on_release(Releases {
            may_update: follow.auto,
            follows: vec![follow],
            arrivals: vec![arrival(1, withdrawn, release::State::Withdrawn)],
            ..Releases::default()
        }));
        press(&mut cx, "app-identity");
        reads(&cx, &[says]);
    }
}

#[test]
fn what_a_followed_network_still_sends_is_told_with_what_holds_it_up() {
    let coming = |on_the_way: &[u64], waiting: &[u64]| release::Coming {
        link: SEALPOND,
        channel: release::STABLE.into(),
        on_the_way: on_the_way.iter().copied().collect(),
        waiting: waiting.iter().copied().collect(),
        says: None,
        asked: [].into(),
        refused: None,
    };
    let refused = release::Coming {
        refused: Some("valset is behind".into()),
        ..coming(&[], &[1, 2])
    };
    let unlet = Some("crosspond may not put files on this network");
    for (coming, held_up, says) in [
        (
            coming(&[3], &[1, 2]),
            None,
            "1 update from sealpond on the way.",
        ),
        (
            coming(&[3], &[1, 2]),
            unlet,
            "1 update from sealpond on the way, but not everything gets through right now: crosspond may not put files on this network",
        ),
        (
            coming(&[], &[1, 2]),
            unlet,
            "sealpond is still sending. 2 updates came so far.",
        ),
        (
            refused,
            None,
            "Nobody could be asked to approve what sealpond sent: valset is behind",
        ),
    ] {
        let cx = network(on_release(Releases {
            coming: vec![coming],
            held_up,
            ..two_came()
        }));
        reads(&cx, &[says]);
    }
}

#[test]
fn what_came_for_an_app_by_the_name_it_had_before_its_rename_updates_that_app() {
    const RUNS_AS: &str = "mallard/crosspond";
    let mut cx = network(Network {
        runs: vec![
            ("identity", 5),
            (RUNS_AS, 6),
            ("files", 7),
            (release::PROGRAM, RELEASE_RUNS),
        ],
        renames: vec![(CROSSPOND, RUNS_AS)],
        ..on_release(two_came())
    });
    reads(&cx, &["2 new versions", "Crosspond"]);
    has_none(&cx, &["app-ducktape-industries/crosspond"]);
    press(&mut cx, "app-mallard/crosspond");
    reads(&cx, &["sealpond · release 42"]);
    press(&mut cx, "apps-update");
    assert_eq!(asked(&cx), [vote(vec![to(RUNS_AS, NEW_CROSSPOND, 6)])]);
    assert!(told(&cx).is_empty());
}

#[test]
fn a_program_that_was_a_screen_before_is_updated_by_the_programs_release_alone() {
    let screen = release::What::View {
        name: CROSSPOND.into(),
        code: code_sent(SCREEN_ALONE),
    };
    let program = new_code(CROSSPOND, NEW_CROSSPOND);
    for state in [release::State::Landed, release::State::ReadyToSet] {
        let mut cx = network(on_release(Releases {
            arrivals: vec![
                noted(2, program.clone(), NOTE),
                arrival(1, screen.clone(), state),
            ],
            ..Releases::default()
        }));
        press(&mut cx, "app-ducktape-industries/crosspond");
        reads(&cx, &["sealpond · release 42"]);
        press(&mut cx, "apps-update");
        assert_eq!(asked(&cx), [vote(vec![to(CROSSPOND, NEW_CROSSPOND, 6)])]);
    }
}

#[test]
fn a_screens_last_release_is_offered_while_the_program_is_ready_too() {
    let screen = release::What::View {
        name: BOARD.into(),
        code: code_sent(NEW_VALSET),
    };
    let program = new_code(BOARD, NEW_CHAT);
    let mut cx = network(Network {
        screens: vec![BOARD],
        offers: vec![offered(BOARD, "Board", NEW_CHAT)],
        ..on_release(Releases {
            arrivals: vec![
                noted(2, program, "Draw together."),
                noted(1, screen, "Open larger drawings."),
            ],
            ..Releases::default()
        })
    });
    press(&mut cx, &format!("app-{BOARD}"));
    reads(&cx, &["sealpond · release 41", "Open larger drawings."]);
    assert!(!cx.has_text("Draw together."));
    press(&mut cx, "apps-update");
    assert_eq!(asked(&cx), [vote(vec![screen_to(BOARD, NEW_VALSET)])]);
}

#[test]
fn what_came_here_is_judged_with_no_wait_for_a_put() {
    let mut cx = network(Network {
        holds_at_once: false,
        ..on_release(two_came())
    });
    cx.host().never::<BlobSection>();
    press(&mut cx, "apps-update-all");
    assert!(cx.find("apps-checking").is_some(), "{:?}", cx.texts());
    has_none(&cx, &["apps-under-way"]);
    assert!(put(&cx).is_empty());
}
