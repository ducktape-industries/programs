//! A field's own undo as the host's engine keeps it: letters that run on are one step, an edit the
//! view asks for is a step of its own, what somebody else wrote is none and each step is carried
//! over it, and a document of a new generation begins with none.
use super::super::authored_path;
use super::{HostField, TestAppContext};
use crate::wire::{self, ChangedBy, Event, Node, TakenEdit, TextRange};

/// What puts the words back as they stood on the other side of a step, in the words as they read
/// once every newer step was taken back.
struct Step {
    puts: Vec<TakenEdit>,
    cursor: TextRange,
    is_typed: bool,
}

/// The steps a field can take back, and those it took back and can make again, the newest last.
#[derive(Default)]
pub(super) struct Steps {
    done: Vec<Step>,
    taken_back: Vec<Step>,
}

pub(super) fn one_by_one(made: &[TakenEdit]) -> Vec<wire::Edit> {
    made.iter().rev().map(TakenEdit::edit).collect()
}

fn carried(place: TextRange, edits: &[wire::Edit]) -> TextRange {
    let carried = |at: u32| edits.iter().fold(at, |at, edit| edit.map(at));
    TextRange {
        start: carried(place.start),
        end: carried(place.end),
    }
}

impl HostField {
    fn back_from(&self, made: &[TakenEdit]) -> Vec<TakenEdit> {
        let mut put = 0;
        let mut taken_out = 0;
        let back = made.iter().map(|edit| {
            let start = edit.range.start + put - taken_out;
            put += edit.text.len() as u32;
            taken_out += edit.range.end - edit.range.start;
            let token = self.tokens.iter().find(|token| token.range == edit.range);
            TakenEdit {
                range: TextRange {
                    start,
                    end: start + edit.text.len() as u32,
                },
                text: self.text[edit.range.range()].to_owned(),
                token: token.map(|token| token.id.clone()),
            }
        });
        back.collect()
    }

    fn goes_on(&self, made: &[TakenEdit]) -> bool {
        let [now] = made else { return false };
        let last = self.steps.done.last().filter(|last| last.is_typed);
        let end = last
            .and_then(|last| last.puts.first())
            .map(|put| put.range.end);
        let is_put_there = now.range.is_empty() & (end == Some(now.range.start));
        is_put_there & !now.text.contains('\n')
    }

    pub(super) fn makes(
        &mut self,
        revision: &mut u64,
        made: &[TakenEdit],
        cursor: TextRange,
        by: ChangedBy,
    ) -> wire::TextChange {
        let (puts, stood) = (self.back_from(made), self.cursor);
        let goes_on = (by == ChangedBy::Hand) & self.goes_on(made);
        let edit = self.puts(made);
        if goes_on {
            let last = self.steps.done.last_mut().expect("a step goes on");
            last.puts[0].range.end = puts[0].range.end;
        } else if edit.is_some() {
            self.steps.done.push(Step {
                puts,
                cursor: stood,
                is_typed: by == ChangedBy::Hand,
            });
        }
        if edit.is_some() {
            self.steps.taken_back.clear();
        }
        self.change(revision, edit, cursor, by)
    }

    pub(super) fn ends_its_typing(&mut self) {
        if let Some(last) = self.steps.done.last_mut() {
            last.is_typed = false;
        }
    }

    pub(super) fn takes_in(&mut self, others: &[TakenEdit]) {
        for steps in [&mut self.steps.done, &mut self.steps.taken_back] {
            let mut heard = others.to_vec();
            for step in steps.iter_mut().rev() {
                let (theirs, own) = (one_by_one(&heard), one_by_one(&step.puts));
                heard = wire::rebase_taken(heard, &own);
                step.puts = wire::rebase_taken(std::mem::take(&mut step.puts), &theirs);
                step.cursor = carried(step.cursor, &one_by_one(&heard));
                step.is_typed = false;
            }
            steps.retain(|step| !step.puts.is_empty());
        }
    }

    fn replays(&mut self, revision: &mut u64, is_undo: bool) -> Option<wire::TextChange> {
        let from = match is_undo {
            true => &mut self.steps.done,
            false => &mut self.steps.taken_back,
        };
        let step = from.pop()?;
        let back = Step {
            puts: self.back_from(&step.puts),
            cursor: self.cursor,
            is_typed: false,
        };
        match is_undo {
            true => self.steps.taken_back.push(back),
            false => self.steps.done.push(back),
        }
        let edit = self.puts(&step.puts);
        Some(self.change(revision, edit, step.cursor, ChangedBy::History))
    }
}

impl TestAppContext {
    pub fn simulate_undo(&mut self) {
        self.replay_a_step(true);
    }
    pub fn simulate_redo(&mut self) {
        self.replay_a_step(false);
    }
    fn replay_a_step(&mut self, is_undo: bool) {
        let root = self.root().clone();
        let focused = self.focus.as_ref().and_then(|focus| focus.chain(&root));
        let Some((chain, node)) = focused
            .as_ref()
            .and_then(|chain| Some((chain, chain.last()?)))
        else {
            panic!("no field or element holds the keyboard for an undo");
        };
        if let Node::Field {
            on_change: Some(handler),
            ..
        } = node
        {
            let held = self.fields.get_mut(&authored_path(chain));
            let change = held.and_then(|held| held.replays(&mut self.text_revision, is_undo));
            if let Some(change) = change {
                let handler = *handler;
                return self.run(vec![Event::Text { handler, change }]);
            }
        }
        let key = node.key().expect("what holds the keyboard has a name");
        let keystroke = match (self.command_keys, is_undo) {
            (true, true) => "cmd-z",
            (true, false) => "cmd-shift-z",
            (false, true) => "ctrl-z",
            (false, false) => "ctrl-shift-z",
        };
        self.simulate_key_down(key, keystroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field() -> HostField {
        HostField {
            generation: 0,
            text: String::new(),
            tokens: Vec::new(),
            marks: Vec::new(),
            view_marks: Vec::new(),
            view_revision: 0,
            cursor: TextRange::caret(0),
            edits: Vec::new(),
            steps: Steps::default(),
        }
    }

    fn put(start: usize, end: usize, text: &str) -> TakenEdit {
        TakenEdit {
            range: (start..end).into(),
            text: text.into(),
            token: None,
        }
    }

    fn types(field: &mut HostField, at: usize, text: &str) {
        let caret = TextRange::caret(at + text.len());
        field.makes(&mut 0, &[put(at, at, text)], caret, ChangedBy::Hand);
    }

    #[test]
    fn letters_that_run_on_are_one_step_and_a_moved_caret_begins_another() {
        let mut field = field();
        types(&mut field, 0, "ab");
        types(&mut field, 2, "cd");
        field.ends_its_typing();
        types(&mut field, 4, "ef");
        assert!(field.replays(&mut 0, true).is_some());
        assert_eq!(field.text, "abcd");
        assert!(field.replays(&mut 0, true).is_some());
        assert_eq!(field.text, "");
        assert!(field.replays(&mut 0, true).is_none());
        assert!(field.replays(&mut 0, false).is_some());
        assert_eq!(field.text, "abcd");
    }

    #[test]
    fn what_somebody_else_wrote_inside_a_step_stands_when_it_is_taken_back() {
        let mut field = field();
        types(&mut field, 0, "mine");
        let theirs = [put(2, 2, "THEIRS")];
        field.takes_in(&theirs);
        field.puts(&theirs);
        assert_eq!(field.text, "miTHEIRSne");
        assert!(field.replays(&mut 0, true).is_some());
        assert_eq!(field.text, "THEIRS");
        assert!(field.replays(&mut 0, false).is_some());
        assert_eq!(field.text, "miTHEIRSne");
    }
}
