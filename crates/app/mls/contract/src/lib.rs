//! The `mls` program's contract: the ops it takes, the questions it answers, what it announces, and
//! what its code on a device answers the program that fills the role `encryption`.
mod examples;

pub use ::program::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/mls";
pub const ROLE: &str = "mls";
/// The role whose program alone has this one's code open what is sealed to an account.
pub const OPENS_FOR: &str = "encryption";
/// The most accounts, keys or devices one `Keys`, `Stand` or `Packages` asks of.
pub const MOST_ASKED: usize = 100;
/// The kind of activity announced at an account as what `Keys` or `Stand` answers of it moved.
pub const ACCOUNT_KEY_KIND: &str = "account-key";
/// The label of the 32 bytes that MLS exports to a group's members to seal a secret under an epoch.
pub const EPOCH_LABEL: &str = "ducktape/mls/epoch/v1";
/// How many bytes `sealed` opens with that are its nonce.
pub const NONCE: usize = 24;
const SECRET_LABEL: &str = "ducktape/mls/secret/v1";
const WORDS_LABEL: &str = "ducktape/mls/words/v1";

/// Where an account's group is named, in its MLS group id and to whoever keeps its state on a device.
pub fn place(account: AccountNumber) -> String {
    format!("{ROLE}/{account}")
}

/// What a sealed secret is bound to, so that no copy of it opens as another's.
pub fn secret_bound_to(
    network: &[u8],
    account: AccountNumber,
    version: u32,
    under: Under,
) -> Vec<u8> {
    ::program::abi::encode(&(SECRET_LABEL, network, account, version, under))
}

/// What a copy for recovery words is bound to.
pub fn words_bound_to(network: &[u8], account: AccountNumber, version: u32) -> Vec<u8> {
    ::program::abi::encode(&(WORDS_LABEL, network, account, version))
}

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

/// A version's secret with the computers that run the network, whole as a device seals it to recovery
/// words by the scheme of their key: whoever types the words tells the network by its computers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ForWords {
    pub secret: [u8; 32],
    pub computers: Vec<Vec<u8>>,
}

/// The secret, of this program's own on a device, under which the app leaves a `Vec<ByWords>` there as
/// recovery words are typed.
pub const BY_WORDS: &str = "words/opened";

/// The secret of a version as recovery words opened it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ByWords {
    pub version: u32,
    pub secret: [u8; 32],
}

/// What the program that fills the role [`OPENS_FOR`] asks this one's code on the same device.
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
}

/// The next version of an account's key, whose secret the device that sends it made.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NextKey {
    /// The one after the newest, which `sealed` and `before` are bound to: refused where another came
    /// before it.
    pub version: u32,
    pub scheme: String,
    pub public: Vec<u8>,
    /// Its secret, under the epoch that the op it comes in makes.
    pub sealed: Vec<u8>,
    /// The secret of the version before it, under this one's; null where the device has it not.
    pub before: Option<Vec<u8>>,
}

/// How a commit takes the account's key into the epoch it makes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Carried {
    /// The newest secret, under the epoch the commit makes.
    Same { sealed: Vec<u8> } = 0,
    /// A key has left the account since the newest version was made.
    Next(NextKey) = 1,
}

/// What a secret is sealed under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Under {
    /// The 32 bytes MLS exports to the members of the account's group at this epoch.
    Epoch { generation: u64, epoch: u64 } = 0,
    /// A key drawn from the secret of this later version.
    Version(u32) = 1,
}

/// A seat in an account's group, and the device that has it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeyLeaf {
    pub device: Vec<u8>,
    pub mls_key: [u8; 32],
    /// The epoch whose commit added it.
    pub added: u64,
    /// The device's key is on the account now, and it still offers this MLS key.
    pub counts: bool,
}

/// An account's group as the last commit left it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Seats {
    pub generation: u64,
    pub epoch: u64,
    pub group_id: Vec<u8>,
    pub leaves: Vec<Option<KeyLeaf>>,
}

/// A device of an account that another one can add to the group.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Offering {
    pub device: Vec<u8>,
    pub mls_key: [u8; 32],
    /// It has packages left that are taken once.
    pub has_one_time: bool,
}

/// The newest version of an account's key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Newest {
    pub version: u32,
    /// No key has left the account since it was made; otherwise the next commit brings another.
    pub is_live: bool,
}

/// What an account's devices share their key by.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeyGroup {
    pub seats: Option<Seats>,
    pub devices: Vec<Offering>,
    pub newest: Option<Newest>,
}

/// A secret of an account as one device sealed it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealedSecret {
    pub version: u32,
    pub device: Vec<u8>,
    pub sealed: Vec<u8>,
}

/// A secret sealed under a later version of the same account's key.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UnderLater {
    pub later: u32,
    pub device: Vec<u8>,
    pub sealed: Vec<u8>,
}

/// One version of an account's key, and its secret as the later versions open it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Version {
    pub key: AccountKey,
    pub under: Vec<UnderLater>,
}

/// The public key of recovery words that wait for a copy.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WaitingWords {
    /// The signing key the words hold.
    pub words: Vec<u8>,
    pub scheme: String,
    pub sealing_key: Vec<u8>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "The key that whatever is encrypted for a person is sealed to, and which of their devices have it. Reach for it when somebody's new phone or computer doesn't open encrypted things yet, when they ask which device it waits for, or after they lost one: Group says which of an account's devices have the key and which wait. The devices hand it on by themselves while the app is open on them, so most often an older one only has to be turned on. Where none is left, send the person this program's screen, duck://<network>/@ducktape-industries/mls, on which they start without the others. You can send none of this for somebody, and nobody but the devices ever has the secret. Taking a lost device off an account is identity's, and who opens a mailbox, a folder or a room is for the program that keeps it. The guide has ## When a new device opens nothing yet, ## After a device is lost and ## Seal something to an account."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "From a device of the sender's account, signed with that device's own key and sent in person: offer it to the account's others, so that one of them can add it to the group. The app and `ducktape-sealed` do it by themselves. last_resort and each of key_packages is an MLS KeyPackage of cipher suite 1 whose basic credential is the borsh of (this network's name as bytes, the account's number). The leaf signature key of last_resort is this device's MLS key from now on, and each of key_packages is refused unless it has the same. key_packages are taken once each, and last_resort, which takes the place of the one before, when none is left. An MLS key other than the last one this device offered takes its place: its leaf under the old one counts no more until a commit has taken it out. An account with no devices of its own is refused, a program's among them.", example = crate::examples::offer)]
    Offer {
        last_resort: Vec<u8>,
        key_packages: Vec<Vec<u8>>,
    } = 0,
    #[tool_op(ends = at_once, description = "From a device that has made its offer, in person: start the account's group with this device alone in it, and with it the next version of the account's key. generation is 0 for the first group, and one more than the one that stands (Group) for each after it, so of two devices that send it at once the first is taken and the other refused: read Group again and wait to be added. The group before it ends, and what it left stays readable. A device sends it by itself only where no leaf counts any more and none is under its own MLS key. Otherwise it is the person's to say, since every device that is off then waits to be added again. key is as in Commit, its sealed under epoch 0 of this generation. Whoever sends to the account is told that its key moved.", example = crate::examples::found)]
    Found { generation: u64, key: NextKey } = 1,
    #[tool_op(ends = at_once, description = "From a device whose leaf counts, in person: change who is in the account's group. commit is an MLS commit for the epoch that stands, as a public message, and welcome is there wherever it adds a device. It adds devices by packages that Packages answers. Every leaf it leaves in has to count, so it takes out each that does not. Refused for an epoch that has passed: another device was first, so read Group and look again whether anything is left to do. key is Same with the newest secret where no key has left the account since that version was made, and Next where one has; Group's newest says which, and the other is refused. In Next, version is one more than the newest, public is the new key's public half and scheme says how to seal to it, sealed is its secret under the epoch this commit makes, and before is the secret of the version before under the new one, null only where this device never had it. The guide's # Inside has the bytes of each.", example = crate::examples::commit)]
    Commit {
        commit: Vec<u8>,
        welcome: Option<Vec<u8>>,
        key: Carried,
    } = 2,
    #[tool_op(ends = at_once, description = "From a device whose leaf counts, in person, while the newest version is live: bring a secret of the account to devices that no row gives it to. The newest version goes under the epoch that stands, and an older one under the newest version; any other pair is refused. Nobody but the devices can tell whether the bytes are right, so each opens them against the version's public half (Versions) and passes over what does not fit. A device that already brought this one under the same key changes nothing by sending it again.", example = crate::examples::seal)]
    Seal {
        version: u32,
        under: Under,
        sealed: Vec<u8>,
    } = 3,
    #[tool_op(ends = at_once, description = "From a device whose leaf counts, in person, while the newest version is live: leave the newest secret for recovery words of the account, so that typed on a new device they open everything up to that version. words is the signing key the words hold, refused where the account has not published a sealing key for it (identity's RecoveryKeys), and version the newest one. WordsToSeal answers which words still wait for a copy by a device. The same device's second copy changes nothing.", example = crate::examples::seal_to_words)]
    SealToWords {
        words: Vec<u8>,
        version: u32,
        sealed: Vec<u8>,
    } = 4,
    #[tool_op(ends = at_once, description = "Nobody has to send it: mls starts to hear identity, which it books by itself as its code lands. It changes nothing once that is done. Any account.")]
    CarryOn = 5,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Keys(Vec<Option<AccountKey>>))]
    #[tool_query(description = "The key each of accounts is sealed to now, in their order, 100 at most. Null for an account that has none: no device of it has made one yet, a key left it since the newest was made and no other device of it has been on since, or it has no device on this network, as an agent that harness runs or an account of a linked network. A scheme you don't know is as null, too.", example = crate::examples::keys)]
    Keys { accounts: Vec<AccountNumber> } = 0,
    #[ask(Reply::Stand(Vec<Stand>))]
    #[tool_query(description = "How each version of an account's key stands, in the order asked, 100 at most, each an account and a version. live: it is the key now. replaced: a newer one stands and nobody has left, so a copy under it only has to be made again. left: a key has left the account since it was made, so somebody who is no longer on it may open what was sealed to it, and also what that opened: whatever they should not read from now on needs a key of its own that is new. A version that never was answers left. It counts from the very op that takes a key off the account.", example = crate::examples::stand)]
    Stand { keys: Vec<(AccountNumber, u32)> } = 1,
    #[ask(Reply::Group(KeyGroup))]
    #[tool_query(description = "Which devices of an account have its key, and which wait. seats is the group as the last commit left it, null before the first: a leaf that counts is a device that has the key or can open it, one that does not was taken off the account or lost its state. devices are those the account has now that another can add, each by its signing key, which identity's Get gives the name of; one that is in no leaf waits until a device whose leaf counts is on. newest is the last version of the account's key, and is_live false where a key has left since: Keys answers null until the next commit.", example = crate::examples::group)]
    Group { account: AccountNumber } = 2,
    #[ask(Reply::Commits(Vec<(u64, Vec<u8>)>))]
    #[tool_query(description = "The MLS commits of an account's group from an epoch on, each with the epoch it was made at, limit of them at most: what a device that was off reads to reach the epoch that stands. An ended generation's are answered too, and end where none comes after.", example = crate::examples::commits)]
    Commits {
        account: AccountNumber,
        generation: u64,
        from: u64,
        limit: u32,
    } = 3,
    #[ask(Reply::Welcome(Option<Vec<u8>>))]
    #[tool_query(description = "The MLS welcome that came with the commit of an epoch of an account's group, by which the devices it added join. A leaf's added is that epoch. Null where that commit added nobody.", example = crate::examples::welcome)]
    Welcome {
        account: AccountNumber,
        generation: u64,
        epoch: u64,
    } = 4,
    #[ask(Reply::Packages(Vec<Option<Vec<u8>>>))]
    #[tool_query(description = "The KeyPackage by which each of devices is added next, in their order, 100 at most, each a device by its signing key. Null for one that has made no offer or is on no account.", example = crate::examples::packages)]
    Packages { devices: Vec<Vec<u8>> } = 5,
    #[ask(Reply::AtEpoch(Vec<SealedSecret>))]
    #[tool_query(description = "The secrets of an account that were sealed under one epoch of its group, by each device that sealed one: what a member at that epoch opens the newest version by. Try each, and keep the one whose public half fits the version's.", example = crate::examples::at_epoch)]
    AtEpoch {
        account: AccountNumber,
        generation: u64,
        epoch: u64,
    } = 6,
    #[ask(Reply::Versions(PageResponse<Version>))]
    #[tool_query(description = "Every version there was of an account's key, the newest first, a page at a time, each with its public half and its secret as sealed under the versions after it. A device that has the newest opens each older one from there.", example = crate::examples::versions)]
    Versions {
        account: AccountNumber,
        page: PageRequest,
    } = 7,
    #[ask(Reply::Words(PageResponse<SealedSecret>))]
    #[tool_query(description = "The copies that an account's devices left for recovery words, the newest version first, a page at a time: what whoever types them opens. words is the signing key the words hold. It is answered whether or not that key is still on the account.", example = crate::examples::words)]
    Words {
        words: Vec<u8>,
        account: AccountNumber,
        page: PageRequest,
    } = 8,
    #[ask(Reply::WordsToSeal(PageResponse<WaitingWords>))]
    #[tool_query(description = "Recovery words of an account for which device has left no copy of the newest secret, a page at a time. Empty while the newest version is not live, since nothing is sealed to words until the next one stands. A page may be empty and still have a next.", example = crate::examples::words_to_seal)]
    WordsToSeal {
        account: AccountNumber,
        device: Vec<u8>,
        page: PageRequest,
    } = 9,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Keys(Vec<Option<AccountKey>>) = 0,
    Stand(Vec<Stand>) = 1,
    Group(KeyGroup) = 2,
    Commits(Vec<(u64, Vec<u8>)>) = 3,
    Welcome(Option<Vec<u8>>) = 4,
    Packages(Vec<Option<Vec<u8>>>) = 5,
    AtEpoch(Vec<SealedSecret>) = 6,
    Versions(PageResponse<Version>) = 7,
    Words(PageResponse<SealedSecret>) = 8,
    WordsToSeal(PageResponse<WaitingWords>) = 9,
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
    const IS_ASKED_BY_ROLE: bool = true;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}

#[cfg(test)]
mod tests;
