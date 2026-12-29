//! The allocator policy for blocks a bulk operation needs and then throws away.
//!
//! A transient buffer — an index build's vectors, a replace run's output — reaches the heap
//! allocator like anything else, and on both shipped platforms a freed block of that size can stay
//! owed to the process: the arena keeps it for a next time that may not come for the rest of the
//! session, and the footprint a person sees in the system monitor stays where the peak left it.
//! This wrapper takes requests at or above [`MAP_THRESHOLD`] out of the heap entirely: it maps
//! anonymous memory for them and releases the whole mapping when they are freed, so the pages go
//! back at the moment the operation ends rather than at the moment the arena decides.
//!
//! Two rules make that safe to put under a program.
//!
//! The path is chosen by the request's size, and by nothing else. [`GlobalAlloc::alloc`],
//! [`GlobalAlloc::realloc`] and [`GlobalAlloc::dealloc`] all consult the same predicate, and Rust
//! hands a layout to free and to grow that is the layout the block was made with, so a block never
//! travels to the wrong deallocator. The header written beside a mapped block is therefore not
//! how a pointer is routed: it is the guard that a block which is not ours — a wild pointer, a
//! double free, a buffer whose header was overwritten — is refused instead of being unmapped,
//! which would hand a still-used region to the operating system.
//!
//! Nothing here allocates. The header lives inside the mapping it describes, the mapping call is a
//! system call, and no lock is held across either, so the wrapper cannot re-enter itself and costs
//! another thread nothing while one is inside the kernel.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ptr;

/// The size at which a block stops belonging to the heap and starts being its own mapping. Below it
/// the heap's own recycling is cheaper than a mapping per request; above it a freed block is worth
/// returning to the operating system whole.
pub const MAP_THRESHOLD: usize = 1 << 20;

/// Bytes held in the mapping immediately before a block's first usable byte: enough for the four
/// words a release needs, and one cache line so a caller's first write does not share a line with
/// the header of the block before it.
const HEADER: usize = 64;

/// What a header must hold for its block to be ours. The ASCII of `verilblk`.
const MAGIC: usize = 0x7665_7269_6c62_6c6b;

/// The record written in the [`HEADER`] bytes before a mapped block. `base` and `len` are what the
/// release call needs and cannot be recovered from the address handed out; `usable` is the length
/// the block was made for, which is what a growth is measured against.
#[derive(Clone, Copy)]
struct Header {
    magic: usize,
    base: usize,
    len: usize,
    usable: usize,
}

/// Whether a request of `size` belongs to the mapping path. Every entry point asks this and nothing
/// else, so the threshold is one decision rather than three comparisons that have to agree.
pub fn maps(size: usize) -> bool {
    size >= MAP_THRESHOLD
}

/// The whole wrapper. A request it does not claim goes to the system allocator unchanged, which is
/// what makes it safe to install under a program that also has small blocks.
pub struct LargeBlocks;

impl LargeBlocks {
    /// Round `n` up to a multiple of `align`, which Rust guarantees is a power of two.
    fn round_up(n: usize, align: usize) -> Option<usize> {
        n.checked_add(align - 1).map(|up| up & !(align - 1))
    }

    /// The header immediately before `at`, if one there claims the block.
    ///
    /// # Safety
    /// `at` must be a pointer this module handed out, or an address the caller knows to be inside a
    /// mapping: reading the bytes before an arbitrary pointer is what can fault.
    unsafe fn header(at: *mut u8) -> Option<Header> {
        // Unaligned because `at - HEADER` is only as aligned as the slack the alignment rounding
        // left, and it never runs past the end of the mapping: `at` is inside it by construction.
        let head = ptr::read_unaligned(at.sub(HEADER) as *const Header);
        (head.magic == MAGIC).then_some(head)
    }

    /// Map enough for a header, the alignment the caller asked for and the bytes, and return the
    /// address the data starts at. Returns null when the request cannot be mapped, which is how an
    /// allocator is allowed to say it failed.
    fn take(&self, layout: Layout) -> *mut u8 {
        let align = layout.align();
        let len = match HEADER
            .checked_add(align)
            .and_then(|slack| slack.checked_add(layout.size()))
        {
            Some(len) if len <= isize::MAX as usize => len,
            _ => return ptr::null_mut(),
        };
        let base = unsafe { map_pages(len) };
        if base.is_null() {
            return ptr::null_mut();
        }
        let Some(at) = Self::round_up(base as usize + HEADER, align) else {
            let _ = unsafe { unmap_pages(base, len) };
            return ptr::null_mut();
        };
        let head = Header {
            magic: MAGIC,
            base: base as usize,
            len,
            usable: layout.size(),
        };
        unsafe { ptr::write_unaligned((at - HEADER) as *mut Header, head) };
        at as *mut u8
    }

    /// The header of a block that arrived on the mapping path, refusing the block when there is
    /// none. A size that says mapping and a header that says otherwise means a double free, a wild
    /// pointer or an overwritten header, and the only safe answer is to stop rather than release a
    /// region somebody may still be using.
    ///
    /// # Safety
    /// `at` must be an address inside a mapping this module made.
    unsafe fn claim(&self, at: *mut u8, size: usize) -> Header {
        match Self::header(at) {
            Some(head) => head,
            None => panic!("verilume: a {size}-byte block on the mapping path is not ours to free"),
        }
    }

    /// Release a mapped block. A release that fails leaves the pages mapped, which is a leak and
    /// not a hazard, so it is only asserted on rather than turned into a crash.
    ///
    /// # Safety
    /// `at` must be a pointer this module handed out and must not have been released already.
    unsafe fn release(&self, at: *mut u8, size: usize) {
        let head = self.claim(at, size);
        let ok = unmap_pages(head.base as *mut u8, head.len);
        debug_assert!(
            ok,
            "the mapping at {at:p} of {} bytes was not released",
            head.len
        );
    }
}

unsafe impl GlobalAlloc for LargeBlocks {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if maps(layout.size()) {
            self.take(layout)
        } else {
            System.alloc(layout)
        }
    }

    /// Anonymous pages arrive zeroed on both platforms, so the mapping path has nothing to fill.
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if maps(layout.size()) {
            self.take(layout)
        } else {
            System.alloc_zeroed(layout)
        }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        if maps(layout.size()) {
            self.release(at, layout.size());
        } else {
            System.dealloc(at, layout);
        }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new = match Layout::from_size_align(new_size, layout.align()) {
            Ok(new) => new,
            // A length that cannot be a layout cannot be a block either; the caller keeps what it
            // had, which is what a failed growth means.
            Err(_) => return ptr::null_mut(),
        };
        match (maps(layout.size()), maps(new_size)) {
            (false, false) => System.realloc(at, layout, new_size),
            (true, false) => {
                let to = System.alloc(new);
                if to.is_null() {
                    return ptr::null_mut();
                }
                ptr::copy_nonoverlapping(at, to, new_size.min(layout.size()));
                self.release(at, layout.size());
                to
            }
            (false, true) => {
                let to = self.take(new);
                if to.is_null() {
                    return ptr::null_mut();
                }
                ptr::copy_nonoverlapping(at, to, new_size.min(layout.size()));
                System.dealloc(at, layout);
                to
            }
            (true, true) => {
                let head = self.claim(at, layout.size());
                let room = head.len - (at as usize - head.base);
                if head.usable <= new_size && new_size <= room {
                    // The mapping already covers the request: the block stays where it is and only
                    // the length it answers for changes.
                    ptr::write_unaligned(
                        at.sub(HEADER) as *mut Header,
                        Header {
                            usable: new_size,
                            ..head
                        },
                    );
                    return at;
                }
                // Anything else — a growth past the mapping, or a shrink that would
                // otherwise keep pages the caller no longer owns — is a fresh mapping sized
                // for the request, because the point of this path is that a block gives its
                // pages back.
                let to = self.take(new);
                if to.is_null() {
                    return ptr::null_mut();
                }
                ptr::copy_nonoverlapping(at, to, layout.size().min(new_size));
                self.release(at, layout.size());
                to
            }
        }
    }
}

/// Reserve `len` bytes of anonymous memory, zero-filled and writable, or return null.
#[cfg(unix)]
unsafe fn map_pages(len: usize) -> *mut u8 {
    let at = libc::mmap(
        ptr::null_mut(),
        len,
        libc::PROT_READ | libc::PROT_WRITE,
        libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
        -1,
        0,
    );
    if at == libc::MAP_FAILED {
        ptr::null_mut()
    } else {
        at as *mut u8
    }
}

#[cfg(unix)]
unsafe fn unmap_pages(base: *mut u8, len: usize) -> bool {
    libc::munmap(base as *mut libc::c_void, len) == 0
}

// Windows reserves and commits in one call, hands back a base aligned to the allocation
// granularity — 64 KiB, which is a multiple of every page size the crate meets — and fills the
// range with zeroes. `MEM_RELEASE` then takes the whole region, so it wants the base and no
// length, which is why the base is what the header stores. The two calls below are the whole of
// the kernel's side of that; the crate already links kernel32 for the same reason in `sysinfo`.
#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn VirtualAlloc(address: *mut u8, size: usize, alloc_type: u32, protect: u32) -> *mut u8;
    fn VirtualFree(address: *mut u8, size: usize, free_type: u32) -> i32;
}

#[cfg(windows)]
const MEM_RESERVE: u32 = 0x0002_0000;
#[cfg(windows)]
const MEM_COMMIT: u32 = 0x0000_1000;
#[cfg(windows)]
const MEM_RELEASE: u32 = 0x0000_8000;
#[cfg(windows)]
const PAGE_READWRITE: u32 = 0x0000_0004;

#[cfg(windows)]
unsafe fn map_pages(len: usize) -> *mut u8 {
    VirtualAlloc(
        ptr::null_mut(),
        len,
        MEM_RESERVE | MEM_COMMIT,
        PAGE_READWRITE,
    )
}

#[cfg(windows)]
unsafe fn unmap_pages(base: *mut u8, _len: usize) -> bool {
    VirtualFree(base, 0, MEM_RELEASE) != 0
}

/// A platform with neither call keeps the system allocator for every size: the wrapper is installed
/// only where its effect was measured, and an unmeasured mapping is not worth a regression.
#[cfg(not(any(unix, windows)))]
unsafe fn map_pages(_len: usize) -> *mut u8 {
    ptr::null_mut()
}

#[cfg(not(any(unix, windows)))]
unsafe fn unmap_pages(_base: *mut u8, _len: usize) -> bool {
    false
}

#[cfg(all(test, any(unix, windows)))]
mod tests {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::panic::{self, AssertUnwindSafe};
    use std::ptr;

    use super::{maps, LargeBlocks, MAP_THRESHOLD};

    fn layout(size: usize, align: usize) -> Layout {
        Layout::from_size_align(size, align).unwrap()
    }

    /// A mapped block is readable and writable across all of the length asked for, and its header
    /// says so: the length it was mapped for is at least the usable length.
    #[test]
    fn a_block_at_the_threshold_is_mapped_and_freed() {
        let a = LargeBlocks;
        let size = MAP_THRESHOLD;
        let p = unsafe { a.alloc(layout(size, 64)) };
        assert!(!p.is_null(), "a request at the threshold was not served");
        assert_eq!(
            (p as usize) % 64,
            0,
            "the block is not at its requested alignment"
        );
        assert!(
            matches!(unsafe { LargeBlocks::header(p) }, Some(h) if h.usable >= size),
            "the mapping does not claim the block it served"
        );
        unsafe {
            p.write(1);
            p.add(size - 1).write(2);
        }
        unsafe { a.dealloc(p, layout(size, 64)) };
    }

    /// The threshold is where the mapping path begins and not somewhere near it: a request one
    /// byte below belongs to the heap, so the bytes a session holds after a bulk operation ends
    /// are the bytes this module mapped and released, not everything it ever touched.
    #[test]
    fn the_switch_is_the_size_and_nothing_else() {
        assert!(
            maps(MAP_THRESHOLD),
            "at the threshold the block is ours to map"
        );
        assert!(
            !maps(MAP_THRESHOLD - 1),
            "below it the heap keeps the block"
        );
        let a = LargeBlocks;
        for size in [MAP_THRESHOLD - 1, MAP_THRESHOLD, MAP_THRESHOLD * 2] {
            let p = unsafe { a.alloc(layout(size, 64)) };
            assert!(!p.is_null());
            unsafe {
                p.write(7);
                assert_eq!(p.read(), 7);
                a.dealloc(p, layout(size, 64));
            }
        }
    }

    /// An alignment larger than a page is answered by the mapping, not refused: the block starts at
    /// the alignment asked for, the header still finds it, and the last byte of it is writable.
    #[test]
    fn an_over_aligned_request_is_served_correctly() {
        let a = LargeBlocks;
        for align in [1, 8, 64, 4096, 65536, MAP_THRESHOLD] {
            let p = unsafe { a.alloc(layout(MAP_THRESHOLD, align)) };
            assert!(!p.is_null(), "no block at alignment {align}");
            assert_eq!(
                (p as usize) % align,
                0,
                "alignment {align} was not honoured"
            );
            assert!(
                unsafe { LargeBlocks::header(p) }.is_some(),
                "no header above {align}"
            );
            unsafe {
                p.write(3);
                p.add(MAP_THRESHOLD - 1).write(4);
                a.dealloc(p, layout(MAP_THRESHOLD, align));
            }
        }
    }

    /// A pointer whose header does not carry the magic is refused rather than unmapped: unmapping
    /// a region somebody else is still using is the failure this guard exists to make impossible,
    /// and the refusal has to leave the real block alone.
    #[test]
    fn a_pointer_that_is_not_ours_is_refused_loudly() {
        let a = LargeBlocks;
        let size = MAP_THRESHOLD * 2;
        let p = unsafe { a.alloc(layout(size, 64)) };
        assert!(!p.is_null());
        // A pointer inside the same mapping, far enough in that the bytes before it are what a
        // fresh mapping holds rather than a magic — the shape of a double free or a made-up
        // pointer, and one the refusal must leave mapped.
        let bogus = unsafe { p.add(MAP_THRESHOLD) };
        let refused = panic::catch_unwind(AssertUnwindSafe(|| unsafe {
            a.dealloc(bogus, layout(size, 64));
        }));
        assert!(refused.is_err(), "a pointer with no header was accepted");
        unsafe {
            p.write(9);
            assert_eq!(p.read(), 9, "the refused call unmapped the block it was in");
            a.dealloc(p, layout(size, 64));
        }
    }

    /// A growth the mapping already covers is answered where the block stands; a growth past it
    /// moves, and the bytes that were live before the call are live after it.
    #[test]
    fn a_grown_block_keeps_what_it_held() {
        let a = LargeBlocks;
        let size = MAP_THRESHOLD;
        let p = unsafe { a.alloc(layout(size, 64)) };
        unsafe { ptr::write_bytes(p, 0xa5, size) };
        let snug = unsafe { a.realloc(p, layout(size, 64), size + 8) };
        assert_eq!(
            snug, p,
            "a growth inside the mapping the block already had moved it"
        );
        // The bytes the growth added have no content until the caller gives them one, and the next
        // call has to carry them across like the rest: that pair is what a copy is judged on.
        unsafe { ptr::write_bytes(snug.add(size), 0x5a, 8) };
        let bigger = unsafe { a.realloc(snug, layout(size + 8, 64), size * 2) };
        assert!(!bigger.is_null());
        assert_ne!(bigger, snug, "a growth past the mapping answered in place");
        unsafe {
            assert_eq!(bigger.read(), 0xa5, "the first byte did not survive");
            assert_eq!(
                *bigger.add(size - 1),
                0xa5,
                "the end of the original block did not survive"
            );
            assert_eq!(
                *bigger.add(size + 8 - 1),
                0x5a,
                "the last live byte before the call did not survive"
            );
            *bigger.add(size * 2 - 1) = 0x5a;
            let h = LargeBlocks::header(bigger).expect("the moved block is not a mapping");
            assert_eq!(
                h.usable,
                size * 2,
                "the moved block answers for another length"
            );
            a.dealloc(bigger, layout(size * 2, 64));
        }
    }

    /// A shrink that stays on the mapping path does not keep the pages above the new length: the
    /// caller has said it does not own them, and a block that holds them is the ratchet this module
    /// exists to remove.
    #[test]
    fn a_shrunk_block_answers_for_the_length_it_kept() {
        let a = LargeBlocks;
        let big = MAP_THRESHOLD * 4;
        let p = unsafe { a.alloc(layout(big, 64)) };
        unsafe { ptr::write_bytes(p, 0x3c, big) };
        let half = unsafe { a.realloc(p, layout(big, 64), MAP_THRESHOLD * 2) };
        assert!(!half.is_null());
        unsafe {
            let h = LargeBlocks::header(half).expect("the shrunk block left the mapping path");
            assert_eq!(h.usable, MAP_THRESHOLD * 2);
            assert!(h.len < big, "the new mapping is the length of the old one");
            assert_eq!(*half.add(MAP_THRESHOLD * 2 - 1), 0x3c);
            a.dealloc(half, layout(MAP_THRESHOLD * 2, 64));
        }
    }

    /// A block may cross the threshold in either direction, and each crossing has to leave the
    /// bytes behind it readable and the block freeable by the path it landed on. Neither crossing
    /// answers in place, which is the only observation available for a block on the heap path: the
    /// header of a mapping is not something to go looking for in front of somebody else's pointer.
    #[test]
    fn a_block_crosses_the_threshold_both_ways() {
        let a = LargeBlocks;
        let big = layout(MAP_THRESHOLD, 64);
        let small = layout(MAP_THRESHOLD / 2, 64);
        assert!(maps(big.size()) && !maps(small.size()));
        let p = unsafe { a.alloc(big) };
        unsafe { ptr::write_bytes(p, 0x11, MAP_THRESHOLD) };
        let down = unsafe { a.realloc(p, big, MAP_THRESHOLD / 2) };
        assert!(!down.is_null());
        assert_ne!(
            down, p,
            "shrinking past the threshold answered in the mapping"
        );
        unsafe {
            assert_eq!(*down.add(MAP_THRESHOLD / 2 - 1), 0x11);
            a.dealloc(down, small);
        }
        let q = unsafe { a.alloc(small) };
        unsafe { ptr::write_bytes(q, 0x22, MAP_THRESHOLD / 2) };
        let up = unsafe { a.realloc(q, small, MAP_THRESHOLD) };
        assert_ne!(
            up, q,
            "growing past the threshold answered in the heap block"
        );
        let h = unsafe { LargeBlocks::header(up) }.expect("a grown block is not a mapping");
        assert_eq!(h.usable, MAP_THRESHOLD);
        unsafe {
            assert_eq!(*up.add(MAP_THRESHOLD / 2 - 1), 0x22);
            a.dealloc(up, big);
        }
    }

    /// A zeroed mapping arrives zero without being written: on both platforms the operating system
    /// hands out fresh anonymous pages as zeroes, and a bulk caller that asks for zeroes — the
    /// shape of an index's counters — should not pay a memset across a gigabyte for them.
    #[test]
    fn a_zeroed_block_arrives_zero() {
        let a = LargeBlocks;
        let size = MAP_THRESHOLD * 4;
        let p = unsafe { a.alloc_zeroed(layout(size, 64)) };
        assert!(!p.is_null());
        for at in [0, size / 2, size - 1] {
            assert_eq!(
                unsafe { *p.add(at) },
                0,
                "byte {at} of a fresh mapping is not zero"
            );
        }
        unsafe { a.dealloc(p, layout(size, 64)) };
    }

    /// A length no mapping can cover is answered with a null pointer, which is how an allocator is
    /// allowed to say it failed. Wrapping the arithmetic instead would map a short block and let
    /// the caller write past it.
    #[test]
    fn an_impossible_request_is_refused_with_null() {
        let a = LargeBlocks;
        let l = Layout::from_size_align(isize::MAX as usize, 1).unwrap();
        assert!(
            unsafe { a.alloc(l) }.is_null(),
            "a request past the address space was served"
        );
        // The heap path is untouched by any of this: a small block still round-trips through it.
        let small = layout(MAP_THRESHOLD / 64, 16);
        let p = unsafe { System.alloc(small) };
        assert!(!p.is_null());
        unsafe { System.dealloc(p, small) };
    }
}
