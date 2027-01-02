//! chief's first message is written beforehand and said as the team is made: no model is asked for it, and
//! what stops an answer to it is read in that room.

use super::*;

fn first_message(fake: &Fake) -> String {
    let chain = fake.chain.borrow();
    let [(at, text)] = chain.spoken.as_slice() else {
        panic!("chief speaks once: {:?}", chain.spoken);
    };
    let founders = conversations::Resource::new(chat::PROGRAM, "room", "founders");
    assert_eq!(*at, conversations::Address::of(founders));
    text.clone()
}

#[test]
fn chiefs_first_message_stands_in_founders_with_the_list_before_chief_manages_itself() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    let text = first_message(&fake);
    let list = format!("/@{}/", pages_contract::PROGRAM);
    let links = text.lines().filter(|line| line.starts_with("duck://"));
    let links: Vec<&str> = links.collect();
    assert!(
        matches!(links[..], [link] if link.contains(&list)),
        "{text}"
    );
    let asks = text.lines().last().unwrap_or_default();
    assert!(asks.contains("what you do and what you use now"), "{asks}");
    let sent = fake.sent.borrow();
    let speaks = format!("{} SpeakFor", harness::PROGRAM);
    let after = sent.iter().skip_while(|op| **op != speaks).skip(1);
    let handed = after.take_while(|op| *op == "identity SetManager");
    assert_eq!(handed.count(), super::super::team::names().len());
}

#[test]
fn a_korean_founding_posts_the_same_english_message_in_founders() {
    let english = Fake::default();
    let korean = Fake {
        language: "ko",
        ..Fake::default()
    };
    run(&english, new()).unwrap();
    run(&korean, new()).unwrap();
    assert_eq!(first_message(&korean), first_message(&english));
}

#[test]
fn a_founding_taken_up_again_leaves_no_second_message() {
    for action in [Action::Continue, Action::Retry] {
        let fake = Fake::default();
        run(&fake, new()).unwrap();
        run(&fake, resume(action)).unwrap();
        first_message(&fake);
    }
}
