//! A question answered on its card: the parts of the recommended answer the reader takes, and the
//! answer they gave, posted where the question was asked in the very words the card showed them; or
//! cleared off their list without one.
use std::collections::{BTreeMap, HashMap};

use error::code::{ALREADY_EXISTS, NOT_FOUND};
use messaging_trait::Said;
use messaging_trait::message::Block;
use view::Ended;
use view::design::Slid;
use view::methods::HostRandom;
use view::prelude::*;
use view::talk;

use crate::list::List;
use crate::read::Question;
use crate::waits::Yours;
use ::task_contract::{AnswerPart, Recommended};

/// One question: its task, where it is answered and the height it was asked at. One asked anew is another.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct QuestionId {
    task: u32,
    link: String,
    asked: u64,
}

impl QuestionId {
    pub(crate) fn link(&self) -> &str {
        &self.link
    }

    pub(crate) fn names_its_pictures(&self) -> String {
        format!("asks/{}/{}", self.task, self.asked)
    }

    pub(crate) fn of(question: &Question) -> Option<Self> {
        let wait = question.row.wait.as_ref()?;
        Some(Self {
            task: question.row.id,
            link: wait.link.clone(),
            asked: wait.asked,
        })
    }
}

/// How far the answer to a question is, or the press that clears it.
#[derive(Default)]
pub(crate) enum Stands {
    #[default]
    Asked,
    Sent {
        _ends: Task<()>,
    },
    /// Until the list is read without it.
    Clearing {
        _ends: Task<()>,
    },
    Refused(String),
    /// In these words, or in those of a sending that was in doubt.
    Answered(Option<String>),
}

/// What the reader did about one question.
#[derive(Default)]
struct Given {
    ticks: BTreeMap<String, bool>,
    /// The one name its answer is posted under, so that sent again it can't stand there twice.
    message_id: Option<String>,
    stands: Stands,
}

#[derive(Default)]
pub(crate) struct Answering {
    given: HashMap<QuestionId, Given>,
    pub(crate) slid: Slid,
}

impl Answering {
    pub(crate) fn keep_those_of(&mut self, questions: &[Question]) {
        let asked: Vec<QuestionId> = questions.iter().filter_map(QuestionId::of).collect();
        self.given.retain(|question, _| asked.contains(question));
    }

    /// A part nobody can take back is left out until the reader ticks it.
    pub(crate) fn takes(&self, question: &QuestionId, part: &AnswerPart) -> bool {
        let given = self.given.get(question);
        let ticked = given.and_then(|given| given.ticks.get(&part.name));
        ticked.copied().unwrap_or(part.can_be_undone)
    }

    pub(crate) fn stands(&self, question: &QuestionId) -> &Stands {
        let given = self.given.get(question);
        given.map_or(&Stands::Asked, |given| &given.stands)
    }

    fn takes_an_answer(&self, question: &QuestionId) -> bool {
        matches!(self.stands(question), Stands::Asked | Stands::Refused(_))
    }
}

/// The recommended answer with the parts the reader takes, as it is drawn and as it would be posted.
pub(crate) struct Offer<'a> {
    pub(crate) question: &'a QuestionId,
    pub(crate) recommended: &'a Recommended,
    pub(crate) parts: Vec<(&'a AnswerPart, bool)>,
    /// Its asker recommends something else by now, which the reader has yet to see.
    pub(crate) has_changed: bool,
}

impl<'a> Offer<'a> {
    pub(crate) fn of(yours: &'a Yours, told: &Question) -> Option<Self> {
        let question = yours.shown.question.as_ref()?;
        let recommended = yours.shown.recommended.as_ref()?;
        let parts = recommended.parts.iter();
        let parts = parts.map(|part| (part, yours.answering.takes(question, part)));
        Some(Self {
            question,
            recommended,
            parts: parts.collect(),
            has_changed: told.recommended.as_ref() != Some(recommended),
        })
    }

    /// Whether there is something to answer with: of an answer in parts, at least one is taken.
    pub(crate) fn says_something(&self) -> bool {
        self.parts.is_empty() || self.parts.iter().any(|(_, taken)| *taken)
    }

    pub(crate) fn can_be_undone(&self) -> bool {
        let mut taken = self.parts.iter().filter(|(_, taken)| *taken);
        self.recommended.can_be_undone && taken.all(|(part, _)| part.can_be_undone)
    }

    pub(crate) fn lines(&self) -> Vec<String> {
        let takes = |part: &AnswerPart| {
            self.parts
                .iter()
                .any(|(held, taken)| *held == part && *taken)
        };
        self.recommended.answered(takes)
    }
}

async fn message_id(host: &Host) -> Result<String, Error> {
    let drawn = host.ask::<HostRandom>(8).await?;
    let drawn: String = drawn.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("tasks-{drawn}"))
}

fn is_there_already(refusal: &Error) -> bool {
    refusal.code == ALREADY_EXISTS
}

async fn post(host: &Host, (chain, link): (String, String), post: (String, Vec<String>)) -> Ended {
    let (message_id, lines) = post;
    let at = match talk::named(host, &chain, &link).await {
        Ok(Some((at, _))) => at,
        Ok(None) => {
            let gone = say!(what_asked_this_is_not);
            return Ended::Unsent(Error::new(NOT_FOUND, gone));
        }
        Err(refusal) => return Ended::Unsent(refusal),
    };
    let answer = messaging_trait::act::Post(messaging_trait::Post {
        at,
        message_id,
        said: Said::Blocks(lines.into_iter().map(Block::paragraph).collect()),
        author: None,
    });
    host.past(is_there_already).act(answer).await
}

impl List {
    pub(crate) fn tick(
        &mut self,
        question: &QuestionId,
        part: &str,
        taken: bool,
        cx: &mut Context<Self>,
    ) {
        if self.yours.answering.takes_an_answer(question) {
            let given = self.yours.answering.given.entry(question.clone());
            given.or_default().ticks.insert(part.to_owned(), taken);
            cx.notify();
        }
    }

    /// Takes a question off the reader's list, unanswered.
    pub(crate) fn clear(&mut self, question: &QuestionId, cx: &mut Context<Self>) {
        let takes_a_press = self.yours.answering.takes_an_answer(question);
        let Some(account) = self.around.account.filter(|_| takes_a_press) else {
            return;
        };
        let op = ::task_contract::Op::Clear {
            task: question.task,
            link: question.link.clone(),
            account,
            asked: question.asked,
        };
        let host = cx.host();
        let sent = async move {
            let answer = host.ask::<Submit<::task_contract::Contract>>(op).await;
            host.ended(::task_contract::PROGRAM, answer).await
        };
        let cleared = question.clone();
        let ends = cx.hear(sent, move |list: &mut List, ended, cx| {
            let given = list.yours.answering.given.get_mut(&cleared);
            if let Some((given, refused)) = given.zip(design::ended(&ended)) {
                given.stands = Stands::Refused(refused);
            }
            cx.notify();
        });
        let given = self.yours.answering.given.entry(question.clone());
        given.or_default().stands = Stands::Clearing { _ends: ends };
        cx.notify();
    }

    /// Posts `lines`, the words the card showed as it was pressed.
    pub(crate) fn answer(
        &mut self,
        question: &QuestionId,
        lines: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if !self.yours.answering.takes_an_answer(question) {
            return;
        }
        let given = self.yours.answering.given.entry(question.clone());
        let given = given.or_default();
        let host = cx.host();
        let link = (
            self.around.chain.clone().unwrap_or_default(),
            question.link.clone(),
        );
        let (said, held) = (lines.first().cloned(), given.message_id.clone());
        let sent = async move {
            let named = match held {
                Some(held) => Ok(held),
                None => message_id(&host).await,
            };
            match named {
                Ok(named) => {
                    let ended = post(&host, link, (named.clone(), lines)).await;
                    (Some(named), ended)
                }
                Err(refusal) => (None, Ended::Unsent(refusal)),
            }
        };
        let answered = question.clone();
        let ends = cx.hear(sent, move |list: &mut List, (message_id, ended), cx| {
            if let Some(given) = list.yours.answering.given.get_mut(&answered) {
                given.message_id = message_id;
                given.stands = match &ended {
                    Ended::Refused(refusal) if is_there_already(refusal) => Stands::Answered(None),
                    ended => match design::ended(ended) {
                        Some(refused) => Stands::Refused(refused),
                        None => Stands::Answered(said),
                    },
                };
            }
            cx.notify();
        });
        given.stands = Stands::Sent { _ends: ends };
        cx.notify();
    }
}
