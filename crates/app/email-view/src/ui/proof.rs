//! The card "Encryption details" opens: a mail's words over what the network holds of them, the message
//! that brought its key to its readers, and the keys of who reads its address now.
use email_contract::{Envelope, Mail, Way};
use proof_view::{Card, ENCRYPTED};
use view::design;
use view::prelude::*;

use super::{Cx, Look, called};
use crate::proof::Proof;
use crate::{Email, words};

pub(super) fn sheet(view: &Email, look: &Look, cx: Cx) -> Option<AnyElement> {
    let (proof, mail) = view.proven()?;
    let talk = view.talk.as_ref()?.get();
    let envelope = talk.envelope(mail.id)?;
    let facts = facts(view, proof, (&mail, envelope), look, cx);
    let close = cx.listener(|view: &mut Email, _: &(), _, cx| view.close_proof(cx));
    let sheet = design::sheet("email-proof-sheet", ENCRYPTED, &look.ladder, &look.theme);
    let body = div()
        .id("email-proof-body")
        .min_h_0()
        .overflow_y_scroll()
        .px(design::space::BLOCK)
        .pb(design::space::BLOCK)
        .child(facts);
    Some(sheet.on_dismiss(close).child(body).into_any_element())
}

fn facts(
    view: &Email,
    proof: &Proof,
    (mail, envelope): (&Mail, &Envelope),
    look: &Look,
    cx: Cx,
) -> view::Div {
    let card = |id| Card {
        id,
        ladder: &look.ladder,
        theme: &look.theme,
        given: &view.copied,
        answers: |view: &mut Email| &mut view.copied,
        leaves: |view, cx| view.close_proof(cx),
    };
    let (of_mail, of_key) = (card("email-proof"), card("email-proof-key"));
    let whose = match mail.way {
        Way::Out { by, .. } if view.account() == Some(by) => say!(you_wrote).to_owned(),
        Way::Out { by, .. } => words::wrote(&view.named(by)),
        Way::In => words::wrote(&called(&envelope.from)),
    };
    let said = [envelope.subject.as_str(), envelope.first_words.as_str()];
    let said = said.into_iter().filter(|said| !said.is_empty());
    let said = said.collect::<Vec<_>>().join(" · ");
    let size = design::byte_size(mail.sealed.size);
    let sealed = &mail.sealed.envelope;
    let sealed = of_mail
        .sealed(
            say!(encrypted_subject_and_first),
            sealed,
            mail.kept.height,
            cx,
        )
        .child(of_mail.about(words::the_rest_is_sealed(&size)));
    let key = match &proof.key {
        Loadable::Ready(key) | Loadable::Reloading(key, _) => {
            let what = say!(key_that_opens_it_sent);
            let bytes = match (&key.held.bytes, key.height) {
                (Some(bytes), Some(height)) => of_key.sealed(what, bytes, height, cx),
                _ => proof_view::section().child(of_key.remark(say!(key_message_isnt_there))),
            };
            let whose = |account| view.named(account);
            let keys = of_key.keys(say!(public_keys_of_who_reads), &key.held.keys, whose, cx);
            vec![bytes.into_any_element(), keys.into_any_element()]
        }
        Loadable::Failed(refusal) => {
            let why = of_key.remark(design::sentence(refusal));
            vec![why.into_any_element()]
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let what = say!(key_that_opens_it_sent);
            vec![of_key.reading(what, say!(reading)).into_any_element()]
        }
    };
    proof_view::column(&look.theme)
        .child(of_mail.title())
        .child(of_mail.words(whose, said))
        .child(sealed)
        .children(key)
        .child(of_mail.about(say!(outside_this_network_it_travels)))
}
