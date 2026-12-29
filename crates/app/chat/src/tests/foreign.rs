//! A user of another network in chat's linked rooms, on a `MockChain` beside identity, access,
//! conversations and a crosspond that answers from a fixed table: where they post, whose posts
//! they edit, how `@name@network` resolves and how a view names them.
use ::program::{
    AccountNumber, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, Roles, Scheme,
    code,
};
use conversations::{Address, Block, Mark, MsgRow, Resource};
use crosspond_contract::{self as role, LinkId};
use identity_contract::CallsAccount as _;
use messaging_protocol::{Named, Op as Wire};
use protocol::{Delivered, Envelope, Protocol as _};

use crate::{Op, PageRequest, Peer, PostPolicy, Principal, Query, Reply};

const ADA: &[u8] = &[0xad; 32];
const BO: &[u8] = &[0xb0; 32];
const LINK: LinkId = 1;
const LINKS: &[(LinkId, &str)] = &[(LINK, "there"), (2, "pair"), (3, "pair-33333333")];

struct Heard;

impl Program for Heard {
    const NAME: &'static str = "crosspond";
    type Op = role::Op;
    type Query = role::Query;
    type Reply = role::Reply;

    fn execute(_: &ExecCtx, _: role::Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, query: role::Query) -> Result<role::Reply, Error> {
        let row = |name: &str| role::Link {
            network: [0x22; 32],
            peer: Some(7),
            name: name.into(),
            epoch_length: 4,
            trusted: 0,
            header: None,
            next_in: 1,
            next_out: 1,
            refused: None,
            closed: false,
            validators: Vec::new(),
        };
        Ok(match query {
            role::Query::Link { link } => role::Reply::Link(
                (LINKS.iter())
                    .find(|(id, _)| *id == link)
                    .map(|(_, name)| row(name)),
            ),
            role::Query::Called { link } => role::Reply::Called(
                (LINKS.iter())
                    .find(|(id, _)| *id == link)
                    .map(|(_, called)| (*called).to_owned()),
            ),
            role::Query::LinkedAs { called, .. } => role::Reply::Linked {
                links: (LINKS.iter())
                    .filter(|(_, held)| *held == called)
                    .map(|(id, _)| *id)
                    .collect(),
                next: None,
            },
            role::Query::Home => role::Reply::Home([0x11; 32]),
            role::Query::Heard { .. } => role::Reply::Spoken(None),
            role::Query::Outbound { .. }
            | role::Query::Receipts { .. }
            | role::Query::Receipted { .. }
            | role::Query::Status { .. }
            | role::Query::Ports
            | role::Query::Ported { .. }
            | role::Query::Links { .. }
            | role::Query::Linked { .. }
            | role::Query::Relays { .. }
            | role::Query::Low { .. }
            | role::Query::Door
            | role::Query::To { .. }
            | role::Query::Holder
            | role::Query::Halos
            | role::Query::Offered { .. }
            | role::Query::Introduction
            | role::Query::PeerReads { .. }
            | role::Query::Cards { .. }
            | role::Query::Waiting { .. }
            | role::Query::Genesis
            | role::Query::Spoken { .. }
            | role::Query::Speaking { .. }
            | role::Query::Offers { .. }
            | role::Query::Carriage { .. }
            | role::Query::Open { .. }
            | role::Query::Claimed { .. }
            | role::Query::Trust { .. }
            | role::Query::Delegated { .. }
            | role::Query::Meeting
            | role::Query::Meets { .. }
            | role::Query::Letters { .. }
            | role::Query::Hears { .. }
            | role::Query::Record { .. }
            | role::Query::Hosts { .. }
            | role::Query::EveryLink { .. }
            | role::Query::Reaching { .. }
            | role::Query::OpenedBy { .. }
            | role::Query::Untold { .. }
            | role::Query::Takes { .. } => {
                return Err(Error::new(code::UNSUPPORTED, "not here"));
            }
        })
    }
}

fn roles() -> Roles {
    MockHost::roles()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([
            (abi::role::CROSSPOND.to_owned(), "crosspond".to_owned()),
            (crate::ROLE.to_owned(), crate::PROGRAM.to_owned()),
        ])
        .collect()
}

struct Afar {
    chain: MockChain,
    chief: AccountNumber,
    dev: AccountNumber,
}

fn number(chain: &MockChain, asked: &::identity::Query) -> AccountNumber {
    match chain.query(::identity::PROGRAM, asked).unwrap() {
        ::identity::Reply::Number(Some(number)) => number,
        other => panic!("identity answered {other:?}"),
    }
}

fn issue(chain: &MockChain, account: AccountNumber, name: &str) -> AccountNumber {
    let op = ::identity::Op::Foreign {
        link: LINK,
        account,
        name: name.into(),
    };
    let crosspond = Origin::Program("crosspond".into());
    chain.submit(crosspond, ::identity::PROGRAM, &op).unwrap();
    number(
        chain,
        &::identity::Query::OfForeign {
            link: LINK,
            account,
        },
    )
}

fn chain() -> Afar {
    let mut chain = MockChain::founded(roles());
    chain.seat::<::identity::Identity>(::identity::PROGRAM);
    chain.seat::<crate::Chat>(crate::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<Heard>("crosspond");
    for (key, name, at) in [(ADA, "Ada", 1), (BO, "Bo", 2)] {
        let create = ::identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        chain
            .submit(signed(key), ::identity::PROGRAM, &create)
            .unwrap();
        let asked = ::identity::Query::OfKey { key: key.to_vec() };
        assert_eq!(number(&chain, &asked), at);
    }
    for program in [crate::PROGRAM, conversations::PROGRAM, "crosspond"] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        chain
            .kernel(::identity::PROGRAM, abi::kernel::Ask::Identity(register))
            .unwrap();
    }
    chain.init(crate::PROGRAM, &()).unwrap();
    let chief = issue(&chain, 18, "chief");
    let dev = issue(&chain, 19, "dev");
    issue(&chain, 20, "twin");
    issue(&chain, 21, "twin");
    for (id, policy) in [
        ("general", PostPolicy::Open),
        ("council", PostPolicy::MembersOnly),
    ] {
        let create = Op::CreateChannel {
            channel_id: id.into(),
            name: id.into(),
            post_policy: policy,
        };
        chain.submit(signed(ADA), crate::PROGRAM, &create).unwrap();
        let link = Op::Link {
            channel_id: id.into(),
            peer: Some(Peer {
                link: LINK,
                channel_id: id.into(),
            }),
        };
        chain.submit(signed(ADA), crate::PROGRAM, &link).unwrap();
    }
    Afar { chain, chief, dev }
}

impl Afar {
    fn from(&self, account: AccountNumber, op: &Wire) -> Result<Vec<u8>, Error> {
        let envelope = Envelope {
            version: *Wire::VERSIONS.last().expect("messaging has a version"),
            op: abi::encode(op),
        };
        let delivered = Delivered {
            via: Some(Wire::ROLE.to_owned()),
            op: abi::encode(&envelope),
        };
        self.chain
            .submit_acting("crosspond", account, crate::PROGRAM, &delivered)
    }
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn code_of(result: Result<Vec<u8>, Error>) -> String {
    result.expect_err("the op was refused").code
}

fn room(id: &str) -> Resource {
    Resource::new(crate::PROGRAM, crate::discussed::ROOM, id)
}

fn post(
    chain: &MockChain,
    key: &[u8],
    channel: &str,
    id: &str,
    text: &str,
) -> Result<Vec<u8>, Error> {
    let op = conversations::Op::PostText {
        at: Address::of(room(channel)),
        message_id: id.into(),
        text: text.into(),
    };
    chain.submit(signed(key), conversations::PROGRAM, &op)
}

fn peer_post(room: &str, id: &str, text: &str) -> Wire {
    Wire::Post {
        room: room.into(),
        message_id: id.into(),
        thread: None,
        blocks: conversations::parse_message(text),
        files: Vec::new(),
    }
}

fn peer_edit(message: Named, text: &str) -> Wire {
    Wire::Edit {
        room: "general".into(),
        message,
        blocks: conversations::parse_message(text),
        base_rev: None,
        files: Vec::new(),
    }
}

fn there(id: &str) -> String {
    crate::copy_id(crate::PROGRAM, LINK, id)
}

fn by_id(chain: &MockChain, id: &str) -> MsgRow {
    let asked = conversations::Query::MessageById {
        message_id: id.into(),
    };
    match chain.query(conversations::PROGRAM, &asked).unwrap() {
        conversations::Reply::Message(Some(row)) => row,
        other => panic!("conversations holds no message {id}: {other:?}"),
    }
}

fn mentions(row: &MsgRow) -> Vec<(Principal, String)> {
    let Some(Block::Paragraph(spans)) = row.blocks.first() else {
        return Vec::new();
    };
    spans
        .iter()
        .filter_map(|span| {
            span.marks.iter().find_map(|mark| match mark {
                Mark::Mention(principal) => Some((principal.clone(), span.text.clone())),
                _ => None,
            })
        })
        .collect()
}

#[test]
fn a_foreign_user_posts_in_an_open_room_and_in_a_members_only_room_once_its_owner_seats_them() {
    let afar = chain();
    let chain = &afar.chain;
    let chief = Principal::Account(afar.chief);
    afar.from(afar.chief, &peer_post("general", "c1", "hello"))
        .unwrap();
    assert_eq!(by_id(chain, &there("c1")).author, chief);
    let council = peer_post("council", "c2", "may I?");
    let refused = afar.from(afar.chief, &council);
    assert_eq!(code_of(refused), code::UNAUTHORIZED);
    let seat = Op::SetMembership {
        channel_id: "council".into(),
        principal: chief.clone(),
        member: true,
    };
    let by_bo = chain.submit(signed(BO), crate::PROGRAM, &seat);
    assert_eq!(code_of(by_bo), code::UNAUTHORIZED);
    let by_their_own = chain.submit_acting(crate::PROGRAM, afar.chief, crate::PROGRAM, &seat);
    assert_eq!(code_of(by_their_own), code::UNAUTHORIZED);
    let over_the_link = chain.submit_acting("crosspond", afar.chief, crate::PROGRAM, &seat);
    assert_eq!(code_of(over_the_link), code::INVALID_INPUT);
    chain.submit(signed(ADA), crate::PROGRAM, &seat).unwrap();
    afar.from(afar.chief, &council).unwrap();
    assert_eq!(by_id(chain, &there("c2")).author, chief);
    let still_out = afar.from(afar.dev, &peer_post("council", "d1", "me too"));
    assert_eq!(code_of(still_out), code::UNAUTHORIZED);
    let members = Query::Members {
        channel_id: "council".into(),
        page: PageRequest::every(),
    };
    let Reply::Members(page) = chain.query(crate::PROGRAM, &members).unwrap() else {
        panic!("Members answers a page of members");
    };
    let seated: Vec<Principal> = page.items.into_iter().map(|row| row.principal).collect();
    assert_eq!(seated, [Principal::Account(1), chief]);
}

#[test]
fn a_foreign_author_edits_their_own_post_and_no_one_elses() {
    let afar = chain();
    let chain = &afar.chain;
    afar.from(afar.chief, &peer_post("general", "c1", "hello"))
        .unwrap();
    post(chain, BO, "general", "b1", "hi").unwrap();
    let theirs = || Named::There("c1".into());
    afar.from(afar.chief, &peer_edit(theirs(), "hello, edited"))
        .unwrap();
    assert_eq!(by_id(chain, &there("c1")).text, "hello, edited");
    let bos = Named::Here("b1".into());
    let others = afar.from(afar.chief, &peer_edit(bos, "mine now"));
    assert_eq!(code_of(others), code::UNAUTHORIZED);
    let namesake = afar.from(afar.dev, &peer_edit(theirs(), "mine now"));
    assert_eq!(code_of(namesake), code::UNAUTHORIZED);
    let by_bo = conversations::Op::Edit {
        resource: room("general"),
        seq: by_id(chain, &there("c1")).seq,
        blocks: conversations::parse_message("mine now"),
        base_rev: None,
    };
    let by_bo = chain.submit(signed(BO), conversations::PROGRAM, &by_bo);
    assert_eq!(code_of(by_bo), code::UNAUTHORIZED);
    assert_eq!(by_id(chain, &there("c1")).text, "hello, edited");
    assert_eq!(by_id(chain, "b1").text, "hi");
}

#[test]
fn a_number_at_a_linked_network_resolves_and_a_name_there_only_when_one_account_holds_it() {
    let afar = chain();
    let chain = &afar.chain;
    let text = "@18@there @chief@there @twin@there @nobody@there @18@pair @18@nowhere";
    post(chain, ADA, "general", "m1", text).unwrap();
    let row = by_id(chain, "m1");
    let chief = (Principal::Account(afar.chief), format!("<@{}>", afar.chief));
    assert_eq!(mentions(&row), [chief.clone(), chief.clone()]);
    assert_eq!(
        row.text,
        format!(
            "{0} {0} @twin@there @nobody@there @18@pair @18@nowhere",
            chief.1
        )
    );
    let here = "@bo@net and @1@net, not @bo@there";
    post(chain, ADA, "general", "m2", here).unwrap();
    let local = mentions(&by_id(chain, "m2"));
    assert_eq!(
        local,
        [
            (Principal::Account(2), "<@2>".to_owned()),
            (Principal::Account(1), "<@1>".to_owned())
        ]
    );
}

#[test]
fn a_typed_name_at_a_linked_network_stays_text_unless_the_room_is_linked() {
    let afar = chain();
    let chain = &afar.chain;
    let create = Op::CreateChannel {
        channel_id: "quiet".into(),
        name: "quiet".into(),
        post_policy: PostPolicy::Open,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &create).unwrap();
    let typed = [
        ("q1", "ask @chief@there"),
        ("q2", "ask @18@there"),
        ("q3", "ask @there/chief"),
    ];
    for (id, text) in typed {
        post(chain, ADA, "quiet", id, text).unwrap();
        let row = by_id(chain, id);
        assert_eq!(mentions(&row), Vec::<(Principal, String)>::new(), "{text}");
        assert_eq!(row.text, text);
    }
    post(chain, ADA, "general", "g1", "ask @chief@there").unwrap();
    assert_eq!(
        mentions(&by_id(chain, "g1")),
        [(Principal::Account(afar.chief), format!("<@{}>", afar.chief))]
    );
}

#[test]
fn a_view_and_a_program_name_a_foreign_account_by_what_its_network_is_called_here() {
    let Afar { chain, chief, .. } = chain();
    let op = ::identity::Op::Foreign {
        link: 4,
        account: 6,
        name: "Ada".into(),
    };
    let crosspond = Origin::Program("crosspond".into());
    chain.submit(crosspond, ::identity::PROGRAM, &op).unwrap();
    let asked = ::identity::Query::OfForeign {
        link: 4,
        account: 6,
    };
    let ada_afar = number(&chain, &asked);
    let accounts = vec![1, chief, ada_afar];
    let faces = ::identity::Query::Faces {
        accounts: accounts.clone(),
    };
    let ::identity::Reply::Faces(faces) = chain.query(::identity::PROGRAM, &faces).unwrap() else {
        panic!("Faces answers faces");
    };
    let faces = faces.into_iter().flatten().filter_map(|face| face.read());
    let names = conversations::view::Names::of(faces);
    let ctx = chain.host(crate::PROGRAM).query(chain.env(crate::PROGRAM));
    let called = ["Ada", "there/chief", "link 4/Ada"];
    for (number, called) in accounts.into_iter().zip(called) {
        assert_eq!(names.name(&Principal::Account(number)), Some(called));
        assert_eq!(ctx.called(number).unwrap(), called);
    }
    assert_eq!(names.afar(chief), Some((LINK, 18)));
    assert_eq!(names.afar(1), None);
    assert!(names.listed(&Principal::Account(chief)));
}
