//! Which login an account is, asked of the node that holds it over model's login lane: a one-time
//! key drawn here, the ask signed by this device's key, the answer opened here and kept nowhere.
//! The node answers only the account that added the registration, so nobody else is told.
use model_contract::login::{Answer, PURPOSE, Request, opened, signed};
use view::methods::{CallLane, HostRandom, KeySign, LaneCall, Signing};
use view::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Shown {
    Asking,
    Named(String),
    Unnamed(String),
    Failed(String),
}

pub(crate) struct Asked {
    pub node: Vec<u8>,
    pub lane: String,
    pub account: model_contract::Registered,
    pub me: u64,
    pub signer: Vec<u8>,
}

pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let pairs = (0..text.len()).step_by(2);
    pairs
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

fn said(error: Error) -> String {
    design::sentence(&error)
}

async fn named(host: &Host, asked: &Asked) -> Result<Shown, String> {
    let drawn = host.ask::<HostRandom>(32).await.map_err(said)?;
    let secret: [u8; 32] = drawn
        .try_into()
        .map_err(|_| "the app drew no one-time key".to_owned())?;
    let to = seal::device_public(&secret);
    let signing = Signing {
        purpose: PURPOSE.into(),
        message: signed(&asked.node, &asked.account, &to),
    };
    let signature = host.ask::<KeySign>(signing).await.map_err(said)?;
    let request = Request {
        account: asked.account.clone(),
        to,
        key: asked.signer.clone(),
        signature,
    };
    let body = borsh::to_vec(&request).map_err(|_| "the ask could not be written".to_owned())?;
    let call = LaneCall {
        node: asked.node.clone(),
        lane: asked.lane.clone(),
        meta: Vec::new(),
        body,
    };
    let answer = host.ask::<CallLane>(call).await.map_err(said)?;
    let answer: Answer = borsh::from_slice(&answer)
        .map_err(|_| "its node answered something that is not a login's name".to_owned())?;
    Ok(match answer {
        Answer::Named(sealed) => Shown::Named(opened(&secret, &asked.account, asked.me, &sealed)?),
        Answer::Unnamed(why) => Shown::Unnamed(why),
        Answer::Failed(why) => Shown::Failed(why),
    })
}

pub(crate) async fn shown(host: Host, asked: Asked) -> Shown {
    match named(&host, &asked).await {
        Ok(shown) => shown,
        Err(why) => Shown::Failed(why),
    }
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
