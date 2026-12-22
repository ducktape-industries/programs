//! The `attribution` program, which fills the notifications role: which accounts each program's
//! objects relate to and how strongly each is told, every change to those relations, each
//! account's notices, and the program each change is handed to.
mod examples;
mod program;
mod reader;
mod rules;
mod state;
#[cfg(test)]
mod tests;

pub use ::program::{AccountNumber, Cause, ProgramId};
pub use notifications_contract::{
    Actor, Change, Kind, Noted, Notice, Object, Reason, Relation, Relations, Report, Source,
    Strength, Transfer,
};
pub use program::Attribution;
pub use store::{PageRequest, PageResponse};

pub mod tables {
    pub use crate::state::TO;
    pub use notifications_contract::tables::{CHANGES, LIVE_NOTICES, NOTICES, RECEIVED, SEQ};
}

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/attribution";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Update {
    pub object: Object,
    pub revision: u64,
    pub actor: Actor,
    pub relations: Vec<Relation>,
    pub transfers: Vec<Transfer>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Notifications: how anyone on the network learns that something concerns them. Read an account's notices here, or see whom an object relates to; a program reports here so the people it concerns get told. The network's record of whom each program's objects concern, filling the notifications role: a program reports, for one of its objects, every account it relates to (a mention, an author, an owner, an assignee, a credit, a result, a report, or a reason of the program's own) and how strongly each is told (ring, alert, present or quiet). Every change to those relations is numbered; one that carries a strength joins its account's notices, which a reader follows from the number it read last (Notices) or starts from the ones standing now (LiveNotices); each account records how far it has received them (Received), a number that only moves forward; and each change is handed to the program a scripted recipient's script calls, once it has registered."
)]
pub enum Op {
    #[tool_op(description = "From a program, about one of its objects (a kind and an id, each named and with no /): replace the accounts it relates to, at a revision later than the last one reported, each account once per reason, with any transfers that match a withdrawal and an addition. Each account added or withdrawn is recorded as a change (a new detail alone records none), and each change is handed to the registered program a recipient's script calls when that recipient is an active program account. Its relations name no strength: an addition another than its recipient made joins the recipient's notices as quiet. Report names each relation's strength.", example = crate::examples::attribute)]
    Attribute(Update),
    #[tool_op(description = "Attribute several of the sending program's objects in one op, each as Attribute does, in order; one refused refuses them all.", example = crate::examples::attribute_batch)]
    AttributeBatch { updates: Vec<Update> },
    #[tool_op(description = "From a program: be handed each change about an account whose script calls it, as deliver followed by the borsh of the Change; registering again replaces deliver.", example = crate::examples::register)]
    Register { deliver: Vec<u8> },
    #[tool_op(description = "Rewrite the program ids attribution stores by the programs role's Renames at height, over one table's rows from first to last (null: from the first, or to the last), a call each: Objects (each [program, kind, id]) moves a renamed program's objects to its new id, an object reported there since staying; Of (each [program, kind, id, seq]) moves the index of those objects' changes, so ChangesOf under the new id lists them, while each change keeps the ids it was recorded with; Registered (each a program id) moves a renamed program's registration, one made under the new id since staying. Anyone: it reads the renames from the programs role, never from its sender, so running it again changes nothing.", example = crate::examples::migrate)]
    Migrate { height: u64, rows: Rows },
    #[tool_op(description = "Index the relations reported before attribution kept them by the account that holds them, limit objects after the last this walk reached, so LiveTo lists them too. Returns whether the walk is done. Anyone; running it again after the end changes nothing.", returns = bool, example = crate::examples::index)]
    Index { limit: u64 },
    #[tool_op(description = "From a program, about one of its objects (a kind and an id, each named and with no /): replace the accounts it relates to, at a revision later than the last one reported, each account once per reason and each with the strength it is told at (ring: stands until withdrawn; alert: a banner or a push; present: only for a reader following as it happens; quiet: listed only), or none for a relation that is no notice. Each account added or withdrawn is recorded as a change and handed on as Attribute does. An addition that names a strength, made by another than its recipient, joins that account's notices; the withdrawal of one that joined them joins them too, whoever withdraws it. A strength is fixed when its relation is added: a new strength alone records no change.", example = crate::examples::report)]
    Report(Report),
    #[tool_op(description = "Report several of the sending program's objects in one op, each as Report does, in order; one refused refuses them all.", example = crate::examples::report_batch)]
    ReportBatch { reports: Vec<Report> },
    #[tool_op(description = "Index the changes recorded before attribution kept notices, limit changes after the last this walk reached: an addition another than its recipient made joins the recipient's notices as quiet, and stands among them while its relation stands; every withdrawal joins them as quiet. Returns whether the walk is done. Anyone; running it again after the end changes nothing.", returns = bool, example = crate::examples::index_notices)]
    IndexNotices { limit: u64 },
    #[tool_op(description = "From an account, as itself: it has received its notices through change number `through` (a device showed them). Moves the account's received number forward; one at or below it changes nothing, and one past the newest change is refused. A sender of notices follows it and sends none at or below it, so what one device received goes to no other.", example = crate::examples::received_through)]
    Received { through: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Rows {
    Objects {
        first: Option<(ProgramId, String, String)>,
        last: Option<(ProgramId, String, String)>,
    },
    Of {
        first: Option<(ProgramId, String, String, u64)>,
        last: Option<(ProgramId, String, String, u64)>,
    },
    Registered {
        first: Option<ProgramId>,
        last: Option<ProgramId>,
    },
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
#[ask(Attribution)]
pub enum Query {
    #[ask(Reply::Relations(Option<Relations>))]
    #[reads(state::OBJECTS)]
    #[tool_query(description = "The accounts a program's object relates to at its latest revision, each with its reason and detail; null for an object never reported.", example = crate::examples::relations)]
    Relations { source: Source },
    #[ask(Reply::Changes(PageResponse<Change>))]
    #[reads(state::CHANGES)]
    #[tool_query(description = "A page of every change to relations, oldest first: each with its object, revision, recipient, reason, kind (added, withdrawn, transferred in or out), actor, cause and height.", example = crate::examples::changes)]
    Changes { page: PageRequest },
    #[ask(Reply::Changes(PageResponse<Change>))]
    #[reads(state::TO, state::CHANGES)]
    #[tool_query(description = "A page of the changes about one account, oldest first: what an account's inbox reads.", example = crate::examples::changes_to)]
    ChangesTo {
        recipient: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Changes(PageResponse<Change>))]
    #[reads(state::OF, state::CHANGES)]
    #[tool_query(description = "A page of the changes to one program's object, oldest first.", example = crate::examples::changes_of)]
    ChangesOf { source: Source, page: PageRequest },
    #[ask(Reply::Registered(Vec<ProgramId>))]
    #[reads(state::REGISTERED)]
    #[tool_query(description = "The programs registered to be handed changes.", example = crate::examples::registered)]
    Registered,
    #[ask(Reply::Change(Option<Change>))]
    #[reads(state::CHANGES)]
    #[tool_query(description = "One change by its number; null for none.", example = crate::examples::change)]
    Change { seq: u64 },
    #[ask(Reply::Changes(PageResponse<Change>))]
    #[reads(state::LIVE, state::CHANGES)]
    #[tool_query(description = "A page of the relations one account holds now, newest first, each as the change that added it: one withdrawn or transferred out since is gone. Where a device that never read ChangesTo starts.", example = crate::examples::live_to)]
    LiveTo {
        recipient: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Changes(PageResponse<Change>))]
    #[reads(state::TO, state::CHANGES)]
    #[tool_query(description = "A page of the changes about one account after change `after`, oldest first, withdrawals included: where a device that read them up to `after` catches up. A page's cursor resumes it.", example = crate::examples::changes_to_after)]
    ChangesToAfter {
        recipient: AccountNumber,
        after: u64,
        page: PageRequest,
    },
    #[ask(Reply::Notices(PageResponse<Notice>))]
    #[reads(tables::NOTICES, state::CHANGES)]
    #[tool_query(description = "A page of one account's notices after change `after`, oldest first, each the change with the strength it is told at, withdrawals included: where a reader that read them up to `after` goes on. A page's cursor resumes it. Answered to a key identity says acts as the account or reads as it, to the account's own program and to the chain; refused to anyone else.", example = crate::examples::notices)]
    Notices {
        recipient: AccountNumber,
        after: u64,
        page: PageRequest,
    },
    #[ask(Reply::Notices(PageResponse<Notice>))]
    #[reads(tables::LIVE_NOTICES, tables::NOTICES, state::CHANGES)]
    #[tool_query(description = "A page of the notices one account holds now, newest first, each as the change that added it with its strength: one withdrawn since is gone. Where a reader that never read Notices starts. Answered as Notices is.", example = crate::examples::live_notices)]
    LiveNotices {
        recipient: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Notice(Option<Notice>))]
    #[reads(tables::NOTICES, state::CHANGES)]
    #[tool_query(description = "One notice by its change's number; null for no such change and for a change that is no notice. Answered to its recipient as Notices is, and to the program whose object it is about.", example = crate::examples::notice)]
    Notice { seq: u64 },
    #[ask(Reply::Head(u64))]
    #[reads(state::SEQ)]
    #[tool_query(description = "The number of the newest change recorded, 0 for none: a reader that starts following an account's notices reads what stands now (LiveNotices) and goes on with Notices after this number, so it reads none of the account's past.", example = crate::examples::head)]
    Head,
    #[ask(Reply::Received(Option<u64>))]
    #[reads(tables::RECEIVED)]
    #[tool_query(description = "The change number through which one account has received its notices; null for one that never recorded any. Answered as Notices is.", example = crate::examples::received)]
    Received { account: AccountNumber },
    #[ask(Reply::Standing(Vec<u64>))]
    #[reads(tables::LIVE_NOTICES)]
    #[tool_query(description = "Which of the given notice numbers of one account still stand, in the order asked: each whose relation no later change withdrew or transferred out. A reader catching up on Notices raises only these, so a notice taken back while it was away never rings. Answered as Notices is.", example = crate::examples::standing)]
    Standing {
        recipient: AccountNumber,
        seqs: Vec<u64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Relations(Option<Relations>),
    Changes(PageResponse<Change>),
    Registered(Vec<ProgramId>),
    Change(Option<Change>),
    Notices(PageResponse<Notice>),
    Notice(Option<Notice>),
    Head(u64),
    Received(Option<u64>),
    Standing(Vec<u64>),
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let object_of = |object: &Object| {
        field(
            "object",
            Value::text(format!("{}/{}", object.kind(), object.id())),
        )
    };
    let accounts = |recipients: Vec<AccountNumber>| {
        field(
            "recipients",
            Value::List(recipients.into_iter().map(Value::Account).collect()),
        )
    };
    let attributed = |update: &Update| {
        accounts(
            update
                .relations
                .iter()
                .map(|relation| relation.recipient)
                .collect(),
        )
    };
    let reported = |report: &Report| {
        accounts(
            report
                .relations
                .iter()
                .map(|relation| relation.recipient)
                .collect(),
        )
    };
    let (title, fields) = match op {
        Op::Attribute(update) => (
            format!("Attribute revision {}", update.revision),
            vec![object_of(&update.object), attributed(update)],
        ),
        Op::AttributeBatch { updates } => (
            format!("Attribute {} objects", updates.len()),
            updates
                .iter()
                .map(|update| object_of(&update.object))
                .collect(),
        ),
        Op::Register { .. } => (
            "Register to be handed changes about the accounts whose script calls this program"
                .to_owned(),
            Vec::new(),
        ),
        Op::Migrate { height, rows } => {
            let (table, first, last) = match rows {
                Rows::Objects { first, last } => {
                    let at = |(program, kind, id): &(ProgramId, String, String)| {
                        format!("{program}/{kind}/{id}")
                    };
                    ("objects", first.as_ref().map(at), last.as_ref().map(at))
                }
                Rows::Of { first, last } => {
                    let at = |(program, kind, id, seq): &(ProgramId, String, String, u64)| {
                        format!("{program}/{kind}/{id} change {seq}")
                    };
                    (
                        "changes by object",
                        first.as_ref().map(at),
                        last.as_ref().map(at),
                    )
                }
                Rows::Registered { first, last } => {
                    ("registered programs", first.clone(), last.clone())
                }
            };
            let bound = |bound: Option<String>, open: &str| {
                Value::text(bound.unwrap_or_else(|| open.to_owned()))
            };
            (
                format!("Migrate · {table}"),
                vec![
                    field("height", Value::text(height.to_string())),
                    field("first", bound(first, "the first")),
                    field("last", bound(last, "the last")),
                ],
            )
        }
        Op::Index { limit } => (
            format!("Index the relations each account holds · {limit} objects"),
            Vec::new(),
        ),
        Op::Report(report) => (
            format!("Report revision {}", report.revision),
            vec![object_of(&report.object), reported(report)],
        ),
        Op::ReportBatch { reports } => (
            format!("Report {} objects", reports.len()),
            reports
                .iter()
                .map(|report| object_of(&report.object))
                .collect(),
        ),
        Op::IndexNotices { limit } => (
            format!("Index the notices each account holds · {limit} changes"),
            Vec::new(),
        ),
        Op::Received { through } => (
            format!("Received my notices through change {through}"),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Attribute",
            "AttributeBatch",
            "Register",
            "Migrate",
            "Index",
            "Report",
            "ReportBatch",
            "IndexNotices",
            "Received"
        ]
    );
}

#[test]
fn rows_variants_only_append() {
    assert_eq!(
        describe::variants::<Rows>(),
        ["Objects", "Of", "Registered"]
    );
}
