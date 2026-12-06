//! Who may call, read off the env's [`Origin`]: the checks a program makes
//! before it trusts a frame's raw caller rather than its sender.

use crate::{Env, Error, Origin, Party, Principal, ProgramId, QueryCtx, unauthorized};

impl Env {
    pub fn actor(&self) -> Vec<Party> {
        let sender = match &self.sender {
            Some(Principal::Account(number)) => Some(Party::Account(*number)),
            Some(Principal::Root) | None => None,
        };
        let program = match &self.origin {
            Origin::Program(program) => Some(Party::Program(program.clone())),
            Origin::Signed(_) | Origin::Root => None,
        };
        sender.into_iter().chain(program).collect()
    }

    /// The signing key of a signed frame; any other origin is refused.
    pub fn signer(&self) -> Result<Vec<u8>, Error> {
        match &self.origin {
            Origin::Signed(key) if key.is_empty() => Err(unauthorized(
                "an unsigned query holds no key: only a signed frame may do this",
            )),
            Origin::Signed(key) => Ok(key.clone()),
            other => Err(unauthorized(format!(
                "only a signed frame may do this, not {other:?}"
            ))),
        }
    }

    /// The program that sent this message; any other origin is refused.
    pub fn sending_program(&self) -> Result<ProgramId, Error> {
        match &self.origin {
            Origin::Program(program) => Ok(program.clone()),
            other => Err(unauthorized(format!(
                "only a program may do this, not {other:?}"
            ))),
        }
    }

    /// Refused unless the program bound to the validators role sent this:
    /// the validators' vote, enacted.
    pub fn authority(&self) -> Result<(), Error> {
        let validators = self.role(abi::role::VALIDATORS)?;
        let by_validators = matches!(&self.origin, Origin::Program(sender) if sender == validators);
        if by_validators {
            return Ok(());
        }
        Err(unauthorized(format!(
            "only the validators' vote ({validators}) may do this, not {:?}",
            self.origin
        )))
    }

    pub fn kernel(&self) -> Result<(), Error> {
        if self.origin == Origin::Root {
            return Ok(());
        }
        Err(unauthorized(format!(
            "only the kernel may do this, not {:?}",
            self.origin
        )))
    }
}

impl QueryCtx {
    pub fn same_program(&self, one: &str, other: &str) -> Result<bool, Error> {
        if one == other {
            return Ok(true);
        }
        let programs = self.env().role(abi::role::PROGRAMS)?.clone();
        let asked = abi::kernel::programs::Read::Renames(self.env().height);
        let abi::kernel::programs::Reply::Renames(renames) = self.query(programs, &asked)? else {
            return Ok(false);
        };
        let renamed_one_to_the_other = renames.iter().any(|(from, to)| {
            let forward = from == one && to == other;
            let backward = from == other && to == one;
            forward || backward
        });
        Ok(renamed_one_to_the_other)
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
            "only {program} may do this, not {:?}",
            self.env().origin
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
    fn each_check_admits_only_its_origin() {
        let signed = env(Origin::Signed(vec![1]));
        let program = env(Origin::Program("gov".into()));
        let root = env(Origin::Root);
        assert_eq!(signed.signer().unwrap(), [1]);
        assert_eq!(program.signer().unwrap_err().code, code::UNAUTHORIZED);
        assert_eq!(program.sending_program().unwrap(), "gov");
        assert_eq!(root.sending_program().unwrap_err().code, code::UNAUTHORIZED);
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
    fn an_unsigned_query_holds_no_signer() {
        let unsigned = env(Origin::Signed(Vec::new()));
        assert_eq!(unsigned.signer().unwrap_err().code, code::UNAUTHORIZED);
    }

    #[test]
    fn authority_admits_only_the_program_bound_to_the_validators_role() {
        let validators = MockHost::role(abi::role::VALIDATORS);
        assert!(env(Origin::Program(validators)).authority().is_ok());
        for origin in [
            Origin::Signed(vec![1; 32]),
            Origin::Program("gov".into()),
            Origin::Program(MockHost::role(abi::role::PROGRAMS)),
            Origin::Root,
        ] {
            let refused = env(origin).authority().unwrap_err();
            assert_eq!(refused.code, code::UNAUTHORIZED);
        }
        let mut rebound = env(Origin::Program("gov".into()));
        rebound.roles = MockHost::roles_with(abi::role::VALIDATORS, "gov");
        assert!(rebound.authority().is_ok());
        let mut unbound = env(Origin::Program("gov".into()));
        unbound.roles = MockHost::roles()
            .iter()
            .filter(|(role, _)| *role != abi::role::VALIDATORS)
            .collect();
        assert_eq!(unbound.authority().unwrap_err().code, code::UNSUPPORTED);
    }
}
