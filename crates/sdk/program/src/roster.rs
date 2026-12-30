//! The id a program runs under now, whichever of its ids it is named by, and what its code says of its
//! interface: the programs role answers one program's own row for each, so no rename but that program's
//! is read, and no code. And every id it has had.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use abi::BlobId;
use abi::kernel::programs::Entry;

use crate::{
    Error, Origin, Ownership, Party, ProgramId, QueryCtx, not_found, schema, unauthorized,
    unexpected_reply,
};

/// What the SDK asks the programs role, byte for byte that role's own query.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Read {
    /// The program that runs under a name now, or that a rename moved away from it.
    Program(ProgramId) = 2,
    /// The renames that hold at a height, each as the id before and the id now, the oldest first.
    Renames(u64) = 12,
    /// What the code of some programs holds in its sections, each by its name.
    Carries {
        programs: Vec<ProgramId>,
        sections: Vec<String>,
        page: Page,
    } = 34,
}

/// The role's answer, byte for byte its own reply.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    /// The program's row, or none where nothing runs under the name.
    Program {
        height: u64,
        entry: Option<Entry>,
    } = 2,
    Renames(Vec<(ProgramId, ProgramId)>) = 9,
    /// Those of the programs that run, in the order asked.
    Carries {
        items: Vec<Carried>,
        next: Option<Vec<u8>>,
    } = 31,
}

/// Which page of a list, byte for byte the role's own.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Page {
    pub after: Option<Vec<u8>>,
    pub limit: Option<u64>,
}

/// What some sections of one program's code hold, in the order they were asked for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Carried {
    pub program: ProgramId,
    pub sections: Vec<Section>,
}

/// What a section holds, or that the code has none, or why it did not read.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Section {
    Read(Vec<u8>),
    Absent,
    Unread(String),
}

impl QueryCtx {
    fn entry_of(&self, program: &str) -> Result<Option<Entry>, Error> {
        let role = self.env().role(abi::role::PROGRAMS)?.clone();
        let asked = Read::Program(program.to_owned());
        match self.query(&role, &asked)? {
            Reply::Program { entry, .. } => Ok(entry),
            other => Err(unexpected_reply(&role, "Program", &other)),
        }
    }

    pub fn runs_as(&self, program: &str) -> Result<ProgramId, Error> {
        let entry = self.entry_of(program)?;
        Ok(entry.map_or_else(|| program.to_owned(), |entry| entry.program))
    }

    /// Every id the program has had, the one it came under first and the one it runs under now last.
    /// It reads every rename of the network, so ask it once a name is there that may be one of them.
    pub fn ids_of(&self, program: &str) -> Result<Vec<ProgramId>, Error> {
        let now = self.runs_as(program)?;
        let role = self.env().role(abi::role::PROGRAMS)?.clone();
        let renames = match self.query(&role, &Read::Renames(self.env().height))? {
            Reply::Renames(renames) => renames,
            other => return Err(unexpected_reply(&role, "Renames", &other)),
        };
        let mut ids: Vec<ProgramId> = (renames.into_iter())
            .filter(|(_, to)| *to == now)
            .map(|(before, _)| before)
            .collect();
        ids.push(now);
        Ok(ids)
    }

    /// The code the program runs now, or none where nothing runs under the name.
    pub fn code_of(&self, program: &str) -> Result<Option<BlobId>, Error> {
        Ok(self.entry_of(program)?.map(|entry| entry.code))
    }

    /// The interface the program's code carries, or none where nothing runs under the name or its code
    /// says none. Today's programs role keeps it from the block the code lands in, where reading it out of
    /// the code would hold up a block for as long as the disk takes.
    /// That the program asks this shows in no interface: one that links no crate of the programs role names
    /// `programs` in `Program::LANDS_AFTER`.
    pub fn schema_of(&self, program: &str) -> Result<Option<Vec<u8>>, Error> {
        let role = self.env().role(abi::role::PROGRAMS)?.clone();
        let asked = Read::Carries {
            programs: vec![program.to_owned()],
            sections: vec![schema::SECTION.to_owned()],
            page: Page::default(),
        };
        let carried = match self.query(&role, &asked)? {
            Reply::Carries { items, .. } => items.into_iter().next(),
            other => return Err(unexpected_reply(&role, "Carries", &other)),
        };
        match carried.and_then(|carried| carried.sections.into_iter().next()) {
            Some(Section::Read(schema)) => Ok(Some(schema)),
            Some(Section::Unread(why)) => Err(not_found(why)),
            Some(Section::Absent) | None => Ok(None),
        }
    }

    pub fn party_runs_as(&self, party: Party) -> Result<Party, Error> {
        Ok(match party {
            Party::Program(program) => Party::Program(self.runs_as(&program)?),
            Party::Account(_) => party,
        })
    }

    pub fn ownership_runs_as(&self, ownership: Ownership) -> Result<Ownership, Error> {
        let Ownership::Listed(parties) = ownership else {
            return Ok(ownership);
        };
        let now = parties.into_iter().map(|party| self.party_runs_as(party));
        Ok(Ownership::Listed(now.collect::<Result<_, _>>()?).settled(None))
    }

    pub fn same_program(&self, one: &str, other: &str) -> Result<bool, Error> {
        if one == other {
            return Ok(true);
        }
        Ok(self.runs_as(one)? == self.runs_as(other)?)
    }

    pub fn sent_by_program(&self, program: &str) -> Result<bool, Error> {
        match &self.env().origin {
            Origin::Program(sender) => self.same_program(sender, program),
            Origin::Signed(_) | Origin::Root => Ok(false),
        }
    }

    pub fn sent_by(&self, program: &str) -> Result<(), Error> {
        let by_program = self.sent_by_program(program)?;
        let admitted = by_program || self.env().origin == Origin::Root;
        if admitted {
            return Ok(());
        }
        Err(unauthorized(format!(
            "only {program} may do this, not {}",
            self.env().told()
        )))
    }
}

#[cfg(test)]
mod tests {
    use crate::{Env, MockHost, Origin, code};

    fn env(origin: Origin) -> Env {
        Env {
            origin,
            ..MockHost::env("m")
        }
    }

    #[test]
    fn sent_by_admits_the_named_program_under_either_of_its_ids_and_the_chain() {
        let host = MockHost::default();
        host.renamed("gov", "o/gov");
        let asked_by = |origin| host.query(env(origin));
        let renamed = asked_by(Origin::Program("o/gov".into()));
        assert!(renamed.sent_by("gov").is_ok());
        assert!(renamed.sent_by("o/gov").is_ok());
        assert!(renamed.same_program("gov", "o/gov").unwrap());
        assert!(renamed.same_program("o/gov", "gov").unwrap());
        assert!(!renamed.same_program("gov", "other").unwrap());
        assert!(
            asked_by(Origin::Program("gov".into()))
                .sent_by("gov")
                .is_ok()
        );
        assert!(asked_by(Origin::Root).sent_by("gov").is_ok());
        assert!(!asked_by(Origin::Root).sent_by_program("gov").unwrap());
        assert!(renamed.sent_by_program("gov").unwrap());
        let refused = asked_by(Origin::Program("other".into())).sent_by("gov");
        assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
        assert!(asked_by(Origin::Signed(vec![1])).sent_by("gov").is_err());
    }

    #[test]
    fn a_program_renamed_away_from_another_id_is_not_that_program() {
        let host = MockHost::default();
        host.renamed("gov", "o/gov");
        let ctx = host.query(env(Origin::Program("o/other".into())));
        assert!(!ctx.same_program("o/other", "gov").unwrap());
        assert!(ctx.sent_by("gov").is_err());
    }

    #[test]
    fn a_program_renamed_twice_is_itself_under_each_of_its_ids() {
        let host = MockHost::default();
        host.renamed("gov", "o/gov");
        host.renamed("o/gov", "p/gov");
        let ctx = host.query(env(Origin::Program("p/gov".into())));
        for id in ["gov", "o/gov", "p/gov"] {
            assert_eq!(ctx.runs_as(id).unwrap(), "p/gov");
            assert_eq!(ctx.ids_of(id).unwrap(), ["gov", "o/gov", "p/gov"]);
            assert!(ctx.sent_by(id).is_ok());
        }
    }
}
