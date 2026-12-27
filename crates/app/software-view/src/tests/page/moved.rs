//! What moves with no word of it to the page: newer rules begin at a block that writes nothing, and the
//! node takes its next release.
use std::cell::Cell;

use view::methods::ChainCore;
use view::methods::catalog::CoreOffer;

use super::computers::{NEW_CORE, new_core};
use super::*;

const BEGIN: u64 = HEIGHT + 100;
const NEEDS_NEWER_RULES: &str = "It needs newer rules than this network runs. Begin them under Core, after any new version that waits there.";
const ALL: &str = "apps-update-all";
const CHECK: &str = "apps-check-all";
const START: &str = "apps-update-checked";
const NOT_IN_THE_PACK: &str = "this node's pack holds no program";

/// The network that took the rules the new Accounts runs since, which begin at `BEGIN`.
fn newer_rules_begin() -> (TestAppContext, Held) {
    let (mut cx, chain) = on_chain(Network {
        accounts_offered: NEEDS_NEWER,
        ..Network::default()
    });
    chain.borrow_mut().adopted.push(Adoption {
        at: HEIGHT,
        upgrade: Upgrade {
            previous: Activation {
                version: RUNNING,
                from: RULES_BEGAN,
            },
            next: Activation {
                version: RUNNING + 1,
                from: BEGIN,
            },
        },
    });
    cx.host().stand::<Valset>().moved();
    cx.run_until_parked();
    (cx, chain)
}

fn changes_both(cx: &TestAppContext) {
    let changes: Vec<_> = asked(cx).iter().map(changed).collect();
    assert_eq!(changes, [named(&["identity", CROSSPOND])]);
}

#[test]
fn rules_that_began_while_nobody_looked_are_those_new_code_is_judged_by() {
    let (mut cx, chain) = newer_rules_begin();
    stands_at(&cx, &chain, BEGIN);
    looks_away_and_back(&mut cx);
    press(&mut cx, ALL);
    assert!(!says(&cx, NEEDS_NEWER_RULES), "{:?}", cx.texts());
    press(&mut cx, START);
    changes_both(&cx);
}

#[test]
fn what_was_judged_by_the_rules_before_is_judged_again_once_the_next_begin() {
    for is_heard_of in [true, false] {
        let (mut cx, chain) = newer_rules_begin();
        press(&mut cx, ALL);
        reads(&cx, &[NEEDS_NEWER_RULES]);
        stands_at(&cx, &chain, BEGIN);
        match is_heard_of {
            true => hears_of(&mut cx, BEGIN),
            false => {
                press(&mut cx, START);
                reads(&cx, &[CHANGED]);
            }
        }
        assert!(started(&cx).is_empty());
        has_none(&cx, &[START]);
        press(&mut cx, CHECK);
        assert!(!says(&cx, NEEDS_NEWER_RULES), "{:?}", cx.texts());
        press(&mut cx, START);
        changes_both(&cx);
    }
}

/// The node has taken its next release, and has nothing of `gone` any more.
fn no_longer_has(cx: &TestAppContext, gone: u8) {
    cx.host().ends::<OpPut>(move |put| {
        let is_gone =
            |body: &BlobBody| matches!(body, BlobBody::Offered { blob, .. } if *blob == code(gone));
        match put.blobs.iter().any(|blob| is_gone(&blob.body)) {
            true => Err(Error::new("not_found", NOT_IN_THE_PACK)),
            false => holds(put),
        }
    });
}

#[test]
fn a_press_for_code_the_node_has_replaced_says_so_and_the_next_brings_what_took_its_place() {
    let crosspond = to(CROSSPOND, NEW_CROSSPOND, 6);
    let accounts = to("identity", NEW_OWN, 5);
    let cases: [(&[&str], &[&str], Motion); 2] = [
        (
            &[ALL],
            &[CHECK, START],
            vote(vec![accounts.clone(), crosspond]),
        ),
        (
            &["app-identity", "apps-update"],
            &["apps-update"],
            vote(vec![accounts]),
        ),
    ];
    for (presses, again, brings) in cases {
        let mut cx = network(Network::default());
        catalog(&cx, NEW_OWN, NEW_CROSSPOND, Vec::new());
        no_longer_has(&cx, IDENTITY);
        for id in presses {
            press(&mut cx, id);
        }
        reads(&cx, &[CHANGED]);
        assert!(!says(&cx, NOT_IN_THE_PACK), "{:?}", cx.texts());
        assert!(started(&cx).is_empty());
        for id in again {
            press(&mut cx, id);
        }
        assert_eq!(asked(&cx), [brings]);
    }
}

#[test]
fn a_core_the_node_replaced_while_its_files_were_brought_is_read_again_and_not_asked_for() {
    const NEWER_CORE: u8 = NEW_CORE + 2;
    let mut cx = network(Network {
        computers: Computers {
            offers: Some(new_core()),
            ..Computers::default()
        },
        ..Network::default()
    });
    let has_moved_on = Rc::new(Cell::new(false));
    let moves_on = has_moved_on.clone();
    cx.host().handle::<ChainCore>(move |()| {
        let core = if has_moved_on.get() {
            NEWER_CORE
        } else {
            NEW_CORE
        };
        Ok(CoreOffer {
            platforms: computers::named(core),
            ..new_core()
        })
    });
    cx.host()
        .ends::<OpPut>(move |put| match moves_on.replace(true) {
            true => holds(put),
            false => Err(Error::new("not_found", NOT_IN_THE_PACK)),
        });
    press(&mut cx, "apps-core-ask");
    reads(&cx, &[CHANGED]);
    assert!(started(&cx).is_empty());
    press(&mut cx, "apps-core-ask");
    assert_eq!(put(&cx)[1..], [code(NEWER_CORE + 1), code(NEWER_CORE)]);
    assert_eq!(started(&cx).len(), 1);
}
