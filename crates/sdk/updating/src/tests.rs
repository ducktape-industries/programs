//! The motion of an update, whoever composes it, and what its note says of new powers.
use halo_role::{Capability, Grants};
use programs_role::Entry;

use super::*;

const CHAT: &str = "chat";
const MODEL: &str = "model";

fn step(program: &str) -> (ProgramId, Step) {
    let entry = Entry {
        program: program.into(),
        code: abi::BlobId::Sha256([7; 32]),
        params: Vec::new(),
    };
    let step = Step {
        change: Change::Set(entry),
        expected: Some(abi::BlobId::Sha256([6; 32])),
        after: Vec::new(),
    };
    (program.into(), step)
}

fn web() -> WebUpdate {
    WebUpdate {
        previous: None,
        archive: abi::BlobId::Sha256([8; 32]),
    }
}

fn calls_out(program: &str) -> Halo {
    Halo::Permit {
        program: program.into(),
        add: Grants {
            grants: vec![Capability::Http],
            targets: Vec::new(),
        },
        optional: Vec::new(),
    }
}

fn split_off(program: &str, holder: Option<Holder>) -> (ProgramId, SplitOff) {
    let from = MODEL.to_owned();
    (program.into(), SplitOff { from, holder })
}

#[test]
fn an_update_of_one_thing_is_that_things_own_motion_and_of_nothing_is_none() {
    let only_web = Update {
        web: Some(web()),
        ..Update::default()
    };
    assert_eq!(Update::default().motion(), None);
    assert_eq!(only_web.motion(), Some(Motion::WebUpdate(web())));
}

#[test]
fn the_programs_go_as_one_part_in_the_order_of_their_names_and_each_power_with_its_program() {
    let update = Update {
        web: Some(web()),
        programs: BTreeMap::from([step(MODEL), step(CHAT)]),
        powers: BTreeMap::from([(MODEL.into(), calls_out(MODEL))]),
        ..Update::default()
    };
    let Some(Motion::Together(parts)) = update.motion() else {
        panic!("several things are one motion");
    };
    let [Part::Web(_), Part::Role { op, .. }, power] = parts.as_slice() else {
        panic!("the web app, the programs and the power: {parts:?}");
    };
    let changes = abi::decode::<Programs>(op).unwrap();
    let names = changes.changes().into_iter().map(Change::program);
    assert_eq!(names.collect::<Vec<_>>(), [CHAT, MODEL]);
    assert_eq!(power.goes_with(), [MODEL]);
}

#[test]
fn a_program_new_here_is_handed_to_its_holder_once_its_change_is_scheduled() {
    let adapter = "model-adapter";
    let holder = Holder::Group(4);
    let update = Update {
        programs: BTreeMap::from([step(MODEL), step(adapter)]),
        split_off: BTreeMap::from([split_off(adapter, Some(holder.clone()))]),
        powers: BTreeMap::from([(MODEL.into(), calls_out(MODEL))]),
        ..Update::default()
    };
    let Some(Motion::Together(parts)) = update.motion() else {
        panic!("the programs, the name and the power are one motion");
    };
    let [_, Part::Role { role, op, with }, _] = parts.as_slice() else {
        panic!("the programs, the name and the power: {parts:?}");
    };
    assert_eq!(
        (role.as_str(), with.as_slice()),
        (abi::role::PROGRAMS, &[adapter.to_owned()][..])
    );
    let own = Programs::Own {
        program: adapter.into(),
        holder,
    };
    assert_eq!(abi::decode::<Programs>(op).unwrap(), own);
}

#[test]
fn a_power_of_a_program_that_stays_as_it_is_waits_for_no_change_of_it() {
    let update = Update {
        programs: BTreeMap::from([step(CHAT)]),
        powers: BTreeMap::from([(MODEL.into(), calls_out(MODEL))]),
        ..Update::default()
    };
    let Some(Motion::Together(parts)) = update.motion() else {
        panic!("a change and a power are one motion");
    };
    let with: Vec<&[ProgramId]> = parts.iter().map(Part::goes_with).collect();
    assert!(with.iter().all(|with| with.is_empty()), "{with:?}");
    let alone = Update {
        programs: BTreeMap::new(),
        ..update
    };
    let role = matches!(alone.motion(), Some(Motion::Role { role, .. }) if role == abi::role::HALO);
    assert!(role, "one power alone is that power's own motion");
}

#[test]
fn the_note_says_each_new_power_on_a_line_of_its_own() {
    let update = Update {
        powers: BTreeMap::from([(MODEL.into(), calls_out(MODEL))]),
        ..Update::default()
    };
    let allows = "Let model run on computers and there call out to the web.";
    assert_eq!(
        update.note("Faster rooms.\n"),
        format!("Faster rooms.\n{allows}")
    );
    assert_eq!(update.note(""), allows);
}

#[test]
fn the_note_says_once_what_each_program_split_off() {
    let update = Update {
        split_off: BTreeMap::from([split_off("mail", None), split_off("maps", None)]),
        ..Update::default()
    };
    assert_eq!(
        update.note("Faster rooms."),
        "Faster rooms.\nNew here: mail, maps. The new model needs this for what it did itself until now."
    );
    assert_eq!(
        update.motion(),
        None,
        "a name that stays the vote's is handed to nobody"
    );
}

#[test]
fn the_note_says_which_roles_a_program_split_off_takes_on_and_not_those_of_one_that_runs() {
    let takes_on = |program: &str| {
        let (name, mut step) = step(program);
        let Change::Set(entry) = step.change else {
            unreachable!("a step sets code")
        };
        let roles = vec!["keys".to_owned(), "seals".to_owned()];
        step.change = Change::Publish { entry, roles };
        (name, step)
    };
    let update = Update {
        programs: BTreeMap::from([takes_on("mail"), takes_on(CHAT)]),
        split_off: BTreeMap::from([split_off("mail", None)]),
        ..Update::default()
    };
    assert_eq!(
        update.note(""),
        "New here: mail. The new model needs this for what it did itself until now.\nmail takes on keys and seals here, which no program does yet."
    );
}

#[test]
fn a_program_split_off_is_held_as_the_one_it_was_split_off_from() {
    let deployers = || Some(Holder::Account(4));
    let handed_to =
        |holds_from, holds_it| SplitOff::held_as(MODEL.into(), holds_from, holds_it).holder;
    assert_eq!(handed_to(deployers(), None), deployers());
    assert_eq!(handed_to(deployers(), deployers()), None);
    assert_eq!(handed_to(None, Some(Holder::Vote)), None);
    assert_eq!(handed_to(None, deployers()), Some(Holder::Vote));
}
