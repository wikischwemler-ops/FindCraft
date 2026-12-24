//! Sorts the hits and counts their file types. Runs beside the window, never inside it.
use findcraft::index::{self, Shared};
use rayon::prelude::*;
use std::cmp::Ordering;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
pub enum Col {
    Name,
    Folder,
    Type,
    Matches,
    Size,
    Date,
}

/// What a sort works on: a small copy, so the window can go on collecting hits.
pub struct Job {
    /// Entry in the index and number of matches of each hit.
    pub hits: Vec<(u32, u64)>,
    /// Most important column first; true = descending.
    pub order: Vec<(Col, bool)>,
    /// File types to show, empty = all.
    pub picked: Vec<String>,
    /// Path whose row is wanted.
    pub path: Option<String>,
}

pub struct Sorted {
    /// Positions in the list of hits, in the order to show.
    pub view: Vec<u32>,
    /// File types, most frequent first.
    pub types: Vec<(String, u64)>,
    /// Number of hits that were sorted.
    pub count: usize,
    pub row: Option<usize>,
}

/// Key of the file type: extension in lower case, "" = none, "/" = folder.
pub fn type_of(ix: &index::Index, e: &index::Entry) -> String {
    if e.is_dir() { "/".into() } else { index::extension(ix.name(e)).to_lowercase() }
}

#[derive(Default)]
struct Keys {
    name: String,
    path: String,
    kind: u32,
    size: u64,
    date: i64,
}

pub fn run(sh: &Shared, job: Job) -> Sorted {
    let mut order = job.order;
    if matches!(order.last(), Some((Col::Matches | Col::Type, _))) {
        order.push((Col::Folder, false)); // many equal values: inside them by path
    }
    let has = |c: Col| order.iter().any(|o| o.0 == c);
    let (names, paths) = (has(Col::Name), has(Col::Folder));
    let mut kinds: HashMap<String, u32> = HashMap::new();
    let mut types: Vec<(String, u64)> = Vec::new();
    let mut keys = Vec::with_capacity(job.hits.len());
    let mut wanted = None;
    // In small steps: a long read lock would hold up the scan and with it the window.
    for part in job.hits.chunks(2000) {
        findcraft::pool::calm(false);
        let ix = sh.index.read().unwrap();
        for &(entry, _) in part {
            let e = &ix.entries[entry as usize];
            let kind = type_of(&ix, e);
            let kind = *kinds.entry(kind).or_insert_with_key(|k| {
                types.push((k.clone(), 0));
                types.len() as u32 - 1
            });
            types[kind as usize].1 += 1;
            if wanted.is_none() && job.path.as_ref().is_some_and(|p| *p == ix.path(e)) {
                wanted = Some(keys.len() as u32);
            }
            keys.push(Keys {
                name: if names { ix.name(e).to_lowercase() } else { String::new() },
                path: if paths { ix.path(e).to_lowercase() } else { String::new() },
                kind,
                size: e.size,
                date: e.mtime,
            });
        }
        drop(ix);
        findcraft::pool::calm(true);
    }
    let shown: Vec<bool> = types.iter().map(|t| job.picked.is_empty() || job.picked.contains(&t.0)).collect();
    let mut view: Vec<u32> = (0..keys.len() as u32).filter(|&i| shown[keys[i as usize].kind as usize]).collect();
    let compare = |&a: &u32, &b: &u32| {
        let (x, y) = (&keys[a as usize], &keys[b as usize]);
        for &(col, down) in &order {
            let o = match col {
                Col::Name => x.name.cmp(&y.name),
                Col::Folder => x.path.cmp(&y.path),
                Col::Type => {
                    let (s, t) = (&types[x.kind as usize], &types[y.kind as usize]);
                    t.1.cmp(&s.1).then_with(|| s.0.cmp(&t.0))
                }
                Col::Matches => job.hits[a as usize].1.cmp(&job.hits[b as usize].1),
                Col::Size => x.size.cmp(&y.size),
                Col::Date => x.date.cmp(&y.date),
            };
            if o != Ordering::Equal {
                return if down { o.reverse() } else { o };
            }
        }
        a.cmp(&b)
    };
    findcraft::pool::sort().install(|| view.par_sort_unstable_by(compare));
    let row = wanted.and_then(|w| view.iter().position(|&i| i == w));
    types.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Sorted { view, types, count: keys.len(), row }
}
