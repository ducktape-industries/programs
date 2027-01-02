//! A company's service: how an account of it is had, and how each of its models is asked and heard. Most
//! answer in OpenAI's chat completions, and some in the words of whoever made the model.
use abi::open::{Later, Open};
use chat_completions::Server;
use model_adapter_trait::summary::{Summing, as_a_turn};
use model_adapter_trait::{
    About, Answer, Ask, Blank, Call, Entry, Failure, Heard, KeyAt, KeyPage, Keyed, Piece, Request,
    Said, Seals, Told, Way, events, json, tools,
};
use model_wire::{Model, Offered};
use serde_json::{Value, json};

use sentence::kit::Words as Sentence;

pub(crate) struct Service {
    /// How it is asked in chat completions, and how it says its models and what it refuses, whichever words
    /// a model is asked in.
    pub server: Server,
    pub product: &'static str,
    pub ways: &'static [Had],
    pub words: fn(&str) -> Words,
    pub seals: Seals,
    /// The models of a service that lists none to whoever holds a key, the best first.
    pub known: &'static [Known],
}

/// The words a model is asked in, and where under an account's base they are taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Words {
    Chat,
    /// Anthropic's Messages.
    Messages(&'static str),
    /// OpenAI's Responses.
    Responses(&'static str),
    /// Google's generateContent.
    Gemini(&'static str),
}

pub(crate) struct Known {
    pub id: &'static str,
    pub name: &'static str,
    pub window: u64,
}

/// A way an account is had.
pub(crate) struct Had {
    pub id: &'static str,
    pub brand: &'static str,
    pub base: &'static str,
    pub by: By,
    /// What whoever adds one is told first.
    pub terms: Option<Sentence>,
}

pub(crate) enum By {
    /// A key, as `Authorization: Bearer`.
    Key,
    /// A key in a header of the company's own.
    KeyIn(&'static str),
    /// A key, for a base with blanks.
    KeyAt(&'static [Left]),
    /// A page that hands over a key.
    Page {
        page: &'static str,
        key: &'static str,
        back: &'static str,
    },
}

/// A part of the base left for whoever adds an account to fill.
pub(crate) struct Left {
    pub name: &'static str,
    pub label: &'static str,
    pub example: &'static str,
}

impl Left {
    fn blank(&self) -> Open<Blank> {
        Open::of(&Blank {
            name: self.name.to_owned(),
            label: self.label.to_owned(),
            example: self.example.to_owned(),
        })
    }
}

fn keyed(header: &str, prefix: &str) -> Keyed {
    Keyed {
        header: header.to_owned(),
        prefix: prefix.to_owned(),
    }
}

impl By {
    fn entry(&self) -> Entry {
        let bearer = || keyed("authorization", "Bearer ");
        match self {
            By::Key => Entry::Key(bearer()),
            By::KeyAt(left) => Entry::KeyAt(KeyAt {
                keyed: bearer(),
                blanks: left.iter().map(Left::blank).collect(),
            }),
            By::KeyIn(header) => Entry::Key(keyed(header, "")),
            By::Page { page, key, back } => Entry::KeyPage(KeyPage {
                page_url: (*page).to_owned(),
                key_url: (*key).to_owned(),
                redirect_uri: (*back).to_owned(),
                keyed: bearer(),
            }),
        }
    }
}

impl Had {
    pub(crate) const fn by_key(id: &'static str, brand: &'static str, base: &'static str) -> Had {
        Had {
            id,
            brand,
            base,
            by: By::Key,
            terms: None,
        }
    }

    fn way(&self) -> Way {
        let terms = self.terms.into_iter().flat_map(|terms| {
            let each = terms.in_each();
            each.map(|(language, says)| (language.to_owned(), says.to_owned()))
        });
        Way {
            id: self.id.to_owned(),
            brand: self.brand.to_owned(),
            base: Some(self.base.to_owned()),
            entry: self.by.entry(),
            terms: Later(terms.collect()),
        }
    }
}

/// A key is tried by counting the tokens of this, where a service lists no models.
const TRIED: &str = "hello";

impl Service {
    pub(crate) fn about(&self) -> About {
        About {
            provider: self.server.provider.to_owned(),
            name: self.server.name.to_owned(),
            product: self.product.to_owned(),
            ways: self.ways.iter().map(|had| Open::of(&had.way())).collect(),
            naming: None,
            seals: self.seals,
            draws_with: None,
            remembers: None,
        }
    }

    pub(crate) fn write(&self, ask: Ask, request: Request) -> Result<Said, Failure> {
        let given = request.tools.clone();
        let request = match &ask {
            Ask::Turn => request,
            Ask::Summary => as_a_turn(request),
            Ask::Model { name } if !self.known.is_empty() => return Ok(self.told_of(name)),
            Ask::Models if !self.known.is_empty() => return Ok(Said::Call(self.tried())),
            _ => return self.server.write(ask, request),
        };
        let request = Request {
            server_tools: Vec::new(),
            ..tools::as_they_stand(request)
        };
        Ok(Said::Call(match (self.words)(&request.model) {
            Words::Chat => return self.server.write(Ask::Turn, request),
            Words::Messages(at) => self.messages(at, ask, request, given),
            Words::Responses(at) => {
                let body = openai_responses::body(&request);
                let body = openai_responses::elsewhere(body, &request);
                let path = format!("{at}{}", openai_responses::RESPONSES);
                self.server.posted(path, &request, &body)
            }
            Words::Gemini(at) => {
                let path = format!("{at}{}", gemini_generate::turn_path(&request.model));
                let body = gemini_generate::body(&request);
                self.server.posted(path, &request, &body)
            }
        }))
    }

    /// Claude refuses a conversation that used tools and is given none, so a summary of one names them and
    /// lets it call none.
    fn messages(&self, at: &str, ask: Ask, request: Request, given: Vec<model_wire::Tool>) -> Call {
        use anthropic_messages as anthropic;

        let names_tools = ask == Ask::Summary && !given.is_empty();
        let request = match names_tools && request.model.contains("claude") {
            true => Request {
                tools: given,
                ..request
            },
            false => request,
        };
        let mut body = anthropic::elsewhere(anthropic::body(&request, anthropic::Ask::Turn));
        let calls_none = ask == Ask::Summary && !request.tools.is_empty();
        if calls_none {
            body["tool_choice"] = json!({ "type": "none" });
        }
        let path = format!("{at}{}", anthropic::MESSAGES);
        let mut call = self.server.posted(path, &request, &body);
        call.headers.extend(anthropic::model_headers());
        call
    }

    pub(crate) fn hear(&self, piece: Piece) -> Heard {
        let provider = self.server.provider;
        let summary = piece.ask == Ask::Summary;
        match (self.words)(&piece.model) {
            Words::Chat => self.server.hear(piece),
            Words::Messages(_) if summary => {
                events::heard::<Summing<anthropic_messages::Fold>>(piece, provider)
            }
            Words::Messages(_) => events::heard::<anthropic_messages::Fold>(piece, provider),
            Words::Responses(_) if summary => {
                events::heard::<Summing<openai_responses::Fold>>(piece, provider)
            }
            Words::Responses(_) => events::heard::<openai_responses::Fold>(piece, provider),
            Words::Gemini(_) if summary => {
                events::heard::<Summing<gemini_generate::Fold>>(piece, provider)
            }
            Words::Gemini(_) => events::heard::<gemini_generate::Fold>(piece, provider),
        }
    }

    pub(crate) fn read(&self, answer: Answer) -> Told {
        let took_the_key = answer.ask == Ask::Models && answer.status == 200;
        match took_the_key && !self.known.is_empty() {
            true => Told::Models(self.known.iter().map(offered).collect()),
            false => self.server.read(answer),
        }
    }

    fn told_of(&self, name: &str) -> Said {
        let known = self.known.iter().find(|known| known.id == name);
        Said::Known(Told::Model(json(&Model {
            provider: self.server.provider.to_owned(),
            window: known.map(|known| known.window),
            pictures: None,
        })))
    }

    fn tried(&self) -> Call {
        let model = self.known[0].id;
        let body: Value = json!({ "contents": [{ "role": "user", "parts": [{ "text": TRIED }] }] });
        let path = format!("/models/{model}:countTokens");
        let call = self.server.posted(path, &Request::default(), &body);
        Call {
            streams: false,
            ..call
        }
    }
}

fn offered(known: &Known) -> Vec<u8> {
    json(&Offered {
        id: known.id.to_owned(),
        name: known.name.to_owned(),
        priority: None,
        draws: false,
    })
}
