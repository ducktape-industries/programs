//! What a person who manages an agent is told of it as a notice: that it dropped a direct message to
//! it from someone it doesn't answer. The words travel in the report, so the notice keeps no row here.
use ::program::{Error, ExecCtx, invalid};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use notifications_trait::{Noted, Report, Strength};
use notifier_trait::{Actor, Change, Drawn, Object, Reason, Words};

const DROPPED: &str = "dropped";
const REASON: &str = "dropped";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Told {
    pub title: String,
    pub body: String,
    pub link: Option<String>,
}

pub(crate) fn tell(
    ctx: &ExecCtx,
    manager: AccountNumber,
    id: &str,
    by: Option<AccountNumber>,
    told: &Told,
) -> Result<(), Error> {
    let actor = match by {
        Some(by) => Actor::Account(by),
        None => Actor::System,
    };
    let relation = Noted {
        recipient: manager,
        reason: Reason::Defined(REASON.to_owned()),
        detail: abi::encode(told),
        strength: Some(Strength::Alert),
    };
    let report = Report {
        object: Object::new(DROPPED, id.replace('/', "."))?,
        actor,
        relations: vec![relation],
    };
    notifications_trait::report(ctx, vec![report]);
    Ok(())
}

pub(crate) fn words(change: &Change) -> Result<Option<Drawn>, Error> {
    let of_its_own = change.reason == Reason::Defined(REASON.to_owned());
    if !of_its_own {
        return Ok(None);
    }
    let told: Told = abi::decode(&change.detail)
        .map_err(|_| invalid("a dropped message's notice carries its words"))?;
    Ok(Some(Drawn::from(Words {
        title: told.title,
        body: told.body,
        link: told.link,
        filed: None,
        leave: None,
        waits: false,
    })))
}
