//! What each question of the `model-adapter` trait is to a llama.cpp server: which call asks it, and how
//! its answer reads.
use model_adapter_trait::summary::{Summing, as_a_turn};
use model_adapter_trait::{
    About, Account, Adapter, Answer, Ask, Call, Heard, Method, Path, Piece, Said, Told, events,
    failed, json, tools,
};
use model_wire::{Class, Failure, Request};

use crate::{PROGRAM, wire};

pub struct ModelAdapterLlamacpp;

model_adapter_trait::program!(
    ModelAdapterLlamacpp,
    PROGRAM,
    "Lets the network's agents use a model that runs on a computer of yours, by llama.cpp's server (llama-server): it puts what model asks into that server's own words and reads the answer back. It keeps nothing and sends nothing itself: model asks it on the computer that holds the account. Add it to a network that runs model; then the owner of the computer the server runs on lets model reach servers inside it (halo's loopback) and adds the server with model's op Join, by the address it answers at there, like http://127.0.0.1:8080."
);

fn turn(request: Request) -> Said {
    let request = tools::as_they_stand(request);
    Said::Call(Call {
        method: Method::Post,
        path: Path::OfBase(wire::COMPLETIONS.to_owned()),
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: wire::body(&request).to_string().into_bytes(),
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

fn read(answer: &Answer) -> Result<Told, Failure> {
    if answer.status != 200 {
        return Err(wire::refused(answer.status, &answer.body));
    }
    match &answer.ask {
        Ask::Model { name } => Ok(Told::Model(json(&wire::model(&answer.body, name)?))),
        Ask::Models => {
            let offered = wire::offered(&answer.body).ok_or_else(|| {
                Failure::new(Class::Wire, "llama.cpp named no list of models that reads")
            })?;
            Ok(Told::Models(offered.iter().map(json).collect()))
        }
        Ask::Turn | Ask::Summary | Ask::Usage | Ask::Login => {
            Err(wire::refused(answer.status, &answer.body))
        }
    }
}

impl Adapter for ModelAdapterLlamacpp {
    fn about() -> About {
        crate::about::about()
    }

    fn write(ask: Ask, _account: Account, request: Request) -> Result<Said, Failure> {
        match ask {
            Ask::Turn => Ok(turn(request)),
            Ask::Summary => Ok(turn(as_a_turn(request))),
            Ask::Model { .. } | Ask::Models => Ok(listed()),
            Ask::Usage | Ask::Login => {
                let why = "a server of one's own has no limits and is nobody's login";
                Err(Failure::new(Class::Wire, why))
            }
        }
    }

    fn hear(piece: Piece) -> Heard {
        match piece.ask {
            Ask::Summary => events::heard::<Summing<wire::Fold>>(piece),
            _ => events::heard::<wire::Fold>(piece),
        }
    }

    fn read(answer: Answer) -> Told {
        if wire::refuses_account(answer.status) {
            return Told::Refused(wire::refused(answer.status, &answer.body).message);
        }
        read(&answer).unwrap_or_else(|failure| failed(&failure))
    }
}
