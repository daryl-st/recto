//! Compiles the small C layer between the PDF adapter and MuPDF.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=src/pdf.c");
    println!("cargo:rerun-if-changed=../Cargo.lock");
    cc::Build::new().file("src/pdf.c").include(mupdf_headers()).compile("recto-pdf");
}

/// `mupdf-sys` does not tell where its headers are, but Cargo does.
fn mupdf_headers() -> PathBuf {
    let cargo = std::env::var_os("CARGO").expect("set by Cargo");
    let target = std::env::var("TARGET").expect("set by Cargo");
    let output = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--locked", "--filter-platform", &target])
        .output()
        .expect("cannot run cargo metadata");
    let metadata = String::from_utf8_lossy(&output.stdout);
    let manifest = metadata
        .split("\"manifest_path\":\"")
        .filter_map(|rest| rest.split('"').next())
        .find(|path| {
            let folder = Path::new(path).parent().and_then(Path::file_name);
            folder.is_some_and(|f| f.to_string_lossy().starts_with("mupdf-sys"))
        })
        .unwrap_or_else(|| panic!("mupdf-sys not found: {}", String::from_utf8_lossy(&output.stderr)));
    Path::new(manifest).with_file_name("mupdf").join("include")
}
