//! How long the work behind the window takes, on made-up notes in a temporary folder.
//! `cargo run --profile quick -p penguin-core --example measure`

use penguin_core::{disk::File, library::Library, md};
use std::time::Instant;

fn long(lines: usize) -> String {
    let mut text = String::from("# Long\n");
    for _ in 0..lines / 6 {
        text += "## Section\nSome words with **bold**, `code` and a #tag, long enough to wrap on to a second line when the page is narrow.\n- [ ] a task\n- [x] a done task\n- a bullet with *emphasis*\n\n";
    }
    text
}

/// The median of `n` runs, in milliseconds.
fn time<T>(name: &str, n: usize, mut run: impl FnMut() -> T) {
    let mut times: Vec<f64> = (0..n)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(run());
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!("{name:<34}{:>9.3} ms", times[n / 2]);
}

fn main() {
    for lines in [1250, 2500, 5000, 10000] {
        let text = long(lines);
        time(&format!("parse, {lines} lines"), 15, || md::parse(&text));
        time(&format!("summary, {lines} lines"), 7, || md::summary(&text, ""));
    }
    let root = std::env::temp_dir().join(format!("penguin-measure-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    for i in 0..2000 {
        std::fs::write(root.join(format!("Note {i}.md")), format!("# Note {i}\n{}", long(60))).unwrap();
    }
    std::fs::write(root.join("Long.md"), long(5000)).unwrap();
    time("open, 2000 notes", 5, || Library::open(&root).unwrap());
    let mut library = Library::open(&root).unwrap();
    time("refresh, nothing changed", 9, || library.refresh().unwrap());
    for query in ["zebra", "narrow", "note 77"] {
        time(&format!("search “{query}”"), 9, || library.search(query));
    }
    let mut file = File::open(&library.root.join("Long.md")).unwrap();
    let mut n = 0;
    time("save, 5000 lines", 7, || {
        n += 1;
        let text = format!("{}{n}", file.text());
        library.save(&mut file, &text).unwrap()
    });
    std::fs::remove_dir_all(&root).unwrap();
}
