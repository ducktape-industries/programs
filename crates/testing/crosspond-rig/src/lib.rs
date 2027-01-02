//! Another network for the tests of a link: its logs in core's state code, each close certified by
//! its validators in core's consensus code, and the rows its nodes prove under the newest close, a
//! page of the log a question as a node answers.
use std::collections::BTreeMap;
use std::num::NonZeroU64;

use abi::prove::{CertificateKind, Found, Header, Prove, Proved, Proven, StateProof};
use abi::{ProgramRoot, Root};
use commonware_codec::Encode as _;
use commonware_consensus::simplex::scheme::ed25519::Scheme as Simplex;
use commonware_consensus::simplex::types::{Finalization, Finalize, Proposal};
use commonware_consensus::types::{Epoch, Round, View};
use commonware_cryptography::certificate::Signers;
use commonware_cryptography::ed25519::certificate::Certificate;
use commonware_cryptography::{Digestible as _, Hasher as _, Sha256, Signer as _, ed25519};
use commonware_runtime::{Supervisor as _, deterministic};
use commonware_utils::ordered::Set;
use node::{Block, Form, Settled};
use state::{Commitment, OpProof, RowAt, Rows, Slot, Storage};
use tempfile::TempDir;

pub mod delegated;
pub mod halo;

pub use commonware_runtime::Runner;
pub use commonware_runtime::deterministic::{Context, Runner as Clocked};

pub type Writes = BTreeMap<Vec<u8>, Slot>;

pub fn key(seed: u64) -> ed25519::PrivateKey {
    ed25519::PrivateKey::from_seed(seed)
}

pub fn seat_keys(seeds: &[u64]) -> Vec<Vec<u8>> {
    seeds
        .iter()
        .map(|seed| key(*seed).public_key().encode().to_vec())
        .collect()
}

fn set_of(seeds: &[u64]) -> Set<ed25519::PublicKey> {
    let keys: Vec<_> = seeds.iter().map(|seed| key(*seed).public_key()).collect();
    Set::try_from(keys).expect("each seed seats one validator")
}

pub fn certificate(
    network: &str,
    epoch: u64,
    block: &Block,
    validators: &[u64],
    signers: &[u64],
) -> Vec<u8> {
    let set = set_of(validators);
    let proposal = Proposal::new(
        Round::new(Epoch::new(epoch), View::new(epoch * 8 + 1)),
        View::new(epoch * 8),
        block.digest(),
    );
    let mut votes: Vec<Finalize<Simplex, node::Digest>> = signers
        .iter()
        .map(|seed| {
            let named = network.as_bytes().to_vec();
            let roster = consensus::Roster::new(named, Some(key(*seed)), |_| None);
            roster.seat(epoch, set.clone());
            let scheme = roster.scheme(epoch).expect("the signer is seated");
            Finalize::sign(&scheme, proposal.clone()).expect("a seated signer signs")
        })
        .collect();
    votes.sort_by_key(|vote| vote.attestation.signer);
    let seats = u32::try_from(set.len()).expect("a set of a few validators");
    let signers = Signers::new(seats, votes.iter().map(|vote| vote.attestation.signer))
        .expect("each signer holds a seat");
    let signatures = votes
        .into_iter()
        .map(|vote| vote.attestation.signature)
        .collect();
    let finalization: Finalization<Simplex, node::Digest> = Finalization {
        proposal,
        certificate: Certificate {
            signers,
            signatures,
        },
    };
    finalization.encode().to_vec()
}

/// Where a network's logs keep the index each takes its blocks by.
pub struct Kept {
    rows: Storage,
    _dir: TempDir,
}

impl Kept {
    pub fn made() -> Kept {
        let dir = tempfile::tempdir().expect("a folder of its own is made");
        let rows = Storage::open(dir.path()).expect("a new store opens");
        Kept { rows, _dir: dir }
    }

    pub async fn log(&self, context: Context, name: &str) -> Commitment<Context> {
        let rows = Rows::of(&self.rows, name);
        let opened = Commitment::reopen(context, name, rows).await;
        opened.expect("a new log opens").0
    }
}

struct Closed {
    height: u64,
    header: Header,
    size: u64,
}

pub struct Network {
    name: String,
    validators: Vec<u64>,
    epoch_length: u64,
    network: Commitment<Context>,
    crosspond: Commitment<Context>,
    _kept: Kept,
    closed: Option<Closed>,
}

impl Network {
    pub async fn founded(
        context: &deterministic::Context,
        name: &str,
        validators: &[u64],
        epoch_length: u64,
    ) -> Network {
        let kept = Kept::made();
        let log = async |label: &'static str| {
            let name = format!("{name}-{label}");
            kept.log(context.child(label), &name).await
        };
        let network = log("network").await;
        let crosspond = log("crosspond").await;
        Network {
            name: name.to_owned(),
            validators: validators.to_vec(),
            epoch_length,
            network,
            crosspond,
            _kept: kept,
            closed: None,
        }
    }

    pub async fn close(&mut self, opening: u64, writes: &Writes) {
        let height = opening - 1;
        let epoch = opening / self.epoch_length;
        let validators = seat_keys(&self.validators);
        let seated = abi::encode(&validators);
        let seats = format!("validators/{epoch}").into_bytes();
        let seat: Writes = [(seats.clone(), Some(seated.clone()))].into();
        self.network
            .apply(height, &seat)
            .await
            .expect("the seats land");
        self.crosspond
            .apply(height, writes)
            .await
            .expect("the rows land");
        let programs = vec![
            rooted("$network", &self.network),
            rooted("crosspond", &self.crosspond),
            ProgramRoot {
                program: "files".into(),
                root: Root([9; 32]),
                size: 3,
            },
        ];
        let (roots, roots_proof) = light::roots::open(&programs, &["$network", "crosspond"])
            .expect("both programs are rooted");
        let mut block = Block {
            form: Form::Whole,
            height: opening,
            parent: Sha256::hash(&[b"the block before".as_slice()]),
            time: 1_000 + opening,
            frames: vec![b"a frame".to_vec().into()],
        };
        block.settle(Settled {
            height,
            root: light::roots::root(&programs).0,
        });
        let network = self.network.log();
        let OpProof { location, proof } = network
            .op_proof(network.size(), &seats, &seated)
            .await
            .expect("the log is read")
            .expect("the seats just landed");
        let header = Header {
            kind: CertificateKind::Ed25519SimplexFinalize,
            block: block.encode().to_vec(),
            certificate: certificate(
                &self.name,
                epoch,
                &block,
                &self.validators,
                &self.validators,
            ),
            roots,
            roots_proof,
            validators,
            validators_proof: StateProof { location, proof },
        };
        self.closed = Some(Closed {
            height,
            header,
            size: self.crosspond.serving().size(),
        });
    }

    pub async fn proved(&self, asked: Prove) -> Option<(u64, Proved)> {
        let closed = self.closed.as_ref()?;
        let page = Some(NonZeroU64::MIN);
        let log = self.crosspond.log();
        let mut rows = Vec::new();
        for row in asked.rows {
            let value = row.value.as_deref();
            let read = match value {
                Some(prefix) => {
                    log.row_starting(closed.size, &row.key, prefix, row.before, page)
                        .await
                }
                None => {
                    log.row_at(closed.size, &row.key, None, row.before, page)
                        .await
                }
            };
            let found = match read.expect("the log is read") {
                RowAt::Written {
                    value,
                    proof: OpProof { location, proof },
                } => Found::Written {
                    value,
                    proof: StateProof { location, proof },
                },
                RowAt::Absent => Found::Absent,
                RowAt::Before(end) => Found::Before(end),
                RowAt::Unheld => Found::Unheld,
            };
            rows.push(Proven {
                key: row.key,
                found,
            });
        }
        let header = closed.header.clone();
        Some((closed.height, Proved { header, rows }))
    }
}

fn rooted(program: &str, log: &Commitment<Context>) -> ProgramRoot {
    ProgramRoot {
        program: program.into(),
        root: log.root().expect("the log is open"),
        size: log.size().expect("the log is open"),
    }
}
