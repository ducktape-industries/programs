//! What each question of the `model-adapter` trait is to Google: which call asks it, and how its answer
//! reads.
use gemini_generate as wire;
use model_adapter_trait::summary::{Summing, as_a_turn};
use model_adapter_trait::{
    About, Account, Adapter, Answer, Ask, Call, Heard, Method, Offered, Path, Piece, Plain, Said,
    Told, events, failed, json, tools,
};
use model_wire::{Block, Class, Failure, Request};

use crate::PROGRAM;

pub struct ModelAdapterGoogle;

model_adapter_trait::program!(
    ModelAdapterGoogle,
    PROGRAM,
    "Lets the network's agents use Google's models: it puts what model asks into the Gemini API's own words and reads the answer back, and says where a Gemini key is added. It keeps nothing, holds no key and sends nothing itself: model asks it on the computer that holds the account. Add it to a network that runs model, and Gemini is offered in Agents under AI accounts."
);

fn get(path: String) -> Said {
    Said::Call(Call {
        method: Method::Get,
        path: Path::OfBase(path),
        headers: Vec::new(),
        body: Vec::new(),
        streams: false,
    })
}

fn turn(request: Request) -> Said {
    let request = tools::as_they_stand(request);
    Said::Call(Call {
        method: Method::Post,
        path: Path::OfBase(wire::turn_path(&request.model)),
        headers: wire::headers(),
        body: wire::body(&request).to_string().into_bytes(),
        streams: true,
    })
}

fn read(answer: &Answer) -> Result<Told, Failure> {
    let read = answer.status == 200;
    match &answer.ask {
        Ask::Model { .. } if read => {
            let record = serde_json::from_slice(&answer.body).map_err(|error| {
                let why = format!("Google's answer is not JSON: {error}");
                Failure::new(Class::Wire, why)
            })?;
            Ok(Told::Model(json(&wire::model(&record))))
        }
        Ask::Models if read => {
            let offered = wire::offered(&answer.body).ok_or_else(|| {
                Failure::new(Class::Wire, "Google named no list of models that reads")
            })?;
            Ok(Told::Models(offered.iter().map(json).collect()))
        }
        _ => {
            let now = answer.now / 1000;
            Err(wire::refused(
                answer.status,
                &answer.headers,
                &answer.body,
                now,
            ))
        }
    }
}

impl Adapter for ModelAdapterGoogle {
    fn under(_program: &str) -> Option<ModelAdapterGoogle> {
        Some(ModelAdapterGoogle)
    }

    fn about(&self) -> About {
        crate::about::about()
    }

    fn write(&self, ask: Ask, _account: Account, request: Request) -> Result<Said, Failure> {
        match ask {
            Ask::Turn => Ok(turn(request)),
            Ask::Summary => Ok(turn(as_a_turn(request))),
            Ask::Model { name } => Ok(get(wire::model_path(&name))),
            Ask::Models => Ok(get(wire::LISTED.to_owned())),
            Ask::Usage | Ask::Login => {
                let why = "a Gemini key says neither whose it is nor what is left of it";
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
        if wire::refuses_account(answer.status, &answer.body) {
            let refused = wire::refused(answer.status, &[], &answer.body, 0);
            return Told::Refused(refused.message);
        }
        read(&answer).unwrap_or_else(|failure| failed(&failure))
    }

    fn plain(&self, block: &Block) -> Plain {
        Plain {
            words: wire::plain(block),
            answers: None,
        }
    }

    fn draws(&self, offered: Vec<Offered>, asked: Option<String>) -> Result<String, String> {
        let model = wire::draws(&offered, asked.as_deref());
        model.ok_or_else(|| "Google offers no model that draws".to_owned())
    }
}
