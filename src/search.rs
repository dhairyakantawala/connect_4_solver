//! Exact solver.
//!
//! Value of a state for the player to move: 0 is a draw, +k is a win with k-1 of the winner's own
//! discs left unplayed, -k is the same for the opponent. Maximising it wins as fast as possible and
//! loses as slowly as possible. It is the solution of V(s) = max_a -V(T(s, a)).

use crate::board::Board;
use crate::table::Table;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

const TW: i32 = 10;
const HMAX: i32 = 4096;
const HSTEP: i32 = 32;

/// Exact values of early positions, if known.
pub type Known<'a> = &'a (dyn Fn(u64, u64) -> Option<i32> + Sync);
const KNOWN_UNTIL: i32 = 14;

pub struct Searcher<'a, const W: usize, const H: usize> {
    table: &'a Table,
    pub nodes: u64,
    salt: u64,
    flushed: u64,
    /// How often playing each cell refuted the opponent, per side.
    history: [[i32; 64]; 2],
    epoch: &'a AtomicU32,
    my_epoch: u32,
    shared: &'a Progress,
    known: Known<'a>,
    stopped: bool,
}

impl<'a, const W: usize, const H: usize> Searcher<'a, W, H> {
    const N: i32 = Board::<W, H>::CELLS;
    /// Merge mirror images while the board is still fairly empty.
    const MIRROR_UNTIL: i32 = Self::N / 2;

    const ORDER: [usize; W] = {
        let mut o = [0; W];
        let mut i = 0;
        while i < W {
            o[i] = if i % 2 == 0 { W / 2 + i / 2 } else { W / 2 - (i + 1) / 2 };
            i += 1;
        }
        o
    };

    pub fn new(table: &'a Table, epoch: &'a AtomicU32, shared: &'a Progress, known: Known<'a>, salt: u64) -> Self {
        Searcher { table, nodes: 0, flushed: 0, history: [[0; 64]; 2], salt, epoch, my_epoch: epoch.load(Relaxed), shared, known, stopped: false }
    }

    #[inline(always)]
    fn table_key(me: u64, mask: u64, m: i32) -> u64 {
        if m < Self::MIRROR_UNTIL { Board::<W, H>::canonical(me, mask) } else { Board::<W, H>::key(me, mask) }
    }

    /// Null-window search: a result > alpha is a lower bound on the value, otherwise an upper
    /// bound. `m` is the number of discs played and `danger` the opponent's threats.
    /// The player to move must not have an immediate win.
    fn probe(&mut self, me: u64, mask: u64, m: i32, danger: u64, alpha: i32) -> i32 {
        self.nodes += 1;
        // Keep only moves after which the opponent cannot win at once.
        let mut moves = Board::<W, H>::landing(mask);
        let forced = moves & danger;
        if forced != 0 {
            if forced & (forced - 1) != 0 {
                return -(Self::N - m) / 2;
            }
            moves = forced;
        }
        moves &= !(danger >> 1);
        if moves == 0 {
            return -(Self::N - m) / 2;
        }
        if m >= Self::N - 2 {
            return 0;
        }
        let mut lo = -(Self::N - 2 - m) / 2;
        let mut hi = (Self::N - 1 - m) / 2;
        if lo > alpha {
            return lo;
        }
        if hi <= alpha {
            return hi;
        }
        if let Some(b) = Board::<W, H>::follow_up_bound(me, mask) {
            if b <= alpha {
                return b;
            }
            hi = hi.min(b);
        }
        let key = Self::table_key(me, mask, m);
        if let Some((l, h)) = self.table.get(key) {
            lo = lo.max(l);
            hi = hi.min(h);
            if lo > alpha {
                return lo;
            }
            if hi <= alpha {
                return hi;
            }
        }

        if m <= KNOWN_UNTIL {
            if let Some(v) = (self.known)(me, mask) {
                return v;
            }
        }

        // Order moves by threats created, then centre first. Insertion sort, best at the end.
        let opp = me ^ mask;
        let side = (m & 1) as usize;
        let mut list = [(0i32, 0u64, 0u64); W];
        let mut n = 0;
        for i in (0..W).rev() {
            let mv = moves & Board::<W, H>::column(Self::ORDER[i]);
            if mv == 0 {
                continue;
            }
            let t = Board::<W, H>::threats(me | mv, mask | mv);
            let mut s = ((t.count_ones() as i32) << TW) + self.history[side][mv.trailing_zeros() as usize];
            if self.salt != 0 {
                // Helper threads shuffle ties so they explore different parts of the tree.
                s += ((mask.wrapping_mul(self.salt) >> (40 + i)) & 255) as i32;
            }
            let mut j = n;
            while j > 0 && list[j - 1].0 > s {
                list[j] = list[j - 1];
                j -= 1;
            }
            list[j] = (s, mv, t);
            n += 1;
        }

        // Look for a child already known to refute this node before searching any of them.
        if n > 1 && m < Self::N - 14 {
            for &(_, mv, _) in &list[..n] {
                self.table.prefetch(Self::table_key(opp, mask | mv, m + 1));
            }
            for &(_, mv, _) in &list[..n] {
                if let Some((_, h)) = self.table.get(Self::table_key(opp, mask | mv, m + 1)) {
                    if -h > alpha {
                        return -h;
                    }
                }
            }
        }

        let start = self.nodes;
        let mut best = -(Self::N - m) / 2;
        for (i, &(_, mv, t)) in list[..n].iter().enumerate().rev() {
            let v = -self.probe(opp, mask | mv, m + 1, t, -alpha - 1);
            if self.stopped {
                return 0;
            }
            best = best.max(v);
            if best > alpha {
                if i + 1 < n {
                    self.learn(side, &list[i..n]);
                }
                break;
            }
        }
        if m < Self::N - 16 {
            if self.epoch.load(Relaxed) != self.my_epoch || self.shared.cancel.load(Relaxed) {
                self.stopped = true;
                return 0;
            }
            if self.nodes - self.flushed > 1 << 18 {
                self.flush();
            }
        }
        if best > alpha {
            lo = lo.max(best);
        } else {
            hi = hi.min(best);
        }
        self.table.put(key, lo, hi, (self.nodes - start + 1).ilog2());
        best
    }

    /// Reward the refuting move (first in `tried`) and penalise those searched before it.
    #[inline(always)]
    fn learn(&mut self, side: usize, tried: &[(i32, u64, u64)]) {
        let h = &mut self.history[side];
        let mut add = |mv: u64, d: i32| {
            let e = &mut h[mv.trailing_zeros() as usize];
            *e += d - *e * d.abs() / HMAX;
        };
        add(tried[0].1, HSTEP * (tried.len() as i32 - 1));
        for t in &tried[1..] {
            add(t.1, -HSTEP);
        }
    }

    fn flush(&mut self) {
        self.shared.nodes.fetch_add(self.nodes - self.flushed, Relaxed);
        self.flushed = self.nodes;
    }

    /// Exact value of a position without a four on the board.
    pub fn solve(&mut self, me: u64, mask: u64) -> i32 {
        let m = mask.count_ones() as i32;
        let (mut lo, mut hi) = bounds::<W, H>(me, mask);
        let danger = Board::<W, H>::threats(me ^ mask, mask);
        while lo < hi {
            let a = next_window(lo, hi);
            let v = self.probe(me, mask, m, danger, a);
            if v > a { lo = lo.max(v) } else { hi = hi.min(v) }
        }
        lo
    }
}

/// Bounds that need no search. They coincide when the player to move can win now.
fn bounds<const W: usize, const H: usize>(me: u64, mask: u64) -> (i32, i32) {
    let n = Board::<W, H>::CELLS;
    let m = mask.count_ones() as i32;
    if Board::<W, H>::threats(me, mask) & Board::<W, H>::landing(mask) != 0 {
        let v = (n + 1 - m) / 2;
        return (v, v);
    }
    (-(n - m) / 2, ((n - 1 - m) / 2).max(0))
}

/// Settle win / draw / loss first, then close in on the distance.
fn next_window(lo: i32, hi: i32) -> i32 {
    if lo <= 0 && hi > 0 {
        0
    } else if hi <= 0 {
        if hi == 0 { -1 } else { (hi - 2).max(lo) }
    } else {
        (lo + 1).min(hi - 1)
    }
}

pub fn solve<const W: usize, const H: usize>(table: &Table, me: u64, mask: u64) -> (i32, u64) {
    let (epoch, shared) = (AtomicU32::new(0), Progress::new(W));
    let mut s = Searcher::<W, H>::new(table, &epoch, &shared, &|_, _| None, 0);
    (s.solve(me, mask), s.nodes)
}

/// Live result of an analysis: proven bounds on the value of each move, for the player to move.
pub struct Progress {
    pub bounds: Mutex<Vec<Option<(i32, i32)>>>,
    pub nodes: AtomicU64,
    pub cancel: AtomicBool,
}

impl Progress {
    pub fn new(w: usize) -> Self {
        Progress { bounds: Mutex::new(vec![None; w]), nodes: AtomicU64::new(0), cancel: AtomicBool::new(false) }
    }
}

struct Child {
    col: usize,
    me: u64,
    mask: u64,
    lo: i32,
    hi: i32,
    workers: usize,
}

/// Solve every legal move with `threads` workers sharing one table. `known` looks up
/// the opening book.
pub fn analyse<const W: usize, const H: usize>(
    table: &Table,
    me: u64,
    mask: u64,
    threads: usize,
    known: Known,
    out: &Progress,
) {
    let m = mask.count_ones() as i32;
    let n = Board::<W, H>::CELLS;
    let mut children = Vec::new();
    for c in Searcher::<'_, W, H>::ORDER {
        let mv = Board::<W, H>::landing(mask) & Board::<W, H>::column(c);
        if mv == 0 {
            continue;
        }
        let (cm, ck) = (me ^ mask, mask | mv);
        let (lo, hi) = if Board::<W, H>::has_four(me | mv) {
            let v = -(n + 1 - m) / 2;
            (v, v)
        } else if let Some(v) = known(cm, ck) {
            (v, v)
        } else {
            bounds::<W, H>(cm, ck)
        };
        out.bounds.lock().unwrap()[c] = Some((-hi, -lo));
        children.push(Child { col: c, me: cm, mask: ck, lo, hi, workers: 0 });
    }
    let epochs: Vec<AtomicU32> = children.iter().map(|_| AtomicU32::new(0)).collect();
    let kids = Mutex::new(children);
    std::thread::scope(|scope| {
        for id in 0..threads.max(1) {
            let (kids, epochs) = (&kids, &epochs);
            scope.spawn(move || loop {
                let (i, cm, ck, a, epoch, first) = {
                    let mut k = kids.lock().unwrap();
                    if out.cancel.load(Relaxed) {
                        return;
                    }
                    let Some(i) = (0..k.len()).filter(|&i| k[i].lo < k[i].hi).min_by_key(|&i| k[i].workers) else {
                        return;
                    };
                    let c = &mut k[i];
                    c.workers += 1;
                    (i, c.me, c.mask, next_window(c.lo, c.hi), epochs[i].load(Relaxed), c.workers == 1)
                };
                let salt = if first { 0 } else { (id as u64 * 2 + 1).wrapping_mul(0xD6E8_FEB8_6659_FD93) };
                let mut s = Searcher::<W, H>::new(table, &epochs[i], out, known, salt);
                s.my_epoch = epoch;
                let v = s.probe(cm, ck, m + 1, Board::<W, H>::threats(cm ^ ck, ck), a);
                s.flush();
                let mut k = kids.lock().unwrap();
                let c = &mut k[i];
                c.workers -= 1;
                if !s.stopped {
                    if v > a { c.lo = c.lo.max(v) } else { c.hi = c.hi.min(v) }
                    // Other workers on this window are now redundant.
                    epochs[i].fetch_add(1, Relaxed);
                    out.bounds.lock().unwrap()[c.col] = Some((-c.hi, -c.lo));
                }
            });
        }
    });
}
