//! The picker over a field the rig drives: a name being typed opens it, a pick puts the mention in
//! whole with a space after it, and the menu offers what a name's words start with.
use identity_role::{Category, Kind, Known, Ownership, Party, Profile, Standing};
use view::accounts::Names;

use crate::roster::{mention_choices, mentioned_in, unanswered};
use crate::{MentionChoice, MenuRow, matching_choices, menu_row_of, menu_rows};

fn person(label: &str) -> MentionChoice {
    MentionChoice {
        token: format!("<@{}>", label.len()),
        label: label.into(),
        hint: None,
        picture: None,
        offered: true,
        sigil: '@',
        typed: false,
        group: None,
        network: None,
        logo: None,
    }
}

#[test]
fn a_name_matches_where_any_of_its_words_starts() {
    let choices = ["Ada Lovelace", "Alan", "bo.k", "qa-mention-b"].map(person);
    let found = |partial: &str| -> Vec<String> {
        matching_choices(&choices, '@', partial)
            .into_iter()
            .map(|choice| choice.label.clone())
            .collect()
    };
    assert_eq!(found("a"), ["Ada Lovelace", "Alan"]);
    assert_eq!(found("love"), ["Ada Lovelace"]);
    assert_eq!(found("k"), ["bo.k"]);
    assert_eq!(found("mention"), ["qa-mention-b"]);
    assert!(found("x").is_empty());
    assert!(matching_choices(&choices, '#', "a").is_empty());
}

#[test]
fn a_choice_not_offered_or_waiting_for_a_letter_stays_out_of_the_menu() {
    let hidden = MentionChoice {
        offered: false,
        ..person("forge")
    };
    let typed = MentionChoice {
        typed: true,
        ..person("work")
    };
    let choices = [hidden, typed];
    assert!(matching_choices(&choices, '@', "f").is_empty());
    assert!(matching_choices(&choices, '@', "").is_empty());
    assert_eq!(matching_choices(&choices, '@', "w").len(), 1);
}

#[test]
fn a_choice_stands_for_its_token_and_a_room_for_its_link_under_any_name() {
    let room = MentionChoice {
        token: "[#general](duck://n/chat/general)".into(),
        sigil: '#',
        ..person("general")
    };
    assert!(room.stands_for("[#general](duck://n/chat/general)"));
    assert!(room.stands_for("[#old](duck://n/chat/general)"));
    assert!(!room.stands_for("[#general](duck://n/chat/other)"));
    assert_eq!(room.shown(), "#general");
    assert_eq!(person("ada").shown(), "@ada");
}

#[test]
fn a_head_opens_each_group_and_a_choice_keeps_its_row() {
    let rows = menu_rows([Some("Channels"), Some("Channels"), Some("Jobs"), None]);
    let expected = [
        MenuRow::Head(0),
        MenuRow::Choice(0),
        MenuRow::Choice(1),
        MenuRow::Head(2),
        MenuRow::Choice(2),
        MenuRow::Choice(3),
    ];
    assert_eq!(rows, expected);
    assert_eq!(menu_row_of(&rows, 2), 4);
    let ungrouped = menu_rows([None, None]);
    assert_eq!(ungrouped, [MenuRow::Choice(0), MenuRow::Choice(1)]);
}

fn account(number: u64, name: &str, kind: Kind) -> Known {
    Known::from(Profile {
        number,
        name: name.into(),
        kind,
    })
}

fn agent(manager: u64, standing: Standing) -> Kind {
    Kind::Program {
        script: None,
        manager,
        category: Category::Agent,
        standing,
    }
}

const AFAR: u64 = identity_role::FOREIGN | 1;

fn known() -> Names {
    let afar = Kind::Foreign {
        link: 1,
        account: 18,
    };
    let scout = Known {
        answers: Some(Ownership::Owner),
        ..account(2, "Scout", agent(1, Standing::Active))
    };
    let mut chief = account(AFAR, "chief", afar);
    chief.home = Some("there".into());
    Names::of([
        account(1, "ada", Kind::User),
        scout,
        account(3, "forge", Kind::System("forge".into())),
        account(4, "idle", agent(1, Standing::Suspended)),
        account(5, "gone", agent(1, Standing::Revoked)),
        chief,
    ])
}

#[test]
fn the_menu_offers_people_active_agents_and_the_linked_users_a_place_lets_be_named() {
    let names = known();
    let labels = |afar: &[u64]| -> Vec<String> {
        let choices = mention_choices(&names, afar, None);
        choices.into_iter().map(|choice| choice.label).collect()
    };
    assert_eq!(labels(&[]), ["ada", "Scout"]);
    assert_eq!(labels(&[AFAR]), ["ada", "Scout", "there/chief"]);
    let choices = mention_choices(&names, &[AFAR], Some(4));
    let of = |at: usize| (choices[at].hint.as_deref(), choices[at].network.as_deref());
    assert_eq!(of(0), (None, None));
    assert_eq!(of(1), (Some("Answers its manager only"), None));
    assert_eq!(of(2), (None, Some("there")));
}

#[test]
fn offering_whom_is_known_asks_for_nobody() {
    let mut names = Names::empty();
    names.keep([account(1, "ada", Kind::User)]);
    let wanted = names.wanted().next();
    assert_eq!(mention_choices(&names, &[], Some(4)).len(), 1);
    assert!(futures::FutureExt::now_or_never(wanted).is_none());
}

#[test]
fn a_body_is_spelled_with_whom_it_names_whoever_they_are() {
    let choices = mentioned_in(&known(), "<@5> and <@1>, <@1> again, <@nobody> <@9");
    let spelled: Vec<_> = choices
        .iter()
        .map(|choice| (choice.token.as_str(), choice.label.as_str(), choice.offered))
        .collect();
    assert_eq!(spelled, [("<@1>", "ada", false), ("<@5>", "gone", false)]);
}

#[test]
fn who_an_agent_leaves_unanswered() {
    let heard = |ownership: Option<Ownership>, reader| {
        let scout = Known {
            answers: ownership,
            ..account(2, "scout", agent(1, Standing::Active))
        };
        unanswered(&scout, reader)
    };
    let owner = Some(Ownership::Owner);
    assert_eq!(heard(owner.clone(), 1), None, "its manager");
    assert_eq!(heard(owner.clone(), 4), Some("its manager only"));
    let bo = Ownership::Listed(vec![Party::Account(4), Party::Program("forge".into())]);
    assert_eq!(heard(Some(bo.clone()), 4), None);
    assert_eq!(heard(Some(bo), 9), Some("listed people only"));
    assert_eq!(heard(Some(Ownership::Anyone), 9), None);
    assert_eq!(heard(None, 4), None, "everyone");
    for kind in [
        Kind::User,
        Kind::System("forge".into()),
        agent(1, Standing::Suspended),
    ] {
        let other = Known {
            answers: owner.clone(),
            ..account(5, "other", kind)
        };
        assert_eq!(unanswered(&other, 4), None);
    }
}
