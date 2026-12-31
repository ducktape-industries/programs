//! What a carrier does with a mail and a letter, whichever mail system it stands in: its keys, all
//! made from one seed, a mail sealed and signed for, a letter an app asked for written in its approved
//! words, and a letter opened.
use borsh::BorshSerialize;
use ed25519_dalek::{Signer, SigningKey};
use email_contract::{
    Filling, Handed, ID, Letter, NotWritten, Outcome, Person, Place, REFERS, SAID, SEALED_PART,
    Said, Sealing, Sender, Signed, Statement, Tag, ThreadId, To as SealedTo, ToWrite, What,
    Writing, address, domain, referred_thread, thread_reference,
};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use mail::reading::{Read, envelope, glance, top_header, written_here};
use mail::sealing::{KEY, Kept, Made, RANDOM, To, public_of};
use sha2::{Digest, Sha256};

pub const SEED: usize = 32;

pub struct Carrier {
    signs: SigningKey,
    opens: [u8; KEY],
    tags: [u8; 32],
    network: Vec<u8>,
    program: String,
}

/// A mail as the mail system hands it over: the address it came to, and the domain the mail system
/// found to have sent it, if any.
pub struct Arrival<'a> {
    pub address: &'a str,
    pub confirmed: Option<String>,
    pub raw: Vec<u8>,
}

fn key_of(seed: &[u8], what: &str) -> [u8; 32] {
    let label = format!("ducktape-email/carrier/1/{what}");
    let mut key = [0; 32];
    Hkdf::<Sha256>::new(None, seed)
        .expand(label.as_bytes(), &mut key)
        .expect("32 bytes are within what SHA-256 expands to");
    key
}

fn body_of(raw: &[u8]) -> &[u8] {
    let after = |blank: &[u8]| {
        let at = raw.windows(blank.len()).position(|here| here == blank)?;
        Some(at + blank.len())
    };
    let starts = after(b"\r\n\r\n").or_else(|| after(b"\n\n"));
    &raw[starts.unwrap_or(raw.len())..]
}

/// Whether the domain that was found to have sent a mail is the one of the address its readers are
/// shown: a mail may name several writers, and only one of them was looked at.
fn vouched(shown: &str, confirmed: Option<&str>) -> Sender {
    match confirmed.is_some_and(|found| found.eq_ignore_ascii_case(domain(shown))) {
        true => Sender::Confirmed,
        false => Sender::NotConfirmed,
    }
}

fn kept(handed: &Handed) -> Kept<'_> {
    Kept {
        network: &handed.network,
        program: &handed.program,
        address: &handed.address,
        mail: handed.sealed.id,
    }
}

impl Carrier {
    /// The carrier of one network's program; `None` for a seed shorter than `SEED`.
    pub fn of(seed: &[u8], network: &str, program: &str) -> Option<Carrier> {
        let is_long_enough = seed.len() >= SEED;
        is_long_enough.then(|| Carrier {
            signs: SigningKey::from_bytes(&key_of(seed, "signs")),
            opens: key_of(seed, "opens"),
            tags: key_of(seed, "tags"),
            network: network.as_bytes().to_vec(),
            program: program.to_owned(),
        })
    }

    pub fn signs(&self) -> [u8; 32] {
        self.signs.verifying_key().to_bytes()
    }

    pub fn opens(&self) -> Vec<u8> {
        public_of(self.opens)
    }

    fn is_for(&self, network: &[u8], program: &str) -> bool {
        network == self.network && program == self.program
    }

    fn another_door(&self, open: &Sealing) -> String {
        let [theirs, ours] =
            [&open.network, &self.network].map(|name| String::from_utf8_lossy(name));
        format!(
            "the door is {} on {theirs}, and this carrier is set up for {} on {ours}",
            open.program, self.program
        )
    }

    fn keyed(&self, what: &impl BorshSerialize) -> [u8; 32] {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&self.tags)
            .expect("HMAC takes a key of any length");
        mac.update(&abi::encode(what));
        mac.finalize().into_bytes().into()
    }

    fn tag(&self, address: &str, message_id: &str) -> Tag {
        let keyed = self.keyed(&("message", address, message_id));
        std::array::from_fn(|at| keyed[at])
    }

    pub fn reference(&self, address: &str, thread: ThreadId) -> String {
        let keyed = self.keyed(&("thread", address, thread));
        let tag: Tag = std::array::from_fn(|at| keyed[at]);
        thread_reference(thread, &abi::hex(&tag), domain(address))
    }

    fn place(&self, address: &str, read: &Read) -> Place {
        let named = |id: &String| {
            let (thread, _) = referred_thread(id, domain(address))?;
            let is_ours = id.eq_ignore_ascii_case(&self.reference(address, thread));
            is_ours.then_some(thread)
        };
        let nearest_first = || read.refers.iter().rev();
        Place {
            thread: nearest_first().find_map(named),
            own: read.id.as_deref().map(|id| self.tag(address, id)),
            refers: nearest_first()
                .filter(|id| named(id).is_none())
                .take(REFERS)
                .map(|id| self.tag(address, id))
                .collect(),
        }
    }

    /// The id a mail is kept once under, however often its sender's server sends it: of what its
    /// writer wrote, and of no header a server on the way adds.
    fn arrival(&self, address: &str, raw: &[u8]) -> [u8; ID] {
        let written = ["Message-ID", "From", "Date", "Subject"].map(|name| top_header(raw, name));
        let body: [u8; 32] = Sha256::digest(body_of(raw)).into();
        self.keyed(&("arrival", address, written, body))
    }

    pub fn signed(&self, said: Said) -> Signed {
        let statement = abi::encode(&Statement {
            network: self.network.clone(),
            program: self.program.clone(),
            said,
        });
        let length = [SAID.len() as u8];
        let signature = (self.signs).sign(&[&length[..], SAID, &statement].concat());
        Signed {
            statement,
            signature: signature.to_bytes().to_vec(),
        }
    }

    /// A mail that came, signed for, and the sealed parts of its body. One that reads as no mail is
    /// kept all the same, as it is.
    pub fn came(
        &self,
        open: &Sealing,
        arrival: Arrival,
        random: &[u8; RANDOM],
    ) -> Result<(Signed, Vec<Vec<u8>>), String> {
        if !self.is_for(&open.network, &open.program) {
            return Err(self.another_door(open));
        }
        let address =
            address(arrival.address).ok_or_else(|| format!("{} is no address", arrival.address))?;
        let (shown, place) = {
            let read = glance(&arrival.raw).unwrap_or_default();
            let sender = vouched(&read.from.address, arrival.confirmed.as_deref());
            (envelope(&read, sender), self.place(&address, &read))
        };
        let kept = Kept {
            network: &open.network,
            program: &open.program,
            address: &address,
            mail: self.arrival(&address, &arrival.raw),
        };
        let to = match &open.to {
            SealedTo::Under(under) => To::Under {
                mailbox: open.mailbox,
                under,
            },
            SealedTo::Key { key, public } => To::Mailbox { key: *key, public },
        };
        let made = (kept.mail(to, &shown, arrival.raw, random)).map_err(|_| {
            "the mailbox's key is none this carrier seals to: put a newer one up".to_owned()
        })?;
        let said = Said::CameTo {
            address,
            sealed: made.sealed,
            place,
        };
        Ok((self.signed(said), made.parts))
    }

    /// A letter an app asked for, in the words a person approved, sealed as one a person wrote: what to say
    /// of it, and the sealed parts of its body.
    pub fn wrote(&self, letter: &ToWrite) -> (Writing, Vec<Vec<u8>>) {
        match self.written(letter) {
            Ok(Made { sealed, parts, .. }) => {
                let written = Writing::Written {
                    envelope: sealed.envelope,
                    body: sealed.body,
                    size: sealed.size,
                };
                (written, parts)
            }
            Err(why) => (Writing::NotWritten { why }, Vec::new()),
        }
    }

    fn written(&self, asked: &ToWrite) -> Result<Made, NotWritten> {
        let ToWrite {
            network,
            program,
            address: ours,
            apps,
            words,
            slip,
        } = asked;
        let kept = Kept {
            network,
            program,
            address: ours,
            mail: slip.id,
        };
        let content = kept.unwrap(self.opens, What::ToCarrier, &slip.to_carrier);
        let content = content.map_err(|_| NotWritten::NotOpened)?;
        let filling = kept.open(&content, What::Filling, &slip.filling);
        let filling = filling.map_err(|_| NotWritten::NotOpened)?;
        let filling: Filling = abi::decode(&filling).map_err(|_| NotWritten::NotOpened)?;
        let is_what_was_sealed = apps.contains(&filling.app) & (filling.words == words.name);
        let is_its_own = self.is_for(network, program) & is_what_was_sealed;
        if !is_its_own {
            return Err(NotWritten::NotOpened);
        }
        let to = address(&filling.to).ok_or(NotWritten::NoAddress)?;
        let said = words.filled(&filling.blanks);
        let said = said.map_err(|how| NotWritten::NotFilled { how })?;
        let from = Person {
            name: words.sender.clone(),
            address: ours.clone(),
        };
        let to = Person {
            name: String::new(),
            address: to,
        };
        let letter = Letter {
            from,
            to: vec![to],
            cc: Vec::new(),
            subject: said.subject,
            text: said.text,
            answers: None,
            refers: Vec::new(),
            files: Vec::new(),
        };
        let key = (slip.key, slip.content.clone());
        let made = kept.under(content, key, &written_here(&letter), abi::encode(&letter));
        made.map_err(|_| NotWritten::NotOpened)
    }

    fn content(&self, handed: &Handed) -> Option<[u8; KEY]> {
        let is_ours = self.is_for(&handed.network, &handed.program);
        let content = kept(handed).unwrap(self.opens, What::ToCarrier, &handed.to_carrier);
        content.ok().filter(|_| is_ours)
    }

    /// The body of a letter that was handed over, if it is sealed to this carrier.
    pub fn opened(&self, handed: &Handed, body: &[u8]) -> Option<Vec<u8>> {
        let content = self.content(handed)?;
        let parts: Vec<_> = body.chunks(SEALED_PART).collect();
        kept(handed).body(&content, &parts).ok()
    }

    /// The letter an opened body is, if it is written as the address it is handed over for.
    pub fn letter(&self, handed: &Handed, opened: &[u8]) -> Option<Letter> {
        let letter: Letter = abi::decode(opened).ok()?;
        let is_its_own = address(&letter.from.address)? == handed.address;
        is_its_own.then_some(letter)
    }

    pub fn sent(&self, handed: &Handed, message_id: Option<&str>) -> Outcome {
        let bare = |id: &str| {
            let id = id.trim().trim_start_matches('<').trim_end_matches('>');
            self.tag(&handed.address, id)
        };
        Outcome::Sent {
            own: message_id.map(bare),
        }
    }

    pub fn refused(&self, handed: &Handed, attempt: u32, why: &str) -> Option<Outcome> {
        let content = self.content(handed)?;
        let what = What::Why { attempt };
        let why = kept(handed).seal(&content, what, why.as_bytes()).ok()?;
        Some(Outcome::Refused { why })
    }
}
