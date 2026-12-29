//! Send an op: any program's op as JSON, hex or base64, typed on its page or handed in by a link
//! (`program/<name>/send/<op>`), shown in the program's own words before the seated key signs it.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use abi::BlobId;
use borsh_json::Interface;
use view::methods::{BlobGet, Call, Description, NamedSubmit, Submitted};
use view::prelude::*;
use view::{Host, WeakEntity};

use crate::state::{Note, blob_ref};
use crate::tx::described;
use crate::{Explorer, words};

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
    reading: Option<Task<()>>,
    schemas: Schemas,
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
    fn open(program: String, op: &str, schemas: Schemas, cx: &mut Context<Self>) -> Self {
        let mut sending = Self {
            program,
            op: TextField::new(op),
            read: Read::Empty,
            busy: false,
            problem: None,
            reading: None,
            schemas,
        };
        sending.read_op(cx);
        sending
    }

    pub(crate) fn ready(&self) -> bool {
        matches!(self.read, Read::Op { .. }) && !self.busy
    }

    pub(crate) fn read_op(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.problem = None;
        self.reading = None;
        let text = self.op.text().trim().to_owned();
        if text.is_empty() {
            self.read = Read::Empty;
            return;
        }
        let spelled = match spelled(&text) {
            Ok(spelled) => spelled,
            Err(why) => {
                self.read = Read::Unread(why);
                return;
            }
        };
        self.read = Read::Reading;
        let (host, program, schemas) = (cx.host(), self.program.clone(), self.schemas.clone());
        let read =
            async move { Ok::<_, Error>(op_bytes(&host, &program, spelled, &schemas).await) };
        self.reading = Some(cx.land(read, |sending, read, cx| {
            sending.read = match read {
                Ok(Ok((bytes, said))) => Read::Op { bytes, said },
                Ok(Err(why)) => Read::Unread(why),
                Err(refusal) => Read::Unread(design::sentence(&refusal)),
            };
            cx.notify();
        }));
    }

    fn goes(&mut self, cx: &mut Context<Self>) -> Option<(String, Call)> {
        if self.busy {
            return None;
        }
        let Read::Op { bytes, said } = &self.read else {
            return None;
        };
        let call = Call {
            target: self.program.clone(),
            body: bytes.clone(),
        };
        let title = said.title.clone();
        self.busy = true;
        self.problem = None;
        cx.notify();
        Some((title, call))
    }

    fn ended(&mut self, problem: Option<String>, cx: &mut Context<Self>) {
        self.busy = false;
        self.problem = problem;
        cx.notify();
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
        .ok_or_else(|| say!(this_reads_as_neither_json).to_owned())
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
    let mut said = described(host, program, bytes.clone(), None).await;
    if said.title.is_empty() {
        said.title = view::described::sized(program, bytes.len() as u64);
    }
    Ok((bytes, said))
}

impl Explorer {
    pub(crate) fn open_send(&mut self, op: &str, cx: &mut Context<Self>) {
        let Some(page) = self.program_on_show().cloned() else {
            return;
        };
        let (program, schemas) = (page.get().name.clone(), self.schemas.clone());
        let sending = cx.new(|cx| Sending::open(program, op, schemas, cx));
        page.update(cx, |page, cx| {
            page.sending = Some(sending);
            cx.notify();
        });
    }

    pub(crate) fn close_send(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = &self.open_program {
            page.update(cx, |page, cx| {
                page.sending = None;
                cx.notify();
            });
        }
    }

    pub(crate) fn sending(&self) -> Option<Entity<Sending>> {
        let page = self.program_on_show()?.get();
        page.sending.clone()
    }

    pub(crate) fn send_link(&self, sending: &Sending) -> Option<String> {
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
        if let Some(sending) = self.sending() {
            sending.update(cx, Sending::read_op);
        }
    }

    pub(crate) fn send_op(&mut self, cx: &mut Context<Self>) {
        let Some(sending) = self.sending() else {
            return;
        };
        let Some((title, call)) = sending.update(cx, Sending::goes) else {
            return;
        };
        self.here.note = None;
        let ask = cx.host().ask::<NamedSubmit>(call);
        let form = sending.downgrade();
        cx.land(ask, move |view, answer, cx| {
            view.sent(&form, &title, &answer, cx);
        })
        .detach();
        cx.notify();
    }

    fn sent(
        &mut self,
        form: &WeakEntity<Sending>,
        title: &str,
        answer: &Result<Submitted, Error>,
        cx: &mut Context<Self>,
    ) {
        let is_applied = matches!(answer, Ok(Submitted::Applied { .. }));
        let sent_from = form.upgrade();
        let open = self
            .sending()
            .filter(|open| sent_from.as_ref() == Some(open));
        match (design::failure(answer), open) {
            (Some(problem), Some(form)) => {
                form.update(cx, |form, cx| form.ended(Some(problem), cx));
            }
            (Some(problem), None) => self.here.note = Some(Note::Refused(problem)),
            (None, open) if is_applied => {
                if open.is_some() {
                    self.close_send(cx);
                }
                self.did(words::sent(title), cx);
            }
            (None, Some(form)) => form.update(cx, |form, cx| form.ended(None, cx)),
            (None, None) => {}
        }
        cx.notify();
    }
}
