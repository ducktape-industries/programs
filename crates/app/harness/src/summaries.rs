//! Summary streams retain only their terminal answer. A summary the model refuses leaves what it
//! would have covered out of the context (`unsummarized`); one no answer came for is a final error,
//! unless the turn behind it can go on uncompacted.
use ::program::{Error, ExecCtx};
use abi::role::halo::http;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

use crate::{Event, ThreadRow, Wire, wire};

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
            SummaryFlow::Open => match serde_json::from_str::<model_wire::SummaryEvent>(&data) {
                Ok(model_wire::SummaryEvent::Summary(summary)) => answer(200, &summary),
                Ok(model_wire::SummaryEvent::Failed(failure)) => answer(400, &failure),
                Ok(model_wire::SummaryEvent::Unknown) => SummaryFlow::Open,
                Err(error) => SummaryFlow::Broken(format!(
                    "the summary event is not the harness wire: {error}"
                )),
            },
            SummaryFlow::Answer(_) => SummaryFlow::Broken(
                "the summary stream carried data after its terminal answer".into(),
            ),
            broken @ SummaryFlow::Broken(_) => broken,
        };
    }
    STREAMS.put(ctx, &thread, &stream);
    Ok(())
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

pub(crate) fn read(
    ctx: &ExecCtx,
    thread: u64,
    wire: Wire,
    response: &http::Response,
) -> wire::Summarized {
    let streamed = response.status == 200 && response.body.is_empty();
    if !streamed {
        return wire::summarized(wire, response);
    }
    match STREAMS.get(ctx, &thread) {
        Ok(Some(SummaryStream {
            flow: SummaryFlow::Answer(answer),
            ..
        })) => {
            let answer = http::Response {
                status: answer.status,
                headers: answer.headers,
                body: answer.body,
            };
            wire::summarized(wire, &answer)
        }
        Ok(Some(SummaryStream {
            flow: SummaryFlow::Broken(text),
            ..
        })) => wire::Summarized::Failed(text),
        Ok(_) => {
            wire::Summarized::Failed("the summary stream ended without a completed summary".into())
        }
        Err(error) => {
            wire::Summarized::Failed(format!("the summary stream could not be read: {error}"))
        }
    }
}

pub(crate) fn refused(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    through: u64,
    text: String,
) -> Result<(), Error> {
    let asked_while_idle = crate::idle_compaction::due(ctx, thread.id);
    let asked_to_change_model = crate::model_change::active(ctx, thread.id)?;
    let the_context_need_not_shrink_yet = asked_while_idle || asked_to_change_model;
    if the_context_need_not_shrink_yet {
        return unanswered(ctx, thread, text);
    }
    crate::unsummarized::leave_out(ctx, thread, through, text)
}

pub(crate) fn unanswered(ctx: &ExecCtx, thread: &mut ThreadRow, text: String) -> Result<(), Error> {
    crate::turns::unhold(ctx, thread)?;
    let text = format!("the conversation could not compact: {text}");
    let input_came_while_idle = crate::idle_compaction::due(ctx, thread.id) && thread.due();
    if input_came_while_idle {
        crate::idle_compaction::ended(ctx, thread.id);
        crate::optional_compaction::pass_over(ctx, thread.id);
        return crate::turns::go_on_uncompacted(ctx, thread, text);
    }
    match crate::optional_compaction::failed(ctx, thread.id)? {
        true => crate::turns::go_on_uncompacted(ctx, thread, text),
        false => crate::turns::give_up_compacting(ctx, thread, text),
    }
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
