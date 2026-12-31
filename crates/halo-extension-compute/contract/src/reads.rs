//! What the command of a run reads of its network: the word a run's body may say beside those of the
//! `runner` trait's job, and how much of it somebody may have. compute alone knows the word and judges it.
use abi::ProgramId;
pub use abi::role::halo::Reads;
use runner_trait::Job;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// What a run's body says: the job every runner knows, and what its command reads where it says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
    pub job: Job,
    pub reads: Option<Reads>,
}

#[derive(Deserialize)]
struct Words {
    #[serde(default)]
    reads: Option<Stated>,
    #[serde(flatten)]
    job: Map<String, Value>,
}

#[derive(Serialize)]
struct Written<'a> {
    #[serde(flatten)]
    job: &'a Job,
    #[serde(skip_serializing_if = "Option::is_none")]
    reads: Option<Stated>,
}

/// `Reads` as a body writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stated {
    Nothing,
    These(Vec<ProgramId>),
    Everything,
}

impl Body {
    pub fn read(body: &[u8]) -> Result<Body, String> {
        let words: Words = serde_json::from_slice(body)
            .map_err(|fault| format!("the run's body does not read: {fault}"))?;
        let job = serde_json::to_vec(&words.job).unwrap_or_default();
        Ok(Body {
            job: Job::read(&job)?,
            reads: words.reads.map(Reads::from),
        })
    }

    pub fn written(&self) -> Vec<u8> {
        let written = Written {
            job: &self.job,
            reads: self.reads.clone().map(Stated::from),
        };
        serde_json::to_vec(&written).unwrap_or_default()
    }
}

impl From<Stated> for Reads {
    fn from(named: Stated) -> Reads {
        match named {
            Stated::Nothing => Reads::Nothing,
            Stated::These(programs) => Reads::These(programs),
            Stated::Everything => Reads::Everything,
        }
    }
}

impl From<Reads> for Stated {
    fn from(reads: Reads) -> Stated {
        match reads {
            Reads::Nothing => Stated::Nothing,
            Reads::These(programs) => Stated::These(programs),
            Reads::Everything => Stated::Everything,
        }
    }
}

/// As a body and an op say it.
pub fn json(reads: &Reads) -> String {
    serde_json::to_string(&Stated::from(reads.clone())).unwrap_or_default()
}

pub fn both(one: Reads, other: Reads) -> Reads {
    match (one, other) {
        (Reads::Everything, _) | (_, Reads::Everything) => Reads::Everything,
        (Reads::Nothing, only) | (only, Reads::Nothing) => only,
        (Reads::These(mut these), Reads::These(more)) => {
            these.extend(more);
            these.sort();
            these.dedup();
            Reads::These(these)
        }
    }
}

/// What `asked` reads that `allowed` does not, none where that is nothing.
pub fn beyond(asked: &Reads, allowed: &Reads) -> Option<Reads> {
    match (asked, allowed) {
        (Reads::Nothing, _) | (_, Reads::Everything) => None,
        (Reads::Everything, _) => Some(Reads::Everything),
        (Reads::These(asked), Reads::Nothing) => some(asked.clone()),
        (Reads::These(asked), Reads::These(allowed)) => {
            let more = asked.iter().filter(|program| !allowed.contains(program));
            some(more.cloned().collect())
        }
    }
}

fn some(programs: Vec<ProgramId>) -> Option<Reads> {
    (!programs.is_empty()).then_some(Reads::These(programs))
}

/// In a person's words: "nothing", "everything", or the programs by name.
pub fn said(reads: &Reads) -> String {
    match reads {
        Reads::Nothing => "nothing".to_owned(),
        Reads::These(programs) if programs.is_empty() => "nothing".to_owned(),
        Reads::These(programs) => programs.join(", "),
        Reads::Everything => "everything".to_owned(),
    }
}
