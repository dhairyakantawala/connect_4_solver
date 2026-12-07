//! cargo run --release --bin empty W H THREADS MB: analyse an empty board.
use connect4::{search, table::Table};
fn main() {
    let a: Vec<usize> = std::env::args().skip(1).map(|x| x.parse().unwrap()).collect();
    let p = search::Progress::new(a[0]);
    let t = std::time::Instant::now();
    let table = Table::new(a[3]);
    macro_rules! go { ($($w:literal $h:literal),*) => { match (a[0], a[1]) {
        $(($w, $h) => search::analyse::<$w, $h>(&table, 0, 0, a[2], &|_, _| None, &p),)* _ => panic!("size") } } }
    go!(4 4, 4 5, 4 6, 4 7, 4 8, 5 4, 5 5, 5 6, 5 7, 5 8, 6 4, 6 5, 6 6, 6 7, 6 8, 7 4, 7 5, 7 6, 7 7, 7 8, 8 4, 8 5, 8 6, 8 7, 9 4, 9 5, 9 6);
    let b: Vec<_> = p.bounds.lock().unwrap().iter().flatten().map(|x| x.0).collect();
    println!("{}x{}: {b:?} {:.2}s {}M nodes", a[0], a[1], t.elapsed().as_secs_f64(), p.nodes.load(std::sync::atomic::Ordering::Relaxed) / 1_000_000);
}
