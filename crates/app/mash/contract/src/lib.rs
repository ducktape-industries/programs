//! mash's contract: what a view or another program links to speak to mash without its code.
mod examples;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::schema::Return;
use program::tools::Described;
use program::{BlobId, Interface};

pub const PROGRAM: &str = "ducktape-industries/mash";

pub const EXPOSURE_AS_IT_IS: u16 = 100;

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[tool_about(
    "Pictures for a post, a page or an invitation, set in small print: a photograph goes in with a few words, a poem or a piece of code, and out comes the same picture made of that text, black where it was dark. Use it when a text deserves a picture and the pictures of a network should look like one set. It draws no photograph: harness's image_generate does, or somebody gives you theirs. Print keeps the picture in files, where everyone sees it, and answers what a message's attachment takes. Guide: ## Make a picture for a text, whose first step, finding the scene, decides most."
)]
pub enum Op {
    #[tool_op(
        ends = at_once,
        description = "Print a picture and keep it in files. picture is the files path of a png, jpeg, webp or gif; words are the text it is made of, set in order over all that is light and from its beginning again where it ends: a few short words that belong to what it is for, or something longer such as a poem or a piece of code, whose lines run on as one, in any letters the typefaces hold (Latin, Hangul and kana among them; the refusal names one they lack); no words at all answer the photograph itself, toned to the same ground and ink, without print. exposure is how much of its light is taken, in hundredths: left out it is 100, and 130 to 240 brings out a thing that is lost because the photograph is dark there. It keeps its own shape, its longer side 1600 points. What prints well is one thing, pale, lit from one side on black; what is dark goes missing, so look at the picture afterwards. Any account may. The picture is kept beneath /shared/mash/, where everyone reads it, as a png, or a jpeg without print, named by its own bytes, so the same print asked twice is one file. Returns its path, the snapshot, its size in bytes, its sides and its content type, which a message's attachment takes as they are.",
        returns = Printed,
        example = examples::print
    )]
    Print(Printing),
}

/// A picture to print, and how.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Printing {
    pub picture: String,
    pub words: Vec<String>,
    pub exposure: Option<u16>,
}

/// Where a printed picture is kept, and what a reader has to know to show it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Printed {
    pub path: String,
    pub snapshot: BlobId,
    pub size: u64,
    pub width: u32,
    pub height: u32,
    pub content_type: String,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    program::Described,
)]
#[tool_about("The printed picture itself, for whoever shows it without keeping it.")]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Sheet(Sheet))]
    #[tool_query(
        description = "The bytes Print would keep for the same picture, words and exposure, with nothing written. They are long: an agent sends Print and looks at the file.",
        example = examples::sheet
    )]
    Sheet(Printing),
}

/// A printed picture's own bytes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sheet {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub content_type: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Sheet(Sheet),
}

pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [Return] = <Op as Described>::RETURNS;
}
