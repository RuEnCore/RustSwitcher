//! Compiles a `word<TAB>rank` dictionary into an fst map.
//!
//! Usage: cargo run -p rswitcher-core --example build_fst -- <input.txt> <output.fst>

use std::{
    env,
    fs::File,
    io::{BufRead, BufReader, BufWriter},
};

fn main() {
    let mut args = env::args().skip(1);
    let input = args
        .next()
        .expect("usage: build_fst <input.txt> <output.fst>");
    let output = args
        .next()
        .expect("usage: build_fst <input.txt> <output.fst>");

    let reader = BufReader::new(File::open(&input).expect("cannot open input"));
    let mut entries: Vec<(String, u64)> = Vec::new();
    for line in reader.lines() {
        let line = line.expect("cannot read input");
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (word, rank) = line.split_once('\t').expect("expected word<TAB>rank");
        entries.push((
            word.to_string(),
            rank.parse().expect("rank must be a number"),
        ));
    }

    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries.dedup_by(|later, kept| {
        if later.0 == kept.0 {
            kept.1 = kept.1.min(later.1);
            true
        } else {
            false
        }
    });

    let writer = BufWriter::new(File::create(&output).expect("cannot create output"));
    let mut builder = fst::MapBuilder::new(writer).expect("cannot start fst builder");
    for (word, rank) in &entries {
        builder
            .insert(word.as_bytes(), *rank)
            .expect("duplicate or unsorted dictionary entry");
    }
    builder.finish().expect("cannot finish fst");

    let bytes = std::fs::metadata(&output)
        .expect("cannot stat output")
        .len();
    println!("{output}: {} words, {bytes} bytes", entries.len());
}
