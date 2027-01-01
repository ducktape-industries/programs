//! What a card says of an op of this program before it goes (the `confirming` trait): which app changes,
//! from which version to which and when. Whoever approves many of these a day catches a wrong one by these
//! alone, so a version says when it last came to run here and what it was built from, code that never ran
//! here says so, and params or roles that change along with a code stand beside it.
use ::program::{AccountNumber, BlobId, Error, ProgramId, QueryCtx};
use confirming_trait::{
    Confirming, Fact, Said, Sending, Words, in_blocks, in_each, listed, takes_effect,
    takes_effect_by, utc_day,
};
use identity_role::{CallsAccount as _, Kind, known};
use sentence::kit::spoken;

use crate::keys::whom_it_is;
use crate::laid::Codes;
use crate::program::Programs;
use crate::ran::{Since, ran};
use crate::readers::Shown;
use crate::rules::{SCHEDULE, Untold, provenance, touching, under, without_its_owner};
use crate::sentences::PACK;
use crate::{Change, Entry, Holder, Op, Provenance, Section, Source};

/// More apps than this in one title are counted, and named in the rows alone.
const NAMED: usize = 4;
const COMMIT_DIGITS: usize = 7;

impl Confirming for Programs {
    #[allow(deprecated)]
    fn words(ctx: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error> {
        let Ok(op) = abi::decode::<Op>(&sending.op) else {
            return Ok(Vec::new());
        };
        let once_approved = sending.once_approved;
        let block_time = sending.block_time.or_else(|| block_time(ctx));
        let after = |blocks: u64| takes_effect(in_blocks(blocks, block_time), once_approved);
        let left = |height: u64| in_blocks(height.saturating_sub(ctx.env().height), block_time);
        let shown = Shown::to(ctx)?;
        if !op.changes().iter().all(|change| shown.reads_change(change)) {
            return Ok(Vec::new());
        }
        let reads = Reads::of(ctx)?;
        let one = |change: &Change,
                   needs: &[ProgramId],
                   when: &dyn Fn() -> Fact|
         -> Result<Vec<Said>, Error> {
            let moved = reads.moved(change, needs)?;
            Ok(in_each(&PACK, || moved.alone().facts([when()])))
        };
        match &op {
            Op::ScheduleOver { scheduled, .. } => one(&scheduled.change, &[], &|| {
                takes_effect_by(left(scheduled.height), once_approved)
            }),
            Op::ScheduleAfter {
                scheduled,
                after: needs,
                ..
            } => one(&scheduled.change, needs, &|| {
                takes_effect_by(left(scheduled.height), once_approved)
            }),
            Op::ScheduleOverIn { blocks, change, .. } | Op::ScheduleTold { blocks, change, .. } => {
                one(change, &[], &|| after(*blocks))
            }
            Op::ScheduleTogether { blocks, changes } | Op::Schedule { blocks, changes } => {
                match changes.as_slice() {
                    [step] => one(&step.change, &step.after, &|| after(*blocks)),
                    steps => {
                        let moved = steps.iter();
                        let moved = moved.map(|step| reads.moved(&step.change, &step.after));
                        let moved = moved.collect::<Result<Vec<_>, Error>>()?;
                        Ok(in_each(&PACK, || together(&moved).facts([after(*blocks)])))
                    }
                }
            }
            Op::Cancel { height, program } => {
                let at = (*height, program.clone());
                let waits = SCHEDULE.get(ctx, &at)?;
                let Some(change) = waits.filter(|change| shown.reads_change(change)) else {
                    return Ok(Vec::new());
                };
                let moved = reads.moved(&change, &[])?;
                let others = touching(ctx, program)?.into_iter();
                let others = others.filter(|(other, _)| *other != at).count();
                Ok(in_each(&PACK, || {
                    let due = takes_effect(left(*height), false);
                    Words::of(say!(
                        the_change_to_title_is_called_off,
                        title = moved.app.title()
                    ))
                    .follows(match others {
                        0 => say!(it_stays_as_it_is_now).to_owned(),
                        n => say!(n_other_changes_to_it_go_ahead, n),
                    })
                    .fact(say!(full_name), &moved.app.id)
                    .fact(say!(called_off), moved.does())
                    .fact(say!(was_to_take_effect), due.value)
                }))
            }
            Op::Own { program, holder } if shown.reads(program) => {
                let app = reads.app(program, None)?;
                let holder = Held::of(ctx, holder)?;
                Ok(in_each(&PACK, || {
                    let title = app.title();
                    let words = say!(title_belongs_to_holder, title, holder = holder.said());
                    let words = Words::of(words)
                        .follows(say!(they_change_and_pass_it_on))
                        .fact(say!(full_name), &app.id);
                    holder.stands_in(words)
                }))
            }
            Op::OwnNamespace { namespace, holder } => {
                let holder = Held::of(ctx, holder)?;
                Ok(in_each(&PACK, || {
                    let holder_now = holder.said();
                    let words = say!(holder_alone_adds_under, holder = holder_now, namespace);
                    holder.stands_in(Words::of(words))
                }))
            }
            Op::LetUpdate { account, may } => {
                let updater = reads.updater(*account)?;
                let by_the_vote = ctx.env().authority().is_ok();
                Ok(in_each(&PACK, || {
                    let who = updater.said();
                    let words = match (may, by_the_vote) {
                        (true, true) => Words::of(say!(who_may_update_every_app, who)),
                        (true, false) => Words::of(say!(who_asks_to_update_every_app, who))
                            .follows(say!(it_may_once_they_let_it)),
                        (false, _) => Words::of(say!(who_may_no_longer_update, who)),
                    };
                    words.facts(updater.full_name())
                }))
            }
            Op::Own { .. } | Op::Fold => Ok(Vec::new()),
        }
    }
}

/// The milliseconds between blocks, where the network has voted them. Whoever fills the validators role is
/// asked for them, so an op of a vote, which that program itself hands on, brings them along.
fn block_time(ctx: &QueryCtx) -> Option<u64> {
    let settings = validators_role::settings(ctx, None).ok()?;
    settings.block_time
}

/// An app by its id, and what its own code calls it.
struct App {
    id: ProgramId,
    manifest: Option<String>,
}

impl App {
    /// What people know it by in the language spoken: its title, else its id without the owner.
    fn title(&self) -> String {
        let manifest = self.manifest.as_deref();
        let title = manifest.and_then(|it| ::program::view::title(it, spoken().language()));
        title.unwrap_or_else(|| without_its_owner(&self.id).to_owned())
    }
}

struct Version {
    code: BlobId,
    /// Since when it ran here the last time.
    ran: Option<Since>,
    source: Provenance,
}

impl Version {
    fn now(&self, next: &Version) -> String {
        self.said(self.day(), Some(next))
    }

    /// In place of `now`, where something runs: code that never did here is said to be that.
    fn next(&self, now: Option<&Version>) -> String {
        let since = match self.ran {
            Some(Since::BeforeAnyKept) => Some(say!(ran_here_before_day_unknown).to_owned()),
            Some(_) => self.day(),
            None => now.map(|_| say!(no_record_of_it_here).to_owned()),
        };
        self.said(since, now)
    }

    /// The day it came the last time, where one was kept.
    fn day(&self) -> Option<String> {
        match self.ran? {
            Since::BeforeAnyKept => None,
            Since::TheFounding => Some(say!(from_the_start).to_owned()),
            Since::At(time) => Some(utc_day(time)),
        }
    }

    /// A repository is named only where it isn't also that of the version `beside` it.
    fn said(&self, since: Option<String>, beside: Option<&Version>) -> String {
        let built_from = match &self.source {
            Provenance::Commit(Source { repo, commit }) => {
                let commit = commit.get(..COMMIT_DIGITS).unwrap_or(commit);
                let same_repo = beside.is_some_and(|beside| beside.is_from(repo));
                match same_repo {
                    true => commit.to_owned(),
                    false => say!(commit_of_repo, commit, repo),
                }
            }
            Provenance::Unstamped => say!(source_not_stated).to_owned(),
            Provenance::Unread(_) => say!(code_cannot_be_read).to_owned(),
        };
        let parts = since.into_iter().chain([built_from]);
        parts.collect::<Vec<_>>().join(", ")
    }

    fn is_from(&self, other: &str) -> bool {
        matches!(&self.source, Provenance::Commit(Source { repo, .. }) if repo == other)
    }
}

/// A change to one app, read against what runs.
struct Moved {
    app: App,
    does: Does,
    /// The apps whose own changes it comes after.
    needs: Vec<ProgramId>,
}

enum Does {
    Runs(Box<Runs>),
    Goes { with_its_rows: bool },
    TakesTheName(ProgramId),
    HearsAll(bool),
}

/// The code an app runs from then on.
struct Runs {
    now: Option<Version>,
    next: Version,
    other_params: bool,
    /// The roles it fills from then on, where the change says them.
    roles: Option<Vec<String>>,
}

impl Runs {
    fn besides(&self) -> impl Iterator<Item = Fact> {
        let params = self.other_params.then(|| {
            let changes = match self.now {
                Some(_) => say!(they_change_too),
                None => say!(they_come_with_it),
            };
            Fact::new(say!(settings), changes)
        });
        let roles = self.roles.as_ref().map(|roles| {
            let filled = match roles.as_slice() {
                [] => say!(none_from_now_on).to_owned(),
                roles => listed(roles),
            };
            Fact::new(say!(roles_it_fills), filled)
        });
        params.into_iter().chain(roles)
    }

    fn does(&self) -> String {
        let next = self.next.next(self.now.as_ref());
        let Some(now) = &self.now else {
            return say!(new_at_version, version = next);
        };
        let from = now.now(&self.next);
        match (now.code == self.next.code, self.next.ran) {
            (true, _) => say!(version_as_before, version = from),
            (false, Some(_)) => say!(back_from_to, from, to = next),
            (false, None) => format!("{from} → {next}"),
        }
    }

    fn alone(&self, title: &str) -> Words {
        let next = self.next.next(self.now.as_ref());
        let Some(now) = &self.now else {
            return Words::of(say!(adds_the_app_title, title)).fact(say!(version), next);
        };
        let is_the_same = now.code == self.next.code;
        let words = Words::of(match (is_the_same, self.next.ran) {
            (true, _) if self.other_params => say!(title_changes_its_settings, title),
            (true, _) => say!(title_keeps_its_version, title),
            (false, Some(_)) => say!(title_goes_back, title),
            (false, None) => say!(title_changes_to_another_version, title),
        });
        let words = words.fact(say!(runs_now), now.now(&self.next));
        match is_the_same {
            true => words,
            false => words.fact(say!(would_run), next),
        }
    }
}

impl Moved {
    fn alone(&self) -> Words {
        let title = self.app.title();
        let mut words = match &self.does {
            Does::Runs(runs) => runs.alone(&title),
            Does::Goes {
                with_its_rows: true,
            } => Words::of(say!(takes_title_off, title)).follows(say!(all_it_keeps_is_deleted)),
            Does::Goes { .. } => Words::of(say!(takes_title_off, title)),
            Does::TakesTheName(to) => {
                Words::of(say!(title_is_renamed, title, from = self.app.id, to))
            }
            Does::HearsAll(true) => Words::of(say!(title_hears_of_everything, title)),
            Does::HearsAll(false) => Words::of(say!(title_no_longer_hears, title)),
        };
        if !matches!(self.does, Does::TakesTheName(_)) {
            let full_name = Fact::new(say!(full_name), &self.app.id);
            words.facts.insert(0, full_name);
        }
        if !self.needs.is_empty() {
            words = words.follows(say!(it_stays_if_one_before_it_cannot_change));
        }
        self.in_whole(words.facts(self.besides()))
    }

    /// What it moves besides the code, and what it comes after.
    fn besides(&self) -> Vec<Fact> {
        let of_the_code = match &self.does {
            Does::Runs(runs) => Some(runs.besides()),
            Does::Goes { .. } | Does::TakesTheName(_) | Does::HearsAll(_) => None,
        };
        let needs =
            (!self.needs.is_empty()).then(|| Fact::new(say!(comes_after), listed(&self.needs)));
        of_the_code.into_iter().flatten().chain(needs).collect()
    }

    /// Settings are bytes that only the app itself can read, so these words never say what they are.
    fn in_whole(&self, words: Words) -> Words {
        match &self.does {
            Does::Runs(runs) if runs.other_params => words.in_part(),
            _ => words,
        }
    }

    /// The change in a few words, after what the app is called in full.
    fn does(&self) -> String {
        let does = match &self.does {
            Does::Runs(runs) => runs.does(),
            Does::Goes {
                with_its_rows: true,
            } => say!(off_with_all_it_keeps).to_owned(),
            Does::Goes { .. } => say!(taken_off).to_owned(),
            Does::TakesTheName(to) => say!(renamed_from_to, from = self.app.id, to),
            Does::HearsAll(true) => say!(hears_of_everything).to_owned(),
            Does::HearsAll(false) => say!(no_longer_hears).to_owned(),
        };
        let besides = self.besides().into_iter();
        let besides = besides.map(|Fact { label, value }| format!("{label}: {value}"));
        let does: Vec<String> = std::iter::once(does).chain(besides).collect();
        does.join(" · ")
    }

    /// The change in one row, among others.
    fn row(&self) -> Fact {
        let does = format!("{} · {}", self.app.id, self.does());
        Fact::new(self.app.title(), does)
    }
}

fn together(moved: &[Moved]) -> Words {
    let updates = |moved: &Moved| match &moved.does {
        Does::Runs(runs) => runs.now.is_some(),
        Does::Goes { .. } | Does::TakesTheName(_) | Does::HearsAll(_) => false,
    };
    let names_them = moved.len() <= NAMED && moved.iter().all(updates);
    let title = match names_them {
        true => {
            let titles: Vec<String> = moved.iter().map(|moved| moved.app.title()).collect();
            say!(apps_change_to_other_versions, apps = listed(&titles))
        }
        false => say!(n_apps_change_at_once, n = moved.len()),
    };
    let words = Words::of(title)
        .follows(say!(one_that_cannot_change_is_left_out))
        .facts(moved.iter().map(Moved::row));
    moved
        .iter()
        .fold(words, |words, moved| moved.in_whole(words))
}

/// What the words are read from: the apps as they run now.
struct Reads<'a> {
    ctx: &'a QueryCtx,
    codes: Codes<'a>,
    untold: Untold,
}

impl<'a> Reads<'a> {
    fn of(ctx: &'a QueryCtx) -> Result<Reads<'a>, Error> {
        Ok(Reads {
            ctx,
            codes: Codes::of(ctx),
            untold: Untold::now(ctx)?,
        })
    }

    fn code_under(&self, id: &ProgramId) -> Result<(Option<Entry>, Option<BlobId>), Error> {
        let (entry, view) = under(self.ctx, id, &self.untold)?;
        let code = entry.as_ref().map(|entry| entry.code);
        Ok((entry, code.or(view.map(|view| view.view))))
    }

    /// Called by the code that runs, which was approved before; an app that comes new is called by its own.
    fn app(&self, id: &ProgramId, comes_with: Option<BlobId>) -> Result<App, Error> {
        let (_, runs) = self.code_under(id)?;
        let manifest = match runs.or(comes_with) {
            Some(code) => {
                let section = ::program::view::MANIFEST_SECTION;
                match self.codes.section(id, code, section)? {
                    Section::Read(manifest) => String::from_utf8(manifest).ok(),
                    Section::Absent | Section::Unread(_) => None,
                }
            }
            None => None,
        };
        Ok(App {
            id: id.clone(),
            manifest,
        })
    }

    fn version(&self, id: &ProgramId, code: BlobId) -> Result<Version, Error> {
        Ok(Version {
            code,
            ran: ran(self.ctx, id, code)?,
            source: provenance(&self.codes, id, code)?,
        })
    }

    fn updater(&self, account: AccountNumber) -> Result<Updater, Error> {
        let known = known(self.ctx, account)?;
        let Some(Kind::System(program)) = known.and_then(|known| known.kind()) else {
            return Ok(Updater::Somebody(self.ctx.called_apart(account)?));
        };
        Ok(Updater::App(program))
    }

    /// `needs` names the apps whose own changes it comes after.
    fn moved(&self, change: &Change, needs: &[ProgramId]) -> Result<Moved, Error> {
        let id = change.program().to_owned();
        let (entry, runs) = self.code_under(&id)?;
        let does = match change {
            Change::Set(next) | Change::Publish { entry: next, .. } => {
                let params = entry.map(|entry| entry.params).unwrap_or_default();
                Does::Runs(Box::new(Runs {
                    now: runs.map(|code| self.version(&id, code)).transpose()?,
                    next: self.version(&id, next.code)?,
                    other_params: params != next.params,
                    roles: match change {
                        Change::Publish { roles, .. } => Some(roles.clone()),
                        _ => None,
                    },
                }))
            }
            Change::SetView(view) => Does::Runs(Box::new(Runs {
                now: runs.map(|code| self.version(&id, code)).transpose()?,
                next: self.version(&id, view.view)?,
                other_params: false,
                roles: None,
            })),
            Change::Remove(_) => Does::Goes {
                with_its_rows: true,
            },
            Change::RemoveView(_) => Does::Goes {
                with_its_rows: false,
            },
            Change::Rename { to, .. } => Does::TakesTheName(to.clone()),
            Change::SetHook(_) => Does::HearsAll(true),
            Change::RemoveHook(_) => Does::HearsAll(false),
        };
        Ok(Moved {
            app: self.app(&id, change.code())?,
            does,
            needs: needs.to_vec(),
        })
    }
}

/// Who may change the version of every app. A program's own account is an app to people.
enum Updater {
    App(ProgramId),
    Somebody(String),
}

impl Updater {
    /// As the start of a sentence says it.
    fn said(&self) -> String {
        match self {
            Updater::App(id) => say!(the_app_named, app = without_its_owner(id)),
            Updater::Somebody(name) => name.clone(),
        }
    }

    /// Whose app it is, which only the whole id says.
    fn full_name(&self) -> Option<Fact> {
        match self {
            Updater::App(id) => Some(Fact::new(say!(full_name), id)),
            Updater::Somebody(_) => None,
        }
    }
}

/// Who a name goes to, as a person knows them.
enum Held {
    ByTheVote,
    By(Vec<String>),
    ByGroup(u64),
    ByAKey,
}

impl Held {
    fn of(ctx: &QueryCtx, holder: &Holder) -> Result<Held, Error> {
        let called = |who: &[AccountNumber]| {
            let names = who.iter().map(|who| ctx.called_apart(*who));
            names.collect::<Result<Vec<_>, Error>>().map(Held::By)
        };
        match whom_it_is(ctx, holder.clone())? {
            Holder::Vote => Ok(Held::ByTheVote),
            Holder::Account(account) => called(&[account]),
            Holder::Accounts(accounts) => called(&accounts),
            Holder::Group(group) => Ok(Held::ByGroup(group)),
            Holder::Key(_) => Ok(Held::ByAKey),
        }
    }

    fn said(&self) -> String {
        match self {
            Held::ByTheVote => say!(whoever_approves_changes_here).to_owned(),
            Held::By(names) => listed(names),
            Held::ByGroup(group) => say!(the_group_n, n = group),
            Held::ByAKey => say!(whoever_has_a_key).to_owned(),
        }
    }

    /// A key is no name anybody knows, so the op's own fields stand with it.
    fn stands_in(&self, words: Words) -> Words {
        match self {
            Held::ByAKey | Held::ByGroup(_) => words.in_part(),
            Held::ByTheVote | Held::By(_) => words,
        }
    }
}
