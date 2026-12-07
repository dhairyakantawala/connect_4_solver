//! cargo run --release --bin bench [discs] [positions]: solve random 7x6 positions single threaded.
use connect4::{board::Board, search, table::Table};
use std::time::Instant;
type B = Board<7, 6>;

fn main() {
    let a: Vec<usize> = std::env::args().skip(1).map(|x| x.parse().unwrap()).collect();
    let (discs, count) = (*a.first().unwrap_or(&12), *a.get(1).unwrap_or(&30));
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let (mut nodes, mut time, mut worst, mut sum, mut done) = (0, 0.0, 0f64, 0i64, 0);
    while done < count {
        let (mut me, mut mask) = (0u64, 0u64);
        while (mask.count_ones() as usize) < discs {
            seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
            let mv = B::landing(mask) & B::column(seed as usize % 7);
            if mv == 0 || B::has_four(me | mv) { break; }
            me ^= mask;
            mask |= mv;
        }
        if (mask.count_ones() as usize) < discs || B::threats(me, mask) & B::landing(mask) != 0 { continue; }
        let table = Table::new(128);
        let t = Instant::now();
        let (v, n) = search::solve::<7, 6>(&table, me, mask);
        let s = t.elapsed().as_secs_f64();
        nodes += n; time += s; worst = worst.max(s); done += 1;
        sum = sum * 31 % 1_000_003 + v as i64;
    }
    println!("{discs} discs: mean {:.3}s worst {worst:.3}s, {:.2}M nodes each, {:.1}M nodes/s, checksum {sum}",
        time / count as f64, nodes as f64 / count as f64 / 1e6, nodes as f64 / time / 1e6);
}
