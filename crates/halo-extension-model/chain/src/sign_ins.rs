//! How an account joins by ops alone. A plan's sign-in is a row from the op that opens it to the account
//! it becomes: its node opens the page, then trades what the page gave back, each step told to it once
//! and each opener's newest rows kept. A key joins at once, sealed to its node by whoever holds it.
use super::*;
use contract::sign_in::{Joining, Opening, SignIn, SignInReport, Stage};
use ways::Way;

const KEPT: usize = 8;

/// A sign-in and, for a new account, what people are to call it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SignInRow {
    pub sign_in: SignIn,
    pub label: Option<String>,
}

pub const SIGN_INS: Map<u64, SignInRow> = Map::new("sign-in/");
pub const TO_SIGN_IN: Set<(Vec<u8>, u64)> = Set::new("to-sign-in/");
pub(super) const OPENED: Set<(u64, u64)> = Set::new("sign-in-of/");
pub(super) const LAST_SIGN_IN: Item<u64> = Item::new("last-sign-in");

fn piece(number: u64) -> (&'static str, u64) {
    ("sign-in", number)
}

struct Joined {
    name: String,
    way: Way,
    label: Option<String>,
    node: Option<Vec<u8>>,
}

fn known_as(label: Option<&str>) -> Existing<'_> {
    match label {
        Some(label) => Existing::Reject(label),
        None => Existing::Replace,
    }
}

pub(super) fn of(ctx: &QueryCtx, opener: u64) -> Result<Vec<SignIn>, Error> {
    let mut numbers = OPENED.scan(ctx, OPENED.prefix_of(&opener))?;
    numbers.reverse();
    let mut sign_ins = Vec::new();
    for (_, number) in numbers {
        sign_ins.extend(SIGN_INS.get(ctx, &number)?.map(|row| row.sign_in));
    }
    Ok(sign_ins)
}

fn unused_name(ctx: &QueryCtx, provider: &str, way: &Way, owner: u64) -> Result<String, Error> {
    let promised: Vec<String> = (of(ctx, owner)?.into_iter())
        .filter(|sign_in| sign_in.provider == provider)
        .map(|sign_in| sign_in.name)
        .collect();
    let mut n = 1;
    loop {
        let name = format!("{}-{owner}-{n}", way.id);
        let is_held = ACCOUNTS.has(ctx, &(provider.to_owned(), name.clone()));
        let is_free = !is_held && !promised.contains(&name);
        if is_free {
            return Ok(name);
        }
        n += 1;
    }
}

fn joined(
    ctx: &ExecCtx,
    owner: u64,
    provider: &str,
    account: Joining,
    is_plan: bool,
) -> Result<Joined, Error> {
    let entry = match is_plan {
        true => "a plan's sign-in",
        false => "a key",
    };
    match account {
        Joining::New { way, label } => {
            let offered = ways::named(provider, &way).filter(|way| way.is_plan == is_plan);
            let way = offered.ok_or_else(|| {
                invalid(format!(
                    "model offers no {entry} of {provider} named {way}: Ways and WaysHanded list each way with plan saying which it is"
                ))
            })?;
            Ok(Joined {
                name: unused_name(ctx, provider, &way, owner)?,
                way,
                label: Some(label),
                node: None,
            })
        }
        Joining::Again { name } => {
            let account = registered(&(provider.to_owned(), name.clone()), None);
            let kept = status::owned(ctx, &account)?;
            let way = ways::held(provider, &kept.base, is_plan).ok_or_else(|| {
                wrong_state(format!(
                    "{provider} account {name} calls {}, which takes no {entry}: add it as a new account",
                    kept.base
                ))
            })?;
            Ok(Joined {
                name,
                way,
                label: None,
                node: Some(kept.node),
            })
        }
    }
}

fn holds(provider: &str, placed: &Placement) -> bool {
    provider != handed::PROVIDER || placed.grants.contains(&Grant::Shell)
}

/// What a node still needs from its owner before model can hold an account there. Placing it where it
/// already runs changes nothing.
pub(super) fn starting(ctx: &QueryCtx, node: &str, shell: bool) -> String {
    let program = &ctx.env().program;
    let place = format!(
        r#"places model there with halo's PlaceOn, {{"place_on":{{"node":"{node}","program":"{program}"}}}}"#
    );
    match shell {
        true => format!(
            r#"its owner allows the shell with halo's ChangeAllowed, {{"change_allowed":{{"node":"{node}","add":["shell"],"remove":[]}}}}, and {place}"#
        ),
        false => format!("its owner {place}"),
    }
}

fn node_for(
    ctx: &QueryCtx,
    provider: &str,
    named: Option<Vec<u8>>,
    before: Option<Vec<u8>>,
) -> Result<Vec<u8>, Error> {
    let shell = provider == handed::PROVIDER;
    let model = match shell {
        true => "model with the grant shell",
        false => "model",
    };
    let runs = |node: &[u8]| {
        let placed = halo_queue::placed_on(ctx, node)?;
        Ok::<bool, Error>(placed.is_some_and(|placed| holds(provider, &placed)))
    };
    if let Some(node) = named {
        return match runs(&node)? {
            true => Ok(node),
            false => Err(wrong_state(format!(
                "node {} does not run {model}. Name one that does, as halo's SlotsOf lists them, or {}",
                abi::hex(&node),
                starting(ctx, &abi::hex(&node), shell)
            ))),
        };
    }
    let still = match before {
        Some(node) => runs(&node)?.then_some(node),
        None => None,
    };
    if let Some(node) = still {
        return Ok(node);
    }
    let mut nodes = Vec::new();
    let mut after = None;
    loop {
        let (placed, next) = halo_queue::slots(ctx, after, MAX_PAGE)?;
        let held = placed.into_iter().filter(|placed| holds(provider, placed));
        nodes.extend(held.map(|placed| placed.node));
        if next.is_none() {
            break;
        }
        after = next;
    }
    match nodes.as_slice() {
        [] => Err(wrong_state(format!(
            "no node runs {model}, so none can hold this login yet. On a node, as halo's NodesOf lists a person's, {}",
            starting(ctx, "<its key>", shell)
        ))),
        [node] => Ok(node.clone()),
        several => {
            let mut choices = Vec::new();
            for node in several {
                let owner = match halo_queue::claimed_owner(ctx, node)? {
                    Some(owner) => format!("account {owner}'s"),
                    None => "nobody's".to_owned(),
                };
                choices.push(format!("{} ({owner})", abi::hex(node)));
            }
            Err(invalid(format!(
                "several nodes run {model}, and whoever owns the one named here holds the login, so name it in node: {}",
                choices.join(", ")
            )))
        }
    }
}

pub(super) fn open(
    ctx: &ExecCtx,
    provider: String,
    account: Joining,
    node: Option<Vec<u8>>,
    helper: Option<u64>,
) -> Result<(), Error> {
    let opener = ctx.sender_account()?;
    let joined = joined(ctx, opener, &provider, account, true)?;
    let node = node_for(ctx, &provider, node, joined.node)?;
    let number = LAST_SIGN_IN
        .get(ctx)?
        .unwrap_or_default()
        .checked_add(1)
        .ok_or_else(|| wrong_state("no sign-in number remains"))?;
    let kept = OPENED.scan(ctx, OPENED.prefix_of(&opener))?;
    for (_, oldest) in kept.iter().take((kept.len() + 1).saturating_sub(KEPT)) {
        let_go(ctx, opener, *oldest)?;
    }
    LAST_SIGN_IN.put(ctx, &number);
    OPENED.insert(ctx, &(opener, number));
    TO_SIGN_IN.insert(ctx, &(node.clone(), number));
    let row = SignInRow {
        sign_in: SignIn {
            number,
            opener,
            helper,
            node,
            provider,
            way: joined.way.id.to_owned(),
            name: joined.name,
            stage: Stage::Opening,
        },
        label: joined.label,
    };
    SIGN_INS.put(ctx, &number, &row);
    ctx.set_return_data(abi::encode(&number));
    CHECKED_FOR.ending(ctx, &[piece(number)], None)
}

fn let_go(ctx: &ExecCtx, opener: u64, number: u64) -> Result<(), Error> {
    OPENED.remove(ctx, &(opener, number));
    if let Some(row) = SIGN_INS.get(ctx, &number)? {
        TO_SIGN_IN.remove(ctx, &(row.sign_in.node, number));
        SIGN_INS.remove(ctx, &number);
    }
    let said = format!("sign-in {number} was let go for the {KEPT} its opener opened after it");
    CHECKED_FOR.over(
        ctx,
        &piece(number),
        awaits_contract::WorkEnd::withdrawn(said),
    )?;
    Ok(())
}

fn page_waiting(stage: &Stage) -> Result<Opening, String> {
    match stage {
        Stage::Open { page, .. } => Ok(page.clone()),
        Stage::Opening => Err("its node has not opened its page yet".to_owned()),
        Stage::Finishing { .. } => Err("its node is trading what was given back before".to_owned()),
        Stage::SignedIn(account) => Err(format!(
            "it is over: {} account {} came of it",
            account.provider, account.name
        )),
        Stage::Failed(why) => Err(format!("it is over, with no account: {why}")),
    }
}

pub(super) fn finish(ctx: &ExecCtx, number: u64, returned: String) -> Result<(), Error> {
    let mut row = SIGN_INS.get(ctx, &number)?.ok_or_else(|| {
        not_found(format!(
            "no sign-in {number}: SignIns lists the newest {KEPT} of each opener"
        ))
    })?;
    let SignIn { opener, helper, .. } = row.sign_in;
    let sender = ctx.sender_account()?;
    let may_finish = sender == opener || helper == Some(sender);
    if !may_finish {
        return Err(unauthorized(format!(
            "sign-in {number} is finished by account {opener}, which opened it, or the helper it named. {}",
            ctx.ask_account_to_sign(opener, "this op")?
        )));
    }
    let page = page_waiting(&row.sign_in.stage)
        .map_err(|why| wrong_state(format!("sign-in {number} takes no code now: {why}")))?;
    let returned = returned.trim().to_owned();
    if returned.is_empty() {
        return Err(invalid(
            "returned is empty: it holds the code the page showed, or the whole address it went on to",
        ));
    }
    let node = row.sign_in.node.clone();
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        return Err(wrong_state(format!(
            "node {}, which opened sign-in {number}, runs model no more: open a new one",
            abi::hex(&node)
        )));
    }
    row.sign_in.stage = Stage::Finishing { page, returned };
    SIGN_INS.put(ctx, &number, &row);
    TO_SIGN_IN.insert(ctx, &(node, number));
    CHECKED_FOR.ending(ctx, &[piece(number)], None)
}

fn signed_in(ctx: &ExecCtx, row: &SignInRow, sealed: Vec<u8>) -> Result<Registered, Error> {
    let SignIn {
        opener,
        node,
        provider,
        way,
        name,
        ..
    } = &row.sign_in;
    let way = ways::named(provider, way)
        .ok_or_else(|| wrong_state(format!("model offers {provider}'s {way} no more")))?;
    let account = Addition {
        name: name.clone(),
        base: way.base.to_owned(),
        kind: Kind::Grant,
        sealed,
        allow_failure: false,
    };
    let existing = known_as(row.label.as_deref());
    register(ctx, node.clone(), *opener, [account], existing)?;
    let key = (provider.clone(), name.clone());
    Ok(registered(&key, number(ctx, &key)?))
}

fn page_open(number: u64, page: &Opening) -> awaits_contract::WorkEnd {
    awaits_contract::WorkEnd::done(format!(
        "sign-in {number} is open: whoever has the login signs in at {}, and FinishSignIn takes what the page gives back",
        page.url
    ))
}

/// The account that joined, once a report brings it.
pub(super) fn report(
    ctx: &ExecCtx,
    number: u64,
    report: SignInReport,
) -> Result<Option<Registered>, Error> {
    use awaits_contract::WorkEnd;
    let Some(mut row) = SIGN_INS.get(ctx, &number)? else {
        return Ok(None);
    };
    let step = (row.sign_in.node.clone(), number);
    if ctx.env().signer()? != step.0 {
        return Err(unauthorized(format!(
            "sign-in {number} is said of by its node alone"
        )));
    }
    if !TO_SIGN_IN.has(ctx, &step) {
        return Ok(None);
    }
    let piece = piece(number);
    let mut joined = None;
    let stage = match (row.sign_in.stage.clone(), report) {
        (Stage::Opening, SignInReport::Opened(page)) => {
            CHECKED_FOR.over(ctx, &piece, page_open(number, &page))?;
            Stage::Open {
                page,
                refused: None,
            }
        }
        (Stage::Finishing { page, .. }, SignInReport::Refused(why)) => {
            let said = format!("sign-in {number} is still open: {why}");
            CHECKED_FOR.over(ctx, &piece, WorkEnd::failed(said))?;
            Stage::Open {
                page,
                refused: Some(why),
            }
        }
        (Stage::Finishing { .. }, SignInReport::SignedIn(sealed)) => {
            match signed_in(ctx, &row, sealed) {
                Ok(account) => {
                    CHECKED_FOR.goes_on(ctx, &piece, &account)?;
                    joined = Some(account.clone());
                    Stage::SignedIn(account)
                }
                Err(refused) => failed(ctx, number, refused.message)?,
            }
        }
        (_, SignInReport::Failed(why) | SignInReport::Refused(why)) => failed(ctx, number, why)?,
        (_, SignInReport::Opened(_) | SignInReport::SignedIn(_)) => {
            return Err(wrong_state(format!(
                "sign-in {number} does not stand where this report leaves it"
            )));
        }
    };
    TO_SIGN_IN.remove(ctx, &step);
    row.sign_in.stage = stage;
    SIGN_INS.put(ctx, &number, &row);
    Ok(joined)
}

fn failed(ctx: &ExecCtx, number: u64, why: String) -> Result<Stage, Error> {
    let said = format!("sign-in {number} failed: {why}");
    CHECKED_FOR.over(ctx, &piece(number), awaits_contract::WorkEnd::failed(said))?;
    Ok(Stage::Failed(why))
}

pub(super) fn left_by(ctx: &ExecCtx, node: &Vec<u8>) -> Result<bool, Error> {
    let steps = TO_SIGN_IN.scan(ctx, TO_SIGN_IN.prefix_of(node))?;
    let any = !steps.is_empty();
    for step in steps {
        TO_SIGN_IN.remove(ctx, &step);
        let Some(mut row) = SIGN_INS.get(ctx, &step.1)? else {
            continue;
        };
        let why = "its node runs model no more: open a new one".to_owned();
        row.sign_in.stage = failed(ctx, step.1, why)?;
        SIGN_INS.put(ctx, &step.1, &row);
    }
    Ok(any)
}

pub(super) async fn add_key(
    ctx: &Ctx,
    provider: String,
    account: Joining,
    node: Vec<u8>,
    sealed: Vec<u8>,
) -> Result<(), Error> {
    let owner = ctx.sender_account()?;
    let joined = joined(ctx, owner, &provider, account, false)?;
    let key = (provider.clone(), joined.name.clone());
    let account = Addition {
        name: joined.name,
        base: joined.way.base.to_owned(),
        kind: Kind::Key,
        sealed,
        allow_failure: false,
    };
    let existing = known_as(joined.label.as_deref());
    register(ctx, node, owner, [account], existing)?;
    let account = registered(&key, number(ctx, &key)?);
    ctx.set_return_data(abi::encode(&account));
    unroutable(ctx, &provider).await
}
