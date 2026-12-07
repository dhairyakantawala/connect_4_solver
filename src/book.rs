//! Opening books: exact values of early positions.
use crate::board::Board;
use std::{collections::HashMap, path::Path};

pub enum Book {
    Empty,
    /// Made by `bin/makebook`: canonical key -> value.
    Own(HashMap<u64, i8>),
    /// Pascal Pons' 7x6 book (github.com/PascalPons/connect4), all positions up to 14 discs.
    Pons { data: Vec<u8>, size: usize },
}

const PONS_DEPTH: u32 = 14;

impl Book {
    pub fn load(dir: &Path, w: usize, h: usize) -> Book {
        let Ok(data) = std::fs::read(dir.join(format!("{w}x{h}.book"))) else { return Book::Empty };
        if (w, h) == (7, 6) {
            // Header: width, height, depth, key bytes, value bytes, log2 size. Then keys, values.
            let size = data.len().saturating_sub(6) / 2;
            if data.len() != 6 + 2 * 16_777_259 || data[..6] != [7, 6, 14, 1, 1, 24] {
                eprintln!("7x6.book is not the expected file, ignoring it");
                return Book::Empty;
            }
            return Book::Pons { data, size };
        }
        Book::Own(data.chunks_exact(9).map(|e| (u64::from_le_bytes(e[..8].try_into().unwrap()), e[8] as i8)).collect())
    }

    pub fn get<const W: usize, const H: usize>(&self, me: u64, mask: u64) -> Option<i32> {
        match self {
            Book::Empty => None,
            Book::Own(m) => m.get(&Board::<W, H>::canonical(me, mask)).map(|&v| v as i32),
            Book::Pons { data, size } => {
                if mask.count_ones() > PONS_DEPTH {
                    return None;
                }
                // Base 3 key below 2^32, so slot (mod prime) plus stored byte identify it exactly.
                let key = |cols: &mut dyn Iterator<Item = usize>| {
                    let mut k = 0u64;
                    for c in cols {
                        let mut b = 1u64 << (c * (H + 1));
                        while mask & b != 0 {
                            k = k * 3 + if me & b != 0 { 1 } else { 2 };
                            b <<= 1;
                        }
                        k *= 3;
                    }
                    k / 3
                };
                let k = key(&mut (0..W)).min(key(&mut (0..W).rev()));
                let i = (k % *size as u64) as usize;
                let v = data[6 + size + i] as i32;
                (data[6 + i] == k as u8 && v != 0).then_some(v - 19)
            }
        }
    }
}
