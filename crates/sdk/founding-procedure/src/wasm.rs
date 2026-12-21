//! The exports abi::founding names: founding_level, founding_alloc and founding_next over one
//! running founding.

use std::cell::RefCell;

use abi::founding::{Answer, LEVEL, Next, Request};

use crate::drive::Running;
use crate::procedure::found;

thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
    static SAID: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn next_of(answer: Answer) -> Next {
    RUNNING.with_borrow_mut(|running| match (answer, running.as_mut()) {
        (Answer::Opened(start), None) => {
            let (started, next) = Running::start(start, found);
            *running = Some(started);
            next
        }
        (answer, Some(founding)) => founding.answer(answer),
        (_, None) => Next {
            progress: Vec::new(),
            request: Request::Failed("The node answered before the founding started.".to_owned()),
        },
    })
}

fn unread() -> Next {
    Next {
        progress: Vec::new(),
        request: Request::Failed("The node sent an answer this founding does not read.".to_owned()),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn founding_level() -> u32 {
    LEVEL
}

#[unsafe(no_mangle)]
pub extern "C" fn founding_alloc(len: u32) -> u32 {
    let buffer = vec![0u8; len as usize].into_boxed_slice();
    Box::into_raw(buffer).cast::<u8>() as usize as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn founding_next(ptr: u32, len: u32) -> u64 {
    let raw = std::ptr::slice_from_raw_parts_mut(ptr as usize as *mut u8, len as usize);
    // SAFETY: ptr and len are a buffer founding_alloc gave the node, handed back once.
    let bytes = unsafe { Box::from_raw(raw) };
    let next = match abi::decode::<Answer>(&bytes) {
        Ok(answer) => next_of(answer),
        Err(_) => unread(),
    };
    SAID.with_borrow_mut(|said| {
        *said = abi::encode(&next);
        let at = said.as_ptr() as usize as u64;
        (at << 32) | said.len() as u64
    })
}
