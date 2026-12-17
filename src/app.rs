use crate::doc::{self, Cell, Doc, Quality, Style};
use crate::i18n::{Lang, Status};
use crate::layout::{Dir, Divider, Node, R};
use crate::templates;
use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Vec2,
};
use image::RgbaImage;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

const PROXY_MAX: u32 = 2048;
const THUMB_MAX: u32 = 160;
const ACCENT: Color32 = Color32::from_rgb(0x3b, 0x82, 0xf6);

/// Canvas aspect ratios (width / height). Names are in `i18n::Tr::aspects`, in the same order
const ASPECTS: [f32; 8] = [1.0, 4.0 / 5.0, 3.0 / 4.0, 2.0 / 3.0, 9.0 / 16.0, 4.0 / 3.0, 3.0 / 2.0, 16.0 / 9.0];

#[derive(Clone)]
struct Photo {
    path: PathBuf,
    proxy: Arc<RgbaImage>,
    thumb: TextureHandle,
    orig: (u32, u32),
}

/// State restored by undo/redo. Photos are Arcs and texture handles, so cloning is cheap
#[derive(Clone)]
struct Snapshot {
    doc: Doc,
    photos: Vec<Photo>,
    current_template: Option<usize>,
    aspect_idx: usize,
}

impl PartialEq for Snapshot {
    fn eq(&self, o: &Self) -> bool {
        self.doc == o.doc
            && self.current_template == o.current_template
            && self.aspect_idx == o.aspect_idx
            && self.photos.len() == o.photos.len()
            && self.photos.iter().zip(&o.photos).all(|(a, b)| Arc::ptr_eq(&a.proxy, &b.proxy))
    }
}

const HISTORY_MAX: usize = 200;
/// Idle time after which a run of changes (e.g. wheel zoom) becomes one history entry
const HISTORY_IDLE: f64 = 0.4;

enum Msg {
    Loaded { path: PathBuf, proxy: RgbaImage, orig: (u32, u32), target: Option<usize> },
    LoadFailed { path: PathBuf, err: String },
    BatchDone,
    Exported(Result<PathBuf, String>),
}

enum Drag {
    Divider { path: Vec<usize>, index: usize, dir: Dir, avail: f32 },
    Cell { idx: usize, start: Cell, swapping: bool },
}

#[derive(PartialEq, Clone, Copy)]
enum Format {
    Png,
    Jpeg,
}

pub struct App {
    doc: Doc,
    photos: Vec<Photo>,
    templates: Vec<Node>,
    template_count: usize,
    current_template: Option<usize>,
    aspect_idx: usize,

    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    loading: usize,
    exporting: bool,
    status: Status,
    lang: Lang,

    preview: Option<TextureHandle>,
    preview_size: [usize; 2],
    dirty: bool,

    selected: Option<usize>,
    drag: Option<Drag>,

    /// State already committed to history. If the current state differs, there are uncommitted changes
    committed: Option<Snapshot>,
    /// State as of the previous frame, and when it last changed
    last_seen: Option<(Snapshot, f64)>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,

    export_long: u32,
    export_format: Format,
    jpeg_quality: u8,

    /// For debugging: RIKKA_SCREENSHOT=path saves a screenshot after startup and exits
    screenshot: Option<PathBuf>,
    frames: u32,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::fonts::setup(&cc.egui_ctx);
        let templates = templates::all();
        let start = templates.iter().position(|t| t.leaf_count() == 4).unwrap_or(0);
        let layout = templates[start].clone();
        let n = layout.leaf_count();
        let (tx, rx) = channel();
        let mut app = Self {
            doc: Doc {
                layout,
                cells: vec![Cell::empty(); n],
                style: Style { aspect: 1.0, spacing: 0.015, margin: 0.015, radius: 0.0, bg: [255, 255, 255, 255] },
            },
            photos: Vec::new(),
            templates,
            template_count: n,
            current_template: Some(start),
            aspect_idx: 0,
            tx,
            rx,
            loading: 0,
            exporting: false,
            status: Status::Welcome,
            lang: Lang::load(),
            preview: None,
            preview_size: [0, 0],
            dirty: true,
            selected: None,
            drag: None,
            committed: None,
            last_seen: None,
            undo: Vec::new(),
            redo: Vec::new(),
            export_long: 3000,
            export_format: Format::Png,
            jpeg_quality: 92,
            screenshot: std::env::var_os("RIKKA_SCREENSHOT").map(PathBuf::from),
            frames: 0,
        };
        // Load photos passed as command-line arguments
        let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
        app.load_paths(&cc.egui_ctx, paths, None);
        app
    }

    // ---------- Loading photos ----------

    fn load_paths(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>, target: Option<usize>) {
        if paths.is_empty() {
            return;
        }
        self.loading += paths.len();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Decode in parallel but send in selection order, so cell assignment is stable
            std::thread::scope(|s| {
                let handles: Vec<_> = paths
                    .iter()
                    .map(|p| {
                        s.spawn(move || {
                            let img = doc::load_oriented(p)?;
                            let orig = img.dimensions();
                            let proxy = if orig.0.max(orig.1) > PROXY_MAX {
                                image::DynamicImage::ImageRgba8(img).thumbnail(PROXY_MAX, PROXY_MAX).into_rgba8()
                            } else {
                                img
                            };
                            Ok::<_, String>((proxy, orig))
                        })
                    })
                    .collect();
                for (i, (h, path)) in handles.into_iter().zip(paths.iter()).enumerate() {
                    let msg = match h.join().unwrap_or_else(|_| Err("decode panicked".into())) {
                        Ok((proxy, orig)) => Msg::Loaded {
                            path: path.clone(),
                            proxy,
                            orig,
                            target: if i == 0 { target } else { None },
                        },
                        Err(err) => Msg::LoadFailed { path: path.clone(), err },
                    };
                    let _ = tx.send(msg);
                    ctx.request_repaint();
                }
            });
            let _ = tx.send(Msg::BatchDone);
            ctx.request_repaint();
        });
    }

    fn pick_photos(&mut self, ctx: &egui::Context, target: Option<usize>) {
        let t = self.lang.t();
        let dlg = rfd::FileDialog::new()
            .set_title(t.dlg_pick)
            .add_filter(t.dlg_images, &["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff"]);
        let paths = if target.is_some() { dlg.pick_file().map(|p| vec![p]) } else { dlg.pick_files() };
        if let Some(paths) = paths {
            self.load_paths(ctx, paths, target);
        }
    }

    fn handle_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Loaded { path, proxy, orig, target } => {
                    self.loading = self.loading.saturating_sub(1);
                    let thumb_img = image::DynamicImage::ImageRgba8(proxy.clone()).thumbnail(THUMB_MAX, THUMB_MAX);
                    let thumb = ctx.load_texture(
                        format!("thumb-{}", self.photos.len()),
                        to_color_image(&thumb_img.into_rgba8()),
                        TextureOptions::LINEAR,
                    );
                    let id = self.photos.len();
                    self.photos.push(Photo { path, proxy: Arc::new(proxy), thumb, orig });
                    let slot = target
                        .filter(|&t| t < self.doc.cells.len())
                        .or_else(|| self.doc.cells.iter().position(|c| c.photo.is_none()));
                    if let Some(s) = slot {
                        self.doc.cells[s] = Cell::with_photo(id);
                        self.dirty = true;
                    }
                }
                Msg::LoadFailed { path, err } => {
                    self.loading = self.loading.saturating_sub(1);
                    self.status = Status::LoadFailed { name: file_name(&path), err };
                }
                Msg::BatchDone => {
                    if self.loading == 0 && !matches!(self.status, Status::LoadFailed { .. }) {
                        self.status = Status::PhotoCount(self.photos.len());
                    }
                }
                Msg::Exported(res) => {
                    self.exporting = false;
                    self.status = match res {
                        Ok(p) => Status::Exported(p),
                        Err(e) => Status::ExportFailed(e),
                    };
                }
            }
        }
    }

    // ---------- Layout ----------

    fn apply_template(&mut self, idx: usize) {
        let layout = self.templates[idx].clone();
        let n = layout.leaf_count();
        // Carry over filled cells in order, then fill what's left with unused photos
        let mut filled: Vec<Cell> = self.doc.cells.iter().copied().filter(|c| c.photo.is_some()).collect();
        let used: Vec<usize> = filled.iter().filter_map(|c| c.photo).collect();
        filled.extend((0..self.photos.len()).filter(|p| !used.contains(p)).map(Cell::with_photo));
        filled.resize(n.max(filled.len()), Cell::empty());
        filled.truncate(n);
        self.doc.layout = layout;
        self.doc.cells = filled;
        self.current_template = Some(idx);
        self.selected = None;
        self.dirty = true;
    }

    fn assign_photo(&mut self, photo: usize) {
        let slot = self
            .selected
            .or_else(|| self.doc.cells.iter().position(|c| c.photo.is_none()));
        if let Some(s) = slot {
            self.doc.cells[s] = Cell::with_photo(photo);
            self.selected = Some(s);
            self.dirty = true;
        }
    }

    /// Remove a photo from the list. Cells using it become empty and later photo ids shift down
    fn remove_photo(&mut self, pid: usize) {
        if pid >= self.photos.len() {
            return;
        }
        self.photos.remove(pid);
        for c in &mut self.doc.cells {
            match c.photo {
                Some(p) if p == pid => *c = Cell::empty(),
                Some(p) if p > pid => c.photo = Some(p - 1),
                _ => {}
            }
        }
        self.drag = None;
        self.dirty = true;
        self.status = Status::PhotoCount(self.photos.len());
    }

    // ---------- Undo / Redo ----------

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            doc: self.doc.clone(),
            photos: self.photos.clone(),
            current_template: self.current_template,
            aspect_idx: self.aspect_idx,
        }
    }

    fn restore(&mut self, s: Snapshot) {
        self.doc = s.doc.clone();
        self.photos = s.photos.clone();
        self.current_template = s.current_template;
        self.aspect_idx = s.aspect_idx;
        self.template_count = self.doc.layout.leaf_count();
        self.selected = self.selected.filter(|&i| i < self.doc.cells.len());
        self.drag = None;
        self.dirty = true;
        self.last_seen = None;
        self.committed = Some(s);
    }

    /// Push any uncommitted change onto the history
    fn commit_history(&mut self) {
        let cur = self.snapshot();
        match &mut self.committed {
            Some(c) if *c != cur => {
                self.undo.push(std::mem::replace(c, cur));
                if self.undo.len() > HISTORY_MAX {
                    self.undo.remove(0);
                }
                self.redo.clear();
            }
            Some(_) => {}
            None => self.committed = Some(cur),
        }
    }

    /// Called every frame. Commits changes to history once the interaction settles
    fn track_history(&mut self, ctx: &egui::Context) {
        let cur = self.snapshot();
        let Some(committed) = &self.committed else {
            self.committed = Some(cur);
            return;
        };
        if *committed == cur {
            self.last_seen = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        let changed_at = match &self.last_seen {
            Some((s, t)) if *s == cur => *t,
            _ => now,
        };
        self.last_seen = Some((cur, changed_at));
        let busy = self.drag.is_some() || self.loading > 0 || ctx.input(|i| i.pointer.any_down());
        if !busy && now - changed_at >= HISTORY_IDLE {
            self.commit_history();
            self.last_seen = None;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(HISTORY_IDLE));
        }
    }

    fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.committed.as_ref().is_some_and(|c| *c != self.snapshot())
    }

    fn undo(&mut self) {
        self.commit_history();
        if let Some(prev) = self.undo.pop() {
            self.redo.push(self.snapshot());
            self.restore(prev);
            self.status = Status::Undone;
        }
    }

    fn redo(&mut self) {
        self.commit_history();
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.snapshot());
            self.restore(next);
            self.status = Status::Redone;
        }
    }

    fn history_shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        if ctx.egui_wants_keyboard_input() || self.drag.is_some() {
            return;
        }
        let redo = ctx.input_mut(|i| {
            i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z))
                || i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Y))
        });
        if redo {
            self.redo();
        } else if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Z))) {
            self.undo();
        }
    }

    // ---------- Export ----------

    fn export(&mut self, ctx: &egui::Context) {
        let (default_name, ext) = match self.export_format {
            Format::Png => ("collage.png", "png"),
            Format::Jpeg => ("collage.jpg", "jpg"),
        };
        let Some(mut path) = rfd::FileDialog::new()
            .set_title(self.lang.t().dlg_export)
            .set_file_name(default_name)
            .add_filter(if ext == "png" { "PNG" } else { "JPEG" }, &[ext])
            .save_file()
        else {
            return;
        };
        let format = match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()) {
            Some(e) if e == "png" => Format::Png,
            Some(e) if e == "jpg" || e == "jpeg" => Format::Jpeg,
            _ => {
                path.set_extension(ext);
                self.export_format
            }
        };
        let (w, h) = self.export_size();
        let doc = self.doc.clone();
        let paths: Vec<PathBuf> = self.photos.iter().map(|p| p.path.clone()).collect();
        let quality = self.jpeg_quality;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.exporting = true;
        self.status = Status::Exporting(w, h);
        std::thread::spawn(move || {
            let res = export_job(&doc, &paths, w, h, format, quality, &path).map(|_| path);
            let _ = tx.send(Msg::Exported(res));
            ctx.request_repaint();
        });
    }

    fn export_size(&self) -> (u32, u32) {
        let a = self.doc.style.aspect;
        let long = self.export_long as f32;
        if a >= 1.0 { (long as u32, (long / a).round() as u32) } else { ((long * a).round() as u32, long as u32) }
    }

    // ---------- UI ----------

    fn left_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let t = self.lang.t();
        ui.heading(t.layout);
        ui.horizontal_wrapped(|ui| {
            ui.label(t.count);
            for n in 1..=9 {
                if ui.selectable_label(self.template_count == n, n.to_string()).clicked() {
                    self.template_count = n;
                }
            }
        });
        ui.add_space(4.0);
        let aspect = self.doc.style.aspect;
        let mut clicked = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for (i, t) in self.templates.iter().enumerate() {
                if t.leaf_count() != self.template_count {
                    continue;
                }
                let selected = self.current_template == Some(i);
                if template_button(ui, t, aspect, selected).clicked() {
                    clicked = Some(i);
                }
            }
        });
        if let Some(i) = clicked {
            self.apply_template(i);
        }

        ui.separator();
        ui.horizontal(|ui| {
            ui.heading(t.photos);
            if ui.button(t.add).clicked() {
                self.pick_photos(ctx, None);
            }
        });
        if self.loading > 0 {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(self.lang.loading(self.loading));
            });
        }
        let used: Vec<usize> = self.doc.cells.iter().filter_map(|c| c.photo).collect();
        let mut assign = None;
        let mut remove = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, p) in self.photos.iter().enumerate() {
                    let size = Vec2::splat(72.0);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                    let tex_size = p.thumb.resolution_vec2();
                    let fit = rect_cover_uv(tex_size, size);
                    ui.painter().image(p.thumb.id(), rect, fit, Color32::WHITE);
                    if used.contains(&i) {
                        ui.painter().circle_filled(rect.right_top() + Vec2::new(-9.0, 9.0), 6.0, ACCENT);
                    }
                    if resp.hovered() {
                        ui.painter().rect_stroke(rect, 2.0, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
                    }
                    // While hovered, show a × (remove from list) at the top left
                    let close = Rect::from_center_size(rect.left_top() + Vec2::splat(12.0), Vec2::splat(20.0));
                    if resp.hovered() {
                        let on_close = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| close.contains(p));
                        close_badge(ui.painter(), close.center(), 9.0, on_close);
                    }
                    let resp = resp.on_hover_text(self.lang.thumb_tooltip(&file_name(&p.path), p.orig.0, p.orig.1));
                    if resp.clicked() {
                        if resp.interact_pointer_pos().is_some_and(|p| close.contains(p)) {
                            remove = Some(i);
                        } else {
                            assign = Some(i);
                        }
                    }
                    resp.context_menu(|ui| {
                        if ui.button(t.remove_from_list).clicked() {
                            remove = Some(i);
                            ui.close();
                        }
                    });
                }
            });
        });
        if let Some(i) = assign {
            self.assign_photo(i);
        }
        if let Some(i) = remove {
            self.remove_photo(i);
        }
    }

    fn right_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let before = (self.doc.style.aspect, self.doc.style.spacing, self.doc.style.margin, self.doc.style.radius, self.doc.style.bg);

        let t = self.lang.t();
        ui.heading(t.canvas);
        egui::ComboBox::from_label(t.aspect)
            .selected_text(t.aspects[self.aspect_idx])
            .show_ui(ui, |ui| {
                for (i, name) in t.aspects.iter().enumerate() {
                    ui.selectable_value(&mut self.aspect_idx, i, *name);
                }
            });
        self.doc.style.aspect = ASPECTS[self.aspect_idx];

        ui.add_space(6.0);
        let mut spacing = self.doc.style.spacing * 1000.0;
        let mut margin = self.doc.style.margin * 1000.0;
        let mut radius = self.doc.style.radius * 1000.0;
        ui.add(egui::Slider::new(&mut spacing, 0.0..=80.0).text(t.spacing).integer());
        ui.add(egui::Slider::new(&mut margin, 0.0..=80.0).text(t.margin).integer());
        ui.add(egui::Slider::new(&mut radius, 0.0..=150.0).text(t.radius).integer());
        self.doc.style.spacing = spacing / 1000.0;
        self.doc.style.margin = margin / 1000.0;
        self.doc.style.radius = radius / 1000.0;

        ui.horizontal(|ui| {
            ui.label(t.background);
            let [r, g, b, a] = self.doc.style.bg;
            let mut c = Color32::from_rgba_unmultiplied(r, g, b, a);
            if ui.color_edit_button_srgba(&mut c).changed() {
                self.doc.style.bg = c.to_srgba_unmultiplied();
            }
            for preset in [Color32::WHITE, Color32::BLACK, Color32::from_rgb(0xf5, 0xf0, 0xe6), Color32::from_rgb(0xfd, 0xe2, 0xe4)] {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                ui.painter().rect(rect, 3.0, preset, Stroke::new(1.0, Color32::GRAY), StrokeKind::Inside);
                if resp.clicked() {
                    self.doc.style.bg = preset.to_srgba_unmultiplied();
                }
            }
        });

        let after = (self.doc.style.aspect, self.doc.style.spacing, self.doc.style.margin, self.doc.style.radius, self.doc.style.bg);
        if before != after {
            self.dirty = true;
        }

        ui.separator();
        ui.heading(t.selected_cell);
        match self.selected.filter(|&s| s < self.doc.cells.len()) {
            None => {
                ui.label(t.select_hint);
            }
            Some(s) => {
                let cell = self.doc.cells[s];
                if let Some(pid) = cell.photo {
                    ui.label(file_name(&self.photos[pid].path));
                    let mut zoom = cell.zoom;
                    if ui.add(egui::Slider::new(&mut zoom, 1.0..=5.0).text(t.zoom)).changed() {
                        self.doc.cells[s].zoom = zoom;
                        self.dirty = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.button(t.reset_position).clicked() {
                            self.doc.cells[s] = Cell::with_photo(pid);
                            self.dirty = true;
                        }
                        if ui.button(t.remove_photo).clicked() {
                            self.doc.cells[s] = Cell::empty();
                            self.dirty = true;
                        }
                    });
                }
                if ui.button(t.place_from_file).clicked() {
                    self.pick_photos(ctx, Some(s));
                }
            }
        }

        ui.separator();
        ui.heading(t.export);
        ui.horizontal(|ui| {
            ui.label(t.long_side);
            ui.add(egui::DragValue::new(&mut self.export_long).range(256..=12000).suffix(" px"));
        });
        ui.horizontal(|ui| {
            for v in [1080, 2048, 3000, 4096] {
                if ui.small_button(v.to_string()).clicked() {
                    self.export_long = v;
                }
            }
        });
        let (w, h) = self.export_size();
        ui.label(self.lang.output_size(w, h));
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.export_format, Format::Png, "PNG");
            ui.radio_value(&mut self.export_format, Format::Jpeg, "JPEG");
        });
        if self.export_format == Format::Jpeg {
            ui.add(egui::Slider::new(&mut self.jpeg_quality, 50..=100).text(t.quality));
        }
        ui.add_space(4.0);
        let can = !self.exporting && self.doc.cells.iter().any(|c| c.photo.is_some());
        ui.add_enabled_ui(can, |ui| {
            if ui.add_sized([ui.available_width(), 32.0], egui::Button::new(t.export_button)).clicked() {
                self.export(ctx);
            }
        });
        if self.exporting {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(t.exporting);
            });
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let avail = ui.available_rect_before_wrap().shrink(24.0);
        let aspect = self.doc.style.aspect;
        let mut size = Vec2::new(avail.width(), avail.width() / aspect);
        if size.y > avail.height() {
            size = Vec2::new(avail.height() * aspect, avail.height());
        }
        let rect = Rect::from_center_size(avail.center(), size.max(Vec2::splat(1.0)));
        let resp = ui.interact(rect, ui.scope_id().with("canvas"), Sense::click_and_drag());

        let geo = self.doc.geometry(rect.min.x, rect.min.y, rect.width(), rect.height());
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        let cell_at = |p: Pos2| geo.cells.iter().position(|c| c.contains(p.x, p.y));
        let divider_at = |p: Pos2| -> Option<&Divider> {
            const HIT: f32 = 6.0;
            geo.dividers.iter().find(|d| {
                let r = d.rect;
                match d.dir {
                    Dir::Row => (p.x - (r.x + r.w / 2.0)).abs() <= (r.w / 2.0).max(HIT) && p.y >= r.y && p.y <= r.y + r.h,
                    Dir::Col => (p.y - (r.y + r.h / 2.0)).abs() <= (r.h / 2.0).max(HIT) && p.x >= r.x && p.x <= r.x + r.w,
                }
            })
        };
        let hover_div = if self.drag.is_none() && resp.hovered() { pointer.and_then(divider_at).cloned() } else { None };

        // --- Interaction ---
        if resp.drag_started() {
            if let Some(p) = resp.interact_pointer_pos() {
                let on_close = cell_at(p).is_some_and(|i| self.doc.cells[i].photo.is_some() && close_rect(&geo.cells[i]).contains(p));
                if on_close {
                    // Don't start a drag on the × button
                } else if let Some(d) = divider_at(p) {
                    self.drag = Some(Drag::Divider { path: d.path.clone(), index: d.index, dir: d.dir, avail: d.avail });
                } else if let Some(i) = cell_at(p).filter(|&i| self.doc.cells[i].photo.is_some()) {
                    self.selected = Some(i);
                    self.drag = Some(Drag::Cell { idx: i, start: self.doc.cells[i], swapping: false });
                }
            }
        }
        if resp.dragged() {
            let delta = resp.drag_delta();
            match &mut self.drag {
                Some(Drag::Divider { path, index, dir, avail }) => {
                    let d = match dir {
                        Dir::Row => delta.x,
                        Dir::Col => delta.y,
                    };
                    if *avail > 0.0 {
                        self.doc.layout.drag_divider(path, *index, d / *avail);
                        self.dirty = true;
                    }
                }
                Some(Drag::Cell { idx, start, swapping }) => {
                    let idx = *idx;
                    let r = geo.cells[idx];
                    let inside = pointer.is_some_and(|p| r.contains(p.x, p.y));
                    if !inside && !*swapping {
                        // Leaving the cell switches to swap mode and reverts the position change
                        *swapping = true;
                        self.doc.cells[idx] = *start;
                        self.dirty = true;
                    }
                    if !*swapping {
                        if let Some(pid) = self.doc.cells[idx].photo {
                            let (iw, ih) = dims(&self.photos[pid].proxy);
                            let c = &mut self.doc.cells[idx];
                            let (fx, fy) = doc::visible_frac(iw, ih, r.w, r.h, c.zoom);
                            c.cx = doc::clamp_center(c.cx - delta.x / r.w * fx, fx);
                            c.cy = doc::clamp_center(c.cy - delta.y / r.h * fy, fy);
                            self.dirty = true;
                        }
                    }
                }
                None => {}
            }
        }
        if resp.drag_stopped() {
            if let Some(Drag::Cell { idx, swapping: true, .. }) = self.drag {
                if let Some(t) = pointer.and_then(cell_at).filter(|&t| t != idx) {
                    self.doc.cells.swap(idx, t);
                    self.selected = Some(t);
                    self.dirty = true;
                }
            }
            self.drag = None;
        }
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                match cell_at(p) {
                    Some(i) if self.doc.cells[i].photo.is_some() && close_rect(&geo.cells[i]).contains(p) => {
                        self.doc.cells[i] = Cell::empty();
                        self.selected = Some(i);
                        self.dirty = true;
                    }
                    Some(i) if self.doc.cells[i].photo.is_none() => {
                        self.selected = Some(i);
                        self.pick_photos(ctx, Some(i));
                    }
                    Some(i) => self.selected = Some(i),
                    None => self.selected = None,
                }
            }
        }
        // Delete / Backspace removes the photo from the selected cell
        if let Some(s) = self.selected.filter(|&s| self.doc.cells.get(s).is_some_and(|c| c.photo.is_some())) {
            let pressed = ctx.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace));
            if pressed && !ctx.egui_wants_keyboard_input() {
                self.doc.cells[s] = Cell::empty();
                self.dirty = true;
            }
        }
        // Wheel / pinch zooms around the cursor
        if resp.hovered() && self.drag.is_none() {
            let (scroll, pinch) = ctx.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = pinch * (scroll * 0.0015).exp();
            if (factor - 1.0).abs() > 1e-4 {
                if let Some(p) = pointer {
                    if let Some(i) = cell_at(p) {
                        if let Some(pid) = self.doc.cells[i].photo {
                            let r = geo.cells[i];
                            let (iw, ih) = dims(&self.photos[pid].proxy);
                            let c = &mut self.doc.cells[i];
                            let (fx0, fy0) = doc::visible_frac(iw, ih, r.w, r.h, c.zoom);
                            let (u, v) = ((p.x - r.x) / r.w - 0.5, (p.y - r.y) / r.h - 0.5);
                            let (px, py) = (c.cx + u * fx0, c.cy + v * fy0);
                            c.zoom = (c.zoom * factor).clamp(1.0, 5.0);
                            let (fx, fy) = doc::visible_frac(iw, ih, r.w, r.h, c.zoom);
                            c.cx = doc::clamp_center(px - u * fx, fx);
                            c.cy = doc::clamp_center(py - v * fy, fy);
                            self.selected = Some(i);
                            self.dirty = true;
                        }
                    }
                }
            }
        }

        // --- Cursor ---
        let div_for_cursor = match &self.drag {
            Some(Drag::Divider { dir, .. }) => Some(*dir),
            _ => hover_div.as_ref().map(|d| d.dir),
        };
        match (div_for_cursor, &self.drag) {
            (Some(Dir::Row), _) => ctx.set_cursor_icon(CursorIcon::ResizeHorizontal),
            (Some(Dir::Col), _) => ctx.set_cursor_icon(CursorIcon::ResizeVertical),
            (None, Some(Drag::Cell { swapping: true, .. })) => ctx.set_cursor_icon(CursorIcon::Grabbing),
            (None, Some(Drag::Cell { .. })) => ctx.set_cursor_icon(CursorIcon::Move),
            _ => {
                if resp.hovered() && pointer.and_then(cell_at).is_some() {
                    ctx.set_cursor_icon(CursorIcon::PointingHand);
                }
            }
        }

        // --- Preview ---
        let ppp = ctx.pixels_per_point();
        let px = [(rect.width() * ppp).round() as usize, (rect.height() * ppp).round() as usize];
        if self.dirty || px != self.preview_size || self.preview.is_none() {
            let photos = &self.photos;
            if let Some(pm) = doc::render(&self.doc, px[0] as u32, px[1] as u32, |id| photos.get(id).map(|p| p.proxy.as_ref()), Quality::Preview) {
                let img = ColorImage::from_rgba_premultiplied(px, pm.data());
                match &mut self.preview {
                    Some(t) => t.set(img, TextureOptions::LINEAR),
                    None => self.preview = Some(ctx.load_texture("preview", img, TextureOptions::LINEAR)),
                }
            }
            self.preview_size = px;
            self.dirty = false;
        }

        let painter = ui.painter_at(ui.max_rect());
        painter.rect_filled(rect.expand(1.0), 0.0, Color32::from_black_alpha(40));
        painter.add(checker(rect));
        if let Some(t) = &self.preview {
            painter.image(t.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }

        // --- Overlays ---
        let dropping = ctx.input(|i| !i.raw.hovered_files.is_empty());
        for (i, (cell, r)) in self.doc.cells.iter().zip(&geo.cells).enumerate() {
            let rr = to_rect(r);
            let radius = self.doc.radius_px(rect.width(), rect.height(), r);
            let cr = CornerRadius::same(radius.min(255.0) as u8);
            if cell.photo.is_none() {
                painter.rect_filled(rr, cr, Color32::from_gray(225));
                painter.text(rr.center(), Align2::CENTER_CENTER, "+", FontId::proportional((rr.height() * 0.25).clamp(14.0, 40.0)), Color32::from_gray(150));
            }
            let hovered_here = pointer.is_some_and(|p| r.contains(p.x, p.y));
            let swap_target = matches!(self.drag, Some(Drag::Cell { idx, swapping: true, .. }) if idx != i) && hovered_here;
            if swap_target || (dropping && hovered_here) {
                painter.rect_filled(rr, cr, ACCENT.gamma_multiply(0.25));
                painter.rect_stroke(rr, cr, Stroke::new(3.0, ACCENT), StrokeKind::Inside);
            } else if self.selected == Some(i) {
                painter.rect_stroke(rr, cr, Stroke::new(2.5, ACCENT), StrokeKind::Inside);
            }
            if matches!(self.drag, Some(Drag::Cell { idx, swapping: true, .. }) if idx == i) {
                painter.rect_filled(rr, cr, Color32::from_white_alpha(140));
            }
        }
        // While hovering a filled cell, show a × (remove photo) at the top right
        if resp.hovered() && self.drag.is_none() && hover_div.is_none() {
            if let Some((p, i)) = pointer.and_then(|p| cell_at(p).map(|i| (p, i))) {
                if self.doc.cells[i].photo.is_some() {
                    let c = close_rect(&geo.cells[i]);
                    close_badge(&painter, c.center(), 11.0, c.contains(p));
                }
            }
        }
        if let Some(d) = &hover_div {
            let r = d.rect;
            let c = Pos2::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
            let bar = match d.dir {
                Dir::Row => Rect::from_center_size(c, Vec2::new(4.0, (r.h * 0.3).clamp(16.0, 60.0))),
                Dir::Col => Rect::from_center_size(c, Vec2::new((r.w * 0.3).clamp(16.0, 60.0), 4.0)),
            };
            painter.rect_filled(bar.expand(1.0), 3.0, Color32::WHITE);
            painter.rect_filled(bar, 2.0, ACCENT);
        }
        if let (Some(Drag::Cell { idx, swapping: true, .. }), Some(p)) = (&self.drag, pointer) {
            if let Some(pid) = self.doc.cells[*idx].photo {
                let t = &self.photos[pid].thumb;
                let s = t.resolution_vec2();
                let sz = s * (64.0 / s.x.max(s.y));
                let ghost = Rect::from_center_size(p, sz);
                painter.image(t.id(), ghost, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_white_alpha(200));
            }
        }

        // Drag and drop from the OS
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            let target = pointer.and_then(cell_at);
            self.load_paths(ctx, dropped, target);
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_messages(&ctx);
        self.debug_screenshot(&ctx);
        self.history_shortcuts(&ctx);

        let t = self.lang.t();
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.add_enabled(self.can_undo(), egui::Button::new(t.undo)).on_hover_text("Ctrl+Z").clicked() {
                    self.undo();
                }
                if ui.add_enabled(!self.redo.is_empty(), egui::Button::new(t.redo)).on_hover_text("Ctrl+Shift+Z / Ctrl+Y").clicked() {
                    self.redo();
                }
                ui.separator();
                ui.label(self.status.text(self.lang));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut lang = self.lang;
                    egui::ComboBox::from_id_salt("lang").selected_text(lang.name()).show_ui(ui, |ui| {
                        for l in Lang::ALL {
                            ui.selectable_value(&mut lang, l, l.name());
                        }
                    });
                    if lang != self.lang {
                        self.lang = lang;
                        lang.save();
                    }
                    ui.weak(t.hint);
                });
            });
        });
        egui::Panel::left("left").resizable(true).default_size(260.0).show(ui, |ui| {
            self.left_panel(ui, &ctx);
        });
        egui::Panel::right("right").resizable(false).exact_size(260.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.right_panel(ui, &ctx));
        });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_gray(48)))
            .show(ui, |ui| self.canvas(ui, &ctx));
        self.track_history(&ctx);
    }
}

fn export_job(doc: &Doc, paths: &[PathBuf], w: u32, h: u32, format: Format, quality: u8, out: &std::path::Path) -> Result<(), String> {
    use std::collections::HashMap;
    let mut full: HashMap<usize, RgbaImage> = HashMap::new();
    for id in doc.cells.iter().filter_map(|c| c.photo) {
        if !full.contains_key(&id) {
            full.insert(id, doc::load_oriented(&paths[id])?);
        }
    }
    let pm = doc::render(doc, w, h, |id| full.get(&id), Quality::Export).ok_or("render failed")?;
    let img = doc::to_rgba(&pm);
    match format {
        Format::Png => img.save_with_format(out, image::ImageFormat::Png).map_err(|e| e.to_string()),
        Format::Jpeg => {
            // JPEG has no alpha, so flatten to opaque
            let rgb = image::DynamicImage::ImageRgba8(img).into_rgb8();
            let file = std::fs::File::create(out).map_err(|e| e.to_string())?;
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), quality);
            enc.encode_image(&rgb).map_err(|e| e.to_string())
        }
    }
}

fn template_button(ui: &mut egui::Ui, t: &Node, aspect: f32, selected: bool) -> egui::Response {
    let box_size = 52.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(box_size + 8.0), Sense::click());
    let painter = ui.painter();
    let bg = if selected {
        ACCENT.gamma_multiply(0.35)
    } else if resp.hovered() {
        ui.visuals().widgets.hovered.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, 4.0, bg);
    let mut s = Vec2::new(box_size, box_size / aspect);
    if s.y > box_size {
        s = Vec2::new(box_size * aspect, box_size);
    }
    let inner = Rect::from_center_size(rect.center(), s);
    painter.rect_filled(inner, 1.0, Color32::WHITE);
    let geo = t.compute(R::new(inner.min.x + 2.0, inner.min.y + 2.0, s.x - 4.0, s.y - 4.0), 2.0);
    let fill = if selected { ACCENT } else { Color32::from_gray(150) };
    for c in &geo.cells {
        painter.rect_filled(to_rect(c), 1.0, fill);
    }
    resp
}

/// Hit area of the × button at a cell's top right
fn close_rect(r: &R) -> Rect {
    let s = 26.0_f32.min(r.w).min(r.h);
    Rect::from_center_size(Pos2::new(r.x + r.w - s / 2.0 - 4.0, r.y + s / 2.0 + 4.0), Vec2::splat(s))
}

fn close_badge(painter: &egui::Painter, c: Pos2, radius: f32, hot: bool) {
    let bg = if hot { Color32::from_rgb(0xdc, 0x26, 0x26) } else { Color32::from_black_alpha(170) };
    painter.circle_filled(c, radius, bg);
    let d = radius * 0.38;
    let stroke = Stroke::new(1.8, Color32::WHITE);
    painter.line_segment([c + Vec2::new(-d, -d), c + Vec2::new(d, d)], stroke);
    painter.line_segment([c + Vec2::new(-d, d), c + Vec2::new(d, -d)], stroke);
}

fn to_rect(r: &R) -> Rect {
    Rect::from_min_size(Pos2::new(r.x, r.y), Vec2::new(r.w, r.h))
}

fn dims(img: &RgbaImage) -> (f32, f32) {
    (img.width() as f32, img.height() as f32)
}

fn to_color_image(img: &RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

/// UV rect that crops the center for a square thumbnail
fn rect_cover_uv(tex: Vec2, target: Vec2) -> Rect {
    let (fx, fy) = doc::visible_frac(tex.x, tex.y, target.x, target.y, 1.0);
    Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::new(fx, fy))
}

/// Checkerboard that makes a transparent background visible
fn checker(rect: Rect) -> egui::Shape {
    let mut mesh = egui::Mesh::default();
    let step = 12.0;
    let (nx, ny) = ((rect.width() / step).ceil() as i32, (rect.height() / step).ceil() as i32);
    for j in 0..ny {
        for i in 0..nx {
            let c = if (i + j) % 2 == 0 { Color32::from_gray(200) } else { Color32::from_gray(235) };
            let min = rect.min + Vec2::new(i as f32 * step, j as f32 * step);
            let r = Rect::from_min_max(min, (min + Vec2::splat(step)).min(rect.max));
            mesh.add_colored_rect(r, c);
        }
    }
    egui::Shape::mesh(mesh)
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl App {
    fn debug_screenshot(&mut self, ctx: &egui::Context) {
        self.frames += 1;
        if self.loading > 0 || self.frames < 30 {
            ctx.request_repaint();
            return;
        }
        let Some(path) = self.screenshot.take() else { return };
        let c = ctx.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
            let raw: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
            if let Some(buf) = RgbaImage::from_raw(img.width() as u32, img.height() as u32, raw) {
                let _ = buf.save(&path);
            }
            c.send_viewport_cmd(egui::ViewportCommand::Close);
            c.request_repaint();
        })));
        ctx.request_repaint();
    }
}
