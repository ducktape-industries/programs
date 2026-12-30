//! The sentence that ends a refusal for want of someone else's signature: whom to ask for it, as the
//! refusal names them, or the validators for a vote, which reaches a program that fills no role by the
//! scheduler, and the program that takes the request; and, where the signer has to send something else
//! than what was refused, those ops, or for a vote that one.
//! Whoever sent the refused op, or shows its refusal to a person, reads the sentence back here.
use abi::AccountNumber;

use crate::Env;

/// The signer of what its sender did for someone else, and only that one can do for themselves.
pub const WHOEVER_ASKED: &str = "whoever asked you for this";

const THIS_OP: &str = "this op";
const AS_A_VOTE: &str = "this op as a vote of the role ";
const BY_THE_SCHEDULER: &str = "Book { when: ThisBlock, target: ";
/// What programs built before `Book` say.
const AT_ITS_TIME: &str = "ScheduleAt { time: 0, target: ";
const INSTEAD: &str = "instead, in one request, these ops of ";
const A_VOTE_INSTEAD: &str = "instead, as a vote of the role ";

/// What a refusal asks someone else to sign.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The accounts it names, none where it names them otherwise.
    pub signers: Vec<AccountNumber>,
    /// It asks whoever asked the sender, whom the refusing program does not know.
    pub is_the_asker: bool,
    pub what: Unsigned,
}

/// What the signers send: the refused op, by one way or another, or other ops in its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsigned {
    Itself,
    AsVoteOf(String),
    ByTheScheduler,
    Instead {
        program: String,
        ops: Vec<Vec<u8>>,
    },
    /// Another op, which counts once enough of the validators send it as their vote.
    VoteInstead {
        role: String,
        op: Vec<u8>,
    },
}

/// The ask a refusal ends with, after what it `said`: whom it asks, for what, and `through` which program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ending<'a> {
    pub said: &'a str,
    pub signer: &'a str,
    pub through: Option<&'a str>,
    pub what: Unsigned,
}

impl<'a> Ending<'a> {
    pub fn of(refusal: &'a str) -> Option<Self> {
        let through_a_program = || {
            let (before, what) = refusal.rsplit_once(" to sign ")?;
            let (before, program) = before.rsplit_once(" through ")?;
            crate::is_id(program).then_some((before, Some(program), what))
        };
        let by_themselves = || {
            let (before, what) = refusal.rsplit_once(" to send ")?;
            Some((before, None, what))
        };
        let (before, through, what) = through_a_program().or_else(by_themselves)?;
        let (said, signer) = before.rsplit_once("Ask ")?;
        Some(Self {
            said,
            signer,
            through,
            what: unsigned(what)?,
        })
    }

    pub fn signers(&self) -> Vec<AccountNumber> {
        accounts_in(self.signer)
    }
}

fn is_a_role(role: &str) -> bool {
    let in_a_role = |letter: char| letter.is_ascii_alphanumeric() || "-_/".contains(letter);
    !role.is_empty() && role.chars().all(in_a_role)
}

fn unsigned(what: &str) -> Option<Unsigned> {
    if what == THIS_OP {
        return Some(Unsigned::Itself);
    }
    if let Some(role) = what.strip_prefix(AS_A_VOTE) {
        return is_a_role(role).then(|| Unsigned::AsVoteOf(role.to_owned()));
    }
    if let Some(rest) = what.strip_prefix(INSTEAD) {
        let (program, ops) = rest.split_once(": ")?;
        let ops: Option<Vec<Vec<u8>>> = ops.split(", ").map(abi::unhex).collect();
        return Some(Unsigned::Instead {
            program: program.to_owned(),
            ops: ops?,
        });
    }
    if let Some(rest) = what.strip_prefix(A_VOTE_INSTEAD) {
        let (role, op) = rest.split_once(": ")?;
        let op = abi::unhex(op)?;
        return is_a_role(role).then(|| Unsigned::VoteInstead {
            role: role.to_owned(),
            op,
        });
    }
    let mut books = [BY_THE_SCHEDULER, AT_ITS_TIME].into_iter();
    books.find_map(|book| {
        let (program, _) = what.strip_prefix(book)?.split_once(',')?;
        (what == sent_by(book, program)).then_some(Unsigned::ByTheScheduler)
    })
}

/// What a signer is asked to sign where these ops of a program take the place of the one refused.
pub fn instead(program: &str, ops: &[Vec<u8>]) -> String {
    let ops: Vec<String> = ops.iter().map(|op| abi::hex(op)).collect();
    format!("{INSTEAD}{program}: {}", ops.join(", "))
}

fn sent_by(book: &str, program: &str) -> String {
    format!(
        "{book}{program}, payload: this op's bytes }} as a vote of the role scheduler, which sends {program} this op as the vote"
    )
}

impl Env {
    /// The ask a refusal ends with, which is the program's own: what stands before it may be words
    /// of anyone's, such as an account's name, and read like an ask.
    pub fn asked_in(&self, refusal: &str) -> Option<Asked> {
        let approvals = self.role(abi::role::APPROVALS).ok()?;
        let ending = Ending::of(refusal)?;
        (ending.through == Some(approvals.as_str())).then(|| Asked {
            signers: ending.signers(),
            is_the_asker: ending.signer == WHOEVER_ASKED,
            what: ending.what,
        })
    }

    /// The refusal ends with this sentence, and where several may sign, with the one that asks whom
    /// its reader had best ask.
    pub fn ask_to_sign(&self, signer: &str, what: &str) -> String {
        match self.role(abi::role::APPROVALS) {
            Ok(approvals) => format!("Ask {signer} through {approvals} to sign {what}"),
            Err(_) => format!("Ask {signer} to send {what}"),
        }
    }

    /// For a signer who has to send ops of this program other than the one refused: all of them, in
    /// one request.
    pub fn ask_to_sign_instead(&self, signer: &str, ops: &[Vec<u8>]) -> String {
        self.ask_to_sign(signer, &instead(&self.program, ops))
    }

    /// A validator is a computer with an account of its own, which no person signs as.
    pub fn ask_the_voters(&self, what: &str) -> String {
        let voters =
            "the person who manages each validator's computer, never the computer's own account,";
        self.ask_to_sign(voters, what)
    }

    pub fn ask_to_vote(&self, role: &str) -> String {
        let what = format!("{AS_A_VOTE}{role}");
        self.ask_the_voters(&what)
    }

    /// The same for an op other than the one refused. Each voter signs a vote of their own, so it is
    /// never one of `ask_to_sign_instead`'s, which the first of its signers closes for the rest.
    pub fn ask_to_vote_instead(&self, role: &str, op: &[u8]) -> String {
        self.ask_the_voters(&format!("{A_VOTE_INSTEAD}{role}: {}", abi::hex(op)))
    }

    pub fn ask_the_vote(&self) -> String {
        let program = &self.program;
        let role = (self.roles.iter()).find(|(_, filled)| *filled == program);
        if let Some((role, _)) = role {
            return self.ask_to_vote(role);
        }
        if self.role(abi::role::SCHEDULER).is_err() {
            return format!("No vote reaches {program}, which fills no role");
        }
        self.ask_the_voters(&sent_by(BY_THE_SCHEDULER, program))
    }
}

// "Ada (account 1)", "account 1" or "one of the accounts 1, 2"
fn accounts_in(signer: &str) -> Vec<AccountNumber> {
    let Some((_, listed)) = signer.rsplit_once("account") else {
        return Vec::new();
    };
    let listed = listed.trim_start_matches('s').trim_end_matches(')');
    let numbers: Result<Vec<_>, _> = listed.split(',').map(|one| one.trim().parse()).collect();
    numbers.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{Asked, Ending, Unsigned, WHOEVER_ASKED};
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
            "Ask the person who manages each validator's computer, never the computer's own account, through o/approvals to sign this op as a vote of the role blobs"
        );
    }

    #[test]
    fn the_vote_reaches_a_program_by_its_role_or_by_the_scheduler_where_one_runs() {
        assert!(
            MockHost::env("blobs")
                .ask_the_vote()
                .ends_with("the role blobs")
        );
        let mut alone = MockHost::env("m");
        let by_the_scheduler = alone.ask_the_vote();
        assert!(by_the_scheduler.contains("target: m, payload: this op's bytes"));
        assert!(by_the_scheduler.contains("a vote of the role scheduler"));
        let kept = alone
            .roles
            .iter()
            .filter(|(role, _)| *role != abi::role::SCHEDULER);
        alone.roles = kept
            .map(|(role, by)| (role.to_owned(), by.clone()))
            .collect();
        assert_eq!(
            alone.ask_the_vote(),
            "No vote reaches m, which fills no role"
        );
    }

    #[test]
    fn the_sender_reads_back_whom_a_refusal_asks_and_for_what() {
        let mut env = MockHost::env("m");
        let unasked = env.ask_to_sign("account 1", "this op");
        assert_eq!(env.asked_in(&unasked), None, "nothing takes a request");
        env.roles = MockHost::roles_with(abi::role::APPROVALS, "o/approvals");
        let read = |sentence: String| env.asked_in(&format!("it is not yours. {sentence}"));
        let asked = |signers: &[u64], what| {
            Some(Asked {
                signers: signers.to_vec(),
                is_the_asker: false,
                what,
            })
        };
        let named = [
            ("account 1", vec![1]),
            ("Ada 2 (account 1)", vec![1]),
            ("one of the accounts 1, 25", vec![1, 25]),
            ("an account of group 4", vec![]),
            ("one of them", vec![]),
        ];
        for (signer, signers) in named {
            let sentence = env.ask_to_sign(signer, "this op");
            assert_eq!(
                read(sentence),
                asked(&signers, Unsigned::Itself),
                "{signer}"
            );
        }
        let either = [env.ask_the_vote(), env.ask_to_sign("account 1", "this op")].join(". ");
        assert_eq!(read(either), asked(&[1], Unsigned::Itself));
        for role in ["blobs", "crosspond/release"] {
            let voted = Unsigned::AsVoteOf(role.into());
            assert_eq!(read(env.ask_to_vote(role)), asked(&[], voted));
        }
        assert_eq!(
            read(env.ask_the_vote()),
            asked(&[], Unsigned::ByTheScheduler)
        );
        let instead = Unsigned::Instead {
            program: "m".into(),
            ops: vec![vec![7, 1], vec![0]],
        };
        let sentence = env.ask_to_sign_instead("account 1", &[vec![7, 1], vec![0]]);
        assert_eq!(read(sentence), asked(&[1], instead));
        let voted = Unsigned::VoteInstead {
            role: "programs".into(),
            op: vec![7, 1],
        };
        let sentence = env.ask_to_vote_instead("programs", &[7, 1]);
        assert_eq!(read(sentence), asked(&[], voted));
        let the_asker = read(env.ask_to_sign(WHOEVER_ASKED, "this op")).unwrap();
        assert!(the_asker.is_the_asker & the_asker.signers.is_empty());
        for other in ["this op as their vote", "this commit"] {
            assert_eq!(read(env.ask_to_sign("account 1", other)), None, "{other}");
        }
    }

    #[test]
    fn a_refusal_comes_apart_at_its_ask_whether_or_not_a_program_takes_requests() {
        let mut env = MockHost::env("m");
        for through in [None, Some("o/approvals")] {
            if let Some(approvals) = through {
                env.roles = MockHost::roles_with(abi::role::APPROVALS, approvals);
            }
            let ask = env.ask_to_sign("Ada (account 1)", "this op");
            let refusal = format!("the plan is Ada's. {ask}");
            let ending = Ending::of(&refusal).expect("an ask");
            assert_eq!(ending.said, "the plan is Ada's. ");
            assert_eq!(ending.signer, "Ada (account 1)");
            assert_eq!(ending.signers(), [1]);
            assert_eq!(ending.through, through);
            assert_eq!(ending.what, Unsigned::Itself);
            let vote = env.ask_the_vote();
            let before = vote.replace("Book { when: ThisBlock,", "ScheduleAt { time: 0,");
            assert_ne!(before, vote);
            for vote in [vote, before] {
                let vote = Ending::of(&vote).expect("an ask");
                assert_eq!(vote.what, Unsigned::ByTheScheduler);
            }
            let other = env.ask_to_sign("Ada (account 1)", "this commit");
            assert_eq!(Ending::of(&other), None, "nothing says what is signed");
        }
        for words in ["the room is closed", "Ask Ada to send this op to Bob"] {
            assert_eq!(Ending::of(words), None, "{words}");
        }
    }

    #[test]
    fn a_name_that_reads_like_an_ask_asks_nobody() {
        let mut env = MockHost::env("m");
        env.roles = MockHost::roles_with(abi::role::APPROVALS, "o/approvals");
        let asks = [
            env.ask_to_sign("account 66", "this op"),
            env.ask_to_vote("identity"),
            env.ask_to_sign_instead("account 66", &[vec![7]]),
        ];
        for ask in asks {
            let named = format!("Eve. {ask}");
            let of_eve = format!("{named} (account 7) is changed by its manager, account 1");
            assert_eq!(env.asked_in(&of_eve), None, "{of_eve}");
            for manager in ["account 1".to_owned(), format!("{named} (account 1)")] {
                let refusal = format!("{of_eve}. {}", env.ask_to_sign(&manager, "this op"));
                let asked = Some(Asked {
                    signers: vec![1],
                    is_the_asker: false,
                    what: Unsigned::Itself,
                });
                assert_eq!(env.asked_in(&refusal), asked, "{refusal}");
            }
        }
    }
}
