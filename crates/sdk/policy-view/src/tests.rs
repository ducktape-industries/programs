mod row;

use std::collections::BTreeSet;
use view::sentence::Speech;

use crate::called::{Called, KEPT_MESSAGE, Message, NO_MESSAGE, NO_ROOM};
use crate::page::{Under, hint};
use crate::{Holdings, KINDS, Label, PROGRAMS, scope, writers};
use ownership::{Party, Policy, Scope, ScopeDefault, Writers};
use view::accounts::Names;
use view::methods::Session;

fn people() -> Names {
    let person = |(number, name): (u64, &str)| identity_contract::Profile {
        number,
        name: name.into(),
        kind: identity_contract::Kind::User,
    };
    Names::from_roster([(7, "Maya"), (9, "Ada")].map(person))
}

#[test]
fn a_policy_is_kept_under_one_name_whichever_language_its_maker_reads() {
    let label = Label::Words(crate::sentences::language_packs);
    let (said, kept) = Speech::brought("ko").saying(|| (label.said().to_owned(), label.kept()));
    assert_eq!((said.as_str(), kept.as_str()), ("언어팩", "Language packs"));
}

#[test]
fn the_kinds_are_the_ones_the_programs_claim() {
    let claimed: [(&str, &[&str]); 8] = [
        (chat::PROGRAM, &chat::OWNED),
        (conversations::PROGRAM, &conversations::OWNED),
        (forge::PROGRAM, &forge::OWNED),
        (harness::PROGRAM, &harness::OWNED),
        (egress::PROGRAM, &egress::OWNED),
        (email::PROGRAM, &email::OWNED),
        (files::PROGRAM, &files::OWNED),
        (profile::PROGRAM, &profile::OWNED),
    ];
    let declared: BTreeSet<_> = (claimed.into_iter())
        .flat_map(|(program, kinds)| kinds.iter().map(move |kind| (program, *kind)))
        .collect();
    let listed: BTreeSet<_> = KINDS.iter().map(|kind| (kind.program, kind.name)).collect();
    assert_eq!(listed, declared);
    let mut programs: Vec<&str> = Vec::new();
    for kind in &KINDS {
        if !programs.contains(&kind.program) {
            programs.push(kind.program);
        }
    }
    assert_eq!(programs, PROGRAMS);
}

#[test]
fn a_policy_says_who_may_write_beside_its_owner() {
    let maya = Party::Account(7);
    let names = people();
    let to_maya = |write: Writers| writers(&write, &maya, Some(&maya), &names);
    assert_eq!(to_maya(Writers::Anyone), "Anyone");
    assert_eq!(to_maya(Writers::Owner), "Only you");
    let team = Writers::Listed(vec![Party::Account(9), Party::Program("board".into())]);
    assert_eq!(to_maya(team.clone()), "You, Ada and board");
    let stranger = Writers::Listed(vec![Party::Account(12)]);
    assert_eq!(to_maya(stranger), "You and account 12");
    assert_eq!(to_maya(Writers::Listed(vec![maya.clone()])), "Only you");
    let to_ada = writers(&team, &maya, Some(&Party::Account(9)), &names);
    assert_eq!(to_ada, "Maya, Ada and board");
    assert_eq!(writers(&Writers::Owner, &maya, None, &names), "Only Maya");
}

#[test]
fn a_scope_with_no_default_inherits_the_next_wider_one() {
    let policy = |id, name: &str| Policy {
        id,
        owner: Party::Account(7),
        name: name.into(),
        write: Writers::Owner,
        retired: false,
        switched_to: None,
    };
    let holdings = Holdings {
        owner: Party::Account(7),
        open: None,
        only_me: Some(1),
        policies: vec![policy(1, "Only me"), policy(2, "Team"), policy(3, "Close")],
        defaults: vec![
            ScopeDefault {
                scope: Scope::Program(chat::PROGRAM.into()),
                policy: 2,
            },
            ScopeDefault {
                scope: Scope::Program(conversations::PROGRAM.into()),
                policy: 2,
            },
            ScopeDefault {
                scope: Scope::Kind("chat.message".into()),
                policy: 3,
            },
        ],
        names: Names::empty(),
    };
    let message = Scope::Kind("chat.message".into());
    let channel = Scope::Kind("chat.channel".into());
    assert_eq!(holdings.default_of(&message), Some(3));
    assert_eq!(holdings.inherited(&message), Some(2));
    assert_eq!(holdings.default_of(&channel), None);
    assert_eq!(holdings.inherited(&channel), Some(2));
    assert_eq!(
        holdings.inherited(&Scope::Kind("forge.repo".into())),
        Some(1)
    );
    let mut names = Names::of([]);
    names.learn_program("docs", Some("Notebooks".into()));
    assert_eq!(scope(&message, &names), "Chat messages");
    assert_eq!(
        scope(&Scope::Program("docs".into()), &names),
        "Everything in Notebooks"
    );
    assert_eq!(scope(&Scope::Global, &names), "Everything");
}

#[test]
fn an_item_says_whose_it_is_and_whether_its_policy_admits_the_reader() {
    use crate::Standing;
    use crate::item::{BEFORE, about, facts};
    let maya = Party::Account(7);
    let ada = Party::Account(9);
    let names = people();
    let team = Policy {
        id: 3,
        owner: maya.clone(),
        name: "Team".into(),
        write: Writers::Listed(vec![ada.clone()]),
        retired: false,
        switched_to: None,
    };
    let standing = |owns| Standing {
        record: Some(ownership::Record {
            owner: maya.clone(),
            policy: 3,
            kind: Some("chat.channel".into()),
        }),
        policy: Some(team.clone()),
        names: names.clone(),
        owns,
        admits: Some(true),
    };
    assert_eq!(about(&standing(true), Some(&maya)), "You and Ada");
    assert_eq!(about(&standing(false), Some(&ada)), "Maya and Ada");
    assert_eq!(
        facts(&standing(true), Some(&maya)),
        ["Owner: You", "Policy: Team", "Can edit: You and Ada"]
    );
    assert_eq!(
        facts(&standing(false), Some(&ada)),
        ["Owner: Maya", "Policy: Team", "Can edit: Maya and Ada"]
    );
    let alone = |owns| {
        let mut standing = standing(owns);
        standing.policy = Some(Policy {
            name: ownership::ONLY_ME.into(),
            write: Writers::Owner,
            ..team.clone()
        });
        standing
    };
    assert_eq!(
        facts(&alone(true), Some(&maya))[1..],
        ["Policy: Only me", "Can edit: Only you"]
    );
    assert_eq!(
        facts(&alone(false), Some(&ada))[1..],
        ["Policy: Only its owner", "Can edit: Only Maya"]
    );
    let kitchen = Party::Group(4);
    let mut shared = standing(true);
    shared.names.learn_group(4, Some("Kitchen".into()));
    shared.record = shared.record.map(|record| ownership::Record {
        owner: kitchen,
        ..record
    });
    assert_eq!(
        facts(&shared, Some(&maya))[0],
        "Owner: Kitchen (group)",
        "a group owns it, whoever of its members reads that"
    );
    let before = Standing {
        record: None,
        policy: None,
        names: Names::empty(),
        owns: false,
        admits: None,
    };
    assert_eq!(about(&before, Some(&ada)), BEFORE.said());
    assert_eq!(facts(&before, Some(&ada)), [BEFORE.said()]);
}

#[test]
fn the_narrower_of_two_lists_lets_write_only_whom_both_let() {
    use crate::link::narrower;
    let listed =
        |numbers: &[u64]| Writers::Listed(numbers.iter().copied().map(Party::Account).collect());
    let kitchen = Writers::Listed(vec![Party::Group(4), Party::Account(2)]);
    assert_eq!(narrower(Writers::Anyone, listed(&[2])), listed(&[2]));
    assert_eq!(narrower(listed(&[2]), Writers::Anyone), listed(&[2]));
    assert_eq!(narrower(kitchen.clone(), Writers::Anyone), kitchen);
    assert_eq!(narrower(Writers::Owner, listed(&[2])), Writers::Owner);
    assert_eq!(narrower(listed(&[2]), Writers::Owner), Writers::Owner);
    assert_eq!(narrower(listed(&[2, 3]), listed(&[3, 4])), listed(&[3]));
    assert_eq!(narrower(listed(&[2]), listed(&[4])), Writers::Owner);
}

#[test]
fn a_policy_page_names_its_editors_owner_first_and_links_each_to_members() {
    use crate::page::{editors, party_link, policy_link};
    use ownership::{Party, Policy, Writers};
    let chain = "testnet#0a1b2c3d";
    let policy = Policy {
        id: 150,
        name: "trusted".into(),
        owner: Party::Account(21),
        retired: false,
        switched_to: None,
        write: Writers::Listed(vec![
            Party::Account(140),
            Party::Account(21),
            Party::Group(4),
        ]),
    };
    assert_eq!(
        editors(&policy),
        Some(vec![
            Party::Account(21),
            Party::Account(140),
            Party::Group(4)
        ])
    );
    let anyone = Policy {
        write: Writers::Anyone,
        ..policy.clone()
    };
    assert_eq!(editors(&anyone), None);
    assert_eq!(
        party_link(chain, &Party::Group(4)).as_deref(),
        Some("duck://testnet-0a1b2c3d/identity/group/4")
    );
    assert_eq!(
        party_link(chain, &Party::Account(21)).as_deref(),
        Some("duck://testnet-0a1b2c3d/identity/21")
    );
    assert_eq!(party_link(chain, &Party::Vote), None);
    assert_eq!(
        policy_link(chain, 150).as_deref(),
        Some("duck://testnet-0a1b2c3d/identity/policy/150")
    );
}

const ROOM: &str = "channel-18dfc9ee24ae12b0-1792373185647148";
const MESSAGE: &str = "chat:joined:channel-18dfc9ee24ae12b0-1792373185647148:2423";

fn answered() -> Called {
    use messaging_trait::{Address, Block, Mark, Message as Written, Principal, Resource, Span};
    let asks = vec![
        Span {
            text: "<@9>".into(),
            marks: vec![Mark::Mention(Principal::Account(9))],
        },
        Span {
            text: " is the rota up?".into(),
            marks: Vec::new(),
        },
    ];
    let row = Written {
        at: Address::of(Resource::new(chat::PROGRAM, chat::ROOM, ROOM)),
        seq: 2423,
        blocks: vec![Block::Paragraph(asks)],
        ..Written::by(Principal::Account(7))
    };
    Called {
        session: Session::default(),
        owner: None,
        names: people(),
        rooms: [(ROOM.to_owned(), "qa".to_owned())].into(),
        messages: [(MESSAGE.to_owned(), Message::Read(Box::new(row)))].into(),
    }
}

fn under((program, key): (&str, Vec<u8>), called: &Called) -> Under {
    let linked = ownership::Linked {
        program: program.into(),
        key,
    };
    Under {
        through: 3,
        kind: called.kind(&linked),
        said: called.label(&linked),
        way: called.way(&linked),
        linked,
    }
}

#[test]
fn an_item_under_a_policy_is_called_what_it_is_and_not_by_its_key() {
    let room = chat::owned_key(ROOM);
    let message = conversations::owned_key(MESSAGE);
    let change = forge::owned_change_key("core", 12);
    let review = forge::tables::REVIEWS.key(&("core".to_owned(), 12_u64, 3_u64));
    let service = egress::state::SERVICES.key(&"mail".to_owned());
    let address = email::address_key("ops@example.org");
    let folder = files::guard_key("/shared/rota");
    let words = profile::SAY_KEY.as_bytes().to_vec();
    let kept = [
        ((chat::PROGRAM, room), "qa"),
        (
            (conversations::PROGRAM, message),
            "Maya: @Ada is the rota up?",
        ),
        ((forge::PROGRAM, forge::owned_repo_key("core")), "core"),
        ((forge::PROGRAM, forge::owned_settings_key("core")), "core"),
        ((forge::PROGRAM, change), "core #12"),
        ((forge::PROGRAM, review), "core #12, review 3"),
        ((harness::PROGRAM, harness::owned_key(7)), "Maya"),
        ((egress::PROGRAM, service), "mail"),
        ((email::PROGRAM, address), "ops@example.org"),
        ((files::PROGRAM, folder), "/shared/rota"),
        ((profile::PROGRAM, words), "Every language"),
    ];
    let mut kinds = BTreeSet::new();
    for (item, said) in kept {
        let under = under(item, &answered());
        assert_eq!(under.said, said);
        kinds.insert(hint(&under, 3));
        assert_eq!(hint(&under, 4), format!("{} · from #3", hint(&under, 3)));
    }
    let labels: BTreeSet<_> = KINDS.iter().map(|kind| kind.label.to_owned()).collect();
    assert_eq!(kinds, labels, "each kind says what one of its items is");
}

#[test]
fn a_message_of_the_policys_owner_reads_without_their_name() {
    let message = || (conversations::PROGRAM, conversations::owned_key(MESSAGE));
    let of = |owner| Called {
        owner: Some(Party::Account(owner)),
        ..answered()
    };
    assert_eq!(under(message(), &of(7)).said, "@Ada is the rota up?");
    assert_eq!(under(message(), &of(9)).said, "Maya: @Ada is the rota up?");
}

#[test]
fn an_item_under_a_policy_opens_where_its_program_shows_it() {
    let opens = |program, key| under((program, key), &answered()).link("testnet#0a1b2c3d");
    let there = |path: String| {
        Some(format!(
            "duck://testnet-0a1b2c3d/@ducktape-industries/{path}"
        ))
    };
    assert_eq!(
        opens(files::PROGRAM, files::guard_key("/shared/rota")),
        there("files/shared/rota".into())
    );
    let repo = there(format!("forge/{}", forge::repo_segments("core").join("/")));
    assert_eq!(opens(forge::PROGRAM, forge::owned_repo_key("core")), repo);
    assert_eq!(
        opens(forge::PROGRAM, forge::owned_settings_key("core")),
        repo
    );
    let change = there(format!(
        "forge/{}",
        forge::change_path("core", 12).join("/")
    ));
    assert_eq!(
        opens(forge::PROGRAM, forge::owned_change_key("core", 12)),
        change
    );
    let review = forge::tables::REVIEWS.key(&("core".to_owned(), 12_u64, 3_u64));
    assert_eq!(opens(forge::PROGRAM, review), change);
    assert_eq!(
        opens(harness::PROGRAM, harness::owned_key(7)),
        there("harness/7".into())
    );
    assert_eq!(
        opens(chat::PROGRAM, chat::owned_key(ROOM)),
        there(format!("chat/{ROOM}"))
    );
    assert_eq!(
        opens(conversations::PROGRAM, conversations::owned_key(MESSAGE)),
        there(format!(
            "conversations/%40ducktape-industries/chat/room/{ROOM}/2423"
        ))
    );
    let service = egress::state::SERVICES.key(&"mail".to_owned());
    assert_eq!(opens(egress::PROGRAM, service), None);
    let gone = Called::default();
    let room = under((chat::PROGRAM, chat::owned_key(ROOM)), &gone);
    assert_eq!(room.link("testnet#0a1b2c3d"), None, "a room that is gone");
}

#[test]
fn an_item_of_a_program_that_runs_under_another_name_is_called_what_it_is_and_opens_there() {
    let called = Called {
        session: Session {
            runs_as: vec![(forge::PROGRAM.into(), "forge".into())],
            ..Session::default()
        },
        ..answered()
    };
    let repo = under(("forge", forge::owned_repo_key("core")), &called);
    assert_eq!(repo.said, "core");
    let as_ours = under((forge::PROGRAM, forge::owned_repo_key("core")), &answered());
    assert_eq!(hint(&repo, 3), hint(&as_ours, 3));
    let way = forge::repo_segments("core").join("/");
    assert_eq!(
        repo.link("testnet#0a1b2c3d"),
        Some(format!("duck://testnet-0a1b2c3d/forge/{way}"))
    );
}

#[test]
fn an_item_its_program_does_not_name_says_so_and_one_no_kind_names_shows_its_key() {
    let nothing = Called::default();
    let said = |program, key| under((program, key), &nothing).said;
    assert_eq!(said(chat::PROGRAM, chat::owned_key(ROOM)), NO_ROOM.said());
    let message = conversations::owned_key(MESSAGE);
    assert_eq!(
        said(conversations::PROGRAM, message.clone()),
        NO_MESSAGE.said()
    );
    let kept = Called {
        messages: [(MESSAGE.to_owned(), Message::Kept)].into(),
        ..Called::default()
    };
    let item = (conversations::PROGRAM, message);
    assert_eq!(under(item, &kept).said, KEPT_MESSAGE.said());
    assert_eq!(said("board", b"card/7\0\0".to_vec()), "card/7");
    assert_eq!(said("board", vec![0, 0, 0, 1]), "00000001");
    let elsewhere = under(("board", b"card/7\0\0".to_vec()), &nothing);
    assert_eq!(hint(&elsewhere, 3), "board");
}

#[test]
fn a_cursor_over_several_policies_items_says_which_and_where() {
    use crate::page::{cursor, split};
    assert_eq!(split(&cursor(2, b"next")), (2, Some(b"next".to_vec())));
    assert_eq!(split(&cursor(1, &[])), (1, None));
}
