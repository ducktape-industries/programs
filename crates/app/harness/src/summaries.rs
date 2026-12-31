//! Summary streams retain only their terminal answer, which comes whole where the words are encrypted. A
//! summary the model refuses leaves what it would have covered out of the context (`unsummarized`), or
//! passes over an idle compaction; one no answer came for lets the turn behind it go on uncompacted, else
//! is asked again as a turn is.
use ::program::{Error, ExecCtx, QueryCtx};
use abi::role::halo::http;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

use crate::resume::Failure;
use crate::{Event, ThreadRow, wire};

const STREAMS: Map<u64, SummaryStream> = Map::new("summary-stream/");
pub(crate) const STREAMS_TABLE: ::program::schema::Table = STREAMS.table();

#[derive(BorshDeserialize, BorshSerialize, BorshSchema)]
struct SummaryStream {
    next_seq: u64,
    flow: SummaryFlow,
}

#[derive(BorshDeserialize, BorshSerialize, BorshSchema)]
enum SummaryFlow {
    Open,
    Answer(SummaryAnswer),
    Broken(String),
}

#[derive(BorshDeserialize, BorshSerialize, BorshSchema)]
struct SummaryAnswer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

pub(crate) fn clear(ctx: &ExecCtx, thread: u64) {
    STREAMS.remove(ctx, &thread);
}

pub(crate) fn began(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    let stream = STREAMS.get(ctx, &thread)?;
    Ok(stream.is_some_and(|stream| stream.next_seq > 0))
}

pub(crate) fn streamed(ctx: &ExecCtx, thread: u64, event: &Event) -> Result<(), Error> {
    let kept = STREAMS.get(ctx, &thread)?;
    let mut stream = match kept.filter(|_| event.seq != 0) {
        Some(kept) => kept,
        None => SummaryStream {
            next_seq: 0,
            flow: SummaryFlow::Open,
        },
    };
    if event.seq < stream.next_seq {
        return Ok(());
    }
    if event.seq > stream.next_seq {
        stream.flow = SummaryFlow::Broken(format!(
            "summary event {} arrived where {} was due",
            event.seq, stream.next_seq
        ));
    }
    stream.next_seq = event.seq + 1;
    if let Some(data) = model_wire::event_data(&event.data) {
        stream.flow = match stream.flow {
            SummaryFlow::Open => goes_on(&data),
            SummaryFlow::Answer(_) => SummaryFlow::Broken(
                "the summary stream carried data after its terminal answer".into(),
            ),
            broken @ SummaryFlow::Broken(_) => broken,
        };
    }
    STREAMS.put(ctx, &thread, &stream);
    Ok(())
}

fn goes_on(data: &str) -> SummaryFlow {
    match serde_json::from_str::<model_wire::SummaryEvent>(data) {
        Ok(model_wire::SummaryEvent::Summary(summary)) => answer(200, &summary),
        Ok(model_wire::SummaryEvent::Failed(failure)) => answer(400, &failure),
        Ok(model_wire::SummaryEvent::Unknown) => SummaryFlow::Open,
        Err(error) => SummaryFlow::Broken(format!(
            "the summary event is not the harness wire: {error}"
        )),
    }
}

fn answer(status: u16, body: &impl serde::Serialize) -> SummaryFlow {
    match serde_json::to_vec(body) {
        Ok(body) => SummaryFlow::Answer(SummaryAnswer {
            status,
            headers: Vec::new(),
            body,
        }),
        Err(error) => SummaryFlow::Broken(format!("the summary could not be encoded: {error}")),
    }
}

pub(crate) fn read(ctx: &ExecCtx, thread: u64, response: &http::Response) -> wire::Summarized {
    if came_as_a_stream(response) {
        return match STREAMS.get(ctx, &thread) {
            Ok(stream) => ended(stream.map_or(SummaryFlow::Open, |stream| stream.flow)),
            Err(error) => {
                wire::Summarized::Failed(format!("the summary stream could not be read: {error}"))
            }
        };
    }
    match model_wire::event_data(&response.body) {
        Some(data) => ended(goes_on(&data)),
        None => wire::summarized(response),
    }
}

fn ended(flow: SummaryFlow) -> wire::Summarized {
    match flow {
        SummaryFlow::Answer(answer) => wire::summarized(&http::Response {
            status: answer.status,
            headers: answer.headers,
            body: answer.body,
        }),
        SummaryFlow::Broken(text) => wire::Summarized::Failed(text),
        SummaryFlow::Open => {
            wire::Summarized::Failed("the summary stream ended without a completed summary".into())
        }
    }
}

fn came_as_a_stream(response: &http::Response) -> bool {
    response.status == 200 && response.body.is_empty()
}

pub(crate) fn refused(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    through: u64,
    text: String,
) -> Result<(), Error> {
    if crate::model_change::active(ctx, thread.id)? {
        return gives_up(ctx, thread, text);
    }
    if crate::idle_compaction::due(ctx, thread.id) {
        crate::turns::unhold(ctx, thread)?;
        return pass_over_while_idle(ctx, thread, could_not_compact(&text));
    }
    crate::unsummarized::leave_out(ctx, thread, through, text)
}

pub(crate) fn failed(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    text: String,
    response: &http::Response,
) -> Result<Option<Failure>, Error> {
    if came_as_a_stream(response) {
        return unanswered(ctx, thread, Failure::broke(text));
    }
    let failure = Failure::answered(text, response);
    let asked_again = failure.again.is_some() && !thread.closed;
    match asked_again {
        true => Ok(Some(failure)),
        false => unanswered(ctx, thread, failure),
    }
}

pub(crate) fn unanswered(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    failure: Failure,
) -> Result<Option<Failure>, Error> {
    crate::turns::hears_what_came(ctx, thread)?;
    let input_came_while_idle = crate::idle_compaction::due(ctx, thread.id) && thread.due();
    if input_came_while_idle {
        pass_over_while_idle(ctx, thread, could_not_compact(&failure.text))?;
        return Ok(None);
    }
    if crate::optional_compaction::failed(ctx, thread.id)? {
        crate::turns::go_on_uncompacted(ctx, thread, could_not_compact(&failure.text))?;
        return Ok(None);
    }
    let asked_again = failure.again.is_some() && !thread.closed;
    if asked_again {
        return Ok(Some(failure));
    }
    gives_up(ctx, thread, failure.text)?;
    Ok(None)
}

fn pass_over_while_idle(ctx: &ExecCtx, thread: &mut ThreadRow, text: String) -> Result<(), Error> {
    crate::failures::compaction_over(ctx, thread)?;
    crate::idle_compaction::ended(ctx, thread.id);
    crate::optional_compaction::pass_over(ctx, thread.id);
    crate::turns::go_on_uncompacted(ctx, thread, text)
}

fn gives_up(ctx: &ExecCtx, thread: &mut ThreadRow, text: String) -> Result<(), Error> {
    crate::turns::unhold(ctx, thread)?;
    crate::turns::give_up_compacting(ctx, thread, could_not_compact(&text))
}

fn could_not_compact(why: &str) -> String {
    format!("the conversation could not compact: {why}")
}

const REQUEST_IDS: [&str; 2] = ["request-id", "x-request-id"];

pub(crate) fn with_request_ids(text: String, response: &http::Response) -> String {
    let named: Vec<String> = response
        .headers
        .iter()
        .filter(|(name, _)| REQUEST_IDS.iter().any(|id| name.eq_ignore_ascii_case(id)))
        .map(|(name, value)| format!("{}: {value}", name.to_ascii_lowercase()))
        .collect();
    match named.is_empty() {
        true => text,
        false => format!("{text} ({})", named.join(", ")),
    }
}
