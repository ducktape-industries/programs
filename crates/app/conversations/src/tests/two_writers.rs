//! One message changed from two places at once, in either order: what each changed stands, and nobody
//! is refused for coming second.
use super::*;
use crate::message::Attachment;
use crate::{Block, Citation, CitationSource, typed_text};

const POSTED: &str = "We meet on Monday in the hall";
const LIST: &str = "Bring milk\nBring bread\nBring salt";

fn holding(blocks: Vec<Block>) -> Talk {
    let mut talk = Talk::with_room(Posting::Anyone);
    let post = Op::Post {
        at: at(GENERAL, None),
        message_id: "m1".into(),
        blocks,
        in_timeline: false,
    };
    talk.ok(&BO, post);
    talk
}

fn saying(text: &str) -> Talk {
    holding(parse_message(text))
}

fn edit_over(blocks: Vec<Block>, over: Vec<Block>) -> Op {
    Op::EditOver {
        resource: room(GENERAL),
        seq: 1,
        blocks,
        over,
    }
}

fn over(text: &str, began: &str) -> Op {
    edit_over(parse_message(text), parse_message(began))
}

fn stands(talk: &Talk) -> (String, u32) {
    let row = talk.message(1);
    (typed_text(&row.blocks), row.rev)
}

fn file(name: &str) -> Block {
    Block::Attachment(Attachment {
        path: format!("/chat/general/m1/{name}"),
        snapshot: [7; 32],
        name: name.into(),
        size: 12,
        content_type: "text/plain".into(),
    })
}

fn with_files(text: &str, names: &[&str]) -> Vec<Block> {
    let mut blocks = match text {
        "" => Vec::new(),
        text => parse_message(text),
    };
    blocks.extend(names.iter().map(|name| file(name)));
    blocks
}

fn in_either_order(texts: [&str; 2]) -> [[String; 2]; 2] {
    let [one, other] = texts.map(str::to_owned);
    [[one.clone(), other.clone()], [other, one]]
}

#[test]
fn what_two_edits_of_one_message_changed_stands_whichever_comes_first() {
    let texts = [
        "We meet on Tuesday in the hall",
        "We meet on Monday in the garden",
    ];
    for [first, second] in in_either_order(texts) {
        let mut talk = saying(POSTED);
        talk.ok(&BO, over(&first, POSTED));
        talk.ok(&BO, over(&second, POSTED));
        let both = "We meet on Tuesday in the garden".to_owned();
        assert_eq!(stands(&talk), (both, 2));
        assert_eq!(talk.message(1).base_rev, Some(1));
    }
}

#[test]
fn words_both_edits_changed_stand_side_by_side_the_earlier_first() {
    let texts = ["Tuesday", "Friday"].map(|day| POSTED.replace("Monday", day));
    for [first, second] in in_either_order(texts.each_ref().map(String::as_str)) {
        let mut talk = saying(POSTED);
        talk.ok(&BO, over(&first, POSTED));
        talk.ok(&BO, over(&second, POSTED));
        let [one, other] = [first, second].map(|text| text.split(' ').nth(3).unwrap().to_owned());
        let both = POSTED.replace("Monday", &format!("{one} {other}"));
        assert_eq!(stands(&talk), (both, 2));
    }
}

#[test]
fn a_text_cleared_beside_an_edit_keeps_what_the_edit_put_in() {
    let began = with_files(LIST, &["plan"]);
    let cleared = edit_over(with_files("", &["plan"]), began.clone());
    let changed = with_files(&LIST.replace("bread", "rye bread"), &["plan"]);
    let changed = edit_over(changed, began.clone());
    for ops in [[&cleared, &changed], [&changed, &cleared]] {
        let mut talk = holding(began.clone());
        for op in ops {
            talk.ok(&BO, op.clone());
        }
        assert_eq!(
            talk.message(1).blocks,
            with_files("Bring rye bread", &["plan"])
        );
    }
}

#[test]
fn an_edit_that_lands_after_two_others_goes_over_what_it_was_written_over() {
    let mut talk = saying(LIST);
    let late = over(&LIST.replace("bread", "rye bread"), LIST);
    let one = LIST.replace("milk", "oat milk");
    let two = one.replace("salt", "pepper");
    talk.ok(&BO, over(&one, LIST));
    talk.ok(&BO, over(&two, &one));
    talk.ok(&BO, late);
    assert_eq!(stands(&talk), (two.replace("bread", "rye bread"), 3));
}

#[test]
fn an_edit_sent_again_or_written_alike_by_both_is_one_edit() {
    let mut talk = saying(POSTED);
    let tuesday = "We meet on Tuesday in the hall";
    for began in [POSTED, POSTED, "We meet"] {
        talk.ok(&BO, over(tuesday, began));
        assert_eq!(stands(&talk), (tuesday.to_owned(), 1));
    }
    let garden = tuesday.replace("hall", "garden");
    talk.ok(&BO, over(&garden, tuesday));
    talk.ok(&BO, over(tuesday, POSTED));
    assert_eq!(stands(&talk), (garden, 2));
}

#[test]
fn a_file_either_took_off_is_off_and_one_either_added_is_there() {
    let began = with_files(LIST, &["one", "two"]);
    let takes_off = edit_over(with_files(LIST, &["two"]), began.clone());
    let adds = edit_over(with_files(LIST, &["one", "two", "three"]), began.clone());
    for ops in [[&takes_off, &adds], [&adds, &takes_off]] {
        let mut talk = holding(began.clone());
        for op in ops {
            talk.ok(&BO, op.clone());
        }
        let row = talk.message(1);
        assert_eq!(row.blocks, with_files(LIST, &["two", "three"]));
        assert_eq!(row.rev, 2);
    }
}

#[test]
fn a_folded_part_and_the_sources_a_message_cites_outlast_two_edits() {
    let text = "<details>\n<summary>Why</summary>\nIt is due\n</details>\nSee the plan[^plan]";
    let source = Citation {
        reference: "plan".into(),
        source: Some(CitationSource {
            title: "The plan".into(),
            url: "https://plan.example".into(),
        }),
    };
    let mut posted = parse_message(text);
    posted.push(Block::Citations(vec![source.clone()]));
    let mut talk = holding(posted);
    let read = talk.message(1).blocks;
    assert_eq!(typed_text(&read), text);
    let one = text.replace("due", "due on Friday");
    let other = text.replace("the plan[", "the new plan[");
    talk.ok(&BO, edit_over(parse_message(&one), read.clone()));
    talk.ok(&BO, edit_over(parse_message(&other), read));
    let both = one.replace("the plan[", "the new plan[");
    assert_eq!(stands(&talk), (both, 2));
    let row = talk.message(1);
    assert!(matches!(row.blocks[0], Block::Details { .. }));
    assert_eq!(crate::citations::sources(&row.blocks), [source]);
}

#[test]
fn the_edit_older_apps_send_does_what_it_did() {
    let mut talk = saying(POSTED);
    talk.ok(&BO, over("We meet on Tuesday in the hall", POSTED));
    talk.ok(&BO, edit(1, "We meet on Friday"));
    assert_eq!(stands(&talk), ("We meet on Friday".to_owned(), 2));
}

#[test]
fn an_edit_shows_from_the_nodes_prediction_whichever_op_carries_it() {
    let shown = <crate::Conversations as ::program::Program>::FLUSHES;
    for op in ["Edit", "EditOver"] {
        assert!(shown.contains(&op), "{op}");
    }
}

#[test]
fn an_edit_of_a_message_deleted_meanwhile_is_refused_and_brings_nothing_back() {
    let mut talk = saying(POSTED);
    talk.ok(&BO, delete(1));
    let edited = talk.refused(&BO, over("We meet on Tuesday", POSTED));
    assert_eq!(edited, code::WRONG_STATE);
    assert!(talk.message(1).deleted);
}

#[test]
fn a_reaction_off_a_deleted_message_is_already_so_and_one_put_on_it_is_refused() {
    let mut talk = saying(POSTED);
    talk.ok(&CY, react(1, "👍", true));
    talk.ok(&BO, delete(1));
    talk.ok(&CY, react(1, "👍", false));
    assert_eq!(talk.refused(&CY, react(1, "👍", true)), code::WRONG_STATE);
    assert!(talk.message(1).reactions.is_empty());
}
