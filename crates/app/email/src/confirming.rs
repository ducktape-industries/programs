//! What a card says of an op before it goes (the `confirming` trait): which app may send what from an
//! address, with the letter as it arrives, and what an app may no more.
use ::program::view::{MANIFEST_SECTION, title};
use ::program::{Error, QueryCtx};
use confirming_trait::{
    Confirming, Head, Paper, Run, Said, Sending, Sheet, Shown, Words, in_each, sheet_in_each,
    utc_day,
};
use programs_role::{Section, ask};
use sentence::kit::spoken;

use crate::apps::{approved, sends_from, together};
use crate::program::Email;
use crate::sentences::PACK;
use crate::state::{APPS, ApprovedRow, PROGRAMS};
use crate::{Op, PageRequest, Piece, Wording};

impl Confirming for Email {
    fn words(ctx: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error> {
        Ok(match abi::decode::<Op>(&sending.op) {
            Ok(Op::AllowApp {
                address,
                program,
                words,
                a_day,
            }) => {
                let (app, stands) = (
                    App::of(ctx, &program)?,
                    Stands::of(ctx, &address, &program, &words)?,
                );
                in_each(&PACK, || allows(&app, &words, a_day, &stands))
            }
            Ok(Op::StopApp {
                address,
                program,
                words,
            }) => {
                let app = App::of(ctx, &program)?;
                in_each(&PACK, || {
                    let full_name = &app.program;
                    let (app, address) = (app.title(), &address);
                    let ends = match &words {
                        Some(name) => say!(app_sends_name_from_address_no_more, app, name, address),
                        None => say!(app_sends_nothing_from_address, app, address),
                    };
                    Words::of(ends)
                        .follows(say!(what_waits_does_not_go))
                        .follows(say!(it_has_to_ask_again))
                        .fact(say!(full_name_of_the_app), full_name)
                })
            }
            Ok(Op::LimitApps { a_day }) => {
                let now = together(ctx)?;
                in_each(&PACK, || {
                    Words::of(say!(all_apps_send_n_a_day, n = a_day))
                        .fact(say!(now), say!(n_emails, n = now.a_day))
                })
            }
            _ => Vec::new(),
        })
    }

    fn sheet(ctx: &QueryCtx, sending: Sending) -> Result<Vec<Shown>, Error> {
        let Ok(Op::AllowApp {
            address,
            program,
            words,
            ..
        }) = abi::decode::<Op>(&sending.op)
        else {
            return Ok(Vec::new());
        };
        let stands = Stands::of(ctx, &address, &program, &words)?;
        Ok(sheet_in_each(&PACK, || Sheet {
            label: say!(the_email_people_get).to_owned(),
            paper: paper(&address, &words),
            instead_of: stands.changes(&words).map(|before| paper(&address, before)),
            examples: (!words.blanks.is_empty()).then(|| say!(the_app_fills_these_in).to_owned()),
        }))
    }
}

/// What an app may send from the address now: the words of this name, and how many letters a day.
struct Stands {
    words: Option<ApprovedRow>,
    a_day: Option<u32>,
}

impl Stands {
    fn of(ctx: &QueryCtx, address: &str, program: &str, words: &Wording) -> Result<Stands, Error> {
        let Ok(from) = sends_from(ctx, address) else {
            return Ok(Stands {
                words: None,
                a_day: None,
            });
        };
        let app = APPS.get(ctx, &(from.mailbox, PROGRAMS.stored(ctx, program)?))?;
        Ok(Stands {
            words: approved(ctx, from.mailbox, program, &words.name)?,
            a_day: app.map(|app| app.a_day),
        })
    }

    fn changes(&self, words: &Wording) -> Option<&Wording> {
        let before = self.words.as_ref().map(|row| &row.words);
        before.filter(|before| *before != words)
    }
}

/// A program as people know it.
struct App {
    program: String,
    manifest: Option<String>,
}

impl App {
    fn of(ctx: &QueryCtx, program: &str) -> Result<App, Error> {
        let carried = ctx.ask_role(ask::Carries {
            programs: vec![program.to_owned()],
            sections: vec![MANIFEST_SECTION.to_owned()],
            page: PageRequest::first(1),
        })?;
        let mut sections = carried
            .items
            .into_iter()
            .flat_map(|carried| carried.sections);
        let manifest = sections.find_map(|section| match section {
            Section::Read(manifest) => String::from_utf8(manifest).ok(),
            Section::Absent | Section::Unread(_) => None,
        });
        Ok(App {
            program: program.to_owned(),
            manifest,
        })
    }

    fn title(&self) -> String {
        let manifest = self.manifest.as_deref();
        let title = manifest.and_then(|manifest| title(manifest, spoken().language()));
        title.unwrap_or_else(|| {
            let last = self.program.rsplit('/').next();
            last.unwrap_or(&self.program).to_owned()
        })
    }
}

fn allows(app: &App, words: &Wording, a_day: u32, stands: &Stands) -> Words {
    let blanks = words.blanks.iter();
    let blanks = blanks.map(|blank| say!(blank_n_letters, blank = &blank.name, n = blank.most));
    let blanks: Vec<String> = blanks.collect();
    let a_day = match stands.a_day.filter(|now| *now != a_day) {
        Some(now) => say!(n_emails_at_most_now_m, n = a_day, now),
        None => say!(n_emails_at_most, n = a_day),
    };
    let (name, full_name) = (&words.name, &app.program);
    let app = app.title();
    let said = match stands.changes(words) {
        Some(_) => Words::of(say!(let_app_send_this_instead, app)),
        None => Words::of(say!(let_app_send_this, app)),
    };
    let said = said
        .follows(say!(it_goes_by_itself_from_then_on))
        .follows(say!(a_changed_letter_asks_again))
        .fact(say!(full_name_of_the_app), full_name)
        .fact(say!(called), name.clone())
        .fact(say!(in_one_day), a_day);
    let said = match blanks.is_empty() {
        true => said,
        false => said.fact(
            say!(filled_in_by_the_app),
            say!(blanks_never_a_link, blanks = blanks.join(", ")),
        ),
    };
    match stands.words.as_ref() {
        Some(row) => {
            let day = utc_day(row.at.time);
            said.fact(say!(approved_until_now), say!(approved_on_day, day))
        }
        None => said,
    }
}

fn runs(text: &str, words: &Wording) -> Vec<Run> {
    let runs = words
        .in_examples(text)
        .into_iter()
        .map(|piece| match piece {
            Piece::Said(said) => Run::said(said),
            Piece::Blank(example) => Run::example(example),
        });
    runs.collect()
}

fn paper(address: &str, words: &Wording) -> Paper {
    Paper {
        heads: vec![
            Head::new(
                say!(from),
                vec![Run::said(format!("{} <{address}>", words.sender))],
            ),
            Head::new(say!(to), vec![Run::said(words.whom.clone())]),
            Head::new(say!(subject), runs(&words.subject, words)),
        ],
        text: runs(&words.text, words),
    }
}
