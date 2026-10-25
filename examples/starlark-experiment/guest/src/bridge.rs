use program::{Ctx, Error as Refusal};
use std::cell::RefCell;
#[link(wasm_import_module = "asyncify")]
unsafe extern "C" {
    fn start_unwind(data: *mut u32);
    fn stop_unwind();
    fn start_rewind(data: *mut u32);
    fn stop_rewind();
}
#[link(wasm_import_module = "gueststack")]
unsafe extern "C" {
    fn swap(new: u32) -> u32;
}
thread_local! {
    static REQUEST: RefCell<Option<(String, Vec<u8>)>> = const { RefCell::new(None) };
    static ANSWER: RefCell<Option<Result<Vec<u8>,Refusal>>> = const { RefCell::new(None) };
    static DATA: RefCell<[u32;2]> = const { RefCell::new([0,0]) };
}
#[inline(never)]
pub fn call(target: String, payload: Vec<u8>) -> Result<Vec<u8>, Refusal> {
    REQUEST.with(|request| *request.borrow_mut() = Some((target, payload)));
    suspend();
    ANSWER.with(|slot| slot.borrow_mut().take()).unwrap()
}
#[inline(never)]
extern "C" fn suspend() {
    if ANSWER.with(|slot| slot.borrow().is_some()) {
        unsafe { stop_rewind() };
    } else {
        let data = DATA.with(|data| data.as_ptr().cast());
        unsafe { start_unwind(data) };
    }
}
#[inline(never)]
pub async fn run(ctx: &Ctx, mut evaluate: impl FnMut()) {
    let size = core::arch::wasm32::memory_size(0) * 65536;
    let mut stack = vec![0u128; size / std::mem::size_of::<u128>()];
    DATA.with(|data| {
        *data.borrow_mut() = [
            stack.as_mut_ptr() as u32,
            (stack.as_mut_ptr() as usize + size) as u32,
        ]
    });
    let mut machine_stack = vec![0u128; size / std::mem::size_of::<u128>()];
    let mut machine_sp = (machine_stack.as_mut_ptr() as usize + size) as u32;
    loop {
        let caller_sp = unsafe { swap(machine_sp) };
        evaluate();
        machine_sp = unsafe { swap(caller_sp) };
        if REQUEST.with(|request| request.borrow().is_none()) {
            return;
        }
        unsafe { stop_unwind() };
        let (target, payload) = REQUEST.with(|request| request.borrow_mut().take()).unwrap();
        let pending = match ctx.env().sender {
            Some(program::Principal::Account(account)) => ctx.call_raw_as(account, target, payload),
            _ => ctx.call_raw(target, payload),
        };
        let answer = pending.await;
        ANSWER.with(|slot| *slot.borrow_mut() = Some(answer));
        let data = DATA.with(|data| data.as_ptr().cast());
        unsafe { start_rewind(data) };
    }
}
