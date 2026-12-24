//! Compares the Blood kernel with Rust's `memchr` on the same index, taking
//! turns so that clock and thermal changes affect both.
use std::{hint::black_box, time::Instant};

use cellar_find::{engine, CellIndex};

const ROWS: usize = 10_000;
const COLUMNS: usize = 24;
const SAMPLES: usize = 401;

fn main() {
    let started = Instant::now();
    let mut index = CellIndex::default();
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let seed = row.wrapping_mul(2_654_435_761).wrapping_add(column * 97);
            let cell = match column % 6 {
                0 => (row * COLUMNS + column).to_string(),
                1 => format!("Customer {}", seed % 90_000),
                2 => format!("user{}@example.co.nz", seed % 70_000),
                3 => format!("{}.{:02}", seed % 100_000, seed % 100),
                4 => ["paid", "pending", "refunded"][seed % 3].to_owned(),
                _ => format!(
                    "Order {} left at the front desk, signed for by the duty manager",
                    seed % 100_000
                ),
            };
            index.push(&cell).expect("benchmark data fits");
        }
    }
    println!(
        "engine={} cells={} text_mb={:.1} index_build_ms={:.2}",
        engine(),
        index.cells(),
        index.text_bytes() as f64 / 1e6,
        started.elapsed().as_secs_f64() * 1e3
    );
    for query in [
        "zebra",
        "user4242@",
        "4242",
        "refunded",
        "e",
        "signed for by",
    ] {
        let (mut kernel, mut memchr) = (Vec::new(), Vec::new());
        let mut matches = 0;
        for _ in 0..SAMPLES {
            let started = Instant::now();
            matches = black_box(index.find(black_box(query))).len();
            kernel.push(started.elapsed().as_secs_f64() * 1e3);
            let started = Instant::now();
            assert_eq!(
                black_box(index.find_with_memchr(black_box(query))).len(),
                matches
            );
            memchr.push(started.elapsed().as_secs_f64() * 1e3);
        }
        kernel.sort_by(f64::total_cmp);
        memchr.sort_by(f64::total_cmp);
        let (kernel, memchr) = (kernel[SAMPLES / 2], memchr[SAMPLES / 2]);
        println!(
            "query={query:?} matches={matches} {}_ms={kernel:.3} memchr_ms={memchr:.3} speedup={:.2}x",
            engine(),
            memchr / kernel
        );
    }
}
