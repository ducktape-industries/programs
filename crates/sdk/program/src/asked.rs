//! The sentence that ends a refusal for want of someone else's signature: whom to ask for it, as the
//! refusal names them, or the validators for a role's vote, and the program that takes the request.
use crate::Env;

impl Env {
    pub fn ask_to_sign(&self, signer: &str, what: &str) -> String {
        match self.role(abi::role::APPROVALS) {
            Ok(approvals) => format!("Ask {signer} through {approvals} to sign {what}"),
            Err(_) => format!("Ask {signer} to send {what}"),
        }
    }

    pub fn ask_to_vote(&self, role: &str) -> String {
        let what = format!("this op as a vote of the role {role}");
        self.ask_to_sign("each validator", &what)
    }
}

#[cfg(test)]
mod tests {
    use crate::MockHost;

    #[test]
    fn a_refused_sender_is_sent_to_the_approvals_program_where_one_runs() {
        let mut env = MockHost::env("m");
        assert_eq!(
            env.ask_to_sign("account 1", "this op"),
            "Ask account 1 to send this op"
        );
        env.roles = MockHost::roles_with(abi::role::APPROVALS, "o/approvals");
        assert_eq!(
            env.ask_to_sign("account 1", "this op"),
            "Ask account 1 through o/approvals to sign this op"
        );
        assert_eq!(
            env.ask_to_vote("blobs"),
            "Ask each validator through o/approvals to sign this op as a vote of the role blobs"
        );
    }
}
