//! An adapter for a server that speaks OpenAI's chat completions: which call each question of the
//! `model-adapter` trait is, and how its answer reads. What a server is told in its own way its adapter
//! says of it (`Server`); what one answers is read alike of every server. The words are in `wire`.
pub mod wire;

use model_adapter_trait::summary::{Summing, as_a_turn};
use model_adapter_trait::{
    Answer, Ask, Call, Heard, Method, Path, Piece, Said, Told, events, failed, json, tools,
};
use model_wire::{Class, Failure, Request, Thinking};
use serde_json::{Value, json};

use crate::wire::Fold;

/// A server as its adapter knows it.
#[derive(Clone, Copy)]
pub struct Server {
    /// The word an account and an agent's settings name it by.
    pub provider: &'static str,
    /// The server as a person knows it.
    pub name: &'static str,
    /// Where under an account's base a turn is asked.
    pub turns: &'static str,
    /// Where its models are listed.
    pub lists: At,
    /// The models in what it lists, each a row that names it in `id`.
    pub rows: fn(Value) -> Option<Vec<Value>>,
    /// Whether a model it lists is one an agent can talk with.
    pub talks: fn(&Value) -> bool,
    /// The lines of models to offer first, the best first: how their names begin and, after a `*`, what
    /// else they hold.
    pub first: &'static [&'static str],
    /// Whether it has no model but those it lists. One that lists only some is asked for any by name.
    pub lists_all: bool,
    /// What each call says beside its words, whatever it asks.
    pub headers: &'static [(&'static str, &'static str)],
    /// The header it takes a conversation's own word in, so that all of it goes to one machine.
    pub session: Option<&'static str>,
    /// How a model's own reasoning goes back to it, by the model.
    pub reasoning: fn(&str) -> Reasoning,
    /// The field that says how long an answer may be.
    pub length: &'static str,
    /// What else a body says of a request: how hard to think above all, as fields beside its others.
    pub says: fn(&Request) -> Value,
    /// A tool call's id, as it takes one another provider made.
    pub call_id: fn(&str) -> String,
    /// Whether a body may ask to be told what the answer used (`stream_options`). One that takes no such
    /// word tells it unasked.
    pub asks_for_usage: bool,
}

/// Where on an account's server its models are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Base(&'static str),
    Root(&'static str),
}

/// Whether a model's own reasoning goes back to it, in the field of an assistant message named here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reasoning {
    Left,
    Sent(&'static str),
    /// Sent, and empty where a message has none: the server refuses one that lacks the field.
    Always(&'static str),
}

impl Server {
    /// A server of one's own, which has a few models and the same words for them all.
    pub const fn own(
        provider: &'static str,
        name: &'static str,
        reasoning: fn(&str) -> Reasoning,
    ) -> Server {
        Server {
            provider,
            name,
            turns: "/v1/chat/completions",
            lists: At::Base("/v1/models"),
            rows: wire::rows,
            talks: |_| true,
            first: &[],
            lists_all: true,
            headers: &[],
            session: None,
            reasoning,
            length: "max_tokens",
            says: wire::effort,
            call_id: str::to_owned,
            asks_for_usage: true,
        }
    }

    /// A company's service, whose base ends in the version it speaks. It has models of many makers, so it
    /// is told how hard to think only where every one of them takes the word.
    pub const fn hosted(provider: &'static str, name: &'static str) -> Server {
        Server {
            turns: "/chat/completions",
            lists: At::Base("/models"),
            talks: |row| wire::converses(row, &[]),
            lists_all: false,
            length: "max_completion_tokens",
            says: effort_of_gpt_oss,
            ..Server::own(provider, name, reasoning_where_needed)
        }
    }

    fn headers(&self) -> Vec<(String, String)> {
        let own = self.headers.iter();
        own.map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    /// A turn asked of this server at `path`, in whatever words `body` is, with what each call to it says
    /// beside them.
    pub fn posted(&self, path: String, request: &Request, body: &Value) -> Call {
        let mut headers = self.headers();
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
        if let (Some(name), Some(key)) = (self.session, &request.cache_key) {
            headers.push((name.to_owned(), key.clone()));
        }
        Call {
            method: Method::Post,
            path: Path::OfBase(path),
            headers,
            body: body.to_string().into_bytes(),
            streams: true,
        }
    }

    fn turn(&self, request: Request) -> Said {
        let request = tools::as_they_stand(request);
        let body = wire::body(self, &request);
        Said::Call(self.posted(self.turns.to_owned(), &request, &body))
    }

    fn listed(&self) -> Said {
        Said::Call(Call {
            method: Method::Get,
            path: match self.lists {
                At::Base(path) => Path::OfBase(path.to_owned()),
                At::Root(path) => Path::OfServer(path.to_owned()),
            },
            headers: self.headers(),
            body: Vec::new(),
            streams: false,
        })
    }

    pub fn write(&self, ask: Ask, request: Request) -> Result<Said, Failure> {
        match ask {
            Ask::Turn => Ok(self.turn(request)),
            Ask::Summary => Ok(self.turn(as_a_turn(request))),
            Ask::Model { .. } | Ask::Models => Ok(self.listed()),
            Ask::Usage | Ask::Login => {
                let why = format!(
                    "{} says neither whose an account is nor what is left of it",
                    self.name
                );
                Err(Failure::new(Class::Wire, why))
            }
        }
    }

    pub fn hear(&self, piece: Piece) -> Heard {
        match piece.ask {
            Ask::Summary => events::heard::<Summing<Fold>>(piece, self.provider),
            _ => events::heard::<Fold>(piece, self.provider),
        }
    }

    pub fn read(&self, answer: Answer) -> Told {
        if wire::refuses_account(answer.status, &answer.body) {
            return Told::Refused(refused(&answer).message);
        }
        self.told(&answer)
            .unwrap_or_else(|failure| failed(&failure))
    }

    fn told(&self, answer: &Answer) -> Result<Told, Failure> {
        if answer.status != 200 {
            return Err(refused(answer));
        }
        match &answer.ask {
            Ask::Model { name } => {
                let model = wire::model(self, &answer.body, name)?;
                Ok(Told::Model(json(&model)))
            }
            Ask::Models => {
                let offered = wire::offered(self, &answer.body)?;
                Ok(Told::Models(offered.iter().map(json).collect()))
            }
            Ask::Turn | Ask::Summary | Ask::Usage | Ask::Login => Err(refused(answer)),
        }
    }
}

/// The reasoning of a model that refuses an answer of its own without it, wherever it is served, and none
/// of any other's: a service refuses a field it doesn't know.
pub fn reasoning_where_needed(model: &str) -> Reasoning {
    let model = model.to_ascii_lowercase();
    match model.contains("deepseek") || model.contains("kimi") {
        true => Reasoning::Always("reasoning_content"),
        false => Reasoning::Left,
    }
}

/// `reasoning_effort` for a model that takes it wherever it is served, and nothing for any other: a
/// service with models of many makers refuses the word for one that was not made for it.
pub fn effort_of_gpt_oss(request: &Request) -> Value {
    let effort = match request.thinking {
        _ if !request.model.contains("gpt-oss") => return Value::Null,
        None => return Value::Null,
        Some(Thinking::Off | Thinking::Low) => "low",
        Some(Thinking::Medium) => "medium",
        Some(Thinking::High | Thinking::Xhigh | Thinking::Max) => "high",
    };
    json!({ "reasoning_effort": effort })
}

fn refused(answer: &Answer) -> Failure {
    wire::refused(
        answer.status,
        &answer.headers,
        &answer.body,
        answer.now / 1000,
    )
}
