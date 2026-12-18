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
