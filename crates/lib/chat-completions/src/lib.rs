//! An adapter for a server that speaks OpenAI's chat completions, less what is that server's own: which
//! call each question of the `model-adapter` trait is, and how its answer reads. The words are in `wire`.
pub mod wire;

use model_adapter_trait::summary::{Summing, as_a_turn};
use model_adapter_trait::{
    Answer, Ask, Call, Heard, Method, Path, Piece, Said, Told, events, failed, json, tools,
};
use model_wire::{Class, Failure, Request};
use serde_json::Value;

use crate::wire::{Fold, Wrong};

/// What such a server does in its own way.
pub trait Server {
    /// The word an account and an agent's settings name it by.
    const PROVIDER: &'static str;
    /// The server as a person knows it.
    const NAME: &'static str;
    /// The field a message holds the model's reasoning in, one it is sent and one it answers alike.
    const REASONING: &'static str;

    /// How many tokens a conversation with the model of `row` may have, by the server's list of models.
    fn window(row: &Value, rows: &[Value]) -> Option<u64>;

    /// A refusal harness can do something about, by the server's own words for it.
    fn class(wrong: &Wrong) -> Option<Class>;
}

fn turn<S: Server>(request: Request) -> Said {
    let request = tools::as_they_stand(request);
    Said::Call(Call {
        method: Method::Post,
        path: Path::OfBase(wire::COMPLETIONS.to_owned()),
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: wire::body::<S>(&request).to_string().into_bytes(),
        streams: true,
    })
}

fn listed() -> Said {
    Said::Call(Call {
        method: Method::Get,
        path: Path::OfBase(wire::LISTED.to_owned()),
        headers: Vec::new(),
        body: Vec::new(),
        streams: false,
    })
}

pub fn write<S: Server>(ask: Ask, request: Request) -> Result<Said, Failure> {
    match ask {
        Ask::Turn => Ok(turn::<S>(request)),
        Ask::Summary => Ok(turn::<S>(as_a_turn(request))),
        Ask::Model { .. } | Ask::Models => Ok(listed()),
        Ask::Usage | Ask::Login => {
            let why = "a server of one's own has no limits and is nobody's login";
            Err(Failure::new(Class::Wire, why))
        }
    }
}

pub fn hear<S: Server>(piece: Piece) -> Heard {
    match piece.ask {
        Ask::Summary => events::heard::<Summing<Fold<S>>>(piece),
        _ => events::heard::<Fold<S>>(piece),
    }
}

fn told<S: Server>(answer: &Answer) -> Result<Told, Failure> {
    if answer.status != 200 {
        return Err(wire::refused::<S>(answer.status, &answer.body));
    }
    match &answer.ask {
        Ask::Model { name } => {
            let model = wire::model::<S>(&answer.body, name)?;
            Ok(Told::Model(json(&model)))
        }
        Ask::Models => {
            let offered = wire::offered::<S>(&answer.body)?;
            Ok(Told::Models(offered.iter().map(json).collect()))
        }
        Ask::Turn | Ask::Summary | Ask::Usage | Ask::Login => {
            Err(wire::refused::<S>(answer.status, &answer.body))
        }
    }
}

pub fn read<S: Server>(answer: Answer) -> Told {
    if wire::refuses_account(answer.status) {
        return Told::Refused(wire::refused::<S>(answer.status, &answer.body).message);
    }
    told::<S>(&answer).unwrap_or_else(|failure| failed(&failure))
}
