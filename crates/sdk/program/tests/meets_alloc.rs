//! Holding a caller against what it calls costs by how much the two say, not by how many requests each
//! of them is held beside: a network judges code within what one run may spend. Counted once both are
//! read, since borsh makes room for what it reads in steps, by an allocator that counts for each thread,
//! so it holds whatever the machine is doing.
#![allow(dead_code)]
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use borsh::BorshSchema;
use borsh::schema::{BorshSchemaContainer, Definition, Fields};
use program::schema::judge::{BuiltAgainst, Runs, meets};

struct Counting;
thread_local! {
    static ALLOCATED: Cell<usize> = const { Cell::new(0) };
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATED.set(ALLOCATED.get() + layout.size());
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

// The library's interface with `each` of its ops, of its queries and of its replies, where every op
// carries `parts` types more.
fn library(each: i64, parts: usize) -> Vec<u8> {
    let small = abi::section::schema::interface::<Op, Query, Reply>("library", &[], &[]);
    let Some(Definition::Enum { variants, .. }) = small.get_definition(&Op::declaration()) else {
        panic!("an op is an enum");
    };
    let carried = variants[0].2.clone();
    let grows = [
        Op::declaration(),
        Query::declaration(),
        Reply::declaration(),
    ];
    let part = |n: usize| (format!("Part{n}"), format!("part{n}"));
    let definitions = small.definitions().map(|(name, definition)| {
        let mut definition = definition.clone();
        if let Definition::Enum { variants, .. } = &mut definition
            && grows.contains(name)
        {
            let (_, called, holds) = variants[0].clone();
            variants.extend((1..each).map(|tag| (tag, format!("{called}{tag}"), holds.clone())));
        }
        if let Definition::Struct {
            fields: Fields::NamedFields(fields),
        } = &mut definition
            && *name == carried
        {
            fields.extend((0..parts).map(part).map(|(of, field)| (field, of)));
        }
        (name.clone(), definition)
    });
    let says = |(of, _)| {
        let fields = Fields::NamedFields(vec![("title".to_owned(), String::declaration())]);
        (of, Definition::Struct { fields })
    };
    let definitions = definitions.chain((0..parts).map(part).map(says));
    let grown = BorshSchemaContainer::new(small.declaration().clone(), definitions.collect());
    borsh::to_vec(&grown).unwrap()
}

fn allocated_by_meeting(each: i64, parts: usize) -> usize {
    let (built_against, runs) = (library(each, parts), library(each, parts));
    let runs = Runs::of("library", Ok(Some(runs)), Ok(None));
    let built_against = BuiltAgainst::read(&built_against);
    let before = ALLOCATED.get();
    assert_eq!(meets("library", &built_against, Some(&runs)), None);
    ALLOCATED.get() - before
}

#[test]
fn a_meeting_costs_by_how_much_two_interfaces_say_and_not_by_its_square() {
    let (few, many) = (allocated_by_meeting(50, 0), allocated_by_meeting(200, 0));
    assert!(many < few * 5, "{few} bytes for 50 of each, {many} for 200");
}

#[test]
fn what_many_requests_carry_is_held_against_the_other_side_once() {
    let (few, many) = (
        allocated_by_meeting(2, 1000),
        allocated_by_meeting(40, 1000),
    );
    assert!(
        many < few * 2,
        "{few} bytes for 2 requests that carry it, {many} for 40"
    );
}
