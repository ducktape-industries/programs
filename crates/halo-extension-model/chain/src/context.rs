//! The transient facts an agent receives are derived at assignment, before any response.
//! Only fixed vocabulary and numbers enter the prompt. Unknown period names stay in Status.
use super::*;

fn time(reset: u64) -> String {
    match reset {
        0 | u64::MAX => "unknown".into(),
        reset => reset.to_string(),
    }
}

pub(super) fn summary(ctx: &QueryCtx, key: &Key) -> Result<String, Error> {
    let held = kept(ctx, key)?;
    let row = status::row(ctx, key.clone(), held)?;
    let limit = match row.restricted_until {
        Some(reset) => format!("restricted until {}", time(reset)),
        None => "no active restriction recorded".into(),
    };
    let measurement = match (&row.last_check, row.account.kind) {
        (Some((_, Reading::Windows(periods))), _) if !periods.is_empty() => "measured",
        (Some(_), _) => "unavailable",
        (None, Kind::Grant) => "not measured yet",
        (None, _) => "unsupported",
    };
    let observations = row.observations;
    let mut facts = vec![format!(
        "Assigned account quota at {} (Unix ms): {}; direct check: {}",
        row.as_of, limit, measurement
    )];
    if row.checking {
        facts.push("check pending".to_owned());
    }
    if let Some(when) = observations.last_unclear_limit {
        facts.push(format!("last rate refusal of unknown scope at {when}"));
    }
    let mut other = false;
    for entry in &observations.periods {
        let window = &entry.window;
        let period = match window.name.as_str() {
            "primary_window" => "primary",
            "secondary_window" => "secondary",
            "five_hour" => "5h",
            "seven_day" => "7d",
            "seven_day_opus" => "7d Opus only",
            "seven_day_sonnet" => "7d Sonnet only",
            _ => {
                other = true;
                continue;
            }
        };
        let source = match entry.source {
            OriginOfReading::BeforeRegistrationIds => "legacy",
            OriginOfReading::Direct => "check",
            OriginOfReading::ProviderReply => "reply",
        };
        let since = match observations.since(entry.revision) {
            SinceReading::NoChange => "",
            SinceReading::Used => ", later use",
            SinceReading::Uncertain => ", possible later use",
            SinceReading::UsedAndUncertain => ", later use and possible additional use",
        };
        let dispute = if entry.disputed {
            ", conflicting observations"
        } else {
            ""
        };
        let used = window.used;
        let percent = format!("{}.{:04}%", used / 10_000, used % 10_000);
        facts.push(format!(
            "{period}: {percent} used, reset {}, {source} at {}{since}{dispute}",
            time(window.reset),
            entry.at
        ));
    }
    if other {
        facts.push("other provider-specific periods reported".into());
    }
    if observations.periods.is_empty() {
        let activity = match observations.since(0) {
            SinceReading::NoChange => "unknown usage",
            SinceReading::Used => "usage unknown after use",
            SinceReading::Uncertain => "usage unknown after possible use",
            SinceReading::UsedAndUncertain => "usage unknown after use and possible additional use",
        };
        facts.push(activity.into());
    }
    Ok(facts.join("; "))
}
