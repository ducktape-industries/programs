//! The recorded versions of the trait, each grown only at its end and the newest the types here, and what
//! is read of a program that has no figures.
use std::path::Path;

use program::within::{Within, record};
use program::{Error, MockHost, code};

#[test]
fn each_version_grows_only_at_its_end_and_the_newest_is_the_trait() {
    let versions = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
    pack::records::hold(crate::Op::records(), &record::<crate::Op>(), &versions);
}

#[test]
fn a_program_without_figures_and_one_from_before_traits_say_nothing() {
    let read = |code: &'static str| {
        let host = MockHost::default();
        host.borrow_mut().siblings.insert(
            "acme/orders".into(),
            Box::new(move |_, _| Err(Error::new(code, "no such query"))),
        );
        let ctx = host.query(MockHost::env("metrics"));
        crate::figures_of(&ctx, "acme/orders".into())
    };
    for says_nothing in [code::UNSUPPORTED, code::INVALID_INPUT] {
        assert!(read(says_nothing).unwrap().is_empty());
    }
    assert!(read(code::WRONG_STATE).is_err());
}
