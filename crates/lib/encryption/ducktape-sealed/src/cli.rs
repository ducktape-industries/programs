//! The commands, what each prints, and the wallet and node they stand on.
use std::cell::RefCell;
use std::fs::File;
use std::io::{self, ErrorKind, IsTerminal as _, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use chrono::DateTime;
use clap::{Args, Parser, Subcommand};
use error::Error;
use files_contract::Layout;
use files_sealed::Stands;
use keyscheme::Signer;
use keystore::kind::Seed;
use node_home::Workspace;
use sealed_talk_trait::NotAnswered;

use crate::folders::{Entry, Policies};
use crate::hand::Source;
use crate::lent::Lent;
use crate::net::{Net, Node};
use crate::paper::{Paper, joins_by_words};
use crate::person::Person;
use crate::rooms::{Asked, Attaching, Line, Said};
use crate::shelf::{self, Shelf};
use crate::stop::{Stop, typed};

pub mod key;
pub mod mail;
pub mod secrets;

use self::secrets::Handing;

#[derive(Parser)]
#[command(
    name = "ducktape-sealed",
    version,
    about = "read and write your encrypted conversations, folders, mail and secrets from this \
             terminal",
    long_about = concat!(
        "ducktape-sealed reads and writes your encrypted conversations, folders, mail and secrets\n",
        "with the wallet key of this computer, one more device of your account. No app has to be\n",
        "here, and none has to be open. What it keeps to open them lies sealed beside the wallet\n",
        "key.\n\n",
        "The key has to be on your account: `ducktape device join` puts a key of this computer's own\n",
        "there. Taking that key off your account ends what this computer reads from then on.\n\n",
        "Where every device of yours is lost, `ducktape-sealed recover` brings you back with your\n",
        "recovery words, which `ducktape-sealed recovery-words` makes while you have one."
    ),
    after_help = concat!(
        "To start:\n",
        "  ducktape-sealed rooms                   your encrypted conversations\n",
        "  ducktape-sealed read dm-3-12            what was said in one, the newest last\n",
        "  ducktape-sealed post 12 'See you at 9'  write to account 12\n",
        "  ducktape-sealed post 12 --file map.png  send account 12 a file\n",
        "  ducktape-sealed ask 8 'What is due?'    ask the agent of account 8 in a quickchat\n",
        "  ducktape-sealed fetch 12 45 map.png     write the file that came with message 45\n",
        "  ducktape-sealed list                    your own encrypted folder\n",
        "  ducktape-sealed put plan.md plan.md     put a file in it\n",
        "  ducktape-sealed get plan.md             print one\n",
        "  ducktape-sealed mail addresses          the addresses whose mail you read\n",
        "  ducktape-sealed mail list ADDRESS       what came to one\n",
        "  ducktape-sealed secret put github       keep a password, a key or a token\n",
        "  ducktape-sealed secret share github 12  let account 12 read it\n",
        "  ducktape-sealed key list                which of your devices have your encryption key\n",
        "  ducktape-sealed recovery-words          words on paper that bring you back\n\n",
        "A path with no / before it is in your own encrypted folder.\n",
        "The wallet's password is asked for, or read from $DUCKTAPE_PASSWORD."
    )
)]
pub struct Cli {
    #[command(flatten)]
    place: Place,
    #[command(subcommand)]
    command: Command,
}

/// The wallet this computer speaks with, and the node it speaks to.
#[derive(Args)]
struct Place {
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
}

#[derive(Subcommand)]
enum Command {
    #[command(flatten)]
    OnAccount(Verb),
    #[command(
        about = "come back with your account's recovery words, where no device of yours is left: put \
                 this computer on your account, if it is on none, and open the messages, mail and \
                 secrets from before; the words are read from the terminal or stdin, and kept \
                 nowhere"
    )]
    Recover,
    #[command(
        about = "keep passwords, keys and tokens that only the devices of the people you choose open"
    )]
    Secret {
        #[command(subcommand)]
        verb: secrets::Verb,
    },
    #[command(
        about = "see which of your devices have your encryption key, which opens what is encrypted \
                 for you"
    )]
    Key {
        #[command(subcommand)]
        verb: key::Verb,
    },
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
    #[command(
        about = "ask an agent in a quickchat, encrypted: in the one you have going with it, so it \
                 knows what was said there before. Prints the quickchat's id, for `read`"
    )]
    Ask {
        #[arg(help = "the agent, by its account number")]
        agent: u64,
        #[arg(help = "the question, in Markdown [default: read from stdin, or none with --file]")]
        text: Option<String>,
        #[arg(
            long = "file",
            value_name = "FILE",
            help = "a file here to send with it; --file again sends another"
        )]
        files: Vec<PathBuf>,
        #[arg(
            long,
            help = "in a quickchat of its own, where the agent knows nothing of the others; `post` \
                    goes on in it"
        )]
        new: bool,
    },
    #[command(about = "name one of your encrypted quickchats, for your devices alone to read")]
    Name {
        #[arg(help = "the quickchat, by its id, like quickchat/12")]
        quickchat: String,
        #[arg(help = "what to call it")]
        name: String,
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
    #[command(about = "print what an agent keeps of your encrypted conversation with it")]
    Notes {
        #[arg(help = CONVERSATION)]
        conversation: String,
        #[arg(long, help = "clear it for good")]
        clear: bool,
    },
    #[command(
        about = "ask the agent of an encrypted conversation again, where it failed to answer the \
                 last message"
    )]
    AskAgain {
        #[arg(help = CONVERSATION)]
        conversation: String,
    },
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
    #[command(about = "read and write mail at the network's own addresses")]
    Mail {
        #[command(subcommand)]
        verb: mail::Verb,
    },
    #[command(
        about = "make recovery words for your account and print them, this once: twelve words that \
                 bring you back where every device of yours is lost. Words made before them go on \
                 working until their key is taken off your account"
    )]
    RecoveryWords,
}

const CONVERSATION: &str = "the conversation, by its id as `rooms` lists it, or a direct one by the \
                            account number of whom you talk with";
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

pub fn run(cli: Cli) -> Result<ExitCode, Stop> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| here("cannot start", error))?;
    let handing = runtime.block_on(done(&cli.place, cli.command))?;
    handing.map_or(Ok(ExitCode::SUCCESS), Handing::runs)
}

async fn done(place: &Place, command: Command) -> Result<Option<Handing>, Stop> {
    let verb = match command {
        Command::Secret { verb } => verb,
        Command::OnAccount(verb) => {
            let desk = Desk::of(place).await?;
            return verb.done(&desk.person().await?).await.map(|()| None);
        }
        Command::Recover => {
            let desk = Desk::of(place).await?;
            return desk.recovers().await.map(|()| None);
        }
        Command::Key { verb } => {
            let desk = Desk::of(place).await?;
            let done = verb.done(&desk.person_or_agent().await?).await;
            return done.map(|()| None);
        }
    };
    let lent = match place.wallet() {
        Ok(_) => None,
        Err(_) => Lent::to_this_shell(),
    };
    if let Some(lent) = lent {
        return verb.done_by_the_lent(&lent?).await.map(|()| None);
    }
    let desk = Desk::of(place).await?;
    verb.done(&desk.person_or_agent().await?).await
}

const PASSWORD: &str = "DUCKTAPE_PASSWORD";

fn password() -> Result<String, Stop> {
    match std::env::var(PASSWORD) {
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

impl Place {
    /// The workspace, and the file of the wallet key it uses.
    fn wallet(&self) -> Result<(Workspace, PathBuf), Stop> {
        let folder = match &self.workspace {
            Some(folder) => folder.clone(),
            None => ducktape_home::root().map_err(Stop::Here)?,
        };
        let workspace = Workspace::at(folder);
        let wallet = keystore::wallet::active_user_key(workspace.dir()).map_err(Stop::Here)?;
        Ok((workspace, wallet))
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

/// This computer: the wallet key it speaks with, and the network its workspace's node is of.
struct Desk {
    wallet: PathBuf,
    seed: Seed,
    key: Arc<dyn Signer>,
    address: String,
    chain: String,
    again: bool,
}

impl Desk {
    async fn of(place: &Place) -> Result<Self, Stop> {
        let (workspace, wallet) = place.wallet()?;
        let address = match &place.node {
            Some(address) => address.trim_end_matches('/').to_owned(),
            None => address(&workspace)?,
        };
        let unlocked = keystore::userkey::user_key_seed_at(&wallet, &password()?);
        let (kind, seed) = unlocked.map_err(Stop::Here)?;
        let key = kind.signer(&seed);
        let chain = Node::at(address.clone(), key.clone()).chain_id().await?;
        Ok(Self {
            wallet,
            seed,
            key,
            address,
            chain,
            again: place.again,
        })
    }

    fn node(&self, key: &Arc<dyn Signer>) -> Node {
        Node::at(self.address.clone(), key.clone())
    }

    fn shelf(&self) -> impl FnOnce(u64) -> Result<Shelf, Error> + use<'_> {
        let waits =
            || eprintln!("ducktape-sealed: waiting for another one with this wallet to end");
        let (folder, chain) = (shelf::beside(&self.wallet), self.chain.clone());
        move |account| Shelf::open(folder, chain, account, &self.seed, waits)
    }

    fn takes_over(&self) -> Box<dyn Fn() -> bool> {
        let again = self.again;
        Box::new(move || again || asks_to_take_over())
    }

    async fn person(&self) -> Result<Person<Node>, Stop> {
        Person::of(self.node(&self.key), self.shelf(), self.takes_over()).await
    }

    async fn person_or_agent(&self) -> Result<Person<Node>, Stop> {
        Person::or_agent(self.node(&self.key), self.shelf(), self.takes_over()).await
    }

    async fn recovers(&self) -> Result<(), Stop> {
        let papers = Paper::by_each_key_of(&recovery_words()?)?;
        let speaks_by = |paper: &Paper| self.node(&paper.signer);
        let label = identity_client::label("ducktape");
        let paper = joins_by_words(papers, speaks_by, &*self.key, label, &self.chain).await?;
        self.person().await?.recovers(&paper).await
    }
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

fn recovery_words() -> Result<String, Stop> {
    match std::io::stdin().is_terminal() {
        true => dialoguer::Password::new()
            .with_prompt("recovery words")
            .interact()
            .map_err(|error| here("the words were not read", error)),
        false => text_or_stdin(None),
    }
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

/// A message as it was given: its words, from stdin where none were and no file is, and its files.
fn message(text: Option<String>, files: &[PathBuf]) -> Result<(String, Vec<Attaching>), Stop> {
    let files = files.iter().map(|file| attaching(file));
    let files = files.collect::<Result<Vec<_>, _>>()?;
    let text = match (text, files.is_empty()) {
        (None, false) => String::new(),
        (text, _) => text_or_stdin(text)?,
    };
    Ok((text, files))
}

fn target(from: &Path, path: String) -> String {
    let name = from.file_name().and_then(|name| name.to_str());
    match (path.ends_with('/'), name) {
        (true, Some(name)) => format!("{path}{name}"),
        _ => path,
    }
}

fn printed_whole(bytes: &[u8]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(bytes)?;
    out.flush()
}

/// Written whole, or as much of it as whoever reads the pipe wants.
fn print(bytes: &[u8]) -> Result<(), Stop> {
    match printed_whole(bytes) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => Err(here("not printed", error)),
        _ => Ok(()),
    }
}

fn show_words(words: &str, open_all: bool) -> io::Result<()> {
    eprintln!(
        "Write these words down, in order: they are not shown again. Whoever has them gets into \
         your account and opens its old encrypted messages, its mail and its secrets."
    );
    if !open_all {
        eprintln!(
            "They do not open all of those yet. They do once a device that reads them has opened \
             the app, with Email, Secrets and Encryption key in it, or run `ducktape-sealed read`, \
             `ducktape-sealed mail keys`, `ducktape-sealed secret list` and `ducktape-sealed key \
             list`, after this."
        );
    }
    printed_whole(format!("{words}\n").as_bytes())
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

fn time(millis: u64) -> String {
    let time = DateTime::from_timestamp_millis(millis as i64).unwrap_or_default();
    time.format("%Y-%m-%dT%H:%MZ").to_string()
}

pub fn line(line: &Line) -> String {
    let time = time(line.time);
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

fn tell_stopped(why: &NotAnswered, conversation: &str) {
    let conversation = typed(conversation);
    let said = match why {
        NotAnswered::Failed(why) if why.is_empty() => format!(
            "the agent did not answer. `ducktape-sealed ask-again {conversation}` asks it again"
        ),
        NotAnswered::Failed(why) => format!(
            "the agent did not answer: {}. `ducktape-sealed ask-again {conversation}` asks it again",
            shown(why, &[])
        ),
        NotAnswered::Refused => "the agent's model refused the last message, so no answer is \
                                 coming: the next one is answered as usual"
            .to_owned(),
        NotAnswered::Paused => {
            "the agent takes no messages now: it is paused, or nobody runs it any more".to_owned()
        }
        NotAnswered::Unheard => {
            "the agent does not answer you: whoever manages it says whom it answers".to_owned()
        }
        NotAnswered::Silent => {
            "the agent read the last message and wrote no answer: write again if you need one"
                .to_owned()
        }
    };
    eprintln!("ducktape-sealed: {said}");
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
                let heard = person.read(&conversation, &asked).await?;
                if let Some(why) = &heard.stopped {
                    tell_stopped(why, &conversation);
                }
                print(heard.lines.iter().map(line).collect::<String>().as_bytes())
            }
            Verb::Post {
                conversation,
                text,
                files,
                reply_to,
            } => {
                let (text, files) = message(text, &files)?;
                person.post(&conversation, &text, &files, reply_to).await
            }
            Verb::Ask {
                agent,
                text,
                files,
                new,
            } => {
                let (text, files) = message(text, &files)?;
                let asked = person.ask(agent, &text, &files, new).await?;
                print(format!("{asked}\n").as_bytes())
            }
            Verb::Name { quickchat, name } => person.names_quickchat(&quickchat, &name).await,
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
            Verb::Notes {
                conversation,
                clear: true,
            } => person.clears_notes(&conversation).await,
            Verb::Notes {
                conversation,
                clear: false,
            } => {
                let notes = person.notes(&conversation).await?;
                let notes = notes.map(|notes| shown(&notes, &['\n', '\t']) + "\n");
                print(notes.unwrap_or_default().as_bytes())
            }
            Verb::AskAgain { conversation } => person.asks_again(&conversation).await,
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
            Verb::Mail { verb } => verb.done(person).await,
            Verb::RecoveryWords => person.makes_words(show_words).await,
        }
    }
}
