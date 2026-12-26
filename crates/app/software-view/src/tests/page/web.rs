//! The web app among what is new: every node serves the one the validators voted, so it goes up by a
//! part of the same vote.
use super::*;

fn web_update(previous: Option<u8>) -> WebUpdate {
    WebUpdate {
        previous: previous.map(blob),
        archive: blob(WEB),
    }
}

fn offered_beside(serves: Serves) -> Network {
    Network {
        lists: Lists::TheWebApp,
        serves,
        ..Network::default()
    }
}

#[test]
fn the_nodes_web_app_is_one_of_the_new_versions_and_a_part_of_the_vote_for_all() {
    let (mut cx, chain) = on_chain(offered_beside(Serves::Archive(blob(LIVE))));
    reads(&cx, &["4 apps run · 2 to add", "3 new versions", "Web app"]);
    press(&mut cx, "apps-update-all");
    let puts = cx.host().requests::<OpPut>();
    let put_as = |code: &str| {
        let mut blobs = puts.iter().flat_map(|put| &put.blobs);
        let of_code =
            |body: &BlobBody| matches!(body, BlobBody::Offered { blob, .. } if blob == code);
        let put = blobs.find(|put| of_code(&put.body));
        put.map(|put| put.kind.as_str())
    };
    assert_eq!(put_as(&code(WEB)), Some("web"));
    assert_eq!(put_as(&code(IDENTITY)), Some("program"));
    press(&mut cx, "apps-update-checked");
    let all = Update {
        web: Some(web_update(Some(LIVE))),
        ..update(both())
    };
    assert_eq!(asked(&cx), [all.motion().unwrap()]);

    agreed(&mut cx, &chain);
    press(&mut cx, "app-web");
    press(&mut cx, "apps-code");
    reads(&cx, &["Up to date with what this node offers.", &code(WEB)]);
}

#[test]
fn a_node_that_holds_the_web_app_the_network_left_offers_no_way_back_as_a_new_version() {
    let left = network(offered_beside(Serves::ArchiveAfter(blob(LIVE), blob(WEB))));
    reads(&left, &["Web app", "2 new versions"]);
    let another = Serves::ArchiveAfter(blob(LIVE), blob(ANOTHER_WEB));
    let mut other = network(offered_beside(another));
    reads(&other, &["3 new versions"]);
    press(&mut other, "app-web");
    reads(
        &other,
        &[
            "It comes with the ducktape this node runs: if that ducktape is an old one, so is this web app.",
        ],
    );
}

#[test]
fn a_network_that_voted_for_no_web_app_writes_its_first_record_by_that_vote() {
    let (mut cx, chain) = on_chain(offered_beside(Serves::NoneVoted));
    press(&mut cx, "app-web");
    press(&mut cx, "apps-code");
    assert!(!cx.has_text("Live code"), "{:?}", cx.texts());
    press(&mut cx, "apps-update");
    assert_eq!(asked(&cx), [Motion::WebUpdate(web_update(None))]);
    agreed(&mut cx, &chain);
    reads(&cx, &["Live code", &code(WEB)]);
}

#[test]
fn a_vote_another_started_for_the_same_web_app_is_shown_in_place_of_a_second() {
    let motion = Motion::WebUpdate(web_update(None));
    let mut cx = network(Network {
        needed: 3,
        motions: vec![cast(&motion, &[1])],
        ..offered_beside(Serves::NoneVoted)
    });
    press(&mut cx, "app-web");
    reads(&cx, &["In a vote", "1 of 3 agreed"]);
    has_none(&cx, &["apps-update"]);
}

#[test]
fn an_older_app_or_node_lists_no_web_app_and_the_rest_stays() {
    let older = [
        Lists::NothingAsTheAppIsOlder,
        Lists::NothingAsTheNodeIsOlder,
    ];
    for lists in older {
        let cx = network(Network {
            lists,
            ..Network::default()
        });
        has_none(&cx, &["app-web"]);
        assert!(!cx.has_text(OLDER_APP), "{:?}", cx.texts());
        reads(&cx, &["2 new versions"]);
    }
}
