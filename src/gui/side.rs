//! The two lists of the side bar: file types and folders. A bar behind each name shows its share,
//! so the places with most files stand out. Used by all themes.
use super::*;
use crate::sort::Node;
use crate::theme::{bar, text};

/// So many file types are shown at first; there can be thousands above the folders.
const FEW: usize = 5;
/// Room for the number in front of a name.
const VALUE: f32 = 66.0;
const GAP: f32 = 2.0;

enum Click {
    Type(Option<String>),
    Exclude(String),
    Folder(Option<String>),
    Open(usize, bool),
    Reveal(String),
    Copy(String),
    AllTypes,
}

struct Look<'a> {
    on: bool,
    /// Indent and, if there are folders below, whether they are shown.
    folder: Option<(usize, Option<bool>)>,
    value: String,
    name: &'a str,
    share: f32,
}

/// One line. The second value is true if the click was on the arrow.
fn line(ui: &mut egui::Ui, high: f32, look: Look) -> (egui::Response, bool) {
    let (rect, r) = ui.allocate_exact_size([ui.available_width(), high].into(), egui::Sense::click());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if look.on || r.hovered() {
        p.rect_filled(rect, 6.0, if look.on { ui.visuals().selection.bg_fill } else { card() });
    }
    let font = egui::TextStyle::Body.resolve(ui.style());
    let c = rect.center().y;
    let mut x = rect.left() + 6.0;
    let mut arrow = x;
    if let Some((depth, open)) = look.folder {
        // Deep folders keep room for their name in a narrow bar.
        x += (depth as f32 * 16.0).min(rect.width() * 0.3);
        if let Some(open) = open {
            p.text([x + 6.0, c].into(), egui::Align2::CENTER_CENTER, if open { "⏷" } else { "⏵" }, FontId::proportional(12.0), muted());
            arrow = x + 15.0;
        }
        p.text([x + 24.0, c].into(), egui::Align2::CENTER_CENTER, "🗀", font.clone(), mark());
        x += 36.0;
    }
    let field = egui::Rect::from_min_max([x, rect.top() + 2.0].into(), [(rect.right() - 6.0).max(x), rect.bottom() - 2.0].into());
    let mut part = field;
    part.set_width((field.width() * look.share.clamp(0.0, 1.0)).max(2.0));
    p.rect_filled(part, 3.0, bar());
    p.text([x + VALUE - 6.0, c].into(), egui::Align2::RIGHT_CENTER, &look.value, font.clone(), text());
    let left = x + VALUE + 4.0;
    let wide = (field.right() - left).max(0.0);
    let name = short(look.name, |s| ui.fonts(|f| f.layout_no_wrap(s.to_string(), font.clone(), text()).size().x) <= wide);
    let name = egui::WidgetText::from(name).into_galley(ui, Some(egui::TextWrapMode::Truncate), wide, font);
    p.galley([left, c - name.size().y / 2.0].into(), name, text());
    if look.on || r.has_focus() {
        p.rect_stroke(rect, 6.0, egui::Stroke::new(1.0_f32, accent()), egui::StrokeKind::Inside);
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, look.on, format!("{} {}", look.name, look.value)));
    let on_arrow = r.interact_pointer_pos().is_some_and(|p| p.x < arrow);
    (r, on_arrow)
}

/// Several folders in one line: leaves out the middle. The first one tells it from its neighbours,
/// the last one says what it is. If even that is too long, the end is cut as usual.
fn short(name: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(name) {
        return name.to_string();
    }
    let Some((first, mut rest)) = name.split_once('\\') else { return name.to_string() };
    while let Some((_, r)) = rest.split_once('\\') {
        rest = r;
        let s = format!("{first}\\…\\{rest}");
        if fits(&s) {
            return s;
        }
    }
    name.to_string()
}

/// Draws only the visible ones of `n` lines.
fn lines(ui: &mut egui::Ui, id: &str, high: f32, n: usize, mut add: impl FnMut(&mut egui::Ui, usize)) {
    let step = high + GAP;
    let top = ui.cursor().top();
    let (rect, _) = ui.allocate_exact_size([ui.available_width(), step * n as f32].into(), egui::Sense::hover());
    let seen = ui.clip_rect();
    let to = (((seen.bottom() - top) / step).ceil().max(0.0) as usize).min(n);
    let from = (((seen.top() - top) / step).floor().max(0.0) as usize).min(to);
    let part = egui::Rect::from_min_max([rect.left(), top + from as f32 * step].into(), [rect.right(), top + to as f32 * step].into());
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(part).id_salt(id));
    ui.spacing_mut().item_spacing.y = GAP;
    ui.skip_ahead_auto_ids(from);
    for i in from..to {
        add(&mut ui, i);
    }
}

fn title(ui: &mut egui::Ui, s: &str, tip: &str) {
    let s = RichText::new(s).color(muted());
    ui.add(egui::Label::new(if palette::is_arctic() { s.size(12.0).strong() } else { s }).truncate().selectable(false).sense(egui::Sense::hover())).on_hover_text(tip);
}

impl App {
    /// Width at start and the limits of the side bar.
    pub(super) fn side_width(ctx: &egui::Context) -> (f32, std::ops::RangeInclusive<f32>) {
        let w = ctx.screen_rect().width();
        (340.0, 130.0..=(w * 0.32).clamp(180.0, 600.0))
    }

    /// No file type and no folder is picked.
    pub(super) fn all_shown(&self) -> bool {
        self.picked.is_empty() && self.folder.is_none()
    }

    fn is_open(&self, i: usize) -> bool {
        let n = &self.tree[i];
        // At first open where nearly all files are, so the first real branching is on screen.
        n.next > i + 1 && self.open.get(&n.path).copied().unwrap_or(n.depth == 0 || n.share[0] >= 0.7)
    }

    /// Lists the folders that are on screen, after the tree or an arrow changed.
    pub(super) fn lay_out(&mut self) {
        let mut v = vec![];
        let mut i = 0;
        while i < self.tree.len() {
            v.push(i);
            i = if self.is_open(i) { i + 1 } else { self.tree[i].next };
        }
        self.lines = v;
    }

    /// Shows only the hits in this folder and below, `None` = all.
    pub(super) fn pick_folder(&mut self, path: Option<String>) {
        if self.folder != path {
            self.folder = path;
            self.pick(None);
            self.resort();
        }
    }

    pub(super) fn side_lists(&mut self, ui: &mut egui::Ui, high: f32) {
        let mut click = None;
        let by_size = self.set.by_size;
        let (count, bytes) = self.facets.iter().fold((0, 0), |s, f| (s.0 + f.1, s.1 + f.2));
        let value = |n: u64, b: u64| if by_size { shell::size(b) } else { num(n) };
        let share = |n: u64, b: u64| if by_size { b as f32 / bytes.max(1) as f32 } else { n as f32 / count.max(1) as f32 };
        ui.allocate_ui_with_layout([ui.available_width(), 24.0].into(), Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding.x = 7.0;
            for (size, s, tip) in [(true, t("Größe", "Size"), t("Nach Größe vergleichen", "Compare by size")), (false, t("Anzahl", "Files"), t("Nach Anzahl der Treffer vergleichen", "Compare by number of hits"))] {
                if ui.add(egui::Button::new(s).selected(by_size == size)).on_hover_text(tip).clicked() && by_size != size {
                    self.set.by_size = size;
                    self.resort();
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                title(ui, t("Dateitypen", "File types"), t("Klick filtert, Strg+Klick wählt mehrere, Rechtsklick schließt aus", "Click filters, Ctrl+click picks several, right-click excludes"));
            });
        });
        ui.add_space(2.0);
        let few = self.facets.len() > FEW + 1;
        let types = if few && !self.all_types { FEW } else { self.facets.len() };
        lines(ui, "types", high, 1 + types, |ui, i| {
            let Some(i) = i.checked_sub(1) else {
                let look = Look { on: self.picked.is_empty(), folder: None, value: value(count, bytes), name: t("Alle Typen", "All types"), share: 1.0 };
                if line(ui, high, look).0.clicked() {
                    click = Some(Click::Type(None));
                }
                return;
            };
            let (k, n, b) = &self.facets[i];
            let name = match k.as_str() {
                "/" => t("Ordner", "Folders").to_string(),
                "" => t("ohne Endung", "no extension").to_string(),
                k => format!(".{k}"),
            };
            let (r, _) = line(ui, high, Look { on: self.picked.contains(k), folder: None, value: value(*n, *b), name: &name, share: share(*n, *b) });
            if r.clicked() {
                click = Some(Click::Type(Some(k.clone())));
            }
            if !matches!(k.as_str(), "" | "/") {
                r.context_menu(|ui| {
                    if ui.button(format!("{} {name}", t("Ausschließen:", "Exclude"))).clicked() {
                        click = Some(Click::Exclude(k.clone()));
                        ui.close_menu();
                    }
                });
            }
        });
        if few {
            let s = if self.all_types { t("Weniger zeigen", "Show fewer").to_string() } else { format!("{} {} {}", t("Alle", "Show all"), num(self.facets.len() as u64), t("Typen zeigen", "types")) };
            if ui.add(egui::Button::new(RichText::new(s).color(accent())).frame(false)).clicked() {
                click = Some(Click::AllTypes);
            }
        }
        ui.add_space(14.0);
        title(ui, t("Ordner", "Folders"), t("Klick zeigt nur die Treffer in diesem Ordner. Der Pfeil zeigt die Ordner darin.", "Click shows only the hits in this folder. The arrow shows the folders in it."));
        ui.add_space(4.0);
        lines(ui, "folders", high, 1 + self.lines.len(), |ui, i| {
            let Some(i) = i.checked_sub(1) else {
                let whole = self.tree.iter().filter(|n| n.depth == 0).fold((0, 0), |s, n| (s.0 + n.count, s.1 + n.size));
                let look = Look { on: self.folder.is_none(), folder: None, value: value(whole.0, whole.1), name: t("Alle Ordner", "All folders"), share: 1.0 };
                if line(ui, high, look).0.clicked() {
                    click = Some(Click::Folder(None));
                }
                return;
            };
            let at = self.lines[i];
            let n: &Node = &self.tree[at];
            let open = (n.next > at + 1).then(|| self.is_open(at));
            let part = n.share[usize::from(by_size)];
            let look = Look { on: self.folder.as_ref() == Some(&n.path), folder: Some((n.depth, open)), value: value(n.count, n.size), name: n.label(), share: part };
            let (r, arrow) = line(ui, high, look);
            if r.clicked() {
                click = Some(match open {
                    Some(o) if arrow => Click::Open(at, !o),
                    _ => Click::Folder(Some(n.path.clone())),
                });
            }
            if let (true, Some(o)) = (r.has_focus(), open) {
                // Left and right belong to the folder, not to the next button.
                ui.memory_mut(|m| m.set_focus_lock_filter(r.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
                let (left, right) = ui.input(|i| (i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight)));
                if (o && left) || (!o && right) {
                    click = Some(Click::Open(at, !o));
                }
            }
            r.context_menu(|ui| {
                for (s, what) in [(t("Im Explorer zeigen", "Show in Explorer"), Click::Reveal(n.path.clone())), (t("Pfad kopieren", "Copy path"), Click::Copy(n.path.clone()))] {
                    if ui.button(s).clicked() {
                        click = Some(what);
                        ui.close_menu();
                    }
                }
            });
            r.on_hover_ui(|ui| {
                ui.label(&n.path);
                ui.label(format!("{} {}, {}, {:.1} % {}", num(n.count), t("Treffer", "hits"), shell::size(n.size), part * 100.0, t("des Ordners darüber", "of the folder above")));
            });
        });
        let ctx = ui.ctx().clone();
        match click {
            None => {}
            Some(Click::Type(k)) => self.type_clicked(&ctx, Some(k), None),
            Some(Click::Exclude(k)) => self.type_clicked(&ctx, None, Some(k)),
            Some(Click::Folder(p)) => self.pick_folder(p),
            Some(Click::Open(i, open)) => {
                self.open.insert(self.tree[i].path.clone(), open);
                self.lay_out();
            }
            Some(Click::Reveal(p)) => shell::reveal(&p),
            Some(Click::Copy(p)) => {
                if !shell::copy(&[], &p) {
                    self.error = Some(t("Die Zwischenablage ist gerade belegt.", "The clipboard is in use by another program.").into());
                }
            }
            Some(Click::AllTypes) => self.all_types = !self.all_types,
        }
    }

    /// Line above the table: which folder is shown. Always there, so the table stays in place.
    pub(super) fn place_bar(&mut self, ui: &mut egui::Ui) {
        ui.allocate_ui_with_layout([ui.available_width(), H].into(), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_height(H);
            let Some(path) = self.folder.clone() else {
                ui.add(egui::Label::new(RichText::new(t("Alle Ordner", "All folders")).color(muted())).selectable(false));
                return;
            };
            ui.add(egui::Label::new(RichText::new(t("Nur in", "Only in")).color(muted())).selectable(false));
            ui.scope(|ui| {
                ui.set_max_width((ui.available_width() - 110.0).max(40.0));
                ui.add(egui::Label::new(RichText::new(&path).color(text()).strong()).truncate()).on_hover_text(&path);
            });
            if ui.button(t("Alle zeigen", "Show all")).on_hover_text(t("Treffer aus allen Ordnern zeigen", "Show the hits of all folders")).clicked() {
                self.pick_folder(None);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_lose_their_middle() {
        let fits = |n: usize| move |s: &str| s.chars().count() <= n;
        for (n, to) in [(20, "D:\\aaa\\bb\\ccc"), (12, "D:\\…\\bb\\ccc"), (9, "D:\\…\\ccc"), (3, "D:\\aaa\\bb\\ccc")] {
            assert_eq!(short("D:\\aaa\\bb\\ccc", fits(n)), to);
        }
        assert_eq!(short("a\\b", fits(2)), "a\\b");
        assert_eq!(short("long", fits(2)), "long");
    }

    /// The labels stand in front of their fields, all fields begin at the same place, and the drives have an own line.
    #[test]
    fn labels_in_front_and_drives_in_an_own_line() {
        let base = std::env::temp_dir().join(format!("findcraft-top-{}", std::process::id()));
        for size in [[1280.0, 820.0], [900.0, 600.0]] {
            let ctx = egui::Context::default();
            let mut app = App::new(&ctx, Start { shot: Some(base.join("x.png")), ..Default::default() });
            app.set.roots.clear();
            app.drives = vec!["C:\\".into(), "D:\\".into()];
            let mut texts = vec![];
            for i in 0..4 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())), time: Some(f64::from(i)), ..Default::default() };
                let out = ctx.run(input, |ctx| app.top(ctx));
                texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None }).collect::<Vec<_>>();
            }
            let at = |s: &str| texts.iter().find(|t| t.0.starts_with(s)).unwrap_or_else(|| panic!("{s} is missing")).1;
            let rows: Vec<_> = [("Text in files", "(enter text"), ("File / extension", "(enter: *.hex"), ("Exclude", "(leave out"), ("Search in", "(folder or drive")].map(|(l, f)| (at(l), at(f))).into();
            for (i, (label, field)) in rows.iter().enumerate() {
                assert!(label.right() < field.left(), "{label:?} {field:?}");
                assert!((field.left() - rows[0].1.left()).abs() < 2.0);
                assert!(i == 0 || rows[i - 1].1.bottom() < field.top());
            }
            let place = rows[3].1;
            for b in ["Folder …", "C:", "D:"] {
                let r = at(b);
                assert!(r.left() > place.right() && (r.center().y - place.center().y).abs() < 6.0 && r.right() < size[0], "{b} {r:?}");
            }
        }
    }

    /// Real files in a real window: bars, arrows, picking a folder and going back.
    #[test]
    fn folders_in_the_side_bar() {
        let base = std::env::temp_dir().join(format!("findcraft-side-{}", std::process::id()));
        for (dir, n, size) in [("many", 30, 10), ("many/deep", 5, 10), ("big", 2, 50_000)] {
            let d = base.join("files").join(dir);
            std::fs::create_dir_all(&d).unwrap();
            for i in 0..n {
                std::fs::write(d.join(format!("f{i}.{}", if i % 2 == 0 { "c" } else { "h" })), vec![b'x'; size]).unwrap();
            }
        }
        let ctx = egui::Context::default();
        let start = Start { folder: Some(base.join("files").display().to_string()), name: Some("f*".into()), shot: Some(base.join("x.png")), ..Default::default() };
        let mut app = App::new(&ctx, start);
        let mut time = 0.0;
        let mut frame = |app: &mut App, events: Vec<egui::Event>| -> Vec<(String, egui::Rect)> {
            time += 0.05;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1100.0, 700.0))), time: Some(time), events, ..Default::default() };
            let out = ctx.run(input, |ctx| {
                app.poll(ctx);
                app.types_bar(ctx);
                egui::CentralPanel::default().show(ctx, |ui| app.table(ui));
            });
            out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None }).collect()
        };
        let mut settle = |app: &mut App, events: Vec<egui::Event>| {
            for e in events {
                frame(app, vec![e]);
            }
            let begin = Instant::now();
            loop {
                frame(app, vec![]);
                if app.hits.len() == 37 && !app.searching() && !app.dirty && app.sorting.is_none() {
                    return frame(app, vec![]);
                }
                assert!(begin.elapsed() < Duration::from_secs(20), "{} hits, {:?}", app.hits.len(), app.error);
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let click = |p: egui::Pos2| {
            let b = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            vec![egui::Event::PointerMoved(p), b(true), b(false)]
        };
        app.start_search(&ctx);
        // Texts of the side bar only; the table shows folders too.
        let find = |v: &[(String, egui::Rect)], s: &str| v.iter().find(|t| t.0 == s && t.1.left() < 345.0).map(|t| t.1);
        let v = settle(&mut app, vec![]);
        let (many, big) = (find(&v, "many").unwrap(), find(&v, "big").unwrap());
        assert!(many.top() < big.top(), "most files first");
        let all = app.tree.iter().position(|n| n.label() == "many").unwrap();
        assert_eq!((app.tree[all].count, app.rows()), (35, 37));
        // The arrow closes the folder and changes nothing else.
        let deep = find(&v, "deep").expect("nearly all files are in “many”, so it is open");
        let arrow = v.iter().find(|t| t.0 == "⏷" && (t.1.center().y - many.center().y).abs() < 10.0).unwrap().1.center();
        let v = settle(&mut app, click(arrow));
        assert!(find(&v, "deep").is_none() && app.folder.is_none());
        let v = settle(&mut app, click(arrow));
        assert_eq!(find(&v, "deep"), Some(deep));
        // A click on the name shows only this folder, the table stays where it is.
        let head = |v: &[(String, egui::Rect)]| v.iter().find(|t| t.0.starts_with("Name")).unwrap().1.top();
        let before = head(&v);
        let v = settle(&mut app, click(deep.center()));
        assert_eq!(app.rows(), 5);
        assert!((head(&v) - before).abs() < 0.1, "the table jumped");
        assert!((0..5).all(|r| app.path(r).unwrap().contains("\\deep\\")));
        // Together with a file type.
        app.picked = vec!["h".into()];
        app.resort();
        settle(&mut app, vec![]);
        assert_eq!(app.rows(), 2);
        app.picked.clear();
        app.resort();
        let v = settle(&mut app, vec![]);
        let back = v.iter().find(|t| t.0 == "Show all").unwrap().1.center();
        let v = settle(&mut app, click(back));
        assert_eq!(app.rows(), 37);
        // By size the other folder is on top.
        let v = settle(&mut app, click(find(&v, "Size").unwrap().center()));
        assert!(app.set.by_size);
        assert!(find(&v, "big").unwrap().top() < find(&v, "many").unwrap().top());
        let _ = std::fs::remove_dir_all(&base);
    }
}
