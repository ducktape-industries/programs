//! Who may call, read off the env's [`Origin`]: the checks a program makes
//! before it trusts a frame's raw caller rather than its sender.

use std::borrow::Cow;

use crate::{Env, Error, Origin, Party, Principal, ProgramId, unauthorized};

impl Env {
    pub(crate) fn told(&self) -> Cow<'_, str> {
        match (&self.origin, &self.sender) {
            (Origin::Signed(_), Some(Principal::Account(account))) => {
                format!("account {account}").into()
            }
            (Origin::Signed(key), _) if key.is_empty() => "an unsigned query".into(),
            (Origin::Signed(_), _) => "a signed frame".into(),
            (Origin::Program(program), _) => program.as_str().into(),
            (Origin::Root, _) => "the kernel".into(),
        }
    }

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
            Origin::Signed(key) if key.is_empty() => Err(unauthorized(match &self.sender {
                Some(Principal::Account(account)) => format!(
                    "only a frame signed with a key may do this: account {account}'s op came through a program and holds none"
                ),
                _ => "an unsigned query holds no key: only a signed frame may do this".to_owned(),
            })),
            Origin::Signed(key) => Ok(key.clone()),
            _ => Err(unauthorized(format!(
                "only a signed frame may do this, not {}",
                self.told()
            ))),
        }
    }

    /// The program that sent this message; any other origin is refused.
    pub fn sending_program(&self) -> Result<ProgramId, Error> {
        match &self.origin {
            Origin::Program(program) => Ok(program.clone()),
            _ => Err(unauthorized(format!(
                "only a program may do this, not {}",
                self.told()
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
        let asked = self.ask_the_vote();
        Err(unauthorized(format!(
            "only the validators' vote ({validators}) may do this, not {}. {asked}",
            self.told()
        )))
    }

    pub fn kernel(&self) -> Result<(), Error> {
        if self.origin == Origin::Root {
            return Ok(());
        }
        Err(unauthorized(format!(
            "only the kernel may do this, not {}",
            self.told()
        )))
    }
}

#[cfg(test)]
mod tests {
    use crate::{Env, MockHost, Origin, Principal, code};

    fn env(origin: Origin) -> Env {
        Env {
            origin,
            sender: None,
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
    fn a_frame_of_a_key_on_no_account_is_refused_and_a_programs_or_the_chains_is_not() {
        let host = MockHost::default();
        let judged = |env: Env| host.exec(env).signed_by_an_account();
        let refused = judged(env(Origin::Signed(vec![1]))).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        assert_eq!(refused.message, crate::OF_NO_ACCOUNT);
        judged(MockHost::env("m").signed(vec![1], Some(7))).unwrap();
        judged(env(Origin::Program("gov".into()))).unwrap();
        judged(env(Origin::Root)).unwrap();
    }

    #[test]
    fn a_refusal_names_its_sender_and_never_spells_its_key() {
        let signed = env(Origin::Signed(vec![7; 2_592]));
        let program = env(Origin::Program("gov".into()));
        for refused in [signed.kernel(), signed.authority()] {
            let said = refused.unwrap_err().message;
            assert!(said.contains("may do this, not a signed frame"), "{said}");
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
    fn a_refused_account_is_named_whether_it_signed_or_a_program_carried_its_op() {
        let as_account = |origin| Env {
            sender: Some(Principal::Account(21)),
            ..env(origin)
        };
        let carried = as_account(Origin::Signed(Vec::new()));
        for sent in [&carried, &as_account(Origin::Signed(vec![7; 2_592]))] {
            let refused = [
                sent.sending_program().unwrap_err(),
                sent.authority().unwrap_err(),
                sent.kernel().unwrap_err(),
            ];
            for refusal in refused {
                let said = refusal.message;
                assert!(said.contains("may do this, not account 21"), "{said}");
            }
        }
        assert_eq!(
            carried.signer().unwrap_err().message,
            "only a frame signed with a key may do this: account 21's op came through a program and holds none"
        );
    }

    #[test]
    fn an_op_of_the_vote_says_how_the_vote_is_asked_whether_its_program_fills_a_role_or_none() {
        let refused = |program: &str| MockHost::env(program).authority().unwrap_err().message;
        let filling = refused("blobs");
        let ask = "Ask the person who manages each validator's computer, never the computer's own account, to send this op as a vote of the role blobs";
        assert!(filling.ends_with(ask), "{filling}");
        let alone = refused("m");
        let scheduled = "Book { when: ThisBlock, target: m, payload: this op's bytes } as a vote of the role scheduler";
        assert!(alone.contains(scheduled), "{alone}");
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
