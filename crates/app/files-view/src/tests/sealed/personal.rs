//! Two Files readers of one account. The host exposes only the contents secret; the other
//! reader waits through rotation and receives an event after its new secret is available.
use files::delivery::{FolderKey, Rotation, State};
use files_sealed::contents::{CHANGED, Contents, slot};
use view::methods::{StoreChanges, StoreSecretGet};

use super::*;

const HOME: &str = "/home/dev/Personal";

fn state(net: &Network) -> State {
    let query = Query::PersonalOf { account: net.me() };
    let Ok(Reply::PersonalFolder(Some(state))) = net.query(files::PROGRAM, &query) else {
        panic!("the account has a personal folder");
    };
    state
}

fn secret(cx: &TestAppContext, state: &State, key: Contents) {
    let expected = slot(state);
    cx.host().handle::<StoreSecretGet>(move |name| {
        assert_eq!(name, expected);
        Ok(Some(abi::encode(&key)))
    });
}

fn open(cx: &mut TestAppContext) {
    press(cx, "files/place/home");
    press(cx, "files/entry/Personal");
}

#[test]
fn an_open_folder_waits_for_its_own_key_then_reads_files_from_before_rotation() {
    let net = seeded();
    net.host(files::PROGRAM).borrow_mut().verifier = Some(Box::new(|_, key, _, _, sig| key == sig));
    let seal = Op::SealPersonal {
        path: HOME.into(),
        key: FolderKey {
            verifier: vec![1],
            proof: vec![1],
        },
    };
    net.submit(net.me(), files::PROGRAM, &seal).unwrap();
    let network = mls_view::network(&net.session().chain_id);
    let folder = Folder {
        network: network.as_bytes(),
        path: HOME,
    };
    let first = state(&net);
    let old = [1; 32];
    let mut laptop = rigged(&net);
    let key = Contents::for_folder(&folder, &first, &old).unwrap();
    secret(&laptop, &first, key);
    open(&mut laptop);
    press(&mut laptop, "files/begin/new-file");
    laptop.simulate_input("files/write/name", "harbor.txt");
    laptop.simulate_input("files/write/text", "kingfisher");
    press(&mut laptop, "files/write/submit");
    assert!(laptop.has_text("harbor.txt"), "{:?}", laptop.texts());
    let entries = listed(&net, HOME);
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert!(!format!("{entry:?}").contains("harbor"));
    let id = entry.path.rsplit('/').next().unwrap();
    let names = folder.name_key(&old).unwrap();
    assert!(
        folder
            .open_name(&names, id, &entry.meta[files_sealed::NAME])
            .is_none()
    );

    let next = [2; 32];
    let predecessor = folder.chain(&next, [3; crypt::NONCE], 0, &old).unwrap();
    let contents = folder
        .chain(
            &folder.contents_key(&next).unwrap(),
            [4; crypt::NONCE],
            0,
            &folder.contents_key(&old).unwrap(),
        )
        .unwrap();
    let rotate = Op::RotateFolderKey {
        path: HOME.into(),
        change: Rotation {
            verifier: vec![2],
            chain: abi::encode(&(predecessor, contents)),
            proof: vec![1],
            next_proof: vec![2],
        },
    };
    net.submit(net.me(), files::PROGRAM, &rotate).unwrap();
    let current = state(&net);
    let mut other = rigged(&net);
    let old_key = Contents::for_folder(&folder, &first, &old).unwrap();
    secret(&other, &first, old_key);
    open(&mut other);
    assert!(!other.has_text("harbor.txt"));
    assert!(other.has_text(words::PERSONAL_WAITING));
    assert!(other.has_text(words::PERSONAL_WAITING_CAPTION));
    assert!(!other.has_text(words::SEALED_WAITING));
    assert!(!other.has_text(words::SEALED_SET_UP_VERB));
    let key = Contents::for_folder(&folder, &current, &next).unwrap();
    secret(&other, &current, key);
    other.host().stream::<StoreChanges>().send(CHANGED.into());
    other.run_until_parked();
    assert!(other.has_text("harbor.txt"), "{:?}", other.texts());
    press(&mut other, "files/entry/harbor.txt");
    assert!(other.has_text("kingfisher"), "{:?}", other.texts());
}
