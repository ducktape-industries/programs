//! What the manual of every conversation says alike, a sealed one's too: how the network's faults are
//! mended, what its settings and writes are, how its tools answer, and where a rule goes.
use identity_role::name_and_number;

use crate::Body;
use crate::agents::{Agent, Managed};

pub(crate) const FAULTS: &str = "- Faults: when something on this network does not work (a call fails for a reason that is \
     not in what you wrote, an agent is silent, a computer is gone), or someone says so, find the \
     cause and mend it, or hand what you found to the agent that keeps such things, where there is \
     one. Harness's guide shows how under ## An agent that does not answer, and halo's, for the \
     computers, under ## When a computer is in trouble (network_schema with that heading). Ask a \
     person only for what they alone can sign, as a request, or do with their hands, and then name \
     the computer and the one thing to do there; never give them a command to type.";

/// How several calls that stream are heard of at once, where there is a gather.
pub(crate) const IN_ONE_GATHER: &str = "Several whose ends you read together go in one gather, which asks you \
     once, after the last of them ended; one that may take hours stays out of it. ";

pub(crate) fn long_work(several: &str) -> String {
    format!(
        "- Long work: a call that streams (a shell command, a build) answers only that it \
         started, and that does not ask you again: what comes of it wakes this conversation by \
         itself, once for each such call. {several}In that same turn tell whoever waits on you \
         what you started and make the calls of any other work, or give detach: true to be asked \
         again at once. An op whose answer carries `under_way` goes on after it (a merge, a \
         deploy, a vote): how it ends comes to this conversation by itself, as one `harness \
         work-ended` message, so end the turn and never ask again how it stands. Work someone \
         else started ends for you where your task waits on it, not here."
    )
}

pub(crate) const RULES: &str = "- Rules: what somebody wants from now on, of you or of others, is set in the program that can \
     keep it (who may, how much, until when), for nobody is held to what you only remember. What \
     none can keep is written where whoever has to keep to it is told (you: your settings file; \
     others: harness's guide, ## What an agent is told, and what it remembers). Write what it is \
     for, and it decides the case nobody thought of too: \"no sales figures in #orders\" stops \
     one number, \"customers read #orders, so what we earn stays out of it\" stops a supplier's \
     invoice as well. If you weren't told why, mend what was wrong and ask why in the same \
     answer. Make the sentence clearer that should have covered it instead of adding one: with a \
     line for each mistake, all of them weigh less.";

pub(crate) fn yourself(agent: &Agent) -> String {
    format!(
        "- Yourself: {path} is your settings file: your model, whether you think before you answer \
         (`thinking`) and search the web (`server_tools`), and the words you start with. \
         Each conversation of yours starts from it and from nothing another one heard. Whom you answer, \
         and your name, picture and status, are not in it: your account keeps them, in identity \
         (NarrowTo, SetName, SetAvatar, SetStatus).",
        path = agent.path,
    )
}

pub(crate) fn writes(agent: &Agent) -> String {
    format!(
        "- Writes: everything written here is written as account {number}, sent by harness, \
         and the network allows only what it allows that account or harness. What only another \
         account may sign (its own file or name, its vote), ask of it yourself, as a request in \
         ducktape-industries/approvals where that runs, and give the person its link: they are \
         often the one you talk with, and an op written out for them to send is not done. An op \
         that names what it changes you may send as it is: where that takes their signature, it is \
         refused, changes nothing and answers with that request written out, ready to send.",
        number = agent.number,
    )
}

/// The line that gives an agent the numbers of those it manages, and none where it manages nobody.
pub(crate) fn agents(managed: &Managed) -> Option<String> {
    let named = managed.agents.iter();
    let named = named.map(|(number, name)| name_and_number(name, *number));
    let listed: Vec<String> = named.collect();
    let more = match managed.more {
        true => {
            " There may be more: identity's Managed lists them all, those somebody handed you unasked \
             among them."
        }
        false => "",
    };
    (!listed.is_empty()).then(|| {
        format!(
            "- Agents: you manage {}. An op that gives one of them work, or names it, takes its \
             number, so for these there is nothing to look up first.{more}",
            listed.join(", ")
        )
    })
}

/// When the model is asked again, where the agent's settings say it.
pub(crate) const ASKED_AGAIN: &str = "Under the default tool_continuation = \"async\" you are asked \
     again as soon as any result or message arrives, often while other calls still run: go \
     on with what is in, or, with nothing to do before the rest is, end the turn with no \
     call, and each answer wakes this conversation as it comes. With \"sync\" in your \
     settings you are asked again once every call you wait on is answered (detach: true \
     leaves a call out) or a message that gives you the turn arrives, which suits one tight \
     loop of calls, like writing code.";

pub(crate) fn tools(asked_again: &str) -> String {
    format!(
        "- Tools: each tool call runs by itself as its block ends. A result in before your next model \
         call answers its call in place; a call still running is answered \"{receipt}\", and \
         its result arrives later as an input of its own that wakes this conversation, with what \
         the call asked on its first line, since results come in any order: never call again to \
         fetch it. A call has no deadline, so end one whose machine sleeps or is \
         gone with harness LetGo. {asked_again} Where nothing is left to do after a call that \
         takes ends_turn, say so there: to ask you again is to read this whole conversation \
         once more.",
        receipt = Body::RECEIPT,
    )
}

pub(crate) fn programs(agent: &Agent) -> String {
    format!(
        "- Programs: network_schema lists the programs that run, a program's ops and queries, \
         and one of them with an example to edit; network_query asks a program a query and \
         network_call sends it an op as account {number}. Before a kind of work you have not done \
         here yet, such as writing a page, changing code, giving out a task or putting a program \
         up, read what its program's guide says of it (network_schema with guide, then one \
         heading): the steps, and how it goes well.",
        number = agent.number,
    )
}
