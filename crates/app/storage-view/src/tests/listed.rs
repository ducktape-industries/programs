//! What is listed: how far each storage has the files, putting one right that stopped, and the pages that ask before one is
//! taken out or validators delete a file at another time.
use blobs_contract::storage::Standing;
use node_wire::storage as disks;
use view::methods::{ChainHeads, ClipboardWrite, Head};

use super::*;

const YES: &str = "storage-yes";

fn head() -> Head {
    Head {
        height: 4201,
        time: 100,
        id: [0xab; 32],
    }
}

fn stopped(mut world: World) -> World {
    world.network.storages[0].1 = Some(Open::of(&Standing {
        said: 90,
        stopped: Some(REFUSED.into()),
    }));
    world
}

fn has_free(cx: &TestAppContext, free: u64) {
    cx.host().handle::<Tells<tells::Storage>>(move |_| {
        Ok(disks::Page {
            node_key: THIS.to_vec(),
            observed_at_ms: 0,
            tip_height: 4200,
            disk: Some(disks::Disk {
                total_bytes: 100 * GB,
                free_bytes: free,
                available_bytes: free,
            }),
            workspace: Vec::new(),
            blobs: disks::BlobLog {
                segments: 0,
                segment_bytes: 0,
                live_bytes: 0,
                dead_bytes: 0,
                records: 0,
                framed_files: 0,
                framed_bytes: 0,
            },
            namespaces: disks::NamespacePage {
                total: 0,
                rows: Vec::new(),
                next: None,
            },
        })
    });
}

#[test]
fn files_that_move_show_how_far_and_one_full_storage_that_it_is_the_only_one() {
    let (cx, _, _) = shown(listing(1, 6, 6));
    reads(
        &cx,
        &[
            say!(in_storage),
            "6.0 GiB",
            say!(not_moved_yet),
            "4.0 GiB",
            say!(taking_files),
            "Has 6.0 GiB, lacks 4.0 GiB",
            say!(everything_works_as_usual_meanwhile),
        ],
    );
    assert!(cx.find("storage-moved").is_some());
    let (cx, _, _) = shown(listing(1, 10, 10));
    let only = say!(only_name_has_these_files, name = "r2");
    reads(&cx, &[say!(has_every_file), &only]);
    has_none(&cx, &["storage-moved"]);
}

#[test]
fn a_storage_is_not_said_to_have_every_file_while_older_ones_are_looked_at() {
    let mut world = listing(1, 10, 10);
    world.network.stowing = Some(Open::of(&Stowing::Past {
        after: None,
        kinds: 1,
    }));
    let (cx, _, _) = shown(world);
    reads(&cx, &[say!(taking_files), words::COUNTING.said()]);
}

#[test]
fn a_stopped_storage_says_why_and_whoever_set_it_puts_it_right() {
    let (mut cx, _, _) = shown(stopped(listing(1, 10, 10)));
    reads(&cx, &[say!(stopped), REFUSED]);
    press(&mut cx, "storage-row-r2");
    assert!(shows(&cx, say!(older_files_do_not_open)));
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    press(&mut cx, "storage-setting-0");
    let copied = cx.host().requests::<ClipboardWrite>();
    assert_eq!(copied, ["https://r2.example.com"]);
    press(&mut cx, "storage-change");
    has_none(&cx, &["storage-kind", "storage-node", "storage-name"]);
    cx.simulate_input("storage-field-secret_key", "hunter3");
    press(&mut cx, "storage-send");
    let said = said(&cx);
    let [Said::Set { settings, .. }] = said.as_slice() else {
        panic!("one Set: {said:?}");
    };
    assert_eq!(settings.len(), 2);
    assert!(asked(&cx).is_empty(), "a new key needs nobody's approval");
    assert!(cx.find("storage-out").is_some(), "back on its page");
}

#[test]
fn trying_again_sends_none_of_its_settings_and_puts_its_program_back() {
    let mut world = listing(1, 10, 10);
    world.slots.clear();
    world.stowage.storages[0] = Open::of(&AtStorage {
        label: LABEL,
        has: amount(10),
        unanswered: Some("the lane closed".into()),
    });
    let (mut cx, world, _) = shown(world);
    press(&mut cx, "storage-row-r2");
    press(&mut cx, "storage-try");
    let said = said(&cx);
    let [Said::Set { settings, .. }] = said.as_slice() else {
        panic!("one Set: {said:?}");
    };
    assert!(settings.is_empty(), "{settings:?}");
    assert_eq!(world.borrow().slots, BTreeSet::from([node_key()]));
}

#[test]
fn a_storage_another_set_is_not_the_readers_to_change() {
    let (mut cx, _, _) = shown({
        let mut world = stopped(listing(1, 10, 10));
        let mut places = world.places.values_mut();
        places.next().expect("one place").by = 2;
        world
    });
    press(&mut cx, "storage-row-r2");
    has_none(&cx, &["storage-change", "storage-try"]);
    assert!(cx.find("storage-out").is_some(), "{:?}", cx.texts());
}

#[test]
fn taking_out_the_last_one_says_what_stops_opening_and_leads_back_once_it_is_out() {
    let (mut cx, world, votes) = shown(listing(1, 10, 10));
    press(&mut cx, "storage-row-r2");
    press(&mut cx, "storage-out");
    let lost = words::taken_out_lost("r2", 10 * GB);
    reads(&cx, &[&lost, say!(take_out_anyway)]);
    press(&mut cx, YES);
    let out = vec![
        BlobsOp::Unlist { name: "r2".into() },
        BlobsOp::Copies { copies: 0 },
    ];
    assert_eq!(asks(&cx), std::slice::from_ref(&out));
    assert!(note(&cx).contains(&lost), "{}", note(&cx));
    has_none(&cx, &[YES]);
    let motion = motion_of(out);
    testing::passes(&mut cx, &votes, &motion, || {
        world.borrow_mut().takes(&motion);
    });
    reads(&cx, &[say!(this_network_has_none_every)]);
}

#[test]
fn one_beside_a_full_one_is_taken_out_with_nothing_lost() {
    let (mut cx, _, _) = shown(with_second(listing(2, 10, 10), 10));
    press(&mut cx, "storage-row-r2");
    press(&mut cx, "storage-out");
    let nothing_lost = say!(who_has_every_file_so, who = "home");
    let fewer = "Validators will delete a file once 1 storage has it, instead of 2.";
    reads(&cx, &[&nothing_lost, fewer, say!(take_out)]);
    press(&mut cx, YES);
    let out = vec![
        BlobsOp::Unlist { name: "r2".into() },
        BlobsOp::Copies { copies: 1 },
    ];
    assert_eq!(asks(&cx), [out]);
}

#[test]
fn a_second_that_still_fills_does_not_stand_in() {
    let (mut cx, _, _) = shown(with_second(listing(1, 10, 10), 7));
    press(&mut cx, "storage-row-r2");
    press(&mut cx, "storage-out");
    let lost = words::taken_out_lost("r2", 3 * GB);
    reads(&cx, &[&lost, &words::keep_them_open(Some("home"))]);
}

#[test]
fn bringing_every_file_back_is_asked_first_and_shows_them_come() {
    let (mut cx, _, _) = shown(listing(1, 10, 10));
    pick(&mut cx, "storage-copies", 0);
    let fetches = words::fetches(10 * GB);
    assert!(fetches.contains("for the connected computer"), "{fetches}");
    reads(&cx, &[say!(keep_every_file_on_validators), &fetches]);
    assert!(asked(&cx).is_empty());
    press(&mut cx, YES);
    assert_eq!(asks(&cx), [vec![BlobsOp::Copies { copies: 0 }]]);
    let note = note(&cx);
    assert!(
        !note.contains("connected computer"),
        "read on another computer: {note}"
    );

    let (cx, _, _) = shown(listing(0, 10, 4));
    reads(&cx, &[say!(giving_files_back), say!(only_in_storage)]);
}

#[test]
fn when_validators_delete_a_file_is_a_time_whoever_has_an_account_may_ask_to_change() {
    for reader in [shown, shown_to_an_asker] {
        let (mut cx, _, _) = reader(with_second(listing(1, 10, 10), 10));
        reads(&cx, &[say!(when_validators_delete_file)]);
        let chosen = texts_of(&cx, "storage-copies");
        assert!(chosen.contains(&words::once(1)), "{chosen:?}");
        pick(&mut cx, "storage-copies", 2);
        reads(&cx, &[&words::becomes(2, 1)]);
        press(&mut cx, YES);
        assert_eq!(asks(&cx), [vec![BlobsOp::Copies { copies: 2 }]]);
    }
}

#[test]
fn whoever_approves_the_first_rule_reads_it_once_and_what_one_storage_risks() {
    let (mut cx, _, _) = shown(listing(0, 10, 0));
    pick(&mut cx, "storage-copies", 1);
    press(&mut cx, YES);
    let told = [words::rule(1), say!(with_one_storage_losing_it).to_owned()];
    assert_eq!(note(&cx), told.join("\n"));
}

#[test]
fn a_reader_without_an_account_reads_the_rule_and_changes_nothing() {
    let nobody = Votes {
        account: None,
        ..Votes::alone()
    };
    let (mut cx, _, _) = opened(listing(1, 10, 10), nobody, |_| {});
    reads(&cx, &["Validators delete a file once 1 storage has it."]);
    has_none(&cx, &["storage-copies", "storage-add"]);
    press(&mut cx, "storage-row-r2");
    has_none(&cx, &["storage-change", "storage-out"]);
}

#[test]
fn a_storage_runs_on_the_computer_by_its_name_or_its_key_where_two_go_by_one() {
    let called = |computers: Vec<(Vec<u8>, &'static str)>| Votes {
        computers,
        ..Votes::alone()
    };
    let one = called(vec![(node_key(), "shed")]);
    let (mut cx, _, _) = opened(listing(1, 10, 10), one.clone(), |_| {});
    reads(&cx, &["Bucket (R2, S3), run by shed"]);
    press(&mut cx, "storage-row-r2");
    assert_eq!(texts_of(&cx, "storage-runs-on"), ["shed"]);

    let (mut cx, _, _) = opened(empty(), one, |_| {});
    press(&mut cx, "storage-add");
    let chosen = texts_of(&cx, "storage-node");
    assert!(chosen.contains(&"shed".into()), "{chosen:?}");

    let both = called(vec![(node_key(), "shed"), (key_of(&SECOND), "shed")]);
    let world = World {
        nodes: vec![SEED, SECOND],
        ..listing(1, 10, 10)
    };
    let (mut cx, _, _) = opened(world, both, |_| {});
    press(&mut cx, "storage-row-r2");
    let node = design::short_hex(&abi::hex(&node_key()));
    let by_key = say!(node_node, node);
    assert_eq!(texts_of(&cx, "storage-runs-on"), [by_key]);
}

#[test]
fn on_a_phone_each_page_is_its_own_and_back_leaves_one_at_a_time() {
    let (mut cx, _, _) = shown(listing(1, 10, 10));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    view::testing::sweep(&mut cx, |cx| {
        press(cx, "storage-row-r2");
        press(cx, "storage-out");
        assert!(cx.find(YES).is_some(), "{:?}", cx.texts());
        for left in ["storage-out", "storage-row-r2"] {
            cx.simulate_back();
            cx.run_until_parked();
            assert!(cx.find(left).is_some(), "{left}: {:?}", cx.texts());
        }
        assert_eq!(cx.back_handler(), None, "the list is the screen itself");
    });
    press(&mut cx, "storage-add");
    reads(&cx, &[say!(add_storage), say!(none_of_your_nodes_can)]);
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("storage-row-r2").is_some());
}

#[test]
fn the_room_there_is_to_bring_files_back_to_is_what_the_newest_block_found() {
    let (mut cx, _, _) = shown(listing(1, 10, 10));
    let heads = cx.host().stream::<ChainHeads>();
    let short = words::not_enough(5 * GB);
    has_free(&cx, 20 * GB);
    pick(&mut cx, "storage-copies", 0);
    reads(&cx, &[say!(keep_every_file_on_validators)]);
    assert!(!cx.has_text(&short), "{:?}", cx.texts());
    has_free(&cx, 5 * GB);
    heads.send(head());
    cx.run_until_parked();
    reads(&cx, &[&short]);
}

#[test]
fn a_block_draws_the_page_again_only_where_it_moved_an_amount() {
    let (mut cx, world, _) = shown(listing(1, 4, 4));
    let heads = cx.host().stream::<ChainHeads>();
    heads.send(head());
    let rested = cx.drawn_until_parked();
    assert!(rested.is_empty(), "{rested:?}");
    world.borrow_mut().stowage.gone = amount(5);
    heads.send(head());
    let moved = cx.drawn_until_parked();
    assert!(!moved.is_empty(), "the node let go of one more");
}

#[test]
fn a_page_nobody_draws_asks_its_node_nothing_and_is_read_anew_as_it_is_drawn() {
    let (mut cx, world, _) = shown(listing(1, 4, 4));
    let heads = cx.host().stream::<ChainHeads>();
    cx.simulate_drawn(false);
    cx.run_until_parked();
    assert!(!heads.subscribed(), "no block reaches it");
    world.borrow_mut().stowage = listing(1, 7, 7).stowage;
    cx.simulate_drawn(true);
    cx.run_until_parked();
    assert!(heads.subscribed());
    reads(&cx, &[&words::has(7 * GB, 3 * GB)]);
}

#[test]
fn another_node_of_the_network_says_its_own_amounts() {
    let (mut cx, world, _) = shown(listing(1, 10, 10));
    let heads = cx.host().stream::<ChainHeads>();
    let run_here = "run by the connected computer";
    reads(&cx, &[&words::has(10 * GB, 0)]);
    assert!(!shows(&cx, run_here), "{:?}", cx.texts());
    world.borrow_mut().stowage = listing(1, 3, 0).stowage;
    cx.host().handle::<ChainStatus>(|()| Ok(status(node_key())));
    heads.send(head());
    cx.run_until_parked();
    assert!(shows(&cx, run_here), "{:?}", cx.texts());
    assert!(!cx.has_text(&words::has(10 * GB, 0)));
}
