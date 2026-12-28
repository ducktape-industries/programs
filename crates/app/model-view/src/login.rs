//! Which login an account is, asked with a one-time key drawn here: model's AskLogin carries it to the
//! node that holds the account, which seals the provider's answer to it, and only this device opens that.
use delivery::{KEY, Pending};
use model_contract::login::Named;
use model_contract::{Contract, Op, PROGRAM, Registered};
use view::methods::{HostRandom, Submit};
use view::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shown {
    Asking,
    Named(String),
    Unnamed(String),
    Failed(String),
}

fn said(error: Error) -> String {
    design::sentence(&error)
}

async fn answered(
    host: &Host,
    account: &Registered,
    to: [u8; KEY],
) -> Result<Option<Named>, Error> {
    let asked = model_contract::ask::Login {
        provider: account.provider.clone(),
        name: account.name.clone(),
    };
    let asked = host.query(asked).await?;
    let ours = asked.filter(|asked| asked.to == to);
    let gone = "it was asked again elsewhere, or the account was added anew";
    let ours = ours.ok_or_else(|| Error::new(program::code::NOT_FOUND, gone))?;
    Ok(ours.named)
}

async fn named(host: &Host, account: &Registered) -> Result<Shown, String> {
    let drawn = host.ask::<HostRandom>(KEY as u32).await.map_err(said)?;
    let seed = (drawn.try_into()).map_err(|_| "the app drew no one-time key".to_owned())?;
    let pending = Pending::from_seed(seed);
    let to = pending.recipient();
    let ask = Op::AskLogin {
        account: account.clone(),
        to,
    };
    let sent = host.ask::<Submit<Contract>>(ask).await;
    if let Some(problem) = design::ended(&host.ended(PROGRAM, sent).await) {
        return Err(problem);
    }
    let answer = host.landed_by(PROGRAM, u64::MAX, async || {
        answered(host, account, to).await
    });
    match answer.await.map_err(said)? {
        Some(Named::Sealed(file)) => {
            let opened = pending
                .accept(&file)
                .map_err(|refused| refused.to_string())?;
            let email = String::from_utf8(opened);
            let email =
                email.map_err(|_| "its node sealed something that is no email".to_owned())?;
            Ok(Shown::Named(email))
        }
        Some(Named::Unnamed(why)) => Ok(Shown::Unnamed(why)),
        None => Err("its node has not answered".to_owned()),
    }
}

pub(crate) async fn shown(host: Host, account: Registered) -> Shown {
    named(&host, &account).await.unwrap_or_else(Shown::Failed)
}

pub(crate) fn words(shown: &Shown) -> String {
    match shown {
        Shown::Asking => ASKING.to_owned(),
        Shown::Named(login) => format!("{login} · only you see this"),
        Shown::Unnamed(_) => "Its provider didn't say which login this is.".to_owned(),
        Shown::Failed(why) => format!("Couldn't ask which login this is: {why}"),
    }
}

pub(crate) const ASKING: &str = "Asking its node which login this is";
