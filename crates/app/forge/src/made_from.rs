//! History as a merge reads it: git's own, a rebased commit's way back to what it was rebased from until
//! it lands, and a squash's way back to the commits it was made from, where one of the sides read stands
//! on those. What only squashes name may be let go of, so it counts for nothing, gone or not yet. A squash
//! is made from the commits of the changes it lands, never from those of another change that is still open.

use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx};
use gitcore::walk::{ReadOnce, commits};
use gitcore::{Link, Object, Objects, Oid};

use crate::ChangeState;
use crate::announced::changes_headed_by;
use crate::held::{oid_from, oid_from_hex};
use crate::objects::ObjectStore;
use crate::ops::refusal_of;
use crate::spine::{Reads, Shortened};
use crate::state::{HEADED, MADE_FROM, MadeFrom, load_change};

const HEADS_A_PAGE: u64 = 100;
const COMMITS_A_PAGE: usize = 1_000;

/// The changes that land with a source, and in which second: the one named, and each that stood at its head.
pub(crate) struct Landing<'a> {
    ctx: &'a QueryCtx,
    repo: &'a str,
    changes: BTreeSet<u64>,
    second: u64,
}

/// Whose head a commit was.
enum Headed {
    OneThatLands,
    AnotherOpenOne,
    NoneOfThese,
}

impl<'a> Landing<'a> {
    pub(crate) fn of(
        ctx: &'a QueryCtx,
        repo: &'a str,
        source: &Oid,
        change: Option<u64>,
    ) -> Result<Landing<'a>, Error> {
        let at_its_head = changes_headed_by(ctx, repo, &source.to_hex())?;
        Ok(Landing {
            ctx,
            repo,
            changes: at_its_head.into_iter().chain(change).collect(),
            second: ctx.env().time / 1000,
        })
    }

    /// The changes that landed with a commit forge made, or were to, as of when it made it.
    fn that_made(
        ctx: &'a QueryCtx,
        repo: &'a str,
        made: &Oid,
        time: i64,
    ) -> Result<Landing<'a>, Error> {
        let mut changes = BTreeSet::new();
        for n in changes_headed_by(ctx, repo, &made.to_hex())? {
            let change = load_change(ctx, repo, n)?;
            let source = match &change.merged_heads {
                Some(heads) => Some(heads.source.clone()),
                None => crate::change_heads::load(ctx, repo, &change)?.0,
            };
            changes.insert(n);
            if let Some(source) = source {
                changes.extend(changes_headed_by(ctx, repo, &source)?);
            }
        }
        Ok(Landing {
            ctx,
            repo,
            changes,
            second: u64::try_from(time).unwrap_or_default(),
        })
    }

    fn has_an_open_one(&self) -> Result<bool, Error> {
        for n in &self.changes {
            if load_change(self.ctx, self.repo, *n)?.state == ChangeState::Open {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn headed(&self, commit: &Oid) -> Result<Headed, Error> {
        let mut headed = Headed::NoneOfThese;
        for n in changes_headed_by(self.ctx, self.repo, &commit.to_hex())? {
            if self.changes.contains(&n) {
                headed = Headed::OneThatLands;
                continue;
            }
            let other = load_change(self.ctx, self.repo, n)?;
            let had_opened = other.created_time / 1000 <= self.second;
            if had_opened && other.state == ChangeState::Open {
                return Ok(Headed::AnotherOpenOne);
            }
        }
        Ok(headed)
    }

    fn sorted<'c>(&self, commits: impl IntoIterator<Item = &'c Oid>) -> Result<Sorted, Error> {
        let mut sorted = Sorted::default();
        for commit in commits {
            match self.headed(commit)? {
                Headed::OneThatLands => sorted.of_what_lands.insert(*commit),
                Headed::AnotherOpenOne => sorted.of_others.insert(*commit),
                Headed::NoneOfThese => sorted.of_none.insert(*commit),
            };
        }
        Ok(sorted)
    }
}

/// Commits by whose heads they were.
#[derive(Default)]
struct Sorted {
    of_what_lands: BTreeSet<Oid>,
    of_others: BTreeSet<Oid>,
    of_none: BTreeSet<Oid>,
}

impl Sorted {
    /// What lands of them: each that headed a change that lands, `tips`, and what those stand on, but for
    /// what headed another open change and what is reached only through one.
    fn land(
        &self,
        tips: impl IntoIterator<Item = Oid>,
        stands_on: impl Fn(&Oid) -> Result<Vec<Oid>, Error>,
    ) -> Result<BTreeSet<Oid>, Error> {
        let mut left: Vec<Oid> = self.of_what_lands.iter().copied().chain(tips).collect();
        let mut lands = BTreeSet::new();
        while let Some(id) = left.pop() {
            let may_land = self.of_what_lands.contains(&id) || self.of_none.contains(&id);
            if may_land && lands.insert(id) {
                left.extend(stands_on(&id)?);
            }
        }
        Ok(lands)
    }
}

pub(crate) struct ThroughSquashes<'a> {
    store: ObjectStore<'a>,
    history: ReadOnce<Shortened<'a>>,
    held_by_a_side: BTreeSet<Oid>,
}

impl<'a> ThroughSquashes<'a> {
    pub(crate) fn between(
        store: ObjectStore<'a>,
        sides: &[Oid],
        long: &[Oid],
        walk: usize,
    ) -> gitcore::Result<ThroughSquashes<'a>> {
        let read = Shortened::between(store.clone(), Reads::ForAMerge, sides, long, walk)?;
        let left_in = read.left_in().cloned();
        let history = ReadOnce::of(read);
        let held_by_a_side = match left_in {
            Some(commits) => commits,
            None => not_held_by_all(&history, &[sides, long].concat(), walk)?,
        };
        Ok(ThroughSquashes {
            store,
            history,
            held_by_a_side,
        })
    }

    pub(crate) fn brought(
        &self,
        landing: &Landing,
        source: Oid,
        onto: Oid,
        walk: usize,
    ) -> Result<Vec<Vec<u8>>, Error> {
        let lacked = commits(self, &[source], &[onto], walk).map_err(refusal_of)?;
        let sorted = landing.sorted(&lacked)?;
        let lands = sorted.land([source], |id| {
            Ok(match self.link(id).map_err(refusal_of)? {
                Some(Link::Commit(commit)) => commit.parents,
                _ => Vec::new(),
            })
        })?;
        let mut brought = BTreeSet::new();
        for id in &lands {
            brought.insert(id.as_bytes().to_vec());
            if let Some(made) = self.store.made_from(id).map_err(refusal_of)? {
                brought.extend(made.commits.iter().cloned());
            }
        }
        for left_to_others in lacked.iter().filter(|id| !lands.contains(id)) {
            brought.remove(left_to_others.as_bytes());
        }
        Ok(brought.into_iter().collect())
    }
}

impl Objects for ThroughSquashes<'_> {
    fn get(&self, id: &Oid) -> gitcore::Result<Option<Object>> {
        self.history.get(id)
    }

    fn has(&self, id: &Oid) -> gitcore::Result<bool> {
        self.history.has(id)
    }

    fn link(&self, id: &Oid) -> gitcore::Result<Option<Link>> {
        let mut commit = match self.history.link(id)? {
            Some(Link::Commit(commit)) => commit,
            another => return Ok(another),
        };
        let made = self.store.made_of(id)?.into_iter();
        let still_held = made.filter(|made| self.held_by_a_side.contains(made));
        commit.parents.extend(still_held);
        Ok(Some(Link::Commit(commit)))
    }
}

fn not_held_by_all(
    history: &impl Objects,
    sides: &[Oid],
    walk: usize,
) -> gitcore::Result<BTreeSet<Oid>> {
    let mut held = BTreeSet::new();
    for side in sides {
        for other in sides {
            held.extend(commits(history, &[*side], &[*other], walk)?);
        }
    }
    Ok(held)
}

/// Corrects what builds before this rule wrote: a commit that forge made while another change was open was
/// also made from that one's commits, where its source had taken them in. `HEADED` names each such commit,
/// since a change stood at it. A page ends by the commits those were made from, too: one may be made from
/// thousands.
pub(crate) fn corrected_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>, Error> {
    let page = HEADED.batch(ctx, after.as_deref(), HEADS_A_PAGE)?;
    let mut asked_of = 0;
    for (row, ()) in &page.rows {
        let (repo, commit, _) = row;
        if let Some(commit) = oid_from_hex(commit) {
            asked_of += correct(ctx, repo, &commit)?;
        }
        if asked_of >= COMMITS_A_PAGE {
            return Ok(Some(HEADED.key(row)));
        }
    }
    Ok(page.next)
}

// The places of `made` go on naming the first commits of all it was made from (`BROUGHT_BY`): a read that
// meets one looks at this row, and finds what it says now.
fn correct(ctx: &ExecCtx, repo: &str, made: &Oid) -> Result<usize, Error> {
    let key = made.as_bytes().to_vec();
    let Some(row) = MADE_FROM.get(ctx, &key)? else {
        return Ok(0);
    };
    let store = ObjectStore::new(ctx);
    let Some(Link::Commit(commit)) = store.linked(made).map_err(refusal_of)? else {
        return Ok(0);
    };
    let landing = Landing::that_made(ctx, repo, made, commit.time)?;
    let named: BTreeSet<Oid> = row.commits.iter().filter_map(|id| oid_from(id)).collect();
    let sorted = landing.sorted(&named)?;
    if sorted.of_others.is_empty() {
        return Ok(named.len());
    }
    let stands_on = |id: &Oid| -> Result<Vec<Oid>, Error> {
        let Some(Link::Commit(commit)) = store.linked(id).map_err(refusal_of)? else {
            return Ok(Vec::new());
        };
        let rebased = store.rebased_from(id).map_err(refusal_of)?;
        Ok(commit.parents.into_iter().chain(rebased).collect())
    };
    let mut tips = named.clone();
    for id in &named {
        for under in stands_on(id)? {
            tips.remove(&under);
        }
    }
    let lands = sorted.land(tips, stands_on)?;
    let commits = lands.iter().map(|id| id.as_bytes().to_vec()).collect();
    MADE_FROM.put(ctx, &key, &MadeFrom { commits, ..row });
    if !landing.has_an_open_one()? {
        crate::counts::let_its_old_head_go(ctx, made)?;
    }
    Ok(named.len())
}
