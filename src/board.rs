//! Bitboard rules for a W x H board.
//!
//! Each column uses H+1 bits (bottom cell first, one spare bit on top), so a board fits in a u64
//! when W * (H + 1) <= 64. `me` holds the discs of the player to move, `mask` holds all discs.

pub struct Board<const W: usize, const H: usize>;

impl<const W: usize, const H: usize> Board<W, H> {
    pub const CELLS: i32 = (W * H) as i32;
    pub const BOTTOM: u64 = {
        let mut b = 0u64;
        let mut c = 0;
        while c < W {
            b |= 1 << (c * (H + 1));
            c += 1;
        }
        b
    };
    pub const FULL: u64 = Self::BOTTOM * ((1 << H) - 1);
    /// Landing on one of these cells means the column has an odd number of empty cells.
    const ODD_GAP: u64 = {
        let mut b = 0u64;
        let mut r = 0;
        while r < H {
            if (H - r) % 2 == 1 {
                b |= Self::BOTTOM << r;
            }
            r += 1;
        }
        b
    };
    /// Rows 1, 3, 5... counted from the bottom.
    const ROW_PARITY: u64 = {
        let mut b = 0u64;
        let mut r = 0;
        while r < H {
            b |= Self::BOTTOM << r;
            r += 2;
        }
        b
    };

    #[inline(always)]
    pub fn column(c: usize) -> u64 {
        ((1u64 << H) - 1) << (c * (H + 1))
    }

    /// The landing cell of every column that is not full.
    #[inline(always)]
    pub fn landing(mask: u64) -> u64 {
        mask.wrapping_add(Self::BOTTOM) & Self::FULL
    }

    /// Unique key of a position.
    #[inline(always)]
    pub fn key(me: u64, mask: u64) -> u64 {
        me.wrapping_add(mask)
    }

    #[inline(always)]
    pub fn mirror(b: u64) -> u64 {
        let col = (1u64 << (H + 1)) - 1;
        let mut out = 0;
        let mut c = 0;
        while c < W {
            out |= ((b >> (c * (H + 1))) & col) << ((W - 1 - c) * (H + 1));
            c += 1;
        }
        out
    }

    /// Key shared by a position and its left-right mirror image.
    #[inline(always)]
    pub fn canonical(me: u64, mask: u64) -> u64 {
        let k = Self::key(me, mask);
        k.min(Self::mirror(k))
    }

    pub fn has_four(b: u64) -> bool {
        [1, H, H + 1, H + 2].iter().any(|&s| {
            let m = b & (b >> s);
            m & (m >> (2 * s)) != 0
        })
    }

    /// Empty cells that would complete four in a row for `p` (reachable now or later).
    #[inline(always)]
    pub fn threats(p: u64, mask: u64) -> u64 {
        let mut r = (p << 1) & (p << 2) & (p << 3);
        macro_rules! dir {
            ($s:expr) => {{
                let s = $s;
                let up = (p << s) & (p << (2 * s));
                r |= up & (p << (3 * s));
                r |= up & (p >> s);
                let down = (p >> s) & (p >> (2 * s));
                r |= down & (p << s);
                r |= down & (p >> (3 * s));
            }};
        }
        dir!(H);
        dir!(H + 1);
        dir!(H + 2);
        r & (Self::FULL ^ mask)
    }

    /// Follow-up strategy bound. If every column has an even number of empty cells, the opponent
    /// can always answer in the column just played. That fixes who gets every remaining cell, so:
    /// if our share holds no four we cannot win (value <= 0), and if moreover the opponent's
    /// share holds one we must lose (value <= -1).
    #[inline(always)]
    pub fn follow_up_bound(me: u64, mask: u64) -> Option<i32> {
        if Self::landing(mask) & Self::ODD_GAP != 0 {
            return None;
        }
        let empty = Self::FULL ^ mask;
        // Every landing cell has the parity of H, so our cells are exactly the empty ones there.
        let ours = if H % 2 == 0 { Self::ROW_PARITY } else { !Self::ROW_PARITY };
        if Self::has_four(me | (empty & ours)) {
            return None;
        }
        let opp = me ^ mask;
        Some(if Self::has_four(opp | (empty & !ours)) { -1 } else { 0 })
    }
}
