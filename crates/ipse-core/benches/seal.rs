//! Benchmarks for encrypted categories (decision 0021): opening one encrypted file, and
//! indexing a memory of 10 000 encrypted files against the same memory in clear.
#![allow(missing_docs, clippy::unwrap_used)]

use std::hint::black_box;
use std::path::Path;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use ipse_core::search::SearchIndex;
use ipse_core::seal::{self, Key};
use ipse_core::vault::{Language, Settings, Vault};

const FILES: usize = 10_000;

fn person(i: usize) -> String {
    format!(
        "---\nid: 01jcx8m2p4q6r8t0v2w4y{:05}\ntype: person\ncategory: health\ncreated: 2026-11-12T19:30:00+01:00\nupdated: 2026-11-12T19:30:00+01:00\nname: Soignant Numéro {i}\naliases:\n  - Docteur {i}\n---\n\n## Faits\n\n- Consulte le mardi. ^f-a{:03}\n- Cabinet au centre-ville.\n",
        i % 100_000,
        i % 1000
    )
}

/// A memory of `FILES` people in `health`, encrypted when `key` is given.
fn memory(root: &Path, key: Option<&Key>) -> Vault {
    let mut vault = Vault::init(
        root,
        "Camille Durand",
        Settings::new(Language::Fr, "Europe/Paris").unwrap(),
    )
    .unwrap();
    for i in 0..FILES {
        std::fs::write(root.join(format!("people/soignant-{i}.md")), person(i)).unwrap();
    }
    if let Some(key) = key {
        seal::encrypt(&mut vault, "health", key, &|_| Vec::new()).unwrap();
    }
    vault
}

fn bench_seal(c: &mut Criterion) {
    let key = Key::generate();
    let clear = tempfile::tempdir().unwrap();
    let sealed = tempfile::tempdir().unwrap();
    memory(clear.path(), None);
    memory(sealed.path(), Some(&key));

    let one = sealed.path().join("people/soignant-1.md");
    let text = std::fs::read_to_string(&one).unwrap();
    let mut group = c.benchmark_group("seal");
    group.throughput(Throughput::Elements(1));
    group.bench_function("open_one_encrypted_file", |b| {
        b.iter(|| seal::open(&one, black_box(&text)).unwrap());
    });

    group.throughput(Throughput::Elements(FILES as u64));
    group.sample_size(10);
    group.bench_function("index_10000_files_in_clear", |b| {
        b.iter(|| SearchIndex::build(black_box(clear.path())).unwrap());
    });
    group.bench_function("index_10000_encrypted_files", |b| {
        b.iter(|| SearchIndex::build(black_box(sealed.path())).unwrap());
    });
    // Opening the saved index: the sealed part decrypted in one piece.
    SearchIndex::load(clear.path()).unwrap();
    SearchIndex::load(sealed.path()).unwrap();
    group.bench_function("open_saved_index_10000_in_clear", |b| {
        b.iter(|| SearchIndex::load(black_box(clear.path())).unwrap());
    });
    group.bench_function("open_saved_index_10000_encrypted", |b| {
        b.iter(|| SearchIndex::load(black_box(sealed.path())).unwrap());
    });
    group.finish();
}

criterion_group!(benches, bench_seal);
criterion_main!(benches);
