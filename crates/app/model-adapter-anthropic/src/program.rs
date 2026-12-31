//! What each question of the `model-adapter` trait is to Anthropic: which call asks it, and how its
//! answer reads.
use anthropic_messages as wire;
use model_adapter_trait::{
    About, Account, Adapter, Answer, Ask, Call, Heard, Method, Path, Piece, Plain, Said, Told,
    Window, events, failed, json,
};
use model_wire::{Block, Class, Failure, Request};
use serde_json::Value;

use crate::PROGRAM;

pub struct ModelAdapterAnthropic;

model_adapter_trait::program!(
    ModelAdapterAnthropic,
    PROGRAM,
    "Lets the network's agents use Anthropic's models: it puts what model asks into Anthropic's own words (the Messages API) and reads the answer back, and says how a Claude plan or an API key is added. It keeps nothing, holds no key and sends nothing itself: model asks it on the computer that holds the account. Add it to a network that runs model, and Claude is offered in Agents under AI accounts."
);

fn get(target: Path) -> Call {
    Call {
        method: Method::Get,
        path: target,
        headers: wire::model_headers(),
        body: Vec::new(),
        streams: false,
    }
}

fn asked_as(ask: &Ask) -> wire::Ask {
    match ask {
        Ask::Summary => wire::Ask::Summary,
        _ => wire::Ask::Turn,
    }
}

fn turn(ask: &Ask, account: &Account, request: Request) -> Call {
    let request = wire::told_of_tools(request);
    let body = wire::body(&request, asked_as(ask));
    Call {
        method: Method::Post,
        path: Path::OfBase(wire::MESSAGES.to_owned()),
        headers: wire::headers(&request, asked_as(ask)),
        body: wire::signed(body, account.signed_in)
            .to_string()
            .into_bytes(),
        streams: true,
    }
}

fn read_json(answer: &Answer) -> Result<Value, Failure> {
    serde_json::from_slice(&answer.body).map_err(|error| {
        let why = format!("Anthropic's answer is not JSON: {error}");
        Failure::new(Class::Wire, why)
    })
}

fn read(answer: &Answer) -> Result<Told, Failure> {
    let unread = |what: &str| Failure::new(Class::Wire, format!("Anthropic named {what}"));
    let refused = || {
        let now = answer.now / 1000;
        wire::refused(answer.status, &answer.headers, &answer.body, now)
    };
    if answer.status != 200 {
        return Err(refused());
    }
    match &answer.ask {
        Ask::Turn | Ask::Summary => Err(refused()),
        Ask::Model { .. } => Ok(Told::Model(json(&wire::model(&read_json(answer)?)))),
        Ask::Models => {
            let offered = wire::offered(&answer.body);
            let offered = offered.ok_or_else(|| unread("no list of models that reads"))?;
            Ok(Told::Models(offered.iter().map(json).collect()))
        }
        Ask::Usage => match wire::used(&read_json(answer)?) {
            windows if windows.is_empty() => Err(unread("no limit of this login")),
            windows => Ok(Told::Usage(windows)),
        },
        Ask::Login => {
            let profile = read_json(answer)?;
            let email = profile["account"]["email"].as_str();
            let email = email.filter(|email| !email.is_empty());
            let email = email.ok_or_else(|| unread("no email for this login"))?;
            Ok(Told::Login(email.to_owned()))
        }
    }
}

impl Adapter for ModelAdapterAnthropic {
    fn under(_program: &str) -> Option<ModelAdapterAnthropic> {
        Some(ModelAdapterAnthropic)
    }

    fn about(&self) -> About {
        crate::about::about()
    }

    fn write(&self, ask: Ask, account: Account, request: Request) -> Result<Said, Failure> {
        let of_a_login = |target: &str| match account.signed_in {
            true => Ok(get(Path::OfServer(target.to_owned()))),
            false => Err(Failure::new(
                Class::Wire,
                "only a Claude login says that of itself",
            )),
        };
        Ok(Said::Call(match &ask {
            Ask::Turn | Ask::Summary => turn(&ask, &account, request),
            Ask::Model { name } => get(Path::OfBase(wire::model_path(name))),
            Ask::Models => get(Path::OfBase(wire::LISTED.to_owned())),
            Ask::Usage => of_a_login(wire::USAGE)?,
            Ask::Login => of_a_login(wire::PROFILE)?,
        }))
    }

    fn hear(&self, piece: Piece) -> Heard {
        match piece.ask {
            Ask::Summary => events::heard::<wire::Gather>(piece, wire::PROVIDER),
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

    fn limits(&self, headers: Vec<(String, String)>) -> Vec<Window> {
        wire::limits(&headers)
    }

    fn plain(&self, block: &Block) -> Plain {
        let answers = match block {
            Block::ServerToolResult { sealed } => wire::answers(sealed),
            _ => None,
        };
        Plain {
            words: wire::plain(block),
            answers,
        }
    }
}
