use valset::protocol::{Activation, Founding, Upgrade};

use super::*;

#[test]
fn a_code_id_reads_back_as_the_code_it_names() {
    let code = abi::BlobId::Sha256([7; 32]);
    let id = code_id(&code);
    assert_eq!(id, format!("sha256:{}", "07".repeat(32)));
    assert_eq!(code_of(&id), Some(code));
    let sha1 = abi::BlobId::Sha1([3; 20]);
    assert_eq!(code_of(&code_id(&sha1)), Some(sha1));
    assert_eq!(code_of("md5:00"), None);
    assert_eq!(code_of("sha256:07"), None);
}

fn offered(id: &str, roles: &[&str], view: bool) -> Offered {
    Offered {
        id: id.to_owned(),
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        view,
        code: format!("sha256:{}", "07".repeat(32)),
        params: vec![1, 2],
        ..Offered::default()
    }
}

#[test]
fn a_role_app_is_published_a_view_set_as_a_view_and_the_rest_set() {
    let code = abi::BlobId::Sha256([7; 32]);
    let role = adds(&offered("sessions", &["sessions"], false), &[]).unwrap();
    let Change::Publish { entry, roles } = role else {
        panic!("{role:?}");
    };
    assert_eq!(
        (entry.code, entry.params, roles),
        (code, vec![1, 2], vec!["sessions".to_owned()])
    );
    let view = programs::View {
        name: "explorer".into(),
        view: code,
    };
    assert_eq!(
        adds(&offered("explorer", &[], true), &[]),
        Some(Change::SetView(view))
    );
    let set = adds(&offered("ducktape-industries/town", &[], false), &[]).unwrap();
    assert!(matches!(set, Change::Set(entry) if entry.program == "ducktape-industries/town"));
    let mut unnamed = offered("town", &[], false);
    unnamed.code = "md5:00".into();
    assert_eq!(adds(&unnamed, &[]), None);
}

#[test]
fn a_role_a_network_fills_with_its_own_program_is_never_taken_and_meets_the_need() {
    let rooms = offered("x/rooms", &["sessions", "rooms"], false);
    let filled = |role: &str| (role.to_owned(), "their/own".to_owned());
    let (one, both) = ([filled("sessions")], [filled("sessions"), filled("rooms")]);
    let Some(Change::Publish { roles, .. }) = adds(&rooms, &one) else {
        panic!("{:?}", adds(&rooms, &one));
    };
    assert_eq!(roles, ["rooms"]);
    assert!(matches!(adds(&rooms, &both), Some(Change::Set(_))));
    assert!(lacks(&rooms, false, &one));
    assert!(!lacks(&rooms, false, &both));
    assert!(!lacks(&rooms, true, &[]));
    let town = offered("x/town", &[], false);
    assert!(lacks(&town, false, &both));
}

#[test]
fn the_protocol_in_force_is_the_last_one_that_took_effect_by_now() {
    let start = Start::Created(Founding {
        genesis: [0; 32],
        epoch_length: 64,
        version: 2,
    });
    let to_three = Adoption {
        at: 100,
        upgrade: Upgrade {
            previous: Activation {
                version: 2,
                from: 0,
            },
            next: Activation {
                version: 3,
                from: 129,
            },
        },
    };
    let mut recorded = Protocol::default();
    assert_eq!((recorded.latest(), recorded.in_force(500)), (None, None));
    recorded.start = Some(start);
    assert_eq!(recorded.in_force(500), Some(2));
    recorded.adopted.push(to_three);
    assert_eq!(recorded.in_force(128), Some(2));
    assert_eq!(recorded.in_force(129), Some(3));
    assert_eq!(recorded.begins_at(128), Some(129));
    assert_eq!(recorded.begins_at(129), None);
    assert_eq!(recorded.latest(), Some(to_three.upgrade.next));
}
