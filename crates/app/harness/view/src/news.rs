//! What reached an agent that nobody said to it, in words for whoever reads its record: what harness
//! told it of its own conversation, and how work it had started ended. What another program tells it
//! keeps that program's words, and is heard as any message is (`crate::entries`).
use harness_contract::{Body, CallSaid, HarnessNotice, ModelKept, OWN_NOTE, UnansweredCall};
use identity_role::Standing;
use serde_json::Value;
use view::design;

use crate::entries::said_at_its_end;
use crate::spoken::Words;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Quiet,
    Good,
    Warning,
    Danger,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct News {
    pub icon: &'static str,
    pub tone: Tone,
    /// What it is, before what it says.
    pub name: Option<String>,
    pub words: Option<Words>,
    pub link: Option<String>,
    /// The heading stands alone until the reader asks for what the frame carried.
    pub has_body: bool,
    pub reminders: Vec<UnansweredCall>,
    /// Whether it is that something was lost, which nothing else in the record says.
    pub is_alarm: bool,
}

impl News {
    fn named(icon: &'static str, name: &str, words: impl Into<Option<String>>) -> News {
        let words = words.into().filter(|words| !words.trim().is_empty());
        News {
            icon,
            tone: Tone::Quiet,
            name: Some(name.to_owned()),
            words: words.map(|words| Words::of(&words)),
            link: None,
            has_body: false,
            reminders: Vec::new(),
            is_alarm: false,
        }
    }

    fn toned(self, tone: Tone) -> News {
        News { tone, ..self }
    }

    pub(crate) fn noted(text: &str) -> News {
        News::named("info", say!(note), text.to_owned())
    }

    pub(crate) fn summed_up() -> News {
        News {
            has_body: true,
            ..News::named("fold-vertical", say!(earlier_messages_summed_up), None)
        }
    }

    pub(crate) fn of(notice: &HarnessNotice) -> News {
        let mut news = match notice {
            HarnessNotice::WaitOver { what, .. } | HarnessNotice::WakeOver { what, .. } => {
                News::named("clock", say!(wait_over), what.clone())
            }
            HarnessNotice::WaitsGone { left } => {
                News::named("clock", say!(wait_over), left.join("\n\n"))
            }
            HarnessNotice::Ran {
                target,
                failed,
                answer,
                ..
            } => {
                let news = News::named("clock", say!(booked), ran(target, *failed, answer));
                match failed {
                    true => news.toned(Tone::Danger),
                    false => news,
                }
            }
            HarnessNotice::WorkClosed { topic, .. } => {
                News::named("check", say!(conversation_it_opened_closed), topic.clone())
                    .toned(Tone::Good)
            }
            HarnessNotice::WorkEnded { outcome, .. } => {
                let (icon, tone) = match outcome.went {
                    awaits_role::WorkWent::Done => ("check", Tone::Good),
                    awaits_role::WorkWent::Failed => ("x", Tone::Danger),
                    awaits_role::WorkWent::Withdrawn => ("circle-minus", Tone::Quiet),
                };
                News {
                    icon,
                    tone,
                    name: None,
                    words: Some(Words::of(&outcome.said)),
                    link: outcome.link.clone(),
                    has_body: false,
                    reminders: Vec::new(),
                    is_alarm: false,
                }
            }
            HarnessNotice::Call { about, said, .. } => broke_off(about, said),
            HarnessNotice::Unanswered { calls } => {
                let each = calls.iter().map(unanswered).collect::<Vec<_>>();
                News {
                    reminders: calls.clone(),
                    ..News::named("bell", say!(reminder), each.join("\n\n")).toned(Tone::Warning)
                }
            }
            HarnessNotice::Resting { given } => {
                let given = given.iter().map(|given| without_its_program(given));
                let given = design::listed(&given.collect::<Vec<_>>());
                News::named("bell", say!(reminder), say!(rests_while_open, given))
            }
            HarnessNotice::OnlyPosted => {
                News::named("bell", say!(reminder), say!(only_posted).to_owned())
            }
            HarnessNotice::NotTaken { name, standing, .. } => {
                let name = name.clone();
                let words = match standing {
                    Standing::Revoked => say!(did_not_hear_it_has_ended, name),
                    Standing::Suspended | Standing::Active => say!(did_not_hear_it_is_paused, name),
                };
                News::named("triangle-alert", say!(not_heard), words).toned(Tone::Warning)
            }
            HarnessNotice::Status { name, status, .. } => {
                News::named("bell", &say!(status_of, name), status.clone())
            }
            HarnessNotice::TakenBack { by, .. } => {
                let by = format!("<@{by}>");
                News::named("undo-2", say!(work_taken_back), say!(taken_back_by, by))
            }
            HarnessNotice::RoomForWork { at_work, keep } => {
                let words = say!(at_work_of_keep, at_work = *at_work, keep = *keep);
                News::named("bell", say!(room_for_more_work), words)
            }
            HarnessNotice::Handed { text, from, .. } => {
                let name = say!(handed_from, conversation = *from);
                News::named("arrow-right", &name, text.clone())
            }
            HarnessNotice::HandedOn { .. } => News::named(
                "arrow-right",
                say!(passed_on),
                say!(passed_on_to_who_talks).to_owned(),
            ),
            HarnessNotice::SaidByAnother { text, .. } => {
                News::named("message-square", say!(said_by_another_of_its), text.clone())
            }
            HarnessNotice::Notes { text: Some(notes) } => {
                News::named("info", say!(notes_changed), notes.clone())
            }
            HarnessNotice::Notes { text: None } => News::named("info", say!(notes_cleared), None),
            HarnessNotice::WrittenDown { voices } => {
                News::named("mic", say!(voice_written_down), voices.join("\n\n"))
            }
            HarnessNotice::Renewed { .. } => {
                News::named("arrow-right", say!(goes_on_from_an_earlier), None)
            }
            HarnessNotice::ModelChange { from, to } => {
                News::named("arrow-right", say!(model_changed), changed(from, to))
            }
            HarnessNotice::LeftOut { note, .. } => {
                News::named("scissors", say!(not_shown_in_full), note.clone())
            }
            HarnessNotice::Rules { name, .. } => {
                News::named("book", say!(rules_of_a_room), name.clone())
            }
            HarnessNotice::Context { pieces, .. } => {
                let count = pieces.len() as u64;
                News::named("book", say!(network_rules), say!(rules_count, count))
            }
            HarnessNotice::ContextChanged { .. }
            | HarnessNotice::SystemChanged { .. }
            | HarnessNotice::SystemRestored => {
                News::named("list-checks", say!(rules_updated), None)
            }
            HarnessNotice::ToolsChanged { defined, withdrawn } => {
                let count = (defined.len() + withdrawn.len()) as u64;
                News::named("list-checks", say!(tools_updated), say!(tools_count, count))
            }
        };
        news.has_body = notice.guides() && !matches!(notice, HarnessNotice::LeftOut { .. });
        news
    }
}

/// Only the frame as it was returned to this reader, even where another reader sees more.
pub(crate) fn details(body: &Body) -> String {
    let Body::Harness { notice } = body else {
        return body.text();
    };
    match notice {
        HarnessNotice::Rules { rules: None, .. } => say!(room_rules_cleared).to_owned(),
        HarnessNotice::ToolsChanged { defined, withdrawn } => {
            let offered = defined
                .iter()
                .map(|tool| format!("{}\n\n{}", tool.name, tool.description));
            let gone = withdrawn
                .iter()
                .map(|name| say!(tool_withdrawn, tool = name.clone()));
            offered.chain(gone).collect::<Vec<_>>().join("\n\n")
        }
        _ => notice.carried(),
    }
}

/// What a booked run came to: the words it brought, or what it was where it brought none.
fn ran(target: &str, failed: bool, answer: &str) -> String {
    let returned: Value = serde_json::from_str(answer).unwrap_or_default();
    match returned["returned"].as_str() {
        Some(said) => said
            .strip_prefix(OWN_NOTE)
            .unwrap_or(said)
            .trim()
            .to_owned(),
        None if failed => format!("{target}: {answer}"),
        None => target.to_owned(),
    }
}

fn broke_off(about: &str, said: &CallSaid) -> News {
    let about = design::capital(about);
    let why = said_at_its_end(said).filter(|why| !why.trim().is_empty());
    let why = why.unwrap_or_else(|| say!(ended_with_no_result));
    let news = News::named(
        "triangle-alert",
        &say!(call_broke_off, about),
        why.to_owned(),
    );
    News {
        is_alarm: true,
        ..news.toned(Tone::Danger)
    }
}

pub(crate) fn unanswered(call: &UnansweredCall) -> String {
    let name = call.name.clone();
    match &call.place.label {
        Some(label) => say!(message_in_has_no_answer, name, place = label.title.clone()),
        None => say!(message_has_no_answer, name),
    }
}

/// A place a conversation was given, `<program> <kind> <id>`, by its kind and id.
fn without_its_program(given: &str) -> String {
    let named = given.split_once(' ').map(|(_, named)| named);
    named.unwrap_or(given).to_owned()
}

fn changed(from: &ModelKept, to: &ModelKept) -> String {
    match from.model == to.model {
        true => to.model.clone(),
        false => format!("{} → {}", from.model, to.model),
    }
}
