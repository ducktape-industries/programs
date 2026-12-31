//! A tool call's input as a model writes it, read for its blanks alone: a model that has lost its place
//! in the JSON writes nothing else from there on, and its answer ends at `BLANKS` of them.
use borsh::{BorshDeserialize, BorshSerialize};
use model_wire::{Block, Class, Event, Failure};

const BLANKS: usize = 1000;

/// The input of the call being written, up to its newest piece.
#[derive(Default, BorshSerialize, BorshDeserialize)]
struct Input {
    index: u64,
    name: String,
    in_string: bool,
    escaped: bool,
    blanks: usize,
}

/// The input being written, where a tool is being called.
#[derive(Default, BorshSerialize, BorshDeserialize)]
pub(crate) struct Writing(Option<Input>);

impl Writing {
    pub(crate) fn lost(&mut self, event: &Event) -> Option<Failure> {
        match event {
            Event::Block { index, block } => self.0 = called(*index, block),
            Event::Delta { index, text } => {
                let input = self.0.as_mut().filter(|input| input.index == *index);
                return input?.lost(text);
            }
            _ => {}
        }
        None
    }
}

fn called(index: u64, block: &Block) -> Option<Input> {
    let Block::ToolUse { name, .. } = block else {
        return None;
    };
    Some(Input {
        index,
        name: name.clone(),
        ..Input::default()
    })
}

impl Input {
    fn lost(&mut self, text: &str) -> Option<Failure> {
        let lost = text.bytes().any(|byte| self.goes_on(byte) == BLANKS);
        lost.then(|| {
            let name = &self.name;
            let message = format!(
                "the model lost its place in a call of {name}: {BLANKS} blanks in a row where the call should go on"
            );
            Failure::new(Class::Dropped, message)
        })
    }

    fn goes_on(&mut self, byte: u8) -> usize {
        let escaped = std::mem::take(&mut self.escaped);
        let blank = matches!(byte, b' ' | b'\t' | b'\n' | b'\r');
        match (self.in_string, byte) {
            (true, b'\\') => self.escaped = !escaped,
            (true, b'"') => self.in_string = escaped,
            (true, _) => {}
            (false, b'"') => self.in_string = true,
            (false, _) if blank => {
                self.blanks += 1;
                return self.blanks;
            }
            (false, _) => {}
        }
        self.blanks = 0;
        0
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    fn block(index: u64, block: Block) -> Event {
        Event::Block { index, block }
    }

    fn opened(index: u64) -> Event {
        let (id, name, input) = ("call_1".into(), "forge_commit".into(), String::new());
        block(index, Block::ToolUse { id, name, input })
    }

    fn lost(events: &[Event]) -> Option<Failure> {
        let mut writing = Writing::default();
        events.iter().find_map(|event| writing.lost(event))
    }

    fn written(pieces: &[&str]) -> Option<Failure> {
        let pieces = pieces.iter().map(|text| Event::Delta {
            index: 0,
            text: (*text).to_owned(),
        });
        lost(&[opened(0)].into_iter().chain(pieces).collect::<Vec<_>>())
    }

    #[test]
    fn blanks_where_the_next_part_is_due_end_the_answer_however_they_come() {
        let runaway = format!("{{\"replace\":\"a\",\"b)\"{}", " \n\t\t".repeat(BLANKS / 4));
        let failure = written(&[&runaway]).expect("the model lost its place");
        assert_eq!(failure.class, Class::Dropped);
        assert!(failure.message.contains("forge_commit"), "{failure:?}");
        let pieces: Vec<&str> = runaway.split_inclusive(' ').collect();
        assert_eq!(written(&pieces), Some(failure));
        assert_eq!(written(&[&runaway[..runaway.len() - 1]]), None);
    }

    #[test]
    fn blanks_in_a_string_are_what_the_model_means_to_say() {
        let blanks = " ".repeat(BLANKS * 2);
        let whole = format!("{{\"a\\\"{blanks}\\\\\\\"{blanks}\":\"{blanks}\\\\\", \"b\": 1}}");
        assert!(serde_json::from_str::<serde_json::Value>(&whole).is_ok());
        assert_eq!(written(&[&whole]), None);
        for cut in [
            3,
            4,
            5,
            blanks.len() + 5,
            blanks.len() + 6,
            blanks.len() + 8,
        ] {
            let (first, rest) = whole.split_at(cut);
            assert_eq!(written(&[first, rest]), None, "cut at {cut}");
        }
    }

    #[test]
    fn an_input_laid_out_in_lines_is_whole_however_long_it_is() {
        let lines = "[\n                    1,\n                    2\n]".repeat(BLANKS);
        assert_eq!(written(&[&lines]), None);
    }

    #[test]
    fn blanks_outside_a_call_are_words_and_each_call_counts_its_own() {
        let words = Block::Text {
            text: String::new(),
            citations: Vec::new(),
        };
        let blanks = |index, count| Event::Delta {
            index,
            text: " ".repeat(count),
        };
        let said = [block(0, words), blanks(0, BLANKS * 2)];
        assert_eq!(lost(&said), None);
        let half = BLANKS / 2;
        let calls = [opened(0), blanks(0, half), opened(1), blanks(1, half)];
        assert_eq!(lost(&calls), None);
    }
}
