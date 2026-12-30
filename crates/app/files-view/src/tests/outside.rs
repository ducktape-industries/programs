//! A file that a link opens to somebody with no account, over the real files and identity: its maker
//! opens it from the desktop's button or the phone's sheet, everyone here sees that it stands open, and
//! it is ended there. A folder offers no link.
use abi::open::Open;
use identity::{ListedKey, ResourceAddress};
use view::methods::Query as Ask;

use super::*;

type OfProfile = Ask<profile_contract::Contract>;

const README: &str = "/shared/readme.txt";
const OPENS: &str = "files/outside";
const LINE: &str = "Anyone with the link sees this, with no account.";
const SECRET: u8 = 7;

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

/// The network as its dev sees it, which names a web page that opens its links.
fn at_shared(net: &Network, touch: bool) -> TestAppContext {
    let session = Session {
        chain_id: format!("{}#0a1b2c3d", net.chain_id()),
        ..net.session()
    };
    let mut cx = opened_as(net, session, touch);
    cx.host().handle::<OfProfile>(|query| {
        let profile_contract::Query::Entries { names } = query else {
            panic!("only the page that opens links is asked: {query:?}");
        };
        let page = profile_contract::Entry {
            value: profile_contract::Value::Text("https://link.example.org".to_owned()),
            set_by: 1,
            height: 1,
        };
        let named = names.into_iter().map(|name| (name, Some(page.clone())));
        Ok(profile_contract::Reply::Entries(named.collect()))
    });
    cx.host()
        .handle::<HostRandom>(|bytes| Ok(vec![SECRET; bytes as usize]));
    press(&mut cx, "files/place/shared");
    cx
}

/// The seeded network with a block of now. What a view sends later stands in blocks of now too, and a
/// link made at the seeded files' own time would have ended by then.
fn seeded_now() -> Network {
    let net = seeded();
    net.at(rig::now_ms());
    let menu = vec![put(&net, "/shared/menu.txt", b"soup")];
    commit(&net, net.me(), "Write the menu", menu);
    net
}

fn links(net: &Network, path: &str) -> Vec<ListedKey> {
    let place = ResourceAddress {
        program: files::PROGRAM.to_owned(),
        kind: "file".to_owned(),
        id: path.to_owned(),
    };
    let asked = identity::Query::EphemeralKeys {
        place: Some(place),
        page: identity::PageRequest::every(),
    };
    match net.query(identity::PROGRAM, &asked) {
        Ok(identity::Reply::EphemeralKeys(page)) => {
            page.items.iter().filter_map(Open::read).collect()
        }
        other => panic!("identity lists the links of {path}: {other:?}"),
    }
}

#[test]
fn a_file_is_opened_outside_and_closed_again_from_the_desktop_and_the_phone() {
    for touch in [false, true] {
        let net = seeded_now();
        let mut cx = at_shared(&net, touch);
        press(&mut cx, "files/entry/readme.txt");
        assert!(!cx.has_text(LINE), "{:?}", cx.texts());
        if touch {
            press(&mut cx, "files/actions");
        }
        press(&mut cx, OPENS);
        press(&mut cx, "outside-make");
        let made = links(&net, README);
        let [link] = made.as_slice() else {
            panic!("one link opens it: {made:?}, {:?}", cx.texts());
        };
        assert!(link.opens & (link.key.by == Some(net.me())), "{link:?}");
        assert!(cx.has_text(LINE), "{:?}", cx.texts());
        press(&mut cx, &format!("outside-end-{}", abi::hex(&link.key.key)));
        cx.simulate_slide_to("outside-end-confirm");
        cx.run_until_parked();
        assert_eq!(links(&net, README), [], "{:?}", cx.texts());
        assert!(!cx.has_text(LINE), "{:?}", cx.texts());
    }
}

#[test]
fn back_closes_the_links_of_a_file_and_leaves_the_file_open() {
    let net = seeded();
    let mut cx = at_shared(&net, true);
    press(&mut cx, "files/entry/readme.txt");
    press(&mut cx, "files/actions");
    press(&mut cx, OPENS);
    assert!(cx.find("files/actions-sheet").is_none());
    assert!(cx.find("outside-sheet").is_some(), "{:?}", cx.texts());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("outside-sheet").is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("readme.txt"), "{:?}", cx.texts());
}

#[test]
fn a_folder_offers_no_link() {
    let net = seeded();
    for touch in [false, true] {
        let mut cx = at_shared(&net, touch);
        if touch {
            press(&mut cx, "files/actions");
        }
        assert!(cx.has_text("New folder"), "{:?}", cx.texts());
        assert!(cx.find(OPENS).is_none(), "{:?}", cx.texts());
    }
}
