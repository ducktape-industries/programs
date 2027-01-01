//! The `ducktape-industries/hierarchy` program, shown to people as Folders: the one hierarchy every
//! account of the network shares, of folders and of entries (resources by address), each under the
//! top, a folder or another entry, in its place among its siblings (README.md).
mod address;
mod brought_back;
mod by_trait;
mod emptying;
mod finding;
mod keep;
mod levels;
mod names;
mod order;
mod over;
mod part_of;
mod program;
mod registered;
mod rules;
mod state;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_brought_back;
#[cfg(test)]
mod tests_by_trait;
#[cfg(test)]
mod tests_emptying;
#[cfg(test)]
mod tests_finding;
#[cfg(test)]
mod tests_kept;
#[cfg(test)]
mod tests_levels;
#[cfg(test)]
mod tests_over;
#[cfg(test)]
mod tests_registered;
#[cfg(test)]
mod two_writers;
mod upgrade;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use by_trait::describe_by_trait;
pub use hierarchy_contract::*;
pub use order::between;
pub use program::Hierarchy;

/// What Folders keeps of a registration: the accounts it is for alone, and the number its registering took.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Registered {
    pub members: Vec<AccountNumber>,
    pub number: u64,
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::CreateFolder { name, .. } => (
            "Make a folder".to_owned(),
            vec![field("name", Value::text(name.clone()))],
        ),
        Op::RenameFolder { folder, name } => (
            format!("Rename folder {folder}"),
            vec![field("name", Value::text(name.clone()))],
        ),
        Op::DescribeFolder {
            folder,
            description,
        } => (
            format!("Describe folder {folder}"),
            vec![field("description", Value::text(description.clone()))],
        ),
        Op::MoveFolder { folder, .. } => (format!("Move folder {folder}"), vec![]),
        Op::DeleteFolder { folder } => (format!("Delete folder {folder}"), vec![]),
        Op::File { filings } => (
            "Add to Folders".to_owned(),
            vec![field("resources", Value::count(filings.len() as u64))],
        ),
        Op::FileKept { filings } => (
            "Add to Folders, private things staying private".to_owned(),
            vec![field("resources", Value::count(filings.len() as u64))],
        ),
        Op::Unfile { addresses } => (
            "Remove from Folders".to_owned(),
            vec![field("resources", Value::count(addresses.len() as u64))],
        ),
        Op::UnfileKept { addresses } => (
            "Remove from Folders, private things staying private".to_owned(),
            vec![field("resources", Value::count(addresses.len() as u64))],
        ),
        Op::FileByPath { address, folders } => (
            "Add to Folders by path".to_owned(),
            vec![
                field("resource", Value::text(address.clone())),
                field("folders", Value::text(folders.join("/"))),
            ],
        ),
        #[allow(deprecated)]
        Op::CarryOn => ("Move the next page of older folder rows".to_owned(), vec![]),
        Op::Register { resources } => (
            "Register resources in Folders".to_owned(),
            vec![field("resources", Value::count(resources.len() as u64))],
        ),
        Op::End { addresses } => (
            "End resources in Folders".to_owned(),
            vec![field("resources", Value::count(addresses.len() as u64))],
        ),
        Op::BringBack { address } => (
            "Bring a resource back into Folders".to_owned(),
            vec![field("resource", Value::text(address.clone()))],
        ),
        Op::RegistersAll => (
            "Say every resource of this program is registered in Folders".to_owned(),
            vec![],
        ),
        Op::Sweep { program, .. } => (format!("Clean up the folder entries of {program}"), vec![]),
        Op::Moved { moves } => (
            "Move resources in Folders".to_owned(),
            vec![field("resources", Value::count(moves.len() as u64))],
        ),
        Op::CreateKept { name, .. } => (
            "Make a personal folder".to_owned(),
            vec![field("name", Value::text(name.clone()))],
        ),
        Op::Keep { .. } => (
            "Let its resources go into personal folders".to_owned(),
            vec![],
        ),
        Op::RegisterMade { address, by, .. } => (
            "File a resource in Folders as it is made".to_owned(),
            vec![
                field("resource", Value::text(address.clone())),
                field("made by", Value::text(format!("account {by}"))),
            ],
        ),
    };
    describe::Description { title, fields }
}
