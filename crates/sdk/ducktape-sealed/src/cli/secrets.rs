//! The commands of a person's secrets, what each prints, and the command a value is handed to.
use std::ffi::OsString;
use std::io::{self, ErrorKind, IsTerminal as _, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};

use clap::Subcommand;
use secrets_contract::{AccountNumber, CopyState, ReaderStanding, RefRow, SecretRef};
use secrets_sealed::{Stands, ToChange};
use zeroize::Zeroizing;

use super::{PASSWORD, here, print, shown, time};
use crate::lent::Lent;
use crate::net::Net;
use crate::person::Person;
use crate::rooms::named_by;
use crate::secrets::{Given, Listed, Shown, called, may_let_in, puts, refer};
use crate::stop::{Stop, typed};

#[derive(Subcommand)]
pub enum Verb {
    #[command(
        about = "list your secrets and those others let you read, or show who may open one and \
                 whether its value should be changed; lets your other computers in, too"
    )]
    List {
        #[arg(help = NAME)]
        name: Option<String>,
    },
    #[command(
        about = "keep a value under a name, sealed on this computer to you and to those you let \
                 read it; over one that is there, everyone who may read that one gets the new one"
    )]
    Put {
        #[arg(help = NAME)]
        name: String,
        #[arg(
            help = "a file here that holds the value [default: asked for at a terminal, else read \
                    from stdin]. A file or stdin is kept to the byte, a last line's end too"
        )]
        from: Option<PathBuf>,
        #[arg(long, help = "what people see of it beside its name")]
        label: Option<String>,
        #[arg(
            long = "for",
            value_name = "ACCOUNT",
            help = "an account to let read it, by its number; more than one with --for again"
        )]
        readers: Vec<AccountNumber>,
        #[arg(long, help = TO_AGENTS)]
        to_agents: bool,
    },
    #[command(about = "print a value, or write it to a file here that only you can read")]
    Get {
        #[arg(help = NAME)]
        name: String,
        #[arg(help = "the file to write here [default: stdout]")]
        to: Option<PathBuf>,
    },
    #[command(
        about = "run a command that is handed values and nothing else of yours, and end as it ends",
        after_help = "For example:\n  \
            ducktape-sealed secret run --env GITHUB_TOKEN=github -- gh release list\n  \
            ducktape-sealed secret run --stdin 15/registry -- docker login --password-stdin\n\n\
            The command knows the values from then on, so one that prints them shows them."
    )]
    Run {
        #[arg(
            long,
            value_name = "VAR=NAME",
            required_unless_present = "stdin",
            help = "hand a secret to it as this environment variable, without a line's end after \
                    it; more than one with --env again"
        )]
        env: Vec<String>,
        #[arg(
            long,
            value_name = "NAME",
            help = "give it a secret, to the byte, to read on stdin"
        )]
        stdin: Option<String>,
        #[arg(last = true, required = true, help = "the command and its arguments")]
        command: Vec<OsString>,
    },
    #[command(about = "let accounts read a secret of yours, from now on")]
    Share {
        #[arg(help = NAME)]
        name: String,
        #[arg(required = true, help = "the accounts, by their numbers")]
        accounts: Vec<AccountNumber>,
        #[arg(long, help = TO_AGENTS)]
        to_agents: bool,
    },
    #[command(about = "stop accounts from reading a secret of yours")]
    Unshare {
        #[arg(help = NAME)]
        name: String,
        #[arg(required = true, help = "the accounts, by their numbers")]
        accounts: Vec<AccountNumber>,
    },
    #[command(about = "remove a secret of yours, with every copy of its value")]
    Remove {
        #[arg(help = NAME)]
        name: String,
    },
    #[command(
        about = "let this computer open your secrets where no other device of yours is left: what \
                 is put from then on opens, and what was put before stays shut unless your recovery \
                 words (`ducktape-sealed recover`) open it"
    )]
    StartAgain,
}

const NAME: &str = "the secret, by its name; another's by its maker's number and its name, like \
                    15/github";
const TO_AGENTS: &str = "let agents read it without being asked: what an agent may read opens on the \
                         computer that keeps its key, for whoever controls that computer";

/// A command of this computer, and the values it is handed.
pub struct Handing {
    pub command: Vec<OsString>,
    pub env: Vec<(String, Zeroizing<String>)>,
    pub stdin: Option<Zeroizing<Vec<u8>>>,
}

impl Handing {
    /// Runs it to its end, once nothing of this program waits on it any more.
    pub fn runs(self) -> Result<ExitCode, Stop> {
        let Some((program, args)) = self.command.split_first() else {
            return Err(Stop::Here("no command was named".to_owned()));
        };
        let failed = |error| here(program.to_string_lossy(), error);
        let mut command = std::process::Command::new(program);
        command.args(args).env_remove(PASSWORD);
        for (name, value) in &self.env {
            command.env(name, value.as_str());
        }
        if self.stdin.is_some() {
            command.stdin(Stdio::piped());
        }
        let mut child = command.spawn().map_err(failed)?;
        let reads = child.stdin.take().zip(self.stdin);
        let handed = reads.map_or(Ok(()), |(mut stdin, value)| stdin.write_all(&value));
        let ended = child.wait().map_err(failed)?;
        match handed {
            Err(error) if error.kind() != ErrorKind::BrokenPipe => return Err(failed(error)),
            _ => {}
        }
        let code = ended.code().and_then(|code| u8::try_from(code).ok());
        Ok(code.map_or(ExitCode::FAILURE, ExitCode::from))
    }
}

/// Which secret goes into which variable, as `VAR=NAME` says it.
fn variable(said: &str) -> Result<(&str, &str), Stop> {
    let parts = said.split_once('=');
    let parts = parts.filter(|(variable, named)| !variable.is_empty() & !named.is_empty());
    parts.ok_or_else(|| {
        Stop::Here(format!(
            "--env {said} says no variable and secret: write it like GITHUB_TOKEN=github"
        ))
    })
}

/// A value as an environment variable holds it: text, without the one line's end a file ends in.
fn for_a_variable(named: &str, value: &[u8]) -> Result<Zeroizing<String>, Stop> {
    let value = value.strip_suffix(b"\n").unwrap_or(value);
    let value = value.strip_suffix(b"\r").unwrap_or(value);
    let text = std::str::from_utf8(value).ok();
    let text = text.filter(|text| !text.contains('\0'));
    let text = text.ok_or_else(|| Stop::NotForAVariable(named.to_owned()))?;
    Ok(Zeroizing::new(text.to_owned()))
}

pub async fn handing<N: Net>(
    person: &Person<N>,
    env: &[String],
    stdin: Option<String>,
    command: Vec<OsString>,
) -> Result<Handing, Stop> {
    let variables = env.iter().map(|said| variable(said));
    let variables = variables.collect::<Result<Vec<_>, _>>()?;
    let named = variables.iter().map(|(_, named)| *named);
    let named: Vec<&str> = named.chain(stdin.as_deref()).collect();
    let mut opened = person.opens_secrets(&named).await?.into_iter();
    let mut env = Vec::new();
    for ((variable, named), opened) in variables.into_iter().zip(&mut opened) {
        let value = for_a_variable(named, &opened.value)?;
        env.push((variable.to_owned(), value));
    }
    Ok(Handing {
        command,
        env,
        stdin: opened.next().map(|opened| opened.value),
    })
}

fn value(from: Option<&Path>) -> Result<Zeroizing<Vec<u8>>, Stop> {
    let mut stdin = io::stdin();
    let from = from.filter(|from| from.as_os_str() != "-");
    let mut read = Zeroizing::new(Vec::new());
    match from {
        Some(file) => {
            let bytes = std::fs::read(file).map_err(|error| here(file.display(), error))?;
            read = Zeroizing::new(bytes);
        }
        None if stdin.is_terminal() => {
            let typed = dialoguer::Password::new()
                .with_prompt("value")
                .with_confirmation("the same once more", "the two are not the same")
                .interact();
            let typed = typed.map_err(|error| here("the value was not read", error))?;
            read = Zeroizing::new(typed.into_bytes());
        }
        None => {
            let whole = stdin.read_to_end(&mut read);
            whole.map_err(|error| here("the value was not read", error))?;
        }
    }
    match read.is_empty() {
        true => Err(Stop::Here(
            "the value is empty, so nothing was put".to_owned(),
        )),
        false => Ok(read),
    }
}

fn agrees(to_agents: bool, warning: &str) -> bool {
    if to_agents {
        return true;
    }
    if !io::stdin().is_terminal() {
        return false;
    }
    let asked = dialoguer::Confirm::new()
        .with_prompt(format!("{warning}. Let it read this?"))
        .default(false)
        .interact();
    asked.unwrap_or(false)
}

/// Written whole, in a file that only this computer's user can read.
fn kept_here(bytes: &[u8], to: &Path) -> Result<(), Stop> {
    let folder = match to.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    let written = tempfile::NamedTempFile::new_in(folder).and_then(|mut file| {
        file.write_all(bytes)?;
        file.persist(to).map_err(|error| error.error)
    });
    written.map(drop).map_err(|error| here(to.display(), error))
}

fn accounts(accounts: &[AccountNumber]) -> String {
    let named: Vec<String> = accounts
        .iter()
        .map(|one| format!("account {one}"))
        .collect();
    match named.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, before)) => format!("{} and {last}", before.join(", ")),
        None => String::new(),
    }
}

fn tell_who_waits(waiting: &[AccountNumber]) {
    if waiting.is_empty() {
        return;
    }
    let them = accounts(waiting);
    eprintln!(
        "ducktape-sealed: {them} cannot open it yet. Have them open Secrets in the app once, or run \
         `ducktape-sealed secret list`; a device of yours then seals them a copy as it opens \
         Secrets, or runs that command"
    );
}

/// Why a value should be changed where it is used, each reason a line of its own.
fn why_change(why: &ToChange) -> Vec<String> {
    let mut reasons = Vec::new();
    if why.was_in_vault {
        reasons.push("an older Secrets kept it readable on a computer of the network".to_owned());
    }
    if !why.key_left.is_empty() {
        let of = accounts(&why.key_left);
        reasons.push(format!(
            "a device or recovery words that could open it have left {of}"
        ));
    }
    if !why.taken_off.is_empty() {
        let them = accounts(&why.taken_off);
        reasons.push(format!("{them} may have seen it before being taken off"));
    }
    reasons
}

fn opens(reader: &ReaderStanding) -> bool {
    matches!(reader.state, CopyState::Opens | CopyState::UnderEarlierKey)
}

fn one_line(stands: &Stands) -> String {
    if stands.value.is_none() {
        return "has no value yet".to_owned();
    }
    let others = stands.readers.iter().filter(|reader| opens(reader)).count();
    let who = match (opens(&stands.owner), others) {
        (true, 0) => "you alone open it".to_owned(),
        (true, 1) => "you and one other open it".to_owned(),
        (true, others) => format!("you and {others} others open it"),
        (false, _) => "you have no copy of it yet".to_owned(),
    };
    match stands.to_change().is_nothing() {
        true => who,
        false => format!("{who}; change it where it is used, then put the new one"),
    }
}

fn row(row: &RefRow, me: AccountNumber, stands: &str) -> String {
    let of = SecretRef {
        owner: row.owner,
        name: row.name.clone(),
    };
    let (name, label) = (shown(&called(&of, me), &[]), shown(&row.secret.label, &[]));
    format!("{name}\t{label}\t{stands}\n")
}

pub fn listed(listed: &Listed, me: AccountNumber) -> String {
    let mine = (listed.mine.iter()).map(|(mine, stands)| row(mine, me, &one_line(stands)));
    let shared = listed.shared.iter();
    let shared = shared.map(|theirs| {
        let whose = format!("account {} lets you read it", theirs.owner);
        row(theirs, me, &whose)
    });
    mine.chain(shared).collect()
}

fn state(state: CopyState) -> &'static str {
    match state {
        CopyState::Opens => "opens it",
        CopyState::UnderEarlierKey => {
            "opens it, by a key from before a device left: it gets the next as it opens Secrets again"
        }
        CopyState::NoKey => "may read it, and has not opened Secrets yet, so it has no copy",
        CopyState::NoCopy => "may read it, and waits for a device of its maker's to seal it a copy",
        CopyState::TakenOff => "was taken off, and may have seen it",
        CopyState::NoValue => "may read it",
    }
}

pub fn detailed(secret: &Shown, me: AccountNumber) -> String {
    let Shown { of, stands, names } = secret;
    let mut said = format!("{}\n", shown(&called(of, me), &[]));
    let value = match &stands.value {
        None => "it has no value yet".to_owned(),
        Some(value) => match value.put {
            Some(put) => format!("its value was put {}", time(put)),
            None => "its value was put into an older Secrets".to_owned(),
        },
    };
    said.push_str(&format!("    {value}\n"));
    if stands.plain_on.is_some() {
        said.push_str(
            "    a computer of the network still keeps it readable, until its maker has opened \
             Secrets once\n",
        );
    }
    for reader in std::iter::once(&stands.owner).chain(&stands.readers) {
        let name = shown(&named_by(names, reader.account), &[]);
        let state = state(reader.state);
        said.push_str(&format!("    {name} ({}): {state}\n", reader.account));
    }
    let reasons = why_change(&stands.to_change());
    if !reasons.is_empty() {
        said.push_str("    change it where it is used, then put the new one:\n");
        let reasons = reasons.iter().map(|why| format!("        {why}\n"));
        said.extend(reasons);
    }
    said
}

fn prints_value(value: &[u8]) -> Result<(), Stop> {
    print(value)?;
    let runs_on = io::stdout().is_terminal() & !value.ends_with(b"\n");
    match runs_on {
        true => print(b"\n"),
        false => Ok(()),
    }
}

impl Verb {
    pub async fn done<N: Net>(self, person: &Person<N>) -> Result<Option<Handing>, Stop> {
        let me = person.account;
        match self {
            Verb::List { name: None } => {
                print(listed(&person.lists_secrets().await?, me).as_bytes())?;
            }
            Verb::List { name: Some(name) } => {
                print(detailed(&person.shows_secret(&name).await?, me).as_bytes())?;
            }
            Verb::Put {
                name,
                from,
                label,
                readers,
                to_agents,
            } => {
                let agrees = |warning: &str| agrees(to_agents, warning);
                may_let_in(&person.for_secrets, &readers, agrees).await?;
                let given = Given {
                    label,
                    readers,
                    value: value(from.as_deref())?,
                };
                tell_who_waits(&person.puts_secret(&name, &given).await?);
            }
            Verb::Get { name, to: None } if person.is_agent => {
                return Err(Stop::ReadByEveryone(name));
            }
            Verb::Get { name, to } => {
                let value = person.opens_secret(&name).await?.value;
                match to {
                    Some(to) => kept_here(&value, &to)?,
                    None => prints_value(&value)?,
                }
            }
            Verb::Run {
                env,
                stdin,
                command,
            } => return Ok(Some(handing(person, &env, stdin, command).await?)),
            Verb::Share {
                name,
                accounts,
                to_agents,
            } => {
                let agrees = |warning: &str| agrees(to_agents, warning);
                may_let_in(&person.for_secrets, &accounts, agrees).await?;
                tell_who_waits(&person.shares_secret(&name, &accounts).await?);
            }
            Verb::Unshare { name, accounts } => {
                person.unshares_secret(&name, accounts).await?;
                eprintln!(
                    "ducktape-sealed: whoever has seen it may still know it: change it where it is \
                     used, then `ducktape-sealed secret put {}`",
                    typed(&name)
                );
            }
            Verb::Remove { name } => person.removes_secret(&name).await?,
            Verb::StartAgain => person.enters_its_secrets(true).await?,
        }
        Ok(None)
    }

    /// What an agent with no key of its own can do: seal a value to those who can open one.
    pub async fn done_by_the_lent(self, lent: &Lent) -> Result<(), Stop> {
        let Verb::Put {
            name,
            from,
            label,
            readers,
            to_agents,
        } = self
        else {
            return Err(Stop::OnlyPuts);
        };
        let nobody = 0;
        let of = refer(&name, nobody);
        if of.owner == nobody {
            return Err(Stop::SaysNotWhose(name));
        }
        may_let_in(lent, &readers, |warning| agrees(to_agents, warning)).await?;
        let given = Given {
            label,
            readers,
            value: value(from.as_deref())?,
        };
        let waiting = puts(lent, &of, &given).await?;
        let waiting: Vec<AccountNumber> = (waiting.into_iter())
            .filter(|account| *account != of.owner)
            .collect();
        if !waiting.is_empty() {
            let them = accounts(&waiting);
            eprintln!(
                "ducktape-sealed: {them} cannot open it, since they have not opened Secrets yet. \
                 Have them open it in the app once, or run `ducktape-sealed secret list`, and then \
                 put the value again: no device of yours can seal them a copy of this one"
            );
        }
        Ok(())
    }
}
