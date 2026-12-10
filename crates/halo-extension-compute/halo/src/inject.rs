//! A run's secrets: each `inject` of its body (an env variable's name to a secret's chain path)
//! taken from secrets' vault for this node into the run's env, or the run left assigned while its
//! ask waits on chain, and its asks closed once it ends.
use compute::{Call, Run};
use program::{Ctx, Error};
use secrets::AccountNumber;
use secrets::lane::{Asked, Taken, take};
use serde_json::Value;

pub(crate) const ASKS_FOLLOWED: u32 = halo_queue::PLACEMENTS_FOLLOWED + 1;

pub(crate) type Secret = (AccountNumber, String);

pub(crate) enum Injected {
    Ready,
    Waiting,
    Failed(String),
}

fn run_of(program: &str, id: u64) -> Option<String> {
    ducklink::path(program, &["run", &id.to_string()])
}

pub(crate) fn call_of(program: &str, at: &str) -> Option<u64> {
    let runs = ducklink::path(program, &["run"])?;
    ducklink::number(at.strip_prefix(&runs)?.strip_prefix('/')?)
}

fn named(workload: &Value) -> Result<Vec<(String, Secret)>, String> {
    let Some(inject) = workload.get("inject") else {
        return Ok(Vec::new());
    };
    let names = (inject.as_object())
        .ok_or("a run's inject names each env variable's secret by its chain path")?;
    names
        .iter()
        .map(|(env, path)| {
            let secret = (path.as_str().and_then(secrets::secret_of))
                .ok_or_else(|| format!("{path} is not a secret's chain path"))?;
            Ok((env.clone(), secret))
        })
        .collect()
}

pub(crate) fn secrets_of(call: &Call) -> Vec<Secret> {
    let Ok(run) = abi::decode::<Run>(&call.ask) else {
        return Vec::new();
    };
    let Ok(body) = serde_json::from_slice::<Value>(&run.body) else {
        return Vec::new();
    };
    let named = named(&body).unwrap_or_default().into_iter();
    named.map(|(_, secret)| secret).collect()
}

pub(crate) async fn injected(
    ctx: &Ctx,
    node: &[u8],
    id: u64,
    account: AccountNumber,
    workload: &mut Value,
) -> Result<Injected, Error> {
    let named = match named(workload) {
        Ok(named) => named,
        Err(why) => return Ok(Injected::Failed(why)),
    };
    if let Some(object) = workload.as_object_mut() {
        object.remove("inject");
    }
    if named.is_empty() {
        return Ok(Injected::Ready);
    }
    let (Some(at), Some(dest)) = (
        run_of(&ctx.env().program, id),
        ducklink::path(&ctx.env().program, &[]),
    ) else {
        return Ok(Injected::Failed(format!("run {id} has no chain path")));
    };
    if !workload["env"].is_object() {
        workload["env"] = Value::Object(Default::default());
    }
    let mut waiting = false;
    for (env, (owner, name)) in named {
        let asked = Asked {
            owner,
            name: name.clone(),
            at: at.clone(),
            account,
            dest: dest.clone(),
            pin: None,
            height: ctx.env().height,
        };
        match take(ctx, node, asked).await? {
            Taken::Value(value) => match String::from_utf8(value) {
                Ok(value) => workload["env"][env] = Value::String(value),
                Err(_) => {
                    return Ok(Injected::Failed(format!(
                        "{owner}/{name} is not text, so it cannot be an env variable"
                    )));
                }
            },
            Taken::Waiting => waiting = true,
            Taken::Refused(why) => return Ok(Injected::Failed(why)),
        }
    }
    match waiting {
        true => Ok(Injected::Waiting),
        false => Ok(Injected::Ready),
    }
}

pub(crate) async fn closed(
    ctx: &Ctx,
    node: &[u8],
    id: u64,
    secrets: &[Secret],
) -> Result<(), Error> {
    match (secrets.is_empty(), run_of(&ctx.env().program, id)) {
        (false, Some(at)) => secrets::lane::close(ctx, node, &at, secrets).await,
        _ => Ok(()),
    }
}
