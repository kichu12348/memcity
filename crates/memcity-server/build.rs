//! Makes `cargo test` compile before the frontend is built (rust-embed needs the folder to exist)
//! and forces a rebuild of the embedded data when the frontend or the assets change.
//! Never writes under `assets/`.
//!
//! Cargo reruns this script when the watched folders change, but it only recompiles the
//! crate when the script's *output* changes. So the script prints a hash of every embedded
//! file as `MEMCITY_EMBED_HASH`, which `embed.rs` reads with `env!`.
use std::path::{Path, PathBuf};

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn fnv(mut h: u64, bytes: &[u8]) -> u64 {
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let root = Path::new(&manifest_dir).join("../..");
    let dist = root.join("frontend/dist");
    if !dist.exists() {
        if let Err(e) = std::fs::create_dir_all(&dist) {
            println!("cargo:warning=could not create {}: {e}", dist.display());
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../frontend/dist");
    println!("cargo:rerun-if-changed=../../assets/buildings");
    println!("cargo:rerun-if-changed=../../assets/props");
    println!("cargo:rerun-if-changed=../../assets/streetkit");

    let mut files = Vec::new();
    collect(&dist, &mut files);
    for sub in ["assets/buildings", "assets/props", "assets/streetkit"] {
        collect(&root.join(sub), &mut files);
    }
    files.sort();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for f in &files {
        let is_embedded = f.starts_with(&dist)
            || f.extension().is_some_and(|e| e == "glb")
            || f.file_name().is_some_and(|n| n == "manifest.json");
        if !is_embedded {
            continue;
        }
        h = fnv(h, f.to_string_lossy().as_bytes());
        if let Ok(bytes) = std::fs::read(f) {
            h = fnv(h, &bytes);
        }
    }
    println!("cargo:rustc-env=MEMCITY_EMBED_HASH={h:016x}");
}
