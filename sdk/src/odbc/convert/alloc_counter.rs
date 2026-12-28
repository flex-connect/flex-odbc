//! Counts allocations on the calling thread so unit tests can prove that a
//! rendering helper allocates O(1) per cell. Test builds only.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static COUNT: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: every method delegates to `System`, the allocator this wraps;
// the counter is thread-local and does not touch the allocation itself.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNT.try_with(|count| count.set(count.get() + 1)).ok();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        COUNT.try_with(|count| count.set(count.get() + 1)).ok();
        unsafe { System.realloc(pointer, layout, new_size) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        COUNT.try_with(|count| count.set(count.get() + 1)).ok();
        unsafe { System.alloc_zeroed(layout) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Run `render` and return its value with the number of allocations the
/// call made on this thread.
pub(crate) fn count_allocations<T>(render: impl FnOnce() -> T) -> (T, usize) {
    let before = COUNT.with(|count| count.get());
    let value = render();
    let after = COUNT.with(|count| count.get());
    (value, after - before)
}
