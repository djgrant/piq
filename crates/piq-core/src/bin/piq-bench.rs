//! Benchmark entry points, driven by `packages/bench`.
//!
//! - `floor <dir> <threads> <runs>`: lists, opens and reads every file, which
//!   is the least any engine without an index can do for a full scan
//! - `query <plan> <runs>`: times a query inside this process
//! - `run <plan>`: prints the rows once, like a native CLI would
//!
//! The first two print JSON with samples in milliseconds.

use piq_core::{query_json, Query, Stats};
use std::fs::{read_dir, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

fn list(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            list(&entry.path(), files);
        } else {
            files.push(entry.path());
        }
    }
}

fn floor(dir: &Path, threads: usize) -> usize {
    let mut files = vec![];
    list(dir, &mut files);
    let next = AtomicUsize::new(0);
    let bytes = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                let mut buffer = [0; 8192];
                while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let read = File::open(path).unwrap().read(&mut buffer).unwrap();
                    bytes.fetch_add(read, Ordering::Relaxed);
                }
            });
        }
    });
    bytes.into_inner()
}

fn samples(runs: usize, mut run: impl FnMut()) -> String {
    let times: Vec<String> = (0..runs)
        .map(|_| {
            let start = Instant::now();
            run();
            format!("{:.4}", start.elapsed().as_secs_f64() * 1e3)
        })
        .collect();
    format!("[{}]", times.join(","))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["floor", dir, threads, runs] => {
            let threads = threads.parse().unwrap();
            let samples = samples(runs.parse().unwrap(), || {
                std::hint::black_box(floor(Path::new(dir), threads));
            });
            println!("{{\"samples\":{samples}}}");
        }
        ["query", plan, runs] => {
            let mut query = Query::parse(&serde_json::from_str(plan).unwrap()).unwrap();
            if let Ok(threads) = std::env::var("PIQ_THREADS") {
                query.threads = threads.parse().unwrap();
            }
            let mut rows = 0;
            let mut stats = Stats::default();
            let samples = samples(runs.parse().unwrap(), || {
                let output = query.run().unwrap_or_else(|e| panic!("{}", e.message));
                rows = output.rows;
                stats = output.stats;
            });
            println!(
                "{{\"samples\":{samples},\"rows\":{rows},\"listed\":{},\"opened\":{},\
                 \"listMs\":{:.3},\"matchMs\":{:.3},\"readMs\":{:.3},\"finishMs\":{:.3}}}",
                stats.listed,
                stats.opened,
                stats.list_us / 1e3,
                stats.match_us / 1e3,
                stats.read_us / 1e3,
                stats.finish_us / 1e3,
            );
        }
        ["run", plan] => println!("{}", query_json(plan)),
        _ => {
            eprintln!("usage: piq-bench floor <dir> <threads> <runs> | query <plan> <runs> | run <plan>");
            std::process::exit(2);
        }
    }
}
