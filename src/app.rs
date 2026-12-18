use crate::{
    arabic,
    fsops::{self, Entry, Job, Op},
    edit::{self, Doc, KbState},
    highlight,
    perm,
};
use android_activity::AndroidApp;
use eframe::egui::{
    self, vec2, Align, Align2, Color32, FontId, Id, Layout, Margin, RichText, Sense, Stroke,
    TextStyle,
};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{atomic::Ordering, mpsc::TryRecvError},
    time::{Duration, Instant},
};

const ACCENT: Color32 = Color32::from_rgb(110, 150, 255);
const BG: Color32 = Color32::from_rgb(16, 17, 21);
const CARD: Color32 = Color32::from_rgb(24, 25, 31);
const ROW_H: f32 = 46.0;
const HOME: &str = "/storage/emulated/0";

// ───────────────────────── panel ─────────────────────────

struct Panel {
    cwd: PathBuf,
    entries: Vec<Entry>,
    sel: HashSet<PathBuf>,
    err: Option<String>,
    hidden: bool,
    reset: bool,
}

impl Panel {
    fn new(cwd: PathBuf) -> Self {
        let mut p = Self {
            cwd,
            entries: vec![],
            sel: HashSet::new(),
            err: None,
            hidden: false,
            reset: false,
        };
        p.refresh();
        p
    }
    fn refresh(&mut self) {
        match fsops::list_dir(&self.cwd, self.hidden) {
            Ok(v) => {
                self.entries = v;
                self.err = None;
            }
            Err(e) => {
                self.entries.clear();
                self.err = Some(e.to_string());
            }
        }
        let present: HashSet<&PathBuf> = self.entries.iter().map(|e| &e.path).collect();
        self.sel.retain(|p| present.contains(p));
    }
    fn go(&mut self, p: PathBuf) {
        self.cwd = p;
        self.sel.clear();
        self.reset = true;
        self.refresh();
    }
    fn up(&mut self) {
        if let Some(par) = self.cwd.parent() {
            let par = par.to_path_buf();
            self.go(par);
        }
    }
}

enum Act {
    Active(usize),
    Open(PathBuf),
    Menu(usize, PathBuf, bool),
}

fn draw_panel(
    ui: &mut egui::Ui,
    p: &mut Panel,
    idx: usize,
    ignore: bool,
    acts: &mut Vec<Act>,
) {
    let mut go_up = false;
    let mut go_home = false;
    ui.horizontal(|ui| {
        if ui.add_sized([38.0, 32.0], egui::Button::new("⬆")).clicked() {
            go_up = true;
        }
        if ui.add_sized([38.0, 32.0], egui::Button::new("🏠")).clicked() {
            go_home = true;
        }
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, 32.0), Sense::hover());
        let path = p.cwd.to_string_lossy();
        ui.painter().with_clip_rect(rect).text(
            rect.right_center(),
            Align2::RIGHT_CENTER,
            arabic::shape(&path),
            FontId::monospace(12.0),
            Color32::from_gray(150),
        );
    });
    if go_up {
        p.up();
    }
    if go_home {
        p.go(PathBuf::from(HOME));
    }

    if let Some(e) = &p.err {
        ui.colored_label(Color32::from_rgb(240, 110, 110), e);
    } else if p.entries.is_empty() {
        ui.add_space(12.0);
        ui.label(RichText::new("Empty folder").weak());
    }

    let n = p.entries.len();
    let mut nav: Option<PathBuf> = None;
    ui.push_id(idx, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut sa = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if p.reset {
            sa = sa.vertical_scroll_offset(0.0);
            p.reset = false;
        }
        sa.show_rows(ui, ROW_H, n, |ui, range| {
            for i in range {
                let e = &p.entries[i];
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                let selected = p.sel.contains(&e.path);
                let t = ui.ctx().animate_bool_with_time(resp.id, selected, 0.12);
                let r = rect.shrink2(vec2(2.0, 1.0));
                let pr = ui.painter();
                if resp.is_pointer_button_down_on() {
                    pr.rect_filled(r, 6.0, Color32::from_white_alpha(12));
                }
                if t > 0.0 {
                    pr.rect_filled(
                        r,
                        6.0,
                        Color32::from_rgba_unmultiplied(110, 150, 255, (70.0 * t) as u8),
                    );
                }
                pr.text(
                    egui::pos2(rect.left() + 22.0, rect.center().y),
                    Align2::CENTER_CENTER,
                    if e.is_dir { "📁" } else { "📄" },
                    FontId::proportional(20.0),
                    Color32::WHITE,
                );
                let size_w = if e.is_dir { 8.0 } else { 74.0 };
                let clip = egui::Rect::from_min_max(
                    egui::pos2(rect.left() + 44.0, rect.top()),
                    egui::pos2(rect.right() - size_w, rect.bottom()),
                );
                pr.with_clip_rect(clip).text(
                    egui::pos2(rect.left() + 44.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    arabic::shape(&e.name),
                    FontId::proportional(15.5),
                    if e.is_dir {
                        Color32::from_rgb(160, 190, 255)
                    } else {
                        Color32::from_rgb(222, 224, 232)
                    },
                );
                if !e.is_dir {
                    pr.text(
                        egui::pos2(rect.right() - 6.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        fsops::human(e.size),
                        FontId::proportional(12.0),
                        Color32::from_gray(130),
                    );
                }

                if resp.long_touched() || resp.secondary_clicked() {
                    acts.push(Act::Menu(idx, e.path.clone(), e.is_dir));
                } else if resp.clicked() && !ignore {
                    acts.push(Act::Active(idx));
                    if !p.sel.is_empty() {
                        if !p.sel.remove(&e.path) {
                            p.sel.insert(e.path.clone());
                        }
                    } else if e.is_dir {
                        nav = Some(e.path.clone());
                    } else {
                        acts.push(Act::Open(e.path.clone()));
                    }
                }
            }
        });
    });
    if let Some(n) = nav {
        p.go(n);
    }
}

// ───────────────────────── editor ─────────────────────────

struct Editor {
    path: PathBuf,
    doc: Doc,
    dirty: bool,
    confirm: bool,
    font_size: f32,
    kb: KbState,
    show_kb: bool,
    scroll: egui::Vec2,
    view: egui::Vec2,
    want_scroll: bool,
}

// ───────────────────────── app ─────────────────────────

struct Menu {
    panel: usize,
    path: PathBuf,
    is_dir: bool,
}

enum Dialog {
    Rename { path: PathBuf, doc: Doc, kb: KbState },
    New { panel: usize, file: bool, doc: Doc, kb: KbState },
    Delete { paths: Vec<PathBuf> },
}

#[derive(Clone, Copy)]
enum Cmd {
    Copy,
    Move,
    Delete,
    Rename,
    All,
    Clear,
    NewDir,
    NewFile,
    Refresh,
    Hidden,
}

#[derive(Clone, Copy)]
enum Choice {
    Open,
    Copy,
    Move,
    Rename,
    Delete,
    Select,
    Cancel,
}

pub struct FmApp {
    android: AndroidApp,
    perm_ok: bool,
    last_perm: f64,
    panels: [Panel; 2],
    active: usize,
    job: Option<Job>,
    menu: Option<Menu>,
    dialog: Option<Dialog>,
    editor: Option<Editor>,
    toast: Option<(String, Instant)>,
    ignore_click: bool,
}

fn load_arabic_font() -> Option<Vec<u8>> {
    let fixed = [
        "/system/fonts/NotoNaskhArabic-Regular.ttf",
        "/system/fonts/NotoNaskhArabicUI-Regular.ttf",
        "/system/fonts/NotoSansArabic-Regular.ttf",
        "/system/fonts/NotoSansArabicUI-Regular.ttf",
        "/system/fonts/DroidNaskh-Regular.ttf",
        "/system/fonts/DroidSansArabic.ttf",
    ];
    for p in fixed {
        if let Ok(b) = std::fs::read(p) {
            return Some(b);
        }
    }
    // fallback: any .ttf/.otf in /system/fonts whose name hints at Arabic
    for e in std::fs::read_dir("/system/fonts").ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if (n.contains("arab") || n.contains("naskh") || n.contains("kufi"))
            && (n.ends_with(".ttf") || n.ends_with(".otf"))
        {
            if let Ok(b) = std::fs::read(e.path()) {
                return Some(b);
            }
        }
    }
    None
}

fn setup(ctx: &egui::Context) {
    if let Some(bytes) = load_arabic_font() {
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("arabic".to_owned(), egui::FontData::from_owned(bytes));
        for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            if let Some(list) = fonts.families.get_mut(&fam) {
                list.push("arabic".to_owned());
            }
        }
        ctx.set_fonts(fonts);
    }
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = Color32::from_rgb(28, 29, 36);
    v.extreme_bg_color = Color32::from_rgb(12, 12, 15);
    v.window_rounding = 14.0.into();
    v.window_stroke = Stroke::new(1.0, Color32::from_gray(50));
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(110, 150, 255, 90);
    let r = egui::Rounding::same(8.0);
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
    ] {
        w.rounding = r;
    }
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(36, 38, 48);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(46, 49, 62);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(60, 70, 100);

    let mut s = (*ctx.style()).clone();
    s.spacing.button_padding = vec2(12.0, 8.0);
    s.spacing.item_spacing = vec2(8.0, 8.0);
    s.spacing.interact_size.y = 36.0;
    s.animation_time = 0.12;
    s.text_styles.insert(TextStyle::Body, FontId::proportional(16.0));
    s.text_styles.insert(TextStyle::Button, FontId::proportional(15.0));
    ctx.set_style(s);
    ctx.set_visuals(v);
}

fn big_btn(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add_sized([ui.available_width(), 42.0], egui::Button::new(text)).clicked()
}

impl FmApp {
    pub fn new(cc: &eframe::CreationContext<'_>, android: AndroidApp) -> Self {
        setup(&cc.egui_ctx);
        let perm_ok = perm::has_all_files(&android);
        if !perm_ok {
            perm::request_all_files(&android);
        }
        let start = if std::path::Path::new(HOME).exists() {
            PathBuf::from(HOME)
        } else {
            PathBuf::from("/")
        };
        Self {
            android,
            perm_ok,
            last_perm: 0.0,
            panels: [Panel::new(start.clone()), Panel::new(start)],
            active: 0,
            job: None,
            menu: None,
            dialog: None,
            editor: None,
            toast: None,
            ignore_click: false,
        }
    }

    fn toast(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
    }

    fn refresh_all(&mut self) {
        for p in &mut self.panels {
            p.refresh();
        }
    }

    fn start_job(&mut self, ctx: &egui::Context, op: Op, srcs: Vec<PathBuf>, dst: Option<PathBuf>) {
        if self.job.is_some() {
            self.toast("Another operation is still running");
            return;
        }
        if srcs.is_empty() {
            return;
        }
        self.job = Some(fsops::spawn(op, srcs, dst, ctx.clone()));
    }

    fn poll_job(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.job else { return };
        match job.rx.try_recv() {
            Ok(errs) => {
                let label = job.label.clone();
                self.job = None;
                for p in &mut self.panels {
                    p.sel.clear();
                    p.refresh();
                }
                if errs.is_empty() {
                    self.toast(format!("{label} finished"));
                } else {
                    self.toast(format!("{} error(s): {}", errs.len(), errs[0]));
                }
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(60)),
            Err(TryRecvError::Disconnected) => self.job = None,
        }
    }

    fn open_editor(&mut self, path: PathBuf) {
        match std::fs::metadata(&path) {
            Ok(m) if m.len() > 8_000_000 => {
                self.toast("File is too large (max 8 MB)");
                return;
            }
            Err(e) => {
                self.toast(e.to_string());
                return;
            }
            _ => {}
        }
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.toast(e.to_string());
                return;
            }
        };
        if bytes.iter().take(8000).any(|&b| b == 0) {
            self.toast("Binary file - cannot edit as text");
            return;
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let lang = path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(highlight::for_ext);
        let mut doc = Doc::new(text, lang, false);
        doc.cur = 0;
        self.editor = Some(Editor {
            path,
            doc,
            dirty: false,
            confirm: false,
            font_size: 14.0,
            kb: KbState::default(),
            show_kb: true,
            scroll: egui::Vec2::ZERO,
            view: egui::Vec2::ZERO,
            want_scroll: false,
        });
    }

    // ───── screens ─────

    fn perm_screen(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if now - self.last_perm > 0.8 {
            self.last_perm = now;
            if perm::has_all_files(&self.android) {
                self.perm_ok = true;
                self.refresh_all();
                return;
            }
        }
        ctx.request_repaint_after(Duration::from_millis(700));
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.3);
                ui.label(RichText::new("Fast Files").size(28.0).strong());
                ui.add_space(10.0);
                ui.label("All files access is required to manage your storage.");
                ui.add_space(16.0);
                if ui.button("Grant access").clicked() {
                    perm::request_all_files(&self.android);
                }
            });
        });
    }

    fn main_ui(&mut self, ctx: &egui::Context) {
        let modal = self.menu.is_some() || self.dialog.is_some();
        let cmd = egui::TopBottomPanel::bottom("bar")
            .show(ctx, |ui| ui.add_enabled_ui(!modal, |ui| self.bottom_bar(ui)).inner)
            .inner;

        let mut acts: Vec<Act> = Vec::new();
        let active = self.active;
        let ignore = self.ignore_click || modal;
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(Margin::same(6.0)))
            .show(ctx, |ui| {
                let avail = ui.available_size();
                let gap = 6.0;
                let land = avail.x > avail.y;
                let size = if land {
                    vec2((avail.x - gap) / 2.0, avail.y)
                } else {
                    vec2(avail.x, (avail.y - gap) / 2.0)
                };
                let panels = &mut self.panels;
                let mut one = |ui: &mut egui::Ui, i: usize| {
                    let r = egui::Frame::none()
                        .fill(CARD)
                        .rounding(10.0)
                        .stroke(Stroke::new(
                            if i == active { 1.5 } else { 1.0 },
                            if i == active { ACCENT } else { Color32::from_gray(45) },
                        ))
                        .inner_margin(Margin::same(6.0))
                        .show(ui, |ui| {
                            ui.set_width(size.x - 12.0);
                            ui.set_height(size.y - 12.0);
                            draw_panel(ui, &mut panels[i], i, ignore, &mut acts);
                        });
                    if ui.input(|inp| inp.pointer.primary_pressed())
                        && ui.rect_contains_pointer(r.response.rect)
                    {
                        acts.push(Act::Active(i));
                    }
                };
                if land {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for i in 0..2 {
                            ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                                one(ui, i)
                            });
                        }
                    });
                } else {
                    ui.spacing_mut().item_spacing.y = gap;
                    for i in 0..2 {
                        ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                            one(ui, i)
                        });
                    }
                }
            });

        for a in acts {
            match a {
                Act::Active(i) => self.active = i,
                Act::Open(p) => self.open_editor(p),
                Act::Menu(i, p, d) => {
                    self.active = i;
                    self.ignore_click = true;
                    self.menu = Some(Menu { panel: i, path: p, is_dir: d });
                }
            }
        }
        if let Some(c) = cmd {
            self.run_cmd(ctx, c);
        }
    }

    fn bottom_bar(&self, ui: &mut egui::Ui) -> Option<Cmd> {
        let mut cmd = None;
        let n = self.panels[self.active].sel.len();
        if let Some(j) = &self.job {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("{} · {} items", j.label, j.done.load(Ordering::Relaxed)));
            });
        }
        ui.horizontal_wrapped(|ui| {
            if n > 0 {
                ui.label(RichText::new(format!("{n} selected")).color(ACCENT));
                if ui.button("Copy ⇄").clicked() { cmd = Some(Cmd::Copy); }
                if ui.button("Move ⇄").clicked() { cmd = Some(Cmd::Move); }
                if ui.button("Delete").clicked() { cmd = Some(Cmd::Delete); }
                if n == 1 && ui.button("Rename").clicked() { cmd = Some(Cmd::Rename); }
                if ui.button("All").clicked() { cmd = Some(Cmd::All); }
                if ui.button("✕").clicked() { cmd = Some(Cmd::Clear); }
            } else {
                if ui.button("＋ Folder").clicked() { cmd = Some(Cmd::NewDir); }
                if ui.button("＋ File").clicked() { cmd = Some(Cmd::NewFile); }
                if ui.button("⟳").clicked() { cmd = Some(Cmd::Refresh); }
                let h = self.panels[self.active].hidden;
                if ui.button(if h { "Hidden: on" } else { "Hidden: off" }).clicked() {
                    cmd = Some(Cmd::Hidden);
                }
            }
        });
        cmd
    }

    fn run_cmd(&mut self, ctx: &egui::Context, cmd: Cmd) {
        let a = self.active;
        let o = 1 - a;
        match cmd {
            Cmd::Copy | Cmd::Move => {
                let srcs: Vec<PathBuf> = self.panels[a].sel.iter().cloned().collect();
                let dst = self.panels[o].cwd.clone();
                let op = if matches!(cmd, Cmd::Copy) { Op::Copy } else { Op::Move };
                self.start_job(ctx, op, srcs, Some(dst));
            }
            Cmd::Delete => {
                let paths: Vec<PathBuf> = self.panels[a].sel.iter().cloned().collect();
                self.dialog = Some(Dialog::Delete { paths });
            }
            Cmd::Rename => {
                if let Some(p) = self.panels[a].sel.iter().next().cloned() {
                    let input = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.dialog = Some(Dialog::Rename { path: p, doc: Doc::new(input, None, true), kb: KbState::default() });
                }
            }
            Cmd::All => {
                let p = &mut self.panels[a];
                p.sel = p.entries.iter().map(|e| e.path.clone()).collect();
            }
            Cmd::Clear => self.panels[a].sel.clear(),
            Cmd::NewDir => self.dialog = Some(Dialog::New { panel: a, file: false, doc: Doc::new(String::new(), None, true), kb: KbState::default() }),
            Cmd::NewFile => self.dialog = Some(Dialog::New { panel: a, file: true, doc: Doc::new(String::new(), None, true), kb: KbState::default() }),
            Cmd::Refresh => self.panels[a].refresh(),
            Cmd::Hidden => {
                let p = &mut self.panels[a];
                p.hidden = !p.hidden;
                p.refresh();
            }
        }
    }

    fn menu_ui(&mut self, ctx: &egui::Context) {
        let Some(m) = self.menu.take() else { return };
        let name = m.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut choice: Option<Choice> = None;
        egui::Window::new("menu")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -80.0))
            .show(ctx, |ui| {
                ui.set_width(ctx.screen_rect().width().min(420.0) - 40.0);
                ui.label(RichText::new(arabic::shape(&name).into_owned()).strong().size(17.0));
                ui.separator();
                if !m.is_dir && big_btn(ui, "Open in editor") { choice = Some(Choice::Open); }
                if big_btn(ui, "Copy to other panel") { choice = Some(Choice::Copy); }
                if big_btn(ui, "Move to other panel") { choice = Some(Choice::Move); }
                if big_btn(ui, "Rename") { choice = Some(Choice::Rename); }
                if big_btn(ui, "Delete") { choice = Some(Choice::Delete); }
                if big_btn(ui, "Select") { choice = Some(Choice::Select); }
                if big_btn(ui, "Cancel") { choice = Some(Choice::Cancel); }
            });
        let Some(c) = choice else {
            self.menu = Some(m);
            return;
        };
        let pi = m.panel;
        let targets: Vec<PathBuf> = if self.panels[pi].sel.contains(&m.path) {
            self.panels[pi].sel.iter().cloned().collect()
        } else {
            vec![m.path.clone()]
        };
        match c {
            Choice::Open => self.open_editor(m.path),
            Choice::Copy => {
                let dst = self.panels[1 - pi].cwd.clone();
                self.start_job(ctx, Op::Copy, targets, Some(dst));
            }
            Choice::Move => {
                let dst = self.panels[1 - pi].cwd.clone();
                self.start_job(ctx, Op::Move, targets, Some(dst));
            }
            Choice::Rename => {
                let input = name.clone();
                self.dialog = Some(Dialog::Rename { path: m.path, doc: Doc::new(input, None, true), kb: KbState::default() });
            }
            Choice::Delete => self.dialog = Some(Dialog::Delete { paths: targets }),
            Choice::Select => {
                self.panels[pi].sel.insert(m.path);
            }
            Choice::Cancel => {}
        }
    }

    fn dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let mut keep = true;
        let mut ok = false;
        let font = FontId::proportional(18.0);
        let phys = edit::physical_ops(ctx);
        egui::Window::new("dlg")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_TOP, vec2(0.0, 12.0))
            .show(ctx, |ui| {
                ui.set_min_width(ctx.screen_rect().width().min(460.0) - 40.0);
                match &mut d {
                    Dialog::Rename { doc, kb, .. } | Dialog::New { doc, kb, .. } => {
                        ui.label(RichText::new("Name").strong());
                        edit::field_ui(ui, doc, &font);
                        let mut ops = phys.clone();
                        ops.extend(edit::keyboard_ui(ui, kb));
                        for op in &ops {
                            let enter = ctx.fonts(|f| doc.apply(op, &|c| f.glyph_width(&font, c)));
                            if enter {
                                ok = true;
                            }
                        }
                    }
                    Dialog::Delete { paths } => {
                        ui.label(RichText::new(format!("Delete {} item(s)?", paths.len())).strong());
                        ui.label("This cannot be undone.");
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() { keep = false; }
                    if ui.button("OK").clicked() { ok = true; }
                });
            });

        if ok {
            keep = false;
            match d {
                Dialog::Rename { path, doc, .. } => {
                    let n = doc.text.trim().to_string();
                    if n.is_empty() || n.contains('/') {
                        self.toast("Invalid name");
                    } else {
                        let to = path.with_file_name(&n);
                        if to.exists() && to != path {
                            self.toast("Name already exists");
                        } else if let Err(e) = std::fs::rename(&path, &to) {
                            self.toast(e.to_string());
                        }
                        for p in &mut self.panels { p.sel.clear(); }
                        self.refresh_all();
                    }
                }
                Dialog::New { panel, file, doc, .. } => {
                    let n = doc.text.trim().to_string();
                    if n.is_empty() || n.contains('/') {
                        self.toast("Invalid name");
                    } else {
                        let to = self.panels[panel].cwd.join(&n);
                        let r = if file {
                            std::fs::OpenOptions::new().write(true).create_new(true).open(&to).map(|_| ())
                        } else {
                            std::fs::create_dir(&to)
                        };
                        if let Err(e) = r { self.toast(e.to_string()); }
                        self.refresh_all();
                    }
                }
                Dialog::Delete { paths } => self.start_job(ctx, Op::Delete, paths, None),
            }
        } else if keep {
            self.dialog = Some(d);
        }
    }

    fn editor_ui(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut save = false;
        let mut msg: Option<String> = None;
        let phys = edit::physical_ops(ctx);
        let Some(ed) = self.editor.as_mut() else { return };

        egui::TopBottomPanel::top("etop").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let lbl = if ed.confirm { "Discard?" } else { "◀ Back" };
                if ui.button(lbl).clicked() {
                    if ed.dirty && !ed.confirm { ed.confirm = true; } else { close = true; }
                }
                let name = ed.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.label(RichText::new(format!("{}{}", arabic::shape(&name), if ed.dirty { " ●" } else { "" })).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Save").clicked() { save = true; }
                    if ui.button("A+").clicked() { ed.font_size = (ed.font_size + 1.0).min(32.0); }
                    if ui.button("A−").clicked() { ed.font_size = (ed.font_size - 1.0).max(9.0); }
                    if ui.button("⌨").clicked() { ed.show_kb = !ed.show_kb; }
                    ui.label(RichText::new(ed.doc.lang.map(|l| l.name).unwrap_or("Plain")).weak());
                });
            });
        });

        let mut ops = phys;
        if ed.show_kb {
            egui::TopBottomPanel::bottom("ekb").show(ctx, |ui| {
                ops.extend(edit::keyboard_ui(ui, &mut ed.kb));
            });
        }

        let font = FontId::monospace(ed.font_size);
        let before = ed.doc.edits;
        if !ops.is_empty() {
            for op in &ops {
                ctx.fonts(|f| ed.doc.apply(op, &|c| f.glyph_width(&font, c)));
            }
            ed.want_scroll = true;
        }
        if ed.doc.edits != before {
            ed.dirty = true;
            ed.confirm = false;
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::from_rgb(20, 21, 26)).inner_margin(Margin::same(2.0)))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let lh = ui.fonts(|f| f.row_height(&font)) + 3.0;
                let n = ed.doc.nlines();
                let digits = n.to_string().len().max(2);
                let mw = ui.fonts(|f| f.glyph_width(&font, '0'));
                let gutter = digits as f32 * mw + 18.0;
                let content_w = (gutter + ed.doc.max_cols as f32 * mw * 1.2 + 60.0).max(ui.available_width());
                let (cl, cc) = ed.doc.cursor_line_col();
                let ltr = ed.doc.lang.is_some();
                let blink = ((ctx.input(|i| i.time) * 2.0) as i64) % 2 == 0;
                ctx.request_repaint_after(Duration::from_millis(500));

                let mut sa = egui::ScrollArea::both().auto_shrink([false, false]);
                if ed.want_scroll {
                    let cx = {
                        let ll = ui.fonts(|f| edit::make_ll(ed.doc.line_str(cl), ltr, &|c| f.glyph_width(&font, c)));
                        gutter + ll.cursor_x(cc)
                    };
                    let mut off = ed.scroll;
                    let cy = cl as f32 * lh;
                    if ed.view.y > 0.0 {
                        if cy < off.y { off.y = cy; }
                        else if cy + lh > off.y + ed.view.y { off.y = cy + lh - ed.view.y; }
                        if cx < off.x + 10.0 { off.x = (cx - 40.0).max(0.0); }
                        else if cx > off.x + ed.view.x - 20.0 { off.x = cx - ed.view.x + 60.0; }
                    }
                    sa = sa.scroll_offset(off);
                    ed.want_scroll = false;
                }

                let mut click: Option<(usize, usize)> = None;
                let doc = &ed.doc;
                let out = sa.show_rows(ui, lh, n, |ui, range| {
                    for i in range {
                        let (rect, resp) = ui.allocate_exact_size(vec2(content_w, lh), Sense::click());
                        let p = ui.painter().clone();
                        if i == cl {
                            p.rect_filled(rect, 0.0, Color32::from_white_alpha(7));
                        }
                        p.text(
                            egui::pos2(rect.left() + gutter - 8.0, rect.top() + 1.5),
                            Align2::RIGHT_TOP,
                            (i + 1).to_string(),
                            font.clone(),
                            Color32::from_gray(90),
                        );
                        let origin = egui::pos2(rect.left() + gutter, rect.top() + 1.5);
                        let line = doc.line_str(i);
                        let ll = ui.fonts(|f| edit::make_ll(line, ltr, &|c| f.glyph_width(&font, c)));
                        let cols = doc.line_colors(i);
                        edit::paint_line(&p, origin, &ll, &cols, &font);
                        if i == cl && blink {
                            let x = origin.x + ll.cursor_x(cc);
                            p.line_segment(
                                [egui::pos2(x, rect.top() + 1.0), egui::pos2(x, rect.bottom() - 1.0)],
                                Stroke::new(2.0, ACCENT),
                            );
                        }
                        if resp.clicked() {
                            if let Some(pp) = resp.interact_pointer_pos() {
                                click = Some((i, ll.hit(pp.x - origin.x)));
                            }
                        }
                    }
                });
                ed.scroll = out.state.offset;
                ed.view = out.inner_rect.size();
                if let Some((li, k)) = click {
                    ed.doc.set_cursor(li, k);
                }
            });

        if save {
            match std::fs::write(&ed.path, &ed.doc.text) {
                Ok(_) => {
                    ed.dirty = false;
                    ed.confirm = false;
                    msg = Some("Saved".into());
                }
                Err(e) => msg = Some(format!("Save failed: {e}")),
            }
        }
        if let Some(m) = msg {
            self.toast(m);
        }
        if close {
            self.editor = None;
            self.refresh_all();
        }
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        if let Some((s, t)) = &self.toast {
            if t.elapsed() > Duration::from_secs(3) {
                self.toast = None;
                return;
            }
            egui::Area::new(Id::new("toast"))
                .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -76.0))
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(&*arabic::shape(s));
                    });
                });
            ctx.request_repaint_after(Duration::from_millis(400));
        }
    }
}

impl eframe::App for FmApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !ctx.input(|i| i.pointer.any_down()) {
            self.ignore_click = false;
        }
        if !self.perm_ok {
            self.perm_screen(ctx);
            return;
        }
        self.poll_job(ctx);
        if self.editor.is_some() {
            self.editor_ui(ctx);
            self.toast_ui(ctx);
            return;
        }
        self.main_ui(ctx);
        self.menu_ui(ctx);
        self.dialog_ui(ctx);
        self.toast_ui(ctx);
    }
}
