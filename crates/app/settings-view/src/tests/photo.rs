//! Changing the reader’s picture leaves the bio alone.
use super::*;
use image::{DynamicImage, ImageFormat as Format, Rgba, RgbaImage};
use view::methods::{
    BlobBody, BlobGet, FilePick, FileRead, FileRelease, OpPut, Picked, Putting, ReadFile,
};

const HELD: [u8; 32] = [9; 32];
const BIO: &str = "Ducks, mostly.";

fn png(width: u32, height: u32) -> Vec<u8> {
    let picture = RgbaImage::from_fn(width, height, |x, y| Rgba([x as u8, y as u8, 128, 255]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(picture)
        .write_to(&mut bytes, Format::Png)
        .unwrap();
    bytes.into_inner()
}

fn held() -> Option<abi::BlobId> {
    Some(abi::BlobId::Sha256(HELD))
}

fn card(cx: &mut TestAppContext, avatar: Option<abi::BlobId>) {
    cards(cx, avatar, scout());
}

fn cards(cx: &mut TestAppContext, avatar: Option<abi::BlobId>, agent: identity::Account) {
    cards_where(cx, avatar, agent, None);
}

// Maya's account and the agent's, each shown with `lent` where it set no picture.
fn cards_where(
    cx: &mut TestAppContext,
    avatar: Option<abi::BlobId>,
    agent: identity::Account,
    lent: Option<abi::BlobId>,
) {
    let mut maya = maya(7, "Laptop key");
    maya.card.avatar = avatar;
    maya.card.bio = Some(BIO.into());
    let accounts = [maya, agent, ada()];
    cx.host().handle::<Query<Identity>>(move |asked| {
        let mut reply = stands(&accounts, asked);
        if let identity::Reply::Known(found) = &mut reply {
            for each in found.iter_mut().flatten() {
                let mut known = each.read().expect("an account of this suite");
                known.avatar = known.avatar.or(lent);
                *each = Open::of(&known);
            }
        }
        Ok(reply)
    });
    identity_moves(cx);
}

fn picks(cx: &mut TestAppContext, bytes: Vec<u8>, press: &str) {
    let size = bytes.len() as u64;
    cx.host().handle::<FilePick>(move |pick| {
        assert!(!pick.multiple, "one picture");
        Ok(vec![Picked {
            name: "duck.png".into(),
            size,
            file: 3,
        }])
    });
    cx.host().handle::<FileRead>(move |ask| {
        let whole = ReadFile {
            file: 3,
            offset: 0,
            len: size,
        };
        assert_eq!(ask, whole);
        Ok(bytes.clone())
    });
    cx.host().handle::<FileRelease>(|_| Ok(()));
    cx.simulate_click(press);
    cx.run_until_parked();
}

fn holds_the_square(cx: &TestAppContext) {
    cx.host().ends::<OpPut>(|put| {
        let [blob] = &put.blobs[..] else {
            panic!("one blob: {put:?}")
        };
        assert_eq!(blob.kind, "avatar");
        let BlobBody::Bytes(jpeg) = &blob.body else {
            panic!("the picture's bytes")
        };
        let saved = image::load_from_memory_with_format(jpeg, Format::Jpeg).unwrap();
        assert_eq!((saved.width(), saved.height()), (256, 256));
        Ok(Putting::Held(vec![HELD]))
    });
}

fn sets(cx: &TestAppContext, set: identity::Op) {
    cx.host().handle::<Submit<Identity>>(move |op| {
        assert_eq!(op, set);
        Ok(view::testing::applied(Vec::new()))
    });
}

#[test]
fn a_picked_picture_is_cut_and_saved_as_the_avatar_with_the_bio_kept() {
    let mut cx = fixture("ready", false);
    card(&mut cx, None);
    assert!(cx.find("settings/photo/remove").is_none(), "no picture yet");
    picks(&mut cx, png(600, 400), "settings/photo/change");
    assert!(cx.find("settings/photo").is_some(), "the crop sheet opens");
    assert_eq!(cx.host().requests::<FileRelease>(), [vec![3]]);
    cx.assert_fitted_sheet("settings/photo");
    let zoom = cx.interactivity("settings/photo/zoom");
    assert_eq!(zoom.role, Some(view::Role::Slider));
    assert_eq!(zoom.aria.value.as_deref(), Some("100%"));
    assert_eq!(zoom.aria.numeric_value, Some(1.));
    assert_eq!(zoom.aria.max_numeric_value, Some(400. / 256.));
    cx.simulate_drag("settings/photo/zoom", 1000., 0.);
    let zoomed = cx.interactivity("settings/photo/zoom").aria.numeric_value;
    assert_eq!(zoomed, Some(400. / 256.), "the thumb stops at the end");
    cx.simulate_focus("settings/photo/zoom");
    cx.simulate_key_down("settings/photo/zoom", "left");
    let back = cx.interactivity("settings/photo/zoom").aria.numeric_value;
    assert!(back < zoomed, "an arrow zooms out: {back:?}");
    let more = view::accesskit::Action::Increment;
    cx.simulate_a11y_action("settings/photo/zoom", more, None);
    let on = cx.interactivity("settings/photo/zoom").aria.numeric_value;
    assert!(on > back, "and a reader's own step zooms in again: {on:?}");
    let frame = cx.interactivity("settings/photo/frame");
    assert_eq!(frame.role, Some(view::Role::Group));
    let by_keys = frame.aria.description.as_deref();
    assert_eq!(by_keys, Some("The arrow keys move the picture."));
    let before = cx.node("settings/photo/picture").clone();
    cx.simulate_focus("settings/photo/frame");
    cx.simulate_key_down("settings/photo/frame", "left");
    let moved = cx.node("settings/photo/picture");
    assert_ne!(*moved, before, "an arrow moves the picture");
    holds_the_square(&cx);
    let set = changes(7, Change::Avatar(held()));
    sets(&cx, set);
    cx.simulate_click("settings/photo/save");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 1);
    assert!(
        cx.find("settings/photo").is_none(),
        "saved, the sheet closes"
    );
}

#[test]
fn remove_photo_takes_the_picture_off_and_says_nothing_of_the_bio() {
    let mut cx = fixture("ready", false);
    cx.host().handle::<BlobGet>(|_| Ok(Some(png(8, 8))));
    card(&mut cx, held());
    let read = format!("sha256:{}", "09".repeat(32));
    assert_eq!(cx.host().requests::<BlobGet>(), [read], "the picture, once");
    let set = changes(7, Change::Avatar(None));
    sets(&cx, set);
    cx.simulate_click("settings/photo/remove");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 1);
}

#[test]
fn a_picture_the_network_lends_is_the_face_and_not_theirs_to_remove() {
    let lent = abi::BlobId::Sha256([4; 32]);
    let mut cx = fixture("ready", false);
    cx.host().handle::<BlobGet>(|_| Ok(Some(png(8, 8))));
    cards_where(&mut cx, None, scout(), Some(lent));
    let read = format!("sha256:{}", "04".repeat(32));
    assert_eq!(cx.host().requests::<BlobGet>(), [read], "Maya's face");
    assert!(cx.find("settings/photo/change").is_some());
    assert!(cx.find("settings/photo/remove").is_none(), "she set none");
}

#[test]
fn a_file_that_is_no_picture_opens_nothing_and_says_so() {
    let mut cx = fixture("ready", false);
    card(&mut cx, None);
    picks(&mut cx, b"not a picture".to_vec(), "settings/photo/change");
    assert!(cx.find("settings/photo").is_none());
    assert!(cx.has_text("That file isn’t a picture this app can open."));
    let line = cx.style("settings/photo/refused").size.width;
    let whole = Some(view::relative(1.).into());
    assert_eq!(line, whole, "a line of its own, so the press stays put");
}

#[test]
fn cancel_closes_the_sheet_and_puts_nothing() {
    let mut cx = fixture("ready", false);
    card(&mut cx, None);
    picks(&mut cx, png(200, 200), "settings/photo/change");
    assert!(
        cx.find("settings/photo/zoom").is_none(),
        "under 256: no zoom"
    );
    cx.simulate_click("settings/photo/cancel");
    cx.run_until_parked();
    assert!(cx.find("settings/photo").is_none());
    assert!(cx.host().requests::<OpPut>().is_empty());
}

#[test]
fn the_crop_sheet_stands_only_over_the_section_whose_picture_it_changes() {
    let mut cx = fixture("ready", false);
    let routes = cx.host().stream::<view::methods::HostRoute>();
    card(&mut cx, None);
    picks(&mut cx, png(600, 400), "settings/photo/change");
    assert!(cx.find("settings/photo").is_some());
    routes.send("notifications".into());
    cx.run_until_parked();
    assert!(cx.find("settings/photo").is_none(), "{:?}", cx.texts());
    routes.send("account".into());
    cx.run_until_parked();
    assert!(cx.find("settings/photo").is_some(), "as it was cut");
}

#[test]
fn a_host_that_reads_no_picked_file_offers_no_change_photo() {
    let cx = fixture("no-file-read", false);
    assert!(cx.has_text("Maya"));
    assert!(cx.find("settings/photo/change").is_none());
    assert!(
        fixture("ready", false)
            .find("settings/photo/change")
            .is_some()
    );
}

fn route(cx: &mut TestAppContext, path: &str) {
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send(path.into());
    cx.run_until_parked();
}

#[test]
fn the_photo_link_is_just_the_requested_agents_editor_and_only_a_press_picks_a_file() {
    use view::methods::{HostNavigate, Navigation};
    for touch in [false, true] {
        let mut cx = fixture("ready", false);
        if touch {
            phone::on_phone(&mut cx);
        }
        cx.simulate_event(wire::Event::InCard);
        route(&mut cx, "photo/12");
        assert!(cx.has_text("Scout"), "{:?}", cx.texts());
        assert!(!cx.has_text("Maya"));
        assert!(cx.find("settings/keys").is_none());
        assert!(cx.host().requests::<FilePick>().is_empty());
        picks(&mut cx, png(600, 400), "settings/photo/change");
        assert_eq!(cx.host().requests::<FileRelease>(), [vec![3]]);
        assert!(cx.find("settings/photo").is_none());
        assert!(cx.has_text("Photo of Scout"));
        holds_the_square(&cx);
        sets(&cx, changes(12, Change::Avatar(held())));
        cx.simulate_click("settings/photo/save");
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 1);
        cx.simulate_click("settings/agent-done");
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<HostNavigate>(), [Navigation::Done]);
    }
}

#[test]
fn a_lent_picture_cannot_be_removed_and_an_ordinary_link_returns_to_account() {
    let mut cx = fixture("ready", false);
    cx.host().handle::<BlobGet>(|_| Ok(Some(png(8, 8))));
    cards_where(&mut cx, None, scout(), held());
    route(&mut cx, "photo/12");
    assert!(cx.find("settings/photo/remove").is_none());
    let mut agent = scout();
    agent.card.avatar = held();
    cards(&mut cx, None, agent);
    sets(&cx, changes(12, Change::Avatar(None)));
    cx.simulate_click("settings/photo/remove");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 1);
    cx.simulate_click("settings/agent-done");
    cx.run_until_parked();
    assert!(cx.has_text("Maya"));
    assert!(!cx.has_text("Scout"));
}

#[test]
fn a_crop_never_follows_a_change_of_route_manager_or_reader() {
    let (mut cx, props) = seated("ready", false);
    for path in ["photo/7", "photo/9000", "photo/9"] {
        route(&mut cx, path);
        assert!(cx.find("settings/photo/change").is_none());
    }
    route(&mut cx, "photo/12");
    picks(&mut cx, png(160, 160), "settings/photo/change");
    route(&mut cx, "account");
    assert!(cx.find("settings/photo/save").is_none());
    route(&mut cx, "photo/12");
    for control in [agent_of(9, unkeyed()), agent_of(7, identity::Life::Revoked)] {
        picks(&mut cx, png(160, 160), "settings/photo/change");
        assert!(cx.find("settings/photo/save").is_some());
        cards(&mut cx, None, account(12, "Scout", control));
        assert!(cx.find("settings/photo/save").is_none());
        assert!(cx.find("settings/photo/change").is_none());
        card(&mut cx, None);
        assert!(cx.find("settings/photo/save").is_none());
    }
    picks(&mut cx, png(160, 160), "settings/photo/change");
    props.send(Session {
        account: Some(9),
        signer: "aabb".into(),
        chain_id: CHAIN.into(),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.find("settings/photo/save").is_none());
    assert!(cx.find("settings/photo/change").is_none());
    assert!(cx.host().requests::<OpPut>().is_empty());
}

#[test]
fn leaving_a_read_in_progress_releases_the_file_and_a_refusal_hides_the_old_controls() {
    let mut cx = fixture("ready", false);
    route(&mut cx, "photo/12");
    cx.host().handle::<FilePick>(|_| {
        Ok(vec![Picked {
            name: "duck.png".into(),
            file: 3,
            size: 16,
        }])
    });
    cx.host().handle::<FileRelease>(|_| Ok(()));
    cx.host().never::<FileRead>();
    cx.simulate_click("settings/photo/change");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<FileRead>().len(), 1);
    route(&mut cx, "photo/13");
    assert_eq!(cx.host().requests::<FileRelease>(), [vec![3]]);
    route(&mut cx, "photo/12");
    cx.host()
        .refuse::<Query<Identity>>("unavailable", "Account query refused.");
    identity_moves(&mut cx);
    assert!(cx.has_text("Account query refused."));
    assert!(cx.find("settings/photo/change").is_none());
}
