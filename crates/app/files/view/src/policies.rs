//! Who writes each path on screen, a folder's and that of a file open from it: its nearest guard
//! (files' `Guarded`), whose policy ownership keeps (through `policy_view::item`, one for both paths
//! where one guard governs them), Guard for the path's owner where it keeps none of its own, and the
//! writers a new path's form picked, set on its own guard once the path is made. A folder
//! started in place of a lost one takes that one's writers in the frame that seals it.
use ownership_role::{Letting, Of, Party, Writers, ask};
use policy_view::{Held, Item, Label, item, link};
use view::bulk;
use view::design::Ladder;
use view::methods::{BulkStep, Bulked, Submitted};
use view::prelude::*;
use view::{Div, Ended, Stateful};

use crate::out::Sent;
use crate::state::{Guard, Note, Route};
use crate::{Files, words};

const ROW: &str = "files-policy";
const GUARD: &str = "files/guard";
const UNGUARD: &str = "files/unguard";

pub(crate) fn guard_item(path: &str) -> Item {
    Item {
        program: files_contract::PROGRAM.to_owned(),
        key: files_contract::guard_key(path),
        label: Label::Name(path.to_owned()),
    }
}

async fn carried(host: &Host, folder: &str, me: Party) -> Result<Writers, Error> {
    let governs = ask::Rule {
        of: Of::Item {
            program: files_contract::PROGRAM.to_owned(),
            key: files_contract::guard_key(folder),
        },
        lets: Vec::new(),
    };
    let governs = host.query(governs).await?;
    let Some(owned) = governs.map(ownership_role::read).transpose()? else {
        return Ok(Writers::Owner);
    };
    let others = match owned.write {
        write if owned.owner == me => return Ok(write),
        Writers::Anyone => return Ok(Writers::Anyone),
        Writers::Owner => Vec::new(),
        Writers::Listed(parties) => parties,
    };
    let writers = std::iter::once(owned.owner).chain(others);
    Ok(Writers::Listed(
        writers.filter(|party| *party != me).collect(),
    ))
}

pub(crate) async fn seal_beside(
    host: &Host,
    me: u64,
    folder: &str,
    key: Vec<u8>,
    to: &str,
) -> Result<files_contract::SealedState, Error> {
    let write = Letting::Whole(carried(host, folder, Party::Account(me)).await?);
    let op = files_contract::Op::SealFolderBeside {
        path: folder.to_owned(),
        key,
        to: to.to_owned(),
    };
    let mut steps = vec![link::step::<files_contract::Contract>(&op)];
    steps.extend(link::access_step(host, files_contract::PROGRAM, to, &write).await?);
    steps.push(link::let_write(host, guard_item(to), write).await?);
    let until = match bulk::send(host, steps).await.map(Bulked::submitted)? {
        Submitted::Applied { until, .. } | Submitted::InDoubt { until, .. } => until,
        Submitted::Refused { refusal, .. } => return Err(refusal),
    };
    let sealed = async || {
        let state = crate::sealed::state(host, to).await?;
        Ok(state.filter(|state| state.folder == to))
    };
    host.landed_by(files_contract::PROGRAM, until, sealed)
        .await?
        .ok_or_else(|| Error::new("wrong_state", say!(new_folder_is_not_there)))
}

async fn its_list(
    host: &Host,
    account: Option<u64>,
    commit: files_contract::Op,
    path: String,
    write: Writers,
) -> Result<Vec<BulkStep>, Error> {
    if account.is_none() {
        let why = say!(create_an_account_to_say_who);
        return Err(Error::new("wrong_state", why));
    }
    let write = Letting::Whole(write);
    let mut steps = vec![link::step::<files_contract::Contract>(&commit)];
    steps.extend(link::access_step(host, files_contract::PROGRAM, &path, &write).await?);
    let guard = files_contract::Op::Guard { path: path.clone() };
    steps.push(link::step::<files_contract::Contract>(&guard));
    steps.push(link::let_write(host, guard_item(&path), write).await?);
    Ok(steps)
}

pub(crate) async fn with_its_list(
    host: Host,
    account: Option<u64>,
    commit: files_contract::Op,
    path: String,
    write: Writers,
) -> Ended {
    let steps = match its_list(&host, account, commit, path, write).await {
        Ok(steps) => steps,
        Err(refusal) => return Ended::Unsent(refusal),
    };
    let answer = bulk::send(&host, steps).await.map(Bulked::submitted);
    host.ended(files_contract::PROGRAM, answer).await
}

impl Files {
    fn guard_of(&self, path: &str) -> Option<&Guard> {
        match self.folder_at(path) {
            Some(folder) => folder.guard.as_ref(),
            None => self.file_at(path)?.guard.as_ref(),
        }
    }

    fn guarded_at(&self, path: &str) -> Option<String> {
        self.guard_of(path)?.at.clone()
    }

    pub(crate) fn settle_policy(&mut self, cx: &mut Context<Self>) {
        let page = self.page();
        let folder = page.lists().and_then(|path| self.guarded_at(path));
        let file = match page {
            Route::File(path) => self.guarded_at(path),
            Route::Places
            | Route::Folder(_)
            | Route::Linked(_)
            | Route::History
            | Route::Snapshot(_)
            | Route::Found(_) => None,
        };
        let file = file.filter(|at| folder.as_ref() != Some(at));
        let reader = self.reader.account.map(Party::Account);
        let told = [
            (&mut self.folder_policy, folder),
            (&mut self.file_policy, file),
        ];
        for (policy, at) in told {
            match at {
                Some(at) => policy.hold(guard_item(&at), reader.clone(), cx),
                None => policy.let_go(cx),
            }
        }
    }

    fn policy_of(&self, path: &str) -> &Held {
        let folder = self.page().lists();
        let folder = folder.and_then(|folder| self.guarded_at(folder));
        match self.guarded_at(path) == folder {
            true => &self.folder_policy,
            false => &self.file_policy,
        }
    }

    fn policies_told(&self) -> [&Held; 2] {
        [&self.folder_policy, &self.file_policy]
    }

    fn guardable(&self, path: &str) -> bool {
        let Some(guard) = self.guard_of(path) else {
            return false;
        };
        let own = guard.at.as_deref() == Some(path);
        let sealed_below = self.seal_of(path).is_some_and(|seal| seal.folder != path);
        self.reader.owns(guard) && !own && !sealed_below
    }

    /// A home and the other roots lie in no folder whose writers could decide again, and a sealed
    /// folder's guard stays while it is sealed.
    fn unguardable(&self, path: &str) -> bool {
        let keeps_its_own = self.guarded_at(path).as_deref() == Some(path);
        let stays = self.is_root(path) || self.seal_of(path).is_some();
        keeps_its_own && !stays && self.policy_of(path).owns(&guard_item(path))
    }

    fn guard(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.guardable(path) {
            let path = path.to_owned();
            let guard = files_contract::Op::Guard { path: path.clone() };
            self.presses(guard, Sent::Guard, path, cx);
        }
    }

    fn unguard(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.unguardable(path) {
            let path = path.to_owned();
            let unguard = files_contract::Op::Unguard { path: path.clone() };
            self.presses(unguard, Sent::Unguard, path, cx);
        }
    }

    fn presses(
        &mut self,
        op: files_contract::Op,
        sent: Sent,
        asked: String,
        cx: &mut Context<Self>,
    ) {
        if self.out.on(&asked).is_some() {
            return;
        }
        self.out.sends(&asked, sent);
        cx.notify();
        let (host, whose) = (cx.host(), self.whose.clone());
        let work = async move {
            let answer = host.ask::<Submit<files_contract::Contract>>(op).await;
            host.ended(files_contract::PROGRAM, answer).await
        };
        cx.hear(work, move |view, ended, cx| {
            if view.whose == whose {
                view.guarded(&asked, &ended, cx);
            }
        })
        .detach();
    }

    fn guarded(&mut self, page: &str, ended: &Ended, cx: &mut Context<Self>) {
        match design::ended(ended) {
            None => {
                self.out.lands(page);
                self.read_all(cx);
            }
            Some(problem) => {
                self.out.ends(page);
                self.note = Some(Note::Refused(problem));
            }
        }
        cx.notify();
    }

    pub(crate) fn policy_sheet_open(&self) -> bool {
        let policies = self.policies_told();
        policies.iter().any(|policy| policy.sheet_is_open())
    }

    pub(crate) fn close_policy_sheet(&mut self, cx: &mut Context<Self>) {
        for policy in self.policies_told() {
            policy.close_sheet(cx);
        }
    }
}

pub(crate) fn row(
    view: &Files,
    path: &str,
    cx: &mut Context<Files>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let guard = view.guard_of(path)?;
    let row = match &guard.at {
        Some(_) => view.policy_of(path).row(ROW, ladder, theme)?,
        None => open_row(ladder, theme),
    };
    let sent = view.out.on(path);
    let held = path.to_owned();
    let guarding = view.guardable(path).then(|| {
        let guards = sent == Some(&Sent::Guard);
        let press =
            cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.guard(&held, cx));
        let label = say!(limit_who_can_edit);
        let guard = design::button(GUARD.to_owned(), label, ladder, theme, press)
            .named(words::guard_aloud(path))
            .enabled(guards || sent.is_none())
            .busy(guards);
        under_the_row(ladder).child(guard)
    });
    let held = path.to_owned();
    let unguarding = view.unguardable(path).then(|| {
        let unguards = sent == Some(&Sent::Unguard);
        let press =
            cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.unguard(&held, cx));
        let label = say!(remove_this_limit);
        let unguard = design::button(UNGUARD.to_owned(), label, ladder, theme, press)
            .named(words::unguard_aloud(path))
            .enabled(unguards || sent.is_none())
            .busy(unguards);
        let then = div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(say!(then_whoever_can_edit_its));
        under_the_row(ladder)
            .gap(design::space::SM)
            .when(!ladder.touch, Styled::items_center)
            .child(unguard)
            .child(then)
    });
    Some(
        div()
            .flex()
            .flex_col()
            .child(row)
            .children(guarding)
            .children(unguarding)
            .into_any_element(),
    )
}

fn under_the_row(ladder: &Ladder) -> Div {
    div()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .flex()
        .when(ladder.touch, Styled::flex_col)
}

fn open_row(ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let said = div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(say!(anyone));
    design::row(ROW.to_owned(), ladder, theme)
        .min_h(ladder.row_tall)
        .flex_none()
        .child(design::lead(
            design::icon("shield", ladder.icon_row).text_color(theme.muted),
        ))
        .child(design::row_words(design::row_title(item::WHO, ladder, theme)).child(said))
}

pub(crate) fn sheet(view: &Files, ladder: &Ladder, theme: &Theme) -> Option<AnyElement> {
    let mut policies = view.policies_told().into_iter();
    policies.find_map(|policy| policy.sheet(ROW, &view.chain, ladder, theme))
}
