use ::program::{MockHost, Program};
use messaging_trait::Part;
use programs_role::mock::Renamer;

use super::*;

const KEPT: &str = "forge";
const NOW: &str = "ducktape-industries/forge";

/// A network whose programs were renamed so, each name before with the one its program has now, the
/// oldest first.
pub(crate) fn after(renames: &[(&str, &str)]) -> MockHost {
    let host = MockHost::default();
    let programs = MockHost::default();
    let renames = renames
        .iter()
        .map(|(was, now)| ((*was).into(), (*now).into()));
    let ctx = programs.exec(MockHost::env("programs"));
    Renamer::execute(&ctx, renames.collect()).unwrap();
    host.sibling::<Renamer>(MockHost::role(abi::role::PROGRAMS), &programs);
    host
}

fn renamed() -> MockHost {
    let host = after(&[(KEPT, NOW)]);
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
fn a_place_named_by_its_programs_name_now_is_keyed_by_the_name_its_rows_have() {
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
    assert_eq!(program(&ctx, "forgers/forge").unwrap(), KEPT);
    assert_eq!(now_at(&ctx, &at(KEPT)).unwrap(), at("forgers/forge"));
}

#[test]
fn a_program_renamed_twice_before_harness_kept_names_is_named_by_its_first() {
    let host = after(&[("a", "c"), ("b", "c")]);
    let ctx = host.exec(MockHost::env("harness"));
    taken(&ctx).unwrap();
    for name in ["a", "b", "c"] {
        assert_eq!(program(&ctx, name).unwrap(), "a");
        assert_eq!(program_now(&ctx, name).unwrap(), "c");
    }
}

#[test]
fn rooms_are_whoevers_fills_the_role_and_those_of_the_program_before_are_as_any_others_things() {
    let host = after(&[]);
    let mut env = MockHost::env("harness");
    env.roles = MockHost::roles_with(rooms_trait::NAME, "board");
    let ctx = host.exec(env);
    taken(&ctx).unwrap();
    let general = |program: &str| rooms_trait::room(program, "general");
    let key = |program: &str| room_named(&ctx, &format!("/{}", general(program).key())).unwrap();
    assert_eq!(room_named(&ctx, "general").unwrap(), "general");
    assert_eq!(key("board"), "general");
    let beside = key(chat::PROGRAM);
    assert_ne!(beside, "general");
    let place = Place::at(&beside, None).unwrap();
    assert_eq!(
        now_named(&ctx, &place.resource()).unwrap(),
        general(chat::PROGRAM)
    );
    assert_eq!(keeps_rooms(&ctx).unwrap(), "board");
}

#[test]
fn an_ops_places_are_named_once_as_the_rows_have_them_for_its_check_and_its_run() {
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
fn whoever_kept_the_rooms_is_named_one_way_and_its_rooms_keep_their_keys_across_its_rename() {
    let host = after(&[("chat", chat::PROGRAM)]);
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
