//! Random walks of ops by three accounts: whatever order they come in, a
//! refused op writes nothing, the reactions agree with the messages, and
//! search and tags find what the messages hold.
use super::messages::tagged;
use super::*;
use std::collections::BTreeSet;

use crate::MsgRow;
use crate::index::{place, words_of};
use crate::state::{HEADS, MESSAGES, REACTIONS, TAKING_PART};

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % n.max(1)
    }

    fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len() as u64) as usize]
    }
}

const TEXTS: [&str; 4] = ["alpha beta", "beta #ship", "gamma #ship #it", "alpha"];
const EMOJI: [&str; 3] = ["👍", "🎉", "👀"];

#[test]
fn any_walk_keeps_reactions_and_search_in_step_with_the_messages() {
    for seed in 1..=24 {
        let mut rng = Rng(seed);
        let mut chat = Talk::with_room(Posting::Anyone);
        for step in 0..80 {
            let head = HEADS.get(&chat.reads(), &"general".into()).unwrap();
            let seq = 1 + rng.below(head.unwrap_or(0));
            let text = *rng.pick(&TEXTS);
            let op = match rng.below(6) {
                0 => post("general", &format!("m{step}"), text, None),
                1 => post("general", &format!("m{step}"), text, Some(seq)),
                2 => edit(seq, text),
                3 => delete(seq),
                n => react(seq, rng.pick(&EMOJI), n == 4),
            };
            let who = rng.pick(&[ADA, BO, CY]).clone();
            let before = chat.store.borrow().state.clone();
            if chat.run(&who, op).is_err() {
                assert_eq!(
                    chat.store.borrow().state,
                    before,
                    "seed {seed}: a refused op wrote"
                );
            }
        }
        in_step(&chat, seed);
    }
}

fn every_row(chat: &Talk) -> Vec<MsgRow> {
    let rows = MESSAGES.all(&chat.reads()).unwrap();
    rows.into_iter().map(|(_, row)| row.row()).collect()
}

fn in_step(chat: &Talk, seed: u64) {
    let rows: Vec<MsgRow> = every_row(chat);
    let reactions = REACTIONS.all(&chat.reads()).unwrap();
    for row in &rows {
        let chosen = |emoji: &str| {
            reactions
                .iter()
                .filter(|(ch, seq, e, _)| *ch == row.root_key && *seq == row.seq && e == emoji)
                .count() as u64
        };
        let counted: u64 = row.reactions.iter().map(|r| r.count).sum();
        let marked = reactions
            .iter()
            .filter(|(_, seq, _, _)| *seq == row.seq)
            .count() as u64;
        assert_eq!(
            counted, marked,
            "seed {seed}: #{} counts its markers",
            row.seq
        );
        for reaction in &row.reactions {
            assert_eq!(reaction.count, chosen(&reaction.emoji), "seed {seed}");
        }
        if row.deleted {
            assert_eq!(marked, 0, "seed {seed}: a tombstone keeps no reactions");
        }
    }
    let row = |seq: u64| rows.iter().find(|row| row.seq == seq).unwrap();
    let taking_part = TAKING_PART.all(&chat.reads()).unwrap();
    for ((_, thread, who), first) in &taking_part {
        let first_said = row(*first);
        let in_its_discussion = Some(first_said.thread.unwrap_or(first_said.seq)) == *thread;
        let named = crate::attributed::mentioned(&first_said.blocks)
            .any(|number| crate::Principal::Account(number) == *who);
        let wrote_or_named = first_said.author == *who || named;
        assert!(
            in_its_discussion && wrote_or_named,
            "seed {seed}: one takes part with nothing said there"
        );
    }
    for said in &rows {
        let key = (
            said.root_key.clone(),
            Some(said.thread.unwrap_or(said.seq)),
            said.author.clone(),
        );
        let first = taking_part
            .iter()
            .find(|(at, _)| *at == key)
            .map(|(_, first)| *first);
        assert!(
            first.is_some_and(|first| first <= said.seq),
            "seed {seed}: a message whose author takes no part"
        );
    }
    let newest_first = |held: &dyn Fn(&MsgRow) -> bool| -> Vec<u64> {
        rows.iter()
            .rev()
            .filter(|row| held(row))
            .map(|row| row.seq)
            .collect()
    };
    for word in ["alpha", "beta", "gamma", "ship"] {
        let holding = newest_first(&|row| row.text.contains(word));
        assert_eq!(chat.search(word), holding, "seed {seed}: search {word}");
    }
    let shipped = newest_first(&|row| row.tags.iter().any(|tag| tag == "ship"));
    assert_eq!(tagged(chat, "ship"), shipped, "seed {seed}: #ship");
    indexed_as_walked(chat, &rows, seed);
}

fn indexed_as_walked(chat: &Talk, rows: &[MsgRow], seed: u64) {
    let kept = super::search::everywhere(&chat.reads());
    let rooms = super::search::in_rooms(&chat.reads());
    assert_eq!(
        rooms, kept,
        "seed {seed}: each room keeps chat's words there"
    );
    let wanted: BTreeSet<_> = rows
        .iter()
        .flat_map(|row| {
            let at = place(row.time, row.seq, &row.root_key);
            let words = words_of(&row.blocks).into_iter();
            words.map(move |word| (word, at.clone()))
        })
        .collect();
    assert_eq!(
        kept, wanted,
        "seed {seed}: each message's words as it stands"
    );
}

#[test]
fn todays_ops_write_no_hold_and_tell_only_attribution() {
    for seed in 1..=24 {
        let mut rng = Rng(seed);
        let mut chat = Talk::with_room(Posting::Anyone);
        chat.post(&ADA, "root", "root", None);
        for step in 0..80 {
            let thread = *rng.pick(&[None, Some(1)]);
            let op = match rng.below(2) {
                0 => post("general", &format!("m{step}"), "hi <@2>", thread),
                _ => react(1, "👍", rng.below(2) == 0),
            };
            let who = rng.pick(&[ADA, BO, CY]).clone();
            let _ = chat.run(&who, op);
            let sent = chat.store.take_emissions().into_iter();
            for told in sent.filter(|sent| sent.target != scheduler::PROGRAM) {
                assert_eq!(
                    told.target,
                    attribution::PROGRAM,
                    "seed {seed}: step {step} told another program"
                );
            }
        }
        let host = chat.store.borrow();
        let held = (host.state.keys())
            .find(|key| key.starts_with(b"lease/") || key.starts_with(b"place-watcher/"));
        assert_eq!(held, None, "seed {seed}: today's ops wrote a hold");
    }
}
