//! The `resources` program: kinds of resource with their owner's policy, the offers
//! providers make of them, the requests callers make, the assignments the controller places with
//! their reason, and the use each assignment met (README.md). Its rules are in `rules.rs`.
#[cfg(test)]
mod contract;
mod examples;
pub mod ordering;
mod program;
mod rules;
mod state;

pub use ::program::{AccountNumber, BlobId, ProgramId};
pub use ownership::PolicyId;
pub use program::Resources;
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/resources";

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct OfferId {
    pub provider: AccountNumber,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Counter {
    Provider,
    Requester,
    Chain,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Meter {
    pub name: String,
    pub unit: String,
    pub reported_by: Counter,
    pub checked_by: Option<Counter>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KindSpec {
    pub meters: Vec<Meter>,
    pub slot: String,
    pub lapse: Option<u64>,
    pub notary: Option<String>,
    pub walk: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KindRow {
    pub name: String,
    pub owner: AccountNumber,
    pub spec: KindSpec,
    pub registered: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reach {
    Egress { service: String, node: Vec<u8> } = 0,
    Direct = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Terms {
    pub serves: Option<PolicyId>,
    pub notarizes: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Isolation {
    None,
    Container,
    Landlock { abi: u32 },
    Seatbelt,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Offer {
    pub name: String,
    pub kind: String,
    pub labels: Vec<(String, String)>,
    pub capacity: u64,
    pub reach: Reach,
    pub terms: Terms,
    pub isolation: Isolation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum OfferState {
    Ready,
    Missed,
    Lapsed,
    Draining,
    Gone,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OfferRow {
    pub provider: AccountNumber,
    pub offer: Offer,
    pub state: OfferState,
    pub busy: u64,
    pub idle_since: Option<u64>,
    pub since: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct BeatRow {
    pub height: u64,
    pub free: u64,
    pub readings: Vec<(String, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Keeping {
    pub every: u64,
    pub span: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Logged {
    pub height: u64,
    pub time: u64,
    pub free: u64,
    pub readings: Vec<(String, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OfferView {
    pub offer: OfferRow,
    pub beat: Option<BeatRow>,
    pub admitted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AdmittedRow {
    pub provider: AccountNumber,
    pub by: AccountNumber,
    pub height: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OpenRow {
    pub by: AccountNumber,
    pub height: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Selector {
    Is(String, String),
    Has(String),
    Provider(PolicyId),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Pin {
    Only(OfferId),
    Prefer(OfferId),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Needs {
    pub units: u64,
    pub labels: Vec<Selector>,
    pub pin: Option<Pin>,
    pub isolation: Isolation,
    pub notarized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum OnLoss {
    Retry,
    Park,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Notify {
    Program {
        program: ProgramId,
        deliver: Vec<u8>,
    },
    Chat {
        channel: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Spec {
    pub kind: String,
    pub needs: Needs,
    pub class: String,
    pub on_loss: OnLoss,
    pub notify: Option<Notify>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RequestRow {
    pub id: u64,
    pub by: AccountNumber,
    pub via: Option<ProgramId>,
    pub spec: Spec,
    pub made: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum RequestState {
    Queued,
    Placed,
    Lost,
    Ended,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RequestView {
    pub request: RequestRow,
    pub attempt: u32,
    pub state: RequestState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Outcome {
    Passed,
    Failed,
    Errored,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum AssignState {
    Assigned,
    Claimed,
    Stopping,
    Ended(Outcome),
    Declined,
    Missed,
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum OfferRule {
    Only,
    Preferred,
    FreeLongest,
    MostRoom,
    Took,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Reason {
    pub class: String,
    pub group: String,
    pub group_used: u64,
    pub group_weight: u32,
    pub rule: OfferRule,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Assignment {
    pub request: u64,
    pub attempt: u32,
    pub offer: OfferId,
    pub notary: Option<OfferId>,
    pub height: u64,
    pub reason: Reason,
    pub state: AssignState,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Run {
    pub assignment: Assignment,
    pub by: AccountNumber,
    pub units: u64,
    pub ended: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Placement {
    pub request: u64,
    pub attempt: u32,
    pub offer: OfferId,
    pub reach: Reach,
    pub notary: Option<OfferId>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Event {
    Assigned(Placement),
    Lost {
        request: u64,
        attempt: u32,
    },
    Ended {
        request: u64,
        attempt: u32,
        outcome: Outcome,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Standing {
    Counted,
    Attested,
    Claimed,
    Confirmed,
    Disputed { meters: Vec<String> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Usage {
    pub provider: Vec<(String, u64)>,
    pub provider_at: Option<u64>,
    pub evidence: Option<BlobId>,
    pub requester: Vec<(String, u64)>,
    pub requester_at: Option<u64>,
    pub chain: Vec<(String, u64)>,
    pub standing: Standing,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Class {
    pub name: String,
    pub may_use: Option<PolicyId>,
    pub notarized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Group {
    pub name: String,
    pub members: PolicyId,
    pub weight: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Quota {
    pub group: String,
    pub meter: String,
    pub window: u64,
    pub most: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Share {
    pub meter: Option<String>,
    pub window: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Policy {
    pub classes: Vec<Class>,
    pub groups: Vec<Group>,
    pub quotas: Vec<Quota>,
    pub share: Share,
    pub tolerance_ppm: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Admission {
    pub admitted: AdmittedRow,
    pub tier: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct InForce {
    pub kind: KindRow,
    pub policy: Policy,
    pub since: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LedgerRow {
    pub meter: String,
    pub window_start: u64,
    pub used: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Record {
    pub assigned: u64,
    pub claimed: u64,
    pub declined: u64,
    pub missed: u64,
    pub lost: u64,
    pub ended: u64,
    pub disputed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Waiting {
    ClassAhead {
        class: String,
    },
    GroupAhead {
        group: String,
    },
    OverQuota {
        group: String,
        meter: String,
        until: u64,
    },
    ClassRefuses,
    NoOfferTakes,
    NoNotary {
        kind: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WhyView {
    pub state: RequestState,
    pub assignment: Option<Assignment>,
    pub waiting: Vec<Waiting>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Passed {
    NotAdmitted,
    NotReady(OfferState),
    Full,
    Labels,
    Isolation,
    Terms,
    Declined,
    NotNotarizing,
    NotPinned,
    NoNotary,
    Overflow,
    NotTrusted,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PassedOverRow {
    pub offer: OfferId,
    pub passed: Passed,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Choice {
    Takes { offer: OfferId, rule: OfferRule },
    Refused { waiting: Vec<Waiting> },
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "The network's resource controller: what each provider offers, who asked for what, which provider each request was placed on and why, and the use each placement met. A kind's owner sets its policy and which providers it admits, or opens it to every provider; providers offer and beat; anyone requests; placement follows the kind's policy alone."
)]
pub enum Op {
    #[tool_op(description = "Register a kind under a name nobody holds, which you then own: what one use is measured in, what one slot of capacity means, how many blocks an offer may be silent before its work is lost (none: the egress wait, DEFAULT_WAIT) and which kind notarizes its uses (none: no request of it can ask for a notarized use). `walk` is how many queued requests one step of a walk of its queue examines before the walk goes on at the next block (0 is refused). A meter whose checker is its own reporter is refused. Naming a notary kind needs its consent: whom that kind's row ownership policy lists, its owner always. As its owner, or whom the kind row's ownership policy lists, replace that spec.", example = crate::examples::register_kind)]
    RegisterKind { name: String, spec: KindSpec },
    #[tool_op(description = "Replace a kind's policy: its classes (highest first), its groups with their weights, its quotas, what fair share counts and the gap tolerated between a provider's and a requester's count. The kind's owner, or whom the kind row's ownership policy lists. Placements from the next block follow it.", example = crate::examples::set_policy)]
    SetPolicy { kind: String, policy: Policy },
    #[tool_op(description = "Put a provider on a kind's admitted list: from this frame on its offers of that kind take work. The kind's owner, or whom the kind row's ownership policy lists.", example = crate::examples::admit)]
    Admit {
        kind: String,
        provider: AccountNumber,
    },
    #[tool_op(description = "Take a provider off a kind's admitted list: nothing more is placed on its offers of that kind from this frame, and what they hold is lost at the next block and placed again by each request's on_loss. The kind's owner, or whom the kind row's ownership policy lists.", example = crate::examples::evict)]
    Evict {
        kind: String,
        provider: AccountNumber,
    },
    #[tool_op(description = "As a provider, declare or replace your offer `name` of a kind: its labels, how many slots it takes at once, how it is reached, your terms and the isolation you enforce. It takes work once the kind admits you, and a step of the kind's queue walk is booked for the next block. Its tag (`Tagged`) is taken from your account and the name; a name whose tag another offer holds is refused.", example = crate::examples::offer)]
    Offer { offer: Offer },
    #[tool_op(description = "As a provider, withdraw your offer `name`: it takes nothing new, and is gone once what it holds ends.", example = crate::examples::withdraw)]
    Withdraw { name: String },
    #[tool_op(description = "As a provider, say your offer `name` is there, with the slots you see free and your own readings (a model account's window use). A missed or lapsed offer is ready again; a withdrawn one keeps draining, and a gone one keeps its readings and stays gone.", example = crate::examples::beat)]
    Beat {
        name: String,
        free: u64,
        readings: Vec<(String, u64)>,
    },
    #[tool_op(description = "Ask for a use of a kind: what it needs, its class, what a loss makes of it and who is told. It is placed in this frame on an offer that takes it now, unless one of the first `walk` queued requests of its kind takes that offer, else queued until one does. The request is the sending account's: a program that runs an account asks as it through the kernel, and is kept as the request's `via`. Returns the request's id.", returns = u64, example = crate::examples::request)]
    Request { spec: Spec },
    #[tool_op(description = "Ask for a one-shot use of a kind and have it placed in this frame, for a client that reaches the provider itself (egress for a model call). The placement is claimed at once. It takes an offer of the lowest tier that takes it (Rank, 0 first); within a tier the preferred offer, else the one with the most free slots, even when every offer is full: slots order the choice and the provider refuses what it can't run. Refused, saying why, only when no admitted, ready offer takes it apart from its slots. Returns where it went.", returns = Placement, example = crate::examples::pick)]
    Pick { spec: Spec },
    #[tool_op(description = "Cancel a request: a queued one ends at once, a placed one is stopping until its provider reports its end. Whom the request row's policy admits; the account it is for always.", example = crate::examples::cancel)]
    Cancel { request: u64 },
    #[tool_op(description = "As the provider of the offer a request is assigned to, claim it at that attempt.", example = crate::examples::claim)]
    Claim { request: u64, attempt: u32 },
    #[tool_op(description = "As the provider of the offer a request is assigned to, give it back saying why: it is placed again, never on that offer.", example = crate::examples::decline)]
    Decline {
        request: u64,
        attempt: u32,
        why: String,
    },
    #[tool_op(description = "As the provider of the offer a request was placed on, report your count of the meters the kind says the provider reports or checks, and any evidence as a blob. Report as often as you like, each replacing your counts before; the report that carries an outcome ends the assignment and is the last.", example = crate::examples::report)]
    Report {
        request: u64,
        attempt: u32,
        outcome: Option<Outcome>,
        readings: Vec<(String, u64)>,
        evidence: Option<BlobId>,
    },
    #[tool_op(description = "As the program a request came through, report the chain's count (blocks, bytes) of the meters the kind says the chain reports or checks. Report as often as you like, each replacing your counts before; the report that carries an outcome ends the assignment and is the last.", example = crate::examples::count)]
    Count {
        request: u64,
        attempt: u32,
        outcome: Option<Outcome>,
        readings: Vec<(String, u64)>,
    },
    #[tool_op(description = "As the program a request came through, say its provider never answered: the assignment and its offer are missed, the offer is passed over until it beats, and the request is placed again or parked lost by its on_loss.", example = crate::examples::missed)]
    Missed { request: u64, attempt: u32 },
    #[tool_op(description = "As the account a request is for, give your count of the meters the kind says you report or check, replacing any count you gave before: the use is confirmed, or disputed where a checked meter's two counts differ past the kind's tolerance.", example = crate::examples::confirm)]
    Confirm {
        request: u64,
        attempt: u32,
        readings: Vec<(String, u64)>,
    },
    #[tool_op(description = "Check whether an offer went silent past its kind's lapse: its assignments are lost and placed again by each request's on_loss. resources books this itself; anyone may send it.", example = crate::examples::lapse)]
    Lapse { offer: OfferId },
    #[tool_op(description = "Check whether an assignment went unclaimed past its kind's lapse: its offer is missed and the request is placed again. resources books this itself; anyone may send it.", example = crate::examples::unclaimed)]
    Unclaimed { request: u64, attempt: u32 },
    #[tool_op(description = "Take the next step of a walk of a kind's queue: examine up to the kind's `walk` queued requests in the policy's order, from where the last step stopped, place each one a free admitted offer takes, and book the next step for the next block only when it examined that many with free slots left (a walk out of free slots or at the queue's end ends). resources books it for the next block whenever capacity frees or appears, a policy takes effect or a quota window ends; anyone may send it, and it acts only on what the chain shows.", example = crate::examples::place)]
    Place { kind: String },
    #[tool_op(description = "Rank a provider of a kind in a tier: a placer reading the kind gives a use to a free provider in the lowest tier that takes it before any in a higher one, then the one free longest. 0, every provider's tier until ranked, clears the rank. The kind's owner, or whom the kind row's ownership policy lists.", example = crate::examples::rank)]
    Rank {
        kind: String,
        provider: AccountNumber,
        tier: u32,
    },
    #[tool_op(description = "As a provider, record a use of a kind you started yourself on your offer `name`, for the account `by` that reached you directly, as you attest it: it is kept as a request of `by` placed on that offer and claimed in this frame, its reason saying the provider took it, whatever the offer's free slots, and your Report with an outcome ends it. The offer is yours, of the spec's kind, and the kind admits you. Returns where it went.", returns = Placement, example = crate::examples::took)]
    Took {
        name: String,
        by: AccountNumber,
        spec: Spec,
    },
    #[tool_op(description = "As the provider of the offer a request was placed on, describe that run at that attempt with a blob of your own (what runs, from what, where), replacing any description before. `Card` reads it.", example = crate::examples::describe)]
    Describe {
        request: u64,
        attempt: u32,
        card: BlobId,
    },
    #[tool_op(description = "Keep a kind's beats, or stop keeping them (none): from then on each offer of the kind keeps a beat whenever `every` blocks have passed since the last it kept, its readings and the block's time with it, and each beat of the kind lets go of up to 2 of the kind's kept beats older than `span` blocks, whichever offer kept them. With none, nothing new is kept and each beat of the kind lets go of up to 2 of what was kept. `Beats` reads them. The kind's owner, or whom the kind row's ownership policy lists.", example = crate::examples::keep_beats)]
    KeepBeats {
        kind: String,
        keeping: Option<Keeping>,
    },
    #[tool_op(description = "Open a kind to every provider, or close it again (open false): while it is open every offer of the kind takes work, its provider admitted or not, and Admit and Evict change only the admitted list, which placement reads again once it is closed. Closing it books a Lapse at the next block of each offer whose provider isn't admitted, which loses what it holds. The kind's owner, or whom the kind row's ownership policy lists.", example = crate::examples::set_open)]
    SetOpen { kind: String, open: bool },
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
#[ask(Resources)]
pub enum Query {
    #[ask(Reply::Kind(Option<KindRow>))]
    #[tool_query(description = "A kind: its owner, meters, slot, lapse and notary kind.", example = crate::examples::kind)]
    Kind { name: String },
    #[ask(Reply::Kinds(PageResponse<KindRow>))]
    #[tool_query(description = "Every kind, by name.", example = crate::examples::kinds)]
    Kinds { page: PageRequest },
    #[ask(Reply::Policy(Option<Policy>))]
    #[tool_query(description = "A kind's policy: classes, groups, quotas, fair share and tolerance.", example = crate::examples::policy)]
    Policy { kind: String },
    #[ask(Reply::Admitted(PageResponse<AdmittedRow>))]
    #[tool_query(description = "A kind's admitted providers, each with who admitted it and when.", example = crate::examples::admitted)]
    Admitted { kind: String, page: PageRequest },
    #[ask(Reply::Offer(Option<OfferView>))]
    #[tool_query(description = "An offer: what it declares, its state, what it holds, its last beat and whether its kind admits its provider.", example = crate::examples::offer_query)]
    Offer { offer: OfferId },
    #[ask(Reply::Offers(PageResponse<OfferView>))]
    #[tool_query(description = "A kind's offers, by provider and name.", example = crate::examples::offers)]
    Offers { kind: String, page: PageRequest },
    #[ask(Reply::Request(Option<RequestView>))]
    #[tool_query(description = "A request as it was asked, its attempt and its state.", example = crate::examples::request_query)]
    Request { id: u64 },
    #[ask(Reply::Requests(PageResponse<RequestView>))]
    #[tool_query(description = "A kind's queued requests, by class, group and id.", example = crate::examples::queued)]
    Queued { kind: String, page: PageRequest },
    #[ask(Reply::Assignment(Option<Assignment>))]
    #[tool_query(description = "A request's assignment at one attempt: the offer, the notary, when, why and its state.", example = crate::examples::assignment)]
    Assignment { request: u64, attempt: u32 },
    #[ask(Reply::Assignments(PageResponse<Assignment>))]
    #[tool_query(description = "The assignments an offer holds now.", example = crate::examples::holds)]
    Holds { offer: OfferId, page: PageRequest },
    #[ask(Reply::Usage(Option<Usage>))]
    #[tool_query(description = "What one assignment used: the provider's count, the requester's, the chain's, any evidence, and what it rests on.", example = crate::examples::usage)]
    Usage { request: u64, attempt: u32 },
    #[ask(Reply::Ledger(PageResponse<LedgerRow>))]
    #[tool_query(description = "A group's use of a kind, per meter and window: what fair share and quotas read.", example = crate::examples::ledger)]
    Ledger {
        kind: String,
        group: String,
        page: PageRequest,
    },
    #[ask(Reply::Record(Option<Record>))]
    #[tool_query(description = "An offer's running counts: assigned, claimed, declined, missed, lost, ended and disputed.", example = crate::examples::record)]
    Record { offer: OfferId },
    #[ask(Reply::Why(Option<WhyView>))]
    #[tool_query(description = "Why a request is where it is: its newest assignment and the reason it was chosen, or what holds it queued.", example = crate::examples::why)]
    Why { request: u64 },
    #[ask(Reply::PassedOver(PageResponse<PassedOverRow>))]
    #[tool_query(description = "Each offer of a request's kind that would not take it now, and why.", example = crate::examples::passed_over)]
    PassedOver { request: u64, page: PageRequest },
    #[ask(Reply::InForce(Option<InForce>))]
    #[tool_query(description = "A kind as another placer reads it at this height: its row, the policy in force (one set in this block rules from the next) and the height it has ruled since, which a share window with no length counts from.", example = crate::examples::in_force)]
    InForce { kind: String },
    #[ask(Reply::Admission(Option<Admission>))]
    #[tool_query(description = "Whether a kind admits one provider: its admitted row (in an open kind, for a provider with none, who opened the kind and when) and the tier its owner ranked it in (0 unless ranked), or none.", example = crate::examples::admission)]
    Admission {
        kind: String,
        provider: AccountNumber,
    },
    #[ask(Reply::Tagged(Option<OfferView>))]
    #[tool_query(description = "The offer a tag names. Each offer's tag is 4 characters taken from its provider and name, and a client routes a provider's names by it (`<label>-<tag>-<seq>`).", example = crate::examples::tagged)]
    Tagged { tag: String },
    #[ask(Reply::Runs(PageResponse<Run>))]
    #[tool_query(description = "An offer's runs, newest first: each assignment it took, who asked, how many slots it takes, and the block it ended at once it has.", example = crate::examples::runs)]
    Runs { offer: OfferId, page: PageRequest },
    #[ask(Reply::Card(Option<BlobId>))]
    #[tool_query(description = "A run's description at one attempt, as its provider gave it with `Describe`: the blob, or none.", example = crate::examples::card)]
    Card { request: u64, attempt: u32 },
    #[ask(Reply::Beats(Vec<Logged>))]
    #[tool_query(description = "An offer's kept beats from block `from` up to `to`, as at most `points` of them (1 to 512): the span cut into `points` stretches, each from `from + (to - from) * i / points`, the first beat kept in each, a stretch with none left out.", example = crate::examples::beats)]
    Beats {
        offer: OfferId,
        from: u64,
        to: u64,
        points: u64,
    },
    #[ask(Reply::Choice(Choice))]
    #[tool_query(description = "What Pick would do now for a spec asked by account `by`, writing nothing: the offer it would take and the rule that chose it, or what keeps every offer from taking it. It runs Pick's own choice, so a reader's next placement and the placement itself agree within a block.", example = crate::examples::choice)]
    Choice { spec: Spec, by: AccountNumber },
    #[ask(Reply::Open(Option<OpenRow>))]
    #[tool_query(description = "Whether a kind is open to every provider: who opened it and when, or none.", example = crate::examples::open)]
    Open { kind: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Kind(Option<KindRow>),
    Kinds(PageResponse<KindRow>),
    Policy(Option<Policy>),
    Admitted(PageResponse<AdmittedRow>),
    Offer(Option<OfferView>),
    Offers(PageResponse<OfferView>),
    Request(Option<RequestView>),
    Requests(PageResponse<RequestView>),
    Assignment(Option<Assignment>),
    Assignments(PageResponse<Assignment>),
    Usage(Option<Usage>),
    Ledger(PageResponse<LedgerRow>),
    Record(Option<Record>),
    Why(Option<WhyView>),
    PassedOver(PageResponse<PassedOverRow>),
    InForce(Option<InForce>),
    Admission(Option<Admission>),
    Tagged(Option<OfferView>),
    Runs(PageResponse<Run>),
    Card(Option<BlobId>),
    Beats(Vec<Logged>),
    Choice(Choice),
    Open(Option<OpenRow>),
}

const CROCKFORD: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

pub fn tag_of(provider: AccountNumber, name: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(provider.to_be_bytes());
    hasher.update(name.as_bytes());
    let digest = hasher.finalize();
    let bits =
        (u32::from(digest[0]) << 12) | (u32::from(digest[1]) << 4) | (u32::from(digest[2]) >> 4);
    (0..4)
        .rev()
        .map(|place| char::from(CROCKFORD[((bits >> (place * 5)) & 31) as usize]))
        .collect()
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let kind = |name: &str| field("kind", Value::text(name));
    let request = |id: &u64| field("request", Value::count(*id));
    let (title, fields) = match op {
        Op::RegisterKind { name, spec } => (
            format!("Register kind {name}"),
            vec![field("walk", Value::count(spec.walk))],
        ),
        Op::SetPolicy { kind: name, policy } => (
            format!("Set the policy of {name}"),
            vec![
                field("classes", Value::count(policy.classes.len() as u64)),
                field("groups", Value::count(policy.groups.len() as u64)),
            ],
        ),
        Op::Admit {
            kind: name,
            provider,
        } => (
            format!("Admit account {provider} to {name}"),
            vec![kind(name)],
        ),
        Op::Evict {
            kind: name,
            provider,
        } => (
            format!("Evict account {provider} from {name}"),
            vec![kind(name)],
        ),
        Op::Offer { offer } => (
            format!("Offer {} of {}", offer.name, offer.kind),
            vec![field("slots", Value::count(offer.capacity))],
        ),
        Op::Withdraw { name } => (format!("Withdraw offer {name}"), Vec::new()),
        Op::Beat { name, free, .. } => (
            format!("Offer {name} beats"),
            vec![field("free", Value::count(*free))],
        ),
        Op::Request { spec } => (
            format!("Request {}", spec.kind),
            vec![field("units", Value::count(spec.needs.units))],
        ),
        Op::Pick { spec } => (
            format!("Pick {} now", spec.kind),
            vec![field("units", Value::count(spec.needs.units))],
        ),
        Op::Cancel { request: id } => (format!("Cancel request {id}"), vec![request(id)]),
        Op::Claim { request: id, .. } => (format!("Claim request {id}"), vec![request(id)]),
        Op::Decline {
            request: id, why, ..
        } => (
            format!("Decline request {id}"),
            vec![request(id), field("why", Value::text(why))],
        ),
        Op::Report {
            request: id,
            outcome,
            ..
        } => (
            match outcome {
                Some(outcome) => format!("Report request {id} {outcome:?}"),
                None => format!("Report request {id}'s counts"),
            },
            vec![request(id)],
        ),
        Op::Count {
            request: id,
            outcome,
            ..
        } => (
            match outcome {
                Some(outcome) => format!("Count request {id} {outcome:?}"),
                None => format!("Count request {id}'s use"),
            },
            vec![request(id)],
        ),
        Op::Missed { request: id, .. } => (
            format!("Say request {id}'s provider never answered"),
            vec![request(id)],
        ),
        Op::Confirm { request: id, .. } => {
            (format!("Confirm request {id}'s use"), vec![request(id)])
        }
        Op::Lapse { offer } => (
            format!("Check offer {} of {}", offer.name, offer.provider),
            Vec::new(),
        ),
        Op::Unclaimed { request: id, .. } => {
            (format!("Check request {id} was claimed"), vec![request(id)])
        }
        Op::Place { kind: name } => (format!("Walk the queue of {name}"), vec![kind(name)]),
        Op::Rank {
            kind: name,
            provider,
            tier,
        } => (
            format!("Rank account {provider} of {name} in tier {tier}"),
            vec![kind(name)],
        ),
        Op::Took { name, by, spec } => (
            format!("Record {name}'s run for account {by}"),
            vec![field("units", Value::count(spec.needs.units))],
        ),
        Op::Describe { request: id, .. } => {
            (format!("Describe request {id}'s run"), vec![request(id)])
        }
        Op::KeepBeats {
            kind: name,
            keeping,
        } => (
            match keeping {
                Some(keeping) => format!(
                    "Keep {name}'s beats every {} blocks for {} blocks",
                    keeping.every, keeping.span
                ),
                None => format!("Stop keeping {name}'s beats"),
            },
            vec![kind(name)],
        ),
        Op::SetOpen { kind: name, open } => (
            match open {
                true => format!("Open {name} to every provider"),
                false => format!("Close {name} to providers it hasn't admitted"),
            },
            vec![kind(name)],
        ),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[cfg(test)]
mod tests {
    use ::program::tools::Described;

    use crate::{Op, Query, Reply};

    #[test]
    fn op_variants_only_append() {
        assert_eq!(
            describe::variants::<Op>(),
            [
                "RegisterKind",
                "SetPolicy",
                "Admit",
                "Evict",
                "Offer",
                "Withdraw",
                "Beat",
                "Request",
                "Pick",
                "Cancel",
                "Claim",
                "Decline",
                "Report",
                "Count",
                "Missed",
                "Confirm",
                "Lapse",
                "Unclaimed",
                "Place",
                "Rank",
                "Took",
                "Describe",
                "KeepBeats",
                "SetOpen"
            ]
        );
    }

    #[test]
    fn query_and_reply_variants_only_append() {
        assert_eq!(
            describe::variants::<Query>(),
            [
                "Kind",
                "Kinds",
                "Policy",
                "Admitted",
                "Offer",
                "Offers",
                "Request",
                "Queued",
                "Assignment",
                "Holds",
                "Usage",
                "Ledger",
                "Record",
                "Why",
                "PassedOver",
                "InForce",
                "Admission",
                "Tagged",
                "Runs",
                "Card",
                "Beats",
                "Choice",
                "Open"
            ]
        );
        assert_eq!(
            describe::variants::<Reply>(),
            [
                "Kind",
                "Kinds",
                "Policy",
                "Admitted",
                "Offer",
                "Offers",
                "Request",
                "Requests",
                "Assignment",
                "Assignments",
                "Usage",
                "Ledger",
                "Record",
                "Why",
                "PassedOver",
                "InForce",
                "Admission",
                "Tagged",
                "Runs",
                "Card",
                "Beats",
                "Choice",
                "Open"
            ]
        );
    }

    #[test]
    fn every_op_and_query_has_a_description_and_an_example() {
        let tools = Op::tools().into_iter().chain(Query::tools());
        for tool in tools {
            assert!(
                !tool.description.is_empty(),
                "{} has no description",
                tool.variant
            );
            assert!(tool.example.is_some(), "{} has no example", tool.variant);
        }
        for tool in Query::tools() {
            assert!(!tool.reply.is_empty(), "{} names no reply", tool.variant);
        }
    }
}
