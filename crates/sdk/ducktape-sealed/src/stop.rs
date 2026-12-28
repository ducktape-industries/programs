//! Why a command stopped, and in what words.
use std::fmt;

use chat_sealed::{Awaits, Unsent};
use error::Error;
use files_sealed::Stands;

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
    NothingToSay,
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
    /// Only this wallet's key was given the folder's, and it is not kept here.
    KeyElsewhere(String),
    StillOpens,
    StartedAgain(String),
    Shut {
        folder: String,
        stands: Stands,
    },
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
                 puts this computer on yours",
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
                "a conversation between two people encrypts itself with its first message",
            ),
            Stop::EncryptedAlready(room) => write!(f, "{room} is encrypted already"),
            Stop::NotAllPeople(room) => write!(
                f,
                "{room} cannot be encrypted from here: only a members-only room can be, by someone \
                 seated in it, while everyone seated is a person"
            ),
            Stop::NothingToSay => f.write_str("there is nothing to send"),
            Stop::NoFilesAcross => f.write_str(
                "nothing was sent: a file does not go to a person of another network yet; send the \
                 words alone",
            ),
            Stop::NoFile { message, file } => write!(
                f,
                "message {message} brings no file {file} that opens on this computer"
            ),
            Stop::WordsOpenNothing => f.write_str(
                "those words open nothing here: they are not this account's recovery words, or no \
                 device of yours sealed anything to them",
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
                 {folder}. {A_KEY_OF_ITS_OWN} That app then lets it in. Or, where that app is gone or \
                 its data was erased, `ducktape-sealed start-again --again` gives you another folder \
                 in its place"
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
    }
}

fn unsaid(unsent: &Unsent, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("nothing was sent: ")?;
    match unsent {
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
