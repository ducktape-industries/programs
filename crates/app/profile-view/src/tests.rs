use super::*;
use logo_view::{Digest, LOGO};
use profile_contract::Contract;
use profile_trait::{Asked as Profile, BlobId, LARGEST_LOGO};
use std::cell::Cell;
use std::rc::Rc;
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
        Ok(match query {
            profile_trait::Query::Spoken { languages, own, of } => {
                assert_eq!(
                    (languages, own, of),
                    (vec!["ja".to_owned()], brings(), vec![APP.to_owned()])
                );
                let speaks = line.get().is_some();
                profile_trait::Reply::Spoken(profile_trait::Spoken {
                    language: if speaks { "ja" } else { "en" }.into(),
                    numbers: Some(profile_trait::Numbers {
                        plurals: String::new(),
                        between: ",".into(),
                        zero: "0".into(),
                        last: 3,
                        others: 3,
                        least: 1,
                    }),
                    worded: line
                        .get()
                        .map(|line| (APP.to_owned(), line.len() as u64))
                        .into_iter()
                        .collect(),
                })
            }
            profile_trait::Query::Said { .. } => profile_trait::Reply::Said(store::PageRows {
                items: line.get().map(said).into_iter().collect(),
                next: None,
            }),
            other => panic!("{other:?}"),
        })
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
    profile_answers_with(host, supported, Some([1; 32]));
}

fn profile_answers_with(host: &FakeHost, supported: bool, logo: Option<[u8; 32]>) {
    host.handle::<Query<Profile>>(move |query| {
        Ok(match query {
            profile_trait::Query::Kinds => profile_trait::Reply::Kinds(if supported {
                vec![(
                    LOGO.into(),
                    profile_trait::Kind::Blob {
                        media: "image/".into(),
                    },
                )]
            } else {
                vec![]
            }),
            profile_trait::Query::Owners => profile_trait::Reply::Owners(Some(3)),
            profile_trait::Query::Entries { .. } => entries(logo),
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

fn opened(member: bool, supported: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    profile_answers(&host, supported);
    host.handle::<Query<ownership::Contract>>(move |query| {
        assert_eq!(
            query,
            ownership::Query::InGroup {
                group: 3,
                account: 1
            }
        );
        Ok(ownership::Reply::InGroup(member))
    });
    host.handle::<FilePick>(|pick| {
        assert!(!pick.multiple);
        Ok(vec![Picked {
            name: "logo.png".into(),
            file: 7,
            size: 42,
        }])
    });
    host.handle::<Submit<Profile>>(|_| Ok(applied()));
    let _ = host.stream::<Changes<ownership::Ownership>>();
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
    assert!(host.requests::<Submit<Profile>>().is_empty());
    let put = host.stream::<OpPut>();
    put.send(Putting::Sent(42));
    cx.run_until_parked();
    assert!(host.requests::<Submit<Profile>>().is_empty());
    put.send(Putting::Held(vec![[5; 32]]));
    cx.run_until_parked();
    let id = BlobId::Sha256([5; 32]);
    assert_eq!(
        host.requests::<Submit<Profile>>(),
        [profile_trait::Op::Set {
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
    host.never::<Submit<Profile>>();
    let put = host.stream::<OpPut>();
    let said = "Everyone on this network sees this logo.";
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
    let goes = "Everyone on this network will see the letter L in its place.";
    assert!(cx.has_text(goes), "{:?}", cx.texts());
    assert!(cx.find("change").is_none());
    cx.simulate_click("remove-no");
    cx.run_until_parked();
    assert!(cx.host().requests::<Submit<Profile>>().is_empty());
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
        profile_answers_with(&host, true, now);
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
    }
    let mut cx = opened(true, true);
    removes_the_logo(&mut cx);
    assert_eq!(
        cx.host().requests::<Submit<Profile>>(),
        [profile_trait::Op::Clear { name: LOGO.into() }]
    );
    assert!(cx.host().requests::<OpPut>().is_empty());
}

#[test]
fn a_network_with_no_owners_named_says_who_names_them() {
    let mut cx = opened(true, true);
    cx.host().handle::<Query<Profile>>(|query| {
        Ok(match query {
            profile_trait::Query::Kinds => profile_trait::Reply::Kinds(vec![(
                LOGO.into(),
                profile_trait::Kind::Blob {
                    media: "image/".into(),
                },
            )]),
            profile_trait::Query::Owners => profile_trait::Reply::Owners(None),
            profile_trait::Query::Entries { .. } => entries(None),
            other => panic!("{other:?}"),
        })
    });
    cx.host().stand::<Profile>().moved();
    cx.run_until_parked();
    assert!(cx.find("change").is_none());
    assert!(cx.has_text(
        "Nobody may change the logo yet: this network has named no owners. Whoever approves \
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
        assert!(host.requests::<Submit<Profile>>().is_empty());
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
    assert_eq!(host.requests::<Submit<Profile>>().len(), 1);
}

#[test]
fn a_refused_write_never_claims_the_program_took_custody() {
    let mut cx = opened(true, true);
    let host = cx.host();
    host.refuse::<Submit<Profile>>("refused", "membership changed");
    cx.simulate_click("change");
    cx.run_until_parked();
    host.stream::<OpPut>().send(Putting::Held(vec![[8; 32]]));
    cx.run_until_parked();
    assert!(!host.requests::<Submit<Profile>>().is_empty());
    assert!(cx.find("change").is_some());
    host.handle::<Query<ownership::Contract>>(|_| Ok(ownership::Reply::InGroup(false)));
    host.stream::<Changes<ownership::Ownership>>().send(None);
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
    host.handle::<Submit<Profile>>(|_| {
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
    host.never::<Submit<Profile>>();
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
    assert_eq!(remove.as_deref(), Some("Remove the network logo"));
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
