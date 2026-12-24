//! Who may call, read off the env's [`Origin`]: the checks a program makes
//! before it trusts a frame's raw caller rather than its sender.

use crate::{Env, Error, Origin, Party, Principal, ProgramId, unauthorized};

pub(crate) fn told(origin: &Origin) -> &str {
    match origin {
        Origin::Signed(key) if key.is_empty() => "an unsigned query",
        Origin::Signed(_) => "a signed frame",
        Origin::Program(program) => program,
        Origin::Root => "the kernel",
    }
}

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
                "only a signed frame may do this, not {}",
                told(other)
            ))),
        }
    }

    /// The program that sent this message; any other origin is refused.
    pub fn sending_program(&self) -> Result<ProgramId, Error> {
        match &self.origin {
            Origin::Program(program) => Ok(program.clone()),
            other => Err(unauthorized(format!(
                "only a program may do this, not {}",
                told(other)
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
            "only the validators' vote ({validators}) may do this, not {}",
            told(&self.origin)
        )))
    }

    pub fn kernel(&self) -> Result<(), Error> {
        if self.origin == Origin::Root {
            return Ok(());
        }
        Err(unauthorized(format!(
            "only the kernel may do this, not {}",
            told(&self.origin)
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
    fn a_refusal_names_its_sender_and_never_spells_its_key() {
        let signed = env(Origin::Signed(vec![7; 2_592]));
        let program = env(Origin::Program("gov".into()));
        for refused in [signed.kernel(), signed.authority()] {
            let said = refused.unwrap_err().message;
            assert!(said.ends_with("may do this, not a signed frame"), "{said}");
        }
        for (refused, who) in [
            (signed.sending_program().unwrap_err(), "a signed frame"),
            (program.signer().map(drop).unwrap_err(), "gov"),
            (
                env(Origin::Root).sending_program().unwrap_err(),
                "the kernel",
            ),
            (
                env(Origin::Signed(Vec::new()))
                    .sending_program()
                    .unwrap_err(),
                "an unsigned query",
            ),
        ] {
            assert!(refused.message.ends_with(&format!("not {who}")));
        }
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
