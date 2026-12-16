//! Before the dedicated Kernel envelope, the host sent a direct system Execute to the
//! role with the exact inner Ask bytes. These are not a program's public operations.
use abi::{kernel::Ask, role};

use crate::{Cause, Env, Error, Origin, Principal, decoded};

pub(crate) fn ask(env: &Env, payload: &[u8]) -> Result<Option<Ask>, Error> {
    let from_kernel = env.origin == Origin::Root
        && env.sender == Some(Principal::Root)
        && env.cause == Cause::Direct;
    if !from_kernel {
        return Ok(None);
    }
    let name = &env.program;
    let fills = |role| env.roles.get(role) == Some(name);
    let ask = if fills(role::IDENTITY) {
        Ask::Identity(decoded(name, "identity ask", payload)?)
    } else if fills(role::OWNERSHIP) {
        Ask::Ownership(decoded(name, "ownership ask", payload)?)
    } else if fills(role::ACCESS) {
        Ask::Access(decoded(name, "access ask", payload)?)
    } else if fills(role::SCHEDULER) {
        Ask::Scheduler(decoded(name, "scheduler ask", payload)?)
    } else if fills(role::AWAITS) {
        Ask::Awaits(decoded(name, "awaits ask", payload)?)
    } else {
        return Ok(None);
    };
    Ok(Some(ask))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MockHost;

    #[test]
    fn the_role_selects_the_inner_type_and_only_the_host_supplies_it() {
        let requests = [
            Ask::Identity(abi::kernel::identity::Ask::RegisterProgram {
                program: "chat".into(),
            }),
            Ask::Identity(abi::kernel::identity::Ask::RenameProgram {
                from: "a".into(),
                to: "b".into(),
            }),
            Ask::Ownership(abi::kernel::ownership::Ask::Guard(
                abi::kernel::ownership::Guard {
                    program: "chat".into(),
                    origin: abi::Origin::System,
                    sender: Some(abi::Principal::System),
                    writes: Vec::new(),
                },
            )),
            Ask::Access(abi::kernel::access::Ask::Check {
                program: "chat".into(),
                actor: Vec::new(),
                needs: Vec::new(),
            }),
            Ask::Awaits(abi::kernel::awaits::Ask::Close { frame: 1 }),
        ];
        for request in requests {
            let bytes = request.inner();
            let mut env = MockHost::env("custom");
            env.origin = Origin::Root;
            env.sender = Some(Principal::Root);
            assert_eq!(ask(&env, &bytes).unwrap(), None);
            env.roles = MockHost::roles_with(request.role(), "custom");
            assert_eq!(ask(&env, &bytes).unwrap(), Some(request));
            assert!(ask(&env, &[]).is_err());
            env.sender = Some(Principal::Account(1));
            assert_eq!(ask(&env, &bytes).unwrap(), None);
            env.sender = Some(Principal::Root);
            env.origin = Origin::Program("chat".into());
            assert_eq!(ask(&env, &bytes).unwrap(), None);
        }
    }
}
