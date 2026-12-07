//! Web server: one page plus GET /api/solve. Usage: connect4 [port] [threads] [book dir]
use connect4::{board::Board, book::Book, search, table::Table, with_size};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{atomic::Ordering::Relaxed, Arc, Mutex};
use std::time::{Duration, Instant};

const PAGE: &str = include_str!("../web/index.html");
const TIME_LIMIT: Duration = Duration::from_secs(90);

struct App {
    threads: usize,
    books: PathBuf,
    /// Table and book of the board size in use. The lock also keeps it to one search at a time.
    engine: Mutex<Option<(usize, usize, Table, Book)>>,
    /// Latest search of each browser tab: a newer request cancels the older one.
    running: Mutex<HashMap<String, Arc<search::Progress>>>,
}

fn run<const W: usize, const H: usize>(t: &Table, b: &Book, first: u64, mask: u64, threads: usize, p: &search::Progress) -> bool {
    if Board::<W, H>::has_four(first) || Board::<W, H>::has_four(first ^ mask) {
        return false;
    }
    let me = if mask.count_ones() % 2 == 0 { first } else { first ^ mask };
    let known = |me: u64, mask: u64| {
        let wins_now = Board::<W, H>::threats(me, mask) & Board::<W, H>::landing(mask) != 0;
        if wins_now { None } else { b.get::<W, H>(me, mask) }
    };
    search::analyse::<W, H>(t, me, mask, threads, &known, p);
    true
}

/// `b` lists the columns left to right, each bottom up: 1 = first player, 2 = second.
fn solve(app: &App, q: &HashMap<&str, &str>) -> Result<String, &'static str> {
    let num = |k| q.get(k).and_then(|v| v.parse::<usize>().ok()).ok_or("missing board size");
    let (w, h) = (num("w")?, num("h")?);
    fn supported<const W: usize, const H: usize>() {}
    with_size!(w, h, supported()).ok_or("unsupported board size")?;
    let cols: Vec<&str> = q.get("b").ok_or("missing board")?.split(',').collect();
    if cols.len() != w || cols.iter().any(|c| c.len() > h || c.bytes().any(|x| x != b'1' && x != b'2')) {
        return Err("bad board");
    }
    let (mut first, mut mask) = (0u64, 0u64);
    for (c, col) in cols.iter().enumerate() {
        for (r, x) in col.bytes().enumerate() {
            let bit = 1 << (c * (h + 1) + r);
            mask |= bit;
            if x == b'1' {
                first |= bit;
            }
        }
    }
    let (n1, n2) = (first.count_ones(), (first ^ mask).count_ones());
    if n1 != n2 && n1 != n2 + 1 {
        return Err("disc counts do not match alternate turns");
    }

    let p = Arc::new(search::Progress::new(w));
    let client: String = q.get("c").unwrap_or(&"").chars().take(32).collect();
    {
        let mut r = app.running.lock().unwrap();
        if let Some(old) = r.insert(client.clone(), p.clone()) {
            old.cancel.store(true, Relaxed);
        }
    }
    let mut engine = app.engine.lock().unwrap();
    let start = Instant::now();
    let mut ok = true;
    if !p.cancel.load(Relaxed) {
        if !matches!(&*engine, Some((ew, eh, ..)) if (*ew, *eh) == (w, h)) {
            *engine = None;
            *engine = Some((w, h, Table::new(256), Book::load(&app.books, w, h)));
        }
        let (_, _, table, book) = engine.as_ref().unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        std::thread::scope(|s| {
            s.spawn(|| {
                let rx = rx;
                if rx.recv_timeout(TIME_LIMIT) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                    p.cancel.store(true, Relaxed);
                }
            });
            ok = with_size!(w, h, run(table, book, first, mask, app.threads, &p)).unwrap();
            drop(tx);
        });
    }
    drop(engine);
    {
        let mut r = app.running.lock().unwrap();
        if r.get(&client).is_some_and(|x| Arc::ptr_eq(x, &p)) {
            r.remove(&client);
        }
    }
    if !ok {
        return Err("the game is already over");
    }
    let b = p.bounds.lock().unwrap();
    if b.iter().flatten().any(|(l, h)| l != h) || (p.cancel.load(Relaxed) && b.iter().all(|x| x.is_none())) {
        return Err("search stopped before a proof was found");
    }
    let q: Vec<String> = b.iter().map(|x| x.map_or("null".into(), |v| v.0.to_string())).collect();
    Ok(format!("{{\"q\":[{}],\"nodes\":{},\"ms\":{:.2}}}", q.join(","), p.nodes.load(Relaxed), start.elapsed().as_secs_f64() * 1e3))
}

/// Only this machine and Tailscale addresses (100.64.0.0/10, fd7a:115c:a1e0::/48) are served.
fn allowed(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(a) => a.is_loopback() || (a.octets()[0] == 100 && a.octets()[1] & 0xC0 == 64),
        IpAddr::V6(a) => a.is_loopback() || a.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

fn handle(app: &App, mut s: TcpStream) -> std::io::Result<()> {
    if !allowed(s.peer_addr()?.ip()) {
        return Ok(());
    }
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(s.try_clone()?.take(16 << 10));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut header = String::new();
    while reader.read_line(&mut header)? > 2 {
        header.clear();
    }
    let mut parts = line.split(' ');
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let (status, kind, body) = match (method, path) {
        ("GET", "/") => ("200 OK", "text/html; charset=utf-8", PAGE.to_string()),
        ("GET", "/api/solve") => match solve(app, &query.split('&').filter_map(|x| x.split_once('=')).collect()) {
            Ok(j) => ("200 OK", "application/json", j),
            Err(e) => ("400 Bad Request", "application/json", format!("{{\"error\":\"{e}\"}}")),
        },
        _ => ("404 Not Found", "text/plain", "not found".into()),
    };
    write!(s, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}", body.len())
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let port: u16 = a.first().map_or(4444, |x| x.parse().expect("port"));
    let threads = a.get(1).map_or(4, |x| x.parse().expect("threads"));
    let books = a.get(2).map_or("book".into(), PathBuf::from);
    let app = Arc::new(App { threads, books, engine: Mutex::new(None), running: Mutex::new(HashMap::new()) });
    let listener = TcpListener::bind(("0.0.0.0", port)).expect("port in use");
    println!("listening on {port}");
    for s in listener.incoming().flatten() {
        let app = app.clone();
        std::thread::spawn(move || handle(&app, s));
    }
}
