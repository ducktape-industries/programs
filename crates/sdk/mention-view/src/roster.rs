//! Who a mention may name, read from chat's roster: every account of this network but a revoked
//! one and those of other networks the place lets a message name, the menu offering people, active
//! agents and those of other networks, and the `<@N>` token naming one.
use std::collections::HashSet;

use conversations_contract::view::Names;
use conversations_contract::{Category, Kind, Principal, Standing};

/// One principal a mention may name, its label without the `@`, and whether `@` offers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionChoice {
    pub label: String,
    pub principal: Principal,
    pub offered: bool,
    pub network: Option<String>,
    pub logo: Option<String>,
}

impl MentionChoice {
    pub fn menu_choice(&self) -> crate::MentionChoice {
        crate::MentionChoice {
            token: mention_token(&self.principal),
            label: self.label.clone(),
            hint: None,
            picture: None,
            offered: self.offered,
            sigil: '@',
            typed: false,
            group: None,
            network: self.network.clone(),
            logo: self.logo.clone(),
        }
    }
}

pub fn mention_choices(names: &Names, members: &[Principal]) -> Vec<MentionChoice> {
    let accounts = names.people().map(Principal::Account);
    let members = members.iter().filter(|principal| names.pickable(principal));
    let mut choices: Vec<MentionChoice> = Vec::new();
    let mut seen = HashSet::new();
    for principal in accounts.chain(members.cloned()) {
        if seen.insert(principal.clone()) {
            choices.push(MentionChoice {
                label: names.mention(&principal)[1..].to_string(),
                offered: offered(names, &principal),
                network: names.network(&principal).map(str::to_owned),
                logo: names.logo(&principal).map(str::to_owned),
                principal,
            });
        }
    }
    choices.sort_by_cached_key(|choice| choice.label.to_lowercase());
    choices
}

fn offered(names: &Names, principal: &Principal) -> bool {
    matches!(
        names.kind(principal),
        Some(
            Kind::User
                | Kind::Foreign { .. }
                | Kind::Program {
                    category: Category::Agent,
                    standing: Standing::Active,
                    ..
                }
        )
    )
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
