//! A working value of each identity op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use ::program::Scheme;

use crate::{
    Being, Consent, Crossing, DeviceKind, Holder, HomeCard, NamedOp, Op, Ownership, PageRequest,
    Party, Query, Reference, ResourceAddress, Rights, Script, SentAt, Sort, WholeOp,
};

fn key() -> Vec<u8> {
    b"an-example-public-key-32-bytes!!".to_vec()
}

pub(crate) fn create() -> Op {
    Op::Create {
        name: "Ada".into(),
        scheme: Scheme::Ed25519,
    }
}

pub(crate) fn create_agent() -> Op {
    Op::CreateAgent {
        name: "scout".into(),
    }
}

pub(crate) fn add_key() -> Op {
    let consent = Consent {
        key: key(),
        account: 21,
        expires_at: u64::MAX,
        proof: vec![0; 64],
    };
    Op::AddKey {
        scheme: Scheme::Ed25519,
        label: Some("laptop".into()),
        consent,
    }
}

pub(crate) fn add_guard() -> Op {
    let consent = Consent {
        key: key(),
        account: 21,
        expires_at: u64::MAX,
        proof: vec![0; 64],
    };
    Op::AddGuard {
        scheme: Scheme::MlDsa65,
        label: Some("Mina's iPhone".into()),
        consent,
        beside: Vec::new(),
    }
}

pub(crate) fn set_guards() -> Op {
    Op::SetGuards {
        keys: vec![key()],
        guards: true,
    }
}

pub(crate) fn guards() -> Query {
    Query::Guards {
        account: 21,
        page: PageRequest::first(20),
    }
}

pub(crate) fn may_count() -> Query {
    Query::MayCount {
        account: 21,
        key: key(),
    }
}

pub(crate) fn invite() -> Op {
    Op::Invite { key: key() }
}

pub(crate) fn invite_node() -> Op {
    Op::InviteNode {
        key: None,
        owner: None,
    }
}

pub(crate) fn withdraw_invite() -> Op {
    Op::WithdrawInvite { key: key() }
}

pub(crate) fn create_invited() -> Op {
    Op::CreateInvited {
        name: "Ada".into(),
        scheme: Scheme::Ed25519,
        invite: key(),
        proof: vec![0; 64],
    }
}

pub(crate) fn add_key_invited() -> Op {
    let Op::AddKey {
        scheme,
        label,
        consent,
    } = add_key()
    else {
        unreachable!("add_key is an AddKey")
    };
    Op::AddKeyInvited {
        scheme,
        label,
        consent,
        invite: key(),
        proof: vec![0; 64],
    }
}

pub(crate) fn ask_to_join() -> Op {
    Op::AskToJoin {
        scheme: Scheme::Ed25519,
        hello: vec![0; 33],
    }
}

pub(crate) fn stop_asking() -> Op {
    Op::StopAsking { request: 7 }
}

pub(crate) fn answer_asking() -> Op {
    Op::AnswerAsking {
        request: 7,
        hello: vec![0; 33],
        sealed: vec![0; 132],
    }
}

pub(crate) fn asking() -> Query {
    Query::Asking { place: 7 }
}

pub(crate) fn asking_answers() -> Query {
    Query::AskingAnswers {
        request: 7,
        from: 0,
        limit: 20,
    }
}

pub(crate) fn faces() -> Query {
    Query::Faces {
        accounts: vec![18, 21],
    }
}

pub(crate) fn named() -> Query {
    Query::Named {
        starts: "gra".into(),
        programs: false,
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn run_by() -> Query {
    Query::RunBy {
        program: "ducktape-industries/harness".into(),
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn among() -> Query {
    Query::Among {
        sort: Sort::Agent,
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn count() -> Query {
    Query::Count { sort: Sort::Person }
}

pub(crate) fn invite_of() -> Query {
    Query::Invite { key: key() }
}

pub(crate) fn invites() -> Query {
    Query::Invites {
        maker: 21,
        page: PageRequest::first(20),
    }
}

pub(crate) fn remove_key() -> Op {
    Op::RemoveKey {
        account: 21,
        key: key(),
    }
}

pub(crate) fn set_name() -> Op {
    Op::SetName {
        account: 21,
        name: "tech".into(),
    }
}

pub(crate) fn set_profile() -> Op {
    Op::SetProfile {
        account: 21,
        avatar: None,
        bio: Some("The resident engineer.".into()),
    }
}

pub(crate) fn set_look() -> Op {
    Op::SetLook {
        account: 21,
        look: crate::Look::Asleep,
        picture: Some(abi::BlobId::Sha256([7; 32])),
    }
}

pub(crate) fn set_avatar() -> Op {
    Op::SetAvatar {
        account: 21,
        avatar: Some(abi::BlobId::Sha256([7; 32])),
    }
}

pub(crate) fn set_stand_ins() -> Op {
    let picture = |byte| abi::BlobId::Sha256([byte; 32]);
    let asleep = crate::Shown {
        look: crate::Look::Asleep,
        picture: picture(8),
    };
    let faces = vec![
        crate::StandIn {
            avatar: picture(7),
            looks: vec![asleep],
        },
        crate::StandIn {
            avatar: picture(9),
            looks: Vec::new(),
        },
    ];
    Op::SetStandIns { faces }
}

pub(crate) fn stand_ins() -> Query {
    Query::StandIns {
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn suspend() -> Op {
    Op::Suspend { account: 40 }
}

pub(crate) fn resume() -> Op {
    Op::Resume { account: 40 }
}

pub(crate) fn revoke() -> Op {
    Op::Revoke { account: 40 }
}

pub(crate) fn revoke_many() -> Op {
    Op::RevokeMany {
        accounts: vec![112, 113, 114],
    }
}

pub(crate) fn set_ownership() -> Op {
    Op::SetOwnership {
        account: 40,
        ownership: Ownership::Owner,
    }
}

pub(crate) fn answer_party() -> Op {
    Op::AnswerParty {
        account: 40,
        party: Party::Account(17),
        answered: true,
    }
}

pub(crate) fn narrow_to() -> Op {
    Op::NarrowTo {
        account: 40,
        party: Party::Account(17),
    }
}

pub(crate) fn set_bio() -> Op {
    Op::SetBio {
        account: 40,
        bio: Some("Answers questions about the pond".into()),
    }
}

pub(crate) fn set_script() -> Op {
    let script = Script {
        calls: "ducktape-industries/harness".into(),
        config: "/home/scout/md".into(),
    };
    Op::SetScript {
        account: 40,
        script: Some(script),
    }
}

pub(crate) fn of_key() -> Query {
    Query::OfKey { key: key() }
}

pub(crate) fn of_program() -> Query {
    Query::OfProgram {
        program: "ducktape-industries/chat".into(),
    }
}

pub(crate) fn profile() -> Query {
    Query::Profile { number: 21 }
}

pub(crate) fn profiles() -> Query {
    Query::Profiles {
        after: None,
        limit: u32::MAX,
    }
}

pub(crate) fn runs() -> Query {
    Query::Runs {
        program: "ducktape-industries/harness".into(),
        account: 21,
    }
}

pub(crate) fn get() -> Query {
    Query::Get { number: 21 }
}

pub(crate) fn generation() -> Query {
    Query::Generation { key: key() }
}

pub(crate) fn resolve() -> Query {
    Query::Resolve {
        references: vec![Reference::Account(21), Reference::Key(key())],
    }
}

pub(crate) fn list() -> Query {
    Query::List {
        page: PageRequest {
            after: None,
            limit: None,
        },
    }
}

pub(crate) fn answers() -> Query {
    Query::Answers { account: 40 }
}

pub(crate) fn hears() -> Query {
    Query::Hears {
        account: 40,
        from: 15,
    }
}

pub(crate) fn block() -> Op {
    Op::Block {
        account: 40,
        blocked: true,
    }
}

pub(crate) fn blocks() -> Query {
    Query::Blocks {
        pairs: vec![(21, 40), (40, 21)],
    }
}

pub(crate) fn blocked() -> Query {
    Query::Blocked {
        by: 21,
        page: PageRequest::first(20),
    }
}

pub(crate) fn operates() -> Query {
    Query::Operates { account: 21 }
}

pub(crate) fn operators() -> Query {
    Query::Operators {
        page: PageRequest::first(20),
    }
}

pub(crate) fn standings() -> Query {
    Query::Standings {
        accounts: vec![21, 40],
    }
}

pub(crate) fn narrowed() -> Query {
    Query::Narrowed {
        page: PageRequest {
            after: None,
            limit: None,
        },
    }
}

pub(crate) fn managed() -> Query {
    Query::Managed {
        by: 15,
        page: PageRequest {
            after: None,
            limit: None,
        },
    }
}

pub(crate) fn set_manager() -> Op {
    Op::SetManager {
        account: 40,
        manager: 15,
    }
}

pub(crate) fn set_status() -> Op {
    Op::SetStatus {
        account: 21,
        text: Some("Investigating profile status".into()),
    }
}

pub(crate) fn status() -> Query {
    Query::Status { account: 21 }
}

pub(crate) fn statuses() -> Query {
    Query::Statuses {
        page: PageRequest {
            after: None,
            limit: None,
        },
    }
}

pub(crate) fn removal_agreements() -> Query {
    Query::RemovalAgreements { account: 18 }
}

pub(crate) fn add_reader_key() -> Op {
    Op::AddReaderKey {
        account: 18,
        scheme: Scheme::Ed25519,
        key: key(),
        label: Some("push server".into()),
    }
}

pub(crate) fn reads_as() -> Query {
    Query::ReadsAs { key: key() }
}

pub(crate) fn reader_keys() -> Query {
    Query::ReaderKeys {
        account: 18,
        page: PageRequest {
            after: None,
            limit: None,
        },
    }
}

pub(crate) fn foreign() -> Op {
    Op::Foreign {
        link: 1,
        account: 18,
        name: "ada".into(),
    }
}

pub(crate) fn of_foreign() -> Query {
    Query::OfForeign {
        link: 1,
        account: 18,
    }
}

pub(crate) fn foreign_named() -> Query {
    Query::ForeignNamed {
        link: 1,
        name: "ada".into(),
        after: None,
        limit: 8,
    }
}

pub(crate) fn foreign_card() -> Op {
    Op::ForeignCard {
        link: 1,
        account: 18,
        card: HomeCard {
            name: "ada".into(),
            avatar: None,
            updated_at: 0,
            being: Being::Person,
        },
    }
}

pub(crate) fn crossed() -> Op {
    let Op::ForeignCard {
        link,
        account,
        card,
    } = foreign_card()
    else {
        unreachable!("foreign_card is a ForeignCard")
    };
    Op::Crossed {
        link,
        account,
        card: Crossing::from(card).into(),
        pictured: false,
    }
}

pub(crate) fn recrossed() -> Op {
    let Op::Crossed {
        link,
        account,
        card,
        pictured,
    } = crossed()
    else {
        unreachable!("crossed is a Crossed")
    };
    Op::Recrossed {
        link,
        account,
        card,
        pictured,
    }
}

pub(crate) fn crossing() -> Query {
    Query::Crossing { number: 18 }
}

pub(crate) fn node_account() -> Op {
    Op::NodeAccount {
        key: vec![0x35; 32],
        active: true,
    }
}

pub(crate) fn node_invited() -> Op {
    Op::NodeInvited {
        key: vec![0x35; 32],
        name: "shed".into(),
        invite: key(),
        proof: vec![0; 64],
    }
}

pub(crate) fn being() -> Query {
    Query::Being { number: 18 }
}

pub(crate) fn home_card() -> Query {
    Query::HomeCard { number: 18 }
}

pub(crate) fn publish_device_entry() -> Op {
    Op::PublishDeviceEntry {
        kind: DeviceKind::Person,
        program: "ducktape-industries/chat".into(),
        agreement_key: [0; 32],
        mls_signature_key: [0; 32],
        signature: Vec::new(),
    }
}

pub(crate) fn retire_device_entry() -> Op {
    Op::RetireDeviceEntry {
        program: "ducktape-industries/chat".into(),
    }
}

pub(crate) fn device() -> Query {
    Query::Device { key: key() }
}

pub(crate) fn devices() -> Query {
    Query::Devices {
        account: 21,
        page: PageRequest::first(20),
    }
}

pub(crate) fn device_entry() -> Query {
    Query::DeviceEntry {
        key: key(),
        program: "ducktape-industries/chat".into(),
    }
}

pub(crate) fn device_entries() -> Query {
    Query::DeviceEntries {
        account: 21,
        program: "ducktape-industries/chat".into(),
        page: PageRequest::first(20),
    }
}

pub(crate) fn first_account_of() -> Query {
    Query::FirstAccountOf { key: vec![7; 32] }
}

pub(crate) fn founder() -> Query {
    Query::Founder
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec!["21".into()]],
        page: PageRequest::first(20),
    })
}

pub(crate) fn found_device_group() -> Op {
    Op::FoundDeviceGroup {
        program: "ducktape-industries/chat".into(),
        generation: 0,
        chain: vec![],
    }
}

pub(crate) fn commit_device_group() -> Op {
    Op::CommitDeviceGroup {
        program: "ducktape-industries/chat".into(),
        commit: vec![0; 4],
        welcome: None,
        chain: vec![0; 48],
    }
}

pub(crate) fn publish_device_key_packages() -> Op {
    Op::PublishDeviceKeyPackages {
        program: "ducktape-industries/chat".into(),
        key_packages: vec![vec![0; 4]],
        last_resort: None,
    }
}

pub(crate) fn set_account_mls_key() -> Op {
    Op::SetAccountMlsKey {
        program: "ducktape-industries/chat".into(),
        generation: 0,
        epoch: 1,
        mls_signature_key: [0; 32],
        sealed: vec![0; 48],
    }
}

pub(crate) fn share_secret() -> Op {
    Op::ShareSecret {
        program: "ducktape-industries/chat".into(),
        name: [0; 32],
        generation: 0,
        epoch: 1,
        sealed: vec![0; 48],
    }
}

pub(crate) fn publish_recovery_key() -> Op {
    Op::PublishRecoveryKey {
        scheme: "hpke-x-wing-06".into(),
        sealing_key: vec![0; 4],
    }
}

pub(crate) fn seal_to_recovery_key() -> Op {
    Op::SealToRecoveryKey {
        key: key(),
        program: "ducktape-industries/chat".into(),
        generation: 0,
        epoch: 1,
        sealed: vec![0; 48],
    }
}

pub(crate) fn recovery_keys() -> Query {
    Query::RecoveryKeys {
        account: 21,
        page: PageRequest::first(20),
    }
}

pub(crate) fn recovery_keys_to_seal() -> Query {
    Query::RecoveryKeysToSeal {
        program: "ducktape-industries/chat".into(),
        account: 21,
        page: PageRequest::first(20),
    }
}

pub(crate) fn recovery_seals() -> Query {
    Query::RecoverySeals {
        key: key(),
        page: PageRequest::first(20),
    }
}

pub(crate) fn device_group() -> Query {
    Query::DeviceGroup {
        program: "ducktape-industries/chat".into(),
        account: 21,
    }
}

pub(crate) fn account_leaves() -> Query {
    Query::AccountLeaves {
        program: "ducktape-industries/chat".into(),
        accounts: vec![21],
        device: key(),
    }
}

pub(crate) fn device_group_commits() -> Query {
    Query::DeviceGroupCommits {
        program: "ducktape-industries/chat".into(),
        account: 21,
        generation: 0,
        from: 0,
        limit: 20,
    }
}

pub(crate) fn device_group_welcome() -> Query {
    Query::DeviceGroupWelcome {
        program: "ducktape-industries/chat".into(),
        account: 21,
        generation: 0,
        epoch: 0,
    }
}

pub(crate) fn device_key_packages() -> Query {
    Query::DeviceKeyPackages {
        program: "ducktape-industries/chat".into(),
        devices: vec![key()],
    }
}

pub(crate) fn device_group_chain() -> Query {
    Query::DeviceGroupChain {
        program: "ducktape-industries/chat".into(),
        account: 21,
        generation: 0,
        from: 0,
        limit: 20,
    }
}

pub(crate) fn shared_secret() -> Query {
    Query::SharedSecret {
        program: "ducktape-industries/chat".into(),
        account: 21,
        name: [0; 32],
    }
}

pub(crate) fn departed() -> Query {
    Query::Departed { account: 21 }
}

pub(crate) fn departures() -> Query {
    Query::Departures {
        accounts: vec![21, 15],
    }
}

pub(crate) fn acts() -> Query {
    Query::Acts {
        account: 21,
        key: key(),
    }
}

pub(crate) fn resource_account() -> Op {
    Op::ResourceAccount {
        kind: "collective".into(),
        id: "7".into(),
        name: "Tidepool Lab".into(),
    }
}

pub(crate) fn of_resource() -> Query {
    Query::OfResource {
        program: "ducktape-industries/chat".into(),
        kind: "room".into(),
        id: "general".into(),
    }
}

pub(crate) fn bound_to() -> Query {
    Query::BoundTo { account: 40 }
}

pub(crate) fn links_found() -> Query {
    Query::LinksFound(::store::found::LinksFound {
        text: "ada".into(),
        page: PageRequest::first(20),
    })
}

pub(crate) fn acts_for() -> Query {
    Query::ActsFor {
        account: 21,
        any_of: vec![1],
    }
}

pub(crate) fn node_invite() -> Query {
    Query::NodeInvite { key: key() }
}

pub(crate) fn last_left() -> Query {
    Query::LastLeft {
        program: "ducktape-industries/chat".into(),
        keys: vec![(21, 0), (15, 3)],
    }
}

fn squash_merge() -> NamedOp {
    NamedOp {
        program: "ducktape-industries/forge".into(),
        op: "squash_merge".into(),
    }
}

pub(crate) fn entrust() -> Op {
    Op::Entrust {
        to: Holder::Account(21),
        managed_by: Some(15),
        ops: vec![squash_merge()],
    }
}

pub(crate) fn take_back() -> Op {
    Op::TakeBack {
        to: Holder::Account(21),
        ops: Vec::new(),
    }
}

pub(crate) fn give_back() -> Op {
    Op::GiveBack {
        account: 15,
        ops: Vec::new(),
    }
}

pub(crate) fn act_for() -> Op {
    Op::ActFor {
        account: 15,
        program: "ducktape-industries/forge".into(),
        op: vec![7],
    }
}

pub(crate) fn use_entrusted() -> Op {
    Op::UseEntrusted {
        account: 15,
        by: 21,
        op: "vote".into(),
    }
}

pub(crate) fn entrusted() -> Query {
    Query::Entrusted {
        account: 15,
        page: PageRequest::first(20),
    }
}

pub(crate) fn entrusted_to() -> Query {
    Query::EntrustedTo {
        to: Holder::Account(21),
        page: PageRequest::first(20),
    }
}

pub(crate) fn may_act_for() -> Query {
    Query::MayActFor {
        by: 21,
        op: squash_merge(),
        accounts: vec![15],
    }
}

pub(crate) fn done_for() -> Query {
    Query::DoneFor {
        account: 15,
        page: PageRequest::first(20),
    }
}

pub(crate) fn sent_by() -> Query {
    Query::SentBy { ticket: 4096 }
}

pub(crate) fn had_sent() -> Query {
    Query::HadSent {
        ops: vec![SentAt {
            account: 15,
            program: "ducktape-industries/forge".into(),
            height: 6_100_000,
        }],
    }
}

pub(crate) fn agree_ahead() -> Op {
    Op::AgreeAhead {
        others: vec![17, 18],
    }
}

pub(crate) fn agree_ahead_to() -> Op {
    Op::AgreeAheadTo { by: 21 }
}

pub(crate) fn ask_me_again() -> Op {
    Op::AskMeAgain
}

pub(crate) fn do_agreed() -> Op {
    Op::DoAgreed {
        account: 15,
        by: 21,
        ops: vec![WholeOp {
            program: "ducktape-industries/forge".into(),
            op: vec![7],
        }],
    }
}

pub(crate) fn agreed_ahead() -> Query {
    Query::AgreedAhead { account: 15 }
}

pub(crate) fn to_name() -> Query {
    Query::ToName {
        under: vec![15, 17, 18],
    }
}

pub(crate) fn agreed_to() -> Query {
    Query::AgreedTo {
        by: 21,
        accounts: vec![15],
    }
}

fn a_page() -> ResourceAddress {
    ResourceAddress {
        program: "ducktape-industries/pages".into(),
        kind: "page".into(),
        id: "1200".into(),
    }
}

pub(crate) fn add_ephemeral_key() -> Op {
    Op::AddEphemeralKey {
        key: key(),
        place: a_page(),
        rights: Rights::Read,
        until: 1_801_393_200_000,
        proof: vec![0; 64],
    }
}

pub(crate) fn remove_ephemeral_key() -> Op {
    Op::RemoveEphemeralKey { key: key() }
}

pub(crate) fn ephemeral_key() -> Query {
    Query::EphemeralKey { key: key() }
}

pub(crate) fn ephemeral_keys() -> Query {
    Query::EphemeralKeys {
        place: Some(a_page()),
        page: PageRequest::first(20),
    }
}

pub(crate) fn opens() -> Query {
    Query::Opens { key: key() }
}

pub(crate) fn shown_outside() -> Query {
    Query::ShownOutside { place: a_page() }
}

pub(crate) fn keys_gone() -> Query {
    Query::KeysGone {
        accounts: vec![21, 15],
    }
}
