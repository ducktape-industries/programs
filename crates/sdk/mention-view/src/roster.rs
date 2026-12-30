//! Whom a mention may name, of the accounts a screen knows: people, active agents and the users of
//! linked networks the place lets a message name, and the `<@N>` token naming one.
use std::collections::BTreeSet;

use identity_role::{AccountNumber, Category, Kind, Known, Ownership, Party, Standing};
use view::accounts::{Names, Principal};

use crate::MentionChoice;

pub fn mention_choices(
    names: &Names,
    afar: &[AccountNumber],
    reader: Option<AccountNumber>,
) -> Vec<MentionChoice> {
    let offered = names.known().filter(|known| is_offered(known, afar));
    let mut choices: Vec<MentionChoice> = offered
        .map(|known| {
            let why = reader.and_then(|reader| unanswered(known, reader));
            let home = names.home(known);
            MentionChoice {
                hint: why.map(|why| say!(answers_why, why)),
                offered: true,
                network: home.map(|home| home.name.to_owned()),
                logo: home.and_then(|home| home.logo).map(str::to_owned),
                ..choice(known.number, known.called())
            }
        })
        .collect();
    choices.sort_by_cached_key(|choice| choice.label.to_lowercase());
    choices
}

pub fn mentioned_in(names: &Names, body: &str) -> Vec<MentionChoice> {
    let tokens = body.split("<@").skip(1);
    let named = tokens.filter_map(|rest| rest.split_once('>')?.0.parse().ok());
    let named: BTreeSet<AccountNumber> = named.collect();
    let spelled = |number| {
        let handle = names.mention(&Principal::Account(number));
        choice(number, handle.trim_start_matches('@').to_owned())
    };
    named.into_iter().map(spelled).collect()
}

fn choice(number: AccountNumber, label: String) -> MentionChoice {
    MentionChoice {
        token: mention_token(&Principal::Account(number)),
        label,
        hint: None,
        picture: None,
        offered: false,
        sigil: '@',
        typed: false,
        group: None,
        network: None,
        logo: None,
    }
}

fn is_offered(known: &Known, afar: &[AccountNumber]) -> bool {
    let answers = match known.kind() {
        Some(Kind::User) => true,
        Some(Kind::Foreign { .. }) => afar.contains(&known.number),
        Some(Kind::Program {
            category, standing, ..
        }) => (category, standing) == (Category::Agent, Standing::Active),
        Some(Kind::System(_)) | None => false,
    };
    answers & !known.revoked()
}

pub fn unanswered(known: &Known, reader: AccountNumber) -> Option<&'static str> {
    let Some(Kind::Program {
        manager,
        category: Category::Agent,
        standing: Standing::Active,
        ..
    }) = known.kind()
    else {
        return None;
    };
    if manager == reader {
        return None;
    }
    match known.answers.as_ref()? {
        Ownership::Owner => Some(say!(its_manager_only)),
        Ownership::Listed(listed) if !listed.contains(&Party::Account(reader)) => {
            Some(say!(listed_people_only))
        }
        Ownership::Listed(_) | Ownership::Anyone => None,
    }
}

pub fn mention_token(principal: &Principal) -> String {
    match principal {
        Principal::Account(account) => format!("<@{account}>"),
        Principal::Root => String::new(),
    }
}

pub fn mentioned(token: &str) -> Option<u64> {
    token.strip_prefix("<@")?.strip_suffix('>')?.parse().ok()
}
