//! A waiting task may offer a review to clear. Only approvals offers an answer to a decision.
use crate::list::List;
use crate::read::Question;
use std::collections::HashMap;
use view::prelude::*;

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

/// A press that clears a wait, until the list is read again.
#[derive(Default)]
pub(crate) enum Stands {
    #[default]
    Asked,
    /// Until the list is read without it.
    Clearing {
        _ends: Task<()>,
    },
    Refused(String),
}

#[derive(Default)]
pub(crate) struct Answering {
    given: HashMap<QuestionId, Stands>,
}

impl Answering {
    pub(crate) fn keep_those_of(&mut self, questions: &[Question]) {
        let asked: Vec<QuestionId> = questions.iter().filter_map(QuestionId::of).collect();
        self.given.retain(|question, _| asked.contains(question));
    }

    pub(crate) fn stands(&self, question: &QuestionId) -> &Stands {
        self.given.get(question).unwrap_or(&Stands::Asked)
    }

    fn can_clear(&self, question: &QuestionId) -> bool {
        matches!(self.stands(question), Stands::Asked | Stands::Refused(_))
    }
}

impl List {
    /// Takes a question off the reader's list, unanswered.
    pub(crate) fn clear(&mut self, question: &QuestionId, cx: &mut Context<Self>) {
        let takes_a_press = self.yours.answering.can_clear(question);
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
                *given = Stands::Refused(refused);
            }
            cx.notify();
        });
        self.yours
            .answering
            .given
            .insert(question.clone(), Stands::Clearing { _ends: ends });
        cx.notify();
    }
}
