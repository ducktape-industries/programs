//! Names an encrypted talk where the program that keeps it takes a name (`sealed-questions`): the input stays
//! encrypted, and harness hands it on as it came.
use ::program::implements::Called;
use ::program::{Error, ExecCtx, wrong_state};
use serde_json::{Value, json};

use super::{Answer, Run, Seat, Tool, object, write};

pub(crate) struct NameTalk;

impl Tool for NameTalk {
    const NAME: &'static str = "name_conversation";
    const DOING: &'static str = "naming the conversation";
    const ICON: &'static str = "tag";
    const OWN_AFFAIR: bool = true;
    const ANSWER: Answer = Answer::Nil;
    const STAYS_SEALED: bool = true;
    const DESCRIPTION: &'static str = "Name this conversation in a few words, encrypted as it is: they find it again by that name. Call it in the same reply as the text that answers them first, since your turn ends with it, and again only when what it is about has clearly changed. Once they name it themselves, the name is theirs.";
    const WRITES: bool = true;
    type Args = String;

    fn schema() -> Value {
        let name = json!({ "type": "string", "description": "what it is about, in their language, like: Dinner for Mina's birthday" });
        object(json!({ "name": name }), &["name"])
    }

    fn run(ctx: &ExecCtx, seat: &Seat, words: String) -> Result<Run, Error> {
        let at = crate::talks::takes_a_name(ctx, seat.thread)?
            .ok_or_else(|| wrong_state("nothing keeps a name for this conversation"))?;
        let target = at.program.clone();
        let name = sealed_questions_trait::Op::Name { at, words };
        Ok(write(
            target,
            Called::sealed(sealed_questions_trait::NAME, &name),
        ))
    }
}
