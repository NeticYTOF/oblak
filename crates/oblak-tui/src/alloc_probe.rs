//! A counting allocator for the test build only, so docs/memory.md rule 7 can be measured instead
//! of asserted: "a frame allocates under 64 KiB". The real binary does not link this - the module
//! is `#[cfg(test)]` in `lib.rs` - because an atomic per allocation is a cost a frame loop should
//! not pay to answer a question nobody is asking at runtime.
//!
//! The counter is per thread, so tests running in parallel do not count each other's frames. Both
//! cells are const-initialised: a thread-local that allocates on first use would count itself.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static BYTES: Cell<usize> = const { Cell::new(0) };
}

pub struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if ON.with(|on| on.get()) {
            BYTES.with(|bytes| bytes.set(bytes.get() + layout.size()));
        }
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if ON.with(|on| on.get()) {
            BYTES.with(|bytes| bytes.set(bytes.get() + new_size));
        }
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Run `f` with the counter on, and answer what it allocated on this thread.
pub fn measure<T>(f: impl FnOnce() -> T) -> (T, usize) {
    BYTES.with(|bytes| bytes.set(0));
    ON.with(|on| on.set(true));
    let out = f();
    ON.with(|on| on.set(false));
    (out, BYTES.with(|bytes| bytes.get()))
}
