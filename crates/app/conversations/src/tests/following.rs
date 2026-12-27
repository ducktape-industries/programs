//! The conversations an account follows (`Following`): each its program seated it in and each it chose
//! to hear, until it is let go of one, under the name its program goes by now.
use super::*;

fn following(chat: &Talk, account: u64) -> Vec<Resource> {
    let asked = Query::Following {
        account,
        page: PageRequest::every(),
    };
    match chat.ask(asked) {
        Reply::Following(page) => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_seat_lists_its_room_for_its_account_alone_until_it_is_taken_back() {
    let mut chat = Talk::with_room(Posting::Asked);
    chat.open_room("random", Posting::Asked);
    assert!(following(&chat, 2).is_empty());
    chat.seat("general", &BO, true);
    chat.seat("random", &BO, true);
    assert_eq!(following(&chat, 2), [room("general"), room("random")]);
    assert!(following(&chat, 3).is_empty());
    chat.seat("general", &BO, false);
    assert_eq!(following(&chat, 2), [room("random")]);
}

#[test]
fn a_page_of_what_an_account_follows_goes_on_after_the_one_before() {
    let mut chat = Talk::with_room(Posting::Asked);
    chat.open_room("random", Posting::Asked);
    chat.seat("general", &BO, true);
    chat.seat("random", &BO, true);
    let page = |after| {
        let page = PageRequest {
            after,
            limit: Some(1),
        };
        match chat.ask(Query::Following { account: 2, page }) {
            Reply::Following(page) => page,
            other => panic!("{other:?}"),
        }
    };
    let first = page(None);
    assert_eq!(first.items, [room("general")]);
    let last = page(first.next);
    assert_eq!(last.items, [room("random")]);
    assert!(last.next.is_none());
}
