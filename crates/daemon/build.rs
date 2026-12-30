//! Puts the built web client and the ready-made remotes into the program.

use std::fmt::Write;
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 16;
const MAX_BYTES: u64 = 1024 * 1024;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web/dist");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    collect(&root, &mut files);
    files.sort();
    let bytes: u64 = files.iter().map(|f| std::fs::metadata(f).unwrap().len()).sum();
    assert!(files.contains(&root.join("index.html")), "apps/web/dist has no index.html");
    assert!(files.len() <= MAX_FILES && bytes <= MAX_BYTES, "apps/web/dist is too large, see docs/WEB.md");
    let mut code = String::from("&[");
    for file in files {
        let name = file.strip_prefix(&root).unwrap().to_str().unwrap().replace('\\', "/");
        write!(code, "({name:?}, include_bytes!({:?})),", file.canonicalize().unwrap()).unwrap();
    }
    code.push(']');
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("web.rs"), code).unwrap();
    std::fs::write(out.join("ready.rs"), remotes()).unwrap();
}

fn remotes() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../remotes");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    collect(&root, &mut files);
    files.sort();
    let files = files.iter().filter(|f| f.extension().is_some_and(|e| e == "toml"));
    let texts = files.map(|f| format!("include_str!({:?}),", f.canonicalize().unwrap()));
    format!("&[{}]", texts.collect::<String>())
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).flatten() {
        let path = entry.path();
        if path.is_dir() { collect(&path, files) } else { files.push(path) }
    }
}
