//! Prints the licences of everything built into the program, for the packages.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const NAMES: [&str; 6] = ["LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "THIRD_PARTY"];

fn output(program: &str, args: &[&str]) -> String {
    let out = Command::new(program).args(args).output().unwrap_or_else(|e| panic!("{program}: {e}"));
    assert!(out.status.success(), "{program}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

fn files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).into_iter().flatten().map(|entry| entry.unwrap().path()).collect()
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

/// The licences of the fonts and pictures a crate carries.
fn assets(dir: &Path, found: &mut Vec<PathBuf>) {
    for path in files(dir) {
        if path.is_dir() {
            assets(&path, found);
        } else if ["LICENSE.txt", "OFL.txt"].iter().any(|end| name(&path).ends_with(end)) {
            found.push(path);
        }
    }
}

fn main() {
    let host = output("rustc", &["--print", "host-tuple"]);
    let args = ["metadata", "--format-version", "1", "--locked", "--filter-platform", host.trim()];
    let metadata: Value = serde_json::from_str(&output("cargo", &args)).unwrap();
    let mut owners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for package in metadata["packages"].as_array().unwrap().iter().filter(|p| !p["source"].is_null()) {
        let folder = Path::new(package["manifest_path"].as_str().unwrap()).parent().unwrap();
        // A crate of a larger repository, such as Rune's, has its licence at the top.
        let top = folder.ancestors().skip(1).find(|f| f.join(".git").exists()).unwrap_or(folder);
        let mut found: Vec<PathBuf> = files(folder).into_iter().chain(files(top)).collect();
        found.retain(|f| f.is_file() && NAMES.iter().any(|n| name(f).to_uppercase().starts_with(n)));
        assets(&folder.join("assets"), &mut found);
        let field = |key: &str| package[key].as_str().unwrap_or("None");
        let label = format!("{} {} ({})", field("name"), field("version"), field("license"));
        let mut texts: Vec<String> = found.iter().map(|f| String::from_utf8_lossy(&fs::read(f).unwrap()).replace("\r\n", "\n").trim().to_owned()).collect();
        if texts.is_empty() {
            texts.push("No licence file in the crate.".to_owned());
        }
        for text in texts {
            owners.entry(text).or_default().insert(label.clone());
        }
    }
    let mut owners: Vec<_> = owners.into_iter().map(|(text, labels)| (labels, text)).collect();
    owners.sort();
    for (labels, text) in owners {
        let labels: Vec<String> = labels.into_iter().collect();
        println!("\n{}\n{}\n\n{text}", "=".repeat(72), labels.join("\n"));
    }
}
