//! The account's personal folder as the Files view finds it: opening Files founds the folder,
//! holds its key on this device and opens the user files in it, so a file written there lands
//! sealed under a 64-hex name and reads back as written.
use super::*;

const OP: &str = "op.submit";

fn holds_its_ops(cx: &TestAppContext) {
    cx.host().never::<Submit<files::Files>>();
}

fn lets_its_ops_go(cx: &TestAppContext, net: &Network) {
    let chain = net.clone();
    let lands = move |payload: &[u8]| chain.answer(OP, Some(files::PROGRAM), payload);
    cx.host().answer_with(OP, Some(files::PROGRAM), lands);
    cx.host().answer_held::<Submit<files::Files>>();
}

fn drawn_until_it_rests(cx: &mut TestAppContext) -> Vec<Vec<String>> {
    let mut drawn = Vec::new();
    let mut still = 0;
    while still < 8 {
        let ticked = cx.tick(Vec::new());
        still = match ticked.rendered || ticked.requests > 0 {
            true => 0,
            false => still + 1,
        };
        drawn.push(cx.texts());
    }
    cx.run_until_parked();
    assert_eq!(drawn.last(), Some(&cx.texts()), "it rested");
    drawn
}

fn is_busy(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.busy
}

fn is_off(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.disabled == Some(true)
}

fn slides(cx: &mut TestAppContext) {
    press(cx, "files/sealed/delete");
    cx.simulate_slide_to("files/sealed/delete-confirm");
    cx.run_until_parked();
}

fn open(cx: &mut TestAppContext) {
    press(cx, "files/place/home");
    press(cx, "files/entry/Personal");
}

#[test]
fn opening_files_founds_the_personal_folder_and_its_files_read_back_sealed() {
    let net = seeded();
    net.host(files::PROGRAM).borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    let mut laptop = rigged(&net);
    laptop.run_until_parked();
    let asked = files::Query::PersonalOf { account: net.me() };
    let Ok(Reply::PersonalFolder(Some(state))) = net.query(files::PROGRAM, &asked) else {
        panic!("opening Files founds the account's folder")
    };
    assert_eq!(state.folder, "/home/dev/Personal");
    open(&mut laptop);
    laptop.simulate_resize(1440., 900.);
    laptop.run_until_parked();
    says_who_reads(
        &laptop,
        "files/sealed",
        "Only you can read the files in this folder.",
    );
    assert!(
        laptop.find("files/begin/new-file").is_some(),
        "the founding device writes in its folder: {:?} {:?}",
        laptop.texts(),
        laptop.host().requests::<view::methods::HostLog>()
    );
    press(&mut laptop, "files/begin/new-file");
    laptop.simulate_input("files/write/name", "harbor.txt");
    laptop.simulate_input("files/write/text", "kingfisher");
    press(&mut laptop, "files/write/submit");
    assert!(laptop.has_text("harbor.txt"), "{:?}", laptop.texts());
    let entries = listed(&net, "/home/dev/Personal");
    assert_eq!(entries.len(), 1);
    assert!(!format!("{:?}", entries[0]).contains("harbor"));
    press(&mut laptop, "files/entry/harbor.txt");
    assert!(laptop.has_text("kingfisher"), "{:?}", laptop.texts());
    says_who_reads(&laptop, "files/sealed", say!(only_you_can_read_files));
    says_who_reads(&laptop, "files/file-sealed", "Only you can read this file.");
    laptop.simulate_resize(470., 800.);
    laptop.run_until_parked();
    assert!(laptop.find("files/sealed").is_none());
    says_who_reads(
        &laptop,
        "files/file-sealed",
        say!(only_you_can_read_this_file),
    );
}

#[test]
fn a_phone_says_who_reads_inside_a_personal_seal_but_not_outside_it() {
    use crate::tests::desktop::{answers_held_reads, holds_reads};

    let net = seeded();
    net.host(files::PROGRAM).borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    let mut cx = rigged(&net);
    open(&mut cx);
    press(&mut cx, "files/begin/new-folder");
    cx.simulate_input("files/write/name", "letters");
    press(&mut cx, "files/write/submit");
    press(&mut cx, "files/entry/letters");
    write(&mut cx, "note.txt", "kingfisher");
    let routes = cx.host().stream::<view::methods::HostRoute>();
    routes.send("home/dev".into());
    cx.simulate_resize(390., 844.);
    cx.simulate_touch(true);
    cx.simulate_locale(&["ko-KR"]);
    cx.run_until_parked();
    assert!(cx.find("files/sealed").is_none());
    holds_reads(&cx);
    press(&mut cx, "files/entry/Personal");
    assert!(cx.find("files/sealed").is_none());
    answers_held_reads(&mut cx, &net);
    let folder = "이 폴더 안의 파일은 나만 읽을 수 있습니다.";
    says_who_reads(&cx, "files/sealed", folder);
    let before = asked_of_files(&cx).len();
    press(&mut cx, "files/entry/letters");
    says_who_reads(&cx, "files/sealed", folder);
    press(&mut cx, "files/entry/note.txt");
    assert!(cx.find("files/sealed").is_none());
    says_who_reads(&cx, "files/file-sealed", "이 파일은 나만 읽을 수 있습니다.");
    let asked = asked_of_files(&cx);
    for private in ["letters", "note.txt", "kingfisher"] {
        assert!(!asked[before..].contains(private));
    }
    routes.send("home/dev/notes.txt".into());
    cx.run_until_parked();
    assert!(cx.has_text("notes.txt"), "{:?}", cx.texts());
    assert!(cx.find("files/file-sealed").is_none());
}

fn folder(net: &Network) -> files::delivery::State {
    let asked = files::Query::PersonalOf { account: net.me() };
    match net.query(files::PROGRAM, &asked) {
        Ok(Reply::PersonalFolder(Some(state))) => state,
        other => panic!("the account's folder: {other:?}"),
    }
}

fn write(cx: &mut TestAppContext, name: &str, text: &str) {
    press(cx, "files/begin/new-file");
    cx.simulate_input("files/write/name", name);
    cx.simulate_input("files/write/text", text);
    press(cx, "files/write/submit");
}

fn at_a_lost_folder(net: &Network) -> (TestAppContext, TestAppContext) {
    net.host(files::PROGRAM).borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    let mut lost = rigged(net);
    lost.run_until_parked();
    open(&mut lost);
    write(&mut lost, "harbor.txt", "kingfisher");
    let mut laptop = rigged(net);
    laptop.run_until_parked();
    open(&mut laptop);
    assert!(
        laptop.has_text(say!(none_of_your_devices_can)),
        "{:?}",
        laptop.texts()
    );
    assert!(
        !laptop.has_text(say!(nothing_here_yet)),
        "a folder it cannot open is not said to be empty: {:?}",
        laptop.texts()
    );
    (lost, laptop)
}

#[test]
fn a_personal_folder_no_device_can_open_is_kept_at_a_press_beside_a_new_one() {
    let net = seeded();
    let (mut lost, mut laptop) = at_a_lost_folder(&net);
    assert!(!laptop.has_text(say!(only_you_can_read_files)));
    assert_eq!(folder(&net).folder, "/home/dev/Personal");
    press(&mut laptop, "files/sealed/act");
    assert_eq!(folder(&net).folder, "/home/dev/Personal-2");
    assert_eq!(listed(&net, "/home/dev/Personal").len(), 1);
    assert!(
        laptop.has_text(&words::kept_beside("Personal-2")),
        "{:?}",
        laptop.texts()
    );
    press(&mut laptop, "files/sealed/open");
    write(&mut laptop, "heron.txt", "wren");
    assert!(laptop.has_text("heron.txt"), "{:?}", laptop.texts());

    lost.run_until_parked();
    assert!(
        lost.has_text(&words::started_beside("Personal-2")),
        "the device that kept the key opens the old one: {:?}",
        lost.texts()
    );
    assert!(lost.has_text("harbor.txt"), "{:?}", lost.texts());
    says_who_reads(&lost, "files/sealed", say!(only_you_can_read_files));
    assert!(!lost.has_text("heron.txt"), "{:?}", lost.texts());

    let mut third = rigged(&net);
    third.run_until_parked();
    press(&mut third, "files/place/home");
    press(&mut third, "files/entry/Personal-2");
    press(&mut third, "files/sealed/act");
    assert_eq!(folder(&net).folder, "/home/dev/Personal-3");
    press(&mut third, "files/crumb:/home/dev");
    press(&mut third, "files/entry/Personal");
    assert!(
        third.has_text(&words::kept_beside("Personal-3")),
        "each earlier one names the one in use: {:?}",
        third.texts()
    );
    slides(&mut third);
    let left = listed(&net, "/home/dev");
    let gone = left.iter().all(|entry| entry.path != "/home/dev/Personal");
    assert!(gone, "{left:?}");
    assert_eq!(folder(&net).folder, "/home/dev/Personal-3");
}

#[test]
fn a_personal_folder_no_device_can_open_is_deleted_and_started_again_at_a_press() {
    let net = seeded();
    let (_, mut laptop) = at_a_lost_folder(&net);
    let first = folder(&net).personal.verifier;
    press(&mut laptop, "files/sealed/delete");
    assert_eq!(folder(&net).personal.verifier, first, "a press only asks");
    press(&mut laptop, "files/sealed/delete-cancel");
    assert!(laptop.has_text(say!(delete_them_and_start_again)));
    slides(&mut laptop);
    let now = folder(&net);
    assert_eq!(now.folder, "/home/dev/Personal");
    assert_ne!(now.personal.verifier, first);
    assert!(
        !laptop.has_text(say!(none_of_your_devices_can)),
        "{:?}",
        laptop.texts()
    );
    assert!(
        laptop.find("files/begin/new-file").is_some(),
        "the device that started it writes in it: {:?}",
        laptop.texts()
    );
}

#[test]
fn keeping_the_files_shows_that_press_alone_until_the_new_folder_stands() {
    let net = seeded();
    let (_, mut laptop) = at_a_lost_folder(&net);
    holds_its_ops(&laptop);
    press(&mut laptop, "files/sealed/act");
    assert!(is_busy(&laptop, "files/sealed/act"));
    assert!(
        !is_busy(&laptop, "files/sealed/delete"),
        "nothing is deleted"
    );
    assert!(is_off(&laptop, "files/sealed/delete"));
    lets_its_ops_go(&laptop, &net);
    let next = words::kept_beside("Personal-2");
    for drawn in drawn_until_it_rests(&mut laptop) {
        let stands = [say!(none_of_your_devices_can), next.as_str()];
        let shown = drawn.iter().filter(|text| stands.contains(&text.as_str()));
        assert_eq!(shown.count(), 1, "{drawn:?}");
    }
    assert!(laptop.has_text(&next), "{:?}", laptop.texts());
}

#[test]
fn starting_over_says_it_deletes_until_the_new_folder_is_open() {
    let net = seeded();
    let (_, mut laptop) = at_a_lost_folder(&net);
    holds_its_ops(&laptop);
    slides(&mut laptop);
    assert!(laptop.has_text(say!(deleting)), "{:?}", laptop.texts());
    assert!(!is_busy(&laptop, "files/sealed/act"));
    assert!(is_off(&laptop, "files/sealed/act"));
    lets_its_ops_go(&laptop, &net);
    for drawn in drawn_until_it_rests(&mut laptop) {
        let stands = [say!(deleting), say!(nothing_here_yet)];
        let shown = drawn.iter().filter(|text| stands.contains(&text.as_str()));
        assert_eq!(shown.count(), 1, "{drawn:?}");
    }
    assert!(laptop.has_text(say!(nothing_here_yet)));
}

#[test]
fn a_start_that_is_refused_says_why_and_can_be_pressed_again() {
    let net = seeded();
    let (_, mut laptop) = at_a_lost_folder(&net);
    holds_its_ops(&laptop);
    press(&mut laptop, "files/sealed/act");
    let refused = "the ledger is full";
    laptop
        .host()
        .refuse::<Submit<files::Files>>("refused", refused);
    laptop.host().answer_held::<Submit<files::Files>>();
    laptop.run_until_parked();
    assert!(shows(&laptop, refused), "{:?}", laptop.texts());
    assert!(!is_busy(&laptop, "files/sealed/act"));
    lets_its_ops_go(&laptop, &net);
    press(&mut laptop, "files/sealed/act");
    assert_eq!(folder(&net).folder, "/home/dev/Personal-2");
}

#[test]
fn a_folder_an_app_keeps_settings_in_is_listed_as_sealed_and_says_what_it_is() {
    let net = seeded();
    net.host(files::PROGRAM).borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    let settings = Op::SealProgramPersonal {
        path: "/home/dev/Personal-sidebar".into(),
        program: "ducktape-industries/sidebar".into(),
        key: files::delivery::FolderKey {
            verifier: vec![1],
            proof: vec![1],
        },
    };
    net.submit(net.me(), files::PROGRAM, &settings).unwrap();
    let mut laptop = rigged(&net);
    press(&mut laptop, "files/place/home");
    let row = laptop.interactivity("files/entry/Personal-sidebar");
    let said = row.aria.label.clone().expect("a row says what it draws");
    assert!(said.contains(say!(sealed)), "{said}");
    assert!(!said.contains("item"), "{said}");
    press(&mut laptop, "files/entry/Personal-sidebar");
    assert!(!laptop.has_text(say!(only_you_can_read_files)));
    assert!(
        laptop.has_text(say!(app_keeps_your_settings_here)),
        "{:?}",
        laptop.texts()
    );
    assert!(
        !laptop.has_text(&view::design::TRY_AGAIN),
        "{:?}",
        laptop.texts()
    );

    let reader = net.person("ada");
    laptop.host().stream::<HostSession>().send(Session {
        account: Some(reader),
        ..net.session()
    });
    laptop.run_until_parked();
    assert!(!laptop.has_text(say!(only_you_can_read_files)));
    assert!(
        laptop.has_text(say!(sealed_for_someones_own_devices)),
        "{:?}",
        laptop.texts()
    );
}
