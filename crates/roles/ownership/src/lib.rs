//! The `ownership` role: whose each thing is, who else may change it, and teams. A program records whose
//! its rows are and asks who may change one by the role's name, whichever program fills it. The guard the
//! kernel sends the role for each run's writes is core's own (`abi::kernel::ownership`).
mod asks;
mod called;
pub mod examples;
mod features;
pub mod link;
#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
mod party;

pub use asks::{
    accounts_of, acting_account, acts_for, grouped, lets, network_owners, network_owners_or,
    operates, owner_of, read, record, recorded, recorded_owner, rule,
};
pub use called::{
    asked_of_a_member, asked_to_sign, called, first_few, one_called, takes_out_nobody,
};
pub use party::{
    Amended, GroupId, Grouped, Letting, ONLY_ME, Of, Owned, Party, Policy, PolicyId, Recorded,
    Rule, WhichGroup, WhichMembers, Whose, Writers, lists_any,
};

use abi::open::Open;
use abi::{AccountNumber, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Feature, Interface};
pub use store::{PageRequest, PageResponse, PageRows};

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Act,
)]
#[act(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// An item is somebody else's from now on.
    #[tool_op(ends = at_once, description = "Hand an item the sender owns to another party that exists (an account, a program, a group or the validators' vote). It counts at once, with nobody asking them, and only they can hand it back. It leaves its former owner's policy, so whoever that let in is out, and links to the one of the new owner's that a new item of theirs would. An item that is that party's already stays as it is. key is the item's whole key in hex: asked of the item by its name alone, Rule refuses with that key.", example = crate::examples::transfer)]
    Transfer {
        program: ProgramId,
        key: Vec<u8>,
        to: Party,
    } = 6,
    /// Who may write one item beside its owner.
    #[tool_op(ends = at_once, description = "Say who may write one item beside its owner, without touching anything else that owner lets others write. to whole says it anew, in place of whoever may now: its Owner alone, the Listed parties beside the owner, or Anyone. to amended lets some in or takes some out, and leaves everyone else as they stand; with nobody left its owner alone writes it, and an item anyone writes stays so until whole narrows it. key is the item's whole key in hex: asked of the item by its name alone, Rule refuses with that key. The rule that says so is a policy of the owner's: like where that says exactly this now and is not retired, else any of theirs that does, and only where there is none a new one called name. Where it says so already, nothing is made. From the item's owner; whole also from the program whose key it is, in its own message and as its own account, which sends it for the owner it has heard. Returns not_listed: whom it was to remove and did not find there, so a number that was a guess shows.", returns = Amended, example = crate::examples::let_write)]
    LetWrite {
        program: ProgramId,
        key: Vec<u8>,
        name: String,
        to: Letting,
        like: Option<PolicyId>,
    } = 27,
    /// A program says whose keys of its own are.
    #[tool_op(ends = at_once, description = "From a program, about keys of its own: whose each is. of names an owner for a key that no claim recorded, what a person calls such a thing, and who else may write it; a key recorded already stays as it is unless the program itself holds it, so a second run changes nothing. moved_from takes the record of another of its keys, which has none from then on, to a key that has none: sent in its own message as its own account.", example = crate::examples::record)]
    Record { items: Vec<Recorded> } = 28,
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
    /// An owner's policies, by page.
    #[ask(Reply::Policies(PageResponse<Policy>))]
    #[tool_query(description = "A page of an owner's policies, in id order, each by its name and whom it lets write: where to look for a sharing rule someone names (owner is that person, {account: n}).", example = crate::examples::policies)]
    Policies { owner: Party, page: PageRequest } = 3,
    /// Whose something is, and who else may change it now.
    #[ask(Reply::Rule(Option<Open<Owned>>))]
    #[tool_query(description = "Whose something is and who may change it now. of an item, by the program that keeps it and its key there: its owner, and the policy that says who else writes it, by its number, its owner, its name and whom it lets write (anyone, the owner alone, or the parties it lists). of a policy, by its number: the same of whatever links to it, its own owner as the owner. Where a policy handed its items to another, this one answers the other. lets answers, of the accounts you name in lets, those that may write it now, its owner among them. revision is for a program that acted on whom a policy names: any edit of the policy, or of a group it names, raises it, so one comparison shows a change. Null for a policy that isn't there and for an item with no record, which ownership guards for nobody. An item asked for by its name alone (a path) is refused with its whole key.", example = crate::examples::rule)]
    Rule { of: Of, lets: Vec<AccountNumber> } = 18,
    /// A group, and who is in it.
    #[ask(Reply::GroupWith(Option<Open<Grouped>>))]
    #[tool_query(description = "One group (team) and who is in it: its number, its name, its manager, who puts someone in or takes them out, and members. of a number, or of owners: the group whose members own this network, as the validators' vote named it. members all: a page of its accounts, in number order. members these: those of the accounts you name that it lists, so one question says whether somebody is in it. Null for no such group, and for owners while none is named.", example = crate::examples::group_with)]
    GroupWith {
        of: WhichGroup,
        members: WhichMembers,
    } = 19,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Policies(PageResponse<Policy>) = 2,
    Rule(Option<Open<Owned>>) = 17,
    GroupWith(Option<Open<Grouped>>) = 18,
}

/// The ownership role as its askers speak to it.
pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(abi::role::OWNERSHIP);
    const BY_ROLE: bool = true;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
    const OPTIONAL: &'static [Feature] = features::OPTIONAL;
}

#[cfg(test)]
mod tests {
    use super::Op;

    #[test]
    fn the_kernels_own_guard_decodes_as_no_op_of_the_roles() {
        let guard = abi::kernel::ownership::Ask::Guard(abi::kernel::ownership::Guard {
            program: "p".into(),
            origin: abi::Origin::System,
            sender: None,
            writes: Vec::new(),
        });
        assert!(abi::decode::<Op>(&abi::encode(&guard)).is_err());
    }
}
