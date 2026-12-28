//! The Apps page from before this one could update anything, on a network that still lists it: the vote
//! that updates the rest removes it.
use super::*;

const ROW: &str = "app-ducktape-industries/apps";

fn removed() -> Step {
    Step {
        change: Change::RemoveView(OLD_PAGE.into()),
        expected: Some(blob(LIVE)),
        after: Vec::new(),
    }
}

fn on_an_old_network() -> Network {
    Network {
        lists_the_old_page: true,
        ..Network::default()
    }
}

#[test]
fn the_vote_for_all_on_an_old_network_removes_the_old_page_with_the_rest() {
    let (mut cx, chain) = on_chain(on_an_old_network());
    reads(&cx, &["3 new versions", "Old Apps page", "Replaced"]);
    press(&mut cx, "apps-update-all");
    press(&mut cx, "apps-update-checked");
    let all = both().into_iter().chain([removed()]);
    assert_eq!(asked(&cx), [vote(all.collect())]);
    agreed(&mut cx, &chain);
    comes(&mut cx, &chain, LANDS);
    has_none(&cx, &[ROW, "apps-update-all"]);
}

#[test]
fn the_old_page_alone_is_removed_from_its_own_pane_and_can_be_kept_until_it_goes() {
    let (mut cx, chain) = on_chain(on_an_old_network());
    press(&mut cx, ROW);
    reads(
        &cx,
        &[
            "This page adds, updates and takes back every app, so the old one, which could only add, goes.",
        ],
    );
    has_none(&cx, &["apps-code"]);
    press(&mut cx, "apps-update");
    assert_eq!(asked(&cx), [vote(vec![removed()])]);
    assert!(put(&cx).is_empty());
    agreed(&mut cx, &chain);
    reads(&cx, &["Removing", "Goes around 3:41 PM"]);
    press(&mut cx, "apps-take-back");
    assert_eq!(asked(&cx).last(), Some(&takes_back(&[OLD_PAGE])));
    agreed(&mut cx, &chain);
    assert!(chain.borrow().waiting.is_empty(), "{:?}", cx.texts());
    reads(&cx, &["Replaced"]);
}

#[test]
fn the_old_page_does_not_wait_for_the_new_programs() {
    let mut cx = network(Network {
        runs: vec![("programs", 4), ("identity", 5), (CROSSPOND, 6), (CHAT, 8)],
        ..on_an_old_network()
    });
    press(&mut cx, "apps-update-all");
    reads(&cx, &["It goes once Programs has changed."]);
    press(&mut cx, "apps-update-checked");
    let goes = named(&["programs", "identity", CROSSPOND, OLD_PAGE]);
    assert_eq!(asked(&cx).iter().map(changed).collect::<Vec<_>>(), [goes]);
}

#[test]
fn a_node_whose_older_pack_still_offers_the_old_page_offers_it_to_nobody() {
    for lists_the_old_page in [false, true] {
        let mut cx = network(Network {
            lists_the_old_page,
            ..Network::default()
        });
        cx.host().handle::<Tells<tells::Catalog>>(|_| {
            Ok(CatalogPage {
                offered: vec![
                    offered("files", "Files", LIVE),
                    Offered {
                        view: true,
                        ..offered(OLD_PAGE, "Apps", NEW_CHAT)
                    },
                ],
                next: None,
            })
        });
        let another_device = Session {
            signer: "cd".into(),
            ..seated(Some(READER))
        };
        cx.host().stream::<HostSession>().send(another_device);
        cx.run_until_parked();
        assert!(cx.find("app-files").is_some(), "{:?}", cx.texts());
        assert_eq!(cx.find(ROW).is_some(), lists_the_old_page);
        assert_eq!(cx.has_text("Old Apps page"), lists_the_old_page);
    }
}
