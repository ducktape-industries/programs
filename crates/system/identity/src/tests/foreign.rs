use ::program::implements::Called;
use ::program::{BlobId, HashKind, Roles};
use abi::open::Open;
use crosspond_trait::mock;
use identity_contract::{
    Being, Card, Crossing, FOREIGN, HomeCard, Known, Nature, Reference, RoleKey,
};
use programs_role::mock::Renamer;

use super::*;

const CROSSPOND: &str = "crosspond";

fn roles() -> Roles {
    MockHost::roles_with(abi::role::CROSSPOND, CROSSPOND)
}

fn crosspond_sending_as(sender: Option<Principal>) -> Env {
    Env {
        roles: roles(),
        ..env(Origin::Program(CROSSPOND.into()), sender, 100)
    }
}

pub(super) fn links_are_named(store: &MockHost) {
    let link = |_: Env, request: &[u8]| {
        let asked = Called::opened::<crosspond_trait::Op, crosspond_trait::Query>(request);
        let Some(crosspond_trait::Query::Link { link, .. }) = asked else {
            panic!("identity asks crosspond only what a linked network is called");
        };
        let named = ["there", "elsewhere"].get(link as usize - 1);
        let linked = named.map(|name| mock::confirmed([link as u8; 32], name, link));
        let linked = linked.map(|link| mock::linked(link, None));
        Ok(abi::encode(&crosspond_trait::Reply::Link(linked)))
    };
    let mut host = store.borrow_mut();
    host.siblings.insert(CROSSPOND.into(), Box::new(link));
}

fn as_crosspond(store: &MockHost) -> Env {
    links_are_named(store);
    let registered = from_program(store, CROSSPOND).sender;
    let itself = registered.or_else(|| Some(Principal::Account(account_of(store, CROSSPOND))));
    crosspond_sending_as(itself)
}

pub(super) fn issue(store: &MockHost, link: u64, account: u64, name: &str) -> u64 {
    let op = Op::Foreign {
        link,
        account,
        name: name.into(),
    };
    run(store, &as_crosspond(store), op).unwrap()
}

pub(super) fn asked(store: &MockHost, query: Query) -> Reply {
    let env = Env {
        roles: roles(),
        ..env(Origin::Root, None, 100)
    };
    Identity::query(&store.query(env), query).unwrap()
}

fn named(
    store: &MockHost,
    link: u64,
    name: &str,
    after: Option<u64>,
    limit: u32,
) -> (Vec<u64>, Option<u64>) {
    let query = Query::ForeignNamed {
        link,
        name: name.into(),
        after,
        limit,
    };
    match asked(store, query) {
        Reply::Numbers { numbers, next } => (numbers, next),
        other => panic!("{other:?}"),
    }
}

fn carded(store: &MockHost, link: u64, account: u64, card: HomeCard) -> u64 {
    let op = Op::ForeignCard {
        link,
        account,
        card,
    };
    run(store, &as_crosspond(store), op).unwrap()
}

fn card(name: &str, avatar: Option<BlobId>, being: Being) -> HomeCard {
    HomeCard {
        name: name.into(),
        avatar,
        updated_at: 50,
        being,
    }
}

pub(super) fn picture(store: &MockHost, body: &[u8]) -> BlobId {
    let ctx = store.exec(MockHost::env("blobs"));
    ctx.blob_put(HashKind::Sha256, "picture", body.to_vec())
        .unwrap()
}

pub(super) fn picture_on_line(store: &MockHost, number: u64) -> Option<BlobId> {
    let line = [b"picture/".as_slice(), &number.to_be_bytes()].concat();
    let state = store.borrow();
    let on_this_line =
        |((_, held_on), _): &(&(::program::ProgramId, Vec<u8>), &BlobId)| *held_on == line;
    let held = state.lines.iter().find(on_this_line);
    held.map(|(_, picture)| *picture)
}

fn being_of(store: &MockHost, number: u64) -> Option<Being> {
    match asked(store, Query::Being { number }) {
        Reply::Being(being) => being,
        other => panic!("{other:?}"),
    }
}

fn home_card_of(store: &MockHost, number: u64) -> Option<HomeCard> {
    match asked(store, Query::HomeCard { number }) {
        Reply::HomeCard(card) => card,
        other => panic!("{other:?}"),
    }
}

fn found(store: &MockHost, starts: &str) -> Vec<u64> {
    let named = Query::Named {
        starts: starts.into(),
        programs: false,
        page: PageRequest::first(20),
    };
    match asked(store, named) {
        Reply::Found(page) => {
            let faces = page.items.iter().map(|face| face.read().unwrap());
            faces.map(|face| face.number).collect()
        }
        other => panic!("{other:?}"),
    }
}

fn linked(store: &MockHost, text: &str) -> Vec<String> {
    let links = Query::LinksFound(store::found::LinksFound {
        text: text.into(),
        page: PageRequest::first(20),
    });
    match asked(store, links) {
        Reply::LinksFound(page) => {
            let links = page.items.iter().map(|link| link.read().unwrap());
            links.map(|link| link.name).collect()
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_person_of_a_linked_network_is_found_by_what_screens_call_them() {
    for store in [super::finding::founded(), memory()] {
        let here = create(&store, ALICE, "eddy");
        let there = issue(&store, 1, 18, "eddy");
        let elsewhere = issue(&store, 2, 18, "eddy");
        carded(&store, 1, 30, card("o/chat", None, Being::Program));
        assert_eq!(found(&store, "eddy"), [here, there, elsewhere]);
        assert_eq!(
            linked(&store, "eddy"),
            ["eddy", "there/eddy", "elsewhere/eddy"]
        );
        assert_eq!(found(&store, "the"), [there]);
        assert_eq!(linked(&store, "the"), ["there/eddy"]);
        assert_eq!(found(&store, "there/ed"), [there]);
        issue(&store, 1, 18, "edward");
        assert_eq!(found(&store, "there/eddy"), Vec::<u64>::new());
        assert_eq!(linked(&store, "there/ed"), ["there/edward"]);
    }
}

#[test]
fn a_linked_account_is_shown_with_its_network_so_nobody_takes_it_for_the_one_here_of_its_name() {
    let store = memory();
    let here = create(&store, ALICE, "eddy");
    let there = issue(&store, 1, 18, "eddy");
    let unnamed = issue(&store, 3, 18, "eddy");
    let are = [here, there, unnamed].map(Reference::Account).to_vec();
    let Reply::Known(known) = asked(&store, Query::Who { are }) else {
        panic!("Who answers what is known of each");
    };
    let known: Vec<Known> = (known.into_iter().flatten())
        .map(|known| known.read().unwrap())
        .collect();
    let homes: Vec<Option<&str>> = known.iter().map(|known| known.home.as_deref()).collect();
    assert_eq!(homes, [None, Some("there"), None]);
    let called: Vec<String> = known.iter().map(Known::called).collect();
    assert_eq!(called, ["eddy", "there/eddy", "link 3/eddy"]);
    let reader = Env {
        roles: roles(),
        ..env(Origin::Root, None, 100)
    };
    let paths = [here, there].map(|number| vec![number.to_string()]);
    let labels = conformance::labels::read::<Identity>(&store, reader, &paths, 2);
    let titles: Vec<Option<String>> = labels.into_iter().map(|(_, title)| title).collect();
    assert_eq!(
        titles,
        ["eddy", "there/eddy"].map(|title| Some(title.to_owned()))
    );
}

#[test]
fn only_the_crosspond_role_issues_a_foreign_account() {
    let store = memory();
    let op = Op::Foreign {
        link: 1,
        account: 18,
        name: "eddy".into(),
    };
    assert_eq!(
        refused(&store, &root(), op.clone()).code,
        code::UNAUTHORIZED
    );
    let other = Env {
        roles: roles(),
        ..env(Origin::Program("chat".into()), None, 100)
    };
    assert_eq!(refused(&store, &other, op).code, code::UNAUTHORIZED);
}

#[test]
fn a_message_crosspond_forwards_as_an_account_issues_nothing_and_writes_no_card() {
    let store = memory();
    let eddy = issue(&store, 1, 18, "eddy");
    let forwarded = crosspond_sending_as(Some(Principal::Account(eddy)));
    let rename = Op::Foreign {
        link: 1,
        account: 18,
        name: "boss".into(),
    };
    assert_eq!(refused(&store, &forwarded, rename).code, code::UNAUTHORIZED);
    let recard = Op::ForeignCard {
        link: 1,
        account: 18,
        card: card("boss", None, Being::Person),
    };
    assert_eq!(refused(&store, &forwarded, recard).code, code::UNAUTHORIZED);
    let unsent = crosspond_sending_as(None);
    let issuing = Op::Foreign {
        link: 1,
        account: 19,
        name: "sam".into(),
    };
    assert_eq!(refused(&store, &unsent, issuing).code, code::UNAUTHORIZED);
    assert_eq!(get(&store, eddy).card.name, "eddy");
    assert_eq!(being_of(&store, eddy), None);
}

#[test]
fn a_user_over_a_link_gets_one_account_from_foreign_up_and_keeps_it() {
    let store = memory();
    let eddy = issue(&store, 1, 18, "eddy");
    assert_eq!(eddy, FOREIGN | 1);
    assert_eq!(issue(&store, 1, 18, "eddy"), eddy);
    assert_eq!(issue(&store, 2, 18, "eddy"), FOREIGN | 2);
    let of = Query::OfForeign {
        link: 1,
        account: 18,
    };
    assert_eq!(asked(&store, of), Reply::Number(Some(eddy)));
    let account = get(&store, eddy);
    assert_eq!(
        account.control,
        Control::Foreign {
            link: 1,
            account: 18
        }
    );
    assert_eq!(account.card.name, "eddy");
}

#[test]
fn foreign_named_follows_the_name_the_packets_carry_a_page_at_a_time() {
    let store = memory();
    let first = issue(&store, 1, 18, "sam");
    let second = issue(&store, 1, 19, "sam");
    issue(&store, 2, 20, "sam");
    assert_eq!(named(&store, 1, "sam", None, 1), (vec![first], Some(first)));
    assert_eq!(
        named(&store, 1, "sam", Some(first), 1),
        (vec![second], None)
    );
    issue(&store, 1, 18, "samuel");
    assert_eq!(named(&store, 1, "sam", None, 8), (vec![second], None));
    assert_eq!(named(&store, 1, "samuel", None, 8), (vec![first], None));
    assert_eq!(get(&store, first).card.name, "samuel");
}

#[test]
fn only_crosspond_runs_a_foreign_account_and_its_card_is_read_only() {
    let store = memory();
    let eddy = issue(&store, 1, 18, "eddy");
    let runs = |program: &str| Query::Runs {
        program: program.into(),
        account: eddy,
    };
    assert_eq!(asked(&store, runs(CROSSPOND)), Reply::Number(Some(eddy)));
    let root = Env {
        roles: roles(),
        ..env(Origin::Root, None, 100)
    };
    let refused_run = Identity::query(&store.query(root), runs("chat")).unwrap_err();
    assert_eq!(refused_run.code, code::UNAUTHORIZED);
    let itself = crosspond_sending_as(Some(Principal::Account(eddy)));
    let rename = Op::SetName {
        account: eddy,
        name: "boss".into(),
    };
    assert_eq!(refused(&store, &itself, rename).code, code::WRONG_STATE);
    let profile = Op::SetProfile {
        account: eddy,
        avatar: None,
        bio: Some("hello".into()),
    };
    assert_eq!(refused(&store, &itself, profile).code, code::WRONG_STATE);
    let avatar = Op::SetAvatar {
        account: eddy,
        avatar: None,
    };
    assert_eq!(refused(&store, &itself, avatar).code, code::WRONG_STATE);
}

#[test]
fn a_node_reads_a_key_s_a_program_s_and_a_link_user_s_account_as_carrier_reads() {
    use abi::carrier::{self, identity};
    let store = memory();
    let alice = create(&store, ALICE, "Alice");
    let forge = account_of(&store, "forge");
    let eddy = issue(&store, 1, 18, "eddy");
    let read = |read| {
        let env = Env {
            roles: roles(),
            ..env(Origin::Root, None, 100)
        };
        Identity::read(&store.query(env), carrier::Read::Identity(read)).unwrap()
    };
    let account = |number| carrier::Answer::Identity(identity::Answer::Account(number));
    assert_eq!(
        read(identity::Read::Account(ALICE.to_vec())),
        account(Some(alice))
    );
    assert_eq!(read(identity::Read::Account(BOB.to_vec())), account(None));
    assert_eq!(
        read(identity::Read::OfProgram("forge".into())),
        account(Some(forge))
    );
    let foreign = |link| identity::Read::OfForeign { link, account: 18 };
    assert_eq!(read(foreign(1)), account(Some(eddy)));
    assert_eq!(read(foreign(3)), account(None));
}

#[test]
fn a_card_names_pictures_and_says_what_an_account_of_a_linked_network_is() {
    let store = memory();
    let face = picture(&store, b"eddy's face");
    let eddy = carded(&store, 1, 18, card("eddy", Some(face), Being::Person));
    assert_eq!(issue(&store, 1, 18, "eddy"), eddy);
    let shown = Card {
        name: "eddy".into(),
        avatar: Some(face),
        bio: None,
        updated_at: 100,
    };
    assert_eq!(get(&store, eddy).card, shown);
    assert_eq!(picture_on_line(&store, eddy), Some(face));
    assert_eq!(being_of(&store, eddy), Some(Being::Person));
    assert_eq!(named(&store, 1, "eddy", None, 8), (vec![eddy], None));
    assert_eq!(home_card_of(&store, eddy), None);
}

#[test]
fn a_card_whose_picture_this_network_cannot_read_is_refused_and_changes_nothing() {
    let store = memory();
    let eddy = issue(&store, 1, 18, "eddy");
    let face = picture(&memory(), b"eddy's face");
    let op = Op::ForeignCard {
        link: 1,
        account: 18,
        card: card("edward", Some(face), Being::Person),
    };
    assert_eq!(
        refused(&store, &as_crosspond(&store), op).code,
        code::NOT_FOUND
    );
    assert_eq!(get(&store, eddy).card.name, "eddy");
    assert_eq!(picture_on_line(&store, eddy), None);
    assert_eq!(being_of(&store, eddy), None);
}

#[test]
fn each_newer_card_replaces_the_last_and_one_with_no_picture_lets_go_of_it() {
    let store = memory();
    let first = picture(&store, b"first");
    let second = picture(&store, b"second");
    let active = Being::Agent {
        standing: Standing::Active,
    };
    let suspended = Being::Agent {
        standing: Standing::Suspended,
    };
    let scout = carded(&store, 1, 40, card("scout", Some(first), active));
    carded(&store, 1, 40, card("ranger", Some(second), suspended));
    assert_eq!(get(&store, scout).card.name, "ranger");
    assert_eq!(picture_on_line(&store, scout), Some(second));
    assert_eq!(being_of(&store, scout), Some(suspended));
    assert_eq!(named(&store, 1, "scout", None, 8), (Vec::new(), None));
    assert_eq!(named(&store, 1, "ranger", None, 8), (vec![scout], None));
    carded(&store, 1, 40, card("ranger", None, suspended));
    assert_eq!(get(&store, scout).card.avatar, None);
    assert_eq!(picture_on_line(&store, scout), None);
}

#[test]
fn an_older_home_card_changes_nothing_and_a_copy_no_card_reached_takes_its_first() {
    let store = memory();
    let eddy = issue(&store, 1, 18, "eddy");
    let dated = |name: &str, updated_at| HomeCard {
        name: name.into(),
        avatar: None,
        updated_at,
        being: Being::Person,
    };
    carded(&store, 1, 18, dated("edward", 50));
    assert_eq!(get(&store, eddy).card.name, "edward");
    assert_eq!(get(&store, eddy).card.updated_at, 100);
    carded(&store, 1, 18, dated("ed", 40));
    assert_eq!(get(&store, eddy).card.name, "edward");
    carded(&store, 1, 18, dated("ted", 60));
    assert_eq!(get(&store, eddy).card.name, "ted");
}

#[test]
fn a_name_only_packet_renames_and_keeps_the_picture_and_home_a_card_gave() {
    let store = memory();
    let face = picture(&store, b"eddy's face");
    let eddy = carded(&store, 1, 18, card("eddy", Some(face), Being::Person));
    issue(&store, 1, 18, "edward");
    let account = get(&store, eddy);
    assert_eq!(account.card.name, "edward");
    assert_eq!(account.card.avatar, Some(face));
    assert_eq!(picture_on_line(&store, eddy), Some(face));
    assert_eq!(being_of(&store, eddy), Some(Being::Person));
}

#[test]
fn an_own_account_is_a_person_or_an_agent_and_its_home_card_says_so() {
    let store = memory();
    let alice = create(&store, ALICE, "alice");
    let scout = create_agent(&store, ALICE, "scout");
    let active = Being::Agent {
        standing: Standing::Active,
    };
    assert_eq!(being_of(&store, alice), Some(Being::Person));
    assert_eq!(being_of(&store, scout), Some(active));
    let card = get(&store, scout).card;
    let home = HomeCard {
        name: card.name,
        avatar: card.avatar,
        updated_at: card.updated_at,
        being: active,
    };
    assert_eq!(home_card_of(&store, scout), Some(home));
    let eddy = issue(&store, 1, 18, "eddy");
    assert_eq!(being_of(&store, eddy), None);
    assert_eq!(being_of(&store, FOREIGN | 99), None);
}

fn crossing_of(store: &MockHost, number: u64) -> Option<Open<Crossing>> {
    match asked(store, Query::Crossing { number }) {
        Reply::Crossing(card) => card,
        other => panic!("{other:?}"),
    }
}

pub(super) fn card_sent(name: &str, avatar: Option<BlobId>, updated_at: u64) -> Open<Crossing> {
    let nature = Nature::Person.into();
    Crossing {
        name: name.into(),
        avatar,
        updated_at,
        nature,
        keys: Default::default(),
    }
    .into()
}

pub(super) fn crossed(store: &MockHost, card: &Open<Crossing>, pictured: bool) -> u64 {
    let op = Op::Crossed {
        link: 1,
        account: 40,
        card: card.clone(),
        pictured,
    };
    run(store, &as_crosspond(store), op).unwrap()
}

#[test]
fn a_computer_reads_as_one_to_whoever_asks_its_crossing_and_as_no_agent_to_an_older_reader() {
    let store = memory();
    let halo = account_of(&store, "halo");
    let as_halo = env(
        Origin::Program("halo".into()),
        Some(Principal::Account(halo)),
        100,
    );
    let claimed = Op::NodeAccount {
        key: vec![0x35; 32],
        active: true,
    };
    Identity::execute(&store.exec(as_halo), claimed).unwrap();
    let machine: Option<u64> = abi::decode(&store.take_output()).unwrap();
    let machine = machine.expect("the node's key gets an account");
    let standing = Standing::Active;
    let card = crossing_of(&store, machine).and_then(|card| card.read());
    let nature = card.and_then(|card| card.nature.read());
    assert_eq!(nature, Some(Nature::Node { standing }));
    assert_eq!(being_of(&store, machine), Some(Being::Program));
    let home = home_card_of(&store, machine).map(|home| home.being);
    assert_eq!(home, Some(Being::Program));
}

#[test]
fn a_card_from_a_newer_network_is_answered_in_its_own_bytes_and_shows_its_picture_once_held() {
    let store = memory();
    let face = picture(&store, b"a face");
    let mut bytes = abi::encode(&Crossing {
        name: "scout".into(),
        avatar: Some(face),
        updated_at: 50,
        nature: Open::carried(vec![200, 7]),
        keys: Default::default(),
    });
    bytes.extend([1, 2, 3]);
    let card = Open::carried(bytes);
    let scout = crossed(&store, &card, false);
    assert_eq!(get(&store, scout).card.name, "scout");
    assert_eq!(get(&store, scout).card.avatar, None);
    assert_eq!(crossing_of(&store, scout), Some(card.clone()));
    assert_eq!(being_of(&store, scout), None);
    assert_eq!(crossed(&store, &card, true), scout);
    assert_eq!(get(&store, scout).card.avatar, Some(face));
    assert_eq!(picture_on_line(&store, scout), Some(face));
}

#[test]
fn a_card_that_comes_again_renews_the_account_issued_here_and_makes_none() {
    let store = memory();
    let face = picture(&store, b"a face");
    let again = |account, card: &Open<Crossing>| Op::Recrossed {
        link: 1,
        account,
        card: card.clone(),
        pictured: true,
    };
    let number_of = |account| match asked(&store, Query::OfForeign { link: 1, account }) {
        Reply::Number(number) => number,
        other => panic!("{other:?}"),
    };
    let changed = card_sent("scout k", Some(face), 60);
    let as_itself = as_crosspond(&store);
    Identity::execute(&store.exec(as_itself.clone()), again(40, &changed)).unwrap();
    assert_eq!(number_of(40), None);
    let scout = crossed(&store, &card_sent("scout", None, 50), true);
    Identity::execute(&store.exec(as_itself.clone()), again(40, &changed)).unwrap();
    assert_eq!(number_of(40), Some(scout));
    assert_eq!(get(&store, scout).card.name, "scout k");
    assert_eq!(get(&store, scout).card.avatar, Some(face));
    Identity::execute(
        &store.exec(as_itself),
        again(40, &card_sent("scout", None, 50)),
    )
    .unwrap();
    assert_eq!(get(&store, scout).card.name, "scout k");
    let by_another = env(
        Origin::Program("chat".into()),
        Some(Principal::Account(scout)),
        100,
    );
    let refused = Identity::execute(&store.exec(by_another), again(40, &changed)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

fn shown(store: &MockHost, avatar: Option<BlobId>, bio: &str) -> Result<u64, ::program::Error> {
    let op = Op::SetProfile {
        account: 1,
        avatar,
        bio: Some(bio.into()),
    };
    run(store, &signed(store, ALICE), op)
}

#[test]
fn a_picture_set_alone_is_held_and_let_go_and_leaves_the_bio() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let face = picture(&store, b"alice at the pond");
    shown(&store, None, "hi").unwrap();
    let set = |avatar| {
        let op = Op::SetAvatar { account: 1, avatar };
        run(&store, &signed(&store, ALICE), op)
    };
    for avatar in [Some(face), Some(face), None] {
        set(avatar).unwrap();
        assert_eq!(picture_on_line(&store, 1), avatar);
        let card = get(&store, 1).card;
        assert_eq!((card.avatar, card.bio.as_deref()), (avatar, Some("hi")));
    }
    let unread = set(Some(BlobId::Sha256([9; 32]))).unwrap_err();
    assert_eq!(unread.code, code::NOT_FOUND);
}

#[test]
fn an_account_holds_the_picture_it_shows_and_lets_the_last_one_go() {
    let store = memory();
    create(&store, ALICE, "Alice");
    let first = picture(&store, b"alice at the pond");
    let second = picture(&store, b"alice at the sea");
    shown(&store, Some(first), "hi").unwrap();
    assert_eq!(picture_on_line(&store, 1), Some(first));
    shown(&store, Some(second), "hi").unwrap();
    assert_eq!(picture_on_line(&store, 1), Some(second));
    let nowhere = Some(BlobId::Sha256([9; 32]));
    let unread = shown(&store, nowhere, "hi").unwrap_err();
    assert_eq!(unread.code, code::NOT_FOUND);
    shown(&store, None, "hi").unwrap();
    assert_eq!(picture_on_line(&store, 1), None);
}

fn pictures_set_before_identity_held_them() -> (MockHost, BlobId, BlobId) {
    let store = memory();
    let renamer = MockHost::default();
    store.sibling::<Renamer>(MockHost::role(abi::role::PROGRAMS), &renamer);
    Renamer::execute(&renamer.exec(MockHost::env("programs")), Vec::new()).unwrap();
    create(&store, ALICE, "Alice");
    create(&store, BOB, "Bob");
    let face = picture(&store, b"alice at the pond");
    let gone = BlobId::Sha256([9; 32]);
    let kept = store.exec(MockHost::env(crate::PROGRAM));
    for (number, avatar) in [(1, face), (2, gone)] {
        let mut account = get(&store, number);
        account.card.avatar = Some(avatar);
        crate::rules::ACCOUNTS.put(&kept, &number, &account);
    }
    shown(&store, Some(face), "a bio alone").unwrap();
    assert_eq!(picture_on_line(&store, 1), None);
    (store, face, gone)
}

#[test]
fn an_upgrade_holds_the_pictures_set_before_identity_held_them() {
    let (store, face, gone) = pictures_set_before_identity_held_them();
    moves::walked(
        || store.exec(MockHost::env(crate::PROGRAM)),
        crate::upgrade::MOVES,
    );
    assert_eq!(picture_on_line(&store, 1), Some(face));
    assert_eq!(picture_on_line(&store, 2), None);
    assert_eq!(get(&store, 2).card.avatar, Some(gone));
}

const LETTERS: &str = "crosspond/letters";

fn sits_under(store: &MockHost, program: &str, account: u64) -> Option<[u8; 32]> {
    let env = Env {
        roles: MockHost::roles_and(roles(), LETTERS, "o/letters"),
        ..env(Origin::Root, None, 100)
    };
    let query = Query::AccountLeaves {
        program: program.into(),
        accounts: vec![account],
        device: Vec::new(),
    };
    match Identity::query(&store.query(env), query).unwrap() {
        Reply::AccountLeaves(leaves) => leaves[0].as_ref()?.mls_signature_key,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_foreign_account_sits_under_the_key_its_card_gave_for_the_role_the_asker_fills() {
    let store = memory();
    store.renamed("letters", "o/letters");
    let card = |updated_at, keys: &[(&str, u8)]| -> Open<Crossing> {
        let keys = keys.iter().map(|(role, seed)| RoleKey {
            role: (*role).into(),
            mls_signature_key: [*seed; 32],
        });
        Crossing {
            name: "bob".into(),
            avatar: None,
            updated_at,
            nature: Nature::Person.into(),
            keys: abi::open::Later(keys.collect()),
        }
        .into()
    };
    let without_keys = {
        let mut bytes = card(50, &[]).into_bytes();
        bytes.truncate(bytes.len() - abi::encode(&0u32).len());
        Open::carried(bytes)
    };
    let bob = crossed(&store, &without_keys, false);
    assert_eq!(get(&store, bob).card.name, "bob");
    assert_eq!(sits_under(&store, "o/letters", bob), None);
    crossed(
        &store,
        &card(60, &[(LETTERS, 7), ("crosspond/other", 8)]),
        false,
    );
    assert_eq!(sits_under(&store, "o/letters", bob), Some([7; 32]));
    assert_eq!(sits_under(&store, "letters", bob), Some([7; 32]));
    assert_eq!(sits_under(&store, "o/another", bob), None);
    crossed(&store, &card(70, &[]), false);
    assert_eq!(sits_under(&store, "o/letters", bob), None);
}
