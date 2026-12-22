//! Send an op: any program's op as JSON, hex or base64, typed on its page or handed in by a link
//! (`program/<name>/send/<op>`), shown in the program's own words before the seated key signs it.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use abi::BlobId;
use borsh_json::Interface;
use view::Host;
use view::methods::{BlobGet, Call, Description, NamedSubmit, ProgramDescribe, Submitted};
use view::prelude::*;

use crate::state::{Note, blob_ref};
use crate::{Explorer, decode, words};

/// The longest route the host hands a view (`host.route`).
const ROUTE_BYTES: usize = 256;

/// Each program code's interface, by the code's id, as its schema section reads.
pub(crate) type Schemas = Rc<RefCell<BTreeMap<BlobId, Rc<Interface>>>>;

/// The op being sent to one program.
pub(crate) struct Sending {
    pub(crate) program: String,
    pub(crate) op: TextField,
    pub(crate) read: Read,
    pub(crate) busy: bool,
    pub(crate) problem: Option<String>,
    asked: u64,
    sent: Option<u64>,
}

/// What the typed op reads as.
pub(crate) enum Read {
    /// nothing typed
    Empty,
    /// the program's schema or words are being read
    Reading,
    /// the op's bytes, and what the program says they do
    Op { bytes: Vec<u8>, said: Description },
    /// why the text is no op of this program
    Unread(String),
}

/// An op as it was written: JSON for the program's schema, or its bytes.
#[derive(Debug, PartialEq)]
pub(crate) enum Spelled {
    Json(serde_json::Value),
    Bytes(Vec<u8>),
}

impl Sending {
    pub(crate) fn ready(&self) -> bool {
        matches!(self.read, Read::Op { .. }) && !self.busy
    }
}

pub(crate) fn spelled(text: &str) -> Result<Spelled, String> {
    let text = text.trim();
    if text.starts_with(['{', '"']) {
        return serde_json::from_str(text)
            .map(Spelled::Json)
            .map_err(|error| words::not_json(&error.to_string()));
    }
    let digits = text.strip_prefix("0x").unwrap_or(text);
    if let Some(bytes) = design::unhex(digits) {
        return Ok(Spelled::Bytes(bytes));
    }
    base64(text)
        .map(Spelled::Bytes)
        .ok_or_else(|| words::NOT_AN_OP.to_owned())
}

fn base64(text: &str) -> Option<Vec<u8>> {
    use base64::Engine as _;
    use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
    let bare = text.trim_end_matches('=');
    let standard = STANDARD_NO_PAD.decode(bare);
    standard.or_else(|_| URL_SAFE_NO_PAD.decode(bare)).ok()
}

pub(crate) fn linked(route: &str) -> Option<(String, String)> {
    let rest = route.strip_prefix("program/")?;
    let (program, op) = match rest.split_once("/send/") {
        Some((program, op)) => (program, op),
        None => (rest.strip_suffix("/send")?, ""),
    };
    Some((program.to_owned(), op.to_owned()))
}

async fn interface(host: &Host, program: &str, schemas: &Schemas) -> Result<Rc<Interface>, String> {
    let unread = |refusal: Error| words::code_unread(program, &design::sentence(&refusal));
    let asked = programs_contract::ask::Program(program.to_owned());
    let (_, entry) = host.query(asked).await.map_err(unread)?;
    let entry = entry.ok_or_else(|| words::nothing_runs_as(program))?;
    if let Some(known) = schemas.borrow().get(&entry.code) {
        return Ok(known.clone());
    }
    let code = host
        .ask::<BlobGet>(blob_ref(&entry.code))
        .await
        .map_err(unread)?
        .ok_or_else(|| words::code_not_held(program))?;
    let section = ::program::section::find(&code, ::program::schema::SECTION)
        .ok_or_else(|| words::no_schema(program))?;
    let read = Interface::read(section).map_err(|_| words::bad_schema(program))?;
    let interface = Rc::new(read);
    schemas.borrow_mut().insert(entry.code, interface.clone());
    Ok(interface)
}

async fn op_bytes(
    host: &Host,
    program: &str,
    spelled: Spelled,
    schemas: &Schemas,
) -> Result<(Vec<u8>, Description), String> {
    let bytes = match spelled {
        Spelled::Bytes(bytes) => bytes,
        Spelled::Json(op) => {
            let interface = interface(host, program, schemas).await?;
            interface
                .encode_op(&op)
                .map_err(|fault| fault.to_string())?
        }
    };
    let described = host.ask::<ProgramDescribe>((program.to_owned(), bytes.clone()));
    let said = described.await.ok().flatten();
    let said = said.unwrap_or_else(|| decode::bytes(program, &bytes));
    Ok((bytes, said))
}

impl Explorer {
    pub(crate) fn open_send(&mut self, program: String, op: &str, cx: &mut Context<Self>) {
        self.sending = Some(Sending {
            program,
            op: TextField::new(op),
            read: Read::Empty,
            busy: false,
            problem: None,
            asked: 0,
            sent: None,
        });
        self.read_op(cx);
    }

    pub(crate) fn close_send(&mut self, cx: &mut Context<Self>) {
        self.sending = None;
        cx.notify();
    }

    pub(crate) fn send_link(&self) -> Option<String> {
        let sending = self.sending.as_ref()?;
        let Read::Op { bytes, .. } = &sending.read else {
            return None;
        };
        use base64::Engine as _;
        let program = &sending.program;
        let fits = |op: &String| format!("program/{program}/send/{op}").len() <= ROUTE_BYTES;
        let mint = |op: String| {
            let mut tail = vec!["program"];
            tail.extend(program.split('/'));
            tail.extend(["send", op.as_str()]);
            ducklink::mint(&self.session_chain, "explorer", &tail)
        };
        let json = match spelled(&sending.op.text()) {
            Ok(Spelled::Json(op)) => Some(op.to_string()),
            _ => None,
        };
        let base64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
        let reads_back = matches!(spelled(&base64), Ok(Spelled::Bytes(read)) if read == *bytes);
        let hex = format!("0x{}", abi::hex(bytes));
        json.into_iter()
            .chain(reads_back.then_some(base64))
            .chain([hex])
            .filter(fits)
            .find_map(mint)
    }

    pub(crate) fn read_op(&mut self, cx: &mut Context<Self>) {
        let Some(sending) = &mut self.sending else {
            return;
        };
        sending.asked += 1;
        sending.problem = None;
        let asked = sending.asked;
        let text = sending.op.text().trim().to_owned();
        if text.is_empty() {
            sending.read = Read::Empty;
            cx.notify();
            return;
        }
        let spelled = match spelled(&text) {
            Ok(spelled) => spelled,
            Err(why) => {
                sending.read = Read::Unread(why);
                cx.notify();
                return;
            }
        };
        sending.read = Read::Reading;
        let program = sending.program.clone();
        let host = cx.host();
        let schemas = self.schemas.clone();
        let read = async move {
            let read = op_bytes(&host, &program, spelled, &schemas).await;
            Ok::<_, Error>(read)
        };
        cx.land(read, move |view, read, cx| {
            let Some(sending) = view
                .sending
                .as_mut()
                .filter(|sending| sending.asked == asked)
            else {
                return;
            };
            sending.read = match read {
                Ok(Ok((bytes, said))) => Read::Op { bytes, said },
                Ok(Err(why)) => Read::Unread(why),
                Err(refusal) => Read::Unread(design::sentence(&refusal)),
            };
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn send_op(&mut self, cx: &mut Context<Self>) {
        self.sends += 1;
        let send = self.sends;
        let Some(sending) = self.sending.as_mut().filter(|sending| sending.ready()) else {
            return;
        };
        let Read::Op { bytes, said } = &sending.read else {
            return;
        };
        let title = said.title.clone();
        let call = Call {
            target: sending.program.clone(),
            body: bytes.clone(),
        };
        sending.busy = true;
        sending.sent = Some(send);
        sending.problem = None;
        self.note = None;
        let ask = cx.host().ask::<NamedSubmit>(call);
        cx.land(ask, move |view, answer, cx| {
            view.sent(send, &title, answer, cx)
        })
        .detach();
        cx.notify();
    }

    fn sent(
        &mut self,
        send: u64,
        title: &str,
        answer: Result<Submitted, Error>,
        cx: &mut Context<Self>,
    ) {
        let applied = matches!(answer, Ok(Submitted::Applied { .. }));
        let outcome = match design::failure(&answer) {
            Some(problem) => Some(Note::Refused(problem)),
            None => applied.then(|| Note::Sent(words::sent(title))),
        };
        cx.notify();
        let form_of_this_send = self
            .sending
            .as_mut()
            .filter(|sending| sending.sent == Some(send));
        let Some(sending) = form_of_this_send else {
            if let Some(outcome) = outcome {
                self.note = Some(outcome);
            }
            return;
        };
        sending.busy = false;
        sending.sent = None;
        match outcome {
            Some(Note::Refused(problem)) => sending.problem = Some(problem),
            Some(sent) => {
                self.sending = None;
                self.note = Some(sent);
            }
            None => {}
        }
    }
}
