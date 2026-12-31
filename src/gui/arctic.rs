//! Arrangement of the window in the Arctic theme: one large search field, a side bar with places
//! and file types, everything rare in the filter panel. What it does is the same as in the
//! other themes; only `draw` decides which arrangement is shown.
use super::*;
use crate::theme::{chosen_text, panel, text};

/// Height of the large search field and of all other fields and buttons.
const BIG: f32 = 42.0;
const MID: f32 = 30.0;
/// Below this width the two fields under the large one stand below each other.
const NARROW: f32 = 760.0;

/// A setting that changes what is found. Each one that is on has a chip in the window.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Filter {
    Group,
    Date,
    Size,
    Types,
    Exclude,
    Flat,
    Hidden,
    Noise,
    NoDocs,
    Zip,
    Binary,
    Path,
}

impl Filter {
    /// Hides files, so it can be the reason for an empty list. The others find more.
    fn hides(self) -> bool {
        !matches!(self, Filter::Zip | Filter::Binary | Filter::Path)
    }
}

/// Text of a choice, or the own range as typed.
fn named(value: &str, list: &[(&str, &str)]) -> String {
    list.iter().find(|l| l.0 == value).map_or(value.trim(), |l| l.1).to_string()
}

type Choices = Vec<(&'static str, &'static str)>;

fn groups() -> Choices {
    expr::GROUPS.iter().map(|g| (g.1[0], t(g.2, g.3))).collect()
}

fn dates() -> Choices {
    expr::DATES.iter().map(|g| (g.0[0], t(g.1, g.2))).collect()
}

fn sizes() -> Choices {
    expr::SIZES.iter().map(|g| (g.0[0], t(g.2, g.3))).collect()
}

fn button(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>, wide: f32, tip: &str) -> bool {
    ui.add(egui::Button::new(text).min_size([wide, MID].into()).corner_radius(8.0)).on_hover_text(tip).clicked()
}

fn heading(ui: &mut egui::Ui, s: &str) {
    ui.label(RichText::new(s).size(12.0).strong().color(muted()));
}

/// One line of the side bar.
fn line(ui: &mut egui::Ui, on: bool, name: &str, count: Option<u64>) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size([ui.available_width(), 28.0].into(), egui::Sense::click());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if on || r.hovered() || r.has_focus() {
        p.rect_filled(rect, 7.0, if on { ui.visuals().selection.bg_fill } else { card() });
    }
    if r.has_focus() {
        p.rect_stroke(rect, 7.0, egui::Stroke::new(1.0_f32, accent()), egui::StrokeKind::Inside);
    }
    let c = rect.center().y;
    let mut end = rect.right() - 10.0;
    if let Some(n) = count {
        end = p.text([end, c].into(), egui::Align2::RIGHT_CENTER, num(n), FontId::proportional(13.0), muted()).left() - 8.0;
    }
    let left = egui::Rect::from_min_max(rect.min, [end, rect.max.y].into());
    p.with_clip_rect(left.intersect(ui.clip_rect())).text([rect.left() + 10.0, c].into(), egui::Align2::LEFT_CENTER, name, FontId::proportional(14.0), if on { chosen_text() } else { text() });
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, name));
    r
}

impl App {
    /// Everything that is set in the filter panel and is not the default, with its text.
    pub(super) fn active_filters(&self) -> Vec<(Filter, String)> {
        let s = &self.set;
        let mut v = vec![];
        let mut add = |on: bool, f: Filter, text: String| {
            if on {
                v.push((f, text));
            }
        };
        add(!self.group.is_empty(), Filter::Group, format!("{} {}", t("Art:", "Kind:"), named(&self.group, &groups())));
        add(!self.date.is_empty(), Filter::Date, format!("{} {}", t("Geändert:", "Modified:"), named(&self.date, &dates())));
        add(!self.size.is_empty(), Filter::Size, format!("{} {}", t("Größe:", "Size:"), named(&self.size, &sizes())));
        add(!self.types.is_empty(), Filter::Types, format!("{} {}", t("Nur:", "Only:"), self.types.trim()));
        add(!self.exclude.is_empty(), Filter::Exclude, format!("{} {}", t("Ohne:", "Without:"), self.exclude.trim()));
        add(self.flat, Filter::Flat, t("Ohne Unterordner", "No subfolders").into());
        add(s.hide_hidden, Filter::Hidden, t("Ohne versteckte", "Skip hidden").into());
        add(s.skip_noise, Filter::Noise, t("Ohne .git, target …", "Skip .git, target …").into());
        add(s.no_docs, Filter::NoDocs, t("Ohne Office/PDF", "No Office/PDF").into());
        add(s.in_zip, Filter::Zip, t("Auch Namen in ZIP", "Also names in ZIP").into());
        add(s.binary, Filter::Binary, t("Auch Binärdateien", "Also binary files").into());
        add(s.full_path, Filter::Path, t("Auch im Pfad", "Also in the path").into());
        v
    }

    /// Back to the default; the search starts again, contents too.
    pub(super) fn drop_filter(&mut self, f: Filter) {
        match f {
            Filter::Group => self.group.clear(),
            Filter::Date => self.date.clear(),
            Filter::Size => self.size.clear(),
            Filter::Types => self.types.clear(),
            Filter::Exclude => self.exclude.clear(),
            Filter::Flat => self.flat = false,
            Filter::Hidden => self.set.hide_hidden = false,
            Filter::Noise => self.set.skip_noise = false,
            Filter::NoDocs => self.set.no_docs = false,
            Filter::Zip => self.set.in_zip = false,
            Filter::Binary => self.set.binary = false,
            Filter::Path => self.set.full_path = false,
        }
        self.typed = Some(Instant::now());
        self.given = true;
    }

    pub(super) fn drop_filters(&mut self) {
        self.typed = Some(Instant::now());
        self.given = true;
        for (f, _) in self.active_filters() {
            self.drop_filter(f);
        }
    }

    /// Names the filters that can be the reason for an empty list.
    pub(super) fn blamed(&self) -> Option<String> {
        let kind = match self.kind {
            Kind::All => None,
            Kind::Files => Some(t("Nur Dateien", "Files only").to_string()),
            Kind::Folders => Some(t("Nur Ordner", "Folders only").to_string()),
        };
        let v: Vec<_> = kind.into_iter().chain(self.active_filters().into_iter().filter(|f| f.0.hides()).map(|f| f.1)).collect();
        (!v.is_empty()).then(|| format!("{} {}", t("Diese Filter blenden Dateien aus:", "These filters hide files:"), v.join("  ·  ")))
    }

    pub(super) fn arctic_top(&mut self, ctx: &egui::Context) {
        let mut now = false;
        let mut soon = false;
        egui::TopBottomPanel::top("arctic_top").frame(egui::Frame::new().fill(panel()).inner_margin(egui::Margin::symmetric(16, 14))).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = [10.0, 10.0].into();
            let bad = self.regex_errors();
            let wide = ui.available_width();
            line_of(ui, BIG, |ui| self.big_field(ui, bad[0].as_deref(), &mut now));
            let filter = 118.0;
            if wide >= NARROW {
                line_of(ui, MID, |ui| {
                    let each = ((wide - filter - 20.0) / 2.0).max(60.0);
                    self.name_field(ui, each, bad[1].as_deref(), &mut now, &mut soon);
                    self.place_field(ui, each, &mut now);
                    self.filter_button(ui, filter);
                });
            } else {
                line_of(ui, MID, |ui| self.name_field(ui, wide, bad[1].as_deref(), &mut now, &mut soon));
                line_of(ui, MID, |ui| {
                    self.place_field(ui, (wide - filter - 10.0).max(60.0), &mut now);
                    self.filter_button(ui, filter);
                });
            }
            line_of(ui, MID, |ui| self.chips(ui, &mut now, &mut soon));
            if let Some(e) = bad.iter().flatten().next() {
                ui.label(RichText::new(format!("{} {e}", t("Ungültiger regulärer Ausdruck:", "Invalid regular expression:"))).color(red()));
            } else if let Some(e) = &self.error {
                ui.label(RichText::new(e).color(red()));
            }
        });
        self.filter_panel(ctx, &mut now, &mut soon);
        self.go(ctx, now, soon);
    }

    fn big_field(&mut self, ui: &mut egui::Ui, bad: Option<&str>, now: &mut bool) {
        let tip = t("Text, der in den Dateien stehen soll. Leer lassen, um nur nach Namen zu suchen. Start mit Enter.", "Text that the files must contain. Leave empty to search by name only. Press Enter to start.");
        let hint = if self.set.content_regex { r"TODO|FIXME   \buart_\w+\(" } else { t("Wonach suchst du?", "What are you looking for?") };
        let wide = (ui.available_width() - 104.0 - 10.0).max(80.0);
        let look = Look { high: BIG, round: 12.0, font: 17.0, caption: t("Text in Dateien", "Text in files"), lens: true, quiet: true };
        let o = &mut self.set;
        let (r, hit) = ui
            .allocate_ui_with_layout([wide, BIG].into(), Layout::left_to_right(Align::Center), |ui| {
                search_box_as(ui, look, "content", &mut self.content, hint, tip, bad, [(&mut o.content_case, "Aa", case(), Key::C), (&mut o.content_word, "ab", word(), Key::W), (&mut o.content_regex, ".*", regex(), Key::R)])
            })
            .inner;
        if std::mem::take(&mut self.focus) {
            r.request_focus();
        }
        *now |= entered(ui, &r) || (hit && !self.content.is_empty());
        if self.searching() {
            if ui.add(egui::Button::new(t("Stopp", "Stop")).min_size([104.0, BIG].into()).corner_radius(12.0)).on_hover_text(t("Suche anhalten (Esc)", "Stop the search (Esc)")).clicked() {
                if let Some(s) = &self.search {
                    s.cancel();
                }
            }
        } else if crate::theme::primary_button_as(ui, t("Suchen", "Search"), BIG, 12.0).on_hover_text(t("Suche starten (Enter)", "Start the search (Enter)")).clicked() {
            *now = true;
        }
    }

    fn name_field(&mut self, ui: &mut egui::Ui, wide: f32, bad: Option<&str>, now: &mut bool, soon: &mut bool) {
        let tip = t("Teil des Namens, Platzhalter oder Suchbegriffe. Leer lassen für alle Dateien. F1 erklärt alle Möglichkeiten.", "Part of the name, wildcards or search terms. Leave empty for all files. F1 explains everything.");
        let hint = if self.set.name_regex { r"^fw_\d+\.(hex|bin)$" } else { t("*.hex  oder  bericht", "*.hex  or  report") };
        let look = Look { high: MID, round: 8.0, font: 14.0, caption: t("Datei / Endung", "File / extension"), lens: false, quiet: true };
        let o = &mut self.set;
        let (r, hit) = ui
            .allocate_ui_with_layout([wide, MID].into(), Layout::left_to_right(Align::Center), |ui| {
                search_box_as(ui, look, "name", &mut self.name, hint, tip, bad, [(&mut o.name_case, "Aa", case(), Key::C), (&mut o.name_word, "ab", word(), Key::W), (&mut o.name_regex, ".*", regex(), Key::R)])
            })
            .inner;
        *soon |= r.changed() || hit;
        *now |= entered(ui, &r);
    }

    fn place_field(&mut self, ui: &mut egui::Ui, wide: f32, now: &mut bool) {
        let tip = t("Ordner oder Laufwerke, mehrere mit ; trennen. Ein Ordner lässt sich auch ins Fenster ziehen.", "Folders or drives, separate several with ; – you can also drop a folder on the window.");
        let look = Look { high: MID, round: 8.0, font: 14.0, caption: t("Suchen in", "Search in"), lens: false, quiet: true };
        let (r, _) = ui
            .allocate_ui_with_layout([wide, MID].into(), Layout::left_to_right(Align::Center), |ui| {
                search_box_as(ui, look, "roots", &mut self.set.roots, t("D:\\projekte", "D:\\projects"), tip, None, [])
            })
            .inner;
        *now |= entered(ui, &r);
    }

    fn filter_button(&mut self, ui: &mut egui::Ui, wide: f32) {
        let n = self.active_filters().len();
        let text = if n > 0 { RichText::new(format!("{} ({n}) ⏷", t("Filter", "Filters"))).color(chosen_text()) } else { RichText::new(format!("{} ⏷", t("Filter", "Filters"))) };
        let r = ui.add(egui::Button::new(text).selected(self.filter_open).min_size([wide, MID].into()).corner_radius(8.0)).on_hover_text(t("Art, Datum, Größe, Ausschließen und weitere Optionen", "Kind, date, size, exclude and more options"));
        if r.clicked() {
            self.filter_open = !self.filter_open;
        }
        self.filter_at = r.rect;
    }

    /// Files or folders, then the filters that are on. The line is always there, so nothing moves.
    fn chips(&mut self, ui: &mut egui::Ui, now: &mut bool, soon: &mut bool) {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            self.menu(ui, now);
            self.history(ui, now);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (k, s, tip) in [
                    (Kind::All, t("Alles", "All"), t("Dateien und Ordner", "Files and folders")),
                    (Kind::Files, t("Dateien", "Files"), t("Nur Dateien", "Files only")),
                    (Kind::Folders, t("Ordner", "Folders"), t("Nur Ordner", "Folders only")),
                ] {
                    *soon |= ui.selectable_value(&mut self.kind, k, s).on_hover_text(tip).changed();
                }
                ui.add_space(10.0);
                let active = self.active_filters();
                let mut gone = None;
                for (i, (f, s)) in active.iter().enumerate() {
                    let left = active.len() - i;
                    let short: String = if s.chars().count() > 28 { s.chars().take(27).chain(['…']).collect() } else { s.clone() };
                    let text = RichText::new(format!("{short}  ×")).size(13.0).color(chosen_text());
                    let need = ui.fonts(|x| x.layout_no_wrap(format!("{short}  ×"), FontId::proportional(13.0), text_color()).size().x) + 20.0;
                    // What does not fit is counted; the panel shows it.
                    if ui.available_width() < need + if left > 1 { 52.0 } else { 0.0 } {
                        if ui.add(egui::Button::new(RichText::new(format!("+{left}")).size(13.0).color(chosen_text())).frame(false)).on_hover_text(active[i..].iter().map(|a| a.1.as_str()).collect::<Vec<_>>().join("\n")).clicked() {
                            self.filter_open = true;
                        }
                        break;
                    }
                    let b = egui::Button::new(text).fill(ui.visuals().selection.bg_fill).stroke(egui::Stroke::NONE).corner_radius(12.0).min_size([0.0, 24.0].into());
                    if ui.add(b).on_hover_text(format!("{s}\n{}", t("Klick hebt diesen Filter auf", "Click to remove this filter"))).clicked() {
                        gone = Some(*f);
                    }
                }
                if let Some(f) = gone {
                    self.drop_filter(f);
                }
            });
        });
    }

    /// All rare options in one place. Esc or a click beside it closes it.
    fn filter_panel(&mut self, ctx: &egui::Context, now: &mut bool, soon: &mut bool) {
        if !self.filter_open {
            return;
        }
        let screen = ctx.screen_rect();
        let wide = 560.0_f32.min(screen.width() - 24.0);
        let at = egui::pos2((self.filter_at.right() - wide).max(12.0), self.filter_at.bottom() + 6.0);
        let high = (screen.bottom() - at.y - 40.0).max(80.0);
        let area = egui::Area::new(egui::Id::new("filter_panel")).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(16).show(ui, |ui| {
                ui.set_width(wide - 34.0);
                egui::ScrollArea::vertical().max_height(high).min_scrolled_height(high).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = [6.0, 6.0].into();
                    ui.set_width(ui.available_width());
                    *soon |= choice(ui, t("Art", "Kind"), &mut self.group, &groups(), None, now);
                    *soon |= choice(ui, t("Geändert", "Modified"), &mut self.date, &dates(), Some(t("1.6.2026..30.6.2026", "2026-06-01..2026-06-30")), now);
                    *soon |= choice(ui, t("Größe", "Size"), &mut self.size, &sizes(), Some("10MB..50MB"), now);
                    heading(ui, t("Namen", "Names"));
                    for (id, caption, text, hint, tip) in [
                        ("types", t("Nur Endungen", "Only extensions"), &mut self.types, "c;h;hex", t("Nur diese Dateiendungen, mit ; getrennt, z. B. c;h;hex", "Only these file extensions, separated by ; – e.g. c;h;hex")),
                        (
                            "exclude",
                            t("Ausschließen", "Exclude"),
                            &mut self.exclude,
                            "*.log; map; package-lock.json; build\\",
                            t(
                                "Diese Dateien weglassen, mit ; getrennt: Endung (log), Name (package-lock.json), Muster (*.min.js) oder Ordner (build\\). Gilt auch für die Textsuche.",
                                "Leave these files out, separated by ; – extension (log), name (package-lock.json), pattern (*.min.js) or folder (build\\). Also applies to the text search.",
                            ),
                        ),
                    ] {
                        let (r, _) = search_box_as(ui, Look { high: MID, round: 8.0, font: 14.0, caption, lens: false, quiet: true }, id, text, hint, tip, None, []);
                        *soon |= r.changed();
                        *now |= entered(ui, &r);
                    }
                    ui.add_space(6.0);
                    heading(ui, t("Suchen", "Search"));
                    let (mut sub, mut docs) = (!self.flat, !self.set.no_docs);
                    let half = (ui.available_width() - 12.0) / 2.0;
                    egui::Grid::new("options").num_columns(2).min_col_width(half.min(250.0)).spacing([12.0, 8.0]).show(ui, |ui| {
                        *soon |= ui.checkbox(&mut sub, t("Unterordner", "Subfolders")).on_hover_text(t("Auch in allen Unterordnern suchen", "Search in all subfolders too")).changed();
                        ui.checkbox(&mut docs, t("Text in Office/PDF", "Text in Office/PDF")).on_hover_text(t("Text in Word-, Excel-, PowerPoint-, OpenDocument- und PDF-Dateien lesen", "Read the text of Word, Excel, PowerPoint, OpenDocument and PDF files"));
                        ui.end_row();
                        *soon |= ui.checkbox(&mut self.set.full_path, t("Name auch im Pfad", "Name also in the path")).on_hover_text(t("Auch im Ordnerpfad suchen, nicht nur im Namen", "Search in the folder path too, not only in the name")).changed();
                        ui.checkbox(&mut self.set.binary, t("Text in Binärdateien", "Text in binary files")).on_hover_text(t("Auch Binärdateien durchsuchen (langsamer)", "Also search binary files (slower)"));
                        ui.end_row();
                        *soon |= ui.checkbox(&mut self.set.in_zip, t("Namen in ZIP-Archiven", "Names in ZIP archives")).on_hover_text(t("Auch Dateinamen innerhalb von ZIP-Dateien finden", "Also find filenames inside ZIP files")).changed();
                        *soon |= ui.checkbox(&mut self.set.hide_hidden, t("Ohne versteckte", "Skip hidden")).on_hover_text(t("Versteckte Dateien und Systemdateien auslassen", "Leave out hidden and system files")).changed();
                        ui.end_row();
                        *soon |= ui.checkbox(&mut self.set.skip_noise, t("Ohne .git, target …", "Skip .git, target …")).on_hover_text(".git, node_modules, target, __pycache__, .venv, .vs, .gradle, .pio, $Recycle.Bin").changed();
                        ui.end_row();
                    });
                    (self.flat, self.set.no_docs) = (!sub, !docs);
                    ui.add_space(8.0);
                    line_of(ui, MID, |ui| {
                        if ui.add_enabled(!self.active_filters().is_empty(), egui::Button::new(t("Alle Filter löschen", "Clear all filters")).min_size([0.0, MID].into()).corner_radius(8.0)).on_hover_text(t("Alles in diesem Feld zurücksetzen", "Reset everything in this panel")).clicked() {
                            self.drop_filters();
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button(ui, t("Schließen", "Close"), 80.0, "Esc") {
                                self.filter_open = false;
                            }
                        });
                    });
                });
            });
        });
        let beside = ctx.input(|i| i.pointer.any_click() && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !self.filter_at.contains(p)));
        if beside {
            self.filter_open = false;
        }
    }

    /// Places to search and the file types of the hits. Always there, so the table stays in place.
    pub(super) fn arctic_side(&mut self, ctx: &egui::Context) {
        let mut now = false;
        let mut click = None;
        let mut out = None;
        let start = (ctx.screen_rect().width() * 0.2).clamp(150.0, 210.0);
        egui::SidePanel::left("arctic_side").resizable(true).default_width(start).width_range(130.0..=320.0).frame(egui::Frame::new().fill(panel()).inner_margin(egui::Margin::symmetric(10, 12))).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                heading(ui, t("Orte", "Places"));
                ui.add_space(2.0);
                let here = self.set.roots.trim().to_string();
                let all = self.drives.join("; ");
                let same = |a: &str, b: &str| a.trim_end_matches(['\\', '/']).eq_ignore_ascii_case(b.trim_end_matches(['\\', '/']));
                let mut go = None;
                if !here.is_empty() && here != all && !self.drives.iter().any(|d| same(d, &here)) {
                    let name = here.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(&here).to_string();
                    let name = if here.contains(';') { t("Mehrere Orte", "Several places").to_string() } else { name };
                    if line(ui, true, &name, None).on_hover_text(&here).clicked() {
                        go = Some(here.clone());
                    }
                }
                for d in &self.drives {
                    let tip = format!("{} {}", t("Ganzes Laufwerk durchsuchen:", "Search the whole drive"), &d[..2]);
                    if line(ui, same(d, &here), &format!("{} {}", t("Laufwerk", "Drive"), &d[..2]), None).on_hover_text(tip).clicked() {
                        go = Some(d.clone());
                    }
                }
                if self.drives.len() > 1 && line(ui, here == all, t("Alle Laufwerke", "All drives"), None).on_hover_text(t("Alle Laufwerke durchsuchen", "Search all drives")).clicked() {
                    go = Some(all.clone());
                }
                if line(ui, false, t("Ordner wählen …", "Choose folder …"), None).on_hover_text(t("Ordner auswählen", "Choose a folder")).clicked() {
                    go = rfd::FileDialog::new().pick_folder().map(|p| p.to_string_lossy().into_owned());
                }
                if let Some(g) = go {
                    self.set.roots = g;
                    now = true;
                }
                ui.add_space(14.0);
                ui.label(RichText::new(t("Dateitypen", "File types")).size(12.0).strong().color(muted())).on_hover_text(t("Klick filtert, Strg+Klick wählt mehrere, Rechtsklick schließt aus", "Click filters, Ctrl+click picks several, right-click excludes"));
                ui.add_space(2.0);
                if self.hits.is_empty() || self.facets.is_empty() {
                    ui.label(RichText::new(t("Erscheinen nach der Suche", "Shown after a search")).size(13.0).color(muted()));
                    return;
                }
                if line(ui, self.picked.is_empty(), t("Alle Typen", "All types"), Some(self.hits.len() as u64)).clicked() {
                    click = Some(None);
                }
                // Only the visible types are drawn: there can be thousands.
                let high = 30.0;
                let top = ui.cursor().top();
                let (rect, _) = ui.allocate_exact_size([ui.available_width(), high * self.facets.len() as f32].into(), egui::Sense::hover());
                let seen = ui.clip_rect();
                let from = (((seen.top() - top) / high).floor().max(0.0) as usize).min(self.facets.len());
                let to = (((seen.bottom() - top) / high).ceil().max(0.0) as usize).min(self.facets.len());
                let part = egui::Rect::from_min_max([rect.left(), top + from as f32 * high].into(), [rect.right(), top + to.max(from) as f32 * high].into());
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(part).id_salt("types"));
                ui.skip_ahead_auto_ids(from);
                for (k, n) in &self.facets[from..to.max(from)] {
                    let name = match k.as_str() {
                        "/" => t("Ordner", "Folders").to_string(),
                        "" => t("ohne Endung", "no extension").to_string(),
                        k => format!(".{k}"),
                    };
                    let r = line(&mut ui, self.picked.contains(k), &name, Some(*n));
                    if r.clicked() {
                        click = Some(Some(k.clone()));
                    }
                    if !matches!(k.as_str(), "" | "/") {
                        r.context_menu(|ui| {
                            if ui.button(format!("{} {name}", t("Ausschließen:", "Exclude"))).clicked() {
                                out = Some(k.clone());
                                ui.close_menu();
                            }
                        });
                    }
                }
            });
        });
        self.type_clicked(ctx, click, out);
        self.go(ctx, now, false);
    }
}

fn text_color() -> Color32 {
    text()
}

fn line_of(ui: &mut egui::Ui, high: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout([ui.available_width(), high].into(), Layout::left_to_right(Align::Center), add);
}

/// One filter with all its choices in view, and an own range where that makes sense.
fn choice(ui: &mut egui::Ui, title: &str, value: &mut String, list: &[(&str, &str)], range: Option<&str>, now: &mut bool) -> bool {
    let mut changed = false;
    line_of(ui, if range.is_some() { 26.0 } else { 16.0 }, |ui| {
        heading(ui, title);
        let Some(hint) = range else { return };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // A choice from the list is marked below; only an own range is shown here.
            let mut own = if list.iter().any(|l| l.0 == value) { String::new() } else { value.clone() };
            let look = Look { high: 26.0, round: 7.0, font: 14.0, caption: t("Eigener Bereich", "Own range"), lens: false, quiet: true };
            let wide = 330.0_f32.min(ui.available_width());
            let (r, _) = ui.allocate_ui_with_layout([wide, 26.0].into(), Layout::left_to_right(Align::Center), |ui| search_box_as(ui, look, title, &mut own, hint, hint, None, [])).inner;
            if r.changed() {
                *value = own;
                changed = true;
            }
            *now |= entered(ui, &r);
        });
    });
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(value.is_empty(), t("Beliebig", "Any")).clicked() {
            value.clear();
            changed = true;
        }
        for (word, label) in list {
            if ui.selectable_label(value == word, *label).clicked() {
                *value = word.to_string();
                changed = true;
            }
        }
    });
    ui.add_space(8.0);
    changed
}

fn word() -> &'static str {
    t("Nur ganze Wörter (Alt+W)", "Match whole word (Alt+W)")
}
fn case() -> &'static str {
    t("Groß-/Kleinschreibung beachten (Alt+C)", "Match case (Alt+C)")
}
fn regex() -> &'static str {
    t("Regulären Ausdruck verwenden (Alt+R)", "Use regular expression (Alt+R)")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Window {
        ctx: egui::Context,
        app: App,
        size: egui::Vec2,
        time: f64,
    }

    impl Window {
        fn new(size: [f32; 2]) -> Window {
            let ctx = egui::Context::default();
            let base = std::env::temp_dir().join(format!("findcraft-arctic-{}", std::process::id()));
            // `shot` keeps own settings and the update check out of it. No theme here: it is one for all tests.
            let start = Start { folder: Some(base.join("none").display().to_string()), shot: Some(base.join("x.png")), ..Default::default() };
            Window { app: App::new(&ctx, start), ctx, size: size.into(), time: 0.0 }
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> Vec<egui::epaint::ClippedShape> {
            self.time += 0.05;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)), time: Some(self.time), events, ..Default::default() };
            let app = &mut self.app;
            self.ctx
                .run(input, |ctx| {
                    app.keys(ctx);
                    app.arctic_top(ctx);
                    app.status(ctx);
                    app.arctic_side(ctx);
                    egui::CentralPanel::default().show(ctx, |ui| app.table(ui));
                })
                .shapes
        }

        /// Every text in the window with its place.
        fn texts(&mut self) -> Vec<(String, egui::Rect, egui::Rect)> {
            fn walk(s: &egui::Shape, clip: egui::Rect, v: &mut Vec<(String, egui::Rect, egui::Rect)>) {
                match s {
                    egui::Shape::Vec(l) => l.iter().for_each(|s| walk(s, clip, v)),
                    egui::Shape::Text(t) => v.push((t.galley.text().to_string(), t.visual_bounding_rect(), clip)),
                    _ => {}
                }
            }
            let mut v = vec![];
            for s in self.frame(vec![]) {
                walk(&s.shape, s.clip_rect, &mut v);
            }
            v
        }

        fn click(&mut self, at: egui::Pos2) {
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.frame(vec![button(true)]);
            self.frame(vec![button(false)]);
            self.frame(vec![]);
        }

        fn key(&mut self, key: Key) {
            self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
            self.frame(vec![]);
        }
    }

    /// Whatever is not the default has a chip, and its × brings the default back.
    #[test]
    fn every_option_is_visible_and_can_be_removed() {
        let mut w = Window::new([1280.0, 820.0]);
        assert!(w.app.active_filters().is_empty());
        let plain = serde_json::to_value(w.app.new_query(vec![])).unwrap();
        let a = &mut w.app;
        (a.group, a.date, a.size) = ("document".into(), "today".into(), "10MB..50MB".into());
        (a.types, a.exclude, a.flat) = ("c;h".into(), "*.log".into(), true);
        let s = &mut a.set;
        (s.hide_hidden, s.skip_noise, s.no_docs, s.in_zip, s.binary, s.full_path) = (true, true, true, true, true, true);
        // A new field of the query that is neither here nor in the fields on top is noticed.
        let full = serde_json::to_value(w.app.new_query(vec![])).unwrap();
        let on_top = ["name", "content", "kind", "scope", "name_regex", "name_case", "name_word", "content_regex", "content_case", "content_word"];
        for (k, v) in plain.as_object().unwrap() {
            assert!(on_top.contains(&k.as_str()) || full[k] != *v, "{k} has no filter");
        }
        assert_eq!(w.app.active_filters().len(), 12);
        for (f, _) in w.app.active_filters() {
            let n = w.app.active_filters().len();
            w.app.drop_filter(f);
            assert_eq!(w.app.active_filters().len(), n - 1, "{f:?}");
            assert!(w.app.typed.is_some() && w.app.given);
        }
        assert_eq!(serde_json::to_value(w.app.new_query(vec![])).unwrap(), plain);
    }

    /// Filters move nothing: the table starts at the same place with none and with all of them.
    #[test]
    fn filters_do_not_move_the_window() {
        for size in [[1280.0, 820.0], [600.0, 457.0]] {
            let mut w = Window::new(size);
            w.frame(vec![]);
            let top = |w: &mut Window| w.texts().into_iter().find(|t| t.0 == "Places").unwrap().1.top();
            let before = top(&mut w);
            w.app.set.hide_hidden = true;
            w.app.exclude = "*.log; build\\; package-lock.json; *.min.js; *.map".into();
            (w.app.date, w.app.size, w.app.group) = ("today".into(), "large".into(), "picture".into());
            w.frame(vec![]);
            assert_eq!(top(&mut w), before);
        }
    }

    /// Buttons stay inside the window and do not cover each other, also in the smallest one.
    #[test]
    fn everything_fits() {
        for size in [[1280.0, 820.0], [900.0, 600.0], [600.0, 457.0]] {
            let mut w = Window::new(size);
            w.app.exclude = "*.log; build\\; package-lock.json; *.min.js; *.map".into();
            (w.app.date, w.app.size, w.app.group) = ("today".into(), "large".into(), "picture".into());
            for _ in 0..3 {
                w.frame(vec![]);
            }
            let texts = w.texts();
            let mut seen: Vec<(String, egui::Rect)> = vec![];
            for want in ["Search", "Filters (4) ⏷", "All", "Files", "Folders", "History", "Menu"] {
                let (_, r, clip) = texts.iter().find(|t| t.0 == want).unwrap_or_else(|| panic!("{want} is missing at {size:?}"));
                assert!(clip.contains_rect(*r) && r.right() < size[0], "{want} is cut at {size:?}");
                for (other, o) in &seen {
                    assert!(!o.intersects(*r), "{want} covers {other} at {size:?}");
                }
                seen.push((want.into(), *r));
            }
        }
    }

    /// Open, choose, Esc closes only the panel, a click beside it too.
    #[test]
    fn filter_panel_opens_and_closes() {
        let mut w = Window::new([1280.0, 820.0]);
        w.frame(vec![]);
        w.frame(vec![]);
        let button = w.app.filter_at.center();
        w.click(button);
        assert!(w.app.filter_open);
        w.frame(vec![]);
        let at = |w: &mut Window, s: &str| w.texts().into_iter().find(|t| t.0 == s).unwrap_or_else(|| panic!("{s} is missing")).1.center();
        let p = at(&mut w, "Pictures");
        w.click(p);
        assert!(w.app.filter_open && !w.app.group.is_empty());
        let p = at(&mut w, "Skip hidden");
        w.click(p);
        assert!(w.app.filter_open && w.app.set.hide_hidden);
        w.key(Key::Escape);
        assert!(!w.app.filter_open);
        w.click(button);
        assert!(w.app.filter_open);
        w.click([400.0, 500.0].into());
        assert!(!w.app.filter_open);
        // The × of a chip removes the filter.
        let p = at(&mut w, "Skip hidden  ×");
        w.click(p);
        assert!(!w.app.set.hide_hidden && !w.app.group.is_empty());
    }

    /// An empty list names the filters that hide files.
    #[test]
    fn empty_list_names_the_filters() {
        let mut w = Window::new([1280.0, 820.0]);
        assert_eq!(w.app.blamed(), None);
        w.app.set.in_zip = true;
        assert_eq!(w.app.blamed(), None);
        w.app.set.skip_noise = true;
        w.app.kind = Kind::Folders;
        let s = w.app.blamed().unwrap();
        assert!(s.contains("Folders only") && s.contains(".git") && !s.contains("ZIP"), "{s}");
    }
}
