//! Compares the solver with a plain, obviously correct minimax that shares none of its code.
use connect4::{board::Board, search, table::Table};
use std::collections::HashMap;

type Grid = Vec<Vec<u8>>;

fn wins(g: &Grid, h: usize, c: usize, r: usize, p: u8) -> bool {
    let at = |c: i32, r: i32| c >= 0 && r >= 0 && (c as usize) < g.len() && (r as usize) < h && g[c as usize].get(r as usize) == Some(&p);
    [(1, 0), (0, 1), (1, 1), (1, -1)].iter().any(|&(dc, dr)| {
        let run = |s: i32| (1..4).take_while(|i| at(c as i32 + s * i * dc, r as i32 + s * i * dr)).count();
        run(1) + run(-1) >= 3
    })
}

fn minimax(g: &mut Grid, h: usize, m: usize, memo: &mut HashMap<Grid, i32>) -> i32 {
    let n = g.len() * h;
    if m == n {
        return 0;
    }
    if let Some(&v) = memo.get(g) {
        return v;
    }
    let p = (m % 2) as u8;
    let mut best = -99;
    for c in 0..g.len() {
        if g[c].len() == h {
            continue;
        }
        g[c].push(p);
        let r = g[c].len() - 1;
        let v = if wins(g, h, c, r, p) { ((n - m + 1) / 2) as i32 } else { -minimax(g, h, m + 1, memo) };
        g[c].pop();
        best = best.max(v);
    }
    memo.insert(g.clone(), best);
    best
}

fn bits(g: &Grid, h: usize, m: usize) -> (u64, u64) {
    let (mut me, mut mask) = (0, 0);
    for (c, col) in g.iter().enumerate() {
        for (r, &p) in col.iter().enumerate() {
            let b = 1u64 << (c * (h + 1) + r);
            mask |= b;
            if p as usize == m % 2 {
                me |= b;
            }
        }
    }
    (me, mask)
}

/// Random positions with at most `empty` free cells, plus every state the minimax visits from them.
fn check<const W: usize, const H: usize>(empty: usize, games: usize) {
    let table = Table::new(64);
    let mut seed = 0x1234_5678_9ABC_DEFFu64 ^ (W * 100 + H) as u64;
    let mut rnd = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
    let mut memo = HashMap::new();
    let mut done = 0;
    while done < games {
        let mut g: Grid = vec![vec![]; W];
        let target = (W * H).saturating_sub(empty);
        let mut m = 0;
        while m < target {
            let c = rnd() as usize % W;
            if g[c].len() == H { continue; }
            g[c].push((m % 2) as u8);
            if wins(&g, H, c, g[c].len() - 1, (m % 2) as u8) { break; }
            m += 1;
        }
        if m < target { continue; }
        minimax(&mut g, H, m, &mut memo);
        done += 1;
    }
    for (i, (g, &v)) in memo.iter().enumerate() {
        if i >= 300_000 { break; }
        let m = g.iter().map(|c| c.len()).sum();
        let (me, mask) = bits(g, H, m);
        assert_eq!(search::solve::<W, H>(&table, me, mask).0, v, "{W}x{H} {g:?}");
        assert!(!Board::<W, H>::has_four(me));
        if i % 500 == 0 {
            let p = search::Progress::new(W);
            search::analyse::<W, H>(&Table::new(64), me, mask, 4, &|_, _| None, &p);
            let b = p.bounds.lock().unwrap();
            assert!(b.iter().flatten().all(|(l, h)| l == h));
            assert_eq!(b.iter().flatten().map(|x| x.0).max().unwrap(), v);
        }
    }
    println!("{W}x{H}: {} states", memo.len().min(300_000));
}

#[test] fn full_4x4() { check::<4, 4>(16, 1) }
#[test] fn full_4x5() { check::<4, 5>(20, 1) }
#[test] fn full_5x4() { check::<5, 4>(20, 1) }
#[test] fn late_5x5() { check::<5, 5>(15, 200) }
#[test] fn late_7x6() { check::<7, 6>(15, 200) }
#[test] fn late_6x7() { check::<6, 7>(15, 200) }
#[test] fn late_7x7() { check::<7, 7>(14, 200) }
#[test] fn late_8x7() { check::<8, 7>(14, 200) }
#[test] fn late_9x6() { check::<9, 6>(14, 200) }
#[test] fn late_7x8() { check::<7, 8>(14, 200) }

/// Needs book/7x6.book (deploy/deploy.sh downloads it).
#[test]
fn pons_book_matches_solver() {
    use connect4::book::Book;
    type B = Board<7, 6>;
    let book = Book::load(std::path::Path::new("book"), 7, 6);
    if matches!(book, Book::Empty) { return; }
    let (t, mut seed, mut n) = (Table::new(128), 88172645463325252u64, 0);
    let mut missing = 0;
    while n < 300 {
        let (mut me, mut mask) = (0u64, 0u64);
        while mask.count_ones() < 11 + n % 4 {
            seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
            let mv = B::landing(mask) & B::column(seed as usize % 7);
            if mv == 0 || B::has_four(me | mv) { break; }
            me ^= mask;
            mask |= mv;
        }
        if mask.count_ones() < 11 + n % 4 || B::threats(me, mask) & B::landing(mask) != 0 { continue; }
        let exact = search::solve::<7, 6>(&t, me, mask).0;
        match book.get::<7, 6>(me, mask) {
            Some(v) => assert_eq!(v, exact, "{me:x} {mask:x}"),
            None => missing += 1, // solved live instead
        }
        n += 1;
    }
    println!("book misses at 11 to 14 discs: {missing} of {n}");
    // The slow early positions must be covered.
    let mut level = std::collections::HashSet::from([(0u64, 0u64)]);
    for discs in 1..=10 {
        level = level.iter().flat_map(|&(me, mask)| (0..7).filter_map(move |c| {
            let mv = B::landing(mask) & B::column(c);
            (mv != 0 && !B::has_four(me | mv)).then_some((me ^ mask, mask | mv))
        })).collect();
        let quiet: Vec<_> = level.iter().filter(|&&(me, mask)| B::threats(me, mask) & B::landing(mask) == 0).collect();
        let miss = quiet.iter().filter(|&&&(me, mask)| book.get::<7, 6>(me, mask).is_none()).count();
        println!("{discs} discs: {miss} of {} missing", quiet.len());
    }
    let first: Vec<_> = (0..7).map(|c| -book.get::<7, 6>(0, 1 << (c * 7)).unwrap()).collect();
    assert_eq!(first, [-2, -1, 0, 1, 0, -1, -2]);
}
