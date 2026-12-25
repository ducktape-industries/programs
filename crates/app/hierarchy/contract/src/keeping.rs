//! What a program whose resources may sit in a Personal Workspace knows of them: its own row of
//! whom each numbered resource is kept for, told by the program filling the hierarchy role, so a
//! vacant or replaced role opens nothing; who sees one, who changes one, and the hooks it names.
use crate::{Child, Hooks, Op, Query, ROLE, Reply, Tags};
use ::program::{
    AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, corrupt, unauthorized, unexpected_reply,
    wrong_state,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::{AsksAccount as _, Reading, ReadingAccount as _};
use store::{Item, KeyCodec, LISTED, Map, PageResponse, Row};

/// A program's rows of whom its resources are kept for. The program names them among its own
/// tables, so its interface declares them.
pub struct Keepers {
    pub kept: Map<u64, AccountNumber>,
    pub learned: Item<Learned>,
}

/// How much of what the workspace kept before this program held its own rows it has read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Learned {
    /// Every resource through this number.
    Through(u64),
    /// Every resource.
    All,
}

/// Whom a resource is kept for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeper {
    /// No one: anyone reads it.
    Shared,
    /// This account alone reads and changes it.
    Of(AccountNumber),
    /// Not told yet, with no workspace to ask: no one but the chain reads it until one is.
    Unknown,
}

impl Keeper {
    pub fn readers(self) -> Option<Vec<AccountNumber>> {
        match self {
            Keeper::Shared => None,
            Keeper::Of(owner) => Some(vec![owner]),
            Keeper::Unknown => Some(Vec::new()),
        }
    }

    fn shown_to(self, reading: Reading) -> bool {
        match self {
            Keeper::Shared => true,
            Keeper::Of(owner) => reading.sees(Some(owner)),
            Keeper::Unknown => reading == Reading::Chain,
        }
    }
}

impl Learned {
    fn covers(self, id: u64) -> bool {
        match self {
            Learned::All => true,
            Learned::Through(last) => id <= last,
        }
    }
}

fn address(ctx: &QueryCtx, id: u64) -> String {
    let number = id.to_string();
    ducklink::path(&ctx.env().program, &[number.as_str()]).unwrap_or_default()
}

fn asked(
    ctx: &QueryCtx,
    workspace: &ProgramId,
    ids: &[u64],
) -> Result<Vec<Option<AccountNumber>>, Error> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let children = (ids.iter())
        .map(|id| Child::Entry(address(ctx, *id)))
        .collect();
    match ctx.query::<Query, Reply>(workspace, &Query::Kept { children })? {
        Reply::Kept(kept) => Ok(kept.into_iter().map(|(_, owner)| owner).collect()),
        other => Err(unexpected_reply(workspace, "Kept", &other)),
    }
}

fn unlearned(ctx: &QueryCtx, begun: bool, ids: &[u64]) -> Result<Vec<Keeper>, Error> {
    let Ok(workspace) = ctx.env().role(ROLE).cloned() else {
        let keeper = match begun {
            true => Keeper::Unknown,
            false => Keeper::Shared,
        };
        return Ok(vec![keeper; ids.len()]);
    };
    let owners = asked(ctx, &workspace, ids)?;
    Ok((owners.into_iter())
        .map(|owner| owner.map_or(Keeper::Shared, Keeper::Of))
        .collect())
}

impl Keepers {
    pub fn of_each(&self, ctx: &QueryCtx, ids: &[u64]) -> Result<Vec<Keeper>, Error> {
        let learned = self.learned.get(ctx)?;
        let mut keepers = Vec::new();
        let mut left = Vec::new();
        for id in ids {
            let told = self.kept.get(ctx, id)?;
            let is_covered = learned.is_some_and(|learned| learned.covers(*id));
            keepers.push(match (told, is_covered) {
                (Some(owner), _) => Some(Keeper::Of(owner)),
                (None, true) => Some(Keeper::Shared),
                (None, false) => {
                    left.push(*id);
                    None
                }
            });
        }
        let mut read = unlearned(ctx, learned.is_some(), &left)?.into_iter();
        Ok(keepers
            .into_iter()
            .map(|keeper| keeper.or_else(|| read.next()).unwrap_or(Keeper::Unknown))
            .collect())
    }

    pub fn of(&self, ctx: &QueryCtx, id: u64) -> Result<Keeper, Error> {
        Ok(self
            .of_each(ctx, &[id])?
            .into_iter()
            .next()
            .unwrap_or(Keeper::Unknown))
    }

    pub fn shown(&self, ctx: &QueryCtx, ids: &[u64]) -> Result<Vec<bool>, Error> {
        let keepers = self.of_each(ctx, ids)?;
        let all_shared = keepers.iter().all(|keeper| *keeper == Keeper::Shared);
        if all_shared {
            return Ok(vec![true; ids.len()]);
        }
        let reading = ctx.reading()?;
        Ok(keepers
            .into_iter()
            .map(|keeper| keeper.shown_to(reading))
            .collect())
    }

    pub fn is_shown(&self, ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
        Ok(self.shown(ctx, &[id])?.into_iter().all(|shown| shown))
    }

    pub fn reads(&self, ctx: &QueryCtx, id: u64) -> Result<(), Error> {
        match self.is_shown(ctx, id)? {
            true => Ok(()),
            false => Err(unauthorized(format!(
                "{} sits in another account's Personal Workspace: its owner alone reads it",
                address(ctx, id)
            ))),
        }
    }

    pub fn only_shown<T>(
        &self,
        ctx: &QueryCtx,
        mut page: PageResponse<T>,
        id_of: impl Fn(&T) -> u64,
    ) -> Result<PageResponse<T>, Error> {
        page.items = self.only_shown_rows(ctx, page.items, id_of)?;
        Ok(page)
    }

    pub fn only_shown_rows<T>(
        &self,
        ctx: &QueryCtx,
        rows: Vec<T>,
        id_of: impl Fn(&T) -> u64,
    ) -> Result<Vec<T>, Error> {
        let ids: Vec<u64> = rows.iter().map(&id_of).collect();
        let shown = self.shown(ctx, &ids)?;
        let kept = rows.into_iter().zip(shown);
        Ok(kept
            .filter_map(|(row, shown)| shown.then_some(row))
            .collect())
    }

    pub fn changes(&self, ctx: &ExecCtx, id: u64) -> Result<(), Error> {
        let by = ctx.sender_account()?;
        match self.of(ctx, id)? {
            Keeper::Shared => Ok(()),
            Keeper::Of(owner) if owner == by => Ok(()),
            Keeper::Of(owner) => Err(unauthorized(format!(
                "{} sits in another account's Personal Workspace: its owner alone changes it. {}",
                address(ctx, id),
                ctx.ask_account_to_sign(owner, "this op")?
            ))),
            Keeper::Unknown => Err(wrong_state(format!(
                "no program fills the {ROLE} role to say whether {} is kept: it changes once one does",
                address(ctx, id)
            ))),
        }
    }

    pub fn founded(&self, ctx: &ExecCtx) {
        self.learned.put(ctx, &Learned::All);
    }

    pub fn learn<K, V>(&self, ctx: &ExecCtx, resources: &Map<K, V>) -> Result<(), Error>
    where
        K: KeyCodec + Copy + Into<u64> + TryFrom<u64>,
        V: Row,
    {
        let learned = self.learned.get(ctx)?;
        let Ok(workspace) = ctx.env().role(ROLE).cloned() else {
            if learned.is_none() {
                self.learned.put(ctx, &Learned::All);
            }
            return Ok(());
        };
        let rest = match learned {
            Some(Learned::All) => return Ok(()),
            Some(Learned::Through(last)) => match K::try_from(last) {
                Ok(last) => resources.prefix_of(&()).after(resources.key(&last)),
                Err(_) => return Err(corrupt("keepers-learned", &[], "no number of this program")),
            },
            None => resources.prefix_of(&()),
        };
        let rows = resources.scan(ctx, rest.limit(LISTED))?;
        let ids: Vec<u64> = rows.into_iter().map(|(id, _)| id.into()).collect();
        let Ok(owners) = asked(ctx, &workspace, &ids) else {
            return Ok(());
        };
        for (id, owner) in ids.iter().zip(owners) {
            self.set(ctx, *id, owner);
        }
        let is_whole = (ids.len() as u64) < LISTED;
        let learned = match (is_whole, ids.last()) {
            (false, Some(last)) => Learned::Through(*last),
            (true, _) | (_, None) => Learned::All,
        };
        self.learned.put(ctx, &learned);
        Ok(())
    }

    fn set(&self, ctx: &ExecCtx, id: u64, owner: Option<AccountNumber>) {
        match owner {
            Some(owner) => self.kept.put(ctx, &id, &owner),
            None => self.kept.remove(ctx, &id),
        }
    }

    pub fn told(&self, ctx: &ExecCtx, rest: &str) -> Result<Option<u64>, Error> {
        let workspace = ctx.env().role(ROLE)?.clone();
        if !asked_by_the_workspace(ctx)? {
            return Err(unauthorized(
                "Kept comes from the program filling the hierarchy role",
            ));
        }
        let Ok(id) = rest.parse::<u64>() else {
            return Ok(None);
        };
        let owner = asked(ctx, &workspace, &[id])?.into_iter().next().flatten();
        self.set(ctx, id, owner);
        Ok(Some(id))
    }
}

pub fn asked_by_the_workspace(ctx: &QueryCtx) -> Result<bool, Error> {
    match ctx.env().role(ROLE) {
        Ok(workspace) => ctx.sent_by_program(workspace),
        Err(_) => Ok(false),
    }
}

pub fn keep(
    ctx: &ExecCtx,
    alone: &impl BorshSerialize,
    alone_reply: &impl BorshSerialize,
    kept: &impl BorshSerialize,
) {
    let tag = |bytes: Vec<u8>| bytes[0];
    let hooks = Hooks {
        alone: Tags {
            query: tag(abi::encode(alone)),
            reply: tag(abi::encode(alone_reply)),
        },
        kept: tag(abi::encode(kept)),
    };
    crate::tell_the_workspace(ctx, &Op::Keep { hooks });
}
