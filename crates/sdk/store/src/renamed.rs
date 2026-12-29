//! The programs a program's rows name: a row keeps the id its program had when the row was written,
//! and a table of its own says what each id became, so a rename writes two rows however many name it.

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::schema::Table;
use program::{Error, ExecCtx, Ownership, Party, ProgramId, QueryCtx};

use crate::table::Map;

/// What an id a rename touched says.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum Name {
    /// A program took this id in a rename, and its rows are kept under that one.
    StoredAs(ProgramId),
    /// Rows are kept under this id, and their program runs as that one.
    Now(ProgramId),
}

/// One program's table of them, under a prefix of its own.
pub struct Renamed {
    names: Map<ProgramId, Name>,
}

impl Renamed {
    pub const fn new(prefix: &'static str) -> Self {
        Renamed {
            names: Map::new(prefix),
        }
    }

    pub const fn names(&self) -> &Map<ProgramId, Name> {
        &self.names
    }

    pub const fn table(&self) -> Table {
        self.names.table()
    }

    pub fn stored(&self, ctx: &QueryCtx, program: &str) -> Result<ProgramId, Error> {
        Ok(match self.names.get(ctx, &program.to_owned())? {
            Some(Name::StoredAs(stored)) => stored,
            Some(Name::Now(_)) | None => program.to_owned(),
        })
    }

    pub fn now(&self, ctx: &QueryCtx, program: &str) -> Result<ProgramId, Error> {
        let stored = match self.names.get(ctx, &program.to_owned())? {
            Some(Name::Now(now)) => return Ok(now),
            None => return Ok(program.to_owned()),
            Some(Name::StoredAs(stored)) => stored,
        };
        Ok(match self.names.get(ctx, &stored)? {
            Some(Name::Now(now)) => now,
            Some(Name::StoredAs(_)) | None => stored,
        })
    }

    pub fn every_id(&self, ctx: &QueryCtx, program: &str) -> Result<Vec<ProgramId>, Error> {
        let stored = self.stored(ctx, program)?;
        let names = self.names.all(ctx)?.into_iter();
        let kept_under_it = Name::StoredAs(stored.clone());
        let later = names.filter(|(_, name)| *name == kept_under_it);
        let mut every_id = vec![stored];
        every_id.extend(later.map(|(id, _)| id));
        Ok(every_id)
    }

    pub fn party_now(&self, ctx: &QueryCtx, party: Party) -> Result<Party, Error> {
        Ok(match party {
            Party::Program(program) => Party::Program(self.now(ctx, &program)?),
            Party::Account(_) => party,
        })
    }

    pub fn ownership_now(&self, ctx: &QueryCtx, ownership: Ownership) -> Result<Ownership, Error> {
        let Ownership::Listed(parties) = ownership else {
            return Ok(ownership);
        };
        let now = parties.into_iter().map(|party| self.party_now(ctx, party));
        Ok(Ownership::Listed(now.collect::<Result<_, _>>()?).settled(None))
    }

    pub fn follow(&self, ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        let to = to.to_owned();
        let stored = self.stored(ctx, from)?;
        if stored == to {
            self.names.remove(ctx, &stored);
            return Ok(());
        }
        self.names.put(ctx, &to, &Name::StoredAs(stored.clone()));
        self.names.put(ctx, &stored, &Name::Now(to));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::Set;
    use program::{MockHost, Work};

    const NAMES: Renamed = Renamed::new("ids/");
    const NAMED: Set<(ProgramId, u64)> = Set::new("n/");

    fn rename_with(rows: u64) -> Work {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("test"));
        for row in 0..rows {
            NAMED.insert(&ctx, &("chat".to_owned(), row));
        }
        host.borrow_mut().work = Work::default();
        NAMES.follow(&ctx, "chat", "o/chat").unwrap();
        host.borrow().work
    }

    #[test]
    fn a_rename_is_the_same_work_however_many_rows_name_the_program() {
        assert_eq!(rename_with(1), rename_with(1_000));
    }

    #[test]
    fn every_id_a_program_had_finds_its_rows_and_reads_as_the_one_it_runs_under() {
        let ctx = MockHost::default().exec(MockHost::env("test"));
        NAMES.follow(&ctx, "chat", "o/chat").unwrap();
        NAMES.follow(&ctx, "o/chat", "p/chat").unwrap();
        NAMES.follow(&ctx, "o/chat", "p/chat").unwrap();
        NAMES.follow(&ctx, "wiki", "o/wiki").unwrap();
        let every_id = ["chat", "o/chat", "p/chat"];
        for id in every_id {
            assert_eq!(NAMES.stored(&ctx, id).unwrap(), "chat", "{id}");
            assert_eq!(NAMES.now(&ctx, id).unwrap(), "p/chat", "{id}");
            assert_eq!(NAMES.every_id(&ctx, id).unwrap(), every_id, "{id}");
        }
        assert_eq!(NAMES.stored(&ctx, "files").unwrap(), "files");
        assert_eq!(NAMES.now(&ctx, "files").unwrap(), "files");
        assert_eq!(NAMES.every_id(&ctx, "files").unwrap(), ["files"]);
    }

    #[test]
    fn a_program_given_a_name_it_had_reads_as_that_one_again() {
        let ctx = MockHost::default().exec(MockHost::env("test"));
        for (from, to) in [("chat", "o/chat"), ("o/chat", "chat"), ("chat", "o/chat")] {
            NAMES.follow(&ctx, from, to).unwrap();
            for id in ["chat", "o/chat"] {
                assert_eq!(NAMES.stored(&ctx, id).unwrap(), "chat", "{id}");
                assert_eq!(NAMES.now(&ctx, id).unwrap(), to, "{id}");
            }
        }
    }

    #[test]
    fn a_list_that_names_a_program_reads_as_the_id_it_runs_under() {
        let ctx = MockHost::default().exec(MockHost::env("test"));
        NAMES.follow(&ctx, "chat", "o/chat").unwrap();
        let listed = |program: &str| {
            Ownership::Listed(vec![Party::Account(7), Party::Program(program.to_owned())])
        };
        let now = NAMES.ownership_now(&ctx, listed("chat")).unwrap();
        assert_eq!(now, listed("o/chat").settled(None));
        let anyone = NAMES.ownership_now(&ctx, Ownership::Anyone).unwrap();
        assert_eq!(anyone, Ownership::Anyone);
    }
}
