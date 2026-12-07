//! Lock-free shared transposition table.
//!
//! The 64-bit key goes through a bijective hash. The top bits pick a bucket and the low 44 bits are
//! stored, so bucket + tag recover the whole key: a hit is always the right position, never a
//! collision. Each 8-byte entry holds tag (44) | work (6) | lower bound (7) | upper bound (7).

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const TAG_BITS: u32 = 44;
const TAG: u64 = (1 << TAG_BITS) - 1;
const SLOTS: usize = 8;
const BIAS: i32 = 64;

#[repr(align(64))]
struct Bucket([AtomicU64; SLOTS]);

pub struct Table {
    buckets: Vec<Bucket>,
    shift: u32,
}

#[inline(always)]
fn hash(k: u64) -> u64 {
    let k = k ^ (k >> 32);
    k.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

impl Table {
    /// Uses the largest power of two that fits in `mb` megabytes (at least 64).
    pub fn new(mb: usize) -> Self {
        let bits = (mb.max(64) * (1 << 20) / 64).ilog2();
        let n = 1usize << bits;
        // Zeroed pages come straight from the OS, so creating a table is instant.
        let buckets = unsafe {
            let layout = std::alloc::Layout::array::<Bucket>(n).unwrap();
            let p = std::alloc::alloc_zeroed(layout) as *mut Bucket;
            if p.is_null() {
                std::alloc::handle_alloc_error(layout);
            }
            Vec::from_raw_parts(p, n, n)
        };
        Table { buckets, shift: 64 - bits }
    }

    #[inline(always)]
    pub fn prefetch(&self, key: u64) {
        let p = unsafe { self.buckets.as_ptr().add((hash(key) >> self.shift) as usize) };
        #[cfg(target_arch = "x86_64")]
        unsafe {
            std::arch::x86_64::_mm_prefetch(p as *const i8, std::arch::x86_64::_MM_HINT_T0)
        };
        #[cfg(target_arch = "aarch64")]
        unsafe {
            std::arch::asm!("prfm pldl1keep, [{0}]", in(reg) p, options(nostack, readonly))
        };
    }

    #[inline(always)]
    fn bucket(&self, h: u64) -> &Bucket {
        unsafe { self.buckets.get_unchecked((h >> self.shift) as usize) }
    }

    /// Proven (lower, upper) bounds for a position.
    #[inline(always)]
    pub fn get(&self, key: u64) -> Option<(i32, i32)> {
        let h = hash(key);
        for s in &self.bucket(h).0 {
            let e = s.load(Relaxed);
            if e >> 20 == h & TAG && e != 0 {
                return Some((((e >> 7) & 127) as i32 - BIAS, (e & 127) as i32 - BIAS));
            }
        }
        None
    }

    /// `work` is log2 of the nodes spent; cheap entries are evicted first.
    #[inline(always)]
    pub fn put(&self, key: u64, lo: i32, hi: i32, work: u32) {
        let h = hash(key);
        let entry = (h & TAG) << 20
            | (work.min(63) as u64) << 14
            | ((lo + BIAS) as u64) << 7
            | (hi + BIAS) as u64;
        let b = &self.bucket(h).0;
        // The last slot is always replaceable, so old expensive entries cannot lock a bucket.
        let mut victim = SLOTS - 1;
        let mut least = work as u64 + 1;
        for (i, s) in b.iter().enumerate() {
            let e = s.load(Relaxed);
            if e == 0 || e >> 20 == h & TAG {
                victim = i;
                break;
            }
            let w = (e >> 14) & 63;
            if w < least {
                least = w;
                victim = i;
            }
        }
        b[victim].store(entry, Relaxed);
    }
}
