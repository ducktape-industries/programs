//! The introduction belongs to the profile. A draft belongs to its writer until the save succeeds.
use profile_contract::{BIO, Op, Value};
use view::design::{Kind, Ladder, space};
use view::prelude::*;
use view::wire::TextChange;

use crate::logo::{Logo, submit};

#[derive(Default)]
pub(super) struct Draft {
    words: TextField,
    saving: Option<Task<()>>,
    problem: Option<String>,
}

impl Draft {
    pub fn show(&mut self, standing: &str) {
        if !self.words.is_typed() {
            self.words.reset(standing);
        }
    }
}

impl Logo {
    fn save_bio(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shown.ready() else {
            return;
        };
        let text = self.bio.words.text();
        let changed = text != shown.bio && self.bio.saving.is_none();
        if !changed {
            return;
        }
        let name = BIO.to_owned();
        let op = match text.trim().is_empty() {
            true => Op::Clear { name },
            false => Op::Set {
                name,
                value: Value::Text(text.clone()),
            },
        };
        self.bio.problem = None;
        self.bio.saving = Some(cx.hear(submit(cx.host(), op), move |editor, ended, cx| {
            editor.bio.saving = None;
            editor.bio.problem = design::ended(&ended);
            if editor.bio.problem.is_none() {
                if editor.bio.words.text() == text {
                    editor.bio.words = TextField::new(text);
                }
                editor.results.say(say!(saved));
                editor.shown.ask_anew();
                editor.read_shown(cx);
            }
            cx.notify();
        }));
        cx.notify();
    }

    pub(super) fn introduction(
        &self,
        standing: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let saving = self.bio.saving.is_some();
        let changed = cx.listener(|editor, _: &TextChange, _, _| editor.bio.problem = None);
        let input = Textarea::new("bio", &self.bio.words, say!(introduction))
            .placeholder(say!(what_is_this_network_for))
            .disabled(saving)
            .on_change(changed)
            .w_full()
            .h(ladder.control * 3.);
        let field = design::field(input, ladder, theme)
            .label(say!(introduction))
            .when_some(self.bio.problem.clone(), design::Field::problem);
        let save = cx.listener(|editor, _: &ClickEvent, _, cx| editor.save_bio(cx));
        let labels = [say!(save), say!(saving)];
        let button = design::button("save-bio", labels[usize::from(saving)], ladder, theme, save)
            .kind(Kind::Primary)
            .enabled(self.bio.words.text() != standing)
            .turns(labels)
            .busy(saving);
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(space::MD)
            .child(field)
            .child(button)
    }
}
