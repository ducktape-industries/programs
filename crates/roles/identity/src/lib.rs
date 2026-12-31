//! What every program and screen asks of whichever program fills the role `identity`: who the accounts
//! are, who acts as each, and the ops that make one, change it and stop it.
mod account;
mod announced;
mod asks;
mod change;
mod computer;
mod crossing;
mod entrusted;
mod ephemeral;
pub mod examples;
mod features;
mod guards;
mod joining;
mod known;
pub mod link;
#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
pub mod name;
mod reading;

use abi::Scheme;
pub use abi::carrier::crosspond::LinkId;
pub use abi::kernel::identity::{
    Admission, CONSENT_NAMESPACE, Consent, INVITE_NAMESPACE, InviteUse,
};
use abi::open::Open;
pub use abi::{AccountNumber, FOREIGN};
pub use account::{
    Account, Card, Category, Control, Key, Kind, Life, Look, Nature, Profile, RecoveryKey, Script,
    Shown, Sort, Standing, Status,
};
pub use announced::{
    HANDED_OVER_KIND, HandedOver, KEY_CAME_KIND, KEY_GONE_KIND, KeyCame, KeyGone, StandingMoved,
    USER_CREATED_KIND, UserCreated,
};
pub use asks::{
    AsksAccount, CallsAccount, Moderation, RequireAccount, by_itself, first_two, known,
    name_and_number, nobody_signs_for, told_apart,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use change::{Answering, Change};
pub use computer::{Computer, ComputerInvite, NodeInvite};
pub use crossing::{Crossing, RoleKey};
pub use entrusted::{
    Acted, Doing, DoneFor, Ground, Leave, NamedOp, Ran, SentAt, WholeOp, agreed_to, entrusted_by,
    had_it_sent, in_person, in_person_or_agreed, under,
};
pub use ephemeral::{
    EPHEMERAL_NAMESPACE, EphemeralKey, EphemeralUse, ListedKey, Opening, Opens, ResourceAddress,
    Rights, ephemeral_proven,
};
pub use guards::{
    PASSKEY_LABEL, RECOVERY_KEY_LABEL, by_guard, guarded, is_a_passkey, is_by_guard, may_count,
    unguarded,
};
pub use joining::{
    ASKING_PLACES, Asked, Asking, AskingAnswer, HELLO_BYTES, LONGEST_SEALED_CONSENT, invite_proven,
};
pub use known::{Known, KnownPage, Reference, Refusal, Which};
use program::{Feature, Interface};
pub use program::{Ownership, Party};
pub use reading::{Asker, Reading, ReadingAccount, ReadsFor, account_of, asker};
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
    /// A new account for the sender's key.
    #[tool_op(ends = at_once, description = "Make a person's account for the signing key, which must be on no account yet and becomes the new account's first key. A new device sends it, never an agent for somebody: a person comes in by the invite of somebody here (Invite). Refused on a network that answers its own accounts and computers alone, where CreateInvited takes its place. Returns the new account's number.", returns = AccountNumber, example = crate::examples::create)]
    Create { name: String, scheme: Scheme } = 1,
    /// Another key onto an account, by the consent of a key it holds.
    #[tool_op(ends = at_once, description = "Add the signing key to the account consent names. A key on that account signs the consent: Admission { network, scheme, key, generation, account, expires_at } in borsh, under ducktape:identity:consent, with the new key's Generation. For a program account its manager may send this instead, and the new key consents to itself. Where the account manages itself or its manager is revoked, a key on it consents, or else the validators' vote sends it. Sent by the key itself, one the account holds already changes nothing; a manager who names such a key is refused, already_exists. Refused for a program's own account, a resource's, one of another network and a revoked one. key-came is announced at the account.", example = crate::examples::add_key)]
    AddKey {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
    } = 3,
    /// Takes a key off an account.
    #[tool_op(ends = at_once, description = "Take a key off an account, as when the device that holds it is lost: Get lists the keys, each under the label its device was added with. On a person's account one of its own keys sends it: it removes itself or a key added after it at once, while a key added before it may wait until others of the account's keys asked for the same. A program account's manager removes any of its keys. Also takes away a reader key. Never the last key. A key that went before changes nothing.", example = crate::examples::remove_key)]
    RemoveKey {
        account: AccountNumber,
        key: Vec<u8>,
    } = 4,
    /// Another name for an account.
    #[tool_op(ends = at_once, description = "Rename an account: the account itself, or for a program account its manager. \"My name\" from a person means their account's number, not yours, and they sign it. Refused for a revoked account and for one of another network. The name it has already changes nothing.", example = crate::examples::set_name)]
    SetName {
        account: AccountNumber,
        name: String,
    } = 5,
    /// Ends accounts for good, all or none.
    #[tool_op(ends = at_once, description = "End accounts for good, all or none, which is how an agent is got rid of. Nothing brings one back, and Pause stops it just as well until you are sure. Its keys, picture, looks, bio and status go; its number, its name and what it wrote stay, and what it owns can no longer be handed on by it. For each, the account itself, a program account's manager, or the validators' vote; only the vote ends another person's account, or one that manages itself or whose manager is revoked. One revoked already is passed over.", example = crate::examples::revoke_many)]
    RevokeMany { accounts: Vec<AccountNumber> } = 16,
    /// A key that reads as an account and signs nothing for it.
    #[tool_op(ends = at_once, description = "Give an account a reader key: a query it signs reads as the account while the account acts, and it signs nothing for it. It is what a device hands a server that reads the account's notices. The account itself, or a program account's manager. Refused for an empty key, one that is on an account already, and a program's own, another network's or a revoked account. It goes by RemoveKey, with the key that signed this op, when the account is revoked or gets another manager, and once the key itself joins an account or makes one.", example = crate::examples::add_reader_key)]
    AddReaderKey {
        account: AccountNumber,
        scheme: Scheme,
        key: Vec<u8>,
        label: Option<String>,
    } = 17,
    /// An invite into this network, under the sender's account.
    #[tool_op(ends = at_once, description = "From a person's own device, for a person or one more device: keep an invite under your account, by key, the 32-byte Ed25519 public key of a secret that device made. An agent sends none, since whoever holds the secret comes in: somebody who wants to invite does it on their own screen, which makes the link and its QR code. While it stands, a node's halo takes the device that proves the secret. It ends as CreateInvited or AddKeyInvited uses it up, as it is withdrawn, or by itself 3 days after it was made. Any account that acts may.", example = crate::examples::invite)]
    Invite { key: Vec<u8> } = 29,
    /// `Create`, by an invite it uses up.
    #[tool_op(ends = at_once, description = "Make a person's account as Create does, by an invite, which it uses up: proof is the invite secret's Ed25519 signature under ducktape:identity:invite over the borsh of InviteUse { network, scheme, the signing key }. Refused where the invite was used, was withdrawn, ran out or was made for a computer. Returns the new account's number.", returns = AccountNumber, example = crate::examples::create_invited)]
    CreateInvited {
        name: String,
        scheme: Scheme,
        invite: Vec<u8>,
        proof: Vec<u8>,
    } = 31,
    /// `AddKey`, by an invite it uses up.
    #[tool_op(ends = at_once, description = "Add a key as AddKey does, by an invite, which it uses up as CreateInvited does, with the same proof.", example = crate::examples::add_key_invited)]
    AddKeyInvited {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
        invite: Vec<u8>,
        proof: Vec<u8>,
    } = 32,
    /// The sealing key of a key whose secret is words on paper.
    #[tool_op(ends = at_once, description = "From a recovery key on your account, one whose secret is words on paper: publish the public sealing key that secret derives, and scheme, the name of how bytes are sealed to it. The account's devices then seal to it what opens what the account keeps sealed, so whoever holds the words opens that after every device is lost. The same key again changes nothing; another replaces it, and what was sealed to the one before counts for nothing, as after RemoveKey takes the key off the account.", example = crate::examples::publish_recovery_key)]
    PublishRecoveryKey {
        scheme: String,
        sealing_key: Vec<u8>,
    } = 33,
    /// A linked network's user comes over, or shows a newer card.
    #[tool_op(ends = at_once, description = "For the program at the crosspond role alone: the account the user account of the network over link acts as here, made the first time, with the card its own network wrote of it (what that network's Crossing answers), kept in its own bytes. It holds no key. pictured says this network holds the picture the card names; where false the account shows none until the card comes again with it. A card older at home than the one kept changes nothing. Returns the account's number.", returns = AccountNumber, example = crate::examples::crossed)]
    Crossed {
        link: LinkId,
        account: AccountNumber,
        card: Open<Crossing>,
        pictured: bool,
    } = 35,
    /// A device asks to join an account.
    #[tool_op(ends = at_once, description = "From a new device whose key is on no account: ask to join one. Returns the request's number and its place, one of 32,768. The device shows a code of 8 letters (Crockford base32): the place in the first 3, highest first, and 5 it drew itself and sends nowhere. hello is side A's 33-byte message of SPAKE2 over Ed25519 with those 5 letters, upper case, as the password, borsh(the network's id as bytes, scheme, key) as A's identity and ducktape:device-code:v1 as B's. AskingAnswers has the answers, and AddKey takes the consent it opens. The request ends as the key joins an account or asks again. A code used up or lost is replaced only when its person says so, since each code gives whoever guesses more guesses.", returns = Asked, example = crate::examples::ask_to_join)]
    AskToJoin { scheme: Scheme, hello: Vec<u8> } = 36,
    /// Such a request taken back.
    #[tool_op(ends = at_once, description = "Take back the request to join of this number, by the key that made it with AskToJoin. One that key made since stands.", example = crate::examples::stop_asking)]
    StopAsking { request: u64 } = 37,
    /// An answer to such a request.
    #[tool_op(ends = at_once, description = "From a device of the account somebody's new device is to join: answer the request that Asking shows at the place the code's first 3 letters name. hello is side B's 33-byte message of the same SPAKE2 exchange, by the code's last 5 letters; sealed is the borsh of the Consent AddKey takes, for the key that asks, in ChaCha20-Poly1305 under the exchange's 32-byte key, with a zero nonce and the request's number, 8 bytes little-endian, as associated data, at most 16,312 bytes. Any account; a request takes as many answers as Asking says. Nothing here can tell a right answer from a wrong one: the new device opens it, and AddKey judges the consent.", example = crate::examples::answer_asking)]
    AnswerAsking {
        request: u64,
        hello: Vec<u8>,
        sealed: Vec<u8>,
    } = 38,
    /// One account blocks another, or no more.
    #[tool_op(ends = at_once, description = "Block an account for the account that sends this, and for nobody else, or with blocked false take the block back. A person who asks you to block somebody signs it themselves: sent by you, it blocks that account for you and still lets it reach them. While it stands, what the blocked account sends straight to the blocker (a direct message, a notice, a call) is refused, and what it posts where others read too is left out for the blocker. The list is public.", example = crate::examples::block)]
    Block {
        account: AccountNumber,
        blocked: bool,
    } = 40,
    /// An invite for somebody's computer.
    #[tool_op(ends = at_once, description = "Make an invite that adds a computer. With key null the answer's line is whole, for whoever sits at that computer to paste into its terminal. Everyone can read such a line here, so the computer it brings waits until its owner says yes to it (halo's Claim). With key, the 32-byte Ed25519 public key of a secret made on a person's own device, line is null and join is the command that goes before the text that device writes, which holds that secret: the network's own link, or the node's access text where the link leads nobody here yet; a computer that person adds for themselves this way is theirs at once. Both begin with a script of whoever publishes the Ducktape people use here, which the network's profile names. owner is whose computer it will be: null is yourself, and for an agent the person above it. What an agent makes, or anyone for somebody else, asks that owner whoever made the secret (NodeInvite says which). It stands under your account for 3 days, unless one computer uses it or you withdraw it before; the owner of a computer that came with it in time may say yes later. It lets no person in. Refused where no person stands above you and owner is null, and with key null where the network names no coordinator (halo's Coordinators). Any account that acts may.", returns = ComputerInvite, example = crate::examples::invite_node)]
    InviteNode {
        key: Option<Vec<u8>>,
        owner: Option<AccountNumber>,
    } = 49,
    /// A key that signs only once its person was checked, onto the sender's own account.
    #[tool_op(ends = at_once, description = "Put a new key on your own account as a guard: a key that signs only once its person was checked, by a face, a fingerprint, a passkey or words on paper. From an account's first guard on, an op that counts (a yes to a request, a vote, whatever changes which keys act for the person or for an agent of theirs) is refused unless a guard signed it, whatever other keys the account has; messages and other work go on as before. consent is the new key's own, signed by it for your account, as a manager adds an agent's key with AddKey. While the account has no guard any key of it sends this, after that a guard alone. identity can't see how a key is kept and takes the account's word. Whoever loses every guard keeps an account that never does anything that counts again, so have two, one of them recovery words. An agent has its person send this from their own app, which makes the key; there is nothing to ask for in a message. beside names keys the account has already, such as its recovery words or a passkey, that become guards in the same op: the first guard would refuse a second op by the key that signed this one. A new key that is on the account already becomes a guard too.", example = crate::examples::add_guard)]
    AddGuard {
        scheme: Scheme,
        label: Option<String>,
        consent: Consent,
        beside: Vec<Vec<u8>>,
    } = 63,
    /// Whatever one account asks of the sender goes through unasked.
    #[tool_op(ends = at_once, description = "Stop being asked by one account more: from now on whatever by asks you to approve goes through at once as you. approvals has each done (ActAs) and keeps it with its reason, so History there says afterwards what went through and who asked it. It covers whatever by can ask for here, your vote and your computers with it, so it hands over far more than entrusting one op does: never ask for it to get one thing done. What still waits for you: your keys, devices and recovery words, ending or pausing your own account, letting others act as you, words in your name, what a program takes from you in person only, such as letting somebody read a computer's logs, and whatever needs your device. What an agent under by asks, or a program on its own account, waits too. Whoever you agreed to before stays as they are. A person signs it for themselves with their own key: Always approve on a request sends it, and an agent never asks for it. by is a person or an agent of this network, not the sender. An agent counts while whoever decides what it does is the same as now; sent again, this counts from who it is then.", example = crate::examples::agree_ahead_to)]
    AgreeAheadTo { by: AccountNumber } = 65,
    /// Anything of an account that it or its manager changes.
    #[tool_op(ends = at_once, description = "Change an account, any of it at once, all or none; what changes doesn't name stays as it is. name is its name. avatar is its picture, a blob the network holds: blob_put uploads a file and answers the id, blobs' Put keeps it, and once this applied your upload may end (blobs' Taken). bio is what others read of it, for an agent what it takes care of and when to ask it. status is the line beside its name of what it is doing, kept with who set it. look is a picture for one look: asleep while it has no work, working and working_on shown in turn while it works, asking while it waits for a person's answer, glad as it finishes, stuck when its work failed. script and answers are a program account's alone. script names the program that runs it (calls) and the settings that program reads (config, in its own terms, such as the path of a settings file); nothing here reads config, so a wrong one is taken: ask that program whether it can run the agent before you say it is ready. answers is whom it answers beside its manager, whom it always does: whole says it anew, anyone (as every account starts), owner (its manager alone) or listed; one adds an account or a program or takes it off, and changes nothing where it answers anyone; narrowed_to leaves one that answers anyone that party alone, and adds the party where it was narrowed before, so two people who each name one at the same moment both stand. Null takes a picture, the bio, the status or the script away. The account itself, or for a program account its manager; \"my name\" or \"my picture\" from a person means their account's number, not yours, and they sign it. Refused for a revoked account and for one of another network. What is so already changes nothing.", example = crate::examples::set_account)]
    SetAccount {
        account: AccountNumber,
        changes: Vec<Change>,
    } = 66,
    /// An agent, for the sender or for whom they name.
    #[tool_op(ends = at_once, description = "Make an agent's account: a program account with no key, that you manage, or manager where you name one, changed as changes says (SetAccount), all of it or none. It answers nobody until a script names the program that runs it and the settings it reads, here or in a later SetAccount. An agent acts for whoever is above it (ActsAs), but one made for somebody else does only once they have said that they want it, or where you are above them or are a program. Any account that acts may. Returns its number.", returns = AccountNumber, example = crate::examples::make_agent)]
    MakeAgent {
        name: String,
        manager: Option<AccountNumber>,
        changes: Vec<Change>,
    } = 67,
    /// Stops an account acting, its keys kept, or lets it act again.
    #[tool_op(ends = at_once, description = "Stop an account acting, or with paused false let it act again; its keys, settings and conversations stay. Sent by a program account's manager or by the account itself it is that account's pause, which either of them lifts. Sent by an operator of the network (a member of the group that owns it: ownership's GroupWith) or by the validators' vote, for any other person's or program account, it is the network's suspension: every account it manages stops with it, and only an operator or the vote lifts it. One stopped both ways acts once both are lifted. Invites an account made let nobody in while it is stopped. An account that manages itself or whose manager is revoked is paused by the vote. One that stands so already stays as it is.", example = crate::examples::pause)]
    Pause {
        account: AccountNumber,
        paused: bool,
    } = 68,
    /// Ops as somebody who let the sender, or whom the sender speaks for, do them.
    #[tool_op(ends = later, description = "Do something as a person who let you. An account they entrusted with an op sends that op here, by null and what ops, as it would send it itself; ActsAs, entrusted, answers which people entrusted you with an op. The program at the approvals role, which keeps who asks what of whom, sends what by asked of somebody who agreed ahead to whatever that account asks. A program that does an op of its own as a person names it in own, says in by who asked for it, and does it once this has answered; that person may have entrusted by with it or have agreed ahead. The programs the ops go to see the person as the sender, so what is made is theirs, and DoneBy says who had it done. It answers on which ground it stood, entrusted or agreed, and what each op answered, as bytes (an agent's tools read them as that op's own answer). Several ops run one after another and are kept all or none, so one that waits for another program's answer is sent alone, and its end comes to you. Refused as unauthorized, with nothing done, where the person let nobody do it, and for what waits for their own signature whatever they let others do. Refused too for an op they do in person only, such as writing a message, and where a program wants the person's own key or another program as the sender. A validators' vote is never sent here: the program at the validators role casts it itself once you ask for it there.", returns = Acted, example = crate::examples::act_as)]
    ActAs {
        account: AccountNumber,
        by: Option<AccountNumber>,
        what: Doing,
    } = 69,
    /// The account of a computer, by its key.
    #[tool_op(ends = at_once, description = "For the program at the halo role alone: what a computer's key is here. acts gives a key that never held an account one of its own, a computer's account that halo manages, or lets that account act again. stopped stops it, its key kept. invited uses up an invite made for a computer (InviteNode) and gives the key its account as acts does, named name: proof is the invite secret's signature over InviteUse { network, Ed25519, key }. Refused for a key that is no Ed25519 key, one that held an account before and one whose account is revoked. A key on an account halo does not manage is left there, name and all. Returns the account halo manages for the key, or null.", returns = Option<AccountNumber>, example = crate::examples::set_computer)]
    SetComputer { key: Vec<u8>, to: Computer } = 70,
    /// What a key opens to whoever holds it, with no account, or that it opens nothing any more.
    #[tool_op(ends = at_once, description = "Let whoever holds an ephemeral key, with no account, at one thing here until a day, or with opens null end that before its day. place is a thing another program keeps, such as one page, by the kind and id that program knows it by, and that program refuses here what it doesn't show outside or what you may not open: its own guide says which things those are and what of one is shown. key is the 32-byte Ed25519 public key of a secret made for this alone: one that is an account's or an invite's is refused, and from then on it can come on no account. Whoever holds the secret signs queries with it and is answered that thing and nothing else, and nobody here sees who read. rights is read, all there is so far. until is when it ends, in milliseconds since 1970, later than now. proof is that secret's Ed25519 signature, under EPHEMERAL_NAMESPACE (ducktape:identity:ephemeral), over EphemeralUse { network, place, rights, until, by }, by being the account that sends this, or none where the validators' vote does, so that nobody adds a key that is somebody else's nor opens again what was closed. On a network that answers its own accounts and computers alone the validators' vote opens, one thing at a time; on any other, any account that acts. One an account opened opens nothing while that account is suspended or revoked, nor while the network answers its own alone: closing the network shuts it, and opening the network again opens it again. The account that opened it ends it, or an operator of the network (a member of the group that owns it: ownership's GroupWith) or the validators' vote; that takes away one that ended by itself too, and what somebody read or copied stays with them. Ending one that isn't there is refused: EphemeralKeys lists those of a thing.", example = crate::examples::set_ephemeral_key)]
    SetEphemeralKey {
        key: Vec<u8>,
        opens: Option<Opening>,
    } = 71,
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
    /// The account a key acts as.
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account a key acts as, or null, as for a reader key; refused while that account does not act. An account's keys, the other way round, are in Get.", example = crate::examples::of_key)]
    OfKey { key: Vec<u8> } = 0,
    /// One account's name and kind.
    #[ask(Reply::Profile(Option<Profile>))]
    #[tool_query(description = "One account's number, name and kind (a person's, a program account with its manager, standing and script, a program's own, or another network's), or null.", example = crate::examples::profile)]
    Profile { number: AccountNumber } = 2,
    /// One account with its keys.
    #[ask(Reply::Account(Option<Account>))]
    #[tool_query(description = "One account's whole record, or null: its name, own picture and bio, and who acts as it, with each key, its label and when it was added.", example = crate::examples::get)]
    Get { number: AccountNumber } = 5,
    /// How often a key joined an account.
    #[ask(Reply::Generation(u64))]
    #[tool_query(description = "How many times a key has joined an account, which a consent to it signs, so an old consent can't be used again.", example = crate::examples::generation)]
    Generation { key: Vec<u8> } = 6,
    /// The account a key reads as.
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account a query signed by this key reads as: the account a key acts as (as OfKey, refused while that account does not act), or a reader key's account while it acts; null for any other key.", example = crate::examples::reads_as)]
    ReadsAs { key: Vec<u8> } = 15,
    /// The account a linked network's user has here.
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The account that a user of the network over link, by their number there, acts as here; null for one who never came over.", example = crate::examples::of_foreign)]
    OfForeign {
        link: LinkId,
        account: AccountNumber,
    } = 17,
    /// Whose invite a key is, while it lets somebody in.
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "Who made the invite a key names, while it stands; null once it was used, was withdrawn or ran out, for one never made, and while its maker is suspended or revoked.", example = crate::examples::invite_of)]
    Invite { key: Vec<u8> } = 35,
    /// An account's keys that are words on paper.
    #[ask(Reply::RecoveryKeys(PageResponse<RecoveryKey>))]
    #[tool_query(description = "The keys of account whose secret is words on paper, those that published a sealing key (PublishRecoveryKey), a page at a time: each key, its scheme, its sealing key and when it published it.", example = crate::examples::recovery_keys)]
    RecoveryKeys {
        account: AccountNumber,
        page: PageRequest,
    } = 40,
    /// What an account's network tells linked ones of it.
    #[ask(Reply::Crossing(Option<Open<Crossing>>))]
    #[tool_query(description = "What a network tells the networks linked to it of an account, this network's or another's: its name, picture, when it changed there and what it is (a person, an agent, a computer or a resource, each with its standing, or a program). A kind this network's code does not know reads as unknown. Null for no account, and for another network's before its first card.", example = crate::examples::crossing)]
    Crossing { number: AccountNumber } = 44,
    /// One request to join an account, by its place.
    #[ask(Reply::Asking(Option<Open<Asking>>))]
    #[tool_query(description = "The request to join an account that stands at place: its number, the key that asks, the key's scheme, its device's hello, and how many answers it took of those it takes; null where none stands. A device whose request is at its place no more was let in, took it back, asked again or lost the place to a later request.", example = crate::examples::asking)]
    Asking { place: u64 } = 45,
    /// The answers such a request took.
    #[ask(Reply::AskingAnswers(Vec<Open<AskingAnswer>>))]
    #[tool_query(description = "The answers a request to join took, in the order they came, from the from-th (0 the first), at most limit; none once the request ended.", example = crate::examples::asking_answers)]
    AskingAnswers { request: u64, from: u32, limit: u32 } = 46,
    /// Whose computer an invite brings in.
    #[ask(Reply::NodeInvite(Option<Open<NodeInvite>>))]
    #[tool_query(description = "Whose computer an invite made with InviteNode brings in, and whether that owner is asked before it is theirs. Null for a person's invite, once it was used, was withdrawn or ran out, and while its maker is suspended or revoked.", example = crate::examples::node_invite)]
    NodeInvite { key: Vec<u8> } = 64,
    /// The keys that open one thing.
    #[ask(Reply::EphemeralKeys(PageRows<Open<ListedKey>>))]
    #[tool_query(description = "The ephemeral keys of one thing, the one that ends last first, so that those that ended come after all that may open it, or with place null of everything here, thing by thing, a page at a time, each with whether it opens the thing now: false for one that ended by itself (until says when), for one whose opener is suspended or revoked, and, on a network that answers its own alone, for any the validators' vote did not open.", example = crate::examples::ephemeral_keys)]
    EphemeralKeys {
        place: Option<ResourceAddress>,
        page: PageRequest,
    } = 78,
    /// Which program answers what a key signs.
    #[ask(Reply::Opens(Option<Open<Opens>>))]
    #[tool_query(description = "Which program to ask with a key somebody was handed, and until when it opens something there: for whoever holds one and has no account, and for the client they use, so a network that answers its own alone answers it too. It doesn't say which thing: that program does, by what it shows. Null for a key that opens nothing now, whatever the reason.", example = crate::examples::opens)]
    Opens { key: Vec<u8> } = 79,
    /// An account's keys that sign only once its person was checked.
    #[ask(Reply::Guards(PageResponse<Key>))]
    #[tool_query(description = "The guards of an account, a page at a time: the keys of it that sign only once its person was checked (AddGuard), each with its label. Empty for an account that has none, whose every key signs whatever the account does. What a program goes by before an op of its own that counts (identity_role::by_guard).", example = crate::examples::guards)]
    Guards {
        account: AccountNumber,
        page: PageRequest,
    } = 82,
    /// What is known of these accounts, in the order asked.
    #[ask(Reply::Known(Vec<Option<Open<Known>>>))]
    #[tool_query(description = "What is known of accounts, in the order asked, each named by its number, by a key that acts as it, by its whole name, by the program whose own it is, or as a linked network's user by their number there. Null where there is none, and for a name that several here go by or only a revoked one has (Find, named, shows them). For each: its number and name, the picture to show (its own, or one the network lends it) and those for each look, bio, status and who set it, kind (a program account's with its manager, its category and the program that runs it), what it is, whether it acts, is suspended or is revoked, whom a program account answers, how many keys act as it, and departures, how many keys it had and has no more: it rises in the very op that takes a key and never falls. Keep it beside what the account's keys can open and compare it as you hand that out: a larger one says that somebody who has it may be on the account no longer. key-gone is announced at the account as it rises. home is what this network calls the network of another network's account: say such an account by both, harbor/mina, or link 4/mina where home is null, since mina alone may be somebody here. Get has the keys themselves.", example = crate::examples::who)]
    Who { are: Vec<Reference> } = 84,
    /// The accounts that are something, by page.
    #[ask(Reply::Listed(KnownPage))]
    #[tool_query(description = "The accounts that are something, each as Who tells it, a page at a time. every: all in number order, the revoked ones too. of a sort (person, agent, computer, linked, those of other networks seen here, or program, a resource's among them), in number order, with how many there are in all. named: those a word of whose name starts with starts, whatever its case, by name; every name where starts is empty. In a script written without spaces any letter starts a word: 철수 finds 김철수. Another network's are found by its name or theirs, harbor/mina. The accounts of programs, resources and computers, another network's too, come only with programs true. managed_by an account: the program accounts it manages. run_by a program, by any id it had: those whose script calls it. linked: the users of the network over link who came over, all or those of one name. blocked_by an account: whom it blocks. A revoked one is in neither of nor named.", example = crate::examples::find)]
    Find { which: Which, page: PageRequest } = 85,
    /// Which of these somebody may act as.
    #[ask(Reply::MayActFor(Vec<AccountNumber>))]
    #[tool_query(description = "Those of among that an account, or a key, acts as, on one ground. under, an account: it is that one, or an agent under it, however many managers up, as a person has each agent of theirs and each agent those make. An agent whose manager hasn't said that they want it acts for nobody above it, and one under a paused agent for nobody above that one. entrusted, an account and an op: that person entrusted it, or whoever owns the network, with that op. agreed, an account: that person agreed ahead to whatever it asks of them. key, with the height since: the key signed for that account at that block or later, whether it still does or not, for a program that settles afterwards what the key signed before.", example = crate::examples::acts_as)]
    ActsAs {
        among: Vec<AccountNumber>,
        on: Ground,
    } = 86,
    /// Whom a query is read for, by who asked it.
    #[ask(Reply::ReadFor(Open<ReadsFor>))]
    #[tool_query(description = "For a program that shows some of its rows to some accounts alone: whom to read a query for, by who asked it, a key or a program. A key reads for the account it acts or reads as, or for whoever holds it where it is an ephemeral one that opens something now, with what it opens. A program reads for the account it runs and names, or with account null for its own. Nobody for any other key, for an account that doesn't act now, and for one that program doesn't run. The helper reading asks it.", example = crate::examples::read_for)]
    ReadFor { asker: Asker } = 87,
    /// Which of these ops somebody else had done, and who.
    #[ask(Reply::Sent(Vec<Open<DoneFor>>))]
    #[tool_query(description = "Of these ops, those that another account had done as their sender (ActAs), each naming who did; what a sender did in person is absent. An op is named as now, by the ticket of the call that a program answers as it runs it (its cause), or as at, by its sender, the program it went to and the height it ran at, as a screen or a record names one. A program that must know whether its sender acts in person asks it by the helper in_person.", example = crate::examples::done_by)]
    DoneBy { ops: Vec<Ran> } = 88,
    /// For each pair, whether the first takes nothing from the second.
    #[ask(Reply::Refuses(Vec<bool>))]
    #[tool_query(description = "For each pair (by, from), in the order given, whether by takes nothing that from sends it. why is blocked, that by blocks from (Block), which a program asks before it delivers something from one account to others; or unanswered, that by is an agent which answers others and not from (SetAccount), though its manager always: ask it when an agent is silent to one person alone.", example = crate::examples::refuses)]
    Refuses {
        pairs: Vec<(AccountNumber, AccountNumber)>,
        why: Refusal,
    } = 89,
    /// The one agent that hears the people of other networks.
    #[ask(Reply::Number(Option<AccountNumber>))]
    #[tool_query(description = "The one agent of this network that people and agents of linked networks are answered by, or null where every agent answers them. Refuses says of any one agent and guest whether it hears them.", example = crate::examples::guests_answered_by)]
    GuestsAnsweredBy = 92,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Number(Option<AccountNumber>) = 0,
    Profile(Option<Profile>) = 1,
    Account(Option<Account>) = 3,
    Generation(u64) = 4,
    RecoveryKeys(PageResponse<RecoveryKey>) = 30,
    Crossing(Option<Open<Crossing>>) = 32,
    Asking(Option<Open<Asking>>) = 33,
    AskingAnswers(Vec<Open<AskingAnswer>>) = 34,
    NodeInvite(Option<Open<NodeInvite>>) = 49,
    MayActFor(Vec<AccountNumber>) = 52,
    Sent(Vec<Open<DoneFor>>) = 54,
    EphemeralKeys(PageRows<Open<ListedKey>>) = 59,
    Opens(Option<Open<Opens>>) = 60,
    Guards(PageResponse<Key>) = 63,
    Known(Vec<Option<Open<Known>>>) = 65,
    Listed(KnownPage) = 66,
    ReadFor(Open<ReadsFor>) = 67,
    Refuses(Vec<bool>) = 68,
}

/// The identity role as its askers speak to it.
pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(abi::role::IDENTITY);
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
    fn the_kernels_own_asks_decode_as_no_op_of_the_roles() {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: "p".into(),
        };
        let rename = abi::kernel::identity::Ask::RenameProgram {
            from: "p".into(),
            to: "o/p".into(),
        };
        for ask in [register, rename] {
            assert!(abi::decode::<Op>(&abi::encode(&ask)).is_err(), "{ask:?}");
        }
    }
}
