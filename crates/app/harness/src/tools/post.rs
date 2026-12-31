//! `post`, by which an agent speaks as itself: a message at a conversation's place, with the files it
//! attaches and the screens it draws, taken back where the reply that makes it starts over.
use ::program::within::{Sealed, filler};
use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx, invalid};
use borsh_json::Interface;
use files_trait::Node;
use harness_contract::post_input::{At, POST, message_id};
use identity_role::AccountNumber;
use messaging_trait::{Address, Attachment, Block, Citation, Message, Op, Said, parse_message};
use sealed_answers_trait::AnswerSealed;
use serde::Deserialize;
use serde_json::{Value, json};

use super::files::{resolved, snapshot, stat};
use super::turn_end::ENDS_TURN;
use super::{Run, Seat, Tool, Undo, Write, object};
use crate::place_names::now_named;
use crate::schema::schema_of;

#[derive(Deserialize)]
struct PostInput {
    at: At,
    text: Option<String>,
    reply_to: Option<u64>,
    #[serde(default)]
    citations: Vec<Citation>,
    #[serde(default)]
    attachments: Vec<AttachmentInput>,
}

#[derive(Deserialize)]
struct AttachmentInput {
    path: String,
    snapshot: Option<String>,
    content_type: String,
}

#[derive(Deserialize)]
#[serde(try_from = "PostInput")]
pub(crate) struct PostArgs {
    at: Address,
    text: String,
    reply_to: Option<u64>,
    citations: Vec<Citation>,
    attachments: Vec<AttachmentInput>,
}

impl TryFrom<PostInput> for PostArgs {
    type Error = String;

    fn try_from(input: PostInput) -> Result<Self, String> {
        let Some(text) = input.text else {
            return Err("a post gives text".into());
        };
        Ok(PostArgs {
            at: input.at.address(),
            text,
            reply_to: input.reply_to,
            citations: input.citations,
            attachments: input.attachments,
        })
    }
}

fn shaped(args: &PostArgs) -> Vec<Block> {
    messaging_trait::citations::normalize(&parse_message(&args.text), &args.citations)
}

fn screen_source(block: &Block) -> Option<&str> {
    match block {
        Block::Code {
            lang: Some(lang),
            text,
        } if json_render_spec::is_fence(lang) => Some(text),
        _ => None,
    }
}

/// Refuses a post whose screen does not read whole, or asks what the program it names, as
/// `interface_of` reads it, would not take from `author`. Nothing is asked: what its author may not
/// read, a reader may.
fn screens_read(
    blocks: &[Block],
    author: AccountNumber,
    interface_of: impl Fn(&str) -> Result<Interface, Error>,
) -> Result<(), Error> {
    let interface_of = |program: &str| interface_of(program).map_err(|refusal| refusal.message);
    let mut said = Vec::new();
    for (index, source) in blocks.iter().filter_map(screen_source).enumerate() {
        let block = format!("{} block {}", json_render_spec::FENCE, index + 1);
        for issue in json_render_spec::judge(source, Some(author), interface_of) {
            let place = match issue.element.is_empty() {
                true => block.clone(),
                false => format!("{block}, element {}", issue.element),
            };
            said.push(format!("{place}: {}", issue.message));
        }
    }
    match said.is_empty() {
        true => Ok(()),
        false => Err(invalid(format!(
            "nothing was posted, since a screen in the text does not read: {}",
            said.join("; ")
        ))),
    }
}

fn text_schema() -> Value {
    let components: Vec<&str> = json_render_spec::CATALOG
        .iter()
        .map(|component| component.name)
        .collect();
    let extended: Vec<String> = json_render_spec::EXTENDED
        .into_iter()
        .filter_map(json_render_spec::component)
        .map(json_render_spec::Component::signature)
        .collect();
    let description = format!(
        "the message, in Markdown. A fenced block whose language is `mermaid` draws as its \
         diagram, here and in a page. One whose language is `{}` holds json-render {} \
         JSON, which readers see drawn as a screen in its place: {{\"root\": \"<key>\", \
         \"elements\": {{\"<key>\": {{\"type\": \"<component>\", \"props\": {{..}}, \
         \"children\": [\"<key>\", ..]}}}}, \"state\": {{..}}}}. Its components: {}. These \
         take props of ours beside json-render's: {} To show present values, put beside `state` \
         \"queries\": {{\"/rows\": {{\"program\": \"<program id>\", \"query\": <as \
         network_query takes it>, \"at\": \"/tasks/items\", \"each\": [{{\"$item\": \
         \"title\"}}, {{\"$item\": \"now\"}}]}}}}: whoever reads the post asks it as \
         themselves, sees what they may read, and sees it change. The key is the path of `state` \
         the answer stands at, read like any other, as {{\"$state\": \"/rows\"}}; `at` is the \
         part of the reply to take, as network_query answers it; `each`, for a list, is what each \
         item becomes, from {{\"$item\": \"<field>\"}}, {{\"$index\": true}} and \
         {{\"$template\": \"${{<field>}}\"}}; and \"$me\" in a query is the reader's own \
         account number. What `state` holds at that path is drawn until the answer comes and is as \
         public as the rest of the post, so leave it out where the value is not yours to publish or \
         the query says \"$me\". An element that reads an answer, and all under it, opens no link \
         and sends no op. A post whose screen does not read whole, names what the catalog lacks, or \
         asks what its program would not take, is refused saying why.",
        json_render_spec::FENCE,
        json_render_spec::VERSION,
        components.join(", "),
        extended.join(" "),
    );
    json!({ "type": "string", "description": description })
}

fn attached(
    ctx: &QueryCtx,
    seat: &Seat,
    files_named: &[AttachmentInput],
) -> Result<Vec<Block>, Error> {
    let mut blocks = Vec::new();
    for named in files_named {
        let at = snapshot(&named.snapshot)?;
        let Some(BlobId::Sha256(snapshot)) = resolved(ctx, seat.agent, at)? else {
            return Err(invalid(format!(
                "{} names no sha256 snapshot of files",
                named.path
            )));
        };
        let at = BlobId::Sha256(snapshot);
        let entry = stat(ctx, seat.agent, &named.path, Some(&at))?;
        let Some(Node::File { size, .. }) = entry.map(|entry| entry.node) else {
            return Err(invalid(format!("no file at {} to attach", named.path)));
        };
        let name = named.path.rsplit('/').next().unwrap_or_default().to_owned();
        let file = Attachment {
            content_type: named.content_type.clone(),
            name,
            path: named.path.clone(),
            size,
            snapshot,
        };
        blocks.push(Block::Attachment(file));
    }
    Ok(blocks)
}

struct Placed {
    at: Address,
    blocks: Vec<Block>,
}

fn placed(ctx: &QueryCtx, seat: &Seat, args: PostArgs) -> Result<Placed, Error> {
    let mut blocks = shaped(&args);
    screens_read(&blocks, seat.agent, |program| schema_of(ctx, program))?;
    blocks.extend(attached(ctx, seat, &args.attachments)?);
    Ok(Placed {
        at: crate::timelines::thread_at(args.at, args.reply_to),
        blocks,
    })
}

fn moved_id(own: &str) -> String {
    format!("{own}-moved")
}

fn saying(message_id: String, placed: Placed) -> Op {
    Op::Post(messaging_trait::Post {
        at: placed.at,
        message_id,
        said: Said::Blocks(placed.blocks),
        author: None,
    })
}

fn sent(ctx: &QueryCtx, op: &Op) -> Result<Write, Error> {
    to_its_keeper(ctx, Sealed::of::<Op>(op))
}

fn to_its_keeper(ctx: &QueryCtx, said: Sealed) -> Result<Write, Error> {
    Ok(Write {
        target: filler::<Op>(ctx)?,
        payload: said.bytes(),
        rollback: false,
    })
}

fn deleted(ctx: &QueryCtx, message_id: String) -> Result<Write, Error> {
    sent(ctx, &Op::Delete { message_id })
}

/// The writes that make a call's message say what is placed, none when it already does. Where another
/// one stands, begun by a reply that started over, a second message takes its place.
fn placing(ctx: &ExecCtx, seat: &Seat, placed: Placed) -> Result<Vec<Write>, Error> {
    let own = message_id(seat.thread, seat.call);
    let Some(standing) = standing(ctx, seat, &own)? else {
        return Ok(vec![sent(ctx, &saying(own, placed))?]);
    };
    let there = crate::place_names::address(ctx, placed.at.clone())?;
    let says_it = standing.at == there && standing.blocks == placed.blocks;
    if says_it {
        return Ok(Vec::new());
    }
    let moved = moved_id(&own);
    Ok(vec![deleted(ctx, own)?, sent(ctx, &saying(moved, placed))?])
}

fn standing(ctx: &QueryCtx, seat: &Seat, message_id: &str) -> Result<Option<Message>, Error> {
    let said = crate::messages::said_to(ctx, seat.agent, message_id)?;
    Ok(said.filter(|said| !said.deleted))
}

fn unpost(ctx: &ExecCtx, seat: &Seat) -> Result<Undo, Error> {
    let own = message_id(seat.thread, seat.call);
    let mut writes = Vec::new();
    for id in [moved_id(&own), own] {
        if standing(ctx, seat, &id)?.is_some() {
            writes.push(deleted(ctx, id)?);
        }
    }
    let was_handed_on = writes.is_empty();
    Ok(match was_handed_on {
        true => Undo::Stays,
        false => Undo::Writes(writes),
    })
}

/// Posts the text a turn of an encrypted talk ended on as it was encrypted.
fn answered_encrypted(ctx: &ExecCtx, seat: &Seat, args: PostArgs) -> Result<Run, Error> {
    let message_id = message_id(seat.thread, seat.call);
    if standing(ctx, seat, &message_id)?.is_some() {
        return Ok(Run::Done(json!({ "ok": true })));
    }
    let said = sealed_answers_trait::answering(AnswerSealed {
        resource: now_named(ctx, &args.at.resource)?,
        message_id,
        words: args.text,
    });
    Ok(Run::Write(vec![to_its_keeper(ctx, said)?]))
}

/// A post for a later time, as the program it goes to words it: whoever lists the booked run reads it so.
pub(super) fn booked(
    ctx: &QueryCtx,
    seat: &Seat,
    args: PostArgs,
) -> Result<(ProgramId, Vec<u8>), Error> {
    let message_id = format!("{}-booked", message_id(seat.thread, seat.call));
    let keeper = filler::<Op>(ctx)?;
    let op = saying(message_id, placed(ctx, seat, args)?);
    let payload = deeds_trait::in_its_own(ctx, &keeper, &op)?;
    Ok((keeper, payload))
}

pub(super) fn booked_schema() -> Value {
    let mut post = object(
        json!({
            "at": at_schema(),
            "reply_to": reply_to_schema(),
            "text": { "type": "string", "description": "the message, in Markdown, as the post tool takes it" },
        }),
        &["at", "text"],
    );
    post["description"] =
        json!("instead of program and op: a message you post then, as the post tool posts one now");
    post
}

fn reply_to_schema() -> Value {
    json!({ "type": "integer", "description": "the seq of the message whose thread this replies in; left out where that thread is buried" })
}

fn at_schema() -> Value {
    json!({
        "type": "object",
        "description": "where it posts: a resource and the parts inside it (anchor, empty for the resource's own conversation); a chat channel is {\"resource\": {\"program\": \"ducktape-industries/chat\", \"kind\": \"room\", \"id\": \"<channel id>\"}}",
        "properties": {
            "resource": {
                "type": "object",
                "properties": {
                    "program": { "type": "string" },
                    "kind": { "type": "string" },
                    "id": { "type": "string" }
                },
                "required": ["program", "kind", "id"],
                "additionalProperties": false
            },
            "anchor": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "kind": { "type": "string" },
                        "id": { "type": "string" }
                    },
                    "required": ["kind", "id"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["resource"],
        "additionalProperties": false
    })
}

macro_rules! posting {
    () => {
        "A chat thread is buried 10 minutes after a person last wrote in it, or after its first \
         post if no person wrote. \
         Send the parts of one answer one right after the other in one reply, with no other call \
         between. Elsewhere, including comments on a page block, it takes 5 newer posts at the \
         top level since a person last wrote there. A post in a buried thread is refused: post \
         at the top level with the thread's link in the text, which counts as said in it. In a \
         room with people in it one conversation of yours talks, the one that hears what is said \
         there, so that whoever answers it is answered by one that knows the talk; and a thread \
         anywhere is whose of them wrote there first. What you write for a place where another \
         of yours talks isn't posted by you: that one gets it whole, with its files, and says it \
         there as its own. So write it as the words that are to stand there, once. `at` names \
         the place as conversations does: a chat channel is {\"resource\": {\"program\": \
         \"ducktape-industries/chat\", \"kind\": \"room\", \"id\": \"<channel id>\"}}, and any \
         other place (a page, a block of it) is the `post at` its heard message names. Markdown \
         works; `<@N>` mentions account N, and `@name` mentions the one account named so. In a \
         room `@all`, `@everyone` or `@channel` calls every person in it and `@here` those in \
         the app now; no other word calls a group, and `@agents` or `@here` wakes its agents \
         only where a person writes it, so tag each agent you want an answer from. A mention \
         calls that account, wherever in the prose it stands; inside code it is only text. A \
         person's phone lights up only for a message that mentions them or calls everyone, and \
         for one in a direct room with them; `@here` shows where the app is open. Anyone else, \
         people in the thread included, finds it when they next open the app, unless they chose \
         to be alerted to more. To write about someone without calling them, as a record or a \
         quote does, write their name without the @. The message is yours, and the place's \
         program allows it where it allows your account. A file of files goes under the text as \
         an attachment (attachments: its path, its snapshot or the newest, and its content \
         type). Figures, comparisons, status and charts read better drawn than told: a fenced \
         block in `text` draws as a screen of cards, tables, metrics and graphs, as `text` says. \
         It lands whole once you finish it, and your draft shows where it goes as soon as at and \
         reply_to are given, then its text as you write it, so give at and reply_to before text. \
         A post wakes every agent it tags, and each then owes an answer, so tag only whom you \
         want one from; one that tags no agent hands the turn back to each agent whose tag gave \
         you a turn there, if any did, and to no one else: an agent hears you in a direct room \
         with it too only where you tag it."
    };
}

pub(super) const IN_WHOLE_TURNS: &str = concat!(
    "For a different thread or place, not to acknowledge or answer here. Your final text is posted \
     for you and closes what you owe here. For another waiting message, give its `at` and `owed`, \
     and `reply_to` its thread's root (the message itself at a top level that keeps threads). For \
     a new message, omit `owed`. ",
    posting!()
);

pub(crate) struct Post;

impl Tool for Post {
    const NAME: &'static str = POST;
    const DOING: &'static str = "posting";
    const ICON: &'static str = "send";
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Nil;
    const DESCRIPTION: &'static str = concat!(
        "Post a message at a conversation's place, or a reply in a message's thread there. It \
         only adds a new message: changing or deleting one, saving one or taking a question on \
         is an op of conversations' own (network_call), done before you say that it is. Only \
         whoever reads that place sees it, so `at` is where the words are for: an answer goes \
         where you were asked, and words for someone else to a room they sit in or your direct \
         room with them (chat create_dm_channel), without `owed`. ",
        posting!(),
        " A call runs as soon as it is written, while the rest of the turn is still being \
         written, so tell the person who asked, where they asked, that you are on it, never that \
         it is done while the call that does it has no answer, before you read anything, put the \
         calls that do the work after it, words they asked you to say elsewhere among them, and \
         post what came of it once it is known. Where the rest waits on someone else, say there \
         what you found so far and whom you wait on before the turn ends. Answer an agent's \
         message once, with the result, when the work is done: only your first post there goes \
         back to that agent untagged."
    );
    const WRITES: bool = true;
    type Args = PostArgs;

    fn schema() -> Value {
        object(
            json!({
                "at": at_schema(),
                "reply_to": reply_to_schema(),
                "text": text_schema(),
                "citations": {
                    "type": "array",
                    "description": "Sources for [^reference] in text. Carry recorded source titles and URLs; a provider turn ID alone is not a URL. Omit unavailable sources or set source to null.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "reference": { "type": "string" },
                            "source": { "anyOf": [
                                { "type": "null" },
                                { "type": "object", "properties": {
                                    "title": { "type": "string" },
                                    "url": { "type": "string" }
                                }, "required": ["title", "url"], "additionalProperties": false }
                            ] }
                        },
                        "required": ["reference"],
                        "additionalProperties": false
                    }
                },
                "attachments": {
                    "type": "array",
                    "description": "files of files placed under the text, each by its path, the snapshot it is read at (the newest if omitted) and its content type, such as text/html for a design board; harness reads each one's size and names it by its last path segment",
                    "items": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "snapshot": { "type": "string", "description": "a snapshot id (64 hex digits); the newest if omitted" },
                            "content_type": { "type": "string" }
                        },
                        "required": ["path", "content_type"],
                        "additionalProperties": false
                    }
                },
                "owed": crate::owed::schema(),
                ENDS_TURN: { "type": "boolean", "description": "true where nothing is left for you to do after these words: your turn ends with them. false where you go on, as after a first word that you are on it: you are asked again, as after any other call" },
            }),
            &["at", ENDS_TURN],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: PostArgs) -> Result<Run, Error> {
        let answers_a_talk =
            crate::light::is_answer(seat.call) && crate::talks::is_talk(ctx, seat.thread);
        if answers_a_talk {
            return answered_encrypted(ctx, seat, args);
        }
        let writes = placing(ctx, seat, placed(ctx, seat, args)?)?;
        match writes.is_empty() {
            true => Ok(Run::Done(json!({ "ok": true }))),
            false => Ok(Run::Write(writes)),
        }
    }

    fn void(ctx: &ExecCtx, seat: &Seat) -> Result<Undo, Error> {
        unpost(ctx, seat)
    }
}

#[cfg(test)]
mod tests {
    use ::program::schema::interface;

    use super::*;
    use crate::agents::chat_at;

    #[test]
    fn the_post_tool_teaches_chat_by_its_contract_id() {
        let taught = [Post::DESCRIPTION.to_owned(), Post::schema().to_string()];
        let at = serde_json::to_string(&chat::room("<channel id>")).unwrap();
        assert_eq!(chat_at(chat::PROGRAM), format!("{{\"resource\": {at}}}"));
        for text in taught {
            let named = format!("\\\"program\\\": \\\"{}\\\"", chat::PROGRAM);
            let spelled = format!("\"program\": \"{}\"", chat::PROGRAM);
            assert!(text.contains(&named) || text.contains(&spelled), "{text}");
        }
    }

    #[test]
    fn the_post_tool_names_the_json_render_fence_alone_and_every_component_it_may_hold() {
        let taught = Post::schema().to_string();
        assert!(taught.contains("whose language is `json-render` holds"));
        let mut words = taught.split(|letter: char| !letter.is_alphanumeric());
        assert!(!words.any(|word| word == "spec"), "{taught}");
        for component in json_render_spec::CATALOG {
            assert!(taught.contains(component.name), "{}", component.name);
        }
        let text = text_schema();
        let said = text["description"].as_str().unwrap();
        for name in json_render_spec::EXTENDED {
            let signature = json_render_spec::component(name).unwrap().signature();
            assert!(said.contains(&signature), "{name}");
        }
    }

    fn refusal(text: &str) -> Option<String> {
        let blocks = conversations::parse_message(text);
        let section = borsh::to_vec(&interface::<chat::Chat>()).unwrap();
        let read = screens_read(&blocks, 7, |program| match program == chat::PROGRAM {
            true => Ok(Interface::read(&section).unwrap()),
            false => Err(invalid(format!("no program {program} runs"))),
        });
        read.err().map(|error| error.message)
    }

    #[test]
    fn a_post_that_asks_is_refused_where_its_program_would_not_take_it() {
        let asking = |question: Value| {
            let screen = json!({
                "root": "t",
                "elements": {"t": {"type": "Text", "props": {"text": {"$state": "/name"}}}},
                "queries": {"/name": question},
            });
            refusal(&format!("```json-render\n{screen}\n```\n"))
        };
        let channel = json!({"channel": {"channel_id": "general"}});
        let name = "/channel/channel/name";
        let good = json!({"program": chat::PROGRAM, "query": channel, "at": name});
        assert_eq!(asking(good), None);
        let begins = |question: Value, why: &str| {
            let said = asking(question);
            let named = format!("json-render block 1: queries /name: {why}");
            assert!(
                said.as_ref().is_some_and(|said| said.contains(&named)),
                "{said:?}"
            );
        };
        let nowhere = json!({"program": "nowhere", "query": channel});
        begins(nowhere, "no program nowhere runs");
        let no_query = json!({"program": chat::PROGRAM, "query": {"chanel": {}}});
        begins(no_query, "at query: there is no variant named chanel");
        let no_field = json!({"program": chat::PROGRAM, "query": channel, "at": "/channel/nome"});
        begins(no_field, "at reply.channel");
    }

    #[test]
    fn a_post_whose_screen_does_not_read_is_refused_saying_why() {
        let unknown = concat!(
            "This week:\n\n```json-render\n",
            "{\"root\":\"a\",\"elements\":{\"a\":{\"type\":\"Marquee\",\"props\":{}}}}\n```\n",
        );
        let marquee = "json-render block 1, element a: Marquee is not a component of the catalog";
        assert!(refusal(unknown).is_some_and(|said| said.contains(marquee)));
        let under_its_earlier_name = unknown.replace("```json-render", "```spec");
        assert_eq!(refusal(&under_its_earlier_name), refusal(unknown));
        let cut = "```json-render\n{\"root\":\"a\",\"elements\":{\n```\n";
        let not_whole = "json-render block 1: the JSON is not whole";
        assert!(refusal(cut).is_some_and(|said| said.contains(not_whole)));
        let drawn = concat!(
            "```json-render\n{\"root\":\"t\",\"elements\":{\"t\":",
            "{\"type\":\"Text\",\"props\":{\"text\":\"hi\"}}}}\n```\n",
        );
        assert_eq!(refusal(drawn), None);
        assert_eq!(refusal("```json\n{\"root\":\n```\n"), None);
    }
}
