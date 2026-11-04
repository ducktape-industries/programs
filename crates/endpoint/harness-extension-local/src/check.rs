//! The check each call passes before anything runs: harness made the request, and the account it
//! was sent as is one of the agents the service's settings name, still an active agent their
//! manager manages. The folder, manager and agents are the operator's, kept in the settings.
use abi::role::egress::http::Head;
use abi::role::egress::{Query, Reply, RequestRow};
use abi::role::identity::{self, Category, Kind, Standing};
use program::Ctx;
use serde::Deserialize;

use crate::answer::Refused;
use crate::hosted;

pub(crate) const HARNESS: &str = "harness";
pub(crate) const EVERY: &str = "every";

/// Whom the operator's settings for this service on this computer work for.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Settings {
    pub(crate) manager: u64,
    pub(crate) agents: Vec<u64>,
}

/// A call that passed, and how often it beats.
pub(crate) struct Checked {
    pub(crate) every: Option<u64>,
}

fn forbidden(error: String) -> Refused {
    Refused::new(403, error)
}

fn unavailable(error: String) -> Refused {
    Refused::new(503, error)
}

pub(crate) fn every(head: &Head) -> Result<Option<u64>, Refused> {
    let asked = head
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(EVERY));
    let Some((_, value)) = asked else {
        return Ok(None);
    };
    let seconds = value.parse::<u64>().ok().filter(|every| *every > 0);
    seconds.map(Some).ok_or_else(|| {
        Refused::new(
            400,
            format!("{EVERY} is {value:?}, not a whole number of seconds from 1"),
        )
    })
}

pub(crate) fn settings_of(service: &str, kept: Option<Vec<u8>>) -> Result<Settings, Refused> {
    let Some(text) = kept.filter(|text| !text.is_empty()) else {
        return Err(unavailable(format!(
            "{service} has no settings on this computer"
        )));
    };
    serde_json::from_slice(&text)
        .map_err(|error| unavailable(format!("{service}'s settings do not read: {error}")))
}

pub(crate) fn admits(settings: &Settings, sender: u64, kind: Option<&Kind>) -> bool {
    let named = settings.agents.contains(&sender);
    let managed = matches!(
        kind,
        Some(Kind::Program {
            manager,
            category: Category::Agent,
            standing: Standing::Active,
            ..
        }) if *manager == settings.manager
    );
    named & managed
}

fn admitted(ctx: &Ctx, id: u64, settings: &Settings) -> Result<(), Refused> {
    let sender = match hosted::queried(ctx, abi::role::EGRESS, &Query::Sender { id })? {
        Reply::Sender(Some(sender)) => sender,
        Reply::Sender(None) => {
            return Err(unavailable(format!(
                "egress names no sender for request {id}, so this computer can't tell who sent it"
            )));
        }
        _ => {
            return Err(unavailable(
                "egress answered a sender with something else".to_owned(),
            ));
        }
    };
    let asked = identity::Query::Profile(sender);
    let kind = match hosted::queried(ctx, abi::role::IDENTITY, &asked)? {
        identity::Reply::Profile(profile) => profile.map(|profile| profile.kind),
        _ => {
            return Err(unavailable(
                "identity answered a profile with something else".to_owned(),
            ));
        }
    };
    if admits(settings, sender, kind.as_ref()) {
        return Ok(());
    }
    let agents: Vec<String> = settings.agents.iter().map(u64::to_string).collect();
    let agents = match agents.is_empty() {
        true => "none".to_owned(),
        false => agents.join(", "),
    };
    Err(forbidden(format!(
        "request {id} was sent by account {sender}; this computer works for the active agents account {} manages and named: {agents}",
        settings.manager
    )))
}

pub(crate) async fn checked(
    ctx: &Ctx,
    row: &RequestRow,
    service: &str,
    head: &Head,
) -> Result<Checked, Refused> {
    let id = row.id;
    let from_harness = row.requester == HARNESS;
    if !from_harness {
        return Err(forbidden(format!(
            "request {id} was made by program {}, not {HARNESS}",
            row.requester
        )));
    }
    let every = every(head)?;
    let settings = settings_of(service, hosted::settings(ctx).await?)?;
    admitted(ctx, id, &settings)?;
    Ok(Checked { every })
}
