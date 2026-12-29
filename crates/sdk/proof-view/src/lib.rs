//! What "Encryption details" shows, for every view that offers it: the bytes the network holds of
//! something sealed, and the public keys of who is in its conversation now.

#[macro_use(say)]
extern crate view as _;

use conversations_contract::{Resource, ask};
use sha2::{Digest, Sha256};
use view::design::{self, Answers, Ladder, ValueToCopy};
use view::prelude::*;
use view::{Div, Stateful};

const BYTES_SHOWN: usize = 64;
const WORDS_SHOWN: usize = 3;

pub const ENCRYPTED: Words = crate::sentences::encrypted;
pub const ENCRYPTION_DETAILS: Words = crate::sentences::encryption_details;

/// A sealed conversation's message as the network holds it, none where it holds none, and the public
/// keys of who is in the conversation now, by account: one who joined since could not open that message,
/// and one who left could.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub bytes: Option<Vec<u8>>,
    pub keys: Vec<(u64, [u8; 32])>,
}

pub async fn held(host: Host, resource: Resource, seq: u64) -> Result<Held, Error> {
    let posted = ask::MlsSealed {
        resource: resource.clone(),
        after: seq.saturating_sub(1),
        limit: 1,
    };
    let group = ask::Group { resource };
    let (posted, group) = futures::future::try_join(host.query(posted), host.query(group)).await?;
    let bytes = (posted.into_iter())
        .find(|row| row.seq == seq)
        .map(|row| row.message);
    let mut keys: Vec<(u64, [u8; 32])> = (group.into_iter())
        .flat_map(|group| group.leaves)
        .flatten()
        .map(|leaf| (leaf.account, leaf.mls_signature_key))
        .collect();
    keys.sort();
    Ok(Held { bytes, keys })
}

pub fn block_link(height: u64) -> String {
    format!("duck://explorer/block/{height}")
}

/// The sections of a card in the view `V`, each `id` its own on the page. A press on a block leaves the
/// card by `leaves`, and a press on a hash or a key is answered in `answers`.
pub struct Card<'a, V> {
    pub id: &'static str,
    pub ladder: &'a Ladder,
    pub theme: &'a Theme,
    pub given: &'a Answers,
    pub answers: fn(&mut V) -> &mut Answers,
    pub leaves: fn(&mut V, &mut Context<V>),
}

pub fn column(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .text_color(theme.foreground)
}

pub fn section() -> Div {
    div().flex().flex_col().gap(design::space::XS)
}

impl<V: 'static> Card<'_, V> {
    fn named(&self, part: &str) -> String {
        format!("{}-{part}", self.id)
    }

    pub fn about(&self, said: impl Into<SharedString>) -> Div {
        div()
            .text_type(self.ladder.caption)
            .text_color(self.theme.muted)
            .child(said.into())
    }

    pub fn title(&self) -> Stateful<Div> {
        div()
            .id(self.named("title"))
            .flex()
            .items_center()
            .gap(design::space::SM)
            .role(Role::Heading)
            .aria_level(2)
            .text_type(self.ladder.title)
            .child(design::icon("lock", self.ladder.icon))
            .child(ENCRYPTED)
    }

    /// The words the bytes open to, under whose they are.
    pub fn words(&self, whose: impl Into<SharedString>, said: impl Into<SharedString>) -> Div {
        let said = div()
            .id(self.named("words"))
            .text_type(self.ladder.body)
            .line_clamp(WORDS_SHOWN)
            .child(said.into());
        section().child(self.about(whose)).child(said)
    }

    pub fn reading(&self, what: impl Into<SharedString>, said: impl Into<SharedString>) -> Div {
        let reading = design::dots(self.named("reading"), said, self.theme);
        section().child(self.about(what)).child(reading)
    }

    /// A line in the bytes' place: that the network holds none, or why they did not read.
    pub fn remark(&self, said: impl Into<SharedString>) -> Stateful<Div> {
        let said: SharedString = said.into();
        self.about(said.clone())
            .id(self.named("remark"))
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .aria_label(said.clone())
            .aria_value(said)
    }

    /// What the network holds since the block at `height`: its first bytes and length, what it hashes to
    /// and that block.
    pub fn sealed(
        &self,
        what: impl Into<SharedString>,
        bytes: &[u8],
        height: u64,
        cx: &mut Context<V>,
    ) -> Div {
        let head = div()
            .flex()
            .justify_between()
            .child(self.about(what))
            .child(self.about(say!(bytes, bytes = bytes.len())));
        let shown = &bytes[..bytes.len().min(BYTES_SHOWN)];
        let rest = (bytes.len() > shown.len()).then_some(" …");
        let written = format!("{}{}", grouped(shown, 1), rest.unwrap_or_default());
        let written = design::mono(written).whitespace_normal();
        let plate = div()
            .id(self.named("bytes"))
            .p(design::space::SM)
            .bg(self.theme.surface_raised)
            .child(written.text_type(self.ladder.caption));
        let hash = Sha256::digest(bytes);
        let hash = self
            .value(self.named("hash"), "SHA-256", &hash)
            .shown(grouped(&hash, 4))
            .copies(self.given, self.answers, cx)
            .text_type(self.ladder.caption);
        let block = self.block(height, cx);
        section()
            .child(head)
            .child(plate)
            .child(self.fact("SHA-256", hash))
            .child(self.fact(say!(block), block))
    }

    fn block(&self, height: u64, cx: &mut Context<V>) -> Stateful<Div> {
        let leaves = self.leaves;
        let open = cx.listener(move |view, _: &ClickEvent, _, cx| {
            leaves(view, cx);
            cx.host().open_link(&block_link(height));
            cx.notify();
        });
        div()
            .id(self.named("block"))
            .resource(block_link(height))
            .role(Role::Link)
            .aria_label(say!(open_block_height_in_explorer, height))
            .focusable()
            .flex()
            .items_center()
            .min_h(self.ladder.hit)
            .text_type(self.ladder.caption)
            .text_decoration_1()
            .on_click(open)
            .child(design::grouped(height))
    }

    /// Whose keys `what` they are, each account's name once over its own.
    pub fn keys(
        &self,
        what: impl Into<SharedString>,
        keys: &[(u64, [u8; 32])],
        whose: impl Fn(u64) -> String,
        cx: &mut Context<V>,
    ) -> Div {
        let rows = keys.iter().enumerate().map(|(at, (account, key))| {
            let is_first = at == 0 || keys[at - 1].0 != *account;
            let whose = whose(*account);
            let (head, tail) = (grouped(&key[..6], 2), grouped(&key[30..], 2));
            let named = say!(public_key_of_who, who = &whose);
            let key = self
                .value(self.named(&format!("key-{at}")), named, key)
                .shown(format!("{head} … {tail}"))
                .heard(grouped(key, 2))
                .copies(self.given, self.answers, cx)
                .text_type(self.ladder.caption)
                .flex_none();
            let name = div()
                .min_w(px(0.))
                .truncate()
                .text_type(self.ladder.body)
                .children(is_first.then_some(whose));
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(design::space::MD)
                .child(name)
                .child(key)
        });
        let rows: Vec<Div> = rows.collect();
        section()
            .pt(design::space::LG)
            .border_t_1()
            .border_color(self.theme.border)
            .child(self.about(what))
            .children(rows)
    }

    fn fact(&self, name: impl Into<SharedString>, value: impl IntoElement) -> Div {
        let name = self.about(name).w(design::widths::NUMBER).flex_none();
        let value = div().flex_1().min_w(px(0.)).child(value);
        div()
            .flex()
            .items_center()
            .gap(design::space::MD)
            .child(name)
            .child(value)
    }

    /// Bytes a person compares elsewhere: read in groups, copied as the hex every tool takes.
    fn value(&self, id: String, what: impl Into<SharedString>, bytes: &[u8]) -> ValueToCopy<'_> {
        let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        design::value_to_copy(id, what, hex, self.ladder, self.theme).mono()
    }
}

fn grouped(bytes: &[u8], each: usize) -> String {
    let hex = |group: &[u8]| group.iter().map(|byte| format!("{byte:02x}")).collect();
    bytes
        .chunks(each)
        .map(hex)
        .collect::<Vec<String>>()
        .join(" ")
}

view::sentences!();
