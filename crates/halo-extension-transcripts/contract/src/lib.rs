//! The transcripts role's interface: what a sound says, written down on the network's own computers
//! and kept once for everyone. A sound is its file's bytes, named by the blobs that hold them in
//! order. The params, where a network states any, are the Config.
mod examples;

use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::{BlobId, Env, ProgramId};
use program::{Error, QueryCtx};

pub const PROGRAM: &str = "ducktape-industries/transcripts";

pub const ROLE: &str = "transcripts";

const ENGINES: &str = "https://github.com/ggml-org/llama.cpp/releases/download/b13708";
const ENGINE: &str = "llama-b13708/llama-mtmd-cli";
const X86_64_LINUX_FOLDERS: &[&str] = &["/usr", "/bin", "/lib", "/lib64", "/etc"];
const AARCH64_LINUX_FOLDERS: &[&str] = &["/usr", "/bin", "/lib", "/etc"];
const OPEN_WITHOUT_ASKING: &[&str] = &[];
const MODEL: &str = "https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF/resolve/3b2c29585c2180452ccb14d3b6b58127f352400d";

pub fn seated(env: impl std::ops::Deref<Target = Env>) -> Option<ProgramId> {
    env.role(ROLE).ok().cloned()
}

/// What the program seated at transcripts says of each of these sounds; a network that seats none
/// writes none down, as one with no computer for it does.
pub fn says(ctx: &QueryCtx, sounds: Vec<Vec<BlobId>>) -> Result<Vec<Option<Open<Said>>>, Error> {
    let Some(program) = seated(ctx.env()) else {
        return Ok(vec![Some(Said::Off.into()); sounds.len()]);
    };
    let Reply::Said(said) = ctx.query::<Query, Reply>(program, &Query::Said { sounds })?;
    Ok(said)
}

/// What became of writing a sound down.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Said {
    /// A computer hears it, or will once it is done with the ones before.
    Writing = 0,
    /// The words a computer heard, which may be wrong: the sound is what was said.
    Words(String) = 1,
    /// Nobody speaks in it.
    Nothing = 2,
    /// Why it has no words, until someone asks for it again.
    Unwritten(String) = 3,
    /// It has no words, and no computer of this network writes sounds down: nobody waits for them,
    /// and asking again brings none until a computer does.
    Off = 4,
}

/// A file every computer fetches once, known by its hash.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Fetched {
    pub url: String,
    pub sha256: String,
}

/// llama.cpp's build for one kind of computer: what `uname -sm` says there, the system folders its
/// programs run from, which every computer of that kind has, a tar.gz, and where its llama-mtmd-cli
/// is in it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Engine {
    pub system: String,
    pub folders: Vec<String>,
    pub archive: Fetched,
    pub program: String,
}

/// The params: the labels a computer's slot carries to be asked, the engine of each kind of
/// computer, the speech model it runs, as its two GGUF files, how many tokens the model works in,
/// and the longest piece of a sound, in seconds, that fits in them with its words.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub labels: Vec<String>,
    pub engines: Vec<Engine>,
    pub model: Fetched,
    pub hearing: Fetched,
    pub context: u32,
    pub seconds: u32,
}

impl Default for Config {
    fn default() -> Self {
        let engine = |system: &str, folders: &[&str], build: &str, sha256: &str| Engine {
            system: system.to_owned(),
            folders: folders.iter().map(|folder| (*folder).to_owned()).collect(),
            archive: Fetched {
                url: format!("{ENGINES}/llama-b13708-bin-{build}.tar.gz"),
                sha256: sha256.to_owned(),
            },
            program: ENGINE.to_owned(),
        };
        let of_the_model = |file: &str, sha256: &str| Fetched {
            url: format!("{MODEL}/{file}"),
            sha256: sha256.to_owned(),
        };
        Config {
            labels: Vec::new(),
            engines: vec![
                engine(
                    "Linux x86_64",
                    X86_64_LINUX_FOLDERS,
                    "ubuntu-x64",
                    "547db3d043ef0ceaebd7cd1712b47fdb7031659474bbc95c065efc0cba1a26b3",
                ),
                engine(
                    "Linux aarch64",
                    AARCH64_LINUX_FOLDERS,
                    "ubuntu-arm64",
                    "a1c524cb5a5f6e70d11b1ef64b70d0ae8fe227b4e7214158999a3ec8c80ac78a",
                ),
                engine(
                    "Darwin arm64",
                    OPEN_WITHOUT_ASKING,
                    "macos-arm64",
                    "9ae6c3eceefd71c26280680c7bfe62ec4d7c881e08d54491541f85057709edf6",
                ),
            ],
            model: of_the_model(
                "Qwen3-ASR-1.7B-Q8_0.gguf",
                "cd5f5ce9d7c9c03ff47d54d7f2726e63a39e61e3001640c5d08b6e4d3aed1e6d",
            ),
            hearing: of_the_model(
                "mmproj-Qwen3-ASR-1.7B-Q8_0.gguf",
                "24eaf9a96fa94fe36ed0c1de68d44cccdb3f2229ee614e5b1b5bab951bc37883",
            ),
            context: 4096,
            seconds: 120,
        }
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Voice to text: writes down what a recording says, on this network's own computers, so nothing said leaves it. Voice messages are written down by themselves and read as their words, so use this for a recording that lies in files, and to find out why a voice message shows no words (## When a voice message has no words). It does nothing until a computer of the network runs it, which its owner switches on once. The words are a machine's: a name or a number that matters is worth hearing again. Live talk is huddle's, and talk with an agent speech's."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Have a recording written down. `sound` is the blobs its file's bytes are in, in order: files' `Spans` names them. Anyone may ask, and asking again for one already written down answers its words at once. The answer is `writing`, and `Said` has the words when it is over; `off` where no computer of this network does this, and then nothing is kept of the ask. One that could not be written down is tried again. Voice messages in a conversation need no asking. A program that calls and waits is answered with the words; one that doesn't wait names `tell`, an op of its own that is sent with what became of the sound.", returns = Open<Said>, example = crate::examples::write)]
    Write {
        sound: Vec<BlobId>,
        tell: Option<Vec<u8>>,
    } = 0,
    #[tool_op(ends = at_once, description = "From the computer a sound is on, with its own key: what became of it.", example = crate::examples::written)]
    Written { key: [u8; 32], said: Open<Said> } = 1,
    #[tool_op(ends = at_once, description = "From halo, as a computer stops running this program: the sounds it had go to another, or end saying why none takes them. Anyone may send it once that computer is gone.", returns = bool, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 } = 2,
    #[tool_op(ends = at_once, description = "From this program's own part on a computer, as it loads: be told when a computer stops running it.", example = crate::examples::hear)]
    Hear = 3,
    #[tool_op(ends = at_once, description = "From a computer this runs on, with its own key: what kind of computer it is, so that it fetches the engine built for it.", example = crate::examples::computer)]
    Computer { system: String } = 4,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Ask,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[tool_query(description = "What each of these sounds says, in the order asked: `words`, which a machine heard and may have wrong; `nothing` where nobody speaks; `writing` while a computer is at it; `unwritten` with why; `off` where no computer of this network writes sounds down; null where nobody asked (Write).", example = crate::examples::said)]
    #[ask(Reply::Said(Vec<Option<Open<Said>>>))]
    Said { sounds: Vec<Vec<BlobId>> } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Said(Vec<Option<Open<Said>>>) = 0,
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
