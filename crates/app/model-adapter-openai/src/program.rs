//! What each question of the `model-adapter` trait is to OpenAI: which call asks it, and how its answer
//! reads.
use model_adapter_trait::summary::{Summing, as_a_turn};
use model_adapter_trait::usage::windows_in;
use model_adapter_trait::{
    About, Account, Adapter, Answer, Ask, Call, Heard, Method, Model, Offered, Path, Piece, Plain,
    Said, Told, Window, events, failed, json, tools,
};
use model_wire::{Block, Class, Failure, Request};
use openai_responses as wire;
use serde_json::Value;

use crate::PROGRAM;

pub struct ModelAdapterOpenai;

model_adapter_trait::program!(
    ModelAdapterOpenai,
    PROGRAM,
    "Lets the network's agents use OpenAI's models: it puts what model asks into OpenAI's own words (the Responses API) and reads the answer back, and says how a ChatGPT plan or an API key is added. It keeps nothing, holds no key and sends nothing itself: model asks it on the computer that holds the account. Add it to a network that runs model, and ChatGPT is offered in Agents under AI accounts."
);

fn get(path: Path, headers: Vec<(String, String)>) -> Said {
    Said::Call(Call {
        method: Method::Get,
        path,
        headers,
        body: Vec::new(),
        streams: false,
    })
}

fn turn(request: Request) -> Said {
    let request = tools::as_they_stand(request);
    Said::Call(Call {
        method: Method::Post,
        path: Path::OfBase(wire::RESPONSES.to_owned()),
        headers: wire::headers(&request),
        body: wire::body(&request).to_string().into_bytes(),
        streams: true,
    })
}

/// OpenAI has no record of a model that names its window: a conversation past it is refused as one.
fn unmeasured() -> Told {
    Told::Model(json(&Model {
        provider: wire::PROVIDER.to_owned(),
        window: None,
        pictures: None,
    }))
}

fn read(answer: &Answer) -> Result<Told, Failure> {
    let unread = |what: &str| Failure::new(Class::Wire, format!("OpenAI named {what}"));
    let usage = || {
        let value = serde_json::from_slice::<Value>(&answer.body);
        value.map_err(|error| {
            let why = format!("OpenAI's answer is not JSON: {error}");
            Failure::new(Class::Wire, why)
        })
    };
    let of_an_ask = !matches!(answer.ask, Ask::Turn | Ask::Summary);
    if answer.status != 200 || !of_an_ask {
        let now = answer.now / 1000;
        return Err(wire::refused(
            answer.status,
            &answer.headers,
            &answer.body,
            now,
        ));
    }
    match &answer.ask {
        Ask::Turn | Ask::Summary | Ask::Model { .. } => Ok(unmeasured()),
        Ask::Models => {
            let offered = wire::offered(&answer.body);
            let offered = offered.ok_or_else(|| unread("no list of models that reads"))?;
            Ok(Told::Models(offered.iter().map(json).collect()))
        }
        Ask::Usage => match windows_in(&usage()?, wire::USAGE_FAMILY) {
            windows if windows.is_empty() => Err(unread("no limit of this login")),
            windows => Ok(Told::Usage(windows)),
        },
        Ask::Login => {
            let usage = usage()?;
            let email = usage["email"].as_str().filter(|email| !email.is_empty());
            let email = email.ok_or_else(|| unread("no email for this login"))?;
            Ok(Told::Login(email.to_owned()))
        }
    }
}

impl Adapter for ModelAdapterOpenai {
    fn under(_program: &str) -> Option<ModelAdapterOpenai> {
        Some(ModelAdapterOpenai)
    }

    fn about(&self) -> About {
        crate::about::about()
    }

    fn write(&self, ask: Ask, account: Account, request: Request) -> Result<Said, Failure> {
        match ask {
            Ask::Turn => Ok(turn(request)),
            Ask::Summary => Ok(turn(as_a_turn(request))),
            Ask::Model { .. } => Ok(Said::Known(unmeasured())),
            Ask::Models => Ok(get(
                Path::OfBase(wire::listed()),
                wire::client_version_headers(),
            )),
            Ask::Usage | Ask::Login if account.signed_in => {
                Ok(get(Path::OfServer(wire::USAGE.to_owned()), Vec::new()))
            }
            Ask::Usage | Ask::Login => {
                let why = "only a ChatGPT login says that of itself";
                Err(Failure::new(Class::Wire, why))
            }
        }
    }

    fn hear(&self, piece: Piece) -> Heard {
        match piece.ask {
            Ask::Summary => events::heard::<Summing<wire::Fold>>(piece, wire::PROVIDER),
            _ => events::heard::<wire::Fold>(piece, wire::PROVIDER),
        }
    }

    fn read(&self, answer: Answer) -> Told {
        if wire::refuses_account(answer.status) {
            let refused = wire::refused(answer.status, &[], &answer.body, 0);
            return Told::Refused(refused.message);
        }
        read(&answer).unwrap_or_else(|failure| failed(&failure))
    }

    fn limits(&self, headers: Vec<(String, String)>) -> Vec<Window> {
        wire::limits(&headers)
    }

    fn plain(&self, block: &Block) -> Plain {
        Plain {
            words: wire::plain(block),
            answers: None,
        }
    }

    fn draws(&self, offered: Vec<Offered>, _asked: Option<String>) -> Result<String, String> {
        wire::draws(&offered)
            .ok_or_else(|| "OpenAI ranks none of its models to draw with".to_owned())
    }
}
