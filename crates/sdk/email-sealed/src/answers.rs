//! Whom an answer to a mail goes to and what it answers, and whom a line of addresses names.
use email_contract::{File, Letter, Mail, Person, Way};
use mail::reading::Read;

/// Whom an answer goes to, who else is on the mail it answers, and what it answers.
pub struct Answered {
    pub to: Vec<Person>,
    pub others: Vec<Person>,
    pub subject: String,
    answers: Option<String>,
    refers: Vec<String>,
}

fn answer_subject(subject: &str) -> String {
    let is_an_answer = subject
        .get(..3)
        .is_some_and(|re| re.eq_ignore_ascii_case("re:"));
    match is_an_answer {
        true => subject.to_owned(),
        false => format!("Re: {subject}"),
    }
}

/// The people of `named`, each address once, but those at an address in `known`.
fn beside(known: &[&str], named: &[Person]) -> Vec<Person> {
    let mut beside: Vec<Person> = Vec::new();
    for person in named {
        let is_it = |address: &str| address.eq_ignore_ascii_case(&person.address);
        let was_named = beside.iter().any(|one| is_it(&one.address));
        let is_known = known.iter().any(|one| is_it(one));
        if !(was_named | is_known) {
            beside.push(person.clone());
        }
    }
    beside
}

/// Whom else than `ours` a mail went to.
pub fn also_sent_to(read: &Read, ours: &str) -> Vec<Person> {
    beside(&[ours], &[&read.to[..], &read.cc].concat())
}

impl Answered {
    pub fn of(mail: &Mail, read: &Read, ours: &str) -> Answered {
        let mut refers = read.refers.clone();
        let subject = answer_subject(&read.subject);
        match mail.way {
            Way::In => {
                refers.extend(read.id.clone());
                let to = match read.reply_to.is_empty() {
                    true => vec![read.from.clone()],
                    false => read.reply_to.clone(),
                };
                let known: Vec<&str> = to.iter().map(|person| person.address.as_str()).collect();
                Answered {
                    others: beside(&known, &also_sent_to(read, ours)),
                    to,
                    subject,
                    answers: read.id.clone(),
                    refers,
                }
            }
            Way::Out { .. } => Answered {
                to: read.to.clone(),
                others: read.cc.clone(),
                subject,
                answers: None,
                refers,
            },
        }
    }

    pub fn letter(self, ours: &str, to_others: bool, text: String, files: Vec<File>) -> Letter {
        Letter {
            from: Person {
                name: String::new(),
                address: ours.to_owned(),
            },
            to: self.to,
            cc: match to_others {
                true => self.others,
                false => Vec::new(),
            },
            subject: self.subject,
            text,
            answers: self.answers,
            refers: self.refers,
            files,
        }
    }
}

pub fn says_nothing(text: &str, files: &[File]) -> bool {
    text.trim().is_empty() && files.is_empty()
}

pub fn written(person: &Person) -> String {
    let Person { name, address } = person;
    match (name.is_empty(), name.contains(parts_people)) {
        (true, _) => address.clone(),
        (false, true) => format!("\"{name}\" <{address}>"),
        (false, false) => format!("{name} <{address}>"),
    }
}

fn parts_people(c: char) -> bool {
    matches!(c, ',' | ';' | '\n')
}

/// Whom a line names: addresses, or names with an address in angle brackets, between commas. The
/// error is the first piece that is no address.
pub fn people(line: &str) -> Result<Vec<Person>, String> {
    let mut is_quoted = false;
    let pieces = line.split(|c: char| {
        is_quoted ^= c == '"';
        !is_quoted && parts_people(c)
    });
    let pieces = pieces.map(str::trim);
    let named = |piece: &str| {
        let (name, address) = match piece.strip_suffix('>').and_then(|it| it.rsplit_once('<')) {
            Some((name, address)) => (name.trim().trim_matches('"').trim(), address.trim()),
            None => ("", piece),
        };
        let person = Person {
            name: name.to_owned(),
            address: address.to_owned(),
        };
        let is_an_address = email_contract::address(address).is_some();
        is_an_address.then_some(person).ok_or(piece.to_owned())
    };
    let pieces = pieces.filter(|piece| !piece.is_empty());
    pieces.map(named).collect()
}

#[cfg(test)]
#[path = "tests/answers.rs"]
mod tests;
