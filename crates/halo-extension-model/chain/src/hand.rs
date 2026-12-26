//! Work handed to an account of its owner's: assigned at once to the first unlimited one, on the node
//! that holds it, and refused with why where none can take it. It waits in no queue and is done by no
//! second account, since each run spends its owner's limits. Its row stands while the work goes on, and
//! the node stops work whose row is gone.
use super::*;
use contract::handed::Work;

pub const WORKS: Map<u64, Work> = Map::new("work/");
pub(super) const LOST: &str = "the node that holds the account stopped while the work went on: hand it over again if it is still wanted";

fn none_free(owner: u64, pool: Destinations) -> Error {
    let name = handed::PROVIDER_NAME;
    if !pool.registered {
        return not_found(format!(
            "account {owner} has no {name} account to hand work to: its person adds one on the app's Models screen"
        ));
    }
    let why = match (pool.soonest, pool.unavailable) {
        (Some((u64::MAX, _)), _) => "it is limited, and until when is not known".to_owned(),
        (Some((until, _)), _) => {
            format!("it is limited until {until} (unix milliseconds)")
        }
        (None, _) if pool.waiting => "its node is checking it".to_owned(),
        (None, Some(why)) => why,
        (None, None) => "no node holds it".to_owned(),
    };
    wrong_state(format!("account {owner}'s {name} takes no work now: {why}"))
}

pub(super) async fn over(
    ctx: &Ctx,
    owner: u64,
    work: Work,
    delivery: Delivery,
) -> Result<(), Error> {
    work.checked().map_err(invalid)?;
    if !delivery.whole() {
        return Err(invalid("handed work is answered whole: it sends no events"));
    }
    let pool = destinations(ctx, handed::PROVIDER, Purpose::Hand(owner), None)?;
    let Some(destination) = pool.unlimited.first().cloned() else {
        return Err(none_free(owner, pool));
    };
    let ask = Ask {
        account: String::new(),
        provider: handed::PROVIDER.to_owned(),
        head: Head {
            method: abi::role::halo::http::Method::Post,
            target: handed::TARGET.to_owned(),
            headers: Vec::new(),
        },
        body: Vec::new(),
    };
    let queued = halo_queue::Queue {
        ask: abi::encode(&ask),
        delivery,
        wait: None,
        unclaimed: None,
    };
    let id = halo_queue::queue(ctx, queued, |id| Op::Expire { id }).await?;
    WORKS.put(ctx, &id, &work);
    assigned(ctx, id, ask, destination).await
}
