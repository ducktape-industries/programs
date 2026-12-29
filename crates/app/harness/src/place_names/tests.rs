use ::program::{MockHost, Program};
use messaging_trait::Part;

use super::*;

const KEPT: &str = "forge";
const NOW: &str = "ducktape-industries/forge";

fn renamed() -> MockHost {
    let host = MockHost::default();
    let kept = MockHost::default();
    let ctx = kept.exec(MockHost::env(conversations::PROGRAM));
    <conversations::Conversations as Program>::renamed(&ctx, KEPT, NOW).unwrap();
    host.sibling::<conversations::Conversations>(conversations::PROGRAM, &kept);
    host.renamed(KEPT, NOW);
    taken(&host.exec(MockHost::env("harness"))).unwrap();
    host
}

fn change(program: &str) -> Resource {
    Resource::new(program, "change", "programs:1")
}

fn whole(program: &str) -> Place {
    Place::Resource {
        resource: change(program),
        root: None,
    }
}

#[test]
fn a_place_named_by_its_programs_name_now_is_keyed_by_the_name_its_conversations_are_kept_under() {
    let host = renamed();
    let ctx = host.query(MockHost::env("harness"));
    assert_eq!(program(&ctx, NOW).unwrap(), KEPT);
    assert_eq!(program(&ctx, KEPT).unwrap(), KEPT);
    assert_eq!(
        program(&ctx, chat::PROGRAM).unwrap(),
        chat::PROGRAM,
        "a program never renamed is kept under its own name"
    );
    let threaded = |program: &str| Place::Resource {
        resource: change(program),
        root: Some(3),
    };
    assert_eq!(
        place(&ctx, threaded(NOW)).unwrap().key(),
        threaded(KEPT).key()
    );
    assert_eq!(
        place_key(&ctx, &whole(NOW).key()).unwrap(),
        whole(KEPT).key()
    );
    let part = |program: &str| {
        let at = Address::at(change(program), vec![Part::new("message", "5")]);
        at.root_key()
    };
    assert_eq!(root_key(&ctx, &part(NOW)).unwrap(), part(KEPT));
}

#[test]
fn an_address_goes_out_by_the_name_its_program_has_now_and_harness_follows_the_next_one() {
    let host = renamed();
    let ctx = host.query(MockHost::env("harness"));
    let at = |program: &str| Address::of(change(program));
    assert_eq!(now_at(&ctx, &at(KEPT)).unwrap(), at(NOW));
    let ctx = host.exec(MockHost::env("harness"));
    super::renamed(&ctx, NOW, "forgers/forge").unwrap();
    host.renamed(NOW, "forgers/forge");
    assert_eq!(program(&ctx, "forgers/forge").unwrap(), KEPT);
    assert_eq!(now_at(&ctx, &at(KEPT)).unwrap(), at("forgers/forge"));
}

#[test]
fn an_ops_places_are_named_once_as_conversations_keeps_them_for_its_check_and_its_run() {
    let host = renamed();
    let ctx = host.query(MockHost::env("harness"));
    let closed = |program: &str| crate::Op::CloseBound {
        resource: change(program),
    };
    assert_eq!(op(&ctx, closed(NOW)).unwrap(), closed(KEPT));
    let bound = |program: &str| crate::Op::Bind {
        thread: 1,
        place: whole(program),
    };
    assert_eq!(op(&ctx, bound(NOW)).unwrap(), bound(KEPT));
    assert_eq!(op(&ctx, closed(KEPT)).unwrap(), closed(KEPT));
}

#[test]
fn chat_is_named_by_its_contract_and_its_rooms_keep_their_harness_keys_across_its_rename() {
    let host = MockHost::default();
    let kept = MockHost::default();
    let ctx = kept.exec(MockHost::env(conversations::PROGRAM));
    <conversations::Conversations as Program>::renamed(&ctx, "chat", chat::PROGRAM).unwrap();
    host.sibling::<conversations::Conversations>(conversations::PROGRAM, &kept);
    host.renamed("chat", chat::PROGRAM);
    taken(&host.exec(MockHost::env("harness"))).unwrap();
    let ctx = host.query(MockHost::env("harness"));
    assert_eq!(program(&ctx, "chat").unwrap(), chat::PROGRAM);
    assert_eq!(program(&ctx, chat::PROGRAM).unwrap(), chat::PROGRAM);
    let mut old = chat::room("general");
    old.program = "chat".into();
    let named = Place::of(address(&ctx, Address::of(old)).unwrap(), Some(4));
    let thread = Place::Thread {
        channel: "general".into(),
        root: 4,
    };
    assert_eq!(named, thread);
    assert_eq!(named.key(), "chat/general/4");
    assert_eq!(Place::of_key("chat/general/4"), Some(thread));
}
