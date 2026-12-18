//! A matching board change ends a pending edit, whichever answer reached us first. A submission
//! left in doubt ends at the height the host names as its frame's last.
use crate::{Batch, Label, Panel, Route, Sketches, Status};
use futures::StreamExt;
use sketch::{Action, Op, Receipt, Reversal, Value, ask};
use view::methods::ChainHeads;
use view::prelude::*;

pub const NEVER_LANDED: &str = "This change didn't reach the network, so nothing was saved.";
const ALREADY_DECIDED: u64 = 0;

async fn known(
    host: Host,
    account: u64,
    request: String,
    until: u64,
) -> Result<Option<Receipt>, Error> {
    let mut heads = host.subscribe::<ChainHeads>(());
    while let Some(head) = heads.next().await {
        let Ok(head) = head else { continue };
        let asked = ask::Receipt {
            account,
            request: request.clone(),
        };
        let Ok(receipt) = host.query(asked).await else {
            continue;
        };
        let last = receipt.is_some() || head.height > until;
        if last {
            return Ok(receipt);
        }
    }
    Err(Error::new(
        view::methods::refusal::REQUEST_CLOSED,
        "the host stopped telling the chain's heads",
    ))
}

impl Sketches {
    pub fn can_create(&self) -> bool {
        self.creating.is_none() && !self.session.seed.is_empty() && self.session.account.is_some()
    }
    pub fn create(&mut self, cx: &mut Context<Self>) {
        if !self.can_create() {
            return;
        }
        let request = self.session.request();
        self.creating = Some(request.clone());
        self.submit(
            request.clone(),
            Op::Create {
                request,
                title: String::new(),
            },
            cx,
        );
        cx.notify();
    }
    pub fn commit(&mut self, batch: Batch, cx: &mut Context<Self>) {
        let applies = self.editable() && !batch.actions.is_empty();
        if !applies {
            return;
        }
        let e = &mut self.editor;
        let added = e.paper.stage(self.session.request(), batch, e.number());
        if !added.is_empty() {
            e.selected = added;
        }
        self.flush(cx);
        cx.notify();
    }
    pub fn reverse(&mut self, redo: bool, cx: &mut Context<Self>) {
        if !self.editable() {
            return;
        }
        if !self.editor.paper.pending.is_empty() {
            let request = self.session.request();
            if !redo && self.editor.paper.undo_last(request) {
                self.flush(cx);
                cx.notify();
            }
            return;
        }
        let Some(cursor) = self.editor.head.as_ref().map(|h| h.cursor) else {
            return;
        };
        let action = if redo {
            cursor.redo.map(Reversal::Redo)
        } else {
            cursor.undo.map(Reversal::Latest)
        };
        if let Some(action) = action {
            self.editor.paper.reverse(self.session.request(), action);
            self.flush(cx);
            cx.notify();
        }
    }
    pub fn flush(&mut self, cx: &mut Context<Self>) {
        let Some(board) = self.session.route.board else {
            return;
        };
        for (key, op) in self.editor.paper.ready(board) {
            self.submit(key, op, cx);
        }
    }
    fn submit(&mut self, key: String, op: Op, cx: &mut Context<Self>) {
        let work = cx.host().ask::<Submit<sketch::Sketch>>(op);
        cx.land(work, move |v, result, cx| match result {
            Ok(Submitted::Applied { output, until, .. }) => match abi::decode(&output) {
                Ok(receipt) => v.applied(&key, receipt, cx),
                Err(_) => v.doubt(key, until, cx),
            },
            Ok(Submitted::InDoubt { until, .. }) => v.doubt(key, until, cx),
            Ok(Submitted::Refused { refusal, .. }) if refusal.code == "already_exists" => {
                v.doubt(key, ALREADY_DECIDED, cx)
            }
            Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
                v.refused(&key, refusal.message, cx)
            }
        })
        .detach();
    }
    fn doubt(&mut self, key: String, until: u64, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        let known = known(cx.host(), account, key.clone(), until);
        cx.land(known, move |v, receipt, cx| match receipt {
            Ok(Some(receipt)) => v.applied(&key, receipt, cx),
            Ok(None) => v.refused(&key, NEVER_LANDED.into(), cx),
            Err(e) => v.failure(e, cx),
        })
        .detach();
    }
    fn applied(&mut self, key: &str, receipt: Receipt, cx: &mut Context<Self>) {
        let created = self.creating.as_deref() == Some(key);
        if created {
            self.creating = None;
            if self.session.route.board.is_none() {
                self.open(
                    Route {
                        board: Some(receipt.board),
                        change: None,
                    },
                    cx,
                );
            }
        } else if let Some(d) = self
            .editor
            .paper
            .pending
            .iter_mut()
            .find(|d| d.request == key)
        {
            d.status = Status::Applied;
            self.refresh(cx);
        }
        cx.notify();
    }
    pub(crate) fn refused(&mut self, key: &str, message: String, cx: &mut Context<Self>) {
        let created = self.creating.as_deref() == Some(key);
        if created {
            self.creating = None;
            self.editor.failed = Some(message);
        } else {
            let rejected = self.editor.paper.reject(key);
            if rejected.is_empty() {
                return;
            }
            for (s, d) in rejected {
                self.editor.settled(&s);
                let reason = if d.request == key {
                    message.clone()
                } else {
                    "Earlier edit was refused".into()
                };
                self.editor.rejected.push((d, reason));
            }
            self.refresh(cx);
        }
        cx.notify();
    }
    pub(super) fn label(&mut self, label: Label, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        let value = match label {
            Label::Title => e.head.as_ref().map(|h| h.board.title.as_str()),
            Label::Object(id) => e.paper.scene.objects.get(&id).map(|o| o.text()),
            Label::New(_) => Some(""),
        };
        if let Some(value) = value {
            e.text.reset(value);
            e.editing = Some((label, e.number()));
            e.panel = Panel::Text;
            cx.notify();
        }
    }
    pub fn finish_text(&mut self, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        let Some((label, since)) = e.editing.take() else {
            return;
        };
        e.panel = Panel::None;
        cx.notify();
        let text = e.text.text().to_owned();
        let mut batch = Batch::default();
        match label {
            Label::Title => {
                if e.head.as_ref().is_some_and(|h| h.board.title != text) {
                    batch.actions.push(Action::Rename { title: text, since });
                }
            }
            Label::Object(id) => {
                if e.paper
                    .scene
                    .objects
                    .get(&id)
                    .is_none_or(|o| o.text() != text)
                {
                    batch.set(id, since, vec![Value::Text(text)]);
                }
            }
            Label::New(at) => {
                if !text.is_empty() {
                    let mut values: Vec<Value> = e
                        .style
                        .iter()
                        .filter(|v| sketch::Kind::Text.takes(v))
                        .cloned()
                        .collect();
                    values.push(Value::Text(text));
                    values.push(Value::Area(sketch::Area {
                        origin: at,
                        width: e.default_size()[0],
                        height: e.default_size()[1],
                    }));
                    batch.actions.push(Action::Add {
                        name: "text".into(),
                        kind: sketch::Kind::Text,
                        values,
                        points: vec![],
                    });
                }
            }
        }
        self.commit(batch, cx);
    }
    pub(super) fn conflict(&self) -> Option<(Label, String)> {
        let (draft, _) = self.editor.rejected.last()?;
        draft.batch.actions.iter().find_map(|a| match a {
            Action::Rename { title, .. } => Some((Label::Title, title.clone())),
            Action::Set { object, values, .. } => values.iter().find_map(|v| {
                if let Value::Text(t) = v {
                    Some((Label::Object(*object), t.clone()))
                } else {
                    None
                }
            }),
            _ => None,
        })
    }
    pub fn reedit(&mut self, cx: &mut Context<Self>) {
        let Some((label, text)) = self.conflict() else {
            return;
        };
        if matches!(label,Label::Object(id) if !self.editor.paper.scene.objects.contains_key(&id)) {
            return;
        }
        self.editor.rejected.pop();
        self.label(label, cx);
        self.editor.text.reset(&text);
        cx.notify();
    }
}
