//! The account's personal folder as the Files view finds it: opening Files founds the folder,
//! holds its key on this device and opens the user files in it, so a file written there lands
//! sealed under a 64-hex name and reads back as written.
use super::*;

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
        laptop.has_text(words::PERSONAL_LOST),
        "{:?}",
        laptop.texts()
    );
    assert!(
        !laptop.has_text(words::EMPTY_FOLDER),
        "a folder it cannot open is not said to be empty: {:?}",
        laptop.texts()
    );
    (lost, laptop)
}

#[test]
fn a_personal_folder_no_device_can_open_is_kept_at_a_press_beside_a_new_one() {
    let net = seeded();
    let (mut lost, mut laptop) = at_a_lost_folder(&net);
    assert_eq!(folder(&net).folder, "/home/dev/Personal");
    press(&mut laptop, "files/sealed/act");
    assert_eq!(folder(&net).folder, "/home/dev/Personal-2");
    assert_eq!(listed(&net, "/home/dev/Personal").len(), 1);
    assert!(
        laptop.has_text(&words::kept_beside("Personal-2")),
        "{:?}",
        laptop.texts()
    );
    press(&mut laptop, "files/sealed/act");
    write(&mut laptop, "heron.txt", "wren");
    assert!(laptop.has_text("heron.txt"), "{:?}", laptop.texts());

    lost.run_until_parked();
    assert!(
        lost.has_text(&words::started_beside("Personal-2")),
        "the device that kept the key opens the old one: {:?}",
        lost.texts()
    );
    assert!(lost.has_text("harbor.txt"), "{:?}", lost.texts());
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
    press(&mut third, "files/sealed/delete");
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
    let now = folder(&net);
    assert_eq!(now.folder, "/home/dev/Personal");
    assert_ne!(now.personal.verifier, first);
    assert!(
        !laptop.has_text(words::PERSONAL_LOST),
        "{:?}",
        laptop.texts()
    );
    assert!(
        laptop.find("files/begin/new-file").is_some(),
        "the device that started it writes in it: {:?}",
        laptop.texts()
    );
}
