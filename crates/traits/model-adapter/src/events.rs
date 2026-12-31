//! For a provider that answers in server-sent events, as most do: its events folded, one after the
//! other, into what they say in the harness wire. The adapter gives the fold, and what stands between
//! two pieces, the event begun and the fold so far, goes back and forth as the state.
use model_wire::{Class, Event, Failure, Lane, SummaryEvent, event_data};
use program::EventSplitter;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::input::Writing;
use crate::{Heard, Piece, json};

pub trait Says: Serialize {
    fn failed(failure: Failure) -> Self;

    fn ends(&self) -> bool;

    fn of_a_turn(&self) -> Option<&Event>;
}

impl Says for Event {
    fn failed(failure: Failure) -> Event {
        Event::Failed(failure)
    }

    fn ends(&self) -> bool {
        Event::ends(self)
    }

    fn of_a_turn(&self) -> Option<&Event> {
        Some(self)
    }
}

impl Says for SummaryEvent {
    fn failed(failure: Failure) -> SummaryEvent {
        SummaryEvent::Failed(failure)
    }

    fn ends(&self) -> bool {
        matches!(self, SummaryEvent::Summary(_) | SummaryEvent::Failed(_))
    }

    fn of_a_turn(&self) -> Option<&Event> {
        None
    }
}

pub trait Fold: Serialize + DeserializeOwned {
    type Said: Says;

    /// An answer of the model of `lane`, which the reply it ends in names.
    fn begun(lane: Lane) -> Self;

    /// What one event's data says.
    fn event(&mut self, data: &str) -> Vec<Self::Said>;

    /// What ends an answer whose events stopped before one of them ended it.
    fn cut(&mut self) -> Self::Said;
}

type State = (EventSplitter, bool, Writing, Vec<u8>);

/// What a piece of an answer of `provider`, by its word, says.
pub fn heard<F: Fold>(piece: Piece, provider: &str) -> Heard {
    let lane = Lane::of(provider, &piece.model);
    let read = begun::<F>(&piece, &lane).and_then(|(split, ended, writing, fold)| {
        let mut hearing = Hearing {
            fold,
            ended,
            writing,
            said: Vec::new(),
        };
        let split = hearing.hears(split, &piece)?;
        Ok((split, hearing))
    });
    match read {
        Ok((split, hearing)) => Heard {
            state: abi::encode(&(split, hearing.ended, hearing.writing, json(&hearing.fold))),
            said: hearing.said.iter().map(json).collect(),
        },
        Err(why) => Heard {
            state: abi::encode(&(
                EventSplitter::default(),
                true,
                Writing::default(),
                json(&F::begun(lane)),
            )),
            said: vec![json(&F::Said::failed(Failure::new(Class::Wire, why)))],
        },
    }
}

fn begun<F: Fold>(piece: &Piece, lane: &Lane) -> Result<(EventSplitter, bool, Writing, F), String> {
    if piece.state.is_empty() {
        let fold = F::begun(lane.clone());
        return Ok((EventSplitter::default(), false, Writing::default(), fold));
    }
    let unread = |why: String| {
        format!("the adapter was changed while this answer came, and can't read what it had: {why}")
    };
    let (split, ended, writing, fold): State =
        abi::decode(&piece.state).map_err(|fault| unread(fault.sentence.to_string()))?;
    let fold = serde_json::from_slice(&fold).map_err(|error| unread(error.to_string()))?;
    Ok((split, ended, writing, fold))
}

struct Hearing<F: Fold> {
    fold: F,
    ended: bool,
    writing: Writing,
    said: Vec<F::Said>,
}

impl<F: Fold> Hearing<F> {
    fn hears(&mut self, mut split: EventSplitter, piece: &Piece) -> Result<EventSplitter, String> {
        if self.ended {
            return Ok(EventSplitter::default());
        }
        let events = split.push(&piece.bytes);
        self.events(events.map_err(|error| error.message.to_string())?);
        if !piece.last {
            return Ok(split);
        }
        self.events(split.finish());
        if !self.ended {
            self.ended = true;
            self.said.push(self.fold.cut());
        }
        Ok(EventSplitter::default())
    }

    fn events(&mut self, events: Vec<Vec<u8>>) {
        for data in events.iter().filter_map(|event| event_data(event)) {
            for said in self.fold.event(&data) {
                if !self.ended {
                    let lost = said.of_a_turn().and_then(|event| self.writing.lost(event));
                    let said = lost.map_or(said, F::Said::failed);
                    self.ended = said.ends();
                    self.said.push(said);
                }
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use serde::Deserialize;

    use super::*;
    use crate::Ask;

    #[derive(Serialize, Deserialize)]
    struct Words {
        index: u64,
    }

    impl Fold for Words {
        type Said = Event;

        fn begun(_: Lane) -> Words {
            Words { index: 0 }
        }

        fn event(&mut self, data: &str) -> Vec<Event> {
            self.index += 1;
            match data {
                "end" => vec![Event::Failed(Failure::new(Class::Refused, "ended"))],
                text => vec![Event::Delta {
                    index: self.index,
                    text: text.to_owned(),
                }],
            }
        }

        fn cut(&mut self) -> Event {
            Event::Failed(Failure::new(
                Class::Dropped,
                format!("cut at {}", self.index),
            ))
        }
    }

    fn said(pieces: &[&[u8]]) -> Vec<Event> {
        let mut state = Vec::new();
        let mut said = Vec::new();
        for (place, bytes) in pieces.iter().enumerate() {
            let heard = heard::<Words>(
                Piece {
                    ask: Ask::Turn,
                    model: "one".to_owned(),
                    state,
                    bytes: bytes.to_vec(),
                    last: place + 1 == pieces.len(),
                },
                "acme",
            );
            state = heard.state;
            said.extend(
                heard
                    .said
                    .iter()
                    .map(|event| serde_json::from_slice(event).unwrap()),
            );
        }
        said
    }

    fn delta(index: u64, text: &str) -> Event {
        let text = text.to_owned();
        Event::Delta { index, text }
    }

    #[test]
    fn an_answer_says_the_same_wherever_its_pieces_are_cut_and_nothing_past_its_end() {
        let whole: &[u8] = b"data: a\n\ndata: b\n\ndata: end\n\ndata: c\n\n";
        let ended = Event::Failed(Failure::new(Class::Refused, "ended"));
        let expected = [delta(1, "a"), delta(2, "b"), ended];
        assert_eq!(said(&[whole]), expected);
        for cut in 1..whole.len() {
            let (first, rest) = whole.split_at(cut);
            assert_eq!(said(&[first, rest]), expected, "cut at {cut}");
        }
        let bytes: Vec<&[u8]> = whole.chunks(1).collect();
        assert_eq!(said(&bytes), expected);
    }

    #[test]
    fn an_answer_that_stops_before_its_end_ends_as_the_fold_says() {
        let cut = Event::Failed(Failure::new(Class::Dropped, "cut at 1"));
        assert_eq!(said(&[b"data: a\n\n", b""]), [delta(1, "a"), cut]);
    }

    #[test]
    fn a_state_another_build_of_the_adapter_wrote_ends_the_answer_saying_so() {
        let heard = heard::<Words>(
            Piece {
                ask: Ask::Turn,
                model: "one".to_owned(),
                state: vec![9],
                bytes: b"data: a\n\n".to_vec(),
                last: false,
            },
            "acme",
        );
        let [event] = heard.said.as_slice() else {
            panic!("one event, not {}", heard.said.len());
        };
        let event: Event = serde_json::from_slice(event).unwrap();
        assert!(matches!(event, Event::Failed(failure) if failure.class == Class::Wire));
    }
}
