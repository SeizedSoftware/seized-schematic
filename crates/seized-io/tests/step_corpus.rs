//! Reads a folder of STEP files and reports what the import makes of them (T14.11, ADR-0241).
//!
//! The files are not in the repository: they are large, and most free ones carry a share-alike
//! licence. Point `SEIZED_STEP_CORPUS` at a folder and run
//!
//! ```sh
//! cargo test --release -p seized-io --test step_corpus -- --ignored --nocapture
//! ```

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Instant;

use seized_geom::model3d::Model;
use seized_io::step::{Settings, import};

/// The STEP files in `dir`, or `dir` itself when it is one.
fn step_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if dir.is_file() {
        out.push(dir.to_path_buf());
        return;
    }
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            step_files(&p, out);
        } else if p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("step") || e.eq_ignore_ascii_case("stp"))
        {
            out.push(p);
        }
    }
}

/// The share of the triangles' edges with no triangle going the other way: 0 for a closed,
/// consistently turned mesh.
fn open_share(m: &Model) -> f64 {
    let mut ids: HashMap<[i64; 3], u32> = HashMap::new();
    let of: Vec<u32> = m
        .positions
        .iter()
        .map(|p| {
            let k = [p.x, p.y, p.z].map(|c| (c * 1e4).round() as i64);
            let n = ids.len() as u32;
            *ids.entry(k).or_insert(n)
        })
        .collect();
    let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
    for t in &m.triangles {
        let t = t.map(|i| of[i as usize]);
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            if a != b {
                *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
            }
        }
    }
    if edges.is_empty() {
        return 1.0;
    }
    edges.values().filter(|n| **n != 0).count() as f64 / edges.len() as f64
}

#[test]
#[ignore = "needs a folder of STEP files in SEIZED_STEP_CORPUS"]
fn the_corpus_imports() {
    let dir = std::env::var_os("SEIZED_STEP_CORPUS").expect("SEIZED_STEP_CORPUS is not set");
    let mut files = Vec::new();
    step_files(Path::new(&dir), &mut files);
    files.sort();
    let mut refused: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    let mut missing: BTreeMap<String, (usize, PathBuf)> = BTreeMap::new();
    let (mut good, mut leaky, mut slow) = (0, Vec::new(), Vec::new());
    let start = Instant::now();
    for f in &files {
        let text = String::from_utf8_lossy(&std::fs::read(f).unwrap()).into_owned();
        let t = Instant::now();
        let r = import(&text, &Settings::default());
        let took = t.elapsed();
        if took.as_secs_f64() > 2.0 {
            slow.push((took, f));
        }
        match r {
            Ok(i) => {
                for m in &i.missing {
                    // The entities' numbers differ per file.
                    let key: String = m.chars().filter(|c| !c.is_ascii_digit()).collect();
                    missing.entry(key).or_insert_with(|| (0, f.clone())).0 += 1;
                }
                let share = i
                    .items
                    .iter()
                    .map(|i| open_share(&i.model))
                    .fold(0.0, f64::max);
                if share > 0.0 {
                    leaky.push((share, f));
                } else {
                    good += 1;
                }
            }
            Err(e) => {
                // The entity's number differs per file, its type is what counts.
                let key: String = e
                    .split(" (#")
                    .next()
                    .unwrap_or(&e)
                    .chars()
                    .take(100)
                    .collect();
                refused.entry(key).or_default().push(f.clone());
            }
        }
    }
    leaky.sort_by(|a, b| b.0.total_cmp(&a.0));
    slow.sort_by_key(|(took, _)| std::cmp::Reverse(*took));
    println!(
        "{} files in {:.1} s: {good} closed, {} with open edges, {} refused",
        files.len(),
        start.elapsed().as_secs_f64(),
        leaky.len(),
        refused.values().map(Vec::len).sum::<usize>(),
    );
    for (why, f) in &refused {
        println!("refused {:4}  {why}  (e.g. {})", f.len(), f[0].display());
    }
    for (why, (n, f)) in &missing {
        println!("missing {n:4} faces  {why}  (e.g. {})", f.display());
    }
    for (share, f) in leaky.iter().take(40) {
        println!("open {:5.1} %  {}", share * 100.0, f.display());
    }
    for (t, f) in slow.iter().take(20) {
        println!("slow {:5.1} s  {}", t.as_secs_f64(), f.display());
    }
}
