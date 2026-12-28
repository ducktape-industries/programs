//! What this network calls each network it is linked with, so that nobody of a linked network reads
//! as somebody of this one or of another.
use super::*;

const OURS: &str = "net";

fn network(begins: &[u8], rest: u8) -> NetworkId {
    let mut id = [rest; 32];
    id[..begins.len()].copy_from_slice(begins);
    id
}

fn linked(chain: &MockChain, network: NetworkId, name: &str) -> LinkId {
    let op = open_op(network, name, EPOCH_LENGTH, seat_keys(&[1]), None);
    abi::decode(&vote(chain, &op).unwrap()).unwrap()
}

fn called(chain: &MockChain, link: LinkId) -> Option<String> {
    ask(chain, &Query::Called { link }, |reply| match reply {
        Reply::Called(called) => Some(called),
        _ => None,
    })
}

fn linked_as(chain: &MockChain, called: &str) -> Vec<LinkId> {
    let asked = Query::LinkedAs {
        called: called.into(),
        after: None,
        limit: None,
    };
    ask(chain, &asked, |reply| match reply {
        Reply::Linked { links, .. } => Some(links),
        _ => None,
    })
}

#[test]
fn a_network_named_like_this_one_is_called_by_its_name_and_the_first_digits_of_its_id() {
    let chain = chain();
    assert_eq!(chain.env(PROGRAM).chain_id, OURS.as_bytes());
    let namesake = linked(&chain, THERE, OURS);
    assert_eq!(called(&chain, namesake).as_deref(), Some("net-22222222"));
    assert_eq!(linked_as(&chain, "net-22222222"), [namesake]);
    assert!(linked_as(&chain, OURS).is_empty());
    let begins_as_ours = linked(&chain, network(&[0x11; 4], 0x99), OURS);
    let longer = called(&chain, begins_as_ours);
    assert_eq!(longer.as_deref(), Some("net-1111111199"));
}

#[test]
fn a_network_keeps_what_it_is_called_when_another_of_its_name_is_linked_or_it_is_closed() {
    let chain = chain();
    let first = linked(&chain, THERE, "harbor");
    let second = linked(&chain, ELSEWHERE, "harbor");
    let begins_as_second = linked(&chain, network(&[0x33; 4], 0x99), "harbor");
    let again = linked(&chain, THERE, "harbor");
    vote(&chain, &Op::Close { link: first }).unwrap();
    for (link, name) in [
        (first, "harbor"),
        (second, "harbor-33333333"),
        (begins_as_second, "harbor-3333333399"),
        (again, "harbor"),
    ] {
        assert_eq!(called(&chain, link).as_deref(), Some(name));
    }
    assert_eq!(linked_as(&chain, "harbor"), [first, again]);
    assert_eq!(linked_as(&chain, "harbor-33333333"), [second]);
}

#[test]
fn a_name_that_ends_like_an_id_is_never_said_alone() {
    let chain = chain();
    let posing = linked(&chain, ELSEWHERE, "harbor-22222222");
    let first = linked(&chain, network(&[], 0x44), "harbor");
    let meant = linked(&chain, THERE, "harbor");
    let of = |link| called(&chain, link);
    assert_eq!(of(posing).as_deref(), Some("harbor-22222222-33333333"));
    assert_eq!(of(first).as_deref(), Some("harbor"));
    assert_eq!(of(meant).as_deref(), Some("harbor-22222222"));
}

#[test]
fn a_name_no_link_begins_with_and_a_handle_no_link_has_call_nobody() {
    let chain = chain();
    for name in ["Net", "net/ada", "net\u{200b}", "ada (account 15)", ""] {
        let link = linked(&chain, network(&[], 0x55), name);
        assert_eq!(called(&chain, link), None, "{name:?}");
        assert!(linked_as(&chain, name).is_empty(), "{name:?}");
    }
    assert_eq!(called(&chain, 99), None);
}

#[test]
fn links_older_than_the_names_get_theirs_in_the_order_they_were_opened() {
    use crate::state::{BY_CALLED, CALLED_HERE, CALLED_WHOLE};
    let chain = chain();
    let first = linked(&chain, THERE, "harbor");
    let second = linked(&chain, ELSEWHERE, "harbor");
    let host = chain.host(PROGRAM);
    host.attempt(|| {
        let ctx = host.exec(chain.env(PROGRAM));
        for table in [CALLED_HERE.table(), BY_CALLED.table(), CALLED_WHOLE.table()] {
            for row in ctx.scan(::program::Range::prefix(table.name)) {
                ctx.delete(row.key);
            }
        }
        Ok::<(), Error>(())
    })
    .unwrap();
    let opened_meanwhile = linked(&chain, network(&[], 0x44), "harbor");
    assert_eq!(called(&chain, opened_meanwhile), None);
    moves::walked(|| host.exec(chain.env(PROGRAM)), crate::upgrade::MOVES);
    for (link, name) in [
        (first, "harbor"),
        (second, "harbor-33333333"),
        (opened_meanwhile, "harbor-44444444"),
    ] {
        assert_eq!(called(&chain, link).as_deref(), Some(name));
    }
}
