//! Which of the keys a mailbox had of its own a device has, by what names it brings them, and the content
//! keys of a page of mail.
use std::cell::RefCell;

use encryption_contract::{Ask, DAMAGED};
use futures::FutureExt as _;

use super::*;

const MAILBOX: MailboxId = 1;

fn secret(of: u8) -> [u8; KEY] {
    [of; KEY]
}

fn last(n: u32, of: u8) -> MailboxKey {
    MailboxKey {
        n,
        public: public_of(secret(of)),
        post: 4,
        generation: 0,
        epoch: 1,
        by: 15,
    }
}

/// Encryption's code, for which a text is its own name and opens to 32 bytes of the first in it.
#[derive(Default)]
struct Plain {
    brought: RefCell<Vec<(String, [u8; KEY])>>,
    shut: bool,
}

impl Asks for Plain {
    async fn ask(&self, ask: Ask) -> Result<Vec<u8>, Error> {
        let too_old = || Err(device::Error::AppTooOld.into());
        match ask {
            _ if self.shut => too_old(),
            Ask::Decrypt { item, sealed, .. } if item.as_bytes() == &sealed.bytes[1..] => {
                Ok(vec![sealed.bytes[0]; KEY])
            }
            Ask::Decrypt { .. } => Err(Error::new(DAMAGED, "another text's name")),
            Ask::Bring { name, key, .. } => {
                self.brought.borrow_mut().push((name, key));
                Ok(Vec::new())
            }
            other => panic!("nothing here asks {other:?}"),
        }
    }
}

fn mail(id: u8, named_by: u8) -> Sealed {
    let name = email_contract::item(&[named_by; ID]);
    Sealed {
        id: [id; ID],
        key: 2,
        content: [&[id], name.as_bytes()].concat(),
        envelope: Vec::new(),
        body: Vec::new(),
        size: 0,
    }
}

fn earlier(id: u8) -> Sealed {
    Sealed {
        content: vec![0; email_contract::WRAPPED],
        ..mail(id, id)
    }
}

fn opened(keys: &Keys<Plain>, page: &[Sealed]) -> Contents {
    let contents = contents(keys, MAILBOX, page).now_or_never();
    contents.expect("nothing is waited for")
}

#[test]
fn a_device_has_all_of_a_mailboxs_own_keys_once_each_number_is_there_and_the_last_is_the_one_named()
{
    let held: Secrets = [
        (1, secret(7)),
        (2, secret(8)),
        (2, secret(9)),
        (3, secret(4)),
    ]
    .into();
    let had = had(&last(2, 9), held);
    assert_eq!(had, [(1, secret(7)), (2, secret(9))].into());
    assert!(holds_all(&had, &last(2, 9)));
    assert!(!holds_all(&had, &last(2, 8)), "another of the last number");
    let without_the_first: Secrets = [(2, secret(9))].into();
    assert!(!holds_all(&without_the_first, &last(2, 9)));
}

#[test]
fn a_key_is_named_by_its_number_and_all_of_its_public_half() {
    let name = earlier_key(2, secret(9));
    let public = Sha256::digest(public_of(secret(9)));
    assert_eq!(name, format!("key/2/{}", abi::hex(&public)));
    assert!(name.len() <= encryption_contract::NAME);
    assert_eq!(earlier_key_number(&name), Some(2));
    for other in ["mail/2/ab", "key/2", "key/two/ab"] {
        assert_eq!(earlier_key_number(other), None, "{other}");
    }
}

#[test]
fn the_older_keys_are_brought_by_their_names_with_the_last_one_at_the_end() {
    let keys = Keys(Plain::default());
    let owed: Secrets = [(2, secret(9)), (1, secret(7)), (1, secret(8))].into();
    let brought = bring(&keys, MAILBOX, &owed).now_or_never();
    assert_eq!(brought, Some(Ok(())));
    let named = |n, of| (earlier_key(n, secret(of)), secret(of));
    let brought = keys.0.brought.take();
    assert_eq!(brought, [named(1, 7), named(1, 8), named(2, 9)]);
}

#[test]
fn the_mails_of_a_page_open_each_by_itself_and_an_earlier_one_is_none_of_them() {
    let keys = Keys(Plain::default());
    let page = [mail(1, 1), mail(2, 2), mail(3, 1), earlier(4)];
    let each = [
        ([1; ID], Ok(secret(1))),
        ([2; ID], Ok(secret(2))),
        ([3; ID], Err(device::Error::Damaged)),
    ];
    assert_eq!(opened(&keys, &page), each.into());
}

#[test]
fn a_device_whose_app_is_too_old_says_so_of_each_mail() {
    let keys = Keys(Plain {
        shut: true,
        ..Plain::default()
    });
    let why = Err(device::Error::AppTooOld);
    let each = [([1; ID], why.clone()), ([2; ID], why)];
    assert_eq!(opened(&keys, &[mail(1, 1), mail(2, 2)]), each.into());
}
