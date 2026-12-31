//! What may stand as a publisher's site, and what is read where none does.
use program::{Env, Error, MockHost, code};

use super::{Publisher, UNLESS_NAMED, is_a_publishers_site, publisher};
use crate::{NAME, Value};

#[test]
fn a_site_says_nothing_to_the_shell_it_is_pasted_into() {
    for site in [
        UNLESS_NAMED,
        "https://ducktape.example.org",
        "https://example.org:8443/ducktape",
        "https://example.org/~mina/duck_tape%20",
    ] {
        assert!(is_a_publishers_site(site), "{site}");
    }
    for site in [
        "",
        "https://",
        "https:///join",
        "http://ducktape.example.org",
        "ducktape.example.org",
        "https://ducktape.example.org/",
        "https://ducktape.example.org#start",
        "https://ducktape.example.org?of=1",
        "https://ducktape.example.org;id",
        "https://ducktape.example.org$(id)",
        "https://ducktape.example.org`id`",
        "https://ducktape.example.org|id",
        "https://ducktape.example.org id",
        "https://ducktape.example.org\nid",
        "https://ducktape.example.org'",
        "https://mina@ducktape.example.org",
        "https://\u{430}.example.org",
    ] {
        assert!(!is_a_publishers_site(site), "{site}");
    }
}

#[test]
fn whoever_asks_is_led_to_the_site_that_is_named_and_to_ours_where_none_is() {
    let site = "https://ducktape.example.org";
    let named = Publisher::answered(vec![Some(Value::Text(site.into()))]).unwrap();
    assert_eq!(named.download(), format!("{site}/download"));
    assert_eq!(named.join_script(), format!("{site}/join"));
    assert_eq!(named.release(), format!("{site}/ducktape/release.json"));
    for none in [vec![None], Vec::new()] {
        assert_eq!(Publisher::answered(none), Ok(Publisher::unless_named()));
    }
    let other = Some(Value::Text("ducktape.example.org; id".into()));
    assert!(Publisher::answered(vec![other]).is_err());
}

#[test]
fn a_network_with_no_profile_or_one_from_before_the_question_gets_ducktape_from_us() {
    let host = MockHost::default();
    let ours = Ok(Publisher::unless_named());
    let nobody_asked = host.query(MockHost::env("identity"));
    assert_eq!(publisher(&nobody_asked), ours);
    let env = Env {
        roles: MockHost::roles_with(NAME, "acme/profile"),
        ..MockHost::env("identity")
    };
    for (refusal, wanted) in [
        (code::UNSUPPORTED, true),
        (code::INVALID_INPUT, true),
        (code::WRONG_STATE, false),
    ] {
        let refuses = move |_: Env, _: &[u8]| Err(Error::new(refusal, "no entries"));
        let mut state = host.borrow_mut();
        state
            .siblings
            .insert("acme/profile".into(), Box::new(refuses));
        drop(state);
        let read = publisher(&host.query(env.clone()));
        assert_eq!(read == ours, wanted, "{read:?}");
    }
}

#[test]
fn the_profiles_guide_lists_every_address_somebody_is_sent_to() {
    let guide = include_str!("../../../../app/profile/README.md");
    let ours = Publisher::unless_named();
    for address in [
        ours.download(),
        ours.join_script(),
        ours.release(),
        ours.compute_guide(),
        ours.git_guide(),
        ours.computers_guide(),
    ] {
        let path = address.strip_prefix(UNLESS_NAMED).unwrap();
        assert!(guide.contains(&format!("`{path}`")), "{path}");
    }
}
