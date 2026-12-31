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
    /// Show only what is in this folder and below.
    pub folder: Option<String>,
    /// Largest file types and folders first, otherwise those with most files.
    pub by_size: bool,
    /// Path whose row is wanted.
    pub path: Option<String>,
}

/// A folder with hits. Its numbers include all folders below it.
pub struct Node {
    pub path: String,
    /// Where the shown name starts in `path`. Folders without hits of their own and with a single
    /// folder in them share a line with it.
    pub name: usize,
    pub depth: usize,
    pub count: u64,
    pub size: u64,
    /// Share of the folder above in hits and in size, 0 to 1.
    pub share: [f32; 2],
    /// The first node that is not below this one.
    pub next: usize,
}

impl Node {
    pub fn label(&self) -> &str {
        self.path[self.name..].trim_end_matches('\\')
    }
}

pub struct Sorted {
    /// Positions in the list of hits, in the order to show.
    pub view: Vec<u32>,
    /// File types of all hits with their number and size, the most important first.
    pub types: Vec<(String, u64, u64)>,
    /// Folders of the hits with a picked type, from top to bottom.
    pub tree: Vec<Node>,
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
    /// Number of the folder.
    dir: u32,
}

#[derive(Default)]
struct Dir {
    path: String,
    above: Option<usize>,
    kids: Vec<usize>,
    own: u64,
    count: u64,
    size: u64,
}

/// The folder above, `None` for a drive or a network share.
fn parent(path: &str) -> Option<&str> {
    let p = path.trim_end_matches('\\');
    let at = p.rfind('\\')?;
    if let Some(share) = p.strip_prefix("\\\\") {
        return (share.matches('\\').count() > 1).then(|| &p[..at]);
    }
    Some(if at == 2 { &p[..3] } else { &p[..at] })
}

/// Number of a folder in `dirs`; the ones above it are added first, so they have smaller numbers.
fn add(dirs: &mut Vec<Dir>, known: &mut HashMap<String, usize>, path: &str) -> usize {
    if let Some(&i) = known.get(path) {
        return i;
    }
    let above = parent(path).map(|p| add(dirs, known, p));
    dirs.push(Dir { path: path.into(), above, ..Default::default() });
    known.insert(path.into(), dirs.len() - 1);
    dirs.len() - 1
}

/// Turns the folders with their own hits into the list to show.
fn tree(mut dirs: Vec<Dir>, by_size: bool) -> Vec<Node> {
    fn walk(dirs: &mut [Dir], nodes: &mut Vec<Node>, mut i: usize, name: usize, depth: usize, above: (u64, u64)) {
        while dirs[i].own == 0 && dirs[i].kids.len() == 1 {
            i = dirs[i].kids[0];
        }
        let d = &mut dirs[i];
        let (path, kids, whole) = (std::mem::take(&mut d.path), std::mem::take(&mut d.kids), (d.count, d.size));
        let share = |part: u64, all: u64| if all > 0 { (part as f64 / all as f64) as f32 } else { 0.0 };
        let (at, below) = (nodes.len(), path.trim_end_matches('\\').len() + 1);
        nodes.push(Node { path, name, depth, count: whole.0, size: whole.1, share: [share(whole.0, above.0), share(whole.1, above.1)], next: 0 });
        for k in kids {
            walk(dirs, nodes, k, below, depth + 1, whole);
        }
        nodes[at].next = nodes.len();
    }
    let mut top = vec![];
    // Backwards: every folder is complete before it is added to the one above.
    for i in (0..dirs.len()).rev() {
        let (count, size) = (dirs[i].count, dirs[i].size);
        if count == 0 {
            continue; // only types that are not picked
        }
        match dirs[i].above {
            Some(a) => {
                dirs[a].count += count;
                dirs[a].size += size;
                dirs[a].kids.push(i);
            }
            None => top.push(i),
        }
    }
    let sorted = |dirs: &[Dir], v: &mut Vec<usize>| {
        v.sort_by_cached_key(|&i| {
            let d = &dirs[i];
            (std::cmp::Reverse(if by_size { (d.size, d.count) } else { (d.count, d.size) }), d.path.to_lowercase())
        });
    };
    for i in 0..dirs.len() {
        let mut kids = std::mem::take(&mut dirs[i].kids);
        sorted(&dirs, &mut kids);
        dirs[i].kids = kids;
    }
    sorted(&dirs, &mut top);
    let whole = top.iter().fold((0, 0), |s, &i| (s.0 + dirs[i].count, s.1 + dirs[i].size));
    let mut nodes = vec![];
    for i in top {
        walk(&mut dirs, &mut nodes, i, 0, 0, whole);
    }
    nodes
}

pub fn run(sh: &Shared, job: Job) -> Sorted {
    let mut order = job.order;
    if matches!(order.last(), Some((Col::Matches | Col::Type, _))) {
        order.push((Col::Folder, false)); // many equal values: inside them by path
    }
    let has = |c: Col| order.iter().any(|o| o.0 == c);
    let (names, paths) = (has(Col::Name), has(Col::Folder));
    let mut kinds: HashMap<String, u32> = HashMap::new();
    let mut types: Vec<(String, u64, u64)> = Vec::new();
    let (mut dirs, mut known, mut numbers) = (vec![], HashMap::new(), HashMap::<u32, u32>::new());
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
                types.push((k.clone(), 0, 0));
                types.len() as u32 - 1
            });
            types[kind as usize].1 += 1;
            types[kind as usize].2 += e.size;
            let dir = *numbers.entry(e.dir).or_insert_with(|| add(&mut dirs, &mut known, ix.folder(e)) as u32);
            if wanted.is_none() && job.path.as_ref().is_some_and(|p| *p == ix.path(e)) {
                wanted = Some(keys.len() as u32);
            }
            keys.push(Keys {
                name: if names { ix.name(e).to_lowercase() } else { String::new() },
                path: if paths { ix.path(e).to_lowercase() } else { String::new() },
                kind,
                size: e.size,
                date: e.mtime,
                dir,
            });
        }
        drop(ix);
        findcraft::pool::calm(true);
    }
    let shown: Vec<bool> = types.iter().map(|t| job.picked.is_empty() || job.picked.contains(&t.0)).collect();
    let mut view: Vec<u32> = (0..keys.len() as u32).filter(|&i| shown[keys[i as usize].kind as usize]).collect();
    for &i in &view {
        let k = &keys[i as usize];
        let d = &mut dirs[k.dir as usize];
        d.own += 1;
        d.count += 1;
        d.size += k.size;
    }
    if let Some(f) = &job.folder {
        let mut inside: Vec<bool> = Vec::with_capacity(dirs.len());
        for d in &dirs {
            inside.push(d.path == *f || d.above.is_some_and(|a| inside[a]));
        }
        view.retain(|&i| inside[keys[i as usize].dir as usize]);
    }
    let tree = tree(dirs, job.by_size);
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
    let weight = |t: &(String, u64, u64)| if job.by_size { (t.2, t.1) } else { (t.1, 0) };
    types.sort_by(|a, b| weight(b).cmp(&weight(a)).then_with(|| a.0.cmp(&b.0)));
    Sorted { view, types, tree, count: keys.len(), row }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_above() {
        for (path, above) in [("D:\\", None), ("D:\\a", Some("D:\\")), ("D:\\a\\b", Some("D:\\a")), (r"\\nas\share", None), (r"\\nas\share\a", Some(r"\\nas\share"))] {
            assert_eq!(parent(path), above, "{path}");
        }
    }

    #[test]
    fn folder_tree() {
        let base = tempfile::tempdir().unwrap();
        for (file, size) in [("x/only/a/1.c", 10), ("x/only/a/2.c", 10), ("x/only/a/deep/3.c", 10), ("x/only/b/big.c", 500), ("x/only/b/n.txt", 1), ("x/only/0.c", 5), ("x/only/ab/4.c", 1)] {
            let f = base.path().join(file);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, vec![b'x'; size]).unwrap();
        }
        let sh = index::scan(index::parse_roots(base.path().to_str().unwrap()).unwrap());
        while !sh.is_done() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let hits: Vec<(u32, u64)> = sh.index.read().unwrap().entries.iter().enumerate().filter(|(_, e)| !e.is_dir()).map(|(i, _)| (i as u32, 1)).collect();
        let look = |picked: Vec<String>, folder: Option<String>, by_size: bool| {
            let s = run(&sh, Job { hits: hits.clone(), order: vec![(Col::Name, false)], picked, folder, by_size, path: None });
            let ix = sh.index.read().unwrap();
            let files: Vec<&str> = s.view.iter().map(|&i| ix.name(&ix.entries[hits[i as usize].0 as usize])).collect();
            (s.tree.iter().map(|n| (n.label().rsplit('\\').next().unwrap().to_string(), n.depth, n.count, n.size)).collect::<Vec<_>>(), files.join(" "), s.tree)
        };
        let row = |s: &str, d, n, b| (s.to_string(), d, n, b);
        // Most files first; "x" has only "only" in it and shares its line.
        let (rows, files, tree) = look(vec![], None, false);
        assert_eq!(rows, [row("only", 0, 7, 537), row("a", 1, 3, 30), row("deep", 2, 1, 10), row("b", 1, 2, 501), row("ab", 1, 1, 1)]);
        assert_eq!(files, "0.c 1.c 2.c 3.c 4.c big.c n.txt");
        assert_eq!((tree[0].next, tree[1].next), (5, 3));
        assert!((tree[1].share[0] - 3.0 / 7.0).abs() < 0.001 && tree[3].share[1] > 0.9);
        // A folder shows what is below it too, but not "ab", which only starts like it.
        assert_eq!(look(vec![], Some(tree[1].path.clone()), false).1, "1.c 2.c 3.c");
        // By size, and only one type.
        assert_eq!(look(vec![], None, true).0[1], row("b", 1, 2, 501));
        assert_eq!(look(vec!["txt".into()], None, false).0, [row("b", 0, 1, 1)]);
    }
}
