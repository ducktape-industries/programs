//! Holding a caller against what it calls costs by how much the two say, not by how many requests each
//! of them is held beside: a network judges code within what one run may spend. Measured with a counting
//! allocator, so it holds whatever the machine is doing.
#![allow(dead_code)]
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use borsh::BorshSchema;
use borsh::schema::{BorshSchemaContainer, Definition};
use program::schema::judge::{Runs, meets};

struct Counting;
static ALLOCATED: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATED.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static GLOBAL: Counting = Counting;

#[derive(BorshSchema)]
enum Op {
    Lend { book: String, to: u64 },
}

#[derive(BorshSchema)]
enum Query {
    Title { book: String },
}

#[derive(BorshSchema)]
enum Reply {
    Title(Option<String>),
}

// The library's interface with `each` of its ops, of its queries and of its replies.
fn library(each: i64) -> Vec<u8> {
    let small = abi::section::schema::interface::<Op, Query, Reply>("library", &[], &[]);
    let grows = [
        Op::declaration(),
        Query::declaration(),
        Reply::declaration(),
    ];
    let definitions = small.definitions().map(|(name, definition)| {
        let mut definition = definition.clone();
        if let Definition::Enum { variants, .. } = &mut definition
            && grows.contains(name)
        {
            let (_, called, holds) = variants[0].clone();
            variants.extend((1..each).map(|tag| (tag, format!("{called}{tag}"), holds.clone())));
        }
        (name.clone(), definition)
    });
    let grown = BorshSchemaContainer::new(small.declaration().clone(), definitions.collect());
    borsh::to_vec(&grown).unwrap()
}

fn allocated_by_meeting(each: i64) -> usize {
    let (built_against, runs) = (library(each), library(each));
    let before = ALLOCATED.load(Ordering::Relaxed);
    let runs = Runs::of("library", Ok(Some(runs)), Ok(None));
    assert_eq!(meets("library", &built_against, Some(&runs)), None);
    ALLOCATED.load(Ordering::Relaxed) - before
}

#[test]
fn a_meeting_costs_by_how_much_two_interfaces_say_and_not_by_its_square() {
    let (few, many) = (allocated_by_meeting(50), allocated_by_meeting(200));
    assert!(many < few * 5, "{few} bytes for 50 of each, {many} for 200");
}
