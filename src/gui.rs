//! The window: search fields on top, hits in a table, preview below.
use findcraft::index::{self, Shared};
use findcraft::query::{Kind, Query};
use findcraft::search::{self, Hit, Line, Search};
use crate::settings::{t, Saved, Settings};
use findcraft::expr;
use crate::palette::{self, Mode};
use crate::theme::{accent, border, card, mark, muted, red, H};
use crate::sort::{self, Col, Sorted};
use crate::{fit, shell, update};
use eframe::egui::{self, text::LayoutJob, Align, Color32, FontId, Key, Layout, RichText, TextFormat};
use egui_extras::{Column, TableBuilder};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::collections::HashSet;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

mod arctic;

/// Below this age (seconds) an index counts as fresh.
const FRESH: u64 = 60;

#[derive(Default, Clone)]
pub struct Start {
    pub folder: Option<String>,
    pub name: Option<String>,
    pub content: Option<String>,
    pub shot: Option<std::path::PathBuf>,
    pub help: bool,
    pub filters: bool,
    pub mode: Option<String>,
    pub colors: Option<String>,
}

enum Upd {
    None,
    Checking(Receiver<Result<update::Check, String>>, bool),
    Offer(String, String, Option<update::Asset>),
    Loading(Receiver<Result<std::path::PathBuf, String>>, Arc<AtomicU64>, u64),
    Note(String),
}

/// Gives large data back to the system without holding up the window.
fn discard<T: Send + 'static>(v: T) {
    std::thread::spawn(move || drop(v));
}

struct App {
    ctx: egui::Context,
    set: Settings,
    saved: Settings,
    name: String,
    content: String,
    kind: Kind,
    types: String,
    size: String,
    date: String,
    group: String,
    exclude: String,
    /// Width of the widest group of buttons right of the search fields.
    right: f32,
    /// Current width of the name column.
    name_width: f32,
    flat: bool,
    help: bool,
    /// Arctic theme: the filter panel is open, and where its button is.
    filter_open: bool,
    filter_at: egui::Rect,
    /// Search given on the command line: also reads contents at once.
    given: bool,
    /// The running query reads contents (also through `inhalt:…`).
    reads: bool,
    /// Frequency of each file type among the hits, most frequent first.
    facets: Vec<(String, u64)>,
    /// Types picked in the side bar; empty = all.
    picked: Vec<String>,
    /// Rows of the table: positions in `hits`, which itself is never reordered.
    view: Vec<u32>,
    drives: Vec<String>,

    /// Index in use, and a newer one that is being built to replace it.
    index: Option<Arc<Shared>>,
    next: Option<Arc<Shared>>,
    loading: Option<Receiver<(Option<Shared>, Vec<String>)>>,
    /// Folders being checked for the next search; a sleeping disk or a lost network drive takes long.
    roots: Option<(String, Receiver<Result<Vec<String>, String>>)>,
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
    /// Chosen columns, the most important first; true = descending. Empty = default order.
    sort: Vec<(Col, bool)>,
    sort_time: Duration,
    dirty: bool,
    /// Sort that runs beside the window, and whether it is for `quiet`.
    sorting: Option<(Receiver<Sorted>, Instant, bool)>,
    last_sort: Instant,

    /// Row with the keyboard cursor, all marked rows, and the start of a Shift selection.
    selected: Option<usize>,
    marked: HashSet<usize>,
    anchor: usize,
    /// Last checked regular expressions of the two fields with their error.
    checked: [(String, Option<String>); 2],
    scroll: bool,
    preview_of: String,
    preview: Vec<Line>,
    reading: Option<Receiver<Vec<Line>>>,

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
        viewport: egui::ViewportBuilder::default().with_inner_size(size).with_position(pos).with_min_inner_size([420.0, 320.0]).with_drag_and_drop(true).with_icon(icon).with_active(start.shot.is_none()), // a picture must not take the keyboard
        ..Default::default()
    };
    eframe::run_native("FindCraft", opts, Box::new(move |cc| Ok(Box::new(App::new(&cc.egui_ctx, start)))))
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

/// The right edge of the folder column. Dragging returns the new width; a double-click fits the
/// longest visible path, and once it fits, goes back to 0 = automatic.
fn folder_edge(ui: &mut egui::Ui, left: f32, width: f32, y: egui::Rangef, widest: f32) -> Option<f32> {
    let x = left + width + ui.spacing().item_spacing.x * 0.5;
    let grab = egui::Rect::from_x_y_ranges(x - 5.0..=x + 5.0, y);
    let resp = ui.interact(grab, egui::Id::new("folder_edge"), egui::Sense::click_and_drag());
    let color = if resp.dragged() || resp.hovered() { accent() } else { border() };
    ui.painter().vline(x, y, egui::Stroke::new(1.0_f32, color));
    if resp.dragged() || resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
    }
    let fit = (widest + 6.0).max(60.0);
    let new = if resp.double_clicked() {
        Some(if (width - fit).abs() < 2.0 { 0.0 } else { fit })
    } else if resp.dragged() {
        // Only what the mouse moved, so the column does not jump when the drag starts.
        Some((width + resp.drag_delta().x).max(60.0))
    } else {
        None
    };
    resp.on_hover_text(t("Ziehen ändert die Breite. Doppelklick zeigt die ganzen Pfade, nochmal stellt automatisch ein.", "Drag to change the width. Double-click shows whole paths, again goes back to automatic."));
    new
}

/// The panel below the results. egui takes the height of the content as the new height of the
/// panel; the content gets a fixed frame instead, so only dragging changes the height.
fn preview_panel(ctx: &egui::Context, start: f32, h: f32, add: impl FnOnce(&mut egui::Ui)) -> egui::Rect {
    let look = egui::Frame::new().fill(card()).stroke(egui::Stroke::new(1.0_f32, border())).inner_margin(10);
    egui::TopBottomPanel::bottom("preview").resizable(true).default_height(start).height_range(50.0..=(h * 0.6).max(51.0)).frame(look).show(ctx, |ui| {
        let frame = ui.available_rect_before_wrap();
        ui.allocate_rect(frame, egui::Sense::hover());
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(frame));
        inner.shrink_clip_rect(frame);
        add(&mut inner);
    }).response.rect
}

impl App {
    fn new(ctx: &egui::Context, start: Start) -> Self {
        fonts(ctx);
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let mut set = Settings::load();
        let saved = set.clone();
        if start.shot.is_some() {
            set = Settings::default(); // pictures do not depend on own settings
            if let Some(mode) = &start.mode {
                set.mode = mode.clone();
            }
            if let Some(colors) = &start.colors {
                set.colors = colors.clone();
            }
        }
        crate::theme::choose(ctx, Mode::from_id(&set.mode), &set.colors);
        set.apply();
        if let Some(f) = &start.folder {
            set.roots = f.trim_matches('"').to_string();
        }
        let (tx, rx) = channel();
        let c = ctx.clone();
        let text = set.roots.clone();
        std::thread::spawn(move || {
            let _ = tx.send((index::load(&index::cache_file()).ok(), index::parse_roots(&text).unwrap_or_default()));
            c.request_repaint();
        });
        let go = start.name.is_some() || start.content.is_some();
        let mut a = App {
            ctx: ctx.clone(),
            name: start.name.unwrap_or_default(),
            content: start.content.unwrap_or_default(),
            kind: Kind::All,
            types: String::new(),
            size: String::new(),
            date: String::new(),
            group: String::new(),
            exclude: String::new(),
            right: 0.0,
            name_width: 0.0,
            flat: false,
            help: start.help,
            filter_open: start.filters,
            filter_at: egui::Rect::ZERO,
            given: go,
            reads: false,
            facets: vec![],
            picked: vec![],
            view: vec![],
            drives: shell::drives(),
            index: None,
            next: None,
            loading: Some(rx),
            roots: None,
            unsaved: false,
            search: None,
            hits_index: None,
            hits: vec![],
            quiet: None,
            query: Query::default(),
            mark: vec![],
            typed: go.then(Instant::now),
            error: None,
            sort: vec![],
            sort_time: Duration::ZERO,
            dirty: false,
            sorting: None,
            last_sort: Instant::now(),
            selected: None,
            marked: HashSet::new(),
            anchor: 0,
            checked: Default::default(),
            scroll: false,
            preview_of: String::new(),
            preview: vec![],
            reading: None,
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
            name_word: self.set.name_word,
            full_path: self.set.full_path,
            content: self.content.clone(),
            content_regex: self.set.content_regex,
            content_case: self.set.content_case,
            content_word: self.set.content_word,
            binary: self.set.binary,
            kind: self.kind,
            types: self.types.clone(),
            size: self.size.clone(),
            date: self.date.clone(),
            group: self.group.clone(),
            exclude: self.exclude.clone(),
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
        discard(self.index.replace(index::scan_with(roots, shallow)));
        self.unsaved = true;
    }

    /// Checks the folders beside the window. None = not known yet, `poll` then starts the search.
    fn checked_roots(&mut self) -> Option<Result<Vec<String>, String>> {
        if self.roots.as_ref().is_none_or(|r| r.0 != self.set.roots) {
            let (tx, rx) = channel();
            let (text, ctx) = (self.set.roots.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(index::parse_roots(&text));
                ctx.request_repaint();
            });
            self.roots = Some((self.set.roots.clone(), rx));
        }
        // Nearly always there at once.
        let r = self.roots.as_ref()?.1.recv_timeout(Duration::from_millis(30));
        match r {
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            r => {
                self.roots = None;
                r.ok()
            }
        }
    }

    fn start_search(&mut self, ctx: &egui::Context) {
        let Some(checked) = self.checked_roots() else { return };
        let live = self.typed.take().is_some() && !std::mem::take(&mut self.given);
        self.error = None;
        let roots = match checked {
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
        discard(std::mem::take(&mut self.hits));
        self.sorting = None;
        self.dirty = false;
        self.facets.clear();
        self.picked.clear();
        self.view.clear();
        self.pick(None);
    }

    /// Selects exactly one row or none.
    fn pick(&mut self, row: Option<usize>) {
        self.selected = row;
        self.marked = row.into_iter().collect();
        self.anchor = row.unwrap_or(0);
    }

    /// Extends the selection from the anchor to `row`.
    fn extend(&mut self, row: usize) {
        self.selected = Some(row);
        self.marked = (self.anchor.min(row)..=self.anchor.max(row)).collect();
    }

    /// Starts a sort beside the window; `sorted` takes the result. A running one is dropped.
    fn resort(&mut self) {
        let done = !self.searching();
        let (sh, hits, fresh) = match &self.quiet {
            Some((ix, v)) if done => (ix.clone(), v, true),
            _ => match &self.hits_index {
                Some(ix) => (ix.clone(), &self.hits, false),
                None => return,
            },
        };
        let job = sort::Job {
            hits: hits.iter().map(|h| (h.entry, h.count)).collect(),
            order: self.order(),
            picked: self.picked.clone(),
            path: if fresh { self.selected.and_then(|r| self.path(r)) } else { None },
        };
        self.dirty = false;
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            findcraft::pool::calm(true);
            let _ = tx.send(sort::run(&sh, job));
            ctx.request_repaint();
        });
        self.sorting = Some((rx, Instant::now(), fresh));
    }

    /// Shows a finished sort and keeps the same hits selected.
    fn sorted(&mut self) {
        let Some((rx, start, fresh)) = &self.sorting else { return };
        let (s, time, fresh) = match rx.try_recv() {
            Ok(s) => (s, start.elapsed(), *fresh),
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => {
                self.sorting = None;
                return;
            }
        };
        self.sorting = None;
        self.sort_time = time;
        self.last_sort = Instant::now();
        self.facets = s.types;
        if fresh {
            let Some((ix, v)) = self.quiet.take() else { return };
            discard(std::mem::replace(&mut self.hits, v));
            self.hits_index = Some(ix);
            self.view = s.view;
            self.pick(s.row);
            return;
        }
        let mut view = s.view;
        if self.picked.is_empty() {
            view.extend(s.count as u32..self.hits.len() as u32); // came in meanwhile
        }
        let old = std::mem::replace(&mut self.view, view);
        if self.marked.is_empty() {
            return;
        }
        let cursor = self.selected.and_then(|r| old.get(r).copied());
        let marked: HashSet<u32> = self.marked.iter().filter_map(|&r| old.get(r).copied()).collect();
        self.selected = None;
        self.marked.clear();
        for (row, i) in self.view.iter().enumerate() {
            if marked.contains(i) {
                self.marked.insert(row);
                if cursor == Some(*i) {
                    self.selected = Some(row);
                }
            }
        }
        self.anchor = self.selected.unwrap_or(0);
    }

    /// Number of rows shown, and the hit behind a row.
    fn rows(&self) -> usize {
        self.view.len()
    }
    fn hit(&self, row: usize) -> Option<&Hit> {
        self.hits.get(*self.view.get(row)? as usize)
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
                    let (index, roots) = r.unwrap_or_default();
                    self.index = index.map(Arc::new);
                    // Prepare the index for the chosen folders, so the first search is instant.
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
        if self.roots.is_some() && self.loading.is_none() {
            self.start_search(ctx);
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
                        let from = self.hits.len() as u32;
                        self.hits.extend(h);
                        if self.picked.is_empty() {
                            self.view.extend(from..self.hits.len() as u32); // sorted in a moment
                        }
                        self.dirty = true;
                    }
                }
            }
            if done {
                // The old list stays until the new one is sorted.
                if self.quiet.is_some() && !matches!(self.sorting, Some((.., true))) {
                    self.resort();
                }
            }
        }
        self.sorted();
        if self.dirty && self.sorting.is_none() && (self.facets.is_empty() || !self.searching() || self.last_sort.elapsed() > Duration::from_millis(700).max(self.sort_time * 5)) {
            self.resort();
        }
    }

    /// The order in use: most matches first, or by name if there are no matches.
    fn order(&self) -> Vec<(Col, bool)> {
        let counts = self.reads || self.query.in_zip;
        let v: Vec<_> = self.sort.iter().copied().filter(|s| counts || s.0 != Col::Matches).collect();
        match v.is_empty() {
            false => v,
            true if counts => vec![(Col::Matches, true)],
            true => vec![(Col::Name, false)],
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
        egui::TopBottomPanel::top("update").frame(egui::Frame::new().fill(card()).inner_margin(8)).show(ctx, |ui| {
            ui.horizontal(|ui| match &self.upd {
                Upd::Offer(v, url, setup) => {
                    ui.label(RichText::new(format!("{} {v}", t("Neue Version verfügbar:", "New version available:"))).color(accent()).strong());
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
        let mut now = false;
        let mut soon = false;
        egui::TopBottomPanel::top("fields").frame(egui::Frame::new().fill(crate::theme::panel()).inner_margin(10)).show(ctx, |ui| {
            let label = |ui: &mut egui::Ui, s: &str, tip: &str| {
                ui.allocate_ui_with_layout([104.0, H].into(), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(104.0);
                    ui.add(egui::Label::new(RichText::new(s).color(crate::theme::text())).selectable(false).sense(egui::Sense::hover())).on_hover_text(tip);
                });
            };
            let mut right = 0.0;
            let bad = self.regex_errors();
            let word = t("Nur ganze Wörter (Alt+W)", "Match whole word (Alt+W)");
            let case = t("Groß-/Kleinschreibung beachten (Alt+C)", "Match case (Alt+C)");
            let regex = t("Regulären Ausdruck verwenden (Alt+R)", "Use regular expression (Alt+R)");
            let last = self.right;
            row(ui, |ui| {
                let tip = t("Text, der in den Dateien stehen soll. Leer lassen, um nur nach Namen zu suchen. Start mit Enter.", "Text that the files must contain. Leave empty to search by name only. Press Enter to start.");
                label(ui, t("Text in Dateien", "Text in files"), tip);
                let hint = if self.set.content_regex { r"(regular expression, e.g. TODO|FIXME  or  \buart_\w+\()" } else { t("(Text eingeben, z. B. TODO, dann Enter)", "(enter text, e.g. TODO, then press Enter)") };
                field(ui, &mut right, last, self, |ui, a| {
                    let o = &mut a.set;
                    let (r, hit) = search_box(ui, "content", &mut a.content, hint, tip, bad[0].as_deref(), [(&mut o.content_case, "Aa", case, Key::C), (&mut o.content_word, "ab", word, Key::W), (&mut o.content_regex, ".*", regex, Key::R)]);
                    if std::mem::take(&mut a.focus) {
                        r.request_focus();
                    }
                    now |= entered(ui, &r) || (hit && !a.content.is_empty());
                }, |ui, a| {
                    let mut docs = !a.set.no_docs;
                    toggle(ui, &mut docs, "Office/PDF", t("Text in Word-, Excel-, PowerPoint-, OpenDocument- und PDF-Dateien lesen", "Read the text of Word, Excel, PowerPoint, OpenDocument and PDF files"));
                    a.set.no_docs = !docs;
                    toggle(ui, &mut a.set.binary, t("Binär", "Binary"), t("Auch Binärdateien durchsuchen (langsamer)", "Also search binary files (slower)"));
                });
            });
            row(ui, |ui| {
                let tip = t("Teil des Namens, Platzhalter oder Suchbegriffe. Leer lassen für alle Dateien. F1 erklärt alle Möglichkeiten.", "Part of the name, wildcards or search terms. Leave empty for all files. F1 explains everything.");
                label(ui, t("Datei / Endung", "File / extension"), tip);
                let hint = if self.set.name_regex { r"(regular expression, e.g. ^fw_\d+\.(hex|bin)$)" } else { t("(eingeben: *.hex  oder  bericht  oder  *.jpg größe:>5MB)", "(enter: *.hex  or  report  or  *.jpg size:>5MB)") };
                field(ui, &mut right, last, &mut (&mut *self, &mut soon), |ui, (a, soon)| {
                    let o = &mut a.set;
                    let (r, hit) = search_box(ui, "name", &mut a.name, hint, tip, bad[1].as_deref(), [(&mut o.name_case, "Aa", case, Key::C), (&mut o.name_word, "ab", word, Key::W), (&mut o.name_regex, ".*", regex, Key::R)]);
                    **soon |= r.changed() || hit;
                    now |= entered(ui, &r);
                }, |ui, (a, soon)| {
                    **soon |= toggle(ui, &mut a.set.full_path, t("Pfad", "Path"), t("Auch im Ordnerpfad suchen, nicht nur im Namen", "Search in the folder path too, not only in the name"));
                    if ui.add(egui::Button::new("?").min_size([H, H].into())).on_hover_text(t("Suchbegriffe und Tasten erklären (F1)", "Explain search terms and keys (F1)")).clicked() {
                        a.help = !a.help;
                    }
                });
            });
            row(ui, |ui| {
                let tip = t(
                    "Diese Dateien weglassen, mit ; getrennt: Endung (log), Name (package-lock.json), Muster (*.min.js) oder Ordner (build\\). Gilt auch für die Textsuche.",
                    "Leave these files out, separated by ; – extension (log), name (package-lock.json), pattern (*.min.js) or folder (build\\). Also applies to the text search.",
                );
                label(ui, t("Ausschließen", "Exclude"), tip);
                field(ui, &mut right, last, self, |ui, a| {
                    let (r, _) = search_box(ui, "exclude", &mut a.exclude, t("(weglassen: *.log; map; package-lock.json; build\\)", "(leave out: *.log; map; package-lock.json; build\\)"), tip, None, []);
                    soon |= r.changed();
                    now |= entered(ui, &r);
                }, |_, _| {});
            });
            row(ui, |ui| {
                let tip = t("Ordner oder Laufwerke, mehrere mit ; trennen. Ein Ordner lässt sich auch ins Fenster ziehen.", "Folders or drives, separate several with ; – you can also drop a folder on the window.");
                label(ui, t("Suchen in", "Search in"), tip);
                field(ui, &mut right, last, &mut (&mut *self, &mut now), |ui, (a, now)| {
                    let (r, _) = search_box(ui, "roots", &mut a.set.roots, t("(Ordner oder Laufwerk, z. B. D:\\projekte)", "(folder or drive, e.g. D:\\projects)"), tip, None, []);
                    **now |= entered(ui, &r);
                }, |ui, (a, now)| {
                    if ui.add(egui::Button::new(t("Ordner …", "Folder …")).min_size([40.0, H].into())).on_hover_text(t("Ordner auswählen", "Choose a folder")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            a.set.roots = p.to_string_lossy().into_owned();
                            **now = true;
                        }
                    }
                    for d in a.drives.clone() {
                        if ui.add(egui::Button::new(&d[..2]).min_size([32.0, H].into())).on_hover_text(format!("{} {}", t("Ganzes Laufwerk durchsuchen:", "Search the whole drive"), &d[..2])).clicked() {
                            a.set.roots = d;
                            **now = true;
                        }
                    }
                    if a.drives.len() > 1 && ui.add(egui::Button::new(t("Alle", "All")).min_size([32.0, H].into())).on_hover_text(t("Alle Laufwerke durchsuchen", "Search all drives")).clicked() {
                        a.set.roots = a.drives.join("; ");
                        **now = true;
                    }
                });
            });
            row(ui, |ui| {
                let busy = self.searching();
                if busy {
                    if ui.add(egui::Button::new(t("Stopp", "Stop")).min_size([104.0, H].into())).on_hover_text(t("Suche anhalten (Esc)", "Stop the search (Esc)")).clicked() {
                        self.search.as_ref().unwrap().cancel();
                    }
                } else if crate::theme::primary_button(ui, true, t("Suchen", "Search")).on_hover_text(t("Suche starten (Enter)", "Start the search (Enter)")).clicked() {
                    now = true;
                }
                for (k, s, tip) in [
                    (Kind::All, t("Alles", "All"), t("Dateien und Ordner", "Files and folders")),
                    (Kind::Files, t("Dateien", "Files"), t("Nur Dateien", "Files only")),
                    (Kind::Folders, t("Ordner", "Folders"), t("Nur Ordner", "Folders only")),
                ] {
                    soon |= ui.selectable_value(&mut self.kind, k, s).on_hover_text(tip).changed();
                }
                soon |= self.filters(ui);
                let r = ui
                    .add_sized([150.0, H], egui::TextEdit::singleline(&mut self.types).hint_text(t("(Endungen: c;h)", "(extensions: c;h)")).vertical_align(Align::Center).margin(egui::Margin::symmetric(8, 3)))
                    .on_hover_text(t("Nur diese Dateiendungen, mit ; getrennt, z. B. c;h;hex", "Only these file extensions, separated by ; – e.g. c;h;hex"));
                soon |= r.changed();
                now |= entered(ui, &r);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.menu(ui, &mut now);
                });
            });
            row(ui, |ui| {
                let mut sub = !self.flat;
                soon |= ui.checkbox(&mut sub, t("Unterordner", "Subfolders")).on_hover_text(t("Auch in allen Unterordnern suchen", "Search in all subfolders too")).changed();
                self.flat = !sub;
                soon |= ui.checkbox(&mut self.set.in_zip, t("Namen in ZIP-Archiven", "Names in ZIP archives")).on_hover_text(t("Auch Dateinamen innerhalb von ZIP-Dateien finden", "Also find filenames inside ZIP files")).changed();
                soon |= ui.checkbox(&mut self.set.hide_hidden, t("Ohne versteckte", "Skip hidden")).on_hover_text(t("Versteckte Dateien und Systemdateien auslassen", "Leave out hidden and system files")).changed();
                soon |= ui.checkbox(&mut self.set.skip_noise, t("Ohne .git, target …", "Skip .git, target …")).on_hover_text(".git, node_modules, target, __pycache__, .venv, .vs, .gradle, .pio, $Recycle.Bin").changed();
                if self.filtered() && ui.button(t("Filter löschen", "Clear filters")).on_hover_text(t("Alle Filter zurücksetzen", "Reset all filters")).clicked() {
                    self.clear_filters();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.history(ui, &mut now));
            });
            if (right - self.right).abs() > 0.5 {
                self.right = right;
                ctx.request_repaint();
            }
            if let Some(e) = bad.iter().flatten().next() {
                ui.label(RichText::new(format!("{} {e}", t("Ungültiger regulärer Ausdruck:", "Invalid regular expression:"))).color(red()));
            } else if let Some(e) = &self.error {
                ui.label(RichText::new(e).color(red()));
            }
        });
        self.go(ctx, now, soon);
    }

    /// Error of the two fields that take a regular expression.
    fn regex_errors(&mut self) -> [Option<String>; 2] {
        [(0, &self.content, self.set.content_regex), (1, &self.name, self.set.name_regex)].map(|(i, p, on)| {
            let c = &mut self.checked[i];
            if on && c.0 != *p {
                *c = (p.clone(), findcraft::query::regex_error(p));
            }
            if on { c.1.clone() } else { None }
        })
    }

    /// Starts the search `now`, or `soon`: a moment after the last input.
    fn go(&mut self, ctx: &egui::Context, now: bool, soon: bool) {
        // While typing only names are searched live; contents wait for Enter.
        if soon {
            self.typed = Some(Instant::now());
        }
        if now {
            self.typed = None;
            self.start_search(ctx);
            self.remember();
        }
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
        let mut drop = |ui: &mut egui::Ui, title: &str, value: &mut String, list: &[(&str, &str)], hint: Option<&str>, tip: &str| {
            let text = match list.iter().find(|l| l.0 == value) {
                _ if value.is_empty() => RichText::new(format!("{title} ⏷")),
                Some(l) => RichText::new(format!("{} ⏷", l.1)).color(accent()),
                None => RichText::new(format!("{value} ⏷")).color(accent()),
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
                    ui.label(RichText::new(t("Eigener Bereich:", "Own range:")).color(muted()));
                    let r = ui.add(egui::TextEdit::singleline(value).hint_text(h).desired_width(190.0));
                    changed |= r.changed();
                    if entered(ui, &r) {
                        ui.close_menu();
                    }
                }
            })
            .response
            .on_hover_text(tip);
        };
        let groups: Vec<_> = expr::GROUPS.iter().map(|g| (g.1[0], if en { g.3 } else { g.2 })).collect();
        let dates: Vec<_> = expr::DATES.iter().map(|g| (g.0[0], if en { g.2 } else { g.1 })).collect();
        let sizes: Vec<_> = expr::SIZES.iter().map(|g| (g.0[0], if en { g.3 } else { g.2 })).collect();
        drop(ui, t("Art", "Kind"), &mut self.group, &groups, None, t("Nur eine Art von Dateien, z. B. Bilder", "Only one kind of file, e.g. pictures"));
        drop(ui, t("Geändert", "Modified"), &mut self.date, &dates, Some(t("1.6.2026..30.6.2026", "2026-06-01..2026-06-30")), t("Wann zuletzt geändert", "When the file was last modified"));
        drop(ui, t("Größe", "Size"), &mut self.size, &sizes, Some("10MB..50MB"), t("Wie groß die Datei ist", "How large the file is"));
        changed
    }

    /// Current search as it goes into the history.
    fn current(&self) -> Saved {
        let q = Query { scope: vec![], ..self.query.clone() };
        let mut parts: Vec<String> = [&q.name, &q.group, &q.date, &q.size, &q.types].iter().filter(|s| !s.trim().is_empty()).map(|s| s.trim().to_string()).collect();
        if !q.exclude.trim().is_empty() {
            parts.push(format!("− {}", q.exclude.trim()));
        }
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
        (self.kind, self.flat, self.exclude) = (q.kind, q.flat, q.exclude);
        let o = &mut self.set;
        (o.name_regex, o.name_case, o.full_path, o.content_regex, o.content_case, o.binary) = (q.name_regex, q.name_case, q.full_path, q.content_regex, q.content_case, q.binary);
        (o.name_word, o.content_word) = (q.name_word, q.content_word);
        (o.skip_noise, o.hide_hidden, o.in_zip, o.no_docs) = (q.skip_noise, q.hide_hidden, q.in_zip, q.no_docs);
    }

    fn history(&mut self, ui: &mut egui::Ui, now: &mut bool) {
        let mut pick = None;
        let menu = ui.menu_button(t("Verlauf", "History"), |ui| {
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
                ui.label(RichText::new(t("Gespeichert", "Saved")).color(muted()));
                let mut gone = None;
                for (i, s) in self.set.stored.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.small_button("×").on_hover_text(t("Entfernen", "Remove")).clicked() {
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
                ui.label(RichText::new(t("Letzte Suchen", "Recent searches")).color(muted()));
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
        menu.response.on_hover_text(t("Letzte und gespeicherte Suchen", "Recent and saved searches"));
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
        let regex = [
            ("TODO|FIXME", "TODO|FIXME", "eines von beiden", "one of the two"),
            (r"\bint\s+main\b", r"\bint\s+main\b", "ganze Wörter, dazwischen Leerraum", "whole words with white space between"),
            (r"0x[0-9A-F]{4,8}", r"0x[0-9A-F]{4,8}", "Hexzahl mit 4 bis 8 Stellen", "hex number with 4 to 8 digits"),
            (r"^\s*//", r"^\s*//", "Zeilen, die mit // beginnen", "lines that start with //"),
            (r"uart_\w+\(", r"uart_\w+\(", "Aufruf einer Funktion, die mit uart_ beginnt", "call of a function that starts with uart_"),
        ];
        let keys = [
            ("Enter", "Enter", "Suche starten; in der Liste: Datei öffnen", "start the search; in the list: open the file"),
            ("Esc", "Esc", "Suche anhalten", "stop the search"),
            ("F5", "F5", "Ordner neu einlesen und suchen", "read the folders again and search"),
            ("Alt+C / Alt+W / Alt+R", "Alt+C / Alt+W / Alt+R", "Schreibweise, ganzes Wort, regulärer Ausdruck", "match case, whole word, regular expression"),
            ("Pfeile, Bild auf/ab, Pos1, Ende", "Arrows, Page Up/Down, Home, End", "Treffer wählen", "choose a hit"),
            ("Strg+A / Strg+C", "Ctrl+A / Ctrl+C", "alle markieren, Dateien und Pfade kopieren", "select all, copy files and paths"),
            ("Strg+Klick auf Überschrift", "Ctrl+click a column title", "zusätzlich nach dieser Spalte sortieren", "also sort by this column"),
        ];
        let mut open = self.help;
        egui::Window::new(t("Hilfe", "Help")).open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height((ctx.screen_rect().height() - 110.0).max(120.0)).min_scrolled_height((ctx.screen_rect().height() - 110.0).max(120.0)).show(ui, |ui| {
                let parts: [(&str, &str, &[(&str, &str, &str, &str)]); 3] = [
                    (t("Datei / Endung: Suchbegriffe", "File / extension: search terms"), t("Alles lässt sich kombinieren, auch mit Klammern. Deutsche und englische Wörter gelten immer.", "Everything can be combined, also with brackets. German and English words always work."), &rows),
                    (t("Text in Dateien: reguläre Ausdrücke", "Text in files: regular expressions"), t("Mit dem Schalter .* im Feld einschalten. Ohne ihn wird der Text genau so gesucht, wie er dasteht.", "Turn on with the switch .* in the field. Without it the text is searched exactly as written."), &regex),
                    (t("Tasten", "Keys"), "", &keys),
                ];
                for (title, note, list) in parts {
                    ui.label(RichText::new(title).size(14.0).strong().color(crate::theme::text()));
                    if !note.is_empty() {
                        ui.label(RichText::new(note).color(muted()));
                    }
                    ui.add_space(2.0);
                    egui::Grid::new(title).num_columns(2).min_col_width(300.0).spacing([20.0, 4.0]).show(ui, |ui| {
                        for (a, b, c, d) in list {
                            ui.label(RichText::new(t(a, b)).monospace().color(accent()));
                            ui.label(t(c, d));
                            ui.end_row();
                        }
                    });
                    ui.add_space(12.0);
                }
            });
        });
        self.help = open;
    }

    fn menu(&mut self, ui: &mut egui::Ui, now: &mut bool) {
        ui.menu_button(t("Menü", "Menu"), |ui| {
            if palette::is_arctic() && ui.button(t("Hilfe (F1)", "Help (F1)")).on_hover_text(t("Suchbegriffe und Tasten erklären", "Explain search terms and keys")).clicked() {
                self.help = !self.help;
                ui.close_menu();
            }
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
            if ui.checkbox(&mut self.set.german, "Deutsch").on_hover_text("Oberfläche auf Deutsch / user interface in German").changed() {
                self.set.apply();
                self.save_settings();
            }
            ui.menu_button(t("Darstellung", "Appearance"), |ui| {
                let (mut mode, mut colors) = (Mode::from_id(&self.set.mode), palette::index(&self.set.colors));
                let before = (mode, colors);
                for m in Mode::ALL {
                    ui.radio_value(&mut mode, m, match m {
                        Mode::Light => t("Hell", "Light"),
                        Mode::Dark => t("Dunkel", "Dark"),
                        Mode::System => t("Wie Windows", "Like Windows"),
                    });
                }
                ui.separator();
                for (i, p) in palette::ALL.iter().enumerate() {
                    let german = ["Graphit", "Messgerät", "Stahlblau", "Windows 11", "Monochrom", "Petrol", "Arktis"][i];
                    ui.radio_value(&mut colors, i, t(german, p.name));
                }
                if before != (mode, colors) {
                    self.set.mode = mode.id().into();
                    self.set.colors = palette::ALL[colors].id.into();
                    crate::theme::choose(ui.ctx(), mode, &self.set.colors);
                    self.save_settings();
                }
            });
            if ui.checkbox(&mut self.set.check_updates, t("Beim Start nach Updates suchen", "Check for updates at start")).changed() {
                self.save_settings();
            }
            if ui.button(t("Jetzt nach Updates suchen", "Check for updates now")).clicked() {
                self.check_update(ui.ctx(), true);
                ui.close_menu();
            }
            ui.separator();
            ui.label(RichText::new(format!("FindCraft {}", update::current())).color(muted()));
        })
        .response
        .on_hover_text(t("Einstellungen, Liste speichern, Updates", "Settings, save the list, updates"));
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
        egui::TopBottomPanel::bottom("status").frame(egui::Frame::new().fill(crate::theme::panel()).inner_margin(egui::Margin::symmetric(12, 6))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let busy = self.searching() && self.quiet.is_none();
                if busy {
                    ui.spinner();
                }
                if !self.query.is_empty() {
                    let part = if self.picked.is_empty() { String::new() } else { format!("{} {} ", num(self.rows() as u64), t("von", "of")) };
                    ui.label(RichText::new(format!("{part}{} {}", num(self.hits.len() as u64), t("Treffer", "hits"))).strong().color(accent()));
                }
                if self.marked.len() > 1 {
                    ui.label(RichText::new(format!("{} {}", num(self.marked.len() as u64), t("markiert", "selected"))).color(mark()));
                }
                if let Some(s) = &self.search {
                    let st = &s.stats;
                    if !busy {
                        ui.label(RichText::new(format!("{:.2} s", st.millis.load(Relaxed) as f64 / 1000.0)).color(muted()));
                    }
                    if self.reads {
                        ui.label(RichText::new(format!("{} {} · {}", num(st.files_read.load(Relaxed)), t("Dateien gelesen", "files read"), shell::size(st.bytes_read.load(Relaxed)))).color(muted()));
                        let mut why = vec![];
                        for (n, s) in [(&st.binary, t("Binärdateien", "binary files")), (&st.unreadable, t("nicht lesbar", "unreadable")), (&st.cloud, t("nur in der Cloud", "only in the cloud"))] {
                            if n.load(Relaxed) > 0 {
                                why.push(format!("{} {s}", num(n.load(Relaxed))));
                            }
                        }
                        if !why.is_empty() {
                            ui.label(RichText::new(format!("{} {}", t("übersprungen:", "skipped:"), why.join(", "))).color(muted()));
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
                    let r = ui.label(RichText::new(format!("{} {state}", num(n))).color(muted()));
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
        let mut out = None;
        egui::SidePanel::left("types").resizable(true).default_width(170.0).width_range(120.0..=320.0).frame(egui::Frame::new().fill(crate::theme::panel()).inner_margin(10)).show(ctx, |ui| {
            ui.label(RichText::new(t("Dateitypen", "File types")).color(muted())).on_hover_text(t("Klick filtert, Strg+Klick wählt mehrere, Rechtsklick schließt aus", "Click filters, Ctrl+click picks several, right-click excludes"));
            let total = self.hits.len() as u64;
            let mut line = |ui: &mut egui::Ui, on: bool, name: &str, n: u64, key: Option<&str>| {
                let (rect, r) = ui.allocate_exact_size([ui.available_width(), 22.0].into(), egui::Sense::click());
                let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                if on || r.hovered() {
                    p.rect_filled(rect, 6.0, if on { accent().gamma_multiply(0.30) } else { card() });
                }
                let mut bar = rect.shrink2([6.0, 0.0].into());
                bar.min.y = bar.max.y - 3.0;
                bar.set_width((bar.width() * n as f32 / total as f32).max(2.0));
                p.rect_filled(bar, 1.0, accent().gamma_multiply(0.6));
                let c = rect.center().y - 1.0;
                let end = p.text([rect.right() - 6.0, c].into(), egui::Align2::RIGHT_CENTER, num(n), FontId::proportional(12.0), muted());
                let left = egui::Rect::from_min_max(rect.min, [end.left() - 6.0, rect.max.y].into());
                p.with_clip_rect(left.intersect(ui.clip_rect())).text([rect.left() + 6.0, c].into(), egui::Align2::LEFT_CENTER, name, FontId::proportional(13.0), crate::theme::text());
                r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, format!("{name} {n}")));
                if r.clicked() {
                    click = Some(key.map(str::to_string));
                }
                if let Some(k) = key.filter(|k| !matches!(*k, "" | "/")) {
                    r.context_menu(|ui| {
                        if ui.button(format!("{} {name}", t("Ausschließen:", "Exclude"))).clicked() {
                            out = Some(k.to_string());
                            ui.close_menu();
                        }
                    });
                }
            };
            line(ui, self.picked.is_empty(), t("Alle Typen", "All types"), total, None);
            egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 22.0, self.facets.len(), |ui, range| {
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
        self.type_clicked(ctx, click, out);
    }

    /// Click on a file type in the side bar (`Some(None)` = all types), or exclude one.
    fn type_clicked(&mut self, ctx: &egui::Context, click: Option<Option<String>>, out: Option<String>) {
        if let Some(k) = out {
            self.leave_out(ctx, &k);
        } else if let Some(c) = click {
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
            self.pick(None);
            self.resort();
        }
    }

    /// Adds a file type to the excluded ones and removes its hits.
    fn leave_out(&mut self, ctx: &egui::Context, ext: &str) {
        let add = format!("*.{ext}");
        let old = self.exclude.trim().trim_end_matches(';').trim_end().to_string();
        self.exclude = if old.is_empty() { add.clone() } else { format!("{old}; {add}") };
        let ready = self.reads && !self.searching() && self.quiet.is_none();
        let (true, Some(sh), Some(x)) = (ready, self.hits_index.clone(), expr::exclude(&add)) else {
            self.start_search(ctx);
            return;
        };
        // The files are read already: dropping hits is enough.
        self.query.exclude = self.exclude.clone();
        let ix = sh.index.read().unwrap();
        let mut buf = String::new();
        // Hits keep the order on screen, so nothing jumps until the new sort is there.
        let mut hits: Vec<Option<Hit>> = std::mem::take(&mut self.hits).into_iter().map(Some).collect();
        let order: Vec<u32> = if self.picked.is_empty() { self.view.clone() } else { (0..hits.len() as u32).collect() };
        self.hits = order.iter().filter_map(|&i| hits[i as usize].take()).filter(|h| x.matches(&ix.item(&ix.entries[h.entry as usize]), &mut buf)).collect();
        drop(ix);
        self.picked.retain(|p| p != ext);
        self.pick(None);
        self.view = if self.picked.is_empty() { (0..self.hits.len() as u32).collect() } else { vec![] };
        self.resort();
    }

    /// Any filter that hides files?
    fn filtered(&self) -> bool {
        self.flat || self.kind != Kind::All || [&self.size, &self.date, &self.group, &self.types, &self.exclude].iter().any(|s| !s.is_empty())
    }

    fn clear_filters(&mut self) {
        self.flat = false;
        self.kind = Kind::All;
        [&mut self.size, &mut self.date, &mut self.group, &mut self.types, &mut self.exclude].into_iter().for_each(|s| s.clear());
        self.typed = Some(Instant::now());
        self.given = true; // also reads contents again
    }

    /// Fills the place of the table while there are no hits: first steps, progress or what to try.
    fn empty(&mut self, ui: &mut egui::Ui) {
        let title = |ui: &mut egui::Ui, s: &str| ui.label(RichText::new(s).heading().color(crate::theme::text()));
        let text = |ui: &mut egui::Ui, s: &str| ui.label(RichText::new(s).color(muted()));
        let high = ui.available_height();
        egui::ScrollArea::vertical().id_salt("empty").auto_shrink(false).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((high * 0.12).min(90.0));
                if self.query.is_empty() {
                    title(ui, t("Dateien nach Inhalt oder Namen finden", "Find files by content or by name"));
                    text(ui, t("Oben ausfüllen, was bekannt ist. Leere Felder schränken nichts ein.", "Fill in what you know above. Empty fields do not restrict anything."));
                    ui.add_space(14.0);
                    let examples = [
                        ("TODO|FIXME", "", true, t("Zeilen mit TODO oder FIXME, regulärer Ausdruck", "Lines with TODO or FIXME, regular expression")),
                        ("#include", "*.c;*.h", false, t("Text nur in C-Quelltexten", "Text in C sources only")),
                        ("", "*.hex;*.bin", false, t("Alle Firmware-Dateien", "All firmware files")),
                        ("", t("*.log größe:>10MB", "*.log size:>10MB"), false, t("Große Protokolldateien", "Large log files")),
                        ("", t("datum:heute", "date:today"), false, t("Heute geänderte Dateien", "Files modified today")),
                    ];
                    let mut pick = None;
                    let wide = 560.0_f32.min(ui.available_width());
                    ui.allocate_ui_with_layout([wide, 0.0].into(), Layout::top_down(Align::Min), |ui| {
                        egui::Grid::new("examples").num_columns(2).spacing([20.0, 6.0]).show(ui, |ui| {
                            for e in examples {
                                let s = [e.0, e.1].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("   ");
                                if ui.add(egui::Button::new(RichText::new(s).monospace().color(accent())).min_size([200.0, H].into())).on_hover_text(t("In die Felder übernehmen", "Put it into the fields")).clicked() {
                                    pick = Some(e);
                                }
                                text(ui, e.3);
                                ui.end_row();
                            }
                        });
                    });
                    if let Some(e) = pick {
                        self.content = e.0.into();
                        self.name = e.1.into();
                        self.set.content_regex = e.2;
                        self.set.name_regex = false;
                        self.typed = Some(Instant::now());
                        self.given = true;
                    }
                    ui.add_space(14.0);
                    text(ui, t("Enter sucht   ·   Esc hält an   ·   F5 liest neu ein   ·   F1 erklärt alle Suchbegriffe", "Enter searches   ·   Esc stops   ·   F5 reads again   ·   F1 explains all search terms"));
                } else if self.searching() || self.roots.is_some() {
                    title(ui, t("Suche läuft …", "Searching …"));
                    let n = self.search.as_ref().map_or(0, |s| s.stats.files_read.load(Relaxed));
                    if n > 0 {
                        text(ui, &format!("{} {}", num(n), t("Dateien gelesen, noch kein Treffer", "files read, no hit yet")));
                    } else {
                        text(ui, t("Das Dateiverzeichnis wird durchgesehen. Alle Felder bleiben bedienbar.", "Going through the list of files. All fields can be used meanwhile."));
                    }
                } else {
                    title(ui, t("Nichts gefunden", "Nothing found"));
                    let q = &self.query;
                    let mut tips = vec![];
                    let blamed = if palette::is_arctic() { self.blamed() } else { None };
                    if let Some(b) = &blamed {
                        tips.push(b.as_str());
                    } else if self.filtered() {
                        tips.push(t("Filter oder „Ausschließen“ blenden Dateien aus.", "Filters or “Exclude” hide files."));
                    }
                    if blamed.is_none() && (q.skip_noise || q.hide_hidden) {
                        tips.push(t("Versteckte Dateien oder Ordner wie .git und target werden übersprungen.", "Hidden files or folders like .git and target are skipped."));
                    }
                    if (q.content_case && !q.content.is_empty()) || (q.name_case && !q.name.is_empty()) {
                        tips.push(t("Groß- und Kleinschreibung (Aa) muss genau stimmen.", "Upper and lower case (Aa) must match exactly."));
                    }
                    if (q.content_word && !q.content.is_empty()) || (q.name_word && !q.name.is_empty()) {
                        tips.push(t("Nur ganze Wörter (ab) zählen.", "Only whole words (ab) count."));
                    }
                    if !q.content.is_empty() && !q.binary {
                        tips.push(t("Binärdateien werden nicht gelesen („Binär“ schaltet das ein).", "Binary files are not read (“Binary” turns this on)."));
                    }
                    tips.push(t("Stimmt der Ordner bei „Suchen in“?", "Is the folder in “Search in” correct?"));
                    for s in tips {
                        text(ui, s);
                    }
                    if blamed.is_some() {
                        ui.add_space(8.0);
                        if ui.button(t("Filter löschen", "Clear filters")).clicked() {
                            self.kind = Kind::All;
                            self.drop_filters();
                        }
                    } else if self.filtered() {
                        ui.add_space(8.0);
                        if ui.button(t("Filter löschen", "Clear filters")).clicked() {
                            self.clear_filters();
                        }
                    }
                }
            });
        });
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        if self.hits.is_empty() {
            self.empty(ui);
            return;
        }
        let Some(sh) = self.hits_index.clone() else { return };
        let ix = sh.index.read().unwrap();
        let with_content = self.reads || self.query.in_zip;
        let w = ui.available_width();
        // The folder column takes what the others leave; without the limit a long path pushes
        // the date out of the window.
        let number = if self.rows() > 99_999 { 78.0 } else { 52.0 };
        let sp = ui.spacing();
        let fixed = number + 74.0 + if with_content { 96.0 } else { 0.0 } + 85.0 + 130.0 + 7.0 * sp.item_spacing.x + sp.scroll.allocated_width();
        let name = if self.name_width > 0.0 { self.name_width } else { w * 0.30 };
        let auto = (w - fixed - name).max(60.0);
        let folder = if self.set.folder_width > 0.0 { self.set.folder_width } else { auto };
        let total = (fixed + name + folder).max(w);
        let mut name_width = name;
        let mut folder_left = 0.0;
        let mut widest: f32 = 0.0;
        let mut new_folder = None;
        let order = self.order();
        let mut sort = self.sort.clone();
        let mut act: Option<(usize, u8)> = None;
        let mut select = None;
        // A folder column wider than the window scrolls sideways.
        egui::ScrollArea::horizontal().id_salt("wide").auto_shrink(false).drag_to_scroll(false).show(ui, |ui| {
        ui.set_width(total);
        let area = ui.available_rect_before_wrap();
        let mut tb = TableBuilder::new(ui)
            .striped(true)
            .sense(egui::Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .auto_shrink(false)
            .column(Column::exact(number))
            .column(Column::initial(w * 0.30).range(80.0..=(w - 600.0).max(120.0)).clip(true).resizable(true))
            .column(Column::exact(74.0).clip(true))
            .column(Column::exact(folder).clip(true));
        if with_content {
            tb = tb.column(Column::exact(96.0));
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
        tb.header(26.0, |mut h| {
            h.col(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let tip = t("Klick setzt die Sortierung zurück", "Click to reset the sorting");
                    let color = if sort.is_empty() { muted() } else { accent() };
                    if ui.add(egui::Button::new(RichText::new(if sort.is_empty() { "#" } else { "# ×" }).color(color)).frame(false)).on_hover_text(tip).clicked() {
                        sort.clear();
                    }
                });
            });
            for (c, s) in cols {
                h.col(|ui| {
                    if c == Col::Name {
                        name_width = ui.max_rect().width();
                    }
                    if c == Col::Folder {
                        folder_left = ui.max_rect().left();
                    }
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let at = order.iter().position(|x| x.0 == c);
                    // Numbers and dates start with the largest, names with A.
                    let first = matches!(c, Col::Matches | Col::Size | Col::Date);
                    let next = at.map_or(first, |i| !order[i].1);
                    let tip = t("Klick sortiert, nochmal dreht um. Strg+Klick sortiert zusätzlich nach dieser Spalte.", "Click to sort, again to reverse. Ctrl+click also sorts by this column.");
                    let color = if at.is_some() { accent() } else { muted() };
                    if ui.add(egui::Button::new(RichText::new(s).color(color)).frame(false)).on_hover_text(tip).clicked() {
                        let m = ui.input(|i| i.modifiers);
                        sort = if m.command || m.shift { also(&order, c, next) } else { vec![(c, next)] };
                    }
                    let arrow = match at {
                        Some(i) => format!("{}{}", if order[i].1 { "⏷" } else { "⏶" }, if order.len() > 1 { (i + 1).to_string() } else { String::new() }),
                        None => "⏷".into(),
                    };
                    let faint = if at.is_some() { accent() } else { muted().gamma_multiply(0.55) };
                    ui.scope(|ui| {
                        ui.visuals_mut().button_frame = false;
                        ui.menu_button(RichText::new(arrow).color(faint), |ui| {
                            let (up, down) = match c {
                                Col::Matches => (t("Wenigste zuerst", "Fewest first"), t("Meiste zuerst", "Most first")),
                                Col::Size => (t("Kleinste zuerst", "Smallest first"), t("Größte zuerst", "Largest first")),
                                Col::Date => (t("Älteste zuerst", "Oldest first"), t("Neueste zuerst", "Newest first")),
                                Col::Type => (t("Häufigste zuerst", "Most frequent first"), t("Seltenste zuerst", "Least frequent first")),
                                _ => (t("Alphabetisch A–Z", "Alphabetical A–Z"), t("Alphabetisch Z–A", "Alphabetical Z–A")),
                            };
                            let mut new = None;
                            for (d, s) in [(first, if first { down } else { up }), (!first, if first { up } else { down })] {
                                if ui.button(s).clicked() {
                                    new = Some(vec![(c, d)]);
                                }
                            }
                            ui.separator();
                            ui.label(RichText::new(t("Zusätzlich sortieren", "Also sort by this")).color(muted()));
                            for (d, s) in [(first, if first { down } else { up }), (!first, if first { up } else { down })] {
                                if ui.button(format!("+ {s}")).clicked() {
                                    new = Some(also(&order, c, d));
                                }
                            }
                            ui.separator();
                            if ui.button(t("Sortierung zurücksetzen", "Reset sorting")).clicked() {
                                new = Some(vec![]);
                            }
                            if let Some(n) = new {
                                sort = n;
                                ui.close_menu();
                            }
                        })
                        .response
                        .on_hover_text(t("Sortierung wählen", "Choose the sorting"));
                    });
                });
            }
        })
        .body(|body| {
            body.rows(crate::theme::row_height(), self.rows(), |mut row| {
                let r = row.index();
                let Some(hit) = self.hit(r) else { return };
                let Some(e) = ix.entries.get(hit.entry as usize) else { return };
                row.set_selected(self.marked.contains(&r));
                row.col(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add(egui::Label::new(RichText::new(num(r as u64 + 1)).color(muted())).selectable(false)));
                });
                row.col(|ui| {
                    let icon = if e.is_dir() { "🗀" } else { "🗋" };
                    ui.add(egui::Label::new(RichText::new(icon).color(if e.is_dir() { mark() } else { muted() })).selectable(false));
                    let name = ix.name(e);
                    let spans: Vec<_> = spans(&self.mark, name);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(4.0);
                        let b = egui::Button::new(RichText::new("🗁").size(14.0).color(mark())).frame(false);
                        if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t("Im Explorer zeigen, Datei ist markiert", "Show in Explorer with the file selected")).clicked() {
                            act = Some((r, 1));
                            select = Some((r, false));
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(egui::Label::new(marked(name, &spans, egui::TextStyle::Body.resolve(ui.style()), crate::theme::text())).truncate().selectable(false));
                        });
                    });
                });
                row.col(|ui| {
                    if !e.is_dir() {
                        ui.add(egui::Label::new(RichText::new(index::extension(ix.name(e)).to_lowercase()).color(accent())).truncate().selectable(false));
                    }
                });
                row.col(|ui| {
                    let path = ix.folder(e);
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    widest = widest.max(ui.fonts(|f| f.layout_no_wrap(path.to_string(), font, muted()).size().x));
                    ui.add(egui::Label::new(RichText::new(path).color(muted())).truncate().selectable(false));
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
                    ui.add(egui::Label::new(RichText::new(shell::date(e.mtime)).color(muted())).selectable(false));
                });
                let resp = row.response();
                if resp.clicked() || resp.secondary_clicked() {
                    select = Some((r, resp.secondary_clicked()));
                }
                if resp.double_clicked() {
                    act = Some((r, 9));
                }
                resp.context_menu(|ui| {
                    let ext = index::extension(ix.name(e)).to_lowercase();
                    let leave = format!("{} .{ext}", t("Ausschließen:", "Exclude"));
                    for (i, s) in [
                        (0, t("Öffnen", "Open")),
                        (1, t("Im Explorer zeigen", "Show in Explorer")),
                        (2, t("Kopieren (Strg+C)", "Copy (Ctrl+C)")),
                        (7, t("Dateiname kopieren", "Copy filename")),
                        (3, t("Nur Pfade kopieren", "Copy paths only")),
                        (4, t("Als Tabelle kopieren (Excel)", "Copy as table (Excel)")),
                        (5, t("Fundstellen kopieren", "Copy matching lines")),
                        (6, t("Alles auswählen (Strg+A)", "Select all (Ctrl+A)")),
                        (8, leave.as_str()),
                    ] {
                        if (i == 5 && hit.lines.is_empty()) || (i == 8 && (e.is_dir() || ext.is_empty())) {
                            continue;
                        }
                        if ui.button(s).clicked() {
                            act = Some((r, i));
                            ui.close_menu();
                        }
                    }
                });
            });
        });
        new_folder = folder_edge(ui, folder_left, folder, area.y_range(), widest);
        });
        drop(ix);
        if let Some(width) = new_folder {
            self.set.folder_width = width;
            ui.ctx().request_repaint();
        }
        if (self.name_width - name_width).abs() > 0.5 {
            self.name_width = name_width;
            ui.ctx().request_repaint();
        }
        if sort != self.sort {
            self.sort = sort;
            self.resort();
        } else if let Some((r, right)) = select {
            let m = ui.input(|i| i.modifiers);
            if right && self.marked.contains(&r) {
                self.selected = Some(r); // the menu is for the whole selection
            } else if m.shift {
                self.extend(r);
            } else if m.command {
                self.selected = Some(r);
                self.anchor = r;
                if !self.marked.remove(&r) {
                    self.marked.insert(r);
                }
            } else {
                self.pick(Some(r));
            }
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
            // Double click: brings back a closed preview, otherwise opens the file.
            9 if self.set.no_preview => {
                self.set.no_preview = false;
                self.save_settings();
            }
            9 => self.act(ctx, row, 0),
            1 => shell::reveal(&p),
            8 => self.leave_out(ctx, &index::extension(&p).to_lowercase()),
            6 => {
                self.marked = (0..self.rows()).collect();
                self.anchor = 0;
            }
            _ => {
                if !self.copy(what) {
                    self.error = Some(t("Die Zwischenablage ist gerade belegt.", "The clipboard is in use by another program.").into());
                }
            }
        }
        ctx.request_repaint();
    }

    /// 2 = files and paths, 3 = paths, 4 = table for Excel, 5 = matching lines, 7 = names
    fn copy(&self, what: u8) -> bool {
        let Some(sh) = &self.hits_index else { return true };
        let mut rows: Vec<usize> = self.marked.iter().copied().collect();
        rows.sort_unstable();
        let ix = sh.index.read().unwrap();
        let hits: Vec<(usize, &Hit, &index::Entry)> = rows.iter().filter_map(|&r| self.hit(r).map(|h| (r, h, &ix.entries[h.entry as usize]))).collect();
        if hits.is_empty() {
            return true;
        }
        let paths: Vec<String> = hits.iter().map(|h| ix.path(h.2)).collect();
        match what {
            4 => {
                let matches = self.reads || self.query.in_zip;
                let head = ["#", t("Name", "Name"), t("Typ", "Type"), t("Ordner", "Folder"), t("Stellen", "Matches"), "Bytes", t("Geändert", "Modified")];
                let mut s: String = head.iter().filter(|h| matches || **h != head[4]).copied().collect::<Vec<_>>().join("\t");
                for (r, h, e) in &hits {
                    let m = if matches { format!("\t{}", h.count) } else { String::new() };
                    s += &format!("\r\n{}\t{}\t{}\t{}{m}\t{}\t{}", r + 1, ix.name(e), if e.is_dir() { "" } else { index::extension(ix.name(e)) }, ix.folder(e), e.size, shell::date(e.mtime));
                }
                shell::copy(&[], &s)
            }
            5 => {
                let lines: Vec<String> = hits.iter().zip(&paths).flat_map(|(h, p)| h.1.lines.iter().map(move |l| format!("{p}:{}: {}", l.number, l.text.trim_end()))).collect();
                shell::copy(&[], &lines.join("\r\n"))
            }
            3 => shell::copy(&[], &paths.join("\r\n")),
            7 => shell::copy(&[], &hits.iter().map(|h| ix.name(h.2)).collect::<Vec<_>>().join("\r\n")),
            _ => shell::copy(&paths, &paths.join("\r\n")),
        }
    }

    fn preview(&mut self, ctx: &egui::Context) {
        if self.set.no_preview {
            return;
        }
        let Some(row) = self.selected.filter(|&r| r < self.rows()) else { return };
        let Some(path) = self.path(row) else { return };
        let Some(hit) = self.hit(row).cloned() else { return };
        let is_hit = !hit.lines.is_empty();
        if !is_hit && self.preview_of != path {
            let cloud_or_dir = self.hits_index.as_ref().is_none_or(|s| s.index.read().unwrap().entries[hit.entry as usize].flags != 0);
            self.preview.clear();
            self.preview_of = path.clone();
            self.reading = (!cloud_or_dir).then(|| {
                let (tx, rx) = channel();
                let (path, ctx) = (path.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(head(&path));
                    ctx.request_repaint();
                });
                rx
            });
        }
        if let Some(rx) = &self.reading {
            match rx.try_recv() {
                Ok(lines) => {
                    self.preview = lines;
                    self.reading = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(_) => self.reading = None,
            }
        }
        let mut close = false;
        let mut act = None;
        let h = ctx.screen_rect().height();
        let start = if self.set.preview_height > 0.0 { self.set.preview_height } else { h * 0.28 };
        let edge = preview_panel(ctx, start, h, |ui| {
            self::row(ui, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let tip = t("Vorschau schließen. Doppelklick auf einen Treffer öffnet sie wieder.", "Close the preview. Double-click a hit to open it again.");
                    if ui.add(egui::Button::new(RichText::new("×").size(16.0)).min_size([H, H].into())).on_hover_text(tip).clicked() {
                        close = true;
                    }
                    for (i, s, tip) in [
                        (2, t("Kopieren", "Copy"), t("Kopiert die markierten Dateien: im Explorer einfügen oder als Pfad in einen Text (Strg+C)", "Copies the selected files: paste them in Explorer, or as paths into a text (Ctrl+C)")),
                        (1, t("Im Explorer zeigen", "Show in Explorer"), t("Öffnet den Ordner und markiert die Datei", "Opens the folder and selects the file")),
                        (0, t("Öffnen", "Open"), t("Mit dem Standardprogramm öffnen (Enter oder Doppelklick bei offener Vorschau)", "Open with the default program (Enter, or double-click while the preview is open)")),
                    ] {
                        if ui.button(s).on_hover_text(tip).clicked() {
                            act = Some(i);
                        }
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(RichText::new(&path).monospace().color(crate::theme::text())).truncate()));
                });
            });
            if ui.available_height() < 24.0 {
                return; // pulled down to the title line
            }
            let lines = if is_hit { &hit.lines } else { &self.preview };
            if lines.is_empty() && self.reading.is_none() {
                ui.label(RichText::new(t("Keine Textvorschau.", "No text preview.")).color(muted()));
            }
            let font = FontId::monospace(12.5);
            // egui lets a short handle stick out of its bar; it must not cover the buttons above.
            ui.spacing_mut().scroll.handle_min_length = 20.0;
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.y = 1.0; // also used to count the visible rows
            ui.spacing_mut().interact_size.y = 17.0; // height of a line
            let more = is_hit && hit.count > lines.len() as u64 && ui.available_height() > 60.0;
            let room = ui.available_height() - if more { 24.0 } else { 0.0 };
            egui::ScrollArea::both().max_height(room).min_scrolled_height(0.0).id_salt(&path).auto_shrink(false).show_rows(ui, 17.0, lines.len(), |ui, range| {
                for l in &lines[range] {
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(format!("{:>6}", l.number)).font(font.clone()).color(muted())).selectable(false));
                        ui.add(egui::Label::new(marked(&l.text, &l.spans, font.clone(), crate::theme::text())).extend());
                    });
                }
            });
            if more {
                ui.label(RichText::new(t("Es gibt weitere Fundstellen.", "There are more matches.")).color(muted()));
            }
        });
        // Grip on the upper edge: drag to change the height.
        let near = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| (p.y - edge.top()).abs() < 7.0 && edge.x_range().contains(p.x));
        let grip = egui::Rect::from_center_size([edge.center().x, edge.top() + 5.0].into(), [54.0, 4.0].into());
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("grip"))).rect_filled(grip, 2.0, if near { accent() } else { muted().gamma_multiply(0.6) });
        self.set.preview_height = edge.height().round();
        if close {
            self.set.no_preview = true;
            self.save_settings();
        }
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
            if std::mem::take(&mut self.filter_open) {
                // Esc closes the panel first; the next one stops the search.
            } else if let Some(s) = &self.search {
                s.cancel();
            }
        }
        if self.rows() > 0 {
            let last = self.rows() - 1;
            let at = self.selected.unwrap_or(0);
            let (pu, pd, home, end, shift, all, copy) = ctx.input(|i| {
                let k = |k| i.key_pressed(k) && !typing;
                (k(Key::PageUp), k(Key::PageDown), k(Key::Home), k(Key::End), i.modifiers.shift, i.modifiers.command && k(Key::A), !typing && i.events.iter().any(|e| matches!(e, egui::Event::Copy)))
            });
            let to = if down {
                Some(self.selected.map_or(0, |r| (r + 1).min(last)))
            } else if up {
                Some(at.saturating_sub(1))
            } else if pd {
                Some((at + 20).min(last))
            } else if pu {
                Some(at.saturating_sub(20))
            } else if home {
                Some(0)
            } else if end {
                Some(last)
            } else {
                None
            };
            if let Some(r) = to {
                if shift && !typing { self.extend(r) } else { self.pick(Some(r)) }
                self.scroll = true;
            }
            if all {
                self.act(ctx, at, 6);
            }
            // Text selected in the preview is copied by the preview itself.
            if copy && !self.marked.is_empty() && !egui::text_selection::LabelSelectionState::load(ctx).has_selection() {
                self.act(ctx, at, 2);
            }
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
        let ready = self.typed.is_none() && self.loading.is_none() && !self.searching() && !self.dirty && self.sorting.is_none() && self.quiet.is_none() && self.index.as_ref().map_or(!self.given, |i| i.is_done()) && self.next.is_none();
        if ready && self.shot_at.is_none() {
            self.pick((!self.hits.is_empty()).then_some(0));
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
    /// One notch of the mouse wheel moves about four rows.
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        if self.shot.is_some() {
            // No tooltip of the real mouse in documentation pictures.
            raw.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_) | egui::Event::PointerButton { .. }));
        }
        for e in &mut raw.events {
            if let egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta, .. } = e {
                delta.y *= 2.5;
            }
        }
    }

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
        crate::theme::follow(ctx, Mode::from_id(&self.set.mode), &self.set.colors);
        self.draw(ctx);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.save_settings();
    }
}

impl App {
    /// One picture of the window. Nothing in here may wait for the search, the scan or a sort.
    fn draw(&mut self, ctx: &egui::Context) {
        self.poll(ctx);
        self.keys(ctx);
        self.update_bar(ctx);
        self.help(ctx);
        // Asked once: the menu can change the theme in the middle of a picture.
        if palette::is_arctic() {
            self.arctic_top(ctx);
            self.status(ctx);
            self.arctic_side(ctx);
            self.preview(ctx);
            egui::CentralPanel::default().frame(egui::Frame::central_panel(&ctx.style()).fill(crate::theme::list())).show(ctx, |ui| self.table(ui));
        } else {
            self.filter_open = false;
            self.top(ctx);
            self.status(ctx);
            self.preview(ctx);
            self.types_bar(ctx);
            egui::CentralPanel::default().show(ctx, |ui| self.table(ui));
        }
        self.take_shot(ctx);
    }
}

/// Adds a column to the order, or changes its direction where it stands.
fn also(order: &[(Col, bool)], c: Col, down: bool) -> Vec<(Col, bool)> {
    let mut v = order.to_vec();
    match v.iter_mut().find(|x| x.0 == c) {
        Some(x) => x.1 = down,
        None => v.push((c, down)),
    }
    v
}

/// A search field followed by its buttons. All fields end at the same place, left of the widest
/// group of buttons (`last` = its width in the frame before).
fn field<S>(ui: &mut egui::Ui, widest: &mut f32, last: f32, state: &mut S, edit: impl FnOnce(&mut egui::Ui, &mut S), buttons: impl FnOnce(&mut egui::Ui, &mut S)) {
    let w = (ui.available_width() - last).max(120.0);
    ui.allocate_ui_with_layout([w, H].into(), Layout::left_to_right(Align::Center), |ui| edit(ui, state));
    let start = ui.cursor().left();
    buttons(ui, state);
    *widest = widest.max(ui.cursor().left() - start);
}

fn row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout([ui.available_width(), H].into(), Layout::left_to_right(Align::Center), add);
}

/// Input field with its switches inside, like the search box of VS Code. Alt+letter toggles them
/// while the field has the focus. Returns the text field and whether a switch was changed.
fn search_box<const N: usize>(ui: &mut egui::Ui, id: &str, text: &mut String, hint: &str, tip: &str, error: Option<&str>, switches: [(&mut bool, &str, &str, Key); N]) -> (egui::Response, bool) {
    search_box_as(ui, Look { high: H, round: 4.0, font: 13.0, caption: "", lens: false, quiet: false }, id, text, hint, tip, error, switches)
}

/// Shape of a search field.
struct Look {
    high: f32,
    round: f32,
    font: f32,
    /// Name of the field, in front inside it; empty = none.
    caption: &'static str,
    /// Magnifier in front.
    lens: bool,
    /// Switches that are off show only while the field is in use. Their place stays free.
    quiet: bool,
}

#[allow(clippy::too_many_arguments)]
fn search_box_as<const N: usize>(ui: &mut egui::Ui, look: Look, id: &str, text: &mut String, hint: &str, tip: &str, error: Option<&str>, switches: [(&mut bool, &str, &str, Key); N]) -> (egui::Response, bool) {
    let (rect, _) = ui.allocate_exact_size([ui.available_width(), look.high].into(), egui::Sense::hover());
    ui.painter().rect_filled(rect, look.round, ui.visuals().extreme_bg_color);
    let id = ui.make_persistent_id(id);
    let focus = ui.memory(|m| m.has_focus(id));
    let mut changed = false;
    let shown = !look.quiet || focus || ui.rect_contains_pointer(rect);
    let inner = rect.shrink2([3.0, 3.0].into());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::right_to_left(Align::Center)));
    child.spacing_mut().item_spacing.x = 3.0;
    child.spacing_mut().button_padding = [4.0, 1.0].into();
    for (on, label, tip, key) in switches.into_iter().rev() {
        let mut b = egui::Button::new(RichText::new(label).monospace().size(12.0).color(if *on { crate::theme::text() } else if shown { muted() } else { Color32::TRANSPARENT })).min_size([26.0, 20.0].into()).corner_radius(3.0);
        b = if *on { b.fill(accent().gamma_multiply(0.45)).stroke(egui::Stroke::new(1.0_f32, accent())) } else { b.fill(Color32::TRANSPARENT) };
        if look.quiet && !*on {
            b = b.stroke(egui::Stroke::NONE);
        }
        let r = child.add(b).on_hover_text(tip);
        r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, tip));
        let pressed = focus
            && child.input_mut(|i| {
                let hit = i.consume_key(egui::Modifiers::ALT, key);
                if hit {
                    // Windows also sends the letter as text; it must not end up in the field.
                    i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t.eq_ignore_ascii_case(key.name())));
                }
                hit
            });
        if r.clicked() || pressed {
            *on = !*on;
            changed = true;
        }
    }
    if look.lens || !look.caption.is_empty() {
        let mut left = inner.left() + 9.0;
        let p = ui.painter();
        if look.lens {
            let c = egui::pos2(left + 6.0, inner.center().y - 1.5);
            let s = egui::Stroke::new(1.8_f32, muted());
            p.circle_stroke(c, 5.5, s);
            p.line_segment([c + egui::vec2(4.0, 4.0), c + egui::vec2(8.5, 8.5)], s);
            left += 24.0;
        }
        let name = p.text([left, inner.center().y].into(), egui::Align2::LEFT_CENTER, look.caption, FontId::proportional(look.font.min(14.0)), muted());
        let mut rest = child.available_rect_before_wrap();
        rest.min.x = (name.right() + 6.0).min(rest.max.x - 30.0);
        child = child.new_child(egui::UiBuilder::new().max_rect(rest).layout(Layout::right_to_left(Align::Center)));
    }
    let edit = egui::TextEdit::singleline(text).id(id).font(FontId::proportional(look.font)).hint_text(hint).frame(false).vertical_align(Align::Center).margin(egui::Margin::symmetric(6, 2));
    let r = child.add_sized(child.available_size(), edit);
    let color = match error {
        Some(_) => red(),
        None if r.has_focus() => accent(),
        None => border(),
    };
    ui.painter().rect_stroke(rect, look.round, egui::Stroke::new(1.0_f32, color), egui::StrokeKind::Inside);
    let r = r.on_hover_text(error.unwrap_or(tip));
    (r, changed)
}

fn entered(ui: &egui::Ui, r: &egui::Response) -> bool {
    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

fn toggle(ui: &mut egui::Ui, on: &mut bool, text: &str, hint: &str) -> bool {
    let r = ui.add(egui::Button::new(text).selected(*on).min_size([40.0, H].into())).on_hover_text(hint);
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
    let hit = TextFormat { font_id: font, color: mark(), background: mark().gamma_multiply(0.16), ..Default::default() };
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

#[cfg(test)]
mod preview_tests {
    use super::*;

    /// Drags the upper edge and returns the height right after and many frames later.
    fn drag(ctx: &egui::Context, to: f32, content: f32) -> (f32, f32) {
        let frame = |events: Vec<egui::Event>| {
            let mut height = 0.0;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0))), events, ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                height = preview_panel(ctx, 200.0, 700.0, |ui| { ui.allocate_space(egui::vec2(300.0, content)); }).height();
                egui::CentralPanel::default().show(ctx, |ui| { ui.label("table"); });
            });
            height
        };
        let press = |y: f32, pressed: bool| egui::Event::PointerButton { pos: egui::pos2(400.0, y), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let from = 700.0 - frame(vec![]);
        frame(vec![egui::Event::PointerMoved(egui::pos2(400.0, from))]);
        frame(vec![press(from, true)]);
        for k in 1..=10 {
            frame(vec![egui::Event::PointerMoved(egui::pos2(400.0, from + (to - from) * k as f32 / 10.0))]);
        }
        frame(vec![press(to, false)]);
        let now = frame(vec![egui::Event::PointerMoved(egui::pos2(400.0, 100.0))]);
        for _ in 0..100 {
            frame(vec![]);
        }
        (now, frame(vec![]))
    }

    #[test]
    fn dragged_height_stays_whatever_the_content() {
        for content in [10.0, 200.0, 5000.0] {
            let ctx = egui::Context::default();
            for to in [600.0, 420.0, 560.0, 350.0, 630.0] {
                let (now, later) = drag(&ctx, to, content);
                assert!((now - (700.0 - to)).abs() < 3.0, "content {content}: wanted {}, got {now}", 700.0 - to);
                assert_eq!(now, later, "content {content}: the height changed on its own");
            }
        }
    }
}

#[cfg(test)]
mod folder_tests {
    use super::*;

    #[test]
    fn folder_edge_drags_and_fits() {
        let ctx = egui::Context::default();
        let time = std::cell::Cell::new(0.0);
        let width = std::cell::Cell::new(200.0_f32);
        let frame = |events: Vec<egui::Event>| {
            time.set(time.get() + 0.05);
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0))), time: Some(time.get()), events, ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some(w) = folder_edge(ui, 100.0, width.get(), egui::Rangef::new(10.0, 600.0), 500.0) {
                        width.set(w);
                    }
                });
            });
        };
        let go = |x: f32| frame(vec![egui::Event::PointerMoved(egui::pos2(x, 300.0))]);
        let press = |x: f32, pressed: bool| frame(vec![egui::Event::PointerButton { pos: egui::pos2(x, 300.0), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
        for to in [250.0, -120.0, 400.0] {
            let (old, from) = (width.get(), 100.0 + width.get() + 4.0);
            go(from);
            press(from, true);
            for k in 1..=10 {
                go(from + to * k as f32 / 10.0);
            }
            press(from + to, false);
            frame(vec![]);
            assert!((width.get() - (old + to)).abs() < 1.0, "wanted {}, got {}", old + to, width.get());
        }
        for wanted in [506.0, 0.0] {
            time.set(time.get() + 5.0);
            let x = 100.0 + width.get() + 4.0;
            go(x);
            for pressed in [true, false, true, false] {
                press(x, pressed);
            }
            frame(vec![]);
            assert_eq!(width.get(), wanted);
        }
    }
    /// The real table with a real search: long paths, wide column, scrolling both ways.
    #[test]
    fn table_shows_whole_paths() {
        let base = std::env::temp_dir().join(format!("findcraft-table-{}", std::process::id()));
        let deep = base.join("files").join("a_long_folder_name").join("another_long_folder_name").join("and_one_more_long_folder_name").join("last_long_folder_name");
        std::fs::create_dir_all(&deep).unwrap();
        for i in 0..60 {
            std::fs::write(deep.join(format!("f{i}.c")), "TODO").unwrap();
        }
        // Own settings and index of this computer stay untouched.
        std::env::set_var("APPDATA", &base);
        std::env::set_var("LOCALAPPDATA", &base);
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Start { folder: Some(base.join("files").display().to_string()), name: None, content: Some("TODO".into()), shot: Some(base.join("x.png")), help: false, ..Default::default() });
        let mut time = 0.0;
        let mut frame = |app: &mut App, events: Vec<egui::Event>| {
            time += 0.05;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 700.0))), time: Some(time), events, ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                app.poll(ctx);
                egui::CentralPanel::default().show(ctx, |ui| app.table(ui));
            });
        };
        app.start_search(&ctx);
        let begin = Instant::now();
        while app.hits.len() < 60 || app.searching() || app.dirty || app.sorting.is_some() {
            assert!(begin.elapsed() < Duration::from_secs(20), "{} hits, {:?}", app.hits.len(), app.error);
            std::thread::sleep(Duration::from_millis(10));
            frame(&mut app, vec![]);
        }
        for _ in 0..5 {
            frame(&mut app, vec![]);
        }
        let edge = || ctx.read_response(egui::Id::new("folder_edge")).unwrap().rect.center();
        let button = |p: egui::Pos2, pressed: bool| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let auto = edge();
        assert!(auto.x < 1100.0);
        frame(&mut app, vec![egui::Event::PointerMoved(auto)]);
        for pressed in [true, false, true, false] {
            frame(&mut app, vec![button(auto, pressed)]);
        }
        for _ in 0..5 {
            frame(&mut app, vec![]);
        }
        let fit = app.set.folder_width;
        assert!(fit > 500.0, "double-click did not fit: {fit}");
        assert!(app.selected.is_none(), "the double-click went to a row");
        let wide = edge().x;
        assert!(wide > auto.x + 100.0);
        // Sideways scrolling reaches the columns on the right.
        let mid = egui::pos2(300.0, 400.0);
        frame(&mut app, vec![egui::Event::PointerMoved(mid)]);
        for _ in 0..40 {
            frame(&mut app, vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(-100.0, 0.0), modifiers: Default::default() }]);
        }
        let shifted = edge();
        assert!(shifted.x < 1100.0 - 300.0, "right columns stay hidden: {}", shifted.x);
        // Drag it narrower where it is now.
        frame(&mut app, vec![egui::Event::PointerMoved(shifted)]);
        frame(&mut app, vec![button(shifted, true)]);
        for k in 1..=10 {
            frame(&mut app, vec![egui::Event::PointerMoved(shifted - egui::vec2(10.0 * k as f32, 0.0))]);
        }
        frame(&mut app, vec![button(shifted, false)]);
        assert!((app.set.folder_width - (fit - 100.0)).abs() < 2.0, "{fit} -> {}", app.set.folder_width);
        // Even with all sorting threads taken the window goes on, and the sort comes later.
        for _ in 0..findcraft::pool::sort().current_num_threads() {
            findcraft::pool::sort().spawn(|| std::thread::sleep(Duration::from_millis(1500)));
        }
        app.sort = vec![(Col::Name, true)];
        app.resort();
        let begin = Instant::now();
        for _ in 0..5 {
            frame(&mut app, vec![]);
        }
        assert!(begin.elapsed() < Duration::from_millis(1000), "the window waited: {:?}", begin.elapsed());
        while app.sorting.is_some() {
            assert!(begin.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(20));
            frame(&mut app, vec![]);
        }
        assert!(app.path(0).unwrap().ends_with("f9.c"));
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod speed_tests {
    use super::*;

    /// `FINDCRAFT_DRIVE=D:\\ cargo test --release -- --ignored whole_drive --nocapture`
    #[test]
    #[ignore = "reads a whole drive"]
    fn whole_drive_never_blocks_the_window() {
        let base = std::env::temp_dir().join(format!("findcraft-drive-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        std::env::set_var("APPDATA", &base);
        std::env::set_var("LOCALAPPDATA", &base);
        let ctx = egui::Context::default();
        let drive = std::env::var("FINDCRAFT_DRIVE").unwrap_or("D:\\".into());
        let mut worst = Duration::ZERO;
        // What a user does while the search runs: nothing, type, sort, filter by type, stop and start again.
        for (what, content, name) in [("watch", "test", ""), ("type", "test", ""), ("sort", "test", ""), ("types", "test", ""), ("restart", "test", ""), ("names", "", "e"), ("names+sort", "", "e")] {
            let mut app = App::new(&ctx, Start { folder: Some(drive.clone()), name: Some(name.into()), content: Some(content.into()), shot: Some(base.join("x.png")), help: false, ..Default::default() });
            app.set.skip_noise = true;
            app.shot = None; // no picture, only the timing
            app.start_search(&ctx);
            let (begin, mut times, mut step) = (Instant::now(), vec![], 0);
            while begin.elapsed() < Duration::from_secs(8) {
                if begin.elapsed().as_millis() / 250 > step {
                    step += 1;
                    let k = step as usize;
                    match what {
                        "type" => {
                            app.name = ["*.t", "*.t*", "*.cs", "", "a", "*.md"][k % 6].into();
                            app.typed = Some(Instant::now() - Duration::from_secs(1));
                            if k % 3 == 0 {
                                app.typed = None;
                                app.start_search(&ctx);
                            }
                        }
                        "sort" | "names+sort" => {
                            app.sort = vec![([Col::Type, Col::Name, Col::Folder, Col::Size, Col::Date][k % 5], k % 2 == 0)];
                            app.resort();
                            app.marked = (0..app.rows()).collect();
                        }
                        "types" => {
                            app.picked = if k % 2 == 0 { vec![] } else { app.facets.iter().take(2).map(|f| f.0.clone()).collect() };
                            app.pick(Some(0));
                            app.resort();
                        }
                        "restart" if k % 4 == 0 => {
                            app.index = None;
                            app.start_search(&ctx);
                        }
                        _ => {}
                    }
                }
                let f = Instant::now();
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1500.0, 950.0))), time: Some(begin.elapsed().as_secs_f64()), ..Default::default() };
                let _ = ctx.run(input, |ctx| app.draw(ctx));
                times.push(f.elapsed());
                std::thread::sleep(Duration::from_millis(15));
            }
            times.sort();
            worst = worst.max(times[times.len() - 1]);
            println!("{what:>10}: {} files read, {} hits, {} frames, median {:?}, slowest {:?}", app.search.as_ref().map_or(0, |s| s.stats.files_read.load(Relaxed)), app.hits.len(), times.len(), times[times.len() / 2], &times[times.len().saturating_sub(4)..]);
        }
        println!("slowest of all: {worst:?}");
        let _ = std::fs::remove_dir_all(&base);
    }
}
