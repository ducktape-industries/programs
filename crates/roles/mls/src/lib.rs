//! The role `mls`: the key that what is encrypted for an account is sealed to. Who seals asks which version it
//! is now and what became of one, and is told as it moves; the program at the role `encryption` has the code
//! of this one open what was sealed; and an app opens the copies left for an account's recovery words.
pub mod examples;

pub use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::Nothing;
pub use store::{PageRequest, PageResponse};

pub const ROLE: &str = "mls";
/// The role whose program alone has this one's code open what is sealed to an account.
pub const OPENS_FOR: &str = "encryption";
pub const MOST_ASKED: usize = 100;
/// The kind of activity announced at an account as what `Keys` or `Stand` answers of it moved.
pub const ACCOUNT_KEY_KIND: &str = "account-key";
const WORDS_LABEL: &str = "ducktape/mls/words/v1";

/// The secret, of the program's own on a device, under which the app leaves a `Vec<ByWords>` there as
/// recovery words are typed.
pub const BY_WORDS: &str = "words/opened";

/// The key an account is sealed to: whoever has `public` seals, and the account's devices open.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AccountKey {
    pub version: u32,
    pub scheme: String,
    pub public: Vec<u8>,
}

/// How a version of an account's key stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Stand {
    /// It is the account's key now.
    Live = 0,
    /// A newer one stands, and no key has left the account since this one was made.
    Replaced = 1,
    /// A key has left the account since this one was made, or there is no such version.
    Left = 2,
}

/// The event of an `account-key` activity.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AccountKeyMoved {
    pub account: AccountNumber,
    /// The version `Keys` answers.
    pub version: Option<u32>,
    /// The highest version that stands as `Left`.
    pub left: Option<u32>,
}

/// What the code of the program at the role [`OPENS_FOR`] asks that of this one on the same device.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Ask {
    /// Open what was sealed to a version of this device's account's key, for a label.
    Open {
        version: u32,
        label: Vec<u8>,
        sealed: Vec<u8>,
    } = 0,
    /// Answer once this device has that version. Asked by `device.wait`, since another device of the
    /// account may have to be on first; for a version that never comes, it is the asker who lets go.
    Wait { version: u32 } = 1,
    /// Answer as `Wait` does, or [`Answer::Gone`] once the account's devices went on without that
    /// version. Asked by `device.wait` too.
    Comes { version: u32 } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Answer {
    Plain(Vec<u8>) = 0,
    /// This device has not got that version yet, and another of the account's has to be on.
    Waiting = 1,
    /// This device has the version, and what was sealed does not open by it.
    Broken = 2,
    /// This device has the version that was waited for.
    Ready = 3,
    /// The account's devices went on without that version: nothing that one of them handed on leads the
    /// newest to it, as where one started without the others. It comes only if a device that has it still
    /// is on again.
    Gone = 4,
}

/// A secret of an account as one device sealed it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealedSecret {
    pub version: u32,
    pub device: Vec<u8>,
    pub sealed: Vec<u8>,
}

/// A version's secret with the computers that run the network, whole as a device seals it to recovery
/// words by the scheme of their key: whoever types the words tells the network by its computers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ForWords {
    pub secret: [u8; 32],
    pub computers: Vec<Vec<u8>>,
}

/// The secret of a version as recovery words opened it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ByWords {
    pub version: u32,
    pub secret: [u8; 32],
}

/// What a copy for recovery words is bound to.
pub fn words_bound_to(network: &[u8], account: AccountNumber, version: u32) -> Vec<u8> {
    abi::encode(&(WORDS_LABEL, network, account, version))
}

/// The copies that `open` opens, given what was sealed and what it was bound to, each with the version
/// it is of. One that does not open is passed over: any device of the account could have left it.
pub fn opened_by(
    open: impl Fn(&[u8], &[u8]) -> Option<Vec<u8>>,
    network: &[u8],
    account: AccountNumber,
    copies: &[SealedSecret],
) -> Vec<(u32, ForWords)> {
    let opened = copies.iter().filter_map(|copy| {
        let bound_to = words_bound_to(network, account, copy.version);
        let opened = open(&copy.sealed, &bound_to)?;
        Some((copy.version, abi::decode(&opened).ok()?))
    });
    opened.collect()
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    program::Ask,
    program::Described,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The key each account is sealed to now.
    #[ask(Reply::Keys(Vec<Option<AccountKey>>))]
    #[tool_query(description = "The key each of accounts is sealed to now, in their order, 100 at most. Null for an account that has none: no device of it has made one yet, a key left it since the newest was made and no other device of it has been on since, or it has no device on this network, as an agent that runs here or an account of a linked network. A scheme you don't know is as null, too.", example = crate::examples::keys)]
    Keys { accounts: Vec<AccountNumber> } = 0,
    /// What became of versions of accounts' keys.
    #[ask(Reply::Stand(Vec<Stand>))]
    #[tool_query(description = "How each version of an account's key stands, in the order asked, 100 at most, each an account and a version. live: it is the key now. replaced: a newer one stands and nobody has left, so a copy under it only has to be made again. left: a key has left the account since it was made, so somebody who is no longer on it may open what was sealed to it, and also what that opened: whatever they should not read from now on needs a key of its own that is new. A version that never was answers left. It counts from the very op that takes a key off the account.", example = crate::examples::stand)]
    Stand { keys: Vec<(AccountNumber, u32)> } = 1,
    /// What an account's devices left for its recovery words.
    #[ask(Reply::Words(PageResponse<SealedSecret>))]
    #[tool_query(description = "The copies that an account's devices left for recovery words, the newest version first, a page at a time: what whoever types them opens. words is the signing key the words hold. It is answered whether or not that key is still on the account.", example = crate::examples::words)]
    Words {
        words: Vec<u8>,
        account: AccountNumber,
        page: PageRequest,
    } = 8,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Keys(Vec<Option<AccountKey>>) = 0,
    Stand(Vec<Stand>) = 1,
    Words(PageResponse<SealedSecret>) = 8,
}

/// The mls role as its askers speak to it.
pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Nothing;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
    const BY_ROLE: bool = true;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
}

#[test]
fn what_the_role_is_asked_keeps_its_tags() {
    let asked = ["Keys", "Stand", "-", "-", "-", "-", "-", "-", "Words"];
    assert_eq!(describe::variants::<Query>(), asked);
    assert_eq!(describe::variants::<Reply>(), asked);
    assert_eq!(describe::variants::<Stand>(), ["Live", "Replaced", "Left"]);
}

#[test]
fn what_goes_between_two_programs_code_only_appends() {
    assert_eq!(describe::variants::<Ask>(), ["Open", "Wait", "Comes"]);
    assert_eq!(
        describe::variants::<Answer>(),
        ["Plain", "Waiting", "Broken", "Ready", "Gone"]
    );
}

#[test]
fn what_a_copy_for_words_is_bound_to_reads_the_same_for_good() {
    let bound_to = [
        &[21, 0, 0, 0][..],
        WORDS_LABEL.as_bytes(),
        &[3, 0, 0, 0],
        b"net",
        &15u64.to_le_bytes(),
        &4u32.to_le_bytes(),
    ];
    assert_eq!(words_bound_to(b"net", 15, 4), bound_to.concat());
}

#[test]
fn a_copy_that_does_not_open_is_passed_over() {
    let left = ForWords {
        secret: [4; 32],
        computers: vec![vec![1; 32]],
    };
    let copy = |version, sealed: &[u8]| SealedSecret {
        version,
        device: vec![1; 32],
        sealed: sealed.to_vec(),
    };
    let copies = [copy(3, b"shut"), copy(2, b"open"), copy(1, b"other")];
    let open = |sealed: &[u8], bound_to: &[u8]| match sealed {
        b"open" => {
            assert_eq!(bound_to, words_bound_to(b"net", 15, 2));
            Some(abi::encode(&left))
        }
        b"other" => Some(b"no secret".to_vec()),
        _ => None,
    };
    let opened = opened_by(open, b"net", 15, &copies);
    assert_eq!(opened, [(2, left.clone())]);
}
