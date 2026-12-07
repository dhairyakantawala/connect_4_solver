//! makebook W H DISCS FILE: solve every position with up to DISCS discs.
use connect4::{board::Board, search, table::Table, with_size};
use std::collections::HashMap;

fn walk<const W: usize, const H: usize>(t: &Table, me: u64, mask: u64, left: usize, out: &mut HashMap<u64, i8>) -> i32 {
    let k = Board::<W, H>::canonical(me, mask);
    if let Some(&v) = out.get(&k) {
        return v as i32;
    }
    let landing = Board::<W, H>::landing(mask);
    let v = if left == 0 || Board::<W, H>::threats(me, mask) & landing != 0 {
        search::solve::<W, H>(t, me, mask).0
    } else {
        (0..W).filter_map(|c| {
            let mv = landing & Board::<W, H>::column(c);
            (mv != 0).then(|| -walk::<W, H>(t, me ^ mask, mask | mv, left - 1, out))
        }).max().unwrap()
    };
    out.insert(k, v as i8);
    v
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<usize>().unwrap();
    let (t, mut out) = (Table::new(512), HashMap::new());
    let v = with_size!(n(0), n(1), walk(&t, 0, 0, n(2), &mut out)).expect("size");
    let mut e: Vec<_> = out.into_iter().collect();
    e.sort();
    std::fs::write(&a[3], e.iter().flat_map(|(k, v)| k.to_le_bytes().into_iter().chain([*v as u8])).collect::<Vec<u8>>()).unwrap();
    println!("{}x{}: value {v}, {} positions", a[0], a[1], e.len());
}
