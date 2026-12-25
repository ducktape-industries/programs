//! Two writings of one text, joined: a change of either is there once wherever it stands, and words
//! both wrote in one spot are both there.
use super::*;

fn says(text: &str) -> Passage {
    Passage {
        text: text.into(),
        tokens: Vec::new(),
    }
}

fn joined(base: &str, account: &str, here: &str) -> String {
    merged(&says(base), &says(account), &says(here)).text
}

const LIST: &str = "1. call the shop\n2. book a table\n3. ";

#[test]
fn each_devices_change_stands_in_its_own_line() {
    let account = "1. call the shop at nine\n2. book a table\n3. ";
    let here = "1. call the shop\n2. book a table\n3. buy bread";
    let both = "1. call the shop at nine\n2. book a table\n3. buy bread";
    assert_eq!(joined(LIST, account, here), both);
    assert_eq!(joined(LIST, here, account), both);
}

#[test]
fn a_change_both_made_stands_once() {
    let both = "1. call the baker\n2. book a table\n3. buy bread";
    let here = "1. call the baker\n2. book a table\n3. buy bread and milk";
    assert_eq!(joined(LIST, both, both), both);
    assert_eq!(joined(LIST, both, here), here);
    assert_eq!(joined("", both, here), here);
}

#[test]
fn a_line_taken_away_stays_away_and_one_changed_meanwhile_stays() {
    let account = "2. book a table\n3. ";
    let here = "1. call the shop\n2. book a table\n3. buy bread";
    assert_eq!(joined(LIST, account, here), "2. book a table\n3. buy bread");
    let here = "1. call the shop\n2. book two tables\n3. ";
    let account = "1. call the shop\n3. ";
    let both = joined(LIST, account, here);
    assert!(both.contains("book two tables"), "{both}");
}

#[test]
fn words_written_in_one_spot_are_both_there_the_accounts_first() {
    let both = joined("", "from the laptop", "from the phone");
    assert_eq!(both, "from the laptop\n\nfrom the phone");
    let both = joined("see the shop", "see the baker", "see the grocer");
    assert_eq!(both, "see the baker\n\ngrocer");
}

#[test]
fn a_line_begun_under_a_sentence_leaves_the_sentence_whole() {
    let under = "1. call the shop\n2. book a table\n3. \n4. rest";
    let here = "1. call the shop\n2. book a table\n3. buy bread";
    let both = "1. call the shop\n2. book a table\n3. buy bread\n4. rest";
    assert_eq!(joined(LIST, under, here), both);
    assert_eq!(joined(LIST, here, under), both);
    let both = joined("a table", "a desk", "a table\na chair");
    assert_eq!(both, "a desk\na chair");
}

#[test]
fn a_word_of_letters_beyond_ascii_is_changed_whole() {
    let both = joined("회의는 내일", "회의는 모레", "회의가 내일");
    assert_eq!(both, "회의가 모레");
    let both = joined("회의는", "회의가", "회의도");
    assert_eq!(both, "회의가\n\n회의도");
}

#[test]
fn words_that_come_back_often_are_not_doubled() {
    let base = "a b a b a b";
    let account = "a b a b a b a b";
    let here = "a b a c a b";
    let both = joined(base, account, here);
    assert_eq!(both.matches('c').count(), 1, "{both}");
    assert!(both.matches('b').count() <= 5, "{both}");
}

fn names(text: &str, named: &[(&str, &str)]) -> Passage {
    let tokens = named.iter().map(|(name, id)| {
        let start = text.find(name).expect("a name in the text") as u32;
        let end = start + name.len() as u32;
        TextToken {
            range: TextRange { start, end },
            id: (*id).into(),
        }
    });
    Passage {
        text: text.into(),
        tokens: tokens.collect(),
    }
}

#[test]
fn a_name_stays_whole_and_goes_on_naming_who_it_named() {
    let base = names("ask @ada lee now", &[("@ada lee", "<@1>")]);
    let account = names("please ask @ada lee now", &[("@ada lee", "<@1>")]);
    let here = names(
        "ask @ada lee now, and @bo",
        &[("@ada lee", "<@1>"), ("@bo", "<@2>")],
    );
    let both = names(
        "please ask @ada lee now, and @bo",
        &[("@ada lee", "<@1>"), ("@bo", "<@2>")],
    );
    assert_eq!(merged(&base, &account, &here), both);
    let another = names("ask @ada lee now", &[("@ada lee", "<@3>")]);
    let one = merged(&base, &another, &base);
    assert_eq!(one, another, "one name of two people is two names");
}
