//! What a program that fills the role may leave out, each whole, with what nobody can do where it does.
//! The rest is what no network runs without: who the accounts are, who acts as each, for whom a query is
//! read, whether somebody else had an op done, and a first account for a key. A question that has a plain
//! answer where a feature is missing is asked of everyone: a key that can join nothing joined 0 times.
use program::Feature;

pub(crate) const OPTIONAL: &[Feature] = &[
    Feature {
        name: "keys",
        without: "an account stays on the device it was made on: no key comes onto it or goes off it",
        asked: &["op AddKey", "op RemoveKey"],
    },
    Feature {
        name: "recovery-words",
        without: "nobody keeps words on paper that open what their account keeps sealed once every device of theirs is lost",
        asked: &["op PublishRecoveryKey", "query RecoveryKeys"],
    },
    Feature {
        name: "reader-keys",
        without: "no key reads as an account without signing for it, so a phone whose app is closed gets no notices, and no computer or agent product joins by a link",
        asked: &["op AddReaderKey", "query ReadsAs"],
    },
    Feature {
        name: "codes",
        without: "no device joins an account by a code: it joins by a link that a device on the account makes",
        asked: &[
            "op AskToJoin",
            "op StopAsking",
            "op AnswerAsking",
            "query Asking",
            "query AskingAnswers",
        ],
    },
    Feature {
        name: "invites",
        without: "nobody comes in by an invite",
        asked: &[
            "op Invite",
            "op CreateInvited",
            "op AddKeyInvited",
            "query Invite",
        ],
    },
    Feature {
        name: "changes",
        without: "an account keeps the name it was made with and shows nothing else of itself",
        asked: &["op SetAccount", "op SetName"],
    },
    Feature {
        name: "agents",
        without: "nobody can make an agent",
        asked: &["op MakeAgent"],
    },
    Feature {
        name: "stops",
        without: "nobody can pause an account or end it",
        asked: &["op Pause", "op RevokeMany"],
    },
    Feature {
        name: "blocks",
        without: "nobody can block anybody",
        asked: &["op Block"],
    },
    Feature {
        name: "acting-for",
        without: "nobody can let somebody else act as them: whoever wants something of a person asks that person each time",
        asked: &["op ActAs", "op AgreeAheadTo"],
    },
    Feature {
        name: "guards",
        without: "no key of an account asks for its person first, by a face, a fingerprint, a passcode, a passkey or recovery words: every key of it signs whatever the account does",
        asked: &["op AddGuard", "query Guards"],
    },
    Feature {
        name: "ephemeral-keys",
        without: "nothing here can be shown to somebody with no account",
        asked: &["op SetEphemeralKey", "query EphemeralKeys", "query Opens"],
    },
    Feature {
        name: "linked-networks",
        without: "nobody of another network has an account here",
        asked: &["op Crossed", "query Crossing", "query OfForeign"],
    },
    Feature {
        name: "computers",
        without: "no computer has an account of its own, nor joins by an invite",
        asked: &["op InviteNode", "op SetComputer", "query NodeInvite"],
    },
];
