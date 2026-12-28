//! What links_found answers of messages: each the reader reads, by its link here, from the word found
//! on, beside where it was said and by whom, with whom it mentions by name.
use super::*;

fn talk() -> Talk {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.store.identity(identity_contract::mock::Roster {
        keys: (1u64..=7).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    });
    let dm = talk.open_dm(1, 2);
    talk.ok(&ADA, post(&dm, "private", "the launch is a secret", None));
    let long = "Good morning all, before the call:\n\nthe Launch waits for <@2>";
    talk.ok(&ADA, post(GENERAL, "public", long, None));
    talk.ok(&BO, post(GENERAL, "later", "launch", None));
    talk
}

fn links(talk: &Talk, who: &Principal, text: &str, limit: u64) -> Vec<[String; 3]> {
    let mut links = Vec::new();
    let mut after = None;
    loop {
        let asked = Query::LinksFound(::store::found::LinksFound {
            text: text.into(),
            page: PageRequest::resume(after, limit),
        });
        let ctx = talk.store.query(talk.env(signer(who), None));
        let Reply::LinksFound(page) = crate::Conversations::query(&ctx, asked).unwrap() else {
            panic!("LinksFound answers links");
        };
        let found = page.items.iter().map(|link| link.read().unwrap());
        links.extend(found.map(|link| [link.address, link.name, link.beside]));
        after = page.next;
        if after.is_none() {
            return links;
        }
    }
}

fn address(id: &str, seq: &str) -> String {
    ducklink::path(crate::PROGRAM, &[ROOMS, KIND, id, seq]).unwrap()
}

#[test]
fn a_message_is_found_from_its_word_on_beside_where_it_was_said_and_by_whom() {
    let talk = talk();
    let public = [
        [
            address(GENERAL, "2"),
            "launch".into(),
            "Room general · user2".into(),
        ],
        [
            address(GENERAL, "1"),
            "…Launch waits for @user2".into(),
            "Room general · user1".into(),
        ],
    ];
    for limit in [1, 20] {
        assert_eq!(links(&talk, &CY, "launch", limit), public);
        let read_by_its_peer = links(&talk, &BO, "launch secret", limit);
        assert_eq!(read_by_its_peer.len(), 1);
        assert_eq!(read_by_its_peer[0][0], address("dm-1-2", "1"));
        assert!(links(&talk, &CY, "secret", limit).is_empty());
    }
    assert!(links(&talk, &CY, "->", 20).is_empty());
}
