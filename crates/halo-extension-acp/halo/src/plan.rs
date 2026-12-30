//! How much of its person's plan an agent's product says is used. One with the protocol's `quota` says it in
//! the turn itself (`Tells::Quota`). One without it is asked once the turn is over, in words its adapter
//! knows (`Tells::Asked`): its command is started once more for that alone (`Asking`), so nothing of the
//! question stands in a talk and no answer waits for it. The next look takes the place of one that still
//! runs, so nobody waits for one that hangs. What can't be read is told as that, and never reckoned.
use abi::role::halo::{ApprovedSaid, ApprovedStart};
use acp::{LONGEST_NAME, LastRead, Limit, MOST_LIMITS, Op, PLANS, Said, Told};
use acp_adapter_trait::{Lasts, unix_ms};
use halo_contract::tables::APPROVED;
use program::Ctx;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::adapting::Knows;
use crate::lines::Lines;
use crate::said::SignIns;
use crate::talk::{self, Agent, Talk};
use crate::{hosted, mcp};

const MINUTES_A_DAY: u64 = 24 * 60;
const MILLIONTHS: f64 = 1_000_000.;

/// How an agent's product tells what is used of a plan.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) enum Tells {
    /// In no way anybody here knows.
    #[default]
    Nothing,
    /// By the protocol's `quota`: the ask for it, and what it said last. What is kept while a person is
    /// asked holds none of that, and it is asked again then.
    Quota {
        asked: u64,
        #[serde(skip)]
        said: Option<Vec<Limit>>,
    },
    /// By what it answers to these words.
    Asked(String),
}

impl Tells {
    /// Hears a line about `quota`, and says whether it was one. An agent that can't say it now leaves what
    /// it said before.
    pub(crate) fn hears(&mut self, line: &Value) -> bool {
        let Tells::Quota { asked, said } = self else {
            return false;
        };
        let snapshot = match line["method"].as_str() {
            Some("quota/status_update") => &line["params"],
            None if line["id"].as_u64() == Some(*asked) => &line["result"],
            Some(_) | None => return false,
        };
        if let Some(pools) = snapshot["pools"].as_array() {
            *said = Some(pools.iter().flat_map(limits_of).collect());
        }
        true
    }
}

/// The limits of one pool of a `quota` snapshot. A pool that can't be used has nothing left to tell of, and
/// a state of a later kind is read as that.
fn limits_of(pool: &Value) -> Vec<Limit> {
    let state = &pool["state"];
    let is_usable = state.is_null() || state == "available" || state == "exhausted";
    let text = |of: &Value, name: &str| of[name].as_str().map(str::to_owned);
    let limit = |meter: &Value| {
        Some(Limit {
            name: text(meter, "label"),
            part: text(pool, "label"),
            lasts: meter["window"].as_str().and_then(lasts),
            used: used_of(meter)?,
            resets: meter["resetsAt"].as_str().and_then(unix_ms),
        })
    };
    let meters = pool["meters"].as_array().filter(|_| is_usable);
    meters.into_iter().flatten().filter_map(limit).collect()
}

/// The share of a meter that is used, in millionths. None: it says no share, as a balance does.
fn used_of(meter: &Value) -> Option<u32> {
    let number = |name: &str| meter[name].as_f64();
    let share = match number("usedPercent") {
        Some(percent) => percent / 100.,
        None => {
            let limit = number("limit").filter(|limit| *limit > 0.)?;
            let used = number("used").or_else(|| number("remaining").map(|left| limit - left));
            used? / limit
        }
    };
    Some((share * MILLIONTHS).round() as u32)
}

/// A length as ISO 8601 writes it, where it is one of whole minutes or of whole months.
fn lasts(window: &str) -> Option<Lasts> {
    let (mut months, mut minutes) = (0, 0);
    let mut count: Option<u64> = None;
    let mut is_time = false;
    for letter in window.strip_prefix('P')?.chars() {
        if let Some(digit) = letter.to_digit(10) {
            let tens = count.unwrap_or(0).checked_mul(10)?;
            count = Some(tens.checked_add(u64::from(digit))?);
            continue;
        }
        if letter == 'T' {
            is_time = true;
            continue;
        }
        let (sum, of_each) = match (is_time, letter) {
            (false, 'Y') => (&mut months, 12),
            (false, 'M') => (&mut months, 1),
            (false, 'W') => (&mut minutes, 7 * MINUTES_A_DAY),
            (false, 'D') => (&mut minutes, MINUTES_A_DAY),
            (true, 'H') => (&mut minutes, 60),
            (true, 'M') => (&mut minutes, 1),
            _ => return None,
        };
        let more = count.take()?.checked_mul(of_each)?;
        *sum = more.checked_add(*sum)?;
    }
    match (u32::try_from(months).ok()?, minutes) {
        (0, 0) => None,
        (0, minutes) => Some(Lasts::Minutes(minutes)),
        (months, 0) => Some(Lasts::Months(months)),
        (_, _) => None,
    }
}

/// What of a plan's limits may stand on the chain, where everybody reads it.
fn shown(limits: Vec<Limit>, sign_ins: &SignIns) -> Told {
    if limits.is_empty() {
        return Told::Unsaid;
    }
    let name = |name: String| {
        let is_an_address = name.contains('@');
        let shown: String = sign_ins.masked(&name).chars().take(LONGEST_NAME).collect();
        (!is_an_address & !shown.trim().is_empty()).then_some(shown)
    };
    let limits = limits.into_iter().take(MOST_LIMITS).map(|limit| Limit {
        name: limit.name.and_then(name),
        part: limit.part.and_then(name),
        ..limit
    });
    Told::Read(limits.map(Into::into).collect())
}

/// Tells the chain how much of the plan is used, once an answer by this command is over. `talk` is the one
/// it was given in.
pub(crate) async fn tells(
    ctx: &Ctx,
    node: &[u8],
    command: &str,
    talk: &Talk,
    adapter: Option<&Knows>,
) {
    let env = ctx.env();
    let program = &env.program;
    let Ok(halo) = env.role(abi::role::HALO) else {
        return;
    };
    let of_this = (node.to_vec(), program.clone(), command.to_owned());
    let Ok(Some(approved)) = APPROVED.row_of(ctx, halo, &of_this) else {
        return;
    };
    let last = PLANS.row_of(ctx, program, &(node.to_vec(), command.to_owned()));
    let last = last.ok().flatten();
    let last = last.filter(|last| last.is_of(approved.by, &approved.file, &approved.folder));
    let is_unsaid = last.as_ref().is_some_and(|last| last.said == Said::Unsaid);
    let sign_ins = &talk.answer.sign_ins;
    let (session, left) = match &talk.tells {
        Tells::Nothing => (None, Told::Unsaid),
        // before it answered, a product may not know yet of the plan it has
        Tells::Quota {
            said: Some(limits), ..
        } if talk.is_answered | !limits.is_empty() => (None, shown(limits.clone(), sign_ins)),
        Tells::Quota { .. } => (None, Told::Unread),
        Tells::Asked(words) => {
            let session = last.and_then(|last: LastRead| last.session);
            let mut asking = Asking::of(approved.folder, session, words);
            let answer = asking.goes(ctx, command).await;
            let limits = match (adapter, answer) {
                (Some(adapter), Some(answer)) => adapter.left(ctx, answer).await,
                (_, _) => None,
            };
            let left = limits.map_or(Told::Unread, |limits| shown(limits, sign_ins));
            (asking.session, left)
        }
    };
    if is_unsaid & (left == Told::Unsaid) {
        return;
    }
    let command = command.to_owned();
    let left = Op::Left {
        command,
        session,
        left,
    };
    // refused where the command is approved no more, and then the plan is nobody's here
    let _ = hosted::land(ctx, &left).await;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Initialize,
    Reopen,
    New,
    Prompt,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Next {
    Waits,
    Writes(Value),
    /// What it answered. None: it could not.
    Over(Option<String>),
}

/// One look, by a start of the command that is told nothing else. It goes on in the session of the look
/// before, so a person finds one more in their own product and not one an answer.
pub(crate) struct Asking {
    folder: String,
    words: String,
    pub(crate) session: Option<String>,
    at: At,
    asked: u64,
    answer: String,
}

impl Asking {
    pub(crate) fn of(folder: String, session: Option<String>, words: &str) -> Asking {
        Asking {
            folder,
            words: words.to_owned(),
            session,
            at: At::Initialize,
            asked: 0,
            answer: String::new(),
        }
    }

    async fn goes(&mut self, ctx: &Ctx, command: &str) -> Option<String> {
        let id = starts(ctx, command).await?;
        let answer = self.asks(ctx, id).await;
        let _ = hosted::stop(ctx, id).await;
        answer
    }

    async fn asks(&mut self, ctx: &Ctx, id: u64) -> Option<String> {
        let mut lines = Lines::default();
        hosted::write(ctx, id, &self.begins()).await.ok()?;
        loop {
            let past = lines.heard();
            let said = hosted::read(ctx, id, past).await;
            let Ok(ApprovedSaid::Output(bytes)) = said else {
                return None;
            };
            lines.hears(past, bytes);
            while let Some(line) = lines.next() {
                match self.heard(&line) {
                    Next::Waits => {}
                    Next::Writes(line) => hosted::write(ctx, id, &line).await.ok()?,
                    Next::Over(answer) => return answer,
                }
            }
        }
    }

    pub(crate) fn begins(&mut self) -> Value {
        self.goes_on(At::Initialize, "initialize", talk::of_ourselves())
    }

    fn goes_on(&mut self, at: At, method: &str, params: Value) -> Value {
        self.at = at;
        self.asked += 1;
        talk::request(self.asked, method, params)
    }

    pub(crate) fn heard(&mut self, line: &Value) -> Next {
        match (line["method"].as_str(), line.get("id")) {
            (Some("session/update"), None) => {
                let update = &line["params"]["update"];
                let is_an_answer = update["sessionUpdate"] == "agent_message_chunk";
                if (self.at == At::Prompt) & is_an_answer {
                    self.answer += update["content"]["text"].as_str().unwrap_or_default();
                }
                Next::Waits
            }
            (Some(method), Some(id)) => {
                let why = format!("it was asked about its plan alone, and gets no {method}");
                Next::Writes(mcp::refused(id, talk::UNKNOWN_METHOD, &why))
            }
            (None, Some(id)) if id.as_u64() == Some(self.asked) => self.came_back(line),
            (_, _) => Next::Waits,
        }
    }

    fn came_back(&mut self, line: &Value) -> Next {
        let error = line.get("error");
        let is_signed_out =
            error.is_some_and(|error| error["code"].as_i64() == Some(talk::NOT_SIGNED_IN));
        let result = &line["result"];
        match (self.at, error) {
            (At::Initialize, None) => {
                let agent = Agent::of(result);
                match (&self.session, agent.reopens()) {
                    (Some(_), Some(method)) => self.opens(At::Reopen, method),
                    (_, _) => self.opens_anew(),
                }
            }
            // the session is gone
            (At::Reopen, Some(_)) if !is_signed_out => self.opens_anew(),
            (At::Reopen, None) => self.prompts(),
            (At::New, None) => match result["sessionId"].as_str() {
                Some(session) => {
                    self.session = Some(session.to_owned());
                    self.prompts()
                }
                None => Next::Over(None),
            },
            (At::Prompt, None) => Next::Over(Some(std::mem::take(&mut self.answer))),
            (_, Some(_)) => Next::Over(None),
        }
    }

    fn opens_anew(&mut self) -> Next {
        self.session = None;
        self.opens(At::New, "session/new")
    }

    fn opens(&mut self, at: At, method: &str) -> Next {
        let mut params = json!({ "cwd": self.folder, "mcpServers": [] });
        if let Some(session) = &self.session {
            params["sessionId"] = json!(session);
        }
        Next::Writes(self.goes_on(at, method, params))
    }

    fn prompts(&mut self) -> Next {
        let words = json!([{ "type": "text", "text": self.words }]);
        let params = json!({ "sessionId": self.session, "prompt": words });
        Next::Writes(self.goes_on(At::Prompt, "session/prompt", params))
    }
}

/// Starts the command under a name no turn has, in place of a look by it that still runs.
async fn starts(ctx: &Ctx, command: &str) -> Option<u64> {
    let name = format!("left-{}", abi::hex(command.as_bytes()));
    if let Some(before) = hosted::held(ctx, &name).await.ok()? {
        let _ = hosted::stop(ctx, before.id).await;
    }
    match hosted::start(ctx, &name, command.to_owned()).await.ok()? {
        ApprovedStart::Started(started) => Some(started.id),
        ApprovedStart::Unapproved | ApprovedStart::Another { .. } => None,
    }
}
