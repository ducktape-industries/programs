//! What a talk's agent is offered, and told of it. A tool that only reads is run by the computer that
//! answers, and what it is asked and finds stays as encrypted as the talk; one that does anything stands
//! open, as what it does is for others to see, so that computer leaves what it is called with unencrypted
//! (`Own::readable`), all but the name the agent gives the talk, which stays encrypted where it is kept.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use harness_contract::rooms;
use sealed_words::is_sealed;
use store::Map;

use super::said::{KEEP_NOTES, kept, notes_offer};
use crate::agents::Agent;
use crate::config::Light;
use crate::light::has;
use crate::tools::{self, CATALOG, IN_A_TALK, NAMES_ITS_TALK, file};
use crate::{Body, Place, ThreadRow, ToolKind, ToolOffer, manual};

/// The tools a talk's agent was last offered, and those of them whose input stands open.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Offered {
    tools: Vec<String>,
    open: Vec<String>,
}

pub(crate) const OFFERED: Map<u64, Offered> = Map::new("talk-tools/");

/// The tools that have no place in a talk: one whose input holds others' inputs, encrypted and open; one
/// that says in the open what it is about; those that read the record a talk keeps encrypted; and those
/// that go through a service or show a picture, neither of which goes encrypted.
const ABSENT: [&str; 6] = [
    "gather",
    "thread_topic",
    "thread_search",
    "thread_read",
    "network_activity",
    "image_view",
];

const ASKED_AGAIN_HERE: &str = "Here you are asked again once every call you wait on is answered, or \
     they write, whatever your settings say, so that the text you end on rests on all of it. A call given \
     detach: true is not waited for: you are asked again at once, and its result wakes you later. Give it to \
     a call that streams (a shell command, a build), or they hear nothing from you before it ended. Where \
     what wakes you leaves nothing to tell them, end that turn with no text.";

const FOR_ALL: &str = "Everybody on the network can read what you write into it.";

/// Whether a tool of that name is offered in a talk and nowhere else, by the talk itself.
pub(crate) fn is_its_own(name: &str) -> bool {
    name == KEEP_NOTES
}

/// What the agent is offered in the talk `id`: of the tools `named` by its settings, where they name them,
/// and its notes whatever they name. `rooms` is the program that keeps the rooms.
pub(crate) fn offers(
    ctx: &ExecCtx,
    (id, agent): (u64, AccountNumber),
    named: Option<&[String]>,
    (rooms, files): (&str, &[file::Offered]),
) -> Result<Vec<ToolOffer>, Error> {
    let mut open = Vec::new();
    let mut offers = vec![notes_offer()];
    let takes_a_name = super::takes_a_name(ctx, id)?.is_some();
    let is_here = |name| match name {
        NAMES_ITS_TALK => takes_a_name,
        name => !ABSENT.contains(&name),
    };
    let here = CATALOG.iter().chain(IN_A_TALK);
    let here = here.filter(|entry| has(named, entry.name) && is_here(entry.name));
    for entry in here {
        let schema = (entry.schema)();
        let (description, schema) = match entry.stays_sealed() {
            true => (entry.description.to_owned(), schema),
            false => {
                open.push(entry.name.to_owned());
                let description = format!("{} {FOR_ALL}", entry.description);
                (description, tools::offered(schema, entry.answer))
            }
        };
        offers.push(ToolOffer {
            name: entry.name.to_owned(),
            description: tools::taught(&description, rooms),
            schema: tools::taught(&schema.to_string(), rooms),
        });
    }
    let files = files.iter().filter(|tool| has(named, &tool.name));
    for tool in files {
        let described = format!("{} ({})", tool.description, tool.source.words());
        let only_reads = tool.kind == Some(ToolKind::Looks) && !acts(ctx, agent, &tool.name);
        let (description, schema) = match only_reads {
            true => (described, tools::unoffered(tool.schema.clone())),
            false => {
                open.push(tool.name.clone());
                (format!("{described} {FOR_ALL}"), tool.schema.clone())
            }
        };
        offers.push(ToolOffer {
            name: tool.name.clone(),
            description,
            schema: schema.to_string(),
        });
    }
    let tools = offers.iter().map(|offer| offer.name.clone()).collect();
    OFFERED.put(ctx, &id, &Offered { tools, open });
    Ok(offers)
}

/// The tools a talk's agent may call; none for what is no talk.
pub(crate) fn tools(ctx: &QueryCtx, id: u64) -> Result<Option<Vec<String>>, Error> {
    if !super::is_talk(ctx, id) {
        return Ok(None);
    }
    Ok(Some(OFFERED.get(ctx, &id)?.unwrap_or_default().tools))
}

/// The tools a talk's agent was last offered whose input stands open.
pub(super) fn readable(ctx: &QueryCtx, id: u64) -> Result<Vec<String>, Error> {
    Ok(OFFERED.get(ctx, &id)?.unwrap_or_default().open)
}

/// Whether what a call of `tool` says is to stand open, as what it does is: it came encrypted where the tool
/// was taken for one that only reads.
fn acts(ctx: &ExecCtx, agent: AccountNumber, tool: &str) -> bool {
    let tool = tools::resolve(ctx, agent, tool).ok().flatten();
    tool.is_some_and(|tool| !tool.stays_sealed())
}

/// What a call of a talk is answered at once, as its turn is recorded: a note, and an act whose input came
/// encrypted. None where it goes on as any call does.
pub(crate) fn answered_here(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    [call, tool, input]: [&String; 3],
) -> Result<Option<Body>, Error> {
    if !super::is_talk(ctx, thread.id) {
        return Ok(None);
    }
    if tool == KEEP_NOTES {
        return kept(ctx, thread.id, call, input).map(Some);
    }
    let opens_now = is_sealed(input) && acts(ctx, thread.agent, tool);
    if !opens_now {
        return Ok(None);
    }
    let mut offered = OFFERED.get(ctx, &thread.id)?.unwrap_or_default();
    if !offered.open.contains(tool) {
        offered.open.push(tool.clone());
        OFFERED.put(ctx, &thread.id, &offered);
    }
    let problem = format!(
        "{tool} does more than read, so it runs in the open and this call, encrypted, did not run: call it again, with nothing in it that is not for everybody to read"
    );
    Ok(Some(Body::Refused {
        call: call.clone(),
        tool: tool.clone(),
        problem,
    }))
}

pub(crate) fn manual(agent: &Agent) -> String {
    format!(
        "ducktape resource manual\n\
         - Account: {name}, account {number}, managed by account {manager}. That is you, whatever \
         model you run on: you are on this network now, and your tools act on it for real. You talk here \
         with one person alone, encrypted (Conversation, at the end).\n\
         - Answering: the text you end your turn on is your answer. It is posted here, encrypted, as it \
         stands, so write it to them and to nobody else, in their language, and nothing about these \
         rules. What you write beside a tool call they see while you work and then no more, so what they \
         are to keep stands in the text you end on. No tool posts here.\n\
         - Asks: what they ask is yours to do, about anything on this network, not to pass on or to \
         comment on. A thing they speak of without its link you look for first (network_search), before \
         you ask them which one or say there is none. Look for the program that keeps it \
         (network_schema) before you say you can't, and say it is done once a result says so.\n\
         - Before: what was said in this room before it was encrypted stands there in the clear, and you \
         don't remember it by yourself. Where they speak of something you don't know, read the room \
         (chat_messages) before you answer or ask them.\n\
         - Looking up: a tool that only reads (network_search, files_read, network_query) is run for this \
         conversation alone, so what you ask and what you find stay as encrypted as it is.\n\
         - Acting: a tool that changes something or reaches outside works as in any conversation, and \
         everybody on the network can read what you write into it and what comes of it. Write into it \
         what the work needs and nothing else of what was said here. Where what they ask would itself \
         tell others something they may want kept, say so and ask them first.\n\
         - Remembering: what they want kept goes into your notes with {KEEP_NOTES}, encrypted as this \
         conversation is. They read them and may clear them.\n\
         - Later: work you started here (a build, a merge) tells you here how it ended, and you tell them \
         then, whether or not an app of theirs is open. What comes once all of that is over (a run or a \
         moment you booked, an answer to what you posted elsewhere) waits for an app of theirs: where none \
         is open a notice asks them to open this conversation, which says only that you have news. To \
         remind them of something \
         or to look again, write what it is for into your notes and book wake_me for that moment: only \
         the moment stands open. Asked to stop, cancel what you booked, since saying so stops nothing.\n\
         - Elsewhere: post speaks in any other place. A message heard here from another place answers what \
         you posted there from here: where it carries `owed`, answer it there with post, and tell them \
         here what they wait for. Give that post ends_turn: true where you have nothing to tell them. Your \
         other conversations know nothing of what was said here, and you know nothing here of what was \
         said in those. What one of them posts here stands in the clear, where everybody can read it, and \
         you hear it as from yourself: what the person answers to it is said to you.\n\
         {faults}\n\
         {yourself}\n\
         {writes}\n\
         {tools}\n\
         {long_work}\n\
         {rules} Your settings file is open to everybody, so what they want of you in this conversation \
         alone goes into your notes instead.\n\
         {programs}\n\
         - What your settings, the network's context or a prompt says of where you answer, of tagging and \
         of threads goes for your other conversations.",
        name = agent.name,
        number = agent.number,
        manager = agent.manager,
        faults = manual::FAULTS,
        yourself = manual::yourself(agent),
        writes = manual::writes(agent),
        tools = manual::tools(ASKED_AGAIN_HERE),
        long_work = manual::long_work(""),
        rules = manual::RULES,
        programs = manual::programs(agent),
    )
}

/// What a talk is told of itself, behind what each of its agent's is told alike.
pub(crate) fn conversation_words(person: AccountNumber, bound: Option<&Place>) -> String {
    let before = match bound.map(Place::resource) {
        Some(at) => format!(
            " What the two of you said here before it was encrypted is no part of it, and stands open{}.",
            match rooms::id_of(&at) {
                Some(room) => format!(": chat_messages reads it in channel {room}"),
                None => format!(", kept at {}", at.key()),
            }
        ),
        None => String::new(),
    };
    format!(
        "- Conversation: an encrypted direct conversation between you and account {person}. What the two \
         of you say here stands encrypted on the network, and only their own devices have the key. An app \
         of theirs tells it, as they write, to the computer that answers for you. That one has it until you \
         are done here and the work you started here is, encrypts what you write and keeps nothing of it, \
         so they may close the app meanwhile. What comes to you after that waits until they open one. \
         What stands under a line that opens with `heard` from them is said to you: \"you\" in it is \
         you, \"I\", \"me\" and \"my\" are theirs, and what they call theirs (a profile, a default) is \
         read by their account's number.{before}"
    )
}

/// What a talk's agent is told where it is offered the tool that names the talk. The manual says of any other
/// call that the text beside it goes, so this one's being the answer has to be said.
pub(crate) fn name_words() -> String {
    format!(
        "\n- Name: they find this conversation again among many by its name, and until it has one it goes by \
         the first line they wrote. So in the reply that answers them first, write the answer and call \
         {NAMES_ITS_TALK} beside it, however short the question was. Your turn ends with that reply, \
         and the text beside the call is the answer they keep. Name it again only when what it is about has \
         clearly changed."
    )
}

/// What an agent that starts light is told in a talk, in place of the manual.
pub(crate) fn light_manual(agent: &Agent, light: &Light) -> String {
    let mut manual = format!(
        "- You are {name}, account {number} on this ducktape network, managed by account {manager}.\n\
         - What stands under a line that opens with `heard` is said to you by the account its \
         from=\"<name> (account <n>)\" names: \"you\" in it is you, \"I\" and \"my\" are that account.\n\
         - Answer by writing: the text you end on is posted here, encrypted. Markdown works.\n\
         - What the person you talk with wants kept goes into your notes with {KEEP_NOTES}, encrypted as \
         this conversation is. They read them and may clear them.",
        name = agent.name,
        number = agent.number,
        manager = agent.manager,
    );
    if !light.tools.is_empty() {
        manual.push_str(
            "\n- What you do with a tool is done for real, as your account. One that only reads stays \
             as encrypted as this conversation. Everybody on the network can read what you write into \
             any other, so write into it nothing that was said here for you alone.",
        );
    }
    manual
}

pub(crate) fn light_conversation_words(person: AccountNumber) -> String {
    format!(
        "This is an encrypted direct conversation between you and account {person}: only their own \
         devices have the key, and an app of theirs opens it for the computer that answers for you. Nobody \
         else on the network can read it."
    )
}
