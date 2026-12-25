//! reword over `program::MockHost`: the words found once in a block give way to the ones asked,
//! what stands beside them stays, and the block is answered as it then reads.
use ::program::{Env, Error, MockHost, Program, QueryCtx};
use identity_contract::mock::{HostIdentity as _, Roster};
use identity_contract::{Kind as Whose, Profile};

use crate::*;

const ADA: u64 = 1;
const BO: u64 = 2;
const PAGE: PageId = 7;
const LINE: BlockId = 11;

fn send(host: &MockHost, account: u64, height: u64, op: Op) -> Result<(), Error> {
    let env = Env {
        height,
        roles: MockHost::roles_with(notifications_contract::ROLE, attribution::PROGRAM),
        ..MockHost::env(PROGRAM).signed([account as u8; 32], Some(account))
    };
    Pages::execute(&host.exec(env), op)
}

fn page_saying(kind: Kind, text: &str, marks: Vec<Marked>) -> MockHost {
    let host = MockHost::default();
    let accounts = [(ADA, "Ada"), (BO, "Bo")];
    let profiles = accounts.map(|(number, name)| Profile {
        number,
        name: name.into(),
        kind: Whose::User,
    });
    host.identity(Roster::from(profiles.to_vec()));
    let made = Op::CreatePage {
        page: PAGE,
        place: Place::Shared,
        parent: None,
        title: "Launch".into(),
    };
    send(&host, ADA, 1, made).unwrap();
    let line = BlockEdit::Insert {
        block: LINE,
        parent: None,
        after: None,
        kind,
        text: text.into(),
        marks,
    };
    let edit = Op::Edit {
        page: PAGE,
        tag: 0,
        edits: vec![line],
    };
    send(&host, ADA, 2, edit).unwrap();
    host.take_emissions();
    host.take_output();
    host
}

fn reworded(host: &MockHost, account: u64, changes: &[(&str, &str)]) -> Result<String, Error> {
    let changes = changes.iter().map(|(find, with)| Rewording {
        block: LINE,
        find: (*find).into(),
        with: (*with).into(),
    });
    let op = Op::Reword {
        page: PAGE,
        tag: 5,
        changes: changes.collect(),
    };
    send(host, account, 3, op)?;
    let read: Vec<String> = abi::decode(&host.take_output()).unwrap();
    Ok(read.last().unwrap().clone())
}

fn line(host: &MockHost) -> PageBlock {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let asked = Query::Blocks {
        page: PAGE,
        list: PageRequest::every(),
    };
    let Reply::Blocks(page) = Pages::query(&ctx, asked).unwrap() else {
        panic!()
    };
    (page.items.into_iter())
        .find(|block| block.id == LINE)
        .unwrap()
}

fn marked(start: u32, end: u32, style: Style) -> Marked {
    Marked { start, end, style }
}

#[test]
fn the_words_found_give_way_and_the_style_beside_them_stays() {
    let noon = marked(24, 28, Style::Strong);
    let host = page_saying(Kind::Paragraph, "We launch on 3 March at noon.", vec![noon]);
    let read = reworded(
        &host,
        ADA,
        &[
            (
                "We launch on 3 March at noon",
                "We launch on 12 March at noon",
            ),
            ("launch", "open"),
        ],
    );
    assert_eq!(read.unwrap(), "We open on 12 March at **noon**.");
    let line = line(&host);
    assert_eq!(line.text, "We open on 12 March at noon.");
    assert_eq!(line.marks, [marked(23, 27, Style::Strong)]);
}

#[test]
fn letters_of_many_bytes_are_found_as_they_are_written() {
    let host = page_saying(Kind::Paragraph, "회의는 3월 3일, 장소는 홀", Vec::new());
    let read = reworded(
        &host,
        ADA,
        &[("3월 3일", "**3월 12일**"), (", 장소는 홀", "")],
    );
    assert_eq!(read.unwrap(), "회의는 **3월 12일**");
    assert_eq!(line(&host).text, "회의는 3월 12일");
}

#[test]
fn standing_words_are_made_bold_and_nothing_is_written_twice() {
    let host = page_saying(Kind::Bullet { indent: 0 }, "Hall 5,000 won", Vec::new());
    let read = reworded(&host, ADA, &[("5,000", "**5,000**")]);
    assert_eq!(read.unwrap(), "Hall **5,000** won");
    assert_eq!(line(&host).rev, 1);
    let again = reworded(&host, BO, &[("5,000", "**5,000**")]);
    assert_eq!(again.unwrap(), "Hall **5,000** won");
    assert_eq!(line(&host).rev, 1);
}

#[test]
fn a_to_do_is_answered_with_its_box_which_words_do_not_tick() {
    let host = page_saying(Kind::Todo { indent: 0 }, "Book the venue", Vec::new());
    let read = reworded(&host, ADA, &[("the venue", "the hall")]);
    assert_eq!(read.unwrap(), "- [ ] Book the hall");
    let tick = BlockEdit::SetChecked {
        block: LINE,
        checked: true,
    };
    let tick = Op::Edit {
        page: PAGE,
        tag: 6,
        edits: vec![tick],
    };
    send(&host, ADA, 4, tick).unwrap();
    host.take_output();
    let read = reworded(&host, ADA, &[("the hall", "the barn")]);
    assert_eq!(read.unwrap(), "- [x] Book the barn");
}

#[test]
fn new_words_take_the_style_of_the_ones_they_replace() {
    let day = marked(3, 10, Style::Strong);
    let host = page_saying(Kind::Paragraph, "on 3 March", vec![day]);
    let read = reworded(&host, ADA, &[("on 3 March", "on 12 March")]);
    assert_eq!(read.unwrap(), "on **12 March**");
    let to = |url: &str| Style::Link(url.into());
    let host = page_saying(
        Kind::Paragraph,
        "see plan",
        vec![marked(4, 8, to("https://a.b"))],
    );
    let read = reworded(&host, ADA, &[("plan", "budget")]);
    assert_eq!(read.unwrap(), "see [budget](https://a.b)");
    let moved = reworded(&host, ADA, &[("budget", "[budget](https://c.d)")]);
    assert_eq!(moved.unwrap(), "see [budget](https://c.d)");
    assert_eq!(line(&host).marks, [marked(4, 10, to("https://c.d"))]);
}

#[test]
fn a_mention_put_in_tells_its_account_and_one_that_stands_stays_whole() {
    let host = page_saying(Kind::Paragraph, "Someone brings chairs", Vec::new());
    let read = reworded(&host, ADA, &[("Someone brings", "<@2> brings")]);
    assert_eq!(read.unwrap(), "<@2> brings chairs");
    let told = (host.take_emissions().iter())
        .filter(|message| message.target == attribution::PROGRAM)
        .count();
    assert_eq!(told, 1);
    let read = reworded(&host, ADA, &[("Bo brings chairs", "Bo brings tables")]);
    assert_eq!(read.unwrap(), "<@2> brings tables");
    let refused = reworded(&host, ADA, &[("Bo brings", "Mina brings")]).unwrap_err();
    assert!(
        refused.message.contains("a part of the mention"),
        "{refused:?}"
    );
}

#[test]
fn words_that_stand_twice_or_not_at_all_are_refused() {
    let host = page_saying(Kind::Paragraph, "tea at 3, cake at 3", Vec::new());
    for (find, why) in [
        ("at 3", "more than once"),
        ("coffee", "holds no"),
        ("", "more than once"),
    ] {
        let refused = reworded(&host, ADA, &[(find, "at 4")]).unwrap_err();
        assert!(refused.message.contains(why), "{find:?}: {refused:?}");
    }
    assert_eq!(line(&host).text, "tea at 3, cake at 3");
}

#[test]
fn code_takes_the_words_as_they_are_typed() {
    let code = Kind::Code { lang: "c".into() };
    let host = page_saying(code, "int *a = b;", Vec::new());
    let read = reworded(&host, ADA, &[("= b", "= *b * *c")]);
    assert_eq!(read.unwrap(), "int *a = *b * *c;");
    assert!(line(&host).marks.is_empty());
}
