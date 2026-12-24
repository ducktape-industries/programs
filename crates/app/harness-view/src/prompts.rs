//! An agent's prompt while it is being written: kept in the device's store until it is sent or its
//! form is cancelled, and shown again wherever that agent's form, or a new agent's, next opens.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use view::methods::{decode, encode};
use view::prelude::*;
use view::unsent::{Records, Writes};

use crate::create::Draft;
use crate::{Agents, Screen};

const PROMPT_MOVED: &str =
    "The prompt was changed after you began writing this one. Saving puts yours in its place.";

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Prompts {
    unsent: BTreeMap<String, Prompt>,
    records: Records,
}

#[derive(Serialize, Deserialize)]
struct Prompt {
    began: String,
    text: String,
}

impl Draft {
    fn prompt_name(&self) -> String {
        match self.created {
            Some(agent) => format!("prompt/{agent}"),
            None => "prompt/new".to_owned(),
        }
    }

    pub(crate) fn prompt_sent(&self) -> (String, String) {
        (self.prompt_name(), self.system.text())
    }
}

impl Agents {
    /// Notes what is written before `Records` looks, as each update the view notified of ends.
    pub(crate) fn note_prompt(&mut self, cx: &mut Context<Self>) {
        if self.screen != Screen::Create {
            return;
        }
        let name = self.draft.prompt_name();
        let text = self.draft.system.text();
        let noted = self.prompts.unsent.get(&name);
        let is_ours = self.draft.system.is_typed() | noted.is_some();
        let is_as_it_stands = text.trim() == self.draft.prompt.trim();
        let is_unsent = is_ours && !is_as_it_stands && !text.trim().is_empty();
        let text = is_unsent.then_some(text);
        if noted.map(|prompt| &prompt.text) == text.as_ref() {
            return;
        }
        match text {
            Some(text) => {
                let began = &self.draft.prompt;
                let unsent = self.prompts.unsent.entry(name);
                let unsent = unsent.or_insert_with(|| Prompt {
                    began: began.clone(),
                    text: String::new(),
                });
                unsent.text = text;
            }
            None => {
                self.prompts.unsent.remove(&name);
            }
        }
        cx.notify();
    }

    pub(crate) fn show_unsent_prompt(&mut self) {
        let Some(unsent) = self.prompts.unsent.get(&self.draft.prompt_name()) else {
            return;
        };
        if unsent.began != self.draft.prompt {
            self.draft.problem = Some(PROMPT_MOVED.to_owned());
        }
        self.draft.system = TextField::new(unsent.text.clone());
    }

    pub(crate) fn end_prompt(&mut self) {
        self.prompts.unsent.remove(&self.draft.prompt_name());
    }

    /// A prompt that was sent waits no more, unless another form went on from it since.
    pub(crate) fn end_prompt_sent(&mut self, (name, text): &(String, String)) {
        let is_as_sent = |unsent: &Prompt| unsent.text == *text;
        if self.prompts.unsent.get(name).is_some_and(is_as_sent) {
            self.prompts.unsent.remove(name);
        }
    }

    pub(crate) fn cancel_draft(&mut self, cx: &mut Context<Self>) {
        self.end_prompt();
        self.back(cx);
    }
}

impl Writes for Agents {
    fn records(&mut self) -> &mut Records {
        &mut self.prompts.records
    }

    fn writer(&self) -> Option<u64> {
        self.me
    }

    fn written(&self) -> BTreeMap<String, Vec<u8>> {
        let unsent = self.prompts.unsent.iter();
        unsent
            .map(|(name, prompt)| (name.clone(), encode(&(&prompt.began, &prompt.text))))
            .collect()
    }

    fn take_up(&mut self, name: &str, words: Option<&[u8]>, _: &mut Context<Self>) {
        self.prompts.unsent.remove(name);
        let prompt = words.and_then(|words| decode::<(String, String)>(words).ok());
        let prompt = prompt.map(|(began, text)| (name.to_owned(), Prompt { began, text }));
        self.prompts.unsent.extend(prompt);
        if self.draft.prompt_name() == name {
            self.draft.system = TextField::new(self.draft.prompt.clone());
            self.show_unsent_prompt();
        }
    }

    fn hand_over(&mut self, _: &mut Context<Self>) {
        self.prompts.unsent.clear();
        self.draft.system = TextField::new(self.draft.prompt.clone());
    }
}
