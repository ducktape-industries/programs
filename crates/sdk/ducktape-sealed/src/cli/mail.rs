//! The commands of a person's mail and what each prints.
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use email_contract::{
    Appeared, File, Filling, LARGEST, Mailbox, Sender, Standing, Taking, ThreadId, Way,
};
use email_sealed::{Answered, Says, Unread, Unsealed, also_sent_to, formatted, parts, written};
use mail::reading::Read;

use super::{here, print, print_or_write, shown, text_or_stdin, time};
use crate::mail::{Address, Asked, Listed, New, Opened, Talk};
use crate::net::Net;
use crate::person::Person;
use crate::stop::{Stop, shut_by};

#[derive(Subcommand)]
pub enum Verb {
    #[command(
        about = "list the addresses you read, and whether each takes mail; under one that is an \
                 ending, like +orders@example.org, every address that got mail through it, the \
                 newest first"
    )]
    Addresses,
    #[command(
        about = "list what came to an address and what went from it, the newest first: the number of \
                 each thread, its time, whether something in it is new to you, the address it is at, \
                 who, and what it says. For an address that is an ending it lists every address under it"
    )]
    List {
        #[arg(help = ADDRESS)]
        address: String,
        #[arg(long, help = "the threads in its archive")]
        archived: bool,
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u64).range(1..=200),
              help = "how many threads")]
        limit: u64,
    },
    #[command(about = "print a thread, the newest mail last, and say that you have seen it")]
    Read {
        #[arg(help = THREAD)]
        thread: ThreadId,
    },
    #[command(about = "print a file that came with a mail, or write it to a file here")]
    File {
        #[arg(help = "the mail, by the number `mail read` shows it by")]
        mail: u64,
        #[arg(help = "the file, by its number there")]
        number: usize,
        #[arg(help = "the file to write here [default: stdout]")]
        to: Option<PathBuf>,
    },
    #[command(
        about = "answer whoever wrote a mail you read, whatever came after it; prints the number of \
                 its thread"
    )]
    Answer {
        #[arg(help = "the mail, by the number `mail read` shows it by")]
        mail: u64,
        #[arg(help = TEXT)]
        text: Option<String>,
        #[arg(
            long,
            help = "answer the others `mail read` says it was also sent to as well"
        )]
        all: bool,
        #[command(flatten)]
        with: With,
    },
    #[command(about = "send a new letter from an address; prints the number of its thread")]
    Write {
        #[arg(help = ADDRESS)]
        address: String,
        #[arg(help = TEXT)]
        text: Option<String>,
        #[arg(
            long,
            required = true,
            help = "whom it goes to: an address, or a name with one, like 'Mina Park \
                    <mina@example.com>'; more than one with commas between, or --to again"
        )]
        to: Vec<String>,
        #[arg(long, help = "what it is about")]
        subject: String,
        #[command(flatten)]
        with: With,
    },
    #[command(
        about = "send a letter that did not go out on its way once more; one nobody can tell of may \
                 then arrive twice"
    )]
    Again {
        #[arg(help = "the letter, by the number `mail read` shows it by")]
        mail: u64,
    },
    #[command(
        about = "seal one letter that an app is to send in words approved for it, and print it in \
                 hex, as the app's own op takes it. Whom it goes to and what fills its blanks are \
                 read by the mail server outside and by those who read the address, and by nobody \
                 else"
    )]
    ForApp {
        #[arg(help = ADDRESS)]
        address: String,
        #[arg(
            long,
            help = "the app, by the id of its program, like example/bookings"
        )]
        app: String,
        #[arg(
            long,
            value_name = "NAME",
            help = "the words, by the name they were approved under"
        )]
        words: String,
        #[arg(
            long,
            value_name = "ADDRESS",
            help = "whom it goes to, by the address alone"
        )]
        to: String,
        #[arg(
            long = "fill",
            value_name = "BLANK=WORDS",
            value_parser = filled,
            help = "what fills a blank of the words, by its name; --fill again for the next"
        )]
        blanks: Vec<(String, String)>,
    },
    #[command(
        about = "make or hand on the key of each address you read, where one is owed: an address \
                 takes no mail while it waits for a key, after someone or some device that held it \
                 left"
    )]
    Keys,
}

const ADDRESS: &str = "the address, like support@example.org";
const THREAD: &str = "the thread, by its number";
const TEXT: &str = "what it says [default: read from stdin]";
const FORMATTED: &str = "send the text laid out as it is marked: **bold**, *italic*, `code`, \
                         lines after - or 1. as a list, after > as a quote, after # as a heading, \
                         [words](https://example.com) as a link; and a line that is only \
                         ![what it shows](chart.png) as the picture of that name given with \
                         --attach, which then stands there";

#[derive(Args)]
pub struct With {
    #[arg(
        long,
        value_name = "FILE",
        help = "a file of this computer that goes with it; more than one with --attach again"
    )]
    attach: Vec<PathBuf>,
    #[arg(long, help = FORMATTED)]
    formatted: bool,
}

impl With {
    fn says(self, text: Option<String>) -> Result<Says, Stop> {
        let is_formatted = self.formatted;
        let files = self.read()?;
        let text = text_or_stdin(text)?;
        Ok(match is_formatted {
            true => formatted(&parts(&text, &files), files),
            false => Says { text, files },
        })
    }

    fn read(self) -> Result<Vec<File>, Stop> {
        let size = |path: &PathBuf| match std::fs::metadata(path) {
            Ok(file) => Ok(file.len()),
            Err(error) => Err(here(path.display(), error)),
        };
        let sizes: Vec<u64> = self.attach.iter().map(size).collect::<Result<_, _>>()?;
        if sizes.into_iter().fold(0, u64::saturating_add) > LARGEST {
            return Err(Stop::Unsealed(Unsealed::TooLarge));
        }
        self.attach.iter().map(|path| attached(path)).collect()
    }
}

fn attached(path: &Path) -> Result<File, Stop> {
    let bytes = std::fs::read(path).map_err(|error| here(path.display(), error))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    Ok(File {
        content_type: file_type::content_type(&name).to_owned(),
        name: name.into_owned(),
        bytes,
    })
}

fn filled(given: &str) -> Result<(String, String), String> {
    let (blank, words) = (given.split_once('='))
        .ok_or("say the blank's name, then = and what fills it, like day='2 January'")?;
    Ok((blank.to_owned(), words.to_owned()))
}

fn line(text: &str) -> String {
    shown(text, &[])
}

fn people(people: &[email_contract::Person]) -> String {
    let named: Vec<String> = people.iter().map(|person| line(&written(person))).collect();
    named.join(", ")
}

const SHUT: &str = "(does not open on this computer)";

pub fn address(mailbox: &Mailbox) -> String {
    let stands = match mailbox.taking {
        Taking::Mail => "takes mail",
        Taking::NotYet => "takes no mail yet: `ducktape-sealed mail keys` makes its first key",
        Taking::NewKeyOwed => {
            "takes no mail, since someone or some device that held its key left: `ducktape-sealed \
             mail keys` makes the next one"
        }
    };
    format!("{}\t{stands}\n", mailbox.address)
}

pub fn named(name: &Appeared) -> String {
    format!("  {}\t{}\n", line(&name.address), time(name.newest.time))
}

pub fn kept(address: &Address) -> String {
    let stands = match (address.mailbox.taking, shut_by(&address.key)) {
        (Taking::Mail, None) => "takes mail, and this computer opens it".to_owned(),
        (Taking::Mail, Some(why)) => {
            format!("takes mail, and this computer does not open it yet: {why}")
        }
        (Taking::NotYet | Taking::NewKeyOwed, _) => {
            "takes no mail yet: its next key is not made. Run `ducktape-sealed mail keys` once more, \
             here or on a device that already opens the address"
                .to_owned()
        }
    };
    format!("{}\t{stands}\n", address.mailbox.address)
}

pub fn listed(listed: &Listed) -> String {
    let Listed { thread, envelope } = listed;
    let is_new = match thread.unread() {
        true => "new",
        false => "seen",
    };
    let (who, says) = match envelope {
        None => (SHUT.to_owned(), String::new()),
        Some(envelope) => {
            let who = match thread.newest.way {
                Way::In => people(std::slice::from_ref(&envelope.from)),
                Way::Out { .. } => format!("to {}", people(&envelope.to)),
            };
            let words = [&envelope.subject, &envelope.first_words];
            let words = words.map(|words| line(words));
            let words = words.into_iter().filter(|words| !words.is_empty());
            (who, words.collect::<Vec<_>>().join(": "))
        }
    };
    let time = time(thread.newest.kept.time);
    let address = line(&thread.address.0);
    format!(
        "{}\t{time}\t{is_new}\t{address}\t{who}\t{says}\n",
        thread.id
    )
}

fn stands(opened: &Opened, standing: &Standing) -> String {
    let again = format!("`ducktape-sealed mail again {}`", opened.mail.id);
    match standing {
        Standing::Waiting => "waits for the mail server outside to take it".to_owned(),
        Standing::Taken => "the mail server outside has it, and has not said more".to_owned(),
        Standing::Sent { .. } => "sent".to_owned(),
        Standing::Refused { .. } => match &opened.why {
            Some(why) => format!("not sent: {}", line(why)),
            None => "not sent: the mail server outside refused it".to_owned(),
        },
        Standing::NotTaken => format!(
            "not sent: the mail server outside could not be reached, or holds another key; {again} \
             sends it once more"
        ),
        Standing::Unknown => format!(
            "nobody can tell whether it was sent; {again} sends it once more, and it may arrive \
             twice"
        ),
    }
}

fn above(opened: &Opened, read: &Read, ours: &str) -> Vec<String> {
    let mut lines = vec![format!("subject: {}", line(&read.subject))];
    let is_doubted =
        (opened.envelope.as_ref()).is_some_and(|envelope| envelope.sender == Sender::NotConfirmed);
    if is_doubted {
        lines.push("sender: not confirmed, so somebody else may have written it".to_owned());
    }
    if opened.mail.way == Way::In {
        let others = also_sent_to(read, ours);
        if !others.is_empty() {
            lines.push(format!("also sent to: {}", people(&others)));
        }
        let to = Answered::of(&opened.mail, read, ours).to;
        let goes_elsewhere = to.iter().any(|to| to.address != read.from.address);
        if goes_elsewhere {
            lines.push(format!("an answer goes to: {}", people(&to)));
        }
    }
    let files = read.carried().zip(1..);
    lines.extend(files.map(|(file, number)| {
        let (name, size) = (line(&file.name), file.bytes.len());
        format!("file {number}: {name} ({size} bytes)")
    }));
    if read.pictures_elsewhere > 0 {
        let left_out = read.pictures_elsewhere;
        lines.push(format!(
            "pictures: {left_out} left out, since fetching them tells the sender that you read this"
        ));
    }
    lines
}

pub fn opened(opened: &Opened, ours: &str) -> String {
    let who = |fallback: &str| match (&opened.mail.way, &opened.read) {
        (_, Err(_)) => fallback.to_owned(),
        (Way::In, Ok(read)) => format!("from {}", people(std::slice::from_ref(&read.from))),
        (Way::Out { .. }, Ok(read)) => {
            format!("to {}", people(&[&read.to[..], &read.cc].concat()))
        }
    };
    let (who, by) = match &opened.by {
        None => (who("a mail that came"), String::new()),
        Some(by) => (who("a letter"), format!(", written by {}", line(by))),
    };
    let mut lines = Vec::new();
    if let Way::Out { standing, .. } = &opened.mail.way {
        lines.push(format!("it stands: {}", stands(opened, standing)));
    }
    match &opened.read {
        Ok(read) => {
            lines.extend(above(opened, read, ours));
            lines.push(String::new());
            let words = shown(&read.text, &['\n', '\t']);
            lines.extend(words.trim_end().lines().map(str::to_owned));
        }
        Err(Unread::Shut) => lines.push(SHUT.to_owned()),
        Err(Unread::NoMail) => lines.push("(what came is not written as a mail)".to_owned()),
        Err(Unread::Failed(why)) => lines.push(format!("(did not read: {})", why.message)),
    }
    let under = lines.iter().map(|line| match line.is_empty() {
        true => "\n".to_owned(),
        false => format!("    {line}\n"),
    });
    let time = time(opened.mail.kept.time);
    format!(
        "{} {time} {who}{by}\n{}",
        opened.mail.id,
        under.collect::<String>()
    )
}

pub fn talk(talk: &Talk) -> String {
    let mails = talk.mails.iter().map(|mail| opened(mail, &talk.address));
    mails.collect::<Vec<_>>().join("\n")
}

fn went(thread: ThreadId) -> Result<(), Stop> {
    eprintln!(
        "ducktape-sealed: it is on its way: `ducktape-sealed mail read {thread}` says how far it got"
    );
    print(format!("{thread}\n").as_bytes())
}

impl Verb {
    pub async fn done<N: Net>(self, person: &Person<N>) -> Result<(), Stop> {
        match self {
            Verb::Addresses => {
                let mut lines = String::new();
                for mailbox in person.addresses().await? {
                    lines.push_str(&address(&mailbox));
                    lines.extend(person.under(&mailbox).await?.iter().map(named));
                }
                print(lines.as_bytes())
            }
            Verb::List {
                address,
                archived,
                limit,
            } => {
                let asked = Asked { archived, limit };
                let threads = person.threads(&address, &asked).await?;
                print(threads.iter().map(listed).collect::<String>().as_bytes())
            }
            Verb::Read { thread } => {
                let read = person.talk(thread).await?;
                print(talk(&read).as_bytes())?;
                person.saw(&read).await;
                Ok(())
            }
            Verb::File { mail, number, to } => {
                let bytes = person.file(mail, number).await?;
                print_or_write(&bytes, to)
            }
            Verb::Answer {
                mail,
                text,
                all,
                with,
            } => {
                let Says { text, files } = with.says(text)?;
                went(person.answer(mail, all, text, files).await?)
            }
            Verb::Write {
                address,
                text,
                to,
                subject,
                with,
            } => {
                let Says { text, files } = with.says(text)?;
                let new = New {
                    to,
                    subject,
                    text,
                    files,
                };
                went(person.write(&address, new).await?)
            }
            Verb::Again { mail } => went(person.sends_again(mail).await?),
            Verb::ForApp {
                address,
                app,
                words,
                to,
                blanks,
            } => {
                let filling = Filling {
                    app,
                    words,
                    to,
                    blanks,
                };
                let sealed = person.for_an_app(&address, filling).await?;
                print(format!("{}\n", abi::hex(&abi::encode(&sealed))).as_bytes())
            }
            Verb::Keys => {
                let addresses = person.keeps_keys().await?;
                print(addresses.iter().map(kept).collect::<String>().as_bytes())
            }
        }
    }
}
