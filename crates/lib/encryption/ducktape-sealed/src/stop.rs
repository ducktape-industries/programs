//! Why a command stopped, and in what words.
use std::fmt;

use chat_sealed::{Awaits, Unsent};
use email_contract::{MailId, NotFilled, PROGRAM, ThreadId};
use email_sealed::{Unopened, Unread, Unsealed};
use encryption_client::Usable;
use error::Error;
use files_sealed::Stands;
use secrets_contract::SecretRef;
use secrets_sealed::Shut;

#[derive(Debug)]
pub enum Stop {
    /// The network, its node or what this device keeps refused, in its own words.
    Failed(Error),
    /// Something of this computer: the wallet, a file, the terminal.
    Here(String),
    /// Something newer than this program is in the way.
    Newer,
    OnNoAccount,
    NotAPerson(u64),
    NoSuchAccount(u64),
    /// Another app holds this key's place.
    PlaceHeld,
    NoSuchConversation(String),
    NotEncrypted(String),
    EncryptsItself,
    EncryptedAlready(String),
    NotAllPeople(String),
    NoAgentIn(String),
    /// An account that is no agent, or one that answers only what everybody can read.
    AnswersNothingEncrypted(u64),
    NoQuickchat(String),
    /// What an agent noted in this conversation may be under a key that is not on this computer.
    LacksAKey(String),
    NothingToSay,
    /// New recovery words were made, and nobody has seen them.
    WordsUnshown(Error),
    WordsOfNoAccount,
    /// The words are not those of this account, which the wallet's key is on.
    NotItsWords(u64),
    NoFilesAcross,
    NoFile {
        message: u64,
        file: u64,
    },
    WordsOpenNothing,
    Waits(Awaits),
    Unsent(Unsent),
    /// The message went out to this conversation, and no answer says whether it is there.
    MayHaveGone(String),
    NotAPath(String),
    NotSealed(String),
    SealedAlready(String),
    NothingAt(String),
    IsAFolder(String),
    Taken(String),
    HoldsMore(String),
    StaysInItsFolder(String),
    MessageIsPublic,
    OneReader(String),
    KeyAsked(String),
    KeyLost(String),
    /// Only this wallet's key was given the folder's, and what holds it is another app on that key.
    KeyElsewhere(String),
    StillOpens,
    StartedAgain(String),
    Shut {
        folder: String,
        stands: Stands,
    },
    NoSuchAddress(String),
    NotYourAddress(String),
    NoSuchThread(ThreadId),
    NoSuchMail(MailId),
    NoSuchFile {
        mail: MailId,
        number: usize,
    },
    /// What the person wrote for one that a letter goes to.
    NoAddress(String),
    NoOneToWriteTo,
    /// The mail that was to be answered, or whose file was asked for.
    Unread(Unread),
    Unsealed(Unsealed),
    /// The letter went out from this address, and no answer says whether it is there.
    LetterMayHaveGone(String),
    /// No program of the network sends a letter for an app.
    AppsSendNone,
    /// Words of this name stand approved for this app at no such address.
    NotApproved {
        app: String,
        words: String,
        from: String,
    },
    NotFilled(NotFilled),
    /// Nothing goes out from this address now.
    SendsNone(String),
    /// The network runs no Secrets.
    NoSecrets,
    /// Its Secrets keeps values on a computer, as it did before it sealed them.
    OlderSecrets,
    NoSuchSecret(String),
    NotYourSecret(String),
    SecretShut {
        named: String,
        why: Shut,
    },
    /// The account whose secret it is could keep a key in Secrets and has none.
    MakerHasNoKey(SecretRef),
    /// Nobody who may read this secret keeps a key.
    NobodyToSealTo(String),
    /// This account has no key that anything could be sealed to.
    NothingToSealTo(u64),
    /// Who could open what an agent is let read, and nobody agreed to it.
    AgentNotLetIn(String),
    /// An agent would print this secret, and everyone reads what an agent's command prints.
    ReadByEveryone(String),
    NotForAVariable(String),
    /// An agent with no key of its own asked for more than to put a value.
    OnlyPuts,
    SaysNotWhose(String),
    /// The network runs no program that keeps an account's key.
    KeepsNoKeys,
    /// A new key was asked for on a computer that has the account's.
    HasItsKey,
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Stop::Failed(error)
    }
}

/// What to do where this wallet's key is another app's too.
const A_KEY_OF_ITS_OWN: &str = "Give this computer a key of its own: `ducktape wallet new NAME`, \
                                `ducktape wallet use NAME`, then `ducktape device join`.";

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stop::Failed(error) => f.write_str(&error.message),
            Stop::Here(why) => f.write_str(why),
            Stop::Newer => f.write_str(
                "the network keeps this in a form newer than this program reads; update it with \
                 `ducktape get FOLDER`",
            ),
            Stop::OnNoAccount => f.write_str(
                "this wallet's key is on no account, so it opens nothing; `ducktape device join` \
                 puts this computer on yours, and so does `ducktape-sealed recover` with your \
                 recovery words where no device of yours is left",
            ),
            Stop::NotAPerson(account) => write!(
                f,
                "account {account} is no person's, and only a person's devices read and write what \
                 is encrypted"
            ),
            Stop::NoSuchAccount(account) => write!(f, "there is no account {account}"),
            Stop::PlaceHeld => write!(
                f,
                "another app uses this wallet's key for what is encrypted, and would lose its place \
                 to this one. {A_KEY_OF_ITS_OWN} Or, where that app is gone or its data was erased, \
                 run this again with --again"
            ),
            Stop::NoSuchConversation(named) => write!(f, "there is no conversation {named}"),
            Stop::NotEncrypted(named) => write!(
                f,
                "conversation {named} is not encrypted, so everyone on the network can read it; \
                 nothing was sent"
            ),
            Stop::EncryptsItself => f.write_str(
                "a conversation of two encrypts itself with its first message, one with an agent \
                 wherever that answers what is encrypted",
            ),
            Stop::EncryptedAlready(room) => write!(f, "{room} is encrypted already"),
            Stop::NotAllPeople(room) => write!(
                f,
                "{room} cannot be encrypted from here: only a members-only room can be, by someone \
                 seated in it, while everyone seated is a person"
            ),
            Stop::NoAgentIn(named) => {
                write!(f, "{named} is no encrypted conversation with an agent")
            }
            Stop::AnswersNothingEncrypted(account) => write!(
                f,
                "account {account} is no agent that answers what is encrypted, so nothing was sent"
            ),
            Stop::NoQuickchat(named) => write!(
                f,
                "{named} is no quickchat, and only a quickchat takes a name of its own"
            ),
            Stop::LacksAKey(named) => write!(
                f,
                "this computer has not every key of {named} yet, so what the agent noted may not open \
                 here. Open the app on another device of yours, or run `ducktape-sealed read` there, \
                 and then try again"
            ),
            Stop::NothingToSay => f.write_str("there is nothing to send"),
            Stop::WordsUnshown(error) => write!(
                f,
                "your new recovery words were not shown: {}. Run `ducktape-sealed recovery-words` \
                 again, and it goes on with the same ones",
                error.message
            ),
            Stop::WordsOfNoAccount => {
                f.write_str("no account on this network has those recovery words")
            }
            Stop::NotItsWords(account) => write!(
                f,
                "those are not the recovery words of account {account}, which this wallet's key is on"
            ),
            Stop::NoFilesAcross => f.write_str(
                "nothing was sent: a file does not go to a person of another network yet; send the \
                 words alone",
            ),
            Stop::NoFile { message, file } => write!(
                f,
                "message {message} brings no file {file} that opens on this computer"
            ),
            Stop::WordsOpenNothing => f.write_str(
                "this computer is on your account, but no device of yours sealed anything to those \
                 words, so they open nothing that was said before",
            ),
            Stop::Waits(awaits) => waits(awaits, f),
            Stop::Unsent(unsent) => unsaid(unsent, f),
            Stop::MayHaveGone(named) => write!(
                f,
                "no answer came back, so the message may be there or not: look with \
                 `ducktape-sealed read {}` before you send it again",
                typed(named)
            ),
            Stop::NotAPath(path) => write!(f, "{path} is no path: . and .. name nothing here"),
            Stop::NotSealed(path) => write!(
                f,
                "{path} is in no encrypted folder, so everyone on the network can read it; nothing \
                 was changed"
            ),
            Stop::SealedAlready(folder) => write!(
                f,
                "{folder} is encrypted already, with everything in it; nothing was changed"
            ),
            Stop::NothingAt(path) => write!(f, "there is nothing at {path}"),
            Stop::IsAFolder(path) => write!(f, "{path} is a folder"),
            Stop::Taken(path) => write!(f, "{path} is there already"),
            Stop::HoldsMore(path) => {
                write!(
                    f,
                    "{path} is not empty; --all removes it with everything in it"
                )
            }
            Stop::StaysInItsFolder(folder) => write!(
                f,
                "what is encrypted stays in its folder, {folder}: get it and put it elsewhere"
            ),
            Stop::MessageIsPublic => {
                f.write_str("a change's message is public, so a folder of your own takes none")
            }
            Stop::OneReader(folder) => write!(f, "only one account reads {folder}"),
            Stop::KeyAsked(folder) => write!(
                f,
                "this computer asked your other devices for the key of {folder}. Open the app on \
                 one, or run `ducktape-sealed list` there, and then try again"
            ),
            Stop::KeyLost(folder) => write!(
                f,
                "no device of yours holds the key of {folder} any more, so it stays shut; \
                 `ducktape-sealed start-again` gives you another in its place"
            ),
            Stop::KeyElsewhere(folder) => write!(
                f,
                "another app uses this wallet's key, and no other device of yours holds the key of \
                 {folder}. This computer asked that app for it: open it, and then try again. Or, \
                 where that app is gone or its data was erased, `ducktape-sealed start-again --again` \
                 gives you another folder in its place"
            ),
            Stop::StillOpens => f.write_str(
                "a device still opens this folder, so there is no need to start it again",
            ),
            Stop::StartedAgain(folder) => write!(
                f,
                "{folder} was started again already; `ducktape-sealed list` shows the folder in its \
                 place"
            ),
            Stop::Shut { folder, stands } => shut(folder, stands, f),
            Stop::NoSuchAddress(address) => write!(f, "there is no address {address} here"),
            Stop::NotYourAddress(address) => write!(
                f,
                "you do not read {address}; an owner of the network says who does"
            ),
            Stop::NoSuchThread(thread) => write!(f, "there is no thread {thread}"),
            Stop::NoSuchMail(mail) => write!(f, "there is no mail {mail}"),
            Stop::NoSuchFile { mail, number } => {
                write!(f, "no file {number} came with mail {mail}")
            }
            Stop::NoAddress(written) => {
                write!(f, "{written} is no mail address; nothing was sent")
            }
            Stop::NoOneToWriteTo => f.write_str("say whom it goes to with --to"),
            Stop::Unread(unread) => unopened(unread, f),
            Stop::Unsealed(unsealed) => self::unsealed(unsealed, f),
            Stop::LetterMayHaveGone(address) => write!(
                f,
                "no answer came back, so the letter may be on its way or not: look with \
                 `ducktape-sealed mail list {}` before you send it again",
                typed(address)
            ),
            Stop::AppsSendNone => f.write_str(
                "this network's Email sends nothing for an app yet; the Software page of the app \
                 brings one that does",
            ),
            Stop::NotApproved { app, words, from } => write!(
                f,
                "nobody approved words named {words} for {app} to send from {from}; `ducktape \
                 schema {PROGRAM}` tells how an app asks for that"
            ),
            Stop::NotFilled(how) => write!(f, "{}; nothing was sealed", how.said()),
            Stop::SendsNone(address) => write!(
                f,
                "{address} sends nothing now: it waits for a key, or nothing carries its mail"
            ),
            Stop::NoSecrets => f.write_str(
                "this network does not run Secrets, so it keeps none; whoever looks after the \
                 network adds it on the Software page of the app",
            ),
            Stop::OlderSecrets => f.write_str(
                "this network's Secrets is an older one, which keeps values on a computer of the \
                 network and not sealed to the people who read them. This command works once the \
                 network runs the new one, which the Software page of the app brings",
            ),
            Stop::NoSuchSecret(named) => write!(f, "there is no secret {named}"),
            Stop::NotYourSecret(named) => {
                write!(
                    f,
                    "{named} is somebody else's, and only its maker changes it"
                )
            }
            Stop::SecretShut { named, why } => secret_shut(named, why, f),
            Stop::MakerHasNoKey(SecretRef { owner, name }) => write!(
                f,
                "{name} was not put: account {owner}, whose secret it is, keeps no key in Secrets \
                 now, and every later copy is sealed from its own. Open Secrets in the app on a \
                 device of that account, or run `ducktape-sealed secret start-again` on a computer \
                 that signs as it, and put it again"
            ),
            Stop::NobodyToSealTo(named) => write!(
                f,
                "{named} was not put: nobody who may read it has opened Secrets yet, so there is no \
                 one to seal it to. Have them open Secrets in the app once, or run \
                 `ducktape-sealed secret list`, and put it again"
            ),
            Stop::NothingToSealTo(account) => write!(
                f,
                "nothing was changed: account {account} signs with no key of its own, so nothing can \
                 be sealed to it"
            ),
            Stop::AgentNotLetIn(warning) => write!(
                f,
                "nothing was changed: {warning}. Say --to-agents where that is what you want"
            ),
            Stop::ReadByEveryone(named) => write!(
                f,
                "nothing was printed: everyone on the network reads what an agent's command prints. \
                 Hand it to the command that needs it, with `ducktape-sealed secret run --env \
                 VARIABLE={named} -- COMMAND`, or name a file here for it to be written to",
            ),
            Stop::NotForAVariable(named) => write!(
                f,
                "{named} is no text, so no environment variable holds it; hand it over with --stdin"
            ),
            Stop::OnlyPuts => f.write_str(
                "this agent has no key of its own, so it opens no secret here. It can put one it \
                 made, with `ducktape-sealed secret put`, and lets somebody read it with --for; to \
                 share, unshare and remove one it sends the ops of ducktape-industries/secrets",
            ),
            Stop::SaysNotWhose(named) => write!(
                f,
                "say whose {named} is, with this agent's own account number before it, like \
                 35/{named}"
            ),
            Stop::KeepsNoKeys => f.write_str(
                "this network keeps no encryption keys for its accounts yet; whoever looks after the \
                 network adds Encryption key on the Software page of the app",
            ),
            Stop::HasItsKey => f.write_str(
                "this computer has your encryption key, so nothing was changed",
            ),
        }
    }
}

/// An argument as a shell takes it whole: names hold spaces.
pub fn typed(argument: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-:@+".contains(c);
    match argument.chars().all(plain) {
        true => argument.to_owned(),
        false => format!("'{}'", argument.replace('\'', r"'\''")),
    }
}

fn waits(awaits: &Awaits, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match awaits {
        Awaits::ThisDevice => f.write_str(
            "nothing was sent: this computer is not in the conversation yet; try again in a moment",
        ),
        Awaits::TheirDevice => f.write_str(
            "nothing was sent: the other person has no device yet that reads what is encrypted; \
             send it once they have opened their app, or run ducktape-sealed, for the first time",
        ),
        Awaits::TheirNetwork(afar) => write!(
            f,
            "nothing was sent: {} has not told the other person's key yet; send it again in a while",
            afar.network
        ),
        Awaits::Key { .. } => f.write_str(
            "nothing was sent: the conversation has no key yet, and this computer cannot make it \
             while it has not your account's encryption key; `ducktape-sealed key` says how it gets \
             that",
        ),
    }
}

fn unsaid(unsent: &Unsent, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("nothing was sent: ")?;
    match unsent {
        Unsent::TakesNoThreads => {
            f.write_str("an encrypted conversation with an agent has no threads")
        }
        Unsent::LinkClosed { network } => write!(f, "the link to {network} is closed"),
        Unsent::KeysRefused { network, why } => write!(f, "{network} gave no key: {why}"),
        Unsent::StillPending => {
            f.write_str("the conversation is being encrypted; send it again in a moment")
        }
        Unsent::Entering(error) | Unsent::Refused(error) => f.write_str(&error.message),
    }
}

fn shut(folder: &str, stands: &Stands, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match stands {
        Stands::Open | Stands::Unpublished | Stands::Adding(_) | Stands::Behind => {
            write!(
                f,
                "{folder} does not open on this computer yet; try again in a moment"
            )
        }
        Stands::Waiting => write!(
            f,
            "{folder} does not open on this computer yet: a device that reads it lets this one in as \
             it updates the folder's readers, in the app or with `ducktape-sealed readers {}`",
            typed(folder)
        ),
        Stands::FolderKey => write!(
            f,
            "this computer has no key of {folder} yet, and asked your other devices for it. Open \
             the app on one, or run `ducktape-sealed list` there, and then try again"
        ),
        Stands::Settings => write!(f, "{folder} keeps an app's settings, and holds no files"),
        Stands::Anothers => write!(f, "{folder} is someone else's"),
        Stands::Lost { .. } => write!(
            f,
            "no device holds the key of {folder} any more, so it stays shut; `ducktape-sealed \
             start-again {}` starts another in its place",
            typed(folder)
        ),
    }
}

pub fn shut_by(key: &Usable) -> Option<&'static str> {
    match key {
        Usable::Now(_) => None,
        Usable::With(_) => Some(
            "another device of yours has your encryption key: open the app there, or run \
             `ducktape-sealed key list` there",
        ),
        Usable::Later => Some(
            "nobody who opens it has handed you its key yet: the next app of theirs that runs does",
        ),
    }
}

fn not_encrypted(why: &Unopened, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match why {
        Unopened::NoKey => {
            "this computer has not the address's key yet. Open the app on another device of yours, \
             or run `ducktape-sealed mail keys` there, and then send it again"
        }
        Unopened::KeyBehind => {
            "someone or some device that held the address's key left, and the next one is not made \
             yet. Run `ducktape-sealed mail keys`, here or on a device that opens the address, and \
             then send it again"
        }
        Unopened::NotAllowed => "you do not read the address any more",
        Unopened::Damaged => "the address's key does not fit it",
        Unopened::AppTooOld => {
            "this program is too old for the address's key; update it with `ducktape get FOLDER`"
        }
        Unopened::Failed(refusal) => &refusal.message,
    })
}

fn unopened(unread: &Unread, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match unread {
        Unread::Shut => f.write_str(
            "that mail does not open on this computer yet: open the app on another device of \
             yours, or run `ducktape-sealed mail keys` there, and then try again",
        ),
        Unread::NoMail => f.write_str("what came there is not written as a mail"),
        Unread::Failed(error) => f.write_str(&error.message),
    }
}

fn unsealed(unsealed: &Unsealed, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("nothing was sent: ")?;
    match unsealed {
        Unsealed::NoKey => f.write_str(
            "the address has no key yet. Run `ducktape-sealed mail keys`, here or on a device that \
             opens the address, and then send it again",
        ),
        Unsealed::NoCarrier(domain) => write!(
            f,
            "nothing carries mail for {domain}; an owner of the network connects a domain"
        ),
        Unsealed::TooLarge => f.write_str(
            "it would be a mail of more than 25 MB, which no mail server takes: a file grows by a \
             third on its way",
        ),
        Unsealed::NotEncrypted(why) => not_encrypted(why, f),
        Unsealed::Shut => f.write_str("this computer does not open that letter"),
        Unsealed::OnItsWay => {
            f.write_str("that letter is on its way or went out already, and would arrive twice")
        }
        Unsealed::NotSealed => f.write_str("it could not be sealed"),
        Unsealed::Failed(error) => f.write_str(&error.message),
    }
}

fn secret_shut(named: &str, why: &Shut, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match why {
        Shut::NoSuchSecret => write!(f, "there is no secret {named}"),
        Shut::NotOffered => write!(
            f,
            "you may not read {named}; its maker lets accounts read it"
        ),
        Shut::NoValue => write!(f, "{named} has no value yet"),
        Shut::NoCopy => write!(
            f,
            "you have no copy of {named} yet: a device of its maker's seals you one as it opens \
             Secrets in the app, or runs `ducktape-sealed secret list`"
        ),
        Shut::OnAnotherDevice => write!(
            f,
            "{named} does not open on this computer yet: open Secrets in the app on another device \
             of yours, or run `ducktape-sealed secret list` there, and then try again"
        ),
        Shut::Failed(error) | Shut::Unlanded(error) => f.write_str(&error.message),
    }
}
