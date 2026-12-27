//! Whom a mention may name, of the accounts a screen knows: people, active agents and the users of
//! linked networks the place lets a message name, and the `<@N>` token naming one.
use std::collections::BTreeSet;

use identity_contract::{AccountNumber, Category, Face, Kind, Ownership, Party, Standing};
use view::accounts::{Names, Principal};
use view::says;

use crate::MentionChoice;

pub fn mention_choices(
    names: &Names,
    afar: &[AccountNumber],
    reader: Option<AccountNumber>,
) -> Vec<MentionChoice> {
    let offered = names.known().filter(|face| is_offered(face, afar));
    let mut choices: Vec<MentionChoice> = offered
        .filter_map(|face| {
            let why = reader.and_then(|reader| unanswered(face, reader));
            let home = names.home(face);
            Some(MentionChoice {
                hint: why
                    .map(|why| says!(format!("Answers {why}"), format!("{why}에게만 답합니다"))),
                offered: true,
                network: home.map(|home| home.name.to_owned()),
                logo: home.and_then(|home| home.logo).map(str::to_owned),
                ..choice(face.number, names.called(face)?.to_owned())
            })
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

fn is_offered(face: &Face, afar: &[AccountNumber]) -> bool {
    let answers = match &face.kind {
        Kind::User => true,
        Kind::Foreign { .. } => afar.contains(&face.number),
        Kind::Program {
            category, standing, ..
        } => (category, standing) == (&Category::Agent, &Standing::Active),
        Kind::System(_) => false,
    };
    answers & !face.revoked
}

pub fn unanswered(face: &Face, reader: AccountNumber) -> Option<&'static str> {
    let Kind::Program {
        manager,
        category: Category::Agent,
        standing: Standing::Active,
        ..
    } = &face.kind
    else {
        return None;
    };
    if *manager == reader {
        return None;
    }
    match face.answers.as_ref()? {
        Ownership::Owner => Some(says!("its manager only", "관리자")),
        Ownership::Listed(listed) if !listed.contains(&Party::Account(reader)) => {
            Some(says!("listed people only", "정해진 사람"))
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
