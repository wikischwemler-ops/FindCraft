//! The window: search fields on top, hits in a table, preview below.
use findcraft::index::{self, Shared};
use findcraft::query::{Kind, Query};
use findcraft::search::{self, Hit, Line, Search};
use crate::settings::{t, Saved, Settings};
use findcraft::expr;
use crate::theme::{ACCENT, BORDER, CARD, MUTED};
use crate::{fit, shell, update};
use eframe::egui::{self, text::LayoutJob, Align, Color32, FontId, Key, Layout, RichText, TextFormat};
use egui_extras::{Column, TableBuilder};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rayon::prelude::*;
use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Below this age (seconds) an index counts as fresh.
const FRESH: u64 = 60;
const MARK: Color32 = Color32::from_rgb(255, 200, 80);
const RED: Color32 = Color32::from_rgb(255, 120, 110);

#[derive(Default, Clone)]
pub struct Start {
    pub folder: Option<String>,
    pub name: Option<String>,
    pub content: Option<String>,
    pub shot: Option<std::path::PathBuf>,
    pub english: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Col {
    Name,
    Folder,
    Type,
    Matches,
    Size,
    Date,
}

enum Upd {
    None,
    Checking(Receiver<Result<update::Check, String>>, bool),
    Offer(String, String, Option<update::Asset>),
    Loading(Receiver<Result<std::path::PathBuf, String>>, Arc<AtomicU64>, u64),
    Note(String),
}

struct App {
    set: Settings,
    saved: Settings,
    name: String,
    content: String,
    kind: Kind,
    types: String,
    size: String,
    date: String,
    group: String,
    flat: bool,
    help: bool,
    /// Search given on the command line: also reads contents at once.
    given: bool,
    /// The running query reads contents (also through `inhalt:…`).
    reads: bool,
    /// Frequency of each file type among the hits, most frequent first.
    facets: Vec<(String, u64)>,
    /// Types picked in the side bar; empty = all. `view` then holds the rows to show.
    picked: Vec<String>,
    view: Vec<u32>,
    drives: Vec<String>,

    /// Index in use, and a newer one that is being built to replace it.
    index: Option<Arc<Shared>>,
    next: Option<Arc<Shared>>,
    loading: Option<Receiver<Option<Shared>>>,
    unsaved: bool,

    search: Option<Search>,
    /// Index that the shown hits belong to, and the one the running search uses.
    hits_index: Option<Arc<Shared>>,
    hits: Vec<Hit>,
    /// A repeated search collects here, so the shown list does not flicker.
    quiet: Option<(Arc<Shared>, Vec<Hit>)>,
    query: Query,
    mark: Vec<regex::Regex>,
    typed: Option<Instant>,
    error: Option<String>,
    sort: Option<(Col, bool)>,
    dirty: bool,
    last_sort: Instant,

    selected: Option<usize>,
    scroll: bool,
    preview_of: String,
    preview: Vec<Line>,

    upd: Upd,
    guard: fit::Guard,
    shot: Option<std::path::PathBuf>,
    shot_at: Option<Instant>,
    focus: bool,
}

pub fn run(start: Start) -> eframe::Result {
    let (pos, size) = fit::start();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../packaging/findcraft.png")).unwrap_or_default();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size(size).with_position(pos).with_min_inner_size([420.0, 320.0]).with_drag_and_drop(true).with_icon(icon),
        ..Default::default()
    };
    eframe::run_native("FindCraft", opts, Box::new(move |cc| Ok(Box::new(App::new(cc, start)))))
}

fn fonts(ctx: &egui::Context) {
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let mut f = egui::FontDefinitions::default();
    for (file, fam) in [("segoeui.ttf", egui::FontFamily::Proportional), ("consola.ttf", egui::FontFamily::Monospace)] {
        if let Ok(b) = std::fs::read(format!("{dir}\\Fonts\\{file}")) {
            f.font_data.insert(file.into(), Arc::new(egui::FontData::from_owned(b)));
            f.families.entry(fam).or_default().insert(0, file.into());
        }
    }
    ctx.set_fonts(f);
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, start: Start) -> Self {
        let ctx = &cc.egui_ctx;
        fonts(ctx);
        crate::theme::apply(ctx);
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut set = Settings::load();
        let saved = set.clone();
        if start.english {
            set.english = true;
        }
        set.apply();
        if let Some(f) = &start.folder {
            set.roots = f.trim_matches('"').to_string();
        }
        let (tx, rx) = channel();
        let c = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(index::load(&index::cache_file()).ok());
            c.request_repaint();
        });
        let go = start.name.is_some() || start.content.is_some();
        let mut a = App {
            name: start.name.unwrap_or_default(),
            content: start.content.unwrap_or_default(),
            kind: Kind::All,
            types: String::new(),
            size: String::new(),
            date: String::new(),
            group: String::new(),
            flat: false,
            help: false,
            given: go,
            reads: false,
            facets: vec![],
            picked: vec![],
            view: vec![],
            drives: shell::drives(),
            index: None,
            next: None,
            loading: Some(rx),
            unsaved: false,
            search: None,
            hits_index: None,
            hits: vec![],
            quiet: None,
            query: Query::default(),
            mark: vec![],
            typed: go.then(Instant::now),
            error: None,
            sort: None,
            dirty: false,
            last_sort: Instant::now(),
            selected: None,
            scroll: false,
            preview_of: String::new(),
            preview: vec![],
            upd: Upd::None,
            guard: Default::default(),
            shot: start.shot,
            shot_at: None,
            focus: true,
            saved,
            set,
        };
        if a.set.check_updates && a.shot.is_none() {
            a.check_update(ctx, false);
        }
        a
    }

    // ---- index and search ----

    fn new_query(&self, scope: Vec<String>) -> Query {
        Query {
            name: self.name.clone(),
            name_regex: self.set.name_regex,
            name_case: self.set.name_case,
            full_path: self.set.full_path,
            content: self.content.clone(),
            content_regex: self.set.content_regex,
            content_case: self.set.content_case,
            binary: self.set.binary,
            kind: self.kind,
            types: self.types.clone(),
            size: self.size.clone(),
            date: self.date.clone(),
            group: self.group.clone(),
            skip_noise: self.set.skip_noise,
            hide_hidden: self.set.hide_hidden,
            flat: self.flat,
            in_zip: self.set.in_zip,
            no_docs: self.set.no_docs,
            scope,
        }
    }

    fn drop_next(&mut self) {
        if let Some(n) = self.next.take() {
            n.cancel.store(true, Relaxed);
        }
    }

    /// Replaces the index by a new scan that searches can use at once.
    fn rescan(&mut self, roots: Vec<String>, shallow: bool) {
        self.drop_next();
        if let Some(i) = &self.index {
            i.cancel.store(true, Relaxed);
        }
        self.index = Some(index::scan_with(roots, shallow));
        self.unsaved = true;
    }

    fn start_search(&mut self, ctx: &egui::Context) {
        let live = self.typed.take().is_some() && !std::mem::take(&mut self.given);
        self.error = None;
        let roots = match index::parse_roots(&self.set.roots) {
            Ok(r) if !r.is_empty() => r,
            Ok(_) => {
                self.error = Some(t("Bitte einen Ordner oder ein Laufwerk angeben.", "Please enter a folder or drive.").into());
                return;
            }
            Err(e) => {
                self.error = Some(format!("{} {e}", t("Ordner nicht gefunden:", "Folder not found:")));
                return;
            }
        };
        let q = self.new_query(roots.clone());
        if q.is_empty() {
            self.search = None;
            self.quiet = None;
            self.clear();
            self.query = q;
            return;
        }
        let c = match q.compile() {
            Ok(c) => c,
            Err(e) => {
                self.error = Some(format!("{} {e}", t("Nicht verstanden:", "Not understood:")));
                return;
            }
        };
        let reads = c.content.is_some();
        if live && reads {
            return; // contents wait for Enter
        }
        let usable = self.index.as_ref().is_some_and(|i| i.covers(&roots) && !i.cancel.load(Relaxed));
        let old = self.index.as_ref().is_some_and(|i| i.is_done() && i.age() > FRESH);
        if !usable || (old && reads) {
            // Reading contents takes longer than a scan, so it always works on a fresh one.
            self.rescan(roots, q.flat);
        } else if old && self.next.is_none() {
            // Names: answer from the known index at once, and again when the new one is ready.
            self.next = self.index.as_ref().map(|i| index::scan(i.roots.clone()));
        }
        self.save_settings();
        self.mark.clear();
        c.expr.marks(&mut self.mark);
        self.reads = reads;
        self.query = q;
        self.clear();
        self.quiet = None;
        self.launch(ctx, false);
    }

    fn clear(&mut self) {
        self.hits.clear();
        self.facets.clear();
        self.picked.clear();
        self.view.clear();
        self.selected = None;
    }

    /// Number of rows shown, and the hit behind a row.
    fn rows(&self) -> usize {
        if self.picked.is_empty() { self.hits.len() } else { self.view.len() }
    }
    fn hit(&self, row: usize) -> Option<&Hit> {
        self.hits.get(if self.picked.is_empty() { row } else { *self.view.get(row)? as usize })
    }

    /// Counts the file types and applies the picked ones.
    fn refresh_types(&mut self) {
        let Some(sh) = self.hits_index.clone() else { return };
        let ix = sh.index.read().unwrap();
        let mut n: HashMap<String, u64> = HashMap::new();
        for h in &self.hits {
            *n.entry(type_of(&ix, &ix.entries[h.entry as usize])).or_default() += 1;
        }
        self.facets = n.into_iter().collect();
        self.facets.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        self.view.clear();
        if !self.picked.is_empty() {
            self.view = (0..self.hits.len() as u32).filter(|&i| self.picked.contains(&type_of(&ix, &ix.entries[self.hits[i as usize].entry as usize]))).collect();
        }
    }

    fn launch(&mut self, ctx: &egui::Context, quiet: bool) {
        let Some(ix) = self.index.clone() else { return };
        let c = ctx.clone();
        match search::start(ix.clone(), &self.query, move || c.request_repaint_after(Duration::from_millis(30))) {
            Ok(s) => {
                self.search = Some(s);
                if quiet {
                    self.quiet = Some((ix, vec![]));
                } else {
                    self.hits_index = Some(ix);
                }
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn searching(&self) -> bool {
        self.search.as_ref().is_some_and(|s| !s.done.load(Relaxed))
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                r => {
                    self.loading = None;
                    self.index = r.ok().flatten().map(Arc::new);
                    // Prepare the index for the chosen folders, so the first search is instant.
                    if let Ok(roots) = index::parse_roots(&self.set.roots) {
                        match &self.index {
                            _ if roots.is_empty() => {}
                            Some(i) if i.covers(&roots) => {
                                if i.age() > FRESH {
                                    self.next = Some(index::scan(i.roots.clone()));
                                }
                            }
                            _ => self.rescan(roots, false),
                        }
                    }
                }
            }
        }
        if self.next.as_ref().is_some_and(|n| n.is_done()) {
            self.index = self.next.take();
            self.unsaved = true;
            if !self.query.is_empty() && !self.reads {
                self.launch(ctx, !self.hits.is_empty());
            }
        }
        if self.unsaved && self.shot.is_none() {
            if let Some(i) = self.index.clone().filter(|i| i.is_done() && !i.shallow && !i.cancel.load(Relaxed)) {
                self.unsaved = false;
                std::thread::spawn(move || {
                    let _ = index::save(&i, &index::cache_file());
                });
            }
        }
        if let Some(s) = &self.search {
            // Read "done" first, then empty the channel: nothing can be missed.
            let done = s.done.load(Relaxed);
            for h in s.rx.try_iter() {
                match &mut self.quiet {
                    Some((_, v)) => v.extend(h),
                    None => {
                        self.hits.extend(h);
                        self.dirty = true;
                    }
                }
            }
            if done {
                if let Some((ix, v)) = self.quiet.take() {
                    let sel = self.selected.and_then(|r| self.path(r));
                    self.hits = v;
                    self.hits_index = Some(ix);
                    self.sort_now();
                    self.selected = sel.and_then(|p| (0..self.rows()).find(|&r| self.path(r).as_ref() == Some(&p)));
                }
            }
        }
        if self.dirty && (!self.searching() || self.last_sort.elapsed() > Duration::from_millis(700)) {
            let sel = self.selected.and_then(|r| self.hit(r)).map(|h| h.entry);
            self.sort_now();
            if self.sort.is_some() {
                self.selected = sel.and_then(|e| (0..self.rows()).find(|&r| self.hit(r).is_some_and(|h| h.entry == e)));
            }
        }
    }

    fn sort_now(&mut self) {
        self.sort_hits();
        self.refresh_types();
    }

    fn sort_hits(&mut self) {
        self.dirty = false;
        self.last_sort = Instant::now();
        let (Some((col, down)), Some(sh)) = (self.sort, self.hits_index.clone()) else { return };
        let ix = sh.index.read().unwrap();
        let en = |h: &Hit| &ix.entries[h.entry as usize];
        match col {
            Col::Name => self.hits.par_sort_by_cached_key(|h| ix.name(en(h)).to_lowercase()),
            Col::Folder => self.hits.par_sort_by_cached_key(|h| ix.path(en(h)).to_lowercase()),
            Col::Type => {
                // Most frequent type first, inside a type by path.
                let mut n: HashMap<String, u64> = HashMap::new();
                for h in &self.hits {
                    *n.entry(type_of(&ix, en(h))).or_default() += 1;
                }
                self.hits.par_sort_by_cached_key(|h| {
                    let k = type_of(&ix, en(h));
                    (std::cmp::Reverse(n[&k]), k, ix.path(en(h)).to_lowercase())
                });
            }
            Col::Matches => self.hits.par_sort_by_key(|h| h.count),
            Col::Size => self.hits.par_sort_by_key(|h| en(h).size),
            Col::Date => self.hits.par_sort_by_key(|h| en(h).mtime),
        }
        if down {
            self.hits.reverse();
        }
    }

    fn path(&self, row: usize) -> Option<String> {
        let sh = self.hits_index.as_ref()?;
        let ix = sh.index.read().unwrap();
        Some(ix.path(ix.entries.get(self.hit(row)?.entry as usize)?))
    }

    fn save_settings(&mut self) {
        if self.shot.is_none() && self.set != self.saved {
            self.set.save();
            self.saved = self.set.clone();
        }
    }

    // ---- update ----

    fn check_update(&mut self, ctx: &egui::Context, manual: bool) {
        let (tx, rx) = channel();
        let c = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::check());
            c.request_repaint();
        });
        self.upd = Upd::Checking(rx, manual);
    }

    fn update_bar(&mut self, ctx: &egui::Context) {
        let mut next = None;
        match &self.upd {
            Upd::Checking(rx, manual) => match rx.try_recv() {
                Ok(Ok(update::Check::Newer { latest, url, setup })) => next = Some(Upd::Offer(latest, url, setup)),
                Ok(Ok(update::Check::UpToDate { .. })) if *manual => next = Some(Upd::Note(t("FindCraft ist aktuell.", "FindCraft is up to date.").into())),
                Ok(Err(e)) if *manual => next = Some(Upd::Note(format!("{} {e}", t("Update-Prüfung nicht möglich:", "Update check failed:")))),
                Ok(_) => next = Some(Upd::None),
                Err(_) => {}
            },
            Upd::Loading(rx, ..) => {
                if let Ok(r) = rx.try_recv() {
                    match r.and_then(|p| update::install(&p)) {
                        Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(e) => next = Some(Upd::Note(format!("{} {e}", t("Update fehlgeschlagen:", "Update failed:")))),
                    }
                }
            }
            _ => {}
        }
        if let Some(n) = next.take() {
            self.upd = n;
        }
        if matches!(self.upd, Upd::None | Upd::Checking(..)) {
            return;
        }
        egui::TopBottomPanel::top("update").frame(egui::Frame::new().fill(CARD).inner_margin(8)).show(ctx, |ui| {
            ui.horizontal(|ui| match &self.upd {
                Upd::Offer(v, url, setup) => {
                    ui.label(RichText::new(format!("{} {v}", t("Neue Version verfügbar:", "New version available:"))).color(ACCENT).strong());
                    if let Some(a) = setup {
                        if ui.button(t("Jetzt installieren", "Install now")).clicked() {
                            let (tx, rx) = channel();
                            let n = Arc::new(AtomicU64::new(0));
                            let (a2, n2, c) = (a.clone(), n.clone(), ctx.clone());
                            std::thread::spawn(move || {
                                let _ = tx.send(update::download(&a2, &n2));
                                c.request_repaint();
                            });
                            next = Some(Upd::Loading(rx, n, a.size));
                        }
                    }
                    ui.hyperlink_to(t("Was ist neu?", "What is new?"), url);
                    if ui.button(t("Später", "Later")).clicked() {
                        next = Some(Upd::None);
                    }
                }
                Upd::Loading(_, n, size) => {
                    ui.label(t("Update wird geladen …", "Downloading update …"));
                    ui.add(egui::ProgressBar::new(n.load(Relaxed) as f32 / (*size).max(1) as f32).show_percentage());
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
                Upd::Note(s) => {
                    ui.label(s);
                    if ui.button("OK").clicked() {
                        next = Some(Upd::None);
                    }
                }
                _ => {}
            });
        });
        if let Some(n) = next {
            self.upd = n;
        }
    }

    // ---- window parts ----

    fn top(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("fields").frame(egui::Frame::new().fill(crate::theme::PANEL).inner_margin(12)).show(ctx, |ui| {
            let label = |ui: &mut egui::Ui, s: &str| {
                ui.allocate_ui_with_layout([70.0, 30.0].into(), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(70.0);
                    ui.label(RichText::new(s).color(MUTED));
                });
            };
            let mut now = false;
            let mut soon = false;
            row(ui, |ui| {
                label(ui, t("Name", "Name"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    soon |= toggle(ui, &mut self.set.full_path, t("Pfad", "Path"), t("Muster gegen den ganzen Pfad prüfen", "Match against the whole path"));
                    if ui.button("?").on_hover_text(t("Suchbegriffe erklären (F1)", "Explain search terms (F1)")).clicked() {
                        self.help = !self.help;
                    }
                    soon |= toggle(ui, &mut self.set.name_regex, ".*", t("Regulärer Ausdruck", "Regular expression"));
                    soon |= toggle(ui, &mut self.set.name_case, "Aa", t("Groß-/Kleinschreibung beachten", "Match case"));
                    let hint = if self.set.name_regex { r"^fw_\d+\.(hex|bin)$" } else { t("*.hex   oder   rechnung datum:jahr   oder   *.jpg größe:>5MB", "*.hex   or   invoice date:year   or   *.jpg size:>5MB") };
                    let r = field(ui, &mut self.name, hint);
                    if std::mem::take(&mut self.focus) {
                        r.request_focus();
                    }
                    soon |= r.changed();
                    now |= entered(ui, &r);
                });
            });
            row(ui, |ui| {
                label(ui, t("Inhalt", "Content"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut docs = !self.set.no_docs;
                    toggle(ui, &mut docs, "Office/PDF", t("Text in Word-, Excel-, PowerPoint-, OpenDocument- und PDF-Dateien lesen", "Read the text of Word, Excel, PowerPoint, OpenDocument and PDF files"));
                    self.set.no_docs = !docs;
                    toggle(ui, &mut self.set.binary, t("Binär", "Binary"), t("Auch Binärdateien durchsuchen (langsamer)", "Also search binary files (slower)"));
                    toggle(ui, &mut self.set.content_regex, ".*", t("Regulärer Ausdruck", "Regular expression"));
                    toggle(ui, &mut self.set.content_case, "Aa", t("Groß-/Kleinschreibung beachten", "Match case"));
                    let r = field(ui, &mut self.content, t("Text in den Dateien (leer = nur Namen), Start mit Enter", "Text inside the files (empty = names only), start with Enter"));
                    now |= entered(ui, &r);
                });
            });
            row(ui, |ui| {
                label(ui, t("Suchen in", "Search in"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.drives.len() > 1 && ui.button(t("Alle", "All")).on_hover_text(t("Alle Laufwerke", "All drives")).clicked() {
                        self.set.roots = self.drives.join("; ");
                        now = true;
                    }
                    for d in self.drives.iter().rev() {
                        if ui.button(&d[..2]).on_hover_text(t("Ganzes Laufwerk", "Whole drive")).clicked() {
                            self.set.roots = d.clone();
                            now = true;
                        }
                    }
                    if ui.button(t("Ordner …", "Folder …")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            self.set.roots = p.to_string_lossy().into_owned();
                            now = true;
                        }
                    }
                    let r = field(ui, &mut self.set.roots, "D:\\workspace");
                    now |= entered(ui, &r);
                });
            });
            row(ui, |ui| {
                ui.add_space(78.0);
                let busy = self.searching();
                if busy {
                    if ui.add(egui::Button::new(t("Stopp", "Stop")).min_size([120.0, 30.0].into())).clicked() {
                        self.search.as_ref().unwrap().cancel();
                    }
                } else if crate::theme::primary_button(ui, true, t("Suchen", "Search")).clicked() {
                    now = true;
                }
                for (k, s) in [(Kind::All, t("Alles", "All")), (Kind::Files, t("Dateien", "Files")), (Kind::Folders, t("Ordner", "Folders"))] {
                    soon |= ui.selectable_value(&mut self.kind, k, s).changed();
                }
                soon |= self.filters(ui);
                let r = ui.add_sized([110.0, 28.0], egui::TextEdit::singleline(&mut self.types).hint_text(t("Endung: c;h", "Type: c;h")).vertical_align(Align::Center).margin(egui::Margin::symmetric(8, 4)));
                soon |= r.changed();
                now |= entered(ui, &r);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.menu(ui, &mut now);
                });
            });
            row(ui, |ui| {
                ui.add_space(78.0);
                let mut sub = !self.flat;
                soon |= ui.checkbox(&mut sub, t("Unterordner", "Subfolders")).changed();
                self.flat = !sub;
                soon |= ui.checkbox(&mut self.set.in_zip, t("Namen in ZIP-Archiven", "Names in ZIP archives")).changed();
                soon |= ui.checkbox(&mut self.set.hide_hidden, t("Ohne versteckte", "Without hidden")).changed();
                soon |= ui.checkbox(&mut self.set.skip_noise, t("Ohne .git, target …", "Without .git, target …")).on_hover_text(".git, node_modules, target, __pycache__, .venv, .vs, .gradle, .pio, $Recycle.Bin").changed();
                let any = self.flat || self.kind != Kind::All || [&self.size, &self.date, &self.group, &self.types].iter().any(|s| !s.is_empty());
                if any && ui.button(t("Filter löschen", "Clear filters")).clicked() {
                    self.flat = false;
                    self.kind = Kind::All;
                    [&mut self.size, &mut self.date, &mut self.group, &mut self.types].into_iter().for_each(|s| s.clear());
                    soon = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.history(ui, &mut now));
            });
            if let Some(e) = &self.error {
                ui.label(RichText::new(e).color(RED));
            }
            // While typing only names are searched live; contents wait for Enter.
            if soon {
                self.typed = Some(Instant::now());
            }
            if now {
                self.typed = None;
                self.start_search(ctx);
                self.remember();
            }
        });
        if let Some(at) = self.typed {
            let wait = Duration::from_millis(120);
            if at.elapsed() >= wait && self.loading.is_none() {
                self.start_search(ctx);
            } else {
                ctx.request_repaint_after(wait);
            }
        }
    }

    /// Drop-downs for kind, date and size, like the search tools of Explorer.
    fn filters(&mut self, ui: &mut egui::Ui) -> bool {
        let en = t("d", "e") == "e";
        let mut changed = false;
        let mut drop = |ui: &mut egui::Ui, title: &str, value: &mut String, list: &[(&str, &str)], hint: Option<&str>| {
            let text = match list.iter().find(|l| l.0 == value) {
                _ if value.is_empty() => RichText::new(format!("{title} ⏷")),
                Some(l) => RichText::new(format!("{} ⏷", l.1)).color(ACCENT),
                None => RichText::new(format!("{value} ⏷")).color(ACCENT),
            };
            ui.menu_button(text, |ui| {
                if ui.selectable_label(value.is_empty(), t("Beliebig", "Any")).clicked() {
                    value.clear();
                    changed = true;
                    ui.close_menu();
                }
                for (word, label) in list {
                    if ui.selectable_label(value == word, *label).clicked() {
                        *value = word.to_string();
                        changed = true;
                        ui.close_menu();
                    }
                }
                if let Some(h) = hint {
                    ui.separator();
                    ui.label(RichText::new(t("Eigener Bereich:", "Own range:")).color(MUTED));
                    let r = ui.add(egui::TextEdit::singleline(value).hint_text(h).desired_width(190.0));
                    changed |= r.changed();
                    if entered(ui, &r) {
                        ui.close_menu();
                    }
                }
            });
        };
        let groups: Vec<_> = expr::GROUPS.iter().map(|g| (g.1[0], if en { g.3 } else { g.2 })).collect();
        let dates: Vec<_> = expr::DATES.iter().map(|g| (g.0[0], if en { g.2 } else { g.1 })).collect();
        let sizes: Vec<_> = expr::SIZES.iter().map(|g| (g.0[0], if en { g.3 } else { g.2 })).collect();
        drop(ui, t("Art", "Kind"), &mut self.group, &groups, None);
        drop(ui, t("Geändert", "Modified"), &mut self.date, &dates, Some("1.6.2026..30.6.2026"));
        drop(ui, t("Größe", "Size"), &mut self.size, &sizes, Some("10MB..50MB"));
        changed
    }

    /// Current search as it goes into the history.
    fn current(&self) -> Saved {
        let q = Query { scope: vec![], ..self.query.clone() };
        let mut parts: Vec<String> = [&q.name, &q.group, &q.date, &q.size, &q.types].iter().filter(|s| !s.trim().is_empty()).map(|s| s.trim().to_string()).collect();
        if !q.content.is_empty() {
            parts.push(format!("\"{}\"", q.content));
        }
        Saved { title: parts.join(" · "), roots: self.set.roots.clone(), query: q }
    }

    fn remember(&mut self) {
        if self.query.is_empty() || self.error.is_some() || self.shot.is_some() {
            return;
        }
        let c = self.current();
        self.set.recent.retain(|r| *r != c);
        self.set.recent.insert(0, c);
        self.set.recent.truncate(15);
        self.save_settings();
    }

    fn recall(&mut self, s: Saved) {
        let q = s.query;
        self.set.roots = s.roots;
        (self.name, self.content, self.types, self.size, self.date, self.group) = (q.name, q.content, q.types, q.size, q.date, q.group);
        (self.kind, self.flat) = (q.kind, q.flat);
        let o = &mut self.set;
        (o.name_regex, o.name_case, o.full_path, o.content_regex, o.content_case, o.binary) = (q.name_regex, q.name_case, q.full_path, q.content_regex, q.content_case, q.binary);
        (o.skip_noise, o.hide_hidden, o.in_zip, o.no_docs) = (q.skip_noise, q.hide_hidden, q.in_zip, q.no_docs);
    }

    fn history(&mut self, ui: &mut egui::Ui, now: &mut bool) {
        let mut pick = None;
        ui.menu_button(t("Verlauf", "History"), |ui| {
            ui.set_max_width(420.0);
            let line = |ui: &mut egui::Ui, s: &Saved| ui.add(egui::Button::new(&s.title).frame(false).truncate()).on_hover_text(&s.roots).clicked();
            if ui.add_enabled(!self.query.is_empty(), egui::Button::new(t("Diese Suche speichern", "Save this search"))).clicked() {
                let c = self.current();
                if !self.set.stored.contains(&c) {
                    self.set.stored.push(c);
                    self.save_settings();
                }
            }
            if !self.set.stored.is_empty() {
                ui.separator();
                ui.label(RichText::new(t("Gespeichert", "Saved")).color(MUTED));
                let mut gone = None;
                for (i, s) in self.set.stored.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.small_button("✕").on_hover_text(t("Entfernen", "Remove")).clicked() {
                            gone = Some(i);
                        }
                        if line(ui, s) {
                            pick = Some(s.clone());
                        }
                    });
                }
                if let Some(i) = gone {
                    self.set.stored.remove(i);
                    self.save_settings();
                }
            }
            if !self.set.recent.is_empty() {
                ui.separator();
                ui.label(RichText::new(t("Letzte Suchen", "Recent searches")).color(MUTED));
                for s in &self.set.recent {
                    if line(ui, s) {
                        pick = Some(s.clone());
                    }
                }
                if ui.button(t("Verlauf löschen", "Clear history")).clicked() {
                    self.set.recent.clear();
                    self.save_settings();
                }
            }
            if pick.is_some() {
                ui.close_menu();
            }
        });
        if let Some(s) = pick {
            self.recall(s);
            *now = true;
        }
    }

    fn help(&mut self, ctx: &egui::Context) {
        let rows = [
            ("rechnung 2026", "invoice 2026", "beide Wörter im Namen", "both words in the name"),
            ("\"rechnung 2026\"", "\"invoice 2026\"", "genau dieser Text", "exactly this text"),
            ("*.hex;*.bin", "*.hex;*.bin", "Platzhalter, eines von beiden", "wildcards, one of them"),
            ("usb ODER kabel", "usb OR cable", "eines der Wörter", "one of the words"),
            ("bericht NICHT alt   bericht -alt", "report NOT old   report -old", "ohne dieses Wort", "without this word"),
            ("größe:>10MB   größe:1MB..5MB   größe:leer", "size:>10MB   size:1MB..5MB   size:empty", "Dateigröße", "file size"),
            ("datum:heute   datum:7d   datum:2026-12", "date:today   date:7d   date:2026-12", "zuletzt geändert", "last modified"),
            ("datum:>1.6.2026   erstellt:2025", "date:>2026-06-01   created:2025", "ab einem Tag, Erstelldatum", "after a day, date of creation"),
            ("art:bild   art:dokument   art:musik", "kind:picture   kind:document   kind:music", "Art der Datei", "kind of file"),
            ("endung:c,h", "ext:c,h", "Dateiendung", "file extension"),
            ("ordner:projekte", "folder:projects", "Teil des Ordnerpfads", "part of the folder path"),
            ("inhalt:\"void main\"", "content:\"void main\"", "Text in der Datei (mit Enter)", "text inside the file (with Enter)"),
            ("ist:versteckt", "is:hidden", "versteckte Dateien", "hidden files"),
        ];
        let mut open = self.help;
        egui::Window::new(t("Suchbegriffe", "Search terms")).open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 40.0]).show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height((ctx.screen_rect().height() - 160.0).max(120.0)).show(ui, |ui| {
                egui::Grid::new("help").num_columns(2).spacing([24.0, 7.0]).show(ui, |ui| {
                    for (a, b, c, d) in rows {
                        ui.label(RichText::new(t(a, b)).monospace().color(ACCENT));
                        ui.label(t(c, d));
                        ui.end_row();
                    }
                });
                ui.add_space(6.0);
                ui.label(RichText::new(t("Alles lässt sich kombinieren, auch mit Klammern. Deutsche und englische Wörter gelten immer.", "Everything can be combined, also with brackets. German and English words always work.")).color(MUTED));
            });
        });
        self.help = open;
    }

    fn menu(&mut self, ui: &mut egui::Ui, now: &mut bool) {
        ui.menu_button(t("Menü", "Menu"), |ui| {
            if ui.button(t("Neu einlesen (F5)", "Read again (F5)")).clicked() {
                self.index = None;
                *now = true;
                ui.close_menu();
            }
            if ui.add_enabled(!self.hits.is_empty(), egui::Button::new(t("Liste speichern …", "Save list …"))).clicked() {
                self.export();
                ui.close_menu();
            }
            ui.separator();
            if ui.checkbox(&mut self.set.english, "English").changed() {
                self.set.apply();
                self.save_settings();
            }
            if ui.checkbox(&mut self.set.check_updates, t("Beim Start nach Updates suchen", "Check for updates at start")).changed() {
                self.save_settings();
            }
            if ui.button(t("Jetzt nach Updates suchen", "Check for updates now")).clicked() {
                self.check_update(ui.ctx(), true);
                ui.close_menu();
            }
            ui.separator();
            ui.label(RichText::new(format!("FindCraft {}", update::current())).color(MUTED));
        });
    }

    fn export(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_file_name("findcraft.txt").add_filter("Text", &["txt"]).save_file() else { return };
        let Some(sh) = &self.hits_index else { return };
        let ix = sh.index.read().unwrap();
        // With a BOM, so that every Windows program recognises the umlauts.
        let mut s = String::from("\u{feff}");
        for h in (0..self.rows()).filter_map(|r| self.hit(r)) {
            let path = ix.path(&ix.entries[h.entry as usize]);
            if h.lines.is_empty() {
                s += &format!("{path}\r\n");
            }
            for l in &h.lines {
                s += &format!("{path}:{}: {}\r\n", l.number, l.text);
            }
        }
        drop(ix);
        if let Err(e) = std::fs::write(&p, s) {
            self.error = Some(e.to_string());
        }
    }

    fn status(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status").frame(egui::Frame::new().fill(crate::theme::PANEL).inner_margin(egui::Margin::symmetric(12, 6))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let busy = self.searching() && self.quiet.is_none();
                if busy {
                    ui.spinner();
                }
                if !self.query.is_empty() {
                    let part = if self.picked.is_empty() { String::new() } else { format!("{} {} ", num(self.rows() as u64), t("von", "of")) };
                    ui.label(RichText::new(format!("{part}{} {}", num(self.hits.len() as u64), t("Treffer", "hits"))).strong().color(ACCENT));
                }
                if let Some(s) = &self.search {
                    let st = &s.stats;
                    if !busy {
                        ui.label(RichText::new(format!("{:.2} s", st.millis.load(Relaxed) as f64 / 1000.0)).color(MUTED));
                    }
                    if self.reads {
                        ui.label(RichText::new(format!("{} {} · {}", num(st.files_read.load(Relaxed)), t("Dateien gelesen", "files read"), shell::size(st.bytes_read.load(Relaxed)))).color(MUTED));
                        let mut why = vec![];
                        for (n, s) in [(&st.binary, t("Binärdateien", "binary files")), (&st.unreadable, t("nicht lesbar", "unreadable")), (&st.cloud, t("nur in der Cloud", "only in the cloud"))] {
                            if n.load(Relaxed) > 0 {
                                why.push(format!("{} {s}", num(n.load(Relaxed))));
                            }
                        }
                        if !why.is_empty() {
                            ui.label(RichText::new(format!("{} {}", t("übersprungen:", "skipped:"), why.join(", "))).color(MUTED));
                        }
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let Some(i) = &self.index else {
                        return;
                    };
                    let n = i.index.read().unwrap().entries.len() as u64;
                    let state = if !i.is_done() {
                        t("wird eingelesen …", "reading …")
                    } else if self.next.is_some() {
                        t("im Index, wird aufgefrischt …", "indexed, refreshing …")
                    } else {
                        t("im Index", "indexed")
                    };
                    let r = ui.label(RichText::new(format!("{} {state}", num(n))).color(MUTED));
                    let d = i.denied.load(Relaxed);
                    if d > 0 {
                        r.on_hover_text(format!("{} {}", num(d), t("Ordner ohne Zugriffsrecht", "folders without permission")));
                    }
                    if !i.is_done() || self.next.is_some() {
                        ctx.request_repaint_after(Duration::from_millis(150));
                    }
                });
            });
        });
    }

    /// Side bar: file types by frequency; a click filters, Ctrl+click adds.
    fn types_bar(&mut self, ctx: &egui::Context) {
        if self.hits.is_empty() || self.facets.is_empty() {
            return;
        }
        let mut click = None;
        egui::SidePanel::left("types").resizable(true).default_width(170.0).width_range(120.0..=320.0).frame(egui::Frame::new().fill(crate::theme::PANEL).inner_margin(10)).show(ctx, |ui| {
            ui.label(RichText::new(t("Dateitypen", "File types")).color(MUTED)).on_hover_text(t("Klick filtert, Strg+Klick wählt mehrere", "Click filters, Ctrl+click picks several"));
            let total = self.hits.len() as u64;
            let mut line = |ui: &mut egui::Ui, on: bool, name: &str, n: u64, key: Option<&str>| {
                let (rect, r) = ui.allocate_exact_size([ui.available_width(), 24.0].into(), egui::Sense::click());
                let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                if on || r.hovered() {
                    p.rect_filled(rect, 6.0, if on { ACCENT.gamma_multiply(0.30) } else { CARD });
                }
                let mut bar = rect.shrink2([6.0, 0.0].into());
                bar.min.y = bar.max.y - 3.0;
                bar.set_width((bar.width() * n as f32 / total as f32).max(2.0));
                p.rect_filled(bar, 1.0, ACCENT.gamma_multiply(0.6));
                let c = rect.center().y - 1.0;
                let end = p.text([rect.right() - 6.0, c].into(), egui::Align2::RIGHT_CENTER, num(n), FontId::proportional(13.0), MUTED);
                let left = egui::Rect::from_min_max(rect.min, [end.left() - 6.0, rect.max.y].into());
                p.with_clip_rect(left.intersect(ui.clip_rect())).text([rect.left() + 6.0, c].into(), egui::Align2::LEFT_CENTER, name, FontId::proportional(14.0), Color32::from_gray(225));
                r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, format!("{name} {n}")));
                if r.clicked() {
                    click = Some(key.map(str::to_string));
                }
            };
            line(ui, self.picked.is_empty(), t("Alle Typen", "All types"), total, None);
            egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 24.0, self.facets.len(), |ui, range| {
                for (k, n) in &self.facets[range] {
                    let name = match k.as_str() {
                        "/" => t("Ordner", "Folders").to_string(),
                        "" => t("ohne Endung", "no extension").to_string(),
                        k => format!(".{k}"),
                    };
                    line(ui, self.picked.contains(k), &name, *n, Some(k));
                }
            });
        });
        if let Some(c) = click {
            let several = ctx.input(|i| i.modifiers.command);
            match c {
                None => self.picked.clear(),
                Some(k) if several => match self.picked.iter().position(|p| *p == k) {
                    Some(i) => {
                        self.picked.remove(i);
                    }
                    None => self.picked.push(k),
                },
                Some(k) => self.picked = if self.picked == [k.clone()] { vec![] } else { vec![k] },
            }
            self.selected = None;
            self.refresh_types();
        }
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        if self.hits.is_empty() {
            ui.centered_and_justified(|ui| {
                let s = if self.query.is_empty() {
                    t("Oben einen Namen eintippen, z. B. *.hex – oder einen Text im Feld Inhalt und Enter drücken.", "Type a name above, e.g. *.hex – or a text in the Content field and press Enter.")
                } else if self.searching() {
                    t("Suche läuft …", "Searching …")
                } else {
                    t("Nichts gefunden.", "Nothing found.")
                };
                ui.label(RichText::new(s).color(MUTED));
            });
            return;
        }
        let Some(sh) = self.hits_index.clone() else { return };
        let ix = sh.index.read().unwrap();
        let with_content = self.reads || self.query.in_zip;
        let w = ui.available_width();
        let mut tb = TableBuilder::new(ui)
            .striped(true)
            .sense(egui::Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .auto_shrink(false)
            .column(Column::initial(w * 0.30).range(80.0..=(w - 520.0).max(120.0)).clip(true).resizable(true))
            .column(Column::exact(64.0).clip(true))
            .column(Column::remainder().at_least(60.0).clip(true));
        if with_content {
            tb = tb.column(Column::exact(80.0));
        }
        tb = tb.column(Column::exact(85.0)).column(Column::exact(130.0));
        if std::mem::take(&mut self.scroll) {
            if let Some(r) = self.selected {
                tb = tb.scroll_to_row(r, None);
            }
        }
        let mut cols = vec![(Col::Name, t("Name", "Name")), (Col::Type, t("Typ", "Type")), (Col::Folder, t("Ordner", "Folder"))];
        if with_content {
            cols.push((Col::Matches, t("Stellen", "Matches")));
        }
        cols.extend([(Col::Size, t("Größe", "Size")), (Col::Date, t("Geändert", "Modified"))]);
        let mut sort = self.sort;
        let mut act: Option<(usize, u8)> = None;
        let mut select = None;
        tb.header(26.0, |mut h| {
            for (c, s) in cols {
                h.col(|ui| {
                    let arrow = match sort {
                        Some((x, d)) if x == c => if d { " ⏷" } else { " ⏶" },
                        _ => "",
                    };
                    if ui.add(egui::Button::new(RichText::new(format!("{s}{arrow}")).color(MUTED)).frame(false)).clicked() {
                        sort = Some((c, matches!(sort, Some((x, false)) if x == c)));
                    }
                });
            }
        })
        .body(|body| {
            body.rows(24.0, self.rows(), |mut row| {
                let r = row.index();
                let Some(hit) = self.hit(r) else { return };
                let Some(e) = ix.entries.get(hit.entry as usize) else { return };
                row.set_selected(self.selected == Some(r));
                row.col(|ui| {
                    let icon = if e.is_dir() { "🗀" } else { "🗋" };
                    ui.add(egui::Label::new(RichText::new(icon).color(if e.is_dir() { MARK } else { MUTED })).selectable(false));
                    let name = ix.name(e);
                    let spans: Vec<_> = spans(&self.mark, name);
                    ui.add(egui::Label::new(marked(name, &spans, FontId::proportional(14.0), Color32::from_gray(230))).truncate().selectable(false));
                });
                row.col(|ui| {
                    if !e.is_dir() {
                        ui.add(egui::Label::new(RichText::new(index::extension(ix.name(e)).to_lowercase()).color(ACCENT)).truncate().selectable(false));
                    }
                });
                row.col(|ui| {
                    ui.add(egui::Label::new(RichText::new(ix.folder(e)).color(MUTED)).truncate().selectable(false));
                });
                if with_content {
                    row.col(|ui| {
                        ui.add(egui::Label::new(num(hit.count)).selectable(false));
                    });
                }
                row.col(|ui| {
                    if !e.is_dir() {
                        ui.add(egui::Label::new(shell::size(e.size)).selectable(false));
                    }
                });
                row.col(|ui| {
                    ui.add(egui::Label::new(RichText::new(shell::date(e.mtime)).color(MUTED)).selectable(false));
                });
                let resp = row.response();
                if resp.clicked() || resp.secondary_clicked() {
                    select = Some(r);
                }
                if resp.double_clicked() {
                    act = Some((r, 0));
                }
                resp.context_menu(|ui| {
                    for (i, s) in [t("Öffnen", "Open"), t("Im Explorer zeigen", "Show in Explorer"), t("Pfad kopieren", "Copy path"), t("Alle Pfade kopieren", "Copy all paths")].into_iter().enumerate() {
                        if ui.button(s).clicked() {
                            act = Some((r, i as u8));
                            ui.close_menu();
                        }
                    }
                });
            });
        });
        drop(ix);
        if sort != self.sort {
            self.sort = sort;
            self.sort_now();
            self.selected = None;
        } else if select.is_some() {
            self.selected = select;
        }
        if let Some((r, a)) = act {
            self.act(ui.ctx(), r, a);
        }
    }

    fn act(&mut self, ctx: &egui::Context, row: usize, what: u8) {
        let Some(p) = self.path(row) else { return };
        if what < 2 {
            self.remember();
        }
        match what {
            0 => {
                if !shell::open(&p) {
                    // No program for this type: at least show where it is.
                    shell::reveal(&p);
                }
            }
            1 => shell::reveal(&p),
            2 => ctx.copy_text(p),
            _ => ctx.copy_text((0..self.rows()).filter_map(|r| self.path(r)).collect::<Vec<_>>().join("\r\n")),
        }
    }

    fn preview(&mut self, ctx: &egui::Context) {
        let Some(row) = self.selected.filter(|&r| r < self.rows()) else { return };
        let Some(path) = self.path(row) else { return };
        let Some(hit) = self.hit(row).cloned() else { return };
        let is_hit = !hit.lines.is_empty();
        if !is_hit && self.preview_of != path {
            let cloud_or_dir = self.hits_index.as_ref().is_none_or(|s| s.index.read().unwrap().entries[hit.entry as usize].flags != 0);
            self.preview = if cloud_or_dir { vec![] } else { head(&path) };
            self.preview_of = path.clone();
        }
        let mut act = None;
        let h = ctx.screen_rect().height();
        egui::TopBottomPanel::bottom("preview").resizable(true).default_height(h * 0.28).height_range(90.0..=(h * 0.5).max(91.0)).frame(egui::Frame::new().fill(CARD).stroke(egui::Stroke::new(1.0_f32, BORDER)).inner_margin(10)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for (i, s) in [(2, t("Pfad kopieren", "Copy path")), (1, t("Im Explorer zeigen", "Show in Explorer")), (0, t("Öffnen", "Open"))] {
                        if ui.button(s).clicked() {
                            act = Some(i);
                        }
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(RichText::new(&path).strong()).truncate()));
                });
            });
            let lines = if is_hit { &hit.lines } else { &self.preview };
            if lines.is_empty() {
                ui.label(RichText::new(t("Keine Textvorschau.", "No text preview.")).color(MUTED));
            }
            let font = FontId::monospace(13.0);
            egui::ScrollArea::both().id_salt(&path).auto_shrink(false).show_rows(ui, 17.0, lines.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for l in &lines[range] {
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(format!("{:>6}", l.number)).font(font.clone()).color(MUTED)).selectable(false));
                        ui.add(egui::Label::new(marked(&l.text, &l.spans, font.clone(), Color32::from_gray(215))).extend());
                    });
                }
            });
            if is_hit && hit.count > lines.len() as u64 {
                ui.label(RichText::new(t("Es gibt weitere Fundstellen.", "There are more matches.")).color(MUTED));
            }
        });
        if let Some(a) = act {
            self.act(ctx, row, a);
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let typing = ctx.wants_keyboard_input();
        let (up, down, enter, f5, esc) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Enter), i.key_pressed(Key::F5), i.key_pressed(Key::Escape)));
        if ctx.input(|i| i.key_pressed(Key::F1)) {
            self.help = !self.help;
        }
        if f5 {
            self.typed = None;
            self.index = None;
            self.start_search(ctx);
        }
        if esc {
            if let Some(s) = &self.search {
                s.cancel();
            }
        }
        if self.rows() > 0 && (up || down) {
            let last = self.rows() - 1;
            self.selected = Some(match self.selected {
                None => 0,
                Some(r) if down => (r + 1).min(last),
                Some(r) => r.saturating_sub(1),
            });
            self.scroll = true;
        }
        if enter && !typing {
            if let Some(r) = self.selected {
                self.act(ctx, r, 0);
            }
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()));
        if let Some(p) = dropped {
            let d = if p.is_dir() { Some(p.as_path()) } else { p.parent() };
            if let Some(d) = d {
                self.set.roots = d.to_string_lossy().into_owned();
                self.start_search(ctx);
            }
        }
    }

    /// Documentation pictures: select the first hit, wait a moment, save, quit.
    fn take_shot(&mut self, ctx: &egui::Context) {
        let Some(file) = self.shot.clone() else { return };
        ctx.request_repaint_after(Duration::from_millis(50));
        let ready = self.typed.is_none() && self.loading.is_none() && !self.searching() && self.index.as_ref().is_some_and(|i| i.is_done()) && self.next.is_none();
        if ready && self.shot_at.is_none() {
            self.sort = Some((Col::Type, false));
            self.sort_now();
            self.selected = (!self.hits.is_empty()).then_some(0);
            self.shot_at = Some(Instant::now());
            return;
        }
        if self.shot_at.is_some_and(|a| a.elapsed() > Duration::from_millis(600)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let img = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(img) = img {
            let _ = image::save_buffer(&file, img.as_raw(), img.width() as u32, img.height() as u32, image::ColorType::Rgba8);
            self.shot = None;
            // Nothing of the demo is kept.
            self.set = self.saved.clone();
            std::process::exit(0);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Ok(h) = frame.window_handle() {
            if let RawWindowHandle::Win32(w) = h.as_raw() {
                self.guard.check(w.hwnd.get());
            }
        }
        // Content scales in proportion to the window.
        let size = ctx.screen_rect().size() * ctx.zoom_factor();
        let z = (fit::zoom_for([size.x, size.y]) * 20.0).round() / 20.0;
        if (z - ctx.zoom_factor()).abs() > 0.01 {
            ctx.set_zoom_factor(z);
        }
        self.poll(ctx);
        self.keys(ctx);
        self.update_bar(ctx);
        self.help(ctx);
        self.top(ctx);
        self.status(ctx);
        self.preview(ctx);
        self.types_bar(ctx);
        egui::CentralPanel::default().show(ctx, |ui| self.table(ui));
        self.take_shot(ctx);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.save_settings();
    }
}

/// Key of the file type: extension in lower case, "" = none, "/" = folder.
fn type_of(ix: &index::Index, e: &index::Entry) -> String {
    if e.is_dir() { "/".into() } else { index::extension(ix.name(e)).to_lowercase() }
}

fn row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout([ui.available_width(), 30.0].into(), Layout::left_to_right(Align::Center), add);
}

fn field(ui: &mut egui::Ui, text: &mut String, hint: &str) -> egui::Response {
    ui.add_sized([ui.available_width(), 30.0], egui::TextEdit::singleline(text).hint_text(hint).vertical_align(Align::Center).margin(egui::Margin::symmetric(10, 4)))
}

fn entered(ui: &egui::Ui, r: &egui::Response) -> bool {
    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

fn toggle(ui: &mut egui::Ui, on: &mut bool, text: &str, hint: &str) -> bool {
    let r = ui.add(egui::Button::new(text).selected(*on).min_size([40.0, 30.0].into())).on_hover_text(hint);
    if r.clicked() {
        *on = !*on;
    }
    r.clicked()
}

/// Matches of all patterns in a name, in order and without overlaps.
fn spans(marks: &[regex::Regex], name: &str) -> Vec<(usize, usize)> {
    let mut v: Vec<_> = marks.iter().flat_map(|m| m.find_iter(name).take(20)).map(|m| (m.start(), m.end())).filter(|s| s.1 > s.0 && s.1 - s.0 < name.len()).collect();
    v.sort_unstable();
    let mut end = 0;
    v.retain(|s| s.0 >= end && {
        end = s.1;
        true
    });
    v
}

/// Text with highlighted matches.
fn marked(text: &str, spans: &[(usize, usize)], font: FontId, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let plain = TextFormat { font_id: font.clone(), color, ..Default::default() };
    let hit = TextFormat { font_id: font, color: MARK, background: MARK.gamma_multiply(0.16), ..Default::default() };
    let mut at = 0;
    for &(a, b) in spans {
        job.append(&text[at..a], 0.0, plain.clone());
        job.append(&text[a..b], 0.0, hit.clone());
        at = b;
    }
    job.append(&text[at..], 0.0, plain);
    job
}

/// 1234567 → "1.234.567" (or with commas in English)
fn num(n: u64) -> String {
    let s = n.to_string();
    let sep = if t("d", "e") == "d" { '.' } else { ',' };
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            o.push(sep);
        }
        o.push(c);
    }
    o
}

/// Beginning of a text file (empty for binary files).
fn head(path: &str) -> Vec<Line> {
    let mut b = Vec::new();
    let Ok(f) = std::fs::File::open(path) else { return vec![] };
    if f.take(64 << 10).read_to_end(&mut b).is_err() || b.contains(&0) {
        return vec![];
    }
    String::from_utf8_lossy(&b)
        .lines()
        .take(500)
        .enumerate()
        .map(|(i, l)| Line { number: i as u64 + 1, text: l.chars().take(400).map(|c| if c == '\t' { ' ' } else { c }).collect(), spans: vec![] })
        .collect()
}
