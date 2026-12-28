//! The commands, what each prints, and the wallet and node they stand on.
use std::cell::RefCell;
use std::fs::File;
use std::io::{ErrorKind, IsTerminal as _, Read as _, Write as _};
use std::path::{Path, PathBuf};

use chrono::DateTime;
use clap::{Args, Parser, Subcommand};
use files_contract::Layout;
use files_sealed::Stands;
use node_home::Workspace;

use crate::folders::{Entry, Policies};
use crate::hand::Source;
use crate::net::{Net, Node};
use crate::person::Person;
use crate::rooms::{Asked, Attaching, Line, Said};
use crate::shelf::{self, Shelf};
use crate::stop::{Stop, typed};

#[derive(Parser)]
#[command(
    name = "ducktape-sealed",
    version,
    about = "read and write your encrypted conversations and folders from this terminal",
    long_about = concat!(
        "ducktape-sealed reads and writes your encrypted conversations and folders with the wallet\n",
        "key of this computer, which is one more device of your account. No app has to be here, and\n",
        "none has to be open. What it keeps to open them lies sealed beside the wallet key.\n\n",
        "The key has to be on your account: `ducktape device join` puts a key of this computer's own\n",
        "there. Taking that key off your account ends what this computer reads from then on."
    ),
    after_help = concat!(
        "To start:\n",
        "  ducktape-sealed rooms                   your encrypted conversations\n",
        "  ducktape-sealed read dm-3-12            what was said in one, the newest last\n",
        "  ducktape-sealed post 12 'See you at 9'  write to account 12\n",
        "  ducktape-sealed post 12 --file map.png  send account 12 a file\n",
        "  ducktape-sealed fetch 12 45 map.png     write the file that came with message 45\n",
        "  ducktape-sealed list                    your own encrypted folder\n",
        "  ducktape-sealed put plan.md plan.md     put a file in it\n",
        "  ducktape-sealed get plan.md             print one\n\n",
        "A path with no / before it is in your own encrypted folder.\n",
        "The wallet's password is asked for, or read from $DUCKTAPE_PASSWORD."
    )
)]
pub struct Cli {
    #[arg(
        long,
        global = true,
        help = "the workspace whose wallet and node to use [default: $DUCKTAPE_HOME]"
    )]
    workspace: Option<PathBuf>,
    #[arg(
        long,
        global = true,
        help = "the node to talk to [default: the workspace's node]"
    )]
    node: Option<String>,
    #[arg(
        long,
        global = true,
        help = "put this computer in the place another app has on the same wallet key: for a \
                computer whose data was erased. An app that still runs on that key stops opening \
                what is new"
    )]
    again: bool,
    #[command(subcommand)]
    verb: Verb,
}

#[derive(Subcommand)]
enum Verb {
    #[command(
        about = "list your encrypted conversations: the id of each, its name and how it stands"
    )]
    Rooms,
    #[command(about = "print what was said in a conversation, the newest last")]
    Read {
        #[arg(help = CONVERSATION)]
        conversation: String,
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u64).range(1..=200),
              help = "how many messages")]
        limit: u64,
        #[arg(long, help = "only messages before this one, by its number")]
        before: Option<u64>,
        #[arg(long, help = "the replies to this message, by its number")]
        thread: Option<u64>,
    },
    #[command(
        about = "send a message to a conversation that is encrypted; one that is not is refused"
    )]
    Post {
        #[arg(help = CONVERSATION)]
        conversation: String,
        #[arg(help = "the message, in Markdown [default: read from stdin, or none with --file]")]
        text: Option<String>,
        #[arg(
            long = "file",
            value_name = "FILE",
            help = "a file here to send with it; --file again sends another"
        )]
        files: Vec<PathBuf>,
        #[arg(long, help = "answer in this message's thread, by its number")]
        reply_to: Option<u64>,
    },
    #[command(about = "print a file a message brought, or write it to a file here")]
    Fetch {
        #[arg(help = CONVERSATION)]
        conversation: String,
        #[arg(help = "the message, by its number")]
        message: u64,
        #[arg(help = TO)]
        to: Option<PathBuf>,
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u64).range(1..),
              help = "which of its files, by the number `read` shows it under")]
        file: u64,
    },
    #[command(about = "encrypt a members-only room for good, while everyone in it is a person")]
    Encrypt {
        #[arg(help = "the room, by its id")]
        room: String,
    },
    #[command(
        about = "open what was said before with your account's recovery words, where no device that \
                 read it is left to let this computer in; the words are read from the terminal or \
                 stdin, and kept nowhere"
    )]
    Recover,
    #[command(about = "list what is in an encrypted folder: the size of each file and its path")]
    List {
        #[arg(default_value = "", help = "a folder [default: your own]")]
        path: String,
    },
    #[command(about = "print a file of an encrypted folder, or write it to a file here")]
    Get {
        #[arg(help = PATH)]
        path: String,
        #[arg(help = TO)]
        to: Option<PathBuf>,
    },
    #[command(about = "put a file into an encrypted folder")]
    Put {
        #[arg(help = "the file here, or - for stdin")]
        from: PathBuf,
        #[arg(help = "where it goes; ending in / it keeps the file's own name")]
        path: String,
        #[arg(long, help = "write over the file that is there")]
        replace: bool,
        #[command(flatten)]
        said: Message,
    },
    #[command(about = "make a folder in an encrypted folder")]
    Mkdir {
        #[arg(help = PATH)]
        path: String,
        #[command(flatten)]
        said: Message,
    },
    #[command(about = "move or rename a file or folder within its encrypted folder")]
    Move {
        #[arg(help = PATH)]
        from: String,
        #[arg(help = "its new path")]
        to: String,
        #[command(flatten)]
        said: Message,
    },
    #[command(about = "remove a file or folder of an encrypted folder")]
    Remove {
        #[arg(help = PATH)]
        path: String,
        #[arg(long, help = "a folder with everything in it")]
        all: bool,
        #[command(flatten)]
        said: Message,
    },
    #[command(
        about = "find words in the names and texts of an encrypted folder, searched on this computer"
    )]
    Find {
        #[arg(help = "the folder; '' for your own")]
        folder: String,
        #[arg(required = true, help = "the words")]
        words: Vec<String>,
    },
    #[command(
        about = "encrypt a folder for good to the readers of a policy, numbered as the ownership \
                 program keeps it: `ducktape schema ownership` tells how to make one and list yours"
    )]
    EncryptFolder {
        #[arg(help = "the folder, which is empty or not there yet")]
        path: String,
        #[arg(long, help = "the policy whose people read it")]
        read: u64,
        #[arg(long, help = "the policy whose people may recover it")]
        recover: u64,
        #[arg(long, help = "the policy whose people may audit it")]
        audit: u64,
        #[arg(
            long,
            help = "let the company's own nodes read it too, and answer searches in it"
        )]
        company: bool,
    },
    #[command(
        about = "bring an encrypted folder's readers up to date: let in the people and devices its \
                 policy names that hold no key yet, and shut out those it names no more"
    )]
    Readers {
        #[arg(help = "the folder")]
        folder: String,
    },
    #[command(
        about = "start another folder in the place of one no device opens any more; what is in that \
                 one stays shut"
    )]
    StartAgain {
        #[arg(default_value = "", help = "the folder [default: your own]")]
        folder: String,
    },
}

const CONVERSATION: &str =
    "the conversation, by its id, or by the account number of whom you talk with";
const PATH: &str = "a path in an encrypted folder; with no / before it, in your own";
const TO: &str = "the file to write here [default: stdout]";

#[derive(Args)]
struct Message {
    #[arg(
        long,
        help = "what the change is for, in a group's folder; everyone on the network can read it"
    )]
    message: Option<String>,
}

fn here(what: impl std::fmt::Display, error: impl std::fmt::Display) -> Stop {
    Stop::Here(format!("{what}: {error}"))
}

pub fn run(cli: Cli) -> Result<(), Stop> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| here("cannot start", error))?;
    runtime.block_on(async {
        let person = opened(&cli).await?;
        cli.verb.done(&person).await
    })
}

fn password() -> Result<String, Stop> {
    match std::env::var("DUCKTAPE_PASSWORD") {
        Ok(password) => Ok(password),
        Err(_) => dialoguer::Password::new()
            .with_prompt("wallet password")
            .interact()
            .map_err(|error| here("the wallet's password was not read", error)),
    }
}

fn address(workspace: &Workspace) -> Result<String, Stop> {
    match workspace.http() {
        Ok(address) => Ok(format!("http://{address}")),
        Err(error) => Err(here(
            "the workspace names no node of its own, so name one with --node",
            error,
        )),
    }
}

/// Asked once, where a person can answer: no answer leaves the other app its place.
fn asks_to_take_over() -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    eprintln!(
        "Another app uses this wallet's key for what is encrypted. If it still runs, it would stop \
         opening what is new once this computer takes its place."
    );
    eprint!("Is that app gone, or was its data erased? [y/N] ");
    let mut answer = String::new();
    let read = std::io::stdin().read_line(&mut answer);
    read.is_ok() && ["y", "yes"].contains(&answer.trim().to_lowercase().as_str())
}

async fn opened(cli: &Cli) -> Result<Person<Node>, Stop> {
    let folder = match &cli.workspace {
        Some(folder) => folder.clone(),
        None => ducktape_home::root().map_err(Stop::Here)?,
    };
    let workspace = Workspace::at(folder);
    let wallet = keystore::wallet::active_user_key(workspace.dir()).map_err(Stop::Here)?;
    let address = match &cli.node {
        Some(address) => address.trim_end_matches('/').to_owned(),
        None => address(&workspace)?,
    };
    let unlocked = keystore::userkey::user_key_seed_at(&wallet, &password()?);
    let (kind, seed) = unlocked.map_err(Stop::Here)?;
    let key = kind.signer(&seed);
    let node = Node::at(address, key.clone());
    let chain = node.chain_id().await?;
    let waits = || eprintln!("ducktape-sealed: waiting for another one with this wallet to end");
    let shelf = |account| Shelf::open(shelf::beside(&wallet), chain, account, &seed, waits);
    let again = cli.again;
    let takes_over = Box::new(move || again || asks_to_take_over());
    Person::of(node, key.public_key(), shelf, takes_over).await
}

fn text_or_stdin(text: Option<String>) -> Result<String, Stop> {
    if let Some(text) = text {
        return Ok(text);
    }
    let mut read = String::new();
    let whole = std::io::stdin().read_to_string(&mut read);
    whole.map_err(|error| here("the message was not read", error))?;
    Ok(read)
}

fn recovery_words() -> Result<keystore::kind::Seed, Stop> {
    let typed = match std::io::stdin().is_terminal() {
        true => dialoguer::Password::new()
            .with_prompt("recovery words")
            .interact()
            .map_err(|error| here("the words were not read", error))?,
        false => text_or_stdin(None)?,
    };
    keystore::userkey::seed_of_mnemonic(&typed).map_err(Stop::Here)
}

fn source(from: &Path) -> Result<Source, Stop> {
    let unread = |error| here(from.display(), error);
    if from.as_os_str() == "-" {
        let mut bytes = Vec::new();
        std::io::stdin().read_to_end(&mut bytes).map_err(unread)?;
        return Ok(Source::Bytes(bytes));
    }
    let file = File::open(from).map_err(unread)?;
    let read = file.metadata().map_err(unread)?;
    match read.is_file() {
        true => Ok(Source::File {
            file: RefCell::new(file),
            size: read.len(),
        }),
        false => Err(Stop::Here(format!("{} is no file", from.display()))),
    }
}

fn attaching(from: &Path) -> Result<Attaching, Stop> {
    let plain = source(from)?;
    let name = from.file_name().unwrap_or(from.as_os_str());
    Ok(Attaching {
        name: name.to_string_lossy().into_owned(),
        plain,
    })
}

fn target(from: &Path, path: String) -> String {
    let name = from.file_name().and_then(|name| name.to_str());
    match (path.ends_with('/'), name) {
        (true, Some(name)) => format!("{path}{name}"),
        _ => path,
    }
}

/// Written whole, or as much of it as whoever reads the pipe wants.
fn print(bytes: &[u8]) -> Result<(), Stop> {
    let mut out = std::io::stdout().lock();
    match out.write_all(bytes).and_then(|()| out.flush()) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => Err(here("not printed", error)),
        _ => Ok(()),
    }
}

fn print_or_write(bytes: &[u8], to: Option<PathBuf>) -> Result<(), Stop> {
    match to {
        None => print(bytes),
        Some(to) => std::fs::write(&to, bytes).map_err(|error| here(to.display(), error)),
    }
}

/// Another's words as a terminal shows them safely: no control character but `kept` ones reaches it.
fn shown(text: &str, kept: &[char]) -> String {
    let safe = |c: char| match c.is_control() && !kept.contains(&c) {
        true => char::REPLACEMENT_CHARACTER,
        false => c,
    };
    text.chars().map(safe).collect()
}

pub fn line(line: &Line) -> String {
    let time = DateTime::from_timestamp_millis(line.time as i64).unwrap_or_default();
    let time = time.format("%Y-%m-%dT%H:%MZ");
    let words = match &line.said {
        Said::Words(words) => shown(words, &['\n', '\t']),
        Said::Unopened => "(does not open on this computer)".to_owned(),
        Said::Deleted => "(deleted)".to_owned(),
    };
    let files = (1..).zip(&line.files).map(|(number, file)| {
        let name = shown(&file.name, &[]);
        format!("[file {number}: {name}, {} bytes]", file.size)
    });
    let words = std::iter::once(words).filter(|words| !words.is_empty());
    let said: Vec<String> = words.chain(files).collect();
    let said = said.join("\n").replace('\n', "\n    ");
    let replies = match line.replies {
        0 => String::new(),
        1 => "  [1 reply]".to_owned(),
        replies => format!("  [{replies} replies]"),
    };
    format!(
        "{} {time} {}: {said}{replies}\n",
        line.seq,
        shown(&line.who, &[])
    )
}

pub fn entry(entry: &Entry) -> String {
    let path = shown(&entry.path, &[]);
    match entry.size {
        Some(size) => format!("{size}\t{path}\n"),
        None => format!("-\t{path}/\n"),
    }
}

fn tell_readers(folder: &str, stands: &Stands) {
    let waits = match stands {
        Stands::Adding(accounts) => format!("{accounts} of its readers cannot open it yet"),
        Stands::Behind => "someone who may not read it any more still can".to_owned(),
        _ => return,
    };
    let folder = typed(folder);
    eprintln!("ducktape-sealed: {waits}: `ducktape-sealed readers {folder}` settles it");
}

impl Verb {
    async fn done<N: Net>(self, person: &Person<N>) -> Result<(), Stop> {
        match self {
            Verb::Rooms => {
                let mut listed = String::new();
                for room in person.conversations().await? {
                    let stands = match room.is_sealed {
                        true => "encrypted",
                        false => "encrypted from its first message on",
                    };
                    let name = shown(&room.name, &[]);
                    listed.push_str(&format!("{}\t{name}\t{stands}\n", room.id));
                }
                print(listed.as_bytes())
            }
            Verb::Read {
                conversation,
                limit,
                before,
                thread,
            } => {
                let asked = Asked {
                    limit,
                    before,
                    thread,
                };
                let lines = person.read(&conversation, &asked).await?;
                print(lines.iter().map(line).collect::<String>().as_bytes())
            }
            Verb::Post {
                conversation,
                text,
                files,
                reply_to,
            } => {
                let files = files.iter().map(|file| attaching(file));
                let files = files.collect::<Result<Vec<_>, _>>()?;
                let text = match (text, files.is_empty()) {
                    (None, false) => String::new(),
                    (text, _) => text_or_stdin(text)?,
                };
                person.post(&conversation, &text, &files, reply_to).await
            }
            Verb::Fetch {
                conversation,
                message,
                to,
                file,
            } => {
                let bytes = person.fetch(&conversation, message, file).await?;
                print_or_write(&bytes, to)
            }
            Verb::Encrypt { room } => person.encrypt(&room).await,
            Verb::Recover => {
                let words = recovery_words()?;
                person.recovers(&words).await
            }
            Verb::List { path } => {
                let (entries, stands) = person.list(&path).await?;
                tell_readers(&path, &stands);
                print(entries.iter().map(entry).collect::<String>().as_bytes())
            }
            Verb::Get { path, to } => {
                let bytes = person.get(&path).await?;
                print_or_write(&bytes, to)
            }
            Verb::Put {
                from,
                path,
                replace,
                said,
            } => {
                let (plain, path) = (source(&from)?, target(&from, path));
                person
                    .put(plain, &path, replace, said.message.as_deref())
                    .await
            }
            Verb::Mkdir { path, said } => person.mkdir(&path, said.message.as_deref()).await,
            Verb::Move { from, to, said } => {
                person.rename(&from, &to, said.message.as_deref()).await
            }
            Verb::Remove { path, all, said } => {
                person.remove(&path, all, said.message.as_deref()).await
            }
            Verb::Find { folder, words } => {
                let mut found = String::new();
                for (path, hit) in person.find(&folder, &words.join(" ")).await? {
                    let said = hit.said.map(|said| format!(": {}", shown(&said, &[])));
                    let path = shown(&path, &[]);
                    found.push_str(&format!("{path}{}\n", said.unwrap_or_default()));
                }
                print(found.as_bytes())
            }
            Verb::EncryptFolder {
                path,
                read,
                recover,
                audit,
                company,
            } => {
                let policies = Policies {
                    read,
                    recover,
                    audit,
                };
                let layout = match company {
                    true => Layout::Company,
                    false => Layout::Shared,
                };
                person.seal_folder(&path, policies, layout).await
            }
            Verb::Readers { folder } => person.brings_readers_up(&folder).await,
            Verb::StartAgain { folder } => {
                let started = person.starts_again(&folder).await?;
                print(format!("{started}\n").as_bytes())
            }
        }
    }
}
