//! What a view asks and sends by a trait goes to whichever program fills the trait's role, and a read
//! made of it runs again once the role changes hands.
use std::cell::RefCell;
use std::rc::Rc;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::crosspond::Version;
use program::within::{ByTrait, Within};
use serde::{Deserialize, Serialize};

use super::Seat;
use crate::methods::{Capability, NamedQuery, NamedSubmit, Submitted, encode};
use crate::testing::TestAppContext;
use crate::{Context, Ended, IntoElement, ParentElement, Render, Reread, View, Window};

const POSTS: &str = "posts";

pub type Posts = ByTrait<Send>;

#[derive(Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act)]
#[act(Posts)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Send {
    Letter { text: String } = 0,
}

#[derive(Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask)]
#[ask(Posts)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Wonder {
    #[ask(Told::Letters(u64))]
    Letters { of: u64 } = 0,
}

#[derive(Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Told {
    Letters(u64) = 0,
}

impl Within for Send {
    const NAME: &'static str = POSTS;
    const VERSIONS: &'static [Version] = &[];
    type Query = Wonder;
    type Reply = Told;

    fn records() -> &'static [&'static [u8]] {
        &[]
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Desk {
    #[serde(skip)]
    letters: Reread<u64>,
    #[serde(skip)]
    posts: Seat,
}

impl View for Desk {
    const NAME: &'static str = "Desk";
    const CAPABILITIES: &'static [Capability] = &[Capability::Program, Capability::Op];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow_seat(self, POSTS, |desk| &mut desk.posts, |_, _| {});
        cx.stand(
            self,
            |desk| &mut desk.letters,
            ask::Letters { of: 7 },
            |letters| letters,
            |_, _| {},
        );
    }
}

impl Render for Desk {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let letters = match self.letters.ready() {
            Some(letters) => letters.to_string(),
            None => "no".to_owned(),
        };
        let by = match self.posts.stands_empty() {
            true => "nobody at all",
            false => self.posts.program().unwrap_or("nobody"),
        };
        crate::div().child(format!("{letters} letters by {by}"))
    }
}

fn network() -> TestAppContext {
    let cx = TestAppContext::new();
    cx.host().handle::<NamedQuery>(|call| {
        let sealed = program::implements::Called::sealed(POSTS, &Wonder::Letters { of: 7 });
        assert_eq!(
            call.body, sealed,
            "as the trait has it, and no op of the program's own"
        );
        let letters = match call.target.as_str() {
            "acme/post" => 3,
            "duck/mail" => 5,
            other => panic!("{other} fills no role"),
        };
        Ok(encode(&Told::Letters(letters)))
    });
    cx
}

#[test]
fn a_question_by_a_trait_goes_to_whichever_program_fills_the_role() {
    let mut cx = network();
    let _desk = cx.open::<Desk>();
    cx.run_until_parked();
    assert!(
        cx.has_text("no letters by nobody at all"),
        "{:?}",
        cx.texts()
    );
    for (fills, reads) in [
        ("acme/post", "3 letters by acme/post"),
        ("duck/mail", "5 letters by duck/mail"),
    ] {
        cx.host().fills(POSTS, Some(fills));
        cx.run_until_parked();
        assert!(cx.has_text(reads), "{:?}", cx.texts());
    }
}

#[test]
fn an_op_of_a_trait_goes_to_the_program_at_the_role_and_nowhere_where_none_is() {
    let mut cx = network();
    cx.host().handle::<NamedSubmit>(|_| {
        Ok(Submitted::Applied {
            frame: [0; 32],
            until: 9,
            output: Vec::new(),
        })
    });
    let desk = cx.open::<Desk>();
    let ended: Rc<RefCell<Vec<Ended>>> = Rc::default();
    let write = |cx: &mut TestAppContext| {
        let told = ended.clone();
        cx.update(&desk, |_, _, cx| {
            let sent = cx.host().act(act::Letter {
                text: "hello".to_owned(),
            });
            cx.spawn(async move |_, _| {
                let ended = sent.await;
                told.borrow_mut().push(ended);
            })
            .detach();
        });
        cx.run_until_parked();
    };
    write(&mut cx);
    cx.host().fills(POSTS, Some("acme/post"));
    write(&mut cx);
    let ended = ended.borrow();
    assert!(matches!(&ended[0], Ended::Unsent(why) if why.message.contains(POSTS)));
    assert_eq!(ended[1], Ended::Applied(Vec::new()));
    let sent = cx.host().requests::<NamedSubmit>();
    let [sent] = sent.as_slice() else {
        panic!("one op was sent: {sent:?}");
    };
    assert_eq!(sent.target, "acme/post");
    let hello = Send::Letter {
        text: "hello".to_owned(),
    };
    let sealed = program::implements::Called::sealed(POSTS, &hello);
    assert_eq!(sent.body, sealed);
}

#[test]
fn an_op_sent_to_the_program_that_keeps_its_thing_goes_there_whoever_fills_the_role_by_now() {
    let mut cx = network();
    cx.host().handle::<NamedSubmit>(|_| {
        Ok(Submitted::Applied {
            frame: [0; 32],
            until: 9,
            output: Vec::new(),
        })
    });
    cx.host().fills(POSTS, Some("duck/mail"));
    let desk = cx.open::<Desk>();
    cx.update(&desk, |_, _, cx| {
        let text = "hello".to_owned();
        let sent = cx.host().send_to("acme/post", act::Letter { text });
        cx.spawn(async move |_, _| {
            sent.await.expect("the program that keeps it takes it");
        })
        .detach();
    });
    cx.run_until_parked();
    let sent = cx.host().requests::<NamedSubmit>();
    let to: Vec<&str> = sent.iter().map(|sent| sent.target.as_str()).collect();
    assert_eq!(to, ["acme/post"]);
}
