//! Tools over waits: the agent names one event (a height, a chat message, a forge ref
//! or change, a files path), answered like any call; the event wakes the conversation
//! once, as a message. The agent lists its waits and cancels one.
use ::program::{Error, ExecCtx, invalid, unexpected_reply};
pub(crate) use harness_contract::UntilArgs;

use serde::{Deserialize, Deserializer};

use serde_json::{Value, json};

use super::files::named_snapshot;
use super::{LISTED, Run, Seat, Tool, ahead, cursor_schema, next, object, page, write};

use crate::waits::{armed, waits, what};

use crate::{Op, PROGRAM, Seen, WaitFor, WaitRow};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum EventArgs {
    Height(u64),
    In(u64),
    Pod {
        name: String,
    },
    Message {
        channel: String,
        #[serde(default)]
        from: Option<u64>,
        #[serde(default)]
        mentions_me: bool,
        #[serde(default)]
        seen: Option<u64>,
    },
    Change {
        repo: String,
        n: u64,
        #[serde(default)]
        until: Option<UntilArgs>,
        #[serde(default)]
        seen: Option<ChangeSeen>,
    },
    Ref {
        repo: String,
        #[serde(rename = "ref")]
        reference: String,
        #[serde(deserialize_with = "named_or_null")]
        seen: Option<String>,
    },
    File {
        path: String,
        seen: String,
    },
    Status {
        repo: String,
        commit: String,
        #[serde(default)]
        context: Option<String>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeSeen {
    #[serde(deserialize_with = "named_or_null")]
    source: Option<String>,
    review: u64,
}

fn named_or_null<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    Option::deserialize(from)
}

fn waited(ctx: &ExecCtx, event: EventArgs) -> Result<(WaitFor, Option<Seen>), Error> {
    Ok(match event {
        EventArgs::Height(height) => (WaitFor::Height { height }, None),
        EventArgs::In(blocks) => {
            let height = ahead(ctx, blocks)?;
            (WaitFor::Height { height }, None)
        }
        EventArgs::Pod { name } => (WaitFor::Pod { name }, None),
        EventArgs::Message {
            channel,
            from,
            mentions_me,
            seen,
        } => {
            let event = WaitFor::Message {
                channel,
                from,
                mentions_me,
            };
            (event, seen.map(|seq| Seen::Message { seq }))
        }
        EventArgs::Change {
            repo,
            n,
            until: None,
            seen,
        } => {
            let seen = seen.ok_or_else(|| {
                invalid(
                    "a wait on a change's pushes and reviews names what you last read of it: seen { source, review }, its source_head and the id of the newest review you read (0 for none); with until it waits for the change's end alone and needs none",
                )
            })?;
            let seen = Seen::Change {
                source: seen.source,
                review: seen.review,
            };
            (WaitFor::Change { repo, n }, Some(seen))
        }
        EventArgs::Change {
            until: Some(_),
            seen: Some(_),
            ..
        } => {
            return Err(invalid(
                "a wait until a change ends hears no push and no review, so it takes no seen: leave out seen, or until",
            ));
        }
        EventArgs::Change {
            repo,
            n,
            until: Some(until),
            seen: None,
        } => {
            let until = until.into();
            (WaitFor::Settled { repo, n, until }, None)
        }
        EventArgs::Ref {
            repo,
            reference,
            seen,
        } => (
            WaitFor::Ref { repo, reference },
            Some(Seen::Ref { commit: seen }),
        ),
        EventArgs::File { path, seen } => {
            let snapshot = named_snapshot(&seen)?;
            (WaitFor::File { path }, Some(Seen::File { snapshot }))
        }
        EventArgs::Status {
            repo,
            commit,
            context,
        } => {
            let event = WaitFor::Status {
                repo,
                commit,
                context,
            };
            (event, None)
        }
    })
}

#[derive(Deserialize)]
pub(crate) struct ForArgs {
    event: EventArgs,
}

pub(crate) struct For;

fn repo_schema() -> Value {
    json!({ "type": "string", "description": "the forge repository, as forge_repos lists them" })
}

impl Tool for For {
    const NAME: &'static str = "wait_for";
    const DESCRIPTION: &'static str = "Wake this conversation once when an event happens. The event comes as one message saying what happened. Events: a `message` in a chat channel (only from one account with `from`, only one that mentions you, writes to you directly or reacts to your message with `mentions_me`; a reaction on your message counts as a message here; whoever writes it, even someone you don't otherwise hear); a forge `change` whose source branch moves, that is reviewed, or that is closed or merged (one already closed or merged is refused), or with `until` only once it is merged, closed or either, its pushes heard by nothing (a change that ends the other way still ends the wait, saying so), and either kind ends when forge takes the change out of a merge queue, saying why, at once if it was out before the wait and this conversation was not told; a forge `ref` that moves (a branch's name alone is its refs/heads/ ref); a forge commit's check that ends (`status`: passed, failed, errored or superseded), in one `context` as forge's statuses name it (like gates#tests) or in any, as a release or CI job reports its end (one whose checks have all ended is refused, so arm it after the push or dispatch that starts them); a block's `height` (later than the current one), or `in`, a number of blocks counted from the block this call runs in, which stays right however long the reply that makes the call took to come; a `file` of files that a commit changes (a file's bytes, mode or meta; anything below a directory; or the path being made or removed), which wakes you only if something writes it: wait on the event of what makes it, such as a run's end or a check, where there is one. What moves can move before the wait is armed, so a `ref`, a `file` and a `change` without `until` name in `seen` what you last read of it, and a `message` may: if it moved since, the wait ends at once, saying what moved (for a `message`, once the match is reached, a page of later messages a block). A message said to you where another of your conversations is bound is that one's, and leaves the wait. A message that arrives first wakes you as usual, and the wait stays. A wait is for what no call of yours brings: a call still running (a read, a shell command, a build) wakes this conversation by itself with its answer or its end, so with nothing to do before that, end the turn with no call. A block count beside it only wakes you with nothing learned. An armed wait does not ask you again until its event, so say what someone should hear, and start other work, in the same turn. Answers the wait's number, which wait_list shows and wait_cancel takes.";
    const WRITES: bool = true;
    const DOING: &'static str = "setting a wait";
    const ICON: &'static str = "hourglass";
    const OWN_AFFAIR: bool = true;
    const KIND: Option<crate::ToolKind> = None;
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Started;
    type Args = ForArgs;

    fn schema() -> Value {
        let message = object(
            json!({
                "channel": { "type": "string", "description": "the channel's id, as chat_channels lists them" },
                "from": { "type": "integer", "description": "only a message this account writes; anyone's if omitted" },
                "mentions_me": { "type": "boolean", "description": "only a message that mentions you, writes to you directly or reacts to your message" },
                "seen": { "type": "integer", "description": "the seq of the newest message you read there, replies included: the later ones are read a page a block, and the first read that matches ends the wait (a reaction made since does not); a match posted meanwhile may end it before an older one is read, so read back from this seq when each one matters; omitted, only a message written after the wait ends it" },
            }),
            &["channel"],
        );
        let change_seen = object(
            json!({
                "source": { "anyOf": [{ "type": "null" }, { "type": "string" }], "description": "the full commit its source was at (forge_change's source_head), or null if its branch was gone" },
                "review": { "type": "integer", "description": "the number of the newest review you read on it (its id in forge_change's reviews), or 0 for none: a later review by anyone else ends the wait at once" },
            }),
            &["source", "review"],
        );
        let change = object(
            json!({
                "seen": change_seen,
                "repo": repo_schema(),
                "n": { "type": "integer", "description": "the change's number" },
                "until": { "type": "string", "enum": ["merged", "closed", "either"], "description": "wake only when the change ends so, not when its source moves or it is reviewed; omitted, a push or a review wakes you too, and seen is required" },
            }),
            &["repo", "n"],
        );
        let reference = object(
            json!({
                "repo": repo_schema(),
                "ref": { "type": "string", "description": "a branch, like dev, or a whole ref, like refs/heads/dev" },
                "seen": { "anyOf": [{ "type": "null" }, { "type": "string" }], "description": "the full commit you last read that ref at, or null if there was none: a ref that is elsewhere by now ends the wait at once" },
            }),
            &["repo", "ref", "seen"],
        );
        let file = object(
            json!({
                "path": { "type": "string", "description": "an absolute path, like /shared/tools/warm-pod" },
                "seen": { "type": "string", "description": "the snapshot (64 hex digits) you last read the path at, whether or not it was there, as every files read, list and commit answers it: a commit that changed the path since ends the wait at once" },
            }),
            &["path", "seen"],
        );
        let status = object(
            json!({
                "repo": repo_schema(),
                "commit": { "type": "string", "description": "the commit's full id, as the push or dispatch that starts its checks names it" },
                "context": { "type": "string", "description": "one check's context, as forge's statuses name it (like gates#tests); any check's end if omitted" },
            }),
            &["repo", "commit"],
        );
        let event = json!({
            "type": "object",
            "description": "exactly one of these",
            "properties": {
                "message": message,
                "change": change,
                "ref": reference,
                "status": status,
                "height": { "type": "integer", "description": "the block to wake at, later than the current one" },
                "in": { "type": "integer", "minimum": 1, "description": "instead of height: how many blocks to wait, counted from the block this call runs in" },
                "file": file,
            },
            "minProperties": 1,
            "maxProperties": 1,
        });
        object(json!({ "event": event }), &["event"])
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: ForArgs) -> Result<Run, Error> {
        let thread = seat.thread;
        let wait = match waited(ctx, args.event)? {
            (event, None) => Op::Wait { thread, event },
            (event, Some(seen)) => Op::WaitSince {
                thread,
                event,
                seen,
            },
        };
        Ok(write(ctx.env().program.clone(), abi::encode(&wait)))
    }

    fn render(output: &[u8]) -> Result<Value, Error> {
        let wait: u64 = abi::decode(output)
            .map_err(|fault| unexpected_reply(PROGRAM, "Wait", &fault.sentence))?;
        Ok(json!({
            "wait": wait,
            "wakes": "the event wakes this conversation once",
        }))
    }
}

#[derive(Deserialize)]
pub(crate) struct ListArgs {
    limit: Option<u64>,
    cursor: Option<String>,
    all: Option<bool>,
}

pub(crate) struct List;

fn listed(row: &WaitRow) -> Value {
    let ended = row
        .ended
        .as_ref()
        .map(|ended| json!({ "height": ended.height, "text": ended.text }));
    json!({
        "wait": row.id,
        "conversation": row.thread,
        "made": row.made,
        "for": what(&row.event),
        "ended": ended,
    })
}

impl Tool for List {
    const NAME: &'static str = "wait_list";
    const DOING: &'static str = "reading its waits";
    const ICON: &'static str = "hourglass";
    const OWN_AFFAIR: bool = true;
    const DESCRIPTION: &'static str = "This conversation's waits that are not over yet, oldest first, a limit of them (20 if omitted): each one's number, the conversation it wakes, the block it was made at and what it waits for. With all, your waits in any conversation instead, over or not, and once one is over, when and what happened (`ended`), or null while it waits. `next` reads the following page.";
    type Args = ListArgs;

    fn schema() -> Value {
        object(
            json!({
                "limit": { "type": "integer", "minimum": 1, "description": "how many waits; 20 if omitted" },
                "cursor": cursor_schema(),
                "all": { "type": "boolean", "description": "every wait you made, in every conversation, over ones included; this conversation's open waits if omitted" },
            }),
            &[],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: ListArgs) -> Result<Run, Error> {
        let limit = args.limit.unwrap_or(LISTED);
        if limit == 0 {
            return Err(invalid("a limit is a number of waits from 1"));
        }
        let mut page = page(&args.cursor)?;
        page.limit = Some(limit);
        let found = match args.all.unwrap_or(false) {
            true => waits(ctx, seat.agent, &page)?,
            false => armed(ctx, seat.thread, &page)?,
        };
        let rows: Vec<Value> = found.items.iter().map(listed).collect();
        Ok(Run::Done(
            json!({ "waits": rows, "next": next(&found.next) }),
        ))
    }
}

#[derive(Deserialize)]
pub(crate) struct CancelArgs {
    wait: u64,
}

pub(crate) struct Cancel;

impl Tool for Cancel {
    const NAME: &'static str = "wait_cancel";
    const DOING: &'static str = "ending a wait";
    const ICON: &'static str = "hourglass";
    const OWN_AFFAIR: bool = true;
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Nil;
    const DESCRIPTION: &'static str = "Cancel a wait you made, by its number, before it is over.";
    const WRITES: bool = true;
    const KIND: Option<crate::ToolKind> = None;
    type Args = CancelArgs;

    fn schema() -> Value {
        object(
            json!({ "wait": { "type": "integer", "description": "the wait's number, as wait_for answered it" } }),
            &["wait"],
        )
    }

    fn run(ctx: &ExecCtx, _: &Seat, args: CancelArgs) -> Result<Run, Error> {
        let unwait = Op::Unwait { wait: args.wait };
        Ok(write(ctx.env().program.clone(), abi::encode(&unwait)))
    }
}

#[test]
fn clear_is_not_a_harness_wait() {
    let event = json!({"clear": {"channel": "general"}});
    assert!(serde_json::from_value::<EventArgs>(event).is_err());
    assert!(abi::decode::<WaitFor>(&[8]).is_err());
}

#[test]
fn a_ref_or_a_path_is_waited_for_only_with_what_was_last_read_of_it() {
    let read = |event: Value| serde_json::from_value::<EventArgs>(event).is_ok();
    assert!(!read(json!({"ref": {"repo": "notes", "ref": "main"}})));
    assert!(read(
        json!({"ref": {"repo": "notes", "ref": "main", "seen": null}})
    ));
    assert!(!read(json!({"file": {"path": "/shared/log"}})));
    assert!(!read(
        json!({"change": {"repo": "notes", "n": 1, "seen": {"review": 4}}})
    ));
}
