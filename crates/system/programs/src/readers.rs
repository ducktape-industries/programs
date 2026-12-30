//! What a reader is shown of the roster: no name the access program's read lists keep from the
//! account a key signs as, or from the account a program names in its query. The kernel, and a
//! program asking for itself, see every name.

use ::program::{Error, Origin, ProgramId, QueryCtx, unexpected_reply};
use identity_contract::ReadingAccount as _;

use crate::{Before, Change, Entry, Reply, Standing};

pub(crate) struct Shown {
    unread: Vec<ProgramId>,
}

impl Shown {
    pub(crate) fn to(ctx: &QueryCtx) -> Result<Shown, Error> {
        let env = ctx.env();
        let reader = match (&env.origin, ctx.reads_for()) {
            (Origin::Signed(key), _) => access_contract::Reader::Key(key.clone()),
            (Origin::Program(_), Some(_)) => match ctx.reading()?.account() {
                Some(account) => access_contract::Reader::Account(account),
                None => access_contract::Reader::Key(Vec::new()),
            },
            (Origin::Root, _) | (Origin::Program(_), None) => {
                return Ok(Shown { unread: Vec::new() });
            }
        };
        let Some(bound) = env.roles.get(abi::role::ACCESS).cloned() else {
            return Ok(Shown { unread: Vec::new() });
        };
        let asked = access_contract::Query::Readable { reader };
        match ctx.query::<access_contract::Query, access_contract::Reply>(&bound, &asked)? {
            access_contract::Reply::Readable(readable) => Ok(Shown {
                unread: readable.unread,
            }),
            other => Err(unexpected_reply(&bound, "Readable", &other)),
        }
    }

    pub(crate) fn reads(&self, name: &str) -> bool {
        !self.unread.iter().any(|unread| unread == name)
    }

    pub(crate) fn reads_change(&self, change: &Change) -> bool {
        match change {
            Change::Set(entry) | Change::Publish { entry, .. } => self.reads(&entry.program),
            Change::SetView(view) => self.reads(&view.name),
            Change::Remove(name)
            | Change::RemoveView(name)
            | Change::SetHook(name)
            | Change::RemoveHook(name) => self.reads(name),
            Change::Rename { from, to } => self.reads(from) & self.reads(to),
        }
    }

    pub(crate) fn programs(&self, mut programs: Vec<Entry>) -> Vec<Entry> {
        programs.retain(|entry| self.reads(&entry.program));
        programs
    }

    fn standing(&self, standing: Standing) -> Standing {
        let Standing {
            mut names,
            program,
            view,
            mut waits,
        } = standing;
        names.retain(|name| self.reads(name));
        waits.retain(|pending| self.reads_change(&pending.change));
        Standing {
            names,
            program: program.filter(|entry| self.reads(&entry.program)),
            view: view.filter(|view| self.reads(&view.name)),
            waits,
        }
    }

    pub(crate) fn only(&self, reply: Reply) -> Reply {
        match reply {
            Reply::Programs(programs) => Reply::Programs(self.programs(programs)),
            Reply::Scheduled(mut page) => {
                page.items
                    .retain(|pending| self.reads_change(&pending.change));
                Reply::Scheduled(page)
            }
            Reply::Program { height, entry } => Reply::Program {
                height,
                entry: entry.filter(|entry| self.reads(&entry.program)),
            },
            Reply::Views(mut views) => {
                views.retain(|view| self.reads(&view.name));
                Reply::Views(views)
            }
            Reply::Roles(roles) => Reply::Roles(
                (roles.iter())
                    .filter(|(_, program)| self.reads(program))
                    .map(|(role, program)| (role.to_owned(), program.clone()))
                    .collect(),
            ),
            Reply::Filled(mut filled) => {
                filled.retain(|filled| self.reads(&filled.program));
                Reply::Filled(filled)
            }
            Reply::Hooks(mut hooks) => {
                hooks.retain(|hook| self.reads(hook));
                Reply::Hooks(hooks)
            }
            Reply::Roster {
                height,
                programs,
                mut views,
            } => {
                views.retain(|view| self.reads(&view.name));
                Reply::Roster {
                    height,
                    programs: self.programs(programs),
                    views,
                }
            }
            Reply::Sources {
                height,
                mut programs,
            } => {
                programs.retain(|built| self.reads(&built.program));
                Reply::Sources { height, programs }
            }
            Reply::Renames(mut renames) => {
                renames.retain(|(from, to)| self.reads(from) & self.reads(to));
                Reply::Renames(renames)
            }
            Reply::Sections(mut page) => {
                page.items
                    .retain(|sectioned| self.reads(&sectioned.program));
                Reply::Sections(page)
            }
            Reply::Landed(mut page) => {
                page.items.retain(|landed| {
                    self.reads(&landed.program) & self.reads_change(&landed.change)
                });
                Reply::Landed(page)
            }
            Reply::Unlanded(mut page) => {
                page.items.retain(|unlanded| {
                    self.reads(&unlanded.program) & self.reads_change(&unlanded.change)
                });
                Reply::Unlanded(page)
            }
            Reply::Preparations { needed, mut page } => {
                page.items.retain(|waiting| self.reads(&waiting.program));
                Reply::Preparations { needed, page }
            }
            Reply::Before(before) => {
                let before = before.into_iter();
                let read = |before: Option<Before>| before.filter(|of| self.reads(&of.program));
                Reply::Before(before.map(read).collect())
            }
            Reply::Needs(mut page) => {
                page.items.retain(|needs| self.reads(&needs.program));
                Reply::Needs(page)
            }
            Reply::Standing(standing) => {
                let standing = standing.into_iter();
                Reply::Standing(standing.map(|under| self.standing(under)).collect())
            }
            Reply::Running(mut page) => {
                page.items.retain(|running| self.reads(&running.program));
                Reply::Running(page)
            }
            Reply::Carried(mut page) => {
                page.items.retain(|carried| self.reads(&carried.program));
                Reply::Carried(page)
            }
            Reply::ListedViews(mut page) => {
                page.items.retain(|view| self.reads(&view.name));
                Reply::ListedViews(page)
            }
            Reply::Owner { .. }
            | Reply::Namespace { .. }
            | Reply::Lands(_)
            | Reply::MayUpdate(_)
            | Reply::CarriedBy(_)
            | Reply::LinkPreviews(_)
            | Reply::Written(_)
            | Reply::LinkEnds(_)
            | Reply::LandAsOne(_) => reply,
        }
    }
}
