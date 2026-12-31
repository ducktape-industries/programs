//! Two people in one page at one moment, each at a screen of their own over the one pages program:
//! whichever of them lands first nobody's words are gone, both screens show what the page holds, and
//! whoever types goes on typing where they were.
use std::collections::BTreeSet;

use pages::{BlockEdit, BlockId, Kind, Op, PageRequest, Splice, Style};
use program::{Env, MockHost, Program, Sibling};
use view::methods::{ClipboardFiles, HostWidget, Pasted};
use view::wire::{Node, WidgetCommand};

use super::left::{
    Send, comes_back, goes_to, no_block_can_carry_it_any_more, outbox_is_empty, quiet, seated,
};
use super::*;
use crate::blocks;
use crate::hand::field_id;
use crate::sync::{Tree, diff};
use crate::unsent::{Loss, Saving};

pub(super) const ADA: u64 = 15;
pub(super) const BO: u64 = 16;
pub(super) const SHARED: PageId = 3;
/// The program that keeps what stands outside, where the network has one.
pub(super) const SHELF: &str = "shelf";
const CROSSPOND: &str = "crosspond";
/// How the network the screens are on, `left::CHAIN`, began.
const GENESIS: [u8; 4] = [0xb5, 0xb6, 0xea, 0x90];

/// The pages program as the one node both screens ask, and the block it is at.
#[derive(Clone)]
pub(super) struct Net(MockHost, Rc<Cell<u64>>);

fn paragraph(block: BlockId, after: Option<BlockId>, text: &str) -> BlockEdit {
    put(block, None, after, Kind::Paragraph, text)
}

pub(super) fn put(
    block: BlockId,
    parent: Option<BlockId>,
    after: Option<BlockId>,
    kind: Kind,
    text: &str,
) -> BlockEdit {
    BlockEdit::Insert {
        block,
        parent,
        after,
        kind,
        text: text.into(),
        marks: Vec::new(),
    }
}

impl Net {
    pub(super) fn holding(blocks: Vec<BlockEdit>) -> Self {
        let net = Net(MockHost::default(), Rc::new(Cell::new(3)));
        let made = Op::CreatePage {
            page: SHARED,
            place: Place::Shared,
            parent: None,
            title: "Plans".into(),
        };
        net.send(ADA, made).expect("the page is made");
        net.edits(ADA, blocks);
        net
    }

    /// The paragraphs 5, 6 and on, one of each text.
    pub(super) fn of(texts: &[&str]) -> Self {
        let blocks = (5..).zip(texts);
        let after = |id: BlockId| Some(id - 1).filter(|id| *id >= 5);
        Net::holding(
            blocks
                .map(|(id, text)| paragraph(id, after(id), text))
                .collect(),
        )
    }

    /// The network has a program at the role `outside`, which knows an address by its own letters.
    pub(super) fn beside_a_shelf(self) -> Self {
        let crosspond: Sibling = Box::new(|_, _| {
            let mut genesis = [0; 32];
            genesis[..4].copy_from_slice(&GENESIS);
            let here = crosspond_trait::mock::home(genesis);
            Ok(abi::encode(&crosspond_trait::Reply::Here(here)))
        });
        let shelf: Sibling = Box::new(|_, asked| Ok(outside_trait::mock::answers(asked, &[])));
        for (program, answers) in [(CROSSPOND, crosspond), (SHELF, shelf)] {
            let siblings = &mut self.0.borrow_mut().siblings;
            siblings.insert(program.into(), answers);
        }
        self
    }

    /// The addresses the shelf was told a block of the page links, each time it was told.
    pub(super) fn told_outside(&self) -> Vec<Vec<String>> {
        let told = self.0.take_emitted().into_iter();
        let told = told.filter(|emitted| emitted.message.target == SHELF);
        told.map(
            |emitted| match outside_trait::mock::told(&emitted.message.payload) {
                outside_trait::Op::Links { links, .. } => links,
                other => panic!("pages tells what it links: {other:?}"),
            },
        )
        .collect()
    }

    fn env(&self, by: u64) -> Env {
        let env = MockHost::env(pages::PROGRAM).signed([by as u8; 32], Some(by));
        let has_a_shelf = self.0.borrow().siblings.contains_key(SHELF);
        let seated = [
            (abi::role::CROSSPOND, CROSSPOND),
            (outside_trait::NAME, SHELF),
        ];
        let seated = seated.into_iter().filter(|_| has_a_shelf);
        let roles = seated.fold(env.roles.clone(), |roles, (role, program)| {
            MockHost::roles_and(roles, role, program)
        });
        Env {
            chain_id: b"dognet".to_vec(),
            height: self.1.get(),
            roles,
            ..env
        }
    }

    pub(super) fn send(&self, by: u64, op: Op) -> Result<Vec<u8>, view::host::Error> {
        let before = self.0.borrow().state.clone();
        let ran = pages::Pages::execute(&self.0.exec(self.env(by)), op);
        if ran.is_err() {
            self.0.borrow_mut().state = before;
        }
        ran.map(|_| self.0.take_output())
    }

    pub(super) fn edits(&self, by: u64, edits: Vec<BlockEdit>) {
        let edit = Op::Edit {
            page: SHARED,
            tag: 1,
            edits,
        };
        self.send(by, edit).expect("the edit lands");
    }

    /// Someone at no screen writes `insert` in the block as it stands; its revision after.
    pub(super) fn writes(&self, block: BlockId, at: u32, insert: &str) -> u64 {
        let rev = self.tree().nodes()[&block].rev;
        let edits = vec![Splice {
            at,
            delete: 0,
            insert: insert.into(),
        }];
        self.edits(BO, vec![BlockEdit::EditText { block, rev, edits }]);
        rev + 1
    }

    fn answers(&self, by: u64, op: Op) -> Submitted {
        let (frame, until) = (FRAME, UNTIL);
        match self.send(by, op) {
            Ok(output) => Submitted::Applied {
                frame,
                until,
                output,
            },
            Err(refusal) => Submitted::Refused {
                frame,
                until,
                refusal,
            },
        }
    }

    pub(super) fn tells(&self, by: u64, query: Query) -> Result<Reply, view::host::Error> {
        pages::Pages::query(&self.0.query(self.env(by)), query)
    }

    pub(super) fn tree(&self) -> Tree {
        let every = Query::Blocks {
            page: SHARED,
            list: PageRequest::every(),
        };
        match self.tells(ADA, every) {
            Ok(Reply::Blocks(blocks)) => Tree::of(blocks.items),
            other => panic!("the page's blocks: {other:?}"),
        }
    }

    pub(super) fn words(&self) -> Vec<String> {
        texts_under(&self.tree(), None)
    }
}

fn texts_under(page: &Tree, parent: Option<BlockId>) -> Vec<String> {
    let blocks = page.children(parent).iter();
    let words = blocks.flat_map(|id| {
        let own = page.nodes()[id].text.clone();
        std::iter::once(own).chain(texts_under(page, Some(*id)))
    });
    words.collect()
}

pub(super) fn copied(text: &str) -> Pasted {
    Pasted {
        files: Vec::new(),
        text: text.to_owned(),
    }
}

/// One person's screen on the page, the ops it sends held back while `holds`.
pub(super) struct Desk {
    pub(super) cx: TestAppContext,
    pub(super) pages: Entity<Pages>,
    holds: Rc<Cell<bool>>,
}

impl Desk {
    pub(super) fn of(net: &Net, by: u64) -> Self {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        quiet(&host);
        host.handle::<HostRandom>(move |_| Ok(vec![2 * by as u8, 0, 0, 0, 0, 0, 0, 0]));
        let asked = net.clone();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| asked.tells(by, query));
        let holds = Rc::new(Cell::new(false));
        let (sent, held) = (net.clone(), holds.clone());
        host.handle_or_hold::<Send>(move |op| (!held.get()).then(|| Ok(sent.answers(by, op))));
        let session = host.stream::<HostSession>();
        let pages = cx.open::<Pages>();
        session.send(seated(by));
        cx.run_until_parked();
        goes_to(&mut cx, &pages, SHARED);
        Desk { cx, pages, holds }
    }

    pub(super) fn both(net: &Net) -> [Desk; 2] {
        [Desk::of(net, ADA), Desk::of(net, BO)]
    }

    pub(super) fn holds(&self) {
        self.holds.set(true);
    }

    pub(super) fn sends(&mut self) {
        self.holds.set(false);
        self.cx.host().answer_held::<Send>();
        self.cx.run_until_parked();
    }

    pub(super) fn hears(&mut self) {
        self.cx.host().landed();
        self.cx.run_until_parked();
    }

    pub(super) fn types(&mut self, block: BlockId, words: &str) {
        self.cx.simulate_input(&field_id(block), words);
        self.cx.run_until_parked();
    }

    pub(super) fn presses(&mut self, block: BlockId, key: &str) {
        self.cx.simulate_field_key(&field_id(block), key);
        self.cx.run_until_parked();
    }

    pub(super) fn presses_at(&mut self, block: BlockId, at: usize, key: &str) {
        self.puts_the_caret(block, at);
        self.presses(block, key);
    }

    pub(super) fn puts_the_caret(&mut self, block: BlockId, at: usize) {
        self.chooses(block, at..at);
    }

    pub(super) fn chooses(&mut self, block: BlockId, chosen: std::ops::Range<usize>) {
        self.cx.simulate_select(&field_id(block), chosen);
        self.cx.run_until_parked();
    }

    pub(super) fn takes_out(&mut self, block: BlockId) {
        self.presses(block, "escape");
        self.cx.simulate_key_down("pages-paper", "backspace");
        self.cx.run_until_parked();
    }

    pub(super) fn reads<T>(&mut self, read: impl FnOnce(&crate::doc::Doc) -> T) -> T {
        self.cx.update(&self.pages, |view, _, _| {
            read(view.doc.as_ref().expect("the page is open"))
        })
    }

    pub(super) fn order(&mut self) -> Vec<BlockId> {
        self.reads(|doc| doc.order())
    }

    pub(super) fn words(&mut self) -> Vec<String> {
        let order = self.order().into_iter().skip(1);
        let drawn = |id| self.cx.field_text(&field_id(id)).unwrap_or_default();
        order.map(drawn).collect()
    }

    pub(super) fn types_in(&self) -> Option<&str> {
        self.cx.focused().and_then(Node::key)
    }

    fn fields_hold_the_pages_words(&mut self) {
        let held = self.reads(|doc| {
            let words = |id: &BlockId| doc.row(*id).map(|row| row.block.inline.text.clone());
            let order = doc.order();
            let words = order.iter().map(words).collect::<Vec<_>>();
            order.into_iter().zip(words).collect::<Vec<_>>()
        });
        for (id, words) in held {
            let drawn = self.cx.field_text(&field_id(id));
            assert!(
                drawn.is_none() | (drawn == words),
                "{id}: {drawn:?}, {words:?}"
            );
        }
    }

    pub(super) fn stands_as(&mut self, net: &Net) {
        self.fields_hold_the_pages_words();
        let (saving, wanted) = self.reads(|doc| (doc.saving.clone(), blocks::wanted(&doc.rows)));
        assert_eq!(saving, Saving::Saved);
        assert_eq!(diff(&net.tree(), &wanted, 0).0, [], "{wanted:#?}");
    }
}

pub(super) fn settle(net: &Net, desks: &mut [Desk; 2]) {
    for _ in 0..6 {
        for desk in desks.iter_mut() {
            desk.sends();
            desk.hears();
        }
    }
    for desk in desks {
        desk.stands_as(net);
    }
}

/// `act` on two fresh screens whose ops are held, then the first of `order` lands before the other.
fn meanwhile(
    net: impl Fn() -> Net,
    act: impl Fn(&mut Desk, &mut Desk),
    mut stands: impl FnMut(&Net, &mut [Desk; 2], bool),
) {
    for ada_first in [true, false] {
        let net = net();
        let mut desks = Desk::both(&net);
        let [ada, bo] = &mut desks;
        ada.holds();
        bo.holds();
        act(ada, bo);
        match ada_first {
            true => ada.sends(),
            false => bo.sends(),
        }
        settle(&net, &mut desks);
        stands(&net, &mut desks, ada_first);
    }
}

fn shows(net: &Net, desks: &mut [Desk; 2], words: &[&str]) {
    assert_eq!(net.words(), words);
    for desk in desks {
        assert_eq!(desk.words(), words);
    }
}

#[test]
fn enter_in_a_paragraph_someone_goes_on_writing_keeps_what_they_wrote() {
    let act = |ada: &mut Desk, bo: &mut Desk| {
        ada.presses_at(5, 4, "enter");
        bo.types(5, "one two three!");
    };
    meanwhile(
        || Net::of(&["one two three"]),
        act,
        |net, desks, ada_first| match ada_first {
            true => shows(net, desks, &["one !", "two three"]),
            false => shows(net, desks, &["one ", "two three!"]),
        },
    );
}

#[test]
fn backspace_joins_a_paragraph_with_what_someone_is_writing_in_it() {
    let act = |ada: &mut Desk, bo: &mut Desk| {
        ada.presses_at(6, 0, "backspace");
        bo.types(6, "two more");
    };
    meanwhile(
        || Net::of(&["one ", "two"]),
        act,
        |net, desks, _| {
            shows(net, desks, &["one two more"]);
            let [_, bo] = desks;
            assert_eq!(bo.types_in(), Some(field_id(5).as_str()));
            bo.types(5, "one two more words");
            settle(net, desks);
            shows(net, desks, &["one two more words"]);
        },
    );
}

#[test]
fn my_keys_go_where_my_words_went_however_far_i_hear_them_taken_at_once() {
    let join = |block: BlockId| BlockEdit::Join {
        block,
        into: block - 1,
    };
    let net = Net::of(&["one ", "two ", "three"]);
    let mut desks = Desk::both(&net);
    let [ada, _] = &mut desks;
    ada.cx.simulate_focus(&field_id(7));
    ada.puts_the_caret(7, 2);
    net.edits(BO, vec![join(7)]);
    net.writes(6, 0, "and ");
    net.edits(BO, vec![join(6)]);
    ada.hears();
    assert_eq!(ada.types_in(), Some(field_id(5).as_str()));
    let caret = ada.reads(|doc| doc.row(5).map(|row| row.selection()));
    let before = "one and two th".len();
    assert_eq!(caret, Some(before..before));
    settle(&net, &mut desks);
    shows(&net, &mut desks, &["one and two three"]);
}

#[test]
fn my_keys_go_to_no_block_that_left_as_i_heard_my_words_go_there() {
    let net = Net::of(&["one", "two ", "three"]);
    let mut desks = Desk::both(&net);
    let [ada, _] = &mut desks;
    ada.cx.simulate_focus(&field_id(7));
    ada.puts_the_caret(7, 2);
    net.edits(BO, vec![BlockEdit::Join { block: 7, into: 6 }]);
    net.edits(BO, vec![BlockEdit::Remove { block: 6 }]);
    ada.hears();
    assert_eq!(ada.types_in(), Some("pages-end"));
    settle(&net, &mut desks);
    shows(&net, &mut desks, &["one"]);
}

#[test]
fn words_typed_then_cut_and_joined_stand_once_beside_what_someone_writes_there() {
    let act = |ada: &mut Desk, bo: &mut Desk| {
        ada.types(6, "two new three");
        ada.presses_at(6, 4, "enter");
        ada.presses_at(6, 0, "backspace");
        bo.types(6, "two three!");
    };
    meanwhile(
        || Net::of(&["one ", "two three"]),
        act,
        |net, desks, ada_first| match ada_first {
            true => shows(net, desks, &["one two !", "new three"]),
            false => shows(net, desks, &["one two ", "new three!"]),
        },
    );
}

#[test]
fn what_i_typed_at_both_ends_of_a_paragraph_someone_cuts_leaves_the_middle_theirs() {
    let act = |ada: &mut Desk, bo: &mut Desk| {
        ada.presses_at(5, 4, "enter");
        bo.types(6, "three!");
        bo.types(5, "a one two");
        bo.types(5, "a one two b");
    };
    meanwhile(
        || Net::of(&["one two", "three"]),
        act,
        |net, desks, ada_first| match ada_first {
            true => shows(net, desks, &["a one  b", "two", "three!"]),
            false => shows(net, desks, &["a one ", "two b", "three!"]),
        },
    );
}

#[test]
fn a_paragraph_joined_then_taken_out_stays_with_what_someone_wrote_in_it() {
    let act = |ada: &mut Desk, bo: &mut Desk| {
        ada.presses_at(6, 0, "backspace");
        ada.takes_out(5);
        bo.types(6, "two more");
    };
    meanwhile(
        || Net::of(&["one ", "two", "three"]),
        act,
        |net, desks, _| shows(net, desks, &["one two more", "three"]),
    );
}

#[test]
fn half_a_paragraph_cut_off_and_taken_out_stays_with_what_someone_wrote_in_it() {
    let act = |ada: &mut Desk, bo: &mut Desk| {
        ada.presses_at(5, 4, "enter");
        let half = ada.order()[2];
        ada.takes_out(half);
        bo.types(5, "one two more");
    };
    meanwhile(
        || Net::of(&["one two", "three"]),
        act,
        |net, desks, ada_first| match ada_first {
            true => shows(net, desks, &["one  more", "three"]),
            false => shows(net, desks, &["one ", "two more", "three"]),
        },
    );
}

#[test]
fn what_stood_under_a_paragraph_joined_into_the_title_stands_first_on_the_page() {
    let inside = put(7, Some(5), None, Kind::Paragraph, "inside");
    let net = Net::holding(vec![
        paragraph(5, None, " one"),
        paragraph(6, Some(5), "two"),
        inside,
    ]);
    let mut desks = Desk::both(&net);
    desks[0].presses_at(5, 0, "backspace");
    settle(&net, &mut desks);
    shows(&net, &mut desks, &["inside", "two"]);
    assert_eq!(net.tree().nodes()[&pages::TITLE].text, "Plans one");
}

#[test]
fn a_block_taken_out_while_someone_writes_in_it_stays_with_every_word() {
    let act = |ada: &mut Desk, bo: &mut Desk| {
        ada.takes_out(6);
        bo.types(6, "two more");
    };
    meanwhile(
        || Net::of(&["one", "two", "three"]),
        act,
        |net, desks, _| shows(net, desks, &["one", "two more", "three"]),
    );
}

#[test]
fn a_block_two_people_take_out_goes_once_and_neither_is_refused() {
    let act = |ada: &mut Desk, bo: &mut Desk| {
        ada.takes_out(6);
        bo.takes_out(6);
    };
    meanwhile(
        || Net::of(&["one", "two", "three"]),
        act,
        |net, desks, _| shows(net, desks, &["one", "three"]),
    );
}

#[test]
fn a_paragraph_begun_after_a_block_someone_takes_out_is_sent_again_by_itself() {
    let begun = |desk: &mut Desk, after: BlockId, words: &str| {
        let end = desk.reads(|doc| doc.row(after).map_or(0, |row| row.block.inline.text.len()));
        desk.presses_at(after, end, "enter");
        let order = desk.order();
        let at = order.iter().position(|id| *id == after).expect("it stands");
        desk.types(order[at + 1], words);
    };
    meanwhile(
        || Net::of(&["one", "two", "three"]),
        |ada, bo| {
            ada.takes_out(6);
            begun(bo, 6, "new");
        },
        |net, desks, _| shows(net, desks, &["one", "new", "three"]),
    );
    meanwhile(
        || Net::of(&["one", "two"]),
        |ada, bo| {
            begun(ada, 5, "from ada");
            begun(bo, 5, "from bo");
        },
        |net, desks, ada_first| match ada_first {
            true => shows(net, desks, &["one", "from bo", "from ada", "two"]),
            false => shows(net, desks, &["one", "from ada", "from bo", "two"]),
        },
    );
}

#[test]
fn a_new_paragraph_never_takes_the_place_of_one_numbered_after_mine() {
    let net = Net::of(&["one"]);
    let mut desks = Desk::both(&net);
    let [ada, _] = &mut desks;
    ada.presses_at(5, 3, "enter");
    let mine = ada.order()[2];
    ada.types(mine, "mine");
    let next = net.tree().nodes().keys().max().expect("a block") + 1;
    ada.holds();
    net.edits(BO, vec![paragraph(next, Some(mine), "from the agent")]);
    ada.presses_at(mine, 4, "enter");
    let more = ada.order()[3];
    ada.types(more, "mine too");
    settle(&net, &mut desks);
    shows(
        &net,
        &mut desks,
        &["one", "mine", "mine too", "from the agent"],
    );
}

#[test]
fn a_block_nobody_typed_in_here_shows_what_someone_writes_in_it() {
    let net = Net::of(&["one", "two"]);
    let mut desks = Desk::both(&net);
    let [ada, bo] = &mut desks;
    ada.types(5, "one here");
    bo.types(6, "two there");
    settle(&net, &mut desks);
    shows(&net, &mut desks, &["one here", "two there"]);
}

#[test]
fn what_someone_writes_where_i_type_is_no_edit_of_mine_on_a_host_that_takes_it_in() {
    for host_takes_in in [true, false] {
        let net = Net::of(&["one two"]);
        let mut ada = Desk::of(&net, ADA);
        ada.cx.update(&ada.pages, |view, _, _| {
            assert!(view.host_takes_in, "this host does");
            view.host_takes_in = host_takes_in;
        });
        ada.types(5, "one two three");
        net.writes(5, 0, "zero ");
        ada.hears();
        let asked = ada.cx.host().requests::<HostWidget>();
        let mut edits = asked.iter().filter(|asked| asked.read_at().is_some());
        let last = edits.next_back().expect("the field is asked for the words");
        let is_theirs = matches!(last, WidgetCommand::TakeIn { .. });
        assert_eq!(is_theirs, host_takes_in, "{last:?}");
        assert_eq!(ada.words(), ["zero one two three"]);
    }
}

#[test]
fn a_mention_someone_wrote_in_my_block_stays_one_as_i_go_on() {
    let net = Net::of(&["hi "]);
    let mut desks = Desk::both(&net);
    let [ada, _] = &mut desks;
    ada.types(5, "hi there ");
    let mention = BlockEdit::Mark {
        block: 5,
        rev: net.writes(5, 9, "@bob"),
        start: 9,
        end: 13,
        style: Style::Mention("<@16>".into()),
        on: true,
    };
    net.edits(BO, vec![mention]);
    ada.hears();
    ada.types(5, "hi there @bob!");
    settle(&net, &mut desks);
    let marks = net.tree().nodes()[&5].marks.clone();
    let mentions = marks.iter().filter(|mark| mark.style.is_whole()).count();
    assert_eq!(mentions, 1, "{marks:?}");
    shows(&net, &mut desks, &["hi there @bob!"]);
}

#[test]
fn the_lines_that_come_and_go_above_the_one_i_type_in_leave_my_keys_in_my_cell() {
    let line = |id: BlockId, after, words: [&str; 2]| {
        vec![
            put(id, Some(9), after, Kind::Row, ""),
            put(id + 1, Some(id), None, Kind::Cell, words[0]),
            put(id + 2, Some(id), Some(id + 1), Kind::Cell, words[1]),
        ]
    };
    let lunch = |after| line(30, after, ["lunch", "one"]);
    let takes_the_first_away = vec![BlockEdit::Remove { block: 10 }];
    for (mine, bo) in [
        (21, lunch(Some(10))),
        (11, lunch(None)),
        (21, takes_the_first_away),
    ] {
        let table = Kind::Table {
            aligns: vec![String::new(); 2],
        };
        let mut blocks = vec![put(9, None, None, table, "")];
        blocks.extend(line(10, None, ["What", "When"]));
        blocks.extend(line(20, Some(10), ["tea", "four"]));
        let net = Net::holding(blocks);
        let mut desks = Desk::both(&net);
        let [ada, _] = &mut desks;
        ada.types(mine, "tea and");
        ada.cx.simulate_focus(&field_id(mine));
        net.edits(BO, bo.clone());
        ada.hears();
        assert_eq!(
            ada.types_in(),
            Some(field_id(mine).as_str()),
            "{mine}: {bo:?}"
        );
        ada.types(mine, "tea and cake");
        settle(&net, &mut desks);
        let tree = net.tree();
        assert_eq!(tree.nodes()[&mine].text, "tea and cake", "{bo:?}");
        let has_lunch = tree.nodes().contains_key(&31);
        assert_eq!(has_lunch, bo.len() > 1, "{bo:?}");
    }
}

#[test]
fn a_table_line_says_its_new_row_as_one_above_it_goes_and_one_below_it_comes() {
    let line = |id: BlockId, after, word| {
        vec![
            put(id, Some(9), after, Kind::Row, ""),
            put(id + 1, Some(id), None, Kind::Cell, word),
        ]
    };
    let table = Kind::Table {
        aligns: vec![String::new()],
    };
    let mut blocks = vec![put(9, None, None, table, "")];
    blocks.extend(line(10, None, "What"));
    blocks.extend(line(20, Some(10), "tea"));
    blocks.extend(line(30, Some(20), "cake"));
    blocks.extend(line(40, Some(30), "jam"));
    let net = Net::holding(blocks);
    let mut ada = Desk::of(&net, ADA);
    let said = |ada: &Desk| {
        let row = ada.cx.interactivity("pages-row-9-30");
        row.aria.label.as_ref().map(ToString::to_string)
    };
    assert_eq!(said(&ada).as_deref(), Some("Table, row 3 of 4"));
    let mut edits = vec![BlockEdit::Remove { block: 20 }];
    edits.extend(line(50, Some(40), "bread"));
    net.edits(BO, edits);
    ada.hears();
    assert_eq!(said(&ada).as_deref(), Some("Table, row 2 of 4"));
}

#[test]
fn words_i_type_in_a_block_someone_makes_a_divider_stand_right_below_it() {
    let net = Net::of(&["one", "two"]);
    let mut desks = Desk::both(&net);
    let [ada, _] = &mut desks;
    ada.holds();
    ada.types(5, "one more");
    let divider = BlockEdit::SetKind {
        block: 5,
        kind: Kind::Divider,
    };
    net.edits(BO, vec![divider]);
    settle(&net, &mut desks);
    shows(&net, &mut desks, &["", "one more", "two"]);
}

#[test]
fn a_picture_i_wrote_and_left_draws_what_someone_writes_in_it() {
    let screen = |words: &str| {
        let line = format!(r#"{{"type":"Text","props":{{"text":"{words}"}}}}"#);
        format!(r#"{{"root":"line","elements":{{"line":{line}}}}}"#)
    };
    let picture = Kind::Code {
        lang: "json-render".to_owned(),
    };
    let net = Net::holding(vec![
        put(5, None, None, picture, &screen("Lunch")),
        paragraph(6, Some(5), "after"),
    ]);
    let mut desks = Desk::both(&net);
    let [ada, _] = &mut desks;
    let turns = |ada: &mut Desk| {
        ada.cx
            .simulate_click(&format!("pages-{SHARED}-row-5-fence-switch"));
        ada.cx.run_until_parked();
    };
    turns(ada);
    ada.types(5, &screen("Lunch at"));
    turns(ada);
    ada.types(6, "after that");
    assert!(ada.cx.find(&field_id(5)).is_none() && ada.cx.has_text("Lunch at"));
    let end = screen("Lunch at").find(" at").expect("it is there") + " at".len();
    net.writes(5, end as u32, " one");
    ada.hears();
    assert!(ada.cx.has_text("Lunch at one"), "{:?}", ada.cx.texts());
    assert!(!ada.reads(|doc| doc.row(5).is_some_and(|row| row.is_answering())));
    settle(&net, &mut desks);
    assert_eq!(net.words(), [screen("Lunch at one").as_str(), "after that"]);
}

#[test]
fn what_a_toggle_held_is_drawn_once_someone_makes_it_a_paragraph() {
    let net = Net::holding(vec![
        put(5, None, None, Kind::Toggle { open: true }, "more"),
        put(6, Some(5), None, Kind::Paragraph, "inside"),
    ]);
    let mut desks = Desk::both(&net);
    let plain = BlockEdit::SetKind {
        block: 5,
        kind: Kind::Paragraph,
    };
    net.edits(BO, vec![plain]);
    settle(&net, &mut desks);
    shows(&net, &mut desks, &["more", "inside"]);
}

#[test]
fn a_slash_someone_types_where_i_am_opens_no_menu_of_mine_and_mine_keeps_its_place() {
    let net = Net::of(&["one"]);
    let mut desks = Desk::both(&net);
    let [ada, _] = &mut desks;
    ada.types(5, "one ");
    net.writes(5, 4, "/");
    ada.hears();
    assert!(ada.cx.find("pages-menu").is_none());
    ada.types(5, "one / ");
    ada.types(5, "one / /");
    assert!(ada.cx.find("pages-menu").is_some());
    net.writes(5, 0, "ab ");
    ada.hears();
    ada.types(5, "ab one / /head");
    ada.presses(5, "enter");
    settle(&net, &mut desks);
    shows(&net, &mut desks, &["ab one / "]);
    assert_eq!(net.tree().nodes()[&5].kind, Kind::Heading(1));
}

#[test]
fn a_line_i_chose_stays_chosen_while_someone_writes_in_another() {
    let net = Net::of(&["one", "two"]);
    let mut ada = Desk::of(&net, ADA);
    ada.cx.simulate_focus(&field_id(5));
    ada.presses(5, "escape");
    assert_eq!(ada.types_in(), Some("pages-paper"));
    net.writes(6, 0, "A ");
    ada.hears();
    ada.cx.simulate_key_down("pages-paper", "backspace");
    ada.cx.run_until_parked();
    assert_eq!(net.words(), ["A two"]);
}

#[test]
fn a_paste_read_while_someone_writes_before_it_lands_at_the_caret_it_was_asked_from() {
    let net = Net::of(&["one "]);
    let mut desks = Desk::both(&net);
    let [ada, _] = &mut desks;
    ada.cx.host().never::<ClipboardFiles>();
    ada.presses_at(5, 4, "ctrl-v");
    net.writes(5, 0, "A ");
    ada.hears();
    (ada.cx.host()).handle::<ClipboardFiles>(|_| Ok(copied("two")));
    ada.cx.host().answer_held::<ClipboardFiles>();
    ada.cx.run_until_parked();
    settle(&net, &mut desks);
    shows(&net, &mut desks, &["A one two"]);
}

#[test]
fn a_paste_that_brings_nothing_says_why() {
    let net = Net::of(&["one "]);
    let mut desks = Desk::both(&net);
    let [ada, _] = &mut desks;
    let said = |ada: &Desk| ada.pages.get().said_last();
    let holds = |ada: &Desk, words: &'static str| {
        (ada.cx.host()).handle::<ClipboardFiles>(move |_| Ok(copied(words)));
    };
    holds(ada, "");
    ada.presses_at(5, 4, "ctrl-v");
    ada.cx.run_until_parked();
    assert_eq!(said(ada).as_deref(), Some(words::NOTHING_TO_PASTE.said()));
    assert!(ada.cx.has_text(&words::NOTHING_TO_PASTE));
    assert!(ada.cx.lies_over_content("pages-note"));
    ada.cx.simulate_seconds(15);
    assert_eq!(said(ada), None);
    holds(ada, "two");
    ada.presses_at(5, 4, "ctrl-v");
    ada.cx.run_until_parked();
    assert_eq!(said(ada), None);
    settle(&net, &mut desks);
    shows(&net, &mut desks, &["one two"]);
    let [ada, _] = &mut desks;
    let why = "the browser did not let this page read the clipboard";
    ada.cx.host().refuse::<ClipboardFiles>("host_fault", why);
    ada.presses_at(5, 7, "ctrl-v");
    ada.cx.run_until_parked();
    assert!(said(ada).is_some_and(|said| said.contains("did not let this page")));
    ada.cx.simulate_click("pages-note-dismiss");
    ada.cx.run_until_parked();
    assert_eq!(said(ada), None);
}

#[test]
fn words_unsent_when_the_app_closed_go_in_beside_what_someone_wrote_until_it_opened() {
    for is_long_away in [false, true] {
        let net = Net::of(&["one", "two"]);
        let mut desks = Desk::both(&net);
        let [ada, _] = &mut desks;
        ada.holds();
        ada.types(5, "one more");
        let saved = ada.cx.snapshot().expect("the view is saved");
        ada.holds.set(false);
        net.writes(5, 0, "A ");
        if is_long_away {
            net.1.set(5 + pages::KEPT_FOR_THE_FRAME_ANCHOR_WINDOW);
            for _ in 0..4 {
                net.writes(6, 3, ".");
            }
        }
        ada.pages = comes_back(&mut ada.cx, &saved);
        outbox_is_empty(&mut ada.cx);
        no_block_can_carry_it_any_more(&mut ada.cx);
        if is_long_away {
            let why = Saving::Lost(Loss::MayHaveLanded);
            assert_eq!(ada.reads(|doc| doc.saving.clone()), why);
            assert_eq!(ada.words(), ["A one more", "two...."]);
            assert_eq!(net.words(), ["A one", "two...."]);
            ada.types(5, "A one more!");
        }
        for desk in &mut desks {
            desk.hears();
            desk.stands_as(&net);
        }
        match is_long_away {
            true => shows(&net, &mut desks, &["A one more!", "two...."]),
            false => shows(&net, &mut desks, &["A one more", "two"]),
        }
    }
}

/// The numbers a seed gives, the same each time.
struct Dice(u64);

impl Dice {
    fn under(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % sides.max(1)
    }

    fn one<T: Clone>(&mut self, of: &[T]) -> T {
        of[self.under(of.len())].clone()
    }
}

/// What two people wrote, each word its own, and the words either of them saw and took out.
#[derive(Default)]
struct Told {
    written: usize,
    taken_out: BTreeSet<char>,
}

/// The `n`th word: one letter that stands in no other, so no text can be read as two edits.
fn word(n: usize) -> char {
    char::from_u32(0x4E00 + n as u32).expect("a letter")
}

fn words_in(text: &str) -> BTreeSet<char> {
    text.chars().filter(|letter| *letter > word(0)).collect()
}

fn words_under(block: &crate::block::Block) -> BTreeSet<char> {
    let under = block.children.iter().flat_map(words_under);
    under.chain(words_in(&block.inline.text)).collect()
}

fn acts_at_random(desk: &mut Desk, dice: &mut Dice, told: &mut Told) {
    let rows = desk.reads(|doc| {
        let row = |id: BlockId| {
            let row = doc.row(id).expect("a row in order");
            (id, row.block())
        };
        doc.order().into_iter().map(row).collect::<Vec<_>>()
    });
    let fields: Vec<_> = (rows.iter())
        .filter(|(id, _)| desk.cx.field_text(&field_id(*id)).is_some())
        .collect();
    let (id, block) = dice.one(&fields).clone();
    let text = block.inline.text.as_str();
    let spaces = text.match_indices(' ').map(|(at, _)| at);
    let edges: Vec<usize> = spaces.chain([0, text.len()]).collect();
    match (dice.under(12), id == pages::TITLE) {
        (0..=4, _) | (_, true) => {
            let at = dice.one(&edges);
            told.written += 1;
            let word = word(told.written);
            desk.types(id, &format!("{} {word}{}", &text[..at], &text[at..]));
        }
        (5 | 6, _) => desk.presses_at(id, dice.one(&edges), "enter"),
        (7, _) => desk.presses_at(id, 0, "backspace"),
        (8, _) => desk.presses_at(id, text.len(), "delete"),
        (9, _) => {
            told.taken_out.extend(words_under(&block));
            desk.takes_out(id);
        }
        (10, _) => {
            let kinds = [
                Kind::Paragraph,
                Kind::Heading(2),
                Kind::Bullet { indent: 0 },
                Kind::Todo { indent: 0 },
                Kind::Toggle { open: true },
                Kind::Quote,
                Kind::Divider,
            ];
            let kind = dice.one(&kinds);
            let pages = desk.pages.clone();
            desk.cx
                .update(&pages, |view, _, cx| view.turn(id, kind, cx));
            desk.cx.run_until_parked();
        }
        _ => {
            let words: Vec<char> = words_in(text).into_iter().collect();
            if !words.is_empty() {
                let word = dice.one(&words);
                desk.types(id, &text.replacen(word, "", 1));
                told.taken_out.insert(word);
            }
        }
    }
    desk.fields_hold_the_pages_words();
}

#[test]
fn whatever_two_people_do_at_once_no_word_is_lost_or_doubled_and_both_see_one_page() {
    for seed in 1..=60u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let begun = [1, 2, 3].map(|n| format!("text {} here", word(n)));
        let net = Net::of(&begun.each_ref().map(String::as_str));
        let mut told = Told {
            written: 3,
            ..Told::default()
        };
        let mut desks = Desk::both(&net);
        for _ in 0..30 {
            let desk = &mut desks[dice.under(2)];
            match dice.under(8) {
                0 => desk.holds(),
                1 | 2 => desk.sends(),
                3 => desk.hears(),
                _ => acts_at_random(desk, &mut dice, &mut told),
            }
        }
        settle(&net, &mut desks);
        let title = net.tree().nodes()[&pages::TITLE].text.clone();
        let page = format!("{title}\n{}", net.words().join("\n"));
        for word in (1..=told.written).map(word) {
            let times = page.matches(word).count();
            let was_taken_out = told.taken_out.contains(&word);
            assert!(
                times <= 1,
                "seed {seed}: {word} stands {times} times: {page}"
            );
            assert!(
                (times == 1) | was_taken_out,
                "seed {seed}: {word} is gone: {page}"
            );
        }
    }
}
