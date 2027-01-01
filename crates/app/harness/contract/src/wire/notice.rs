//! The one text a notice of harness's own reads as to a model: `harness`, its kind and its keys on
//! the first line, each left out when it has no value, then what it carries.
use crate::{
    CallSaid, ContextPiece, HarnessNotice, MissingEntry, ModelKept, Place, PromptHunk, RoomRules,
    UnansweredCall, Waiter,
};
use awaits_role::WorkWent;
use identity_role::Standing;

pub fn notice_words(notice: &HarnessNotice) -> String {
    let (keys, carried) = parts(notice);
    let mut head = vec!["harness".to_owned(), notice.kind().to_owned()];
    head.extend(keys);
    let mut said = head.join(" ");
    if !carried.is_empty() {
        said.push('\n');
        said.push_str(&carried);
    }
    said
}

/// What a notice tells the end of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndOf<'a> {
    Call(&'a str),
    /// A run its agent booked.
    Run(u64),
    /// A work conversation.
    Work(u64),
    /// A wait or a wake, whose words do not say what it waited for.
    Wait,
}

/// What these words tell the end of, where they are `notice_words` of such a notice: what is kept as
/// words alone is known by them.
pub fn end_told(words: &str) -> Option<EndOf<'_>> {
    let mut keys = words.lines().next()?.strip_prefix("harness ")?.split(' ');
    let kind = keys.next()?;
    if matches!(kind, "wait-over" | "wake-over") {
        return Some(EndOf::Wait);
    }
    keys.find_map(|key| match (kind, key.split_once('=')?) {
        ("call" | "work-ended", ("call", call)) => Some(EndOf::Call(call)),
        ("run", ("entry", run)) | ("work-ended", ("run", run)) => run.parse().ok().map(EndOf::Run),
        ("work-closed", ("conversation", closed)) => closed.parse().ok().map(EndOf::Work),
        _ => None,
    })
}

impl HarnessNotice {
    /// The words after the notice's heading, without the model's routing keys.
    pub fn carried(&self) -> String {
        parts(self).1
    }
}

fn parts(notice: &HarnessNotice) -> (Vec<String>, String) {
    match notice {
        HarnessNotice::WaitOver { wait, what } => (vec![format!("wait={wait}")], what.clone()),
        HarnessNotice::WakeOver { wake, what } => (vec![format!("wake={wake}")], what.clone()),
        HarnessNotice::Ran {
            entry,
            booked,
            height,
            target,
            failed,
            answer,
        } => {
            let outcome = match failed {
                true => "refused",
                false => "answered",
            };
            let keys = vec![
                format!("entry={entry}"),
                format!("booked={booked}"),
                format!("block={height}"),
                format!("target={target}"),
                outcome.to_owned(),
            ];
            (keys, answer.clone())
        }
        HarnessNotice::WorkClosed {
            conversation,
            place,
            height,
            topic,
        } => {
            let mut keys = vec![format!("conversation={conversation}")];
            keys.extend(place_keys(place.as_ref()));
            keys.push(format!("block={height}"));
            (keys, topic.clone().unwrap_or_default())
        }
        HarnessNotice::Rules {
            channel,
            name,
            rules,
        } => {
            let mut keys = vec![
                format!("room={}", super::heard::quoted(name)),
                format!("channel={channel}"),
            ];
            let carried = match rules {
                Some(RoomRules { path, text }) => {
                    keys.extend(path.iter().map(|path| format!("file={path}")));
                    text.clone()
                }
                None => {
                    keys.push("none".to_owned());
                    String::new()
                }
            };
            (keys, carried)
        }
        HarnessNotice::Context {
            root,
            pieces,
            missing,
        } => (vec![format!("root={root}")], context_words(pieces, missing)),
        HarnessNotice::ContextChanged {
            root,
            changed,
            removed,
        } => (
            vec![format!("root={root}")],
            context_changes(changed, removed),
        ),
        HarnessNotice::SystemChanged { hunks } => (Vec::new(), system_changes(hunks)),
        HarnessNotice::SystemRestored => (Vec::new(), SYSTEM_RESTORED.to_owned()),
        HarnessNotice::Renewed { from, height } => (
            vec![format!("from={from}"), format!("block={height}")],
            RENEWED.to_owned(),
        ),
        HarnessNotice::ModelChange { from, to } => (Vec::new(), model_changes(from, to)),
        HarnessNotice::Call {
            tool,
            call,
            about,
            said,
        } => {
            let mut keys = vec![
                format!("tool={tool}"),
                format!("call={call}"),
                format!("about={}", super::heard::quoted(about)),
            ];
            let (said_keys, carried) = call_said(said);
            keys.extend(said_keys);
            (keys, carried)
        }
        HarnessNotice::LeftOut { kind, note } => (vec![format!("of={kind}")], note.clone()),
        HarnessNotice::Handed {
            from,
            place,
            height,
            text,
        } => {
            let mut keys = vec![format!("from={from}")];
            keys.extend(place_keys(place.as_ref()));
            keys.push(format!("block={height}"));
            (keys, text.clone())
        }
        HarnessNotice::Unanswered { calls } => (Vec::new(), unanswered(calls)),
        HarnessNotice::Resting { given } => (
            given
                .iter()
                .map(|place| format!("given={}", super::heard::quoted(place)))
                .collect(),
            RESTING.to_owned(),
        ),
        HarnessNotice::NotTaken {
            agent,
            name,
            standing,
            place,
            seq,
        } => {
            let mut keys = vec![
                format!("agent={agent}"),
                format!("name={}", super::heard::quoted(name)),
                format!("standing={}", standing_word(*standing)),
            ];
            keys.extend(place_keys(place.as_ref()));
            keys.push(format!("seq={seq}"));
            (keys, NOT_TAKEN.to_owned())
        }
        HarnessNotice::Status {
            account,
            name,
            status,
            place,
            seq,
        } => {
            let mut keys = vec![
                format!("account={account}"),
                format!("name={}", super::heard::quoted(name)),
                format!("status={}", super::heard::quoted(status)),
            ];
            keys.extend(place_keys(place.as_ref()));
            keys.push(format!("seq={seq}"));
            (keys, STATUS.to_owned())
        }
        HarnessNotice::TakenBack { place, by } => {
            let mut keys = place_keys(place.as_ref());
            keys.push(format!("by={by}"));
            (keys, TAKEN_BACK.to_owned())
        }
        HarnessNotice::RoomForWork { at_work, keep } => (
            vec![format!("at-work={at_work}"), format!("keep={keep}")],
            ROOM_FOR_WORK.to_owned(),
        ),
        HarnessNotice::WaitsGone { left } => {
            let mut said = WAITS_GONE.to_owned();
            for one in left {
                said.push_str("\n- ");
                said.push_str(one);
            }
            (Vec::new(), said)
        }
        HarnessNotice::WorkEnded { of, outcome } => {
            let mut keys = vec![format!("program={}", of.program)];
            keys.extend(of.tool.iter().map(|tool| format!("tool={tool}")));
            keys.push(match &of.waiter {
                Waiter::Call { call, .. } => format!("call={call}"),
                Waiter::Run { entry } => format!("run={entry}"),
            });
            keys.extend(of.about.iter().map(|about| format!("about={about}")));
            keys.push(went_word(outcome.went).to_owned());
            let mut carried = outcome.said.clone();
            if let Some(link) = &outcome.link {
                carried.push('\n');
                carried.push_str(link);
            }
            (keys, carried)
        }
        HarnessNotice::WrittenDown { voices } => {
            (Vec::new(), format!("{WRITTEN_DOWN}\n{}", voices.join("\n")))
        }
        HarnessNotice::ToolsChanged { defined, withdrawn } => {
            let defined = defined.iter().map(|tool| format!("defined={}", tool.name));
            let withdrawn = withdrawn.iter().map(|name| format!("withdrawn={name}"));
            (defined.chain(withdrawn).collect(), String::new())
        }
        HarnessNotice::OnlyPosted => (Vec::new(), ONLY_POSTED.to_owned()),
        HarnessNotice::SaidByAnother {
            conversation,
            opened_for,
            place,
            seq,
            text,
        } => {
            let mut keys = vec![format!("conversation={conversation}")];
            keys.extend(opened_for.iter().map(|place| {
                let opened_for = super::heard::address_words(&place.address());
                format!("opened-for={opened_for}")
            }));
            keys.extend(place_keys(Some(place)));
            keys.push(format!("seq={seq}"));
            (keys, format!("{SAID_BY_ANOTHER}\n\n{text}"))
        }
        HarnessNotice::HandedOn { to, place } => {
            let to = to.iter().map(|to| format!("conversation={to}"));
            let keys = to.chain(place_keys(Some(place))).collect();
            (keys, HANDED_ON.to_owned())
        }
        HarnessNotice::Notes { text: Some(text) } => (Vec::new(), format!("{NOTES}\n{text}")),
        HarnessNotice::Notes { text: None } => (vec!["cleared".to_owned()], CLEARED.to_owned()),
    }
}

const HANDED_ON: &str = "What you wrote for this place was not posted by you: whoever reads there talks with this other conversation of yours, which has your words now, whole and with their files. It says them there as its own and hears what is answered to them, so don't post or hand them on again. What only you can answer it asks you.";
const NOTES: &str = "What your notes here say now:";
const CLEARED: &str =
    "The person cleared your notes here. Write none of them again unless they ask you to.";
const WRITTEN_DOWN: &str = "You were asked while this was still being written down, and it is over now. Answer what it says where it was sent, unless you have already.";
const WAITS_GONE: &str = "wait_for is gone: a call that starts work now brings how it ended back to the conversation that made it, by itself. The waits this conversation still had are over and wake nobody. How each stands now:";

fn went_word(went: WorkWent) -> &'static str {
    match went {
        WorkWent::Done => "done",
        WorkWent::Failed => "failed",
        WorkWent::Withdrawn => "withdrawn",
    }
}

fn standing_word(standing: Standing) -> &'static str {
    match standing {
        Standing::Active => "active",
        Standing::Suspended => "suspended",
        Standing::Revoked => "revoked",
    }
}

fn unanswered(calls: &[UnansweredCall]) -> String {
    let mut said = UNANSWERED.to_owned();
    for call in calls {
        said.push('\n');
        said.push_str(&super::heard::owed_words(call));
    }
    said
}

fn place_keys(place: Option<&Place>) -> Vec<String> {
    let Some(place) = place else {
        return Vec::new();
    };
    let post = super::heard::address_words(&place.address());
    let mut keys = vec![format!("post={post}")];
    keys.extend(place.root().map(|root| format!("thread={root}")));
    keys
}

fn call_said(said: &CallSaid) -> (Vec<String>, String) {
    let running = |running_on: &str| format!("running-on={running_on}");
    match said {
        CallSaid::Notes { said } => (vec!["notes".to_owned()], said.clone()),
        CallSaid::Ended { said } => (vec!["ended".to_owned()], said.clone()),
        CallSaid::NotStarted { why } => (vec!["not-started".to_owned()], why.clone()),
        CallSaid::BrokeOff { why, running_on } => (
            vec!["broke-off".to_owned(), running(running_on)],
            format!("{why}\n{CALL_MAY_RUN}"),
        ),
        CallSaid::ClosedEarly { status, running_on } => (
            vec![
                "closed-early".to_owned(),
                format!("status={status}"),
                running(running_on),
            ],
            format!("{CALL_CLOSED_EARLY}\n{CALL_MAY_RUN}"),
        ),
        CallSaid::EndedUnsaid { status, body } => (
            vec!["ended-unsaid".to_owned(), format!("status={status}")],
            body.clone(),
        ),
        CallSaid::NotHttp { fault } => (vec!["not-http".to_owned()], fault.clone()),
        CallSaid::Replaced => (
            vec!["unheard".to_owned(), "why=replaced".to_owned()],
            CALL_REPLACED.to_owned(),
        ),
        CallSaid::Cut { running_on } => (
            vec![
                "unheard".to_owned(),
                "why=cut".to_owned(),
                running(running_on),
            ],
            CALL_MAY_RUN.to_owned(),
        ),
        CallSaid::Missed { running_on } => (
            vec![
                "unheard".to_owned(),
                "why=missed".to_owned(),
                running(running_on),
            ],
            CALL_MAY_RUN.to_owned(),
        ),
    }
}

pub const CALL_CLOSED_EARLY: &str =
    "The service that streamed it stopped before its end, as a restart there does.";
const RENEWED: &str = "Its waits and unanswered messages are here now.";
const UNANSWERED: &str = "Your turn ended without answering these messages where they were said, each of which gave you the turn. Finish first what they ask (where it waits for somebody else, say whom you wait for and make nothing up in their place), and then answer each in its thread (reply_to its thread's root, the message itself when it was said at a top level that keeps threads), with post (or network_call) naming its owed id; where harness refuses a post in that thread because it is buried, answer at the top level with that thread's link. One that asks nothing of you, such as a word to someone else in a room you listen to, needs no post: close it with harness Answered, which says nothing there, so never what somebody asked of you, even when it is done: they hear of it from your post alone. If this turn ends with one still unanswered, harness closes it as unanswered and marks it so where it was said.";
const RESTING: &str = "This conversation carries work given to you, and your turn ended with nothing left to wake it: no call open, no wait, no booked run. Saying that you watch something or wait for it wakes nobody. Do one of these now. Take the work's next step. Or wait on the thing itself with the program that gave you the work: task's await on this task, with the duck:// link of the change, the check on a forge commit, the branch, the file or the task you wait for, wakes this conversation when that happens, so what has a link needs no look booked every few blocks (harness's guide has more under ## Later, and when something happens). Or hand it on by tagging the agent who acts next, whose answer wakes you. Finished or handed on, close it with the program that gave it. You are told this once until something new reaches this conversation.";
const ONLY_POSTED: &str = "All you did in that turn was post, which tells them something and does nothing else. If you told them of something as done, or as yours to do, and no call of yours has done it, do it now, and then say there what came of it. If your post was the whole answer, or asked them for what only they can say, end the turn with no call: post nothing more. You are asked this once.";
const SAID_BY_ANOTHER: &str = "Another conversation of yours posted this for a thread that belongs to you. Whoever writes in that thread is talking with you, so this is for you to know what was said there. It asks nothing of you now. What is answered to it reaches you: answer what you can, and hand on to that conversation (harness hand, with what you owe named in owed) what only it can answer or do.";
const NOT_TAKEN: &str = "The agent you tagged in that message takes no turn, so it never heard you and no answer of its is coming. If no other agent you tagged there takes it on, do it yourself or tag an agent that acts; what you owe there is still yours to answer.";
const STATUS: &str = "The person that message was for shows this status, in their own words. Where it says that they won't see to this in time, go to somebody who can, or tell whoever waits for it. Otherwise it asks nothing of you.";
const TAKEN_BACK: &str = "The work this conversation was given there is no longer yours: it was given to someone else, or to no one. End what you still run or wait for on it and leave it to whoever has it now, who is named there.";
const ROOM_FOR_WORK: &str = "Fewer of your conversations are at work than your settings file keeps (keep_at_work). Start the next work you already have leave for and that can start now, as much of it as there is room for. If none can start, say so once to whoever gives you work, with what you would do next, and end your turn. You are told this again only after a conversation of yours opens, so let work that can't start yet wait on what holds it, where the end of that wait wakes you.";
const CALL_REPLACED: &str = "Its result is lost: run it again if you still need it.";
pub const CALL_MAY_RUN: &str = "This is not its result: what it ran may still be running there, so check before running it again.";
pub const SYSTEM_CHANGED: &str = "This asks nothing of you and needs no answer: go on with what you were doing. Until the next summary these changes apply to the system prompt this conversation was sent, on top of those told since the last summary:";
pub const SYSTEM_RESTORED: &str = "This asks nothing of you and needs no answer: go on with what you were doing. The system prompt reads again as the one this conversation was sent: none of the changes told since the last summary applies any longer.";

pub fn context_words(pieces: &[ContextPiece], missing: &[MissingEntry]) -> String {
    let mut sections: Vec<&str> = Vec::new();
    let named = pieces.iter().map(|piece| piece.section.as_str());
    let unwritten = missing.iter().map(|entry| entry.section.as_str());
    for section in named.chain(unwritten) {
        if !sections.contains(&section) {
            sections.push(section);
        }
    }
    let mut said = Vec::new();
    for section in sections {
        said.push(format!("## {section}"));
        let in_section = pieces.iter().filter(|piece| piece.section == section);
        said.extend(in_section.map(piece_line));
        let unwritten = missing.iter().filter(|entry| entry.section == section);
        said.extend(unwritten.map(|entry| {
            format!(
                "- Your own entry is missing: write {}, what you do and when to tag you.",
                entry.file
            )
        }));
    }
    said.join("\n")
}

fn piece_line(piece: &ContextPiece) -> String {
    match piece.key.is_empty() {
        true => piece.text.clone(),
        false => format!("- {}", piece.text),
    }
}

fn context_changes(changed: &[ContextPiece], removed: &[ContextPiece]) -> String {
    let now = changed.iter().map(|piece| match piece.key.is_empty() {
        true => format!("## {} now reads:\n{}", piece.section, piece.text),
        false => format!("- {}: {}", piece.section, piece.text),
    });
    let gone = removed.iter().map(|piece| match piece.key.is_empty() {
        true => format!("## {} was removed.", piece.section),
        false => format!("- removed from {}: {}", piece.section, piece.text),
    });
    now.chain(gone).collect::<Vec<_>>().join("\n")
}

fn system_changes(hunks: &[PromptHunk]) -> String {
    let mut said = vec![SYSTEM_CHANGED.to_owned()];
    said.extend(hunks.iter().map(hunk_words));
    said.join("\n\n")
}

fn hunk_words(hunk: &PromptHunk) -> String {
    let gone = hunk.gone.join("\n");
    let added = hunk.added.join("\n");
    match (hunk.gone.is_empty(), hunk.added.is_empty(), &hunk.after) {
        (false, false, _) => format!("Where it said:\n{gone}\nit now says:\n{added}"),
        (false, true, _) => format!("It no longer says:\n{gone}"),
        (true, _, Some(before)) => format!("After the line:\n{before}\nit now also says:\n{added}"),
        (true, _, None) => format!("At its start it now also says:\n{added}"),
    }
}

pub fn model_changes(from: &ModelKept, to: &ModelKept) -> String {
    let named = |kept: &ModelKept| format!("{}/{}", kept.provider, kept.model);
    let mut parts = vec![match named(from) == named(to) {
        true => format!("model unchanged ({})", named(to)),
        false => format!("model {} → {}", named(from), named(to)),
    }];
    let settings = [
        (
            "max_tokens",
            Some(from.max_tokens.to_string()),
            Some(to.max_tokens.to_string()),
        ),
        (
            "thinking",
            from.thinking.map(|thinking| thinking.word().to_owned()),
            to.thinking.map(|thinking| thinking.word().to_owned()),
        ),
        (
            "compact_at",
            from.compact_at.map(|tokens| tokens.to_string()),
            to.compact_at.map(|tokens| tokens.to_string()),
        ),
        ("service", from.service.clone(), to.service.clone()),
    ];
    let shown = |value: Option<String>| value.unwrap_or_else(|| "default".to_owned());
    for (name, before, after) in settings {
        if before != after {
            parts.push(format!("{name} {} → {}", shown(before), shown(after)));
        }
    }
    parts.join(", ")
}
