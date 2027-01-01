use super::*;
use crate::logo::Digest;
use ownership_role::mock::Owns;
use profile_contract::{Contract, LARGEST_LOGO, LOGO};
use profile_trait::{Asked as Profile, BlobId};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use view::methods::{Framing, FramingGiven};
use view::testing::{FakeHost, TestAppContext, TestNotifier};

fn entries(digest: Option<Digest>) -> profile_trait::Reply {
    let entry = digest.map(|digest| profile_trait::Value::Blob {
        id: BlobId::Sha256(digest),
        media: "image/png".into(),
    });
    profile_trait::Reply::Entries(vec![entry])
}

#[test]
fn the_unopened_view_publishes_replacements_and_removal_to_a_capable_host() {
    let mut cx = TestNotifier::<Headless>::new();
    let host = cx.host();
    host.handle::<HostMethods>(|_| {
        Ok(Hosted {
            kinds: vec![HostNetworkMark::KIND.into()],
            ..Default::default()
        })
    });
    host.handle::<HostNetworkMark>(|_| Ok(()));
    let logo = Rc::new(Cell::new(Some([1; 32])));
    let read = logo.clone();
    host.handle::<Query<Profile>>(move |query| {
        assert_eq!(
            query,
            profile_trait::Query::Entries {
                names: vec![LOGO.into()]
            }
        );
        Ok(entries(read.get()))
    });
    let changes = host.stand::<Profile>();
    cx.start();
    cx.run_until_parked();
    for digest in [Some([2; 32]), None] {
        logo.set(digest);
        changes.moved();
        cx.run_until_parked();
    }
    assert_eq!(
        host.requests::<HostNetworkMark>(),
        [Some([1; 32]), Some([2; 32]), None]
    );
}

#[test]
fn an_older_host_is_asked_for_neither_a_mark_nor_words() {
    let mut cx = TestNotifier::<Headless>::new();
    let host = cx.host();
    host.handle::<HostMethods>(|_| Ok(Hosted::default()));
    cx.start();
    cx.run_until_parked();
    assert!(host.requests::<HostNetworkMark>().is_empty());
    assert!(host.requests::<HostWordsWanted>().is_empty());
    assert!(host.requests::<Query<Profile>>().is_empty());
}

const APP: &str = "ducktape-app";

fn brings() -> Vec<String> {
    ["en", "ko"].map(str::to_owned).into()
}

fn said(line: &str) -> profile_trait::Wording {
    profile_trait::Wording {
        of: APP.into(),
        name: "save".into(),
        english: "Save".into(),
        line: line.into(),
    }
}

/// The network has `line` for the app in Japanese, or nothing.
fn words_answer(host: &FakeHost, line: Rc<Cell<Option<&'static str>>>) {
    let offers = line.clone();
    host.handle::<Query<Contract>>(move |query| {
        let profile_contract::Query::Languages { of, name } = query else {
            panic!("the app's words asked {query:?}")
        };
        assert_eq!((&*of, &*name), (APP, "this_language"));
        let offered = offers.get();
        let offered = offered.map(|_| ("ja".to_owned(), Some("日本語".to_owned())));
        let offered = offered.into_iter().collect();
        Ok(profile_contract::Reply::Languages(offered))
    });
    host.handle::<Query<Profile>>(move |query| {
        let profile_trait::Query::Said { screen, has, .. } = query else {
            panic!("the app's words asked {query:?}")
        };
        let languages = vec!["ja".to_owned()];
        let of = vec![APP.to_owned()];
        let own = brings();
        assert_eq!(screen, profile_trait::Screen { languages, own, of });
        let line = line.get();
        let worded = line.map(|line| (APP.to_owned(), line.len() as u64));
        let worded: Vec<(String, u64)> = worded.into_iter().collect();
        let lacks_it = has.is_none_or(|has| has.worded != worded);
        let spoken = profile_trait::Spoken {
            language: if line.is_some() { "ja" } else { "en" }.into(),
            numbers: Some(profile_trait::Numbers {
                plurals: String::new(),
                between: ",".into(),
                zero: "0".into(),
                last: 3,
                others: 3,
                least: 1,
            }),
            worded,
        };
        let items = line.filter(|_| lacks_it).map(said).into_iter().collect();
        let lines = store::PageRows { items, next: None };
        Ok(profile_trait::Reply::Said(profile_trait::Said {
            spoken,
            lines,
        }))
    });
}

#[test]
fn the_app_is_handed_what_its_network_says_for_it_in_the_language_it_wants() {
    let mut cx = TestNotifier::<Headless>::new();
    let host = cx.host();
    host.handle::<HostMethods>(|_| {
        Ok(Hosted {
            kinds: vec![HostNetworkWords::KIND.into()],
            ..Default::default()
        })
    });
    host.handle::<HostNetworkWords>(|_| Ok(()));
    let line = Rc::new(Cell::new(Some("保存")));
    words_answer(&host, line.clone());
    let wants = host.stream::<HostWordsWanted>();
    host.fills(profile_trait::NAME, Some(profile_contract::PROGRAM));
    let changes = host.stand::<Contract>();
    cx.start();
    cx.run_until_parked();
    let of = vec![APP.to_owned()];
    let wanted = |languages: Vec<String>| WordsWanted {
        languages,
        of: of.clone(),
        language: "this_language".into(),
        own: brings(),
    };
    wants.send(wanted(vec![]));
    cx.run_until_parked();
    wants.send(wanted(vec!["ja".into()]));
    cx.run_until_parked();
    for next in [Some("書き留める"), None] {
        line.set(next);
        changes.moved();
        cx.run_until_parked();
    }
    let handed = host.requests::<HostNetworkWords>().into_iter();
    let handed: Vec<(usize, Vec<String>)> = handed
        .map(|words| {
            let lines = words.said.into_iter().flat_map(|said| said.lines);
            (words.languages.len(), lines.map(|line| line.line).collect())
        })
        .collect();
    let says = |lines: &[&str]| lines.iter().map(|line| (*line).to_owned()).collect();
    assert_eq!(
        handed,
        [
            (1, says(&[])),
            (1, says(&["保存"])),
            (1, says(&["書き留める"])),
            (0, says(&[]))
        ]
    );
}

fn applied() -> Submitted {
    Submitted::Applied {
        frame: [1; 32],
        until: 0,
        output: Vec::new(),
    }
}

fn profile_answers(host: &FakeHost, supported: bool) {
    logo_stands(host, Some([1; 32]));
    may_be_changed(host, supported, Some(3));
}

fn logo_stands(host: &FakeHost, logo: Option<Digest>) {
    profile_stands(host, logo, None);
}

fn profile_stands(host: &FakeHost, logo: Option<Digest>, bio: Option<&'static str>) {
    host.handle::<Query<Profile>>(move |query| match query {
        profile_trait::Query::Entries { names } => {
            assert_eq!(names, [LOGO, profile_contract::BIO]);
            let profile_trait::Reply::Entries(mut shown) = entries(logo) else {
                unreachable!()
            };
            shown.push(bio.map(|text| profile_trait::Value::Text(text.into())));
            Ok(profile_trait::Reply::Entries(shown))
        }
        other => panic!("{other:?}"),
    });
}

fn may_be_changed(host: &FakeHost, supported: bool, owners: Option<u64>) {
    use profile_contract::{Kind, Query as Asks, Reply};
    let media = "image/".to_owned();
    let logo = (LOGO.to_owned(), Kind::Blob { media });
    let kinds = match supported {
        true => vec![logo, (profile_contract::BIO.into(), Kind::Text)],
        false => vec![],
    };
    host.handle::<Query<Contract>>(move |query| {
        Ok(match query {
            Asks::Kinds => Reply::Kinds(kinds.clone()),
            Asks::Owners => Reply::Owners(owners),
            other => panic!("{other:?}"),
        })
    });
}

fn on_the_network(chain: &str) -> Session {
    Session {
        connected: true,
        chain_id: chain.into(),
        account: Some(1),
        ..Default::default()
    }
}

/// The network's owners, group 3, with the reader in it or not.
fn owners_with_reader(listed: bool) -> Owns {
    let members = listed.then_some(1).into_iter().collect();
    Owns {
        owners: Some(3),
        groups: BTreeMap::from([(3, members)]),
        items: BTreeMap::new(),
    }
}

fn opened(member: bool, supported: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    profile_answers(&host, supported);
    host.handle::<Query<ownership_role::Contract>>(move |query| {
        Ok(owners_with_reader(member).answer(&query))
    });
    host.handle::<FilePick>(|pick| {
        assert!(!pick.multiple);
        Ok(vec![Picked {
            name: "logo.png".into(),
            file: 7,
            size: 42,
        }])
    });
    host.handle::<Submit<Contract>>(|_| Ok(applied()));
    let _ = host.stream::<OpPut>();
    cx.open::<Editor>();
    host.stream::<HostSession>()
        .send(on_the_network("lab#12345678"));
    cx.run_until_parked();
    cx
}

#[test]
fn a_logo_that_was_refused_is_read_again_by_a_press() {
    let mut cx = opened(true, true);
    let host = cx.host();
    host.refuse::<Query<Profile>>("unavailable", "The node could not be reached.");
    host.stream::<HostSession>()
        .send(on_the_network("den#12345678"));
    cx.run_until_parked();
    assert!(cx.has_text("The node could not be reached."));
    assert!(cx.find("change").is_none());
    profile_answers(&host, true);
    cx.simulate_click("profile-retry");
    cx.run_until_parked();
    assert!(cx.find("change").is_some(), "{:?}", cx.texts());
}

#[test]
fn the_picker_is_not_the_picture_and_only_a_held_image_is_submitted() {
    let mut cx = opened(true, true);
    cx.simulate_click("change");
    cx.run_until_parked();
    let host = cx.host();
    assert!(cx.find("cancel").is_some());
    assert!(host.requests::<Submit<Contract>>().is_empty());
    let put = host.stream::<OpPut>();
    put.send(Putting::Sent(42));
    cx.run_until_parked();
    assert!(host.requests::<Submit<Contract>>().is_empty());
    put.send(Putting::Held(vec![[5; 32]]));
    cx.run_until_parked();
    let id = BlobId::Sha256([5; 32]);
    assert_eq!(
        host.requests::<Submit<Contract>>(),
        [profile_contract::Op::Set {
            name: LOGO.into(),
            value: profile_trait::Value::Blob {
                id,
                media: "image/png".into()
            }
        }]
    );
}

#[test]
fn a_picture_goes_up_in_the_place_of_its_press_and_the_one_that_stands_stays_drawn() {
    let mut cx = opened(true, true);
    let host = cx.host();
    host.never::<Submit<Contract>>();
    let put = host.stream::<OpPut>();
    let said = "Everyone on this workspace sees this logo.";
    let is_off = |cx: &TestAppContext| cx.interactivity("cancel").aria.disabled == Some(true);
    let goes = |cx: &TestAppContext| cx.interactivity("change").aria.label.clone();
    cx.simulate_click("change");
    cx.run_until_parked();
    assert_eq!(goes(&cx).as_deref(), Some("Uploading"));
    assert!(cx.has_text(said), "{:?}", cx.texts());
    assert!(cx.interactivity("change").aria.busy & !is_off(&cx));
    assert_eq!(
        cx.interactivity("profile-mark").aria.label.as_deref(),
        Some("The logo of lab")
    );
    put.send(Putting::Held(vec![[5; 32]]));
    cx.run_until_parked();
    assert_eq!(goes(&cx).as_deref(), Some("Saving"));
    assert!(cx.has_text(said), "{:?}", cx.texts());
    assert!(cx.interactivity("change").aria.busy & is_off(&cx));
}

#[test]
fn a_screen_that_frames_it_gets_both_entries_without_another_head() {
    for touch in [false, true] {
        let mut cx = opened(true, true);
        cx.simulate_touch(touch);
        cx.host().stream::<FramingGiven>().send(Framing {
            layout: FrameLayout::Fit,
            ..Framing::default()
        });
        cx.run_until_parked();
        assert!(cx.find("change").is_some(), "{:?}", cx.texts());
        assert!(cx.field_text("bio").is_some());
        for head in ["profile-title", "profile-page-title"] {
            assert!(cx.find(head).is_none(), "touch {touch}: {:?}", cx.texts());
        }
    }
}

#[test]
fn on_a_phone_the_logo_has_a_title_row_and_the_name_once() {
    let mut cx = opened(true, true);
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(cx.find("profile-page-title").is_some());
    assert!(cx.find("profile-title").is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("lab"), "{:?}", cx.texts());
}

fn removes_the_logo(cx: &mut TestAppContext) {
    for press in ["remove", "remove-yes"] {
        cx.simulate_click(press);
        cx.run_until_parked();
    }
}

#[test]
fn a_logo_is_asked_about_before_it_goes_and_kept_by_a_press() {
    let mut cx = opened(true, true);
    cx.simulate_click("remove");
    cx.run_until_parked();
    let goes = "Everyone on this workspace will see the letter L in its place.";
    assert!(cx.has_text(goes), "{:?}", cx.texts());
    assert!(cx.find("change").is_none());
    cx.simulate_click("remove-no");
    cx.run_until_parked();
    assert!(cx.host().requests::<Submit<Contract>>().is_empty());
    assert!(cx.find("remove").is_some() && cx.find("change").is_some());
}

#[test]
fn a_question_about_a_logo_ends_as_that_logo_goes() {
    for now in [None, Some([2; 32])] {
        let mut cx = opened(true, true);
        let host = cx.host();
        cx.simulate_click("remove");
        cx.run_until_parked();
        assert!(cx.find("remove-yes").is_some(), "{:?}", cx.texts());
        logo_stands(&host, now);
        host.stand::<Profile>().moved();
        cx.run_until_parked();
        assert!(cx.find("remove-yes").is_none(), "{:?}", cx.texts());
        assert_eq!(cx.find("remove").is_some(), now.is_some());
        cx.simulate_click("change");
        cx.run_until_parked();
        assert_eq!(host.requests::<FilePick>().len(), 1, "{:?}", cx.texts());
    }
}

#[test]
fn removing_does_not_upload_and_neither_guests_nor_unknown_names_get_controls() {
    for (member, supported) in [(false, true), (true, false)] {
        let cx = opened(member, supported);
        assert!(cx.find("change").is_none());
        assert!(cx.find("remove").is_none());
        assert!(cx.field_text("bio").is_none());
    }
    let mut cx = opened(true, true);
    removes_the_logo(&mut cx);
    assert_eq!(
        cx.host().requests::<Submit<Contract>>(),
        [profile_contract::Op::Clear { name: LOGO.into() }]
    );
    assert!(cx.host().requests::<OpPut>().is_empty());
}

#[test]
fn a_network_with_no_owners_named_says_who_names_them() {
    let mut cx = opened(true, true);
    logo_stands(&cx.host(), None);
    may_be_changed(&cx.host(), true, None);
    cx.host().stand::<Profile>().moved();
    cx.host().stand::<Contract>().moved();
    cx.run_until_parked();
    assert!(cx.find("change").is_none());
    assert!(cx.has_text(
        "Nobody may change the logo yet: this workspace has named no owners. Whoever approves \
         changes here can name them."
    ));
}

#[test]
fn another_network_or_cancelling_drops_the_pending_upload() {
    for leave in [true, false] {
        let mut cx = opened(true, true);
        let host = cx.host();
        let put = host.stream::<OpPut>();
        cx.simulate_click("change");
        cx.run_until_parked();
        assert!(put.subscribed());
        if leave {
            host.stream::<HostSession>().send(Session {
                chain_id: "other#87654321".into(),
                ..Session::default()
            });
        } else {
            cx.simulate_click("cancel");
        }
        cx.run_until_parked();
        assert!(!put.subscribed());
        assert!(host.requests::<Submit<Contract>>().is_empty());
        assert_eq!(cx.find("change").is_some(), !leave);
    }
}

#[test]
fn an_upload_goes_on_while_its_account_is_not_told() {
    let mut cx = opened(true, true);
    let host = cx.host();
    let put = host.stream::<OpPut>();
    cx.simulate_click("change");
    cx.run_until_parked();
    for account in [None, Some(1)] {
        host.stream::<HostSession>().send(Session {
            connected: true,
            chain_id: "lab#12345678".into(),
            account,
            ..Session::default()
        });
        cx.run_until_parked();
    }
    assert!(put.subscribed());
    put.send(Putting::Held(vec![[8; 32]]));
    cx.run_until_parked();
    assert_eq!(host.requests::<Submit<Contract>>().len(), 1);
}

#[test]
fn a_refused_write_never_claims_the_program_took_custody() {
    let mut cx = opened(true, true);
    let host = cx.host();
    host.refuse::<Submit<Contract>>("refused", "membership changed");
    cx.simulate_click("change");
    cx.run_until_parked();
    host.stream::<OpPut>().send(Putting::Held(vec![[8; 32]]));
    cx.run_until_parked();
    assert!(!host.requests::<Submit<Contract>>().is_empty());
    assert!(cx.find("change").is_some());
    host.handle::<Query<ownership_role::Contract>>(|query| {
        Ok(owners_with_reader(false).answer(&query))
    });
    host.stand::<ownership_role::Contract>().moved();
    cx.run_until_parked();
    assert!(cx.find("change").is_none());
    assert!(cx.find("remove").is_none());
}

#[test]
fn a_save_in_doubt_is_under_way_until_a_block_tells() {
    let mut cx = opened(true, true);
    let host = cx.host();
    let heads = host.stream::<ChainHeads>();
    let _wrote = host.stream::<NamedChanges>();
    host.handle::<ChainTx>(|_| Ok(None));
    host.handle::<Submit<Contract>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [7; 32],
            until: 5,
        })
    });
    removes_the_logo(&mut cx);
    assert!(cx.interactivity("remove-yes").aria.busy, "{:?}", cx.texts());
    heads.send(Head {
        height: 6,
        ..Head::default()
    });
    cx.run_until_parked();
    assert!(cx.find("remove-yes").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_session_the_host_refuses_leaves_a_save_under_way() {
    let mut cx = opened(true, true);
    let host = cx.host();
    host.never::<Submit<Contract>>();
    removes_the_logo(&mut cx);
    host.stream::<HostSession>()
        .refuse("lost", "the host went away");
    cx.run_until_parked();
    assert!(cx.interactivity("remove-yes").aria.busy, "{:?}", cx.texts());
}

#[test]
fn the_logo_is_named_and_what_became_of_it_is_said() {
    let mut cx = opened(true, true);
    let mark = cx.interactivity("profile-mark");
    assert_eq!(mark.role, Some(Role::Image));
    assert_eq!(mark.aria.label.as_deref(), Some("The logo of lab"));
    let remove = cx.interactivity("remove").aria.label.clone();
    assert_eq!(remove.as_deref(), Some("Remove the workspace logo"));
    removes_the_logo(&mut cx);
    let says = |cx: &TestAppContext, words: &str| cx.heard().iter().any(|said| said == words);
    assert!(says(&cx, "The logo is removed."), "{:?}", cx.heard());

    let mut cx = opened(true, true);
    cx.host().handle::<FilePick>(|_| {
        Ok(vec![Picked {
            name: "notes.txt".into(),
            file: 7,
            size: 42,
        }])
    });
    cx.simulate_click("change");
    cx.run_until_parked();
    assert!(says(&cx, "Choose an image file."), "{:?}", cx.heard());
    cx.host().handle::<FilePick>(|_| {
        Ok(vec![Picked {
            name: "logo.png".into(),
            file: 7,
            size: LARGEST_LOGO + 1,
        }])
    });
    cx.simulate_click("change");
    cx.run_until_parked();
    let larger = "Choose an image of at most 1 MB.";
    assert!(says(&cx, larger), "{:?}", cx.heard());
}

#[test]
fn a_changed_profile_keeps_the_draft_and_a_refused_save_can_be_corrected() {
    let mut cx = opened(true, true);
    let host = cx.host();
    cx.simulate_input("bio", "A boatyard");
    profile_stands(&host, None, Some("Boats"));
    host.stand::<Profile>().moved();
    cx.run_until_parked();
    assert_eq!(cx.field_text("bio").as_deref(), Some("A boatyard"));
    host.refuse::<Submit<Contract>>("refused", "The introduction was not saved.");
    cx.simulate_click("save-bio");
    cx.run_until_parked();
    assert!(
        cx.has_text("That didn’t go through: The introduction was not saved."),
        "{:?}",
        cx.texts()
    );
    assert_eq!(cx.field_text("bio").as_deref(), Some("A boatyard"));
    host.handle::<Submit<Contract>>(|_| Ok(applied()));
    cx.simulate_input("bio", "Our boatyard");
    cx.run_until_parked();
    profile_stands(&host, None, Some("Our boatyard"));
    cx.simulate_click("save-bio");
    cx.run_until_parked();
    assert_eq!(
        host.requests::<Submit<Contract>>().last(),
        Some(&profile_contract::Op::Set {
            name: profile_contract::BIO.into(),
            value: profile_trait::Value::Text("Our boatyard".into())
        })
    );
    assert!(cx.heard().iter().any(|said| said == "Introduction saved."));
}

#[test]
fn when_ownership_stops_answering_the_previous_answer_does_not_offer_an_edit() {
    let mut cx = opened(true, true);
    let host = cx.host();
    cx.simulate_input("bio", "Boats");
    host.refuse::<Query<ownership_role::Contract>>("unavailable", "Membership was not read.");
    host.stand::<ownership_role::Contract>().moved();
    cx.run_until_parked();
    assert!(cx.find("change").is_none());
    assert!(cx.find("save-bio").is_none());
    assert!(cx.has_text("Membership was not read."));
    host.handle::<Query<ownership_role::Contract>>(|query| {
        Ok(owners_with_reader(true).answer(&query))
    });
    cx.simulate_click("profile-retry");
    cx.run_until_parked();
    assert_eq!(cx.field_text("bio").as_deref(), Some("Boats"));
}

#[test]
fn clearing_the_introduction_and_switching_networks_do_not_carry_words_over() {
    let mut cx = opened(true, true);
    let host = cx.host();
    profile_stands(&host, None, Some("Boats"));
    host.stand::<Profile>().moved();
    cx.run_until_parked();
    assert_eq!(cx.field_text("bio").as_deref(), Some("Boats"));
    cx.simulate_input("bio", "");
    cx.run_until_parked();
    host.never::<Submit<Contract>>();
    cx.simulate_click("save-bio");
    cx.run_until_parked();
    assert!(cx.interactivity("save-bio").aria.busy);
    assert_eq!(
        host.requests::<Submit<Contract>>(),
        [profile_contract::Op::Clear {
            name: profile_contract::BIO.into()
        }]
    );
    profile_stands(&host, None, Some("The orchard"));
    host.stream::<HostSession>()
        .send(on_the_network("den#12345678"));
    cx.run_until_parked();
    assert_eq!(cx.field_text("bio").as_deref(), Some("The orchard"));
}
