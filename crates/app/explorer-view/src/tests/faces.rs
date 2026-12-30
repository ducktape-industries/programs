//! The picture identity shows an account with is its face wherever the
//! explorer draws one: the Accounts list and an account's page, whose records
//! say nothing of a picture the network lends, on both designs, and the
//! phone's root avatar; each picture read once however often it is drawn. A
//! key no account holds has none to wait for.
use super::*;
use view::methods::BlobGet;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nface";

fn blob(byte: u8) -> String {
    format!("sha256:{}", format!("{byte:02x}").repeat(32))
}

fn pictured() -> TestAppContext {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let accounts = || vec![ada(), scout(), forge()];
    let mut lent = accounts();
    lent[0].card.avatar = Some(BlobId::Sha256([7; 32]));
    lent[1].card.avatar = Some(BlobId::Sha256([8; 32]));
    let (recorded, shown) = (recorded(accounts()), recorded(lent));
    cx.host()
        .handle::<Query<Identity>>(move |query| match query {
            identity_role::Query::Who { .. } => shown(query),
            _ => recorded(query),
        });
    cx.host().handle::<BlobGet>(|_| Ok(Some(PNG.to_vec())));
    cx.open::<Explorer>();
    cx.run_until_parked();
    cx
}

fn drawn(cx: &TestAppContext) -> usize {
    let mut drawn = 0;
    cx.whole_frame()
        .root
        .expect("a tree")
        .for_each_mut(&mut |node| {
            if matches!(node, view::wire::Node::Image { fallback: true, .. }) {
                drawn += 1;
            }
        });
    drawn
}

#[test]
fn the_picture_an_account_is_shown_with_is_its_face_on_both_designs() {
    for touch in [false, true] {
        let mut cx = pictured();
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
            cx.run_until_parked();
        }
        cx.simulate_click("explorer-tab-accounts");
        cx.run_until_parked();
        let listed = drawn(&cx);
        assert_eq!(
            listed, 2,
            "Ada's and Scout's, touch {touch}; forge's stays a letter"
        );
        cx.simulate_click("explorer-account-5");
        cx.run_until_parked();
        assert!(drawn(&cx) >= 1, "Scout's page leads with it, touch {touch}");
        let reads = cx.host().requests::<BlobGet>();
        assert_eq!(reads, [blob(7), blob(8)], "each read once, touch {touch}");
    }
}

#[test]
fn a_key_no_account_holds_wears_its_first_letter_not_a_face_still_to_come() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    accounts(&cx, vec![ada()]);
    cx.open::<Explorer>();
    cx.run_until_parked();
    cx.simulate_click("explorer-tab-transactions");
    cx.run_until_parked();
    let texts = cx.texts();
    let key = crate::decode::short(&STRANGER);
    let at = texts.iter().position(|text| *text == key);
    let before = at.and_then(|at| texts.get(at.checked_sub(1)?));
    assert_eq!(before.map(String::as_str), Some("0"), "{texts:?}");
}

#[test]
fn on_a_phone_the_root_leads_with_the_readers_picture() {
    let mut cx = pictured();
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        chain_id: "test#1".into(),
        signer: abi::hex(&ADA),
        account: Some(3),
        endpoint: String::new(),
        ..Default::default()
    });
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    let root = cx
        .find("explorer-root-account")
        .expect("the reader's avatar");
    let mut pictured = false;
    root.clone().for_each_mut(&mut |node| {
        pictured |= matches!(node, view::wire::Node::Image { fallback: true, .. });
    });
    assert!(pictured, "Ada's picture leads the root: {:?}", cx.texts());
    assert_eq!(cx.host().requests::<BlobGet>(), [blob(7)], "read once");
}
