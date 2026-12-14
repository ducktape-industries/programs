//! The device chose a model before founding. The pool alone knows when its provider can answer.

use abi::founding::{Action, Details, ModelAccount};
use model::{Addition, Availability, PROGRAM, Registration, UsageCheck};

use super::call;
use crate::port::{Port, Refused};

pub struct Selected<'a> {
    pub provider: &'a str,
    pub id: &'a str,
}

async fn availability(
    port: &impl Port,
    provider: &str,
    usage: UsageCheck,
) -> Result<Availability, Refused> {
    let ask = model::ask::Availability {
        usage,
        provider: provider.to_owned(),
    };
    call::asked(port, PROGRAM, ask).await
}

fn kind(account: &ModelAccount) -> Result<model::Kind, Refused> {
    Ok(match account.kind.as_str() {
        "none" => model::Kind::None,
        "key" => model::Kind::Key,
        "grant" => model::Kind::Grant,
        other => return Err(format!("Unknown model account kind: {other}")),
    })
}

async fn replace(port: &impl Port, node: &[u8], account: &ModelAccount) -> Result<(), Refused> {
    let op = model::Op::Add {
        node: node.to_vec(),
        name: account.name.clone(),
        base: account.base.clone(),
        kind: kind(account)?,
        sealed: account.sealed.clone(),
    };
    call::send(port, PROGRAM, &op).await.map(drop)
}

async fn register(port: &impl Port, node: &[u8], details: &Details) -> Result<String, Refused> {
    let mut accounts = Vec::new();
    let mut names = Vec::new();
    let mut refused = Vec::new();
    for account in std::iter::once(&details.account).chain(&details.others) {
        let name = format!("{} {}", account.provider, account.name);
        let kind = match kind(account) {
            Ok(kind) => kind,
            Err(why) => {
                refused.push(format!("{name}: {why}"));
                continue;
            }
        };
        names.push(name);
        accounts.push(Addition {
            name: account.name.clone(),
            base: account.base.clone(),
            kind,
            sealed: account.sealed.clone(),
            allow_failure: true,
        });
    }
    if !accounts.is_empty() {
        let op = model::Op::AddMany {
            node: node.to_vec(),
            accounts,
        };
        let results: Vec<Registration> = call::made(port, PROGRAM, &op).await?;
        if results.len() != names.len() {
            return Err("The model pool did not report a result for each login.".into());
        }
        for (name, result) in names.into_iter().zip(results) {
            if let Registration::Rejected(why) = result {
                refused.push(format!("{name}: {why}"));
            }
        }
    }
    if refused.is_empty() {
        return Ok(String::new());
    }
    Ok(format!("Not registered: {}", refused.join("; ")))
}

async fn usage(port: &impl Port, provider: &str, since: u64) -> Result<Availability, Refused> {
    call::send(port, PROGRAM, &model::Op::AskUsage).await?;
    loop {
        match availability(port, provider, UsageCheck::After(since)).await? {
            Availability::NeedsUsage { after } => call::written(port, PROGRAM, after).await?,
            status => return Ok(status),
        };
    }
}

pub async fn prepare(
    port: &impl Port,
    node: &[u8],
    details: &Details,
    action: &Action,
) -> Result<String, Refused> {
    let provider = &details.account.provider;
    match action {
        Action::AddModel(account) => {
            if account.provider != *provider {
                return Err(format!(
                    "Choose a {provider} account for {}.",
                    details.model
                ));
            }
            replace(port, node, account).await?;
            Ok(String::new())
        }
        Action::Continue => register(port, node, details).await,
        Action::Retry => match availability(port, provider, UsageCheck::Known).await? {
            Availability::Missing => register(port, node, details).await,
            _ => Ok(String::new()),
        },
    }
}

pub async fn team_model<'a>(
    port: &impl Port,
    details: &'a Details,
    action: &Action,
) -> Result<Selected<'a>, Refused> {
    let provider = &details.account.provider;
    let known = availability(port, provider, UsageCheck::Known).await?;
    let mut status = match (known, action) {
        (Availability::Unavailable(_) | Availability::Limited { .. }, Action::Retry) => {
            availability(port, provider, UsageCheck::Refresh).await?
        }
        (status, _) => status,
    };
    loop {
        status = match status {
            Availability::Available(_) => {
                return Ok(Selected {
                    provider,
                    id: &details.model,
                });
            }
            Availability::Waiting { after } => {
                call::written(port, PROGRAM, after).await?;
                availability(port, provider, UsageCheck::Known).await?
            }
            Availability::NeedsUsage { after } => usage(port, provider, after).await?,
            Availability::Limited { until: Some(reset) } => {
                let reset = i64::try_from(reset)
                    .ok()
                    .and_then(chrono::DateTime::from_timestamp_millis);
                let Some(reset) = reset else {
                    return Err(format!(
                        "All {provider} accounts are limited. The reset time is unavailable."
                    ));
                };
                return Err(format!(
                    "All {provider} accounts are limited until {reset}."
                ));
            }
            Availability::Limited { until: None } => {
                return Err(format!(
                    "All {provider} accounts are limited. The provider gave no reset time."
                ));
            }
            Availability::Unavailable(why) => return Err(why),
            Availability::Missing => return Err(format!("No {provider} account was added.")),
        };
    }
}
