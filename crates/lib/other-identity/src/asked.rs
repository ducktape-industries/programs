//! What the role is asked, but for the features this program leaves out.
use abi::Scheme;
use abi::carrier::crosspond::LinkId;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::{
    Account, AccountNumber, Asker, Change, Consent, Crossing, DoneFor, Ground, Known, KnownPage,
    PageRequest, Ran, ReadsFor, Reference, Refusal, Reply, Which,
};

use crate::Roll;

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(role = identity_role::Op, ends = at_once, returns = AccountNumber)]
    Create { name: String, scheme: Scheme } = 1,
    #[tool_op(role = identity_role::Op, ends = at_once)]
    AddKey {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
    } = 3,
    #[tool_op(role = identity_role::Op, ends = at_once)]
    RemoveKey {
        account: AccountNumber,
        key: Vec<u8>,
    } = 4,
    #[tool_op(role = identity_role::Op, ends = at_once)]
    SetName {
        account: AccountNumber,
        name: String,
    } = 5,
    #[tool_op(role = identity_role::Op, ends = at_once)]
    RevokeMany { accounts: Vec<AccountNumber> } = 16,
    #[tool_op(role = identity_role::Op, ends = at_once)]
    AddReaderKey {
        account: AccountNumber,
        scheme: Scheme,
        key: Vec<u8>,
        label: Option<String>,
    } = 17,
    #[tool_op(role = identity_role::Op, ends = at_once, returns = AccountNumber)]
    Crossed {
        link: LinkId,
        account: AccountNumber,
        card: Open<Crossing>,
        pictured: bool,
    } = 35,
    #[tool_op(role = identity_role::Op, ends = at_once)]
    Block {
        account: AccountNumber,
        blocked: bool,
    } = 40,
    #[tool_op(role = identity_role::Op, ends = at_once)]
    SetAccount {
        account: AccountNumber,
        changes: Vec<Change>,
    } = 66,
    #[tool_op(role = identity_role::Op, ends = at_once, returns = AccountNumber)]
    MakeAgent {
        name: String,
        manager: Option<AccountNumber>,
        changes: Vec<Change>,
    } = 67,
    #[tool_op(role = identity_role::Op, ends = at_once)]
    Pause {
        account: AccountNumber,
        paused: bool,
    } = 68,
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
#[ask(Roll)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(role = identity_role::Query)]
    OfKey { key: Vec<u8> } = 0,
    #[ask(Reply::Profile(Option<identity_role::Profile>))]
    #[tool_query(role = identity_role::Query)]
    Profile { number: AccountNumber } = 2,
    #[ask(Reply::Account(Option<Account>))]
    #[tool_query(role = identity_role::Query)]
    Get { number: AccountNumber } = 5,
    #[ask(Reply::Generation(u64))]
    #[tool_query(role = identity_role::Query)]
    Generation { key: Vec<u8> } = 6,
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(role = identity_role::Query)]
    ReadsAs { key: Vec<u8> } = 15,
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(role = identity_role::Query)]
    OfForeign {
        link: LinkId,
        account: AccountNumber,
    } = 17,
    #[ask(Reply::Crossing(Option<Open<identity_role::Crossing>>))]
    #[tool_query(role = identity_role::Query)]
    Crossing { number: AccountNumber } = 44,
    #[ask(Reply::Known(Vec<Option<Open<Known>>>))]
    #[tool_query(role = identity_role::Query)]
    Who { are: Vec<Reference> } = 84,
    #[ask(Reply::Listed(KnownPage))]
    #[tool_query(role = identity_role::Query)]
    Find { which: Which, page: PageRequest } = 85,
    #[ask(Reply::MayActFor(Vec<AccountNumber>))]
    #[tool_query(role = identity_role::Query)]
    ActsAs {
        among: Vec<AccountNumber>,
        on: Ground,
    } = 86,
    #[ask(Reply::ReadFor(Open<ReadsFor>))]
    #[tool_query(role = identity_role::Query)]
    ReadFor { asker: Asker } = 87,
    #[ask(Reply::Sent(Vec<Open<DoneFor>>))]
    #[tool_query(role = identity_role::Query)]
    DoneBy { ops: Vec<Ran> } = 88,
    #[ask(Reply::Refuses(Vec<bool>))]
    #[tool_query(role = identity_role::Query)]
    Refuses {
        pairs: Vec<(AccountNumber, AccountNumber)>,
        why: Refusal,
    } = 89,
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(role = identity_role::Query)]
    GuestsAnsweredBy = 92,
}
