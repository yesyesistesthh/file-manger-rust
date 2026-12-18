//! Custom text editing core: bidi/Arabic-aware layout, cursor logic, painting and an
//! on-screen keyboard (English / Arabic / Arabic extras / symbols).
//! Needed because egui's TextEdit cannot shape Arabic or reorder RTL text, and
//! Android NativeActivity gives no IME composition.

use crate::{
    arabic::{self, LineView},
    highlight::{self, Lang},
};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, RichText, Sense, Stroke};

pub const PLAIN_COL: Color32 = Color32::from_rgb(212, 212, 212);
const ACCENT: Color32 = Color32::from_rgb(110, 150, 255);
const ACCENT_DIM: Color32 = Color32::from_rgb(60, 80, 140);

// ───────────────────────── line layout ─────────────────────────

pub struct LL {
    pub v: LineView,
    pub disp: Vec<char>, // visual order
    pub gx: Vec<f32>,    // x of each visual glyph
    pub adv: Vec<f32>,   // advance of each visual glyph
    pub pos: Vec<usize>, // logical -> visual
}

pub fn make_ll(line: &str, force_ltr: bool, gw: &dyn Fn(char) -> f32) -> LL {
    let v = arabic::layout_line(line, force_ltr);
    let n = v.chars.len();
    let mut disp = Vec::with_capacity(n);
    let mut gx = Vec::with_capacity(n);
    let mut adv = Vec::with_capacity(n);
    let mut pos = vec![0usize; n];
    let mut x = 0.0;
    for vi in 0..n {
        let l = v.vis[vi];
        let c = if v.rtl[l] { arabic::mirror(v.chars[l]) } else { v.chars[l] };
        let w = if c == '\t' { 4.0 * gw(' ') } else { gw(c) };
        disp.push(c);
        gx.push(x);
        adv.push(w);
        pos[l] = vi;
        x += w;
    }
    LL { v, disp, gx, adv, pos }
}

impl LL {
    /// x position of the caret placed before logical char `k` (k == len -> after the last one).
    pub fn cursor_x(&self, k: usize) -> f32 {
        let n = self.v.chars.len();
        if n == 0 {
            return 0.0;
        }
        if k < n {
            let v = self.pos[k];
            if self.v.rtl[k] { self.gx[v] + self.adv[v] } else { self.gx[v] }
        } else {
            let l = n - 1;
            let v = self.pos[l];
            if self.v.rtl[l] { self.gx[v] } else { self.gx[v] + self.adv[v] }
        }
    }

    /// logical caret index for a tap at x (relative to the text origin).
    pub fn hit(&self, x: f32) -> usize {
        let n = self.v.chars.len();
        if n == 0 {
            return 0;
        }
        for v in 0..n {
            if x < self.gx[v] + self.adv[v] / 2.0 {
                let l = self.v.vis[v];
                return if self.v.rtl[l] { l + 1 } else { l };
            }
        }
        let l = self.v.vis[n - 1];
        if self.v.rtl[l] { l } else { l + 1 }
    }
}

pub fn paint_line(p: &egui::Painter, origin: Pos2, ll: &LL, colors: &[Color32], font: &FontId) {
    let n = ll.disp.len();
    let color_at = |v: usize| colors.get(ll.v.vis[v]).copied().unwrap_or(PLAIN_COL);
    let mut v = 0;
    while v < n {
        if ll.disp[v] == '\t' || ll.disp[v] == ' ' {
            v += 1;
            continue;
        }
        let col = color_at(v);
        let mut s = String::new();
        s.push(ll.disp[v]);
        let mut e = v + 1;
        while e < n && ll.disp[e] != '\t' && color_at(e) == col {
            s.push(ll.disp[e]);
            e += 1;
        }
        p.text(pos2(origin.x + ll.gx[v], origin.y), Align2::LEFT_TOP, s, font.clone(), col);
        v = e;
    }
}

// ───────────────────────── document ─────────────────────────

#[derive(Clone, Debug)]
pub enum EditOp {
    Insert(String),
    Backspace,
    Delete,
    Enter,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

pub struct Doc {
    pub text: String,
    pub cur: usize, // byte offset, always on a char boundary
    pub starts: Vec<usize>,
    pub spans: Vec<(usize, usize, Color32)>,
    pub lang: Option<&'static Lang>,
    pub want_x: Option<f32>,
    pub single: bool,
    pub max_cols: usize,
    pub edits: u64,
}

impl Doc {
    pub fn new(text: String, lang: Option<&'static Lang>, single: bool) -> Self {
        let mut d = Doc {
            cur: text.len(),
            text,
            starts: vec![0],
            spans: vec![],
            lang,
            want_x: None,
            single,
            max_cols: 0,
            edits: 0,
        };
        d.rebuild();
        d.edits = 0;
        d
    }

    pub fn rebuild(&mut self) {
        self.edits += 1;
        self.starts.clear();
        self.starts.push(0);
        for (i, b) in self.text.bytes().enumerate() {
            if b == b'\n' {
                self.starts.push(i + 1);
            }
        }
        self.spans = if self.text.len() > 400_000 {
            vec![(0, self.text.len(), PLAIN_COL)]
        } else {
            highlight::spans(&self.text, self.lang)
        };
        self.max_cols = (0..self.starts.len())
            .map(|i| self.line_str(i).chars().count())
            .max()
            .unwrap_or(0);
    }

    pub fn nlines(&self) -> usize {
        self.starts.len()
    }

    pub fn line_str(&self, i: usize) -> &str {
        let s = self.starts[i];
        let e = if i + 1 < self.starts.len() { self.starts[i + 1] - 1 } else { self.text.len() };
        let l = &self.text[s..e];
        l.strip_suffix('\r').unwrap_or(l)
    }

    pub fn line_colors(&self, i: usize) -> Vec<Color32> {
        let ls = self.starts[i];
        let line = self.line_str(i);
        let mut out = Vec::with_capacity(line.len());
        let mut si = self.spans.partition_point(|s| s.1 <= ls);
        for (bo, _) in line.char_indices() {
            let ab = ls + bo;
            while si < self.spans.len() && self.spans[si].1 <= ab {
                si += 1;
            }
            out.push(self.spans.get(si).map(|s| s.2).unwrap_or(PLAIN_COL));
        }
        out
    }

    pub fn cursor_line_col(&self) -> (usize, usize) {
        let li = self.starts.partition_point(|&s| s <= self.cur).saturating_sub(1);
        let s = self.starts[li];
        (li, self.text[s..self.cur].chars().count())
    }

    fn set_lc(&mut self, li: usize, col: usize) {
        let b = {
            let line = self.line_str(li);
            line.char_indices().nth(col).map(|(b, _)| b).unwrap_or(line.len())
        };
        self.cur = self.starts[li] + b;
    }

    pub fn set_cursor(&mut self, li: usize, col: usize) {
        let li = li.min(self.nlines() - 1);
        self.set_lc(li, col);
        self.want_x = None;
    }

    fn bump(&mut self) {
        self.rebuild();
        self.want_x = None;
    }

    fn insert(&mut self, s: &str) {
        self.text.insert_str(self.cur, s);
        self.cur += s.len();
        self.bump();
    }

    /// Applies one edit. Returns true when Enter was pressed in a single-line doc.
    pub fn apply(&mut self, op: &EditOp, gw: &dyn Fn(char) -> f32) -> bool {
        let ltr = self.lang.is_some();
        let mut enter = false;
        match op {
            EditOp::Insert(s) => {
                if self.single {
                    let s: String = s.chars().filter(|c| *c != '\n' && *c != '\r').collect();
                    self.insert(&s);
                } else {
                    self.insert(s);
                }
            }
            EditOp::Backspace => {
                if self.cur > 0 {
                    let p = self.text[..self.cur].char_indices().next_back().map(|(b, _)| b).unwrap_or(0);
                    self.text.drain(p..self.cur);
                    self.cur = p;
                    self.bump();
                }
            }
            EditOp::Delete => {
                if self.cur < self.text.len() {
                    let c = self.text[self.cur..].chars().next().unwrap();
                    self.text.drain(self.cur..self.cur + c.len_utf8());
                    self.bump();
                }
            }
            EditOp::Enter => {
                if self.single {
                    enter = true;
                } else {
                    let (li, col) = self.cursor_line_col();
                    let ind: String = self
                        .line_str(li)
                        .chars()
                        .take_while(|c| *c == ' ' || *c == '\t')
                        .take(col)
                        .collect();
                    let ins = format!("\n{ind}");
                    self.insert(&ins);
                }
            }
            EditOp::Left => self.move_h(true, ltr, gw),
            EditOp::Right => self.move_h(false, ltr, gw),
            EditOp::Up => self.move_v(true, ltr, gw),
            EditOp::Down => self.move_v(false, ltr, gw),
            EditOp::Home => {
                let (li, _) = self.cursor_line_col();
                self.set_lc(li, 0);
                self.want_x = None;
            }
            EditOp::End => {
                let (li, _) = self.cursor_line_col();
                let n = self.line_str(li).chars().count();
                self.set_lc(li, n);
                self.want_x = None;
            }
        }
        enter
    }

    /// Visual left/right: picks the nearest caret stop on that side (works in RTL runs).
    fn move_h(&mut self, left: bool, ltr: bool, gw: &dyn Fn(char) -> f32) {
        let (li, col) = self.cursor_line_col();
        let (n, ll) = {
            let line = self.line_str(li);
            (line.chars().count(), make_ll(line, ltr, gw))
        };
        let cx = ll.cursor_x(col);
        let mut best: Option<(f32, usize)> = None;
        for k in 0..=n {
            let x = ll.cursor_x(k);
            let ok = if left { x < cx - 0.5 } else { x > cx + 0.5 };
            if !ok {
                continue;
            }
            best = match best {
                None => Some((x, k)),
                Some((bx, bk)) => {
                    let better = if left { x > bx + 0.01 } else { x < bx - 0.01 };
                    let tie = (x - bx).abs() <= 0.01
                        && (k as i64 - col as i64).abs() < (bk as i64 - col as i64).abs();
                    if better || tie { Some((x, k)) } else { Some((bx, bk)) }
                }
            };
        }
        match best {
            Some((_, k)) => self.set_lc(li, k),
            None => {
                if left {
                    if li > 0 {
                        let m = self.line_str(li - 1).chars().count();
                        self.set_lc(li - 1, m);
                    }
                } else if li + 1 < self.nlines() {
                    self.set_lc(li + 1, 0);
                }
            }
        }
        self.want_x = None;
    }

    fn move_v(&mut self, up: bool, ltr: bool, gw: &dyn Fn(char) -> f32) {
        let (li, col) = self.cursor_line_col();
        let x = match self.want_x {
            Some(x) => x,
            None => make_ll(self.line_str(li), ltr, gw).cursor_x(col),
        };
        let t = if up {
            if li == 0 {
                return;
            }
            li - 1
        } else {
            if li + 1 >= self.nlines() {
                return;
            }
            li + 1
        };
        let k = make_ll(self.line_str(t), ltr, gw).hit(x);
        self.set_lc(t, k);
        self.want_x = Some(x);
    }
}

// ───────────────────────── physical keyboard ─────────────────────────

pub fn physical_ops(ctx: &egui::Context) -> Vec<EditOp> {
    ctx.input(|i| {
        let mut v = Vec::new();
        for e in &i.events {
            match e {
                egui::Event::Text(t) => v.push(EditOp::Insert(t.clone())),
                egui::Event::Key { key, pressed: true, .. } => match key {
                    egui::Key::Backspace => v.push(EditOp::Backspace),
                    egui::Key::Delete => v.push(EditOp::Delete),
                    egui::Key::Enter => v.push(EditOp::Enter),
                    egui::Key::ArrowLeft => v.push(EditOp::Left),
                    egui::Key::ArrowRight => v.push(EditOp::Right),
                    egui::Key::ArrowUp => v.push(EditOp::Up),
                    egui::Key::ArrowDown => v.push(EditOp::Down),
                    egui::Key::Home => v.push(EditOp::Home),
                    egui::Key::End => v.push(EditOp::End),
                    egui::Key::Tab => v.push(EditOp::Insert("    ".into())),
                    _ => {}
                },
                _ => {}
            }
        }
        v
    })
}

// ───────────────────────── single-line field ─────────────────────────

pub fn field_ui(ui: &mut egui::Ui, doc: &mut Doc, font: &FontId) {
    let lh = ui.fonts(|f| f.row_height(font));
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), lh + 16.0), Sense::click());
    ui.painter().rect(rect, 8.0, Color32::from_rgb(12, 12, 15), Stroke::new(1.0, ACCENT));
    let p = ui.painter().with_clip_rect(rect.shrink(2.0));
    let line = doc.line_str(0).to_owned();
    let ll = ui.fonts(|f| make_ll(&line, false, &|c| f.glyph_width(font, c)));
    let (_, col) = doc.cursor_line_col();
    let cx = ll.cursor_x(col);
    let shift = (cx - (rect.width() - 30.0)).max(0.0);
    let origin = pos2(rect.left() + 10.0 - shift, rect.top() + 8.0);
    paint_line(&p, origin, &ll, &[], font);
    let blink = ((ui.input(|i| i.time) * 2.0) as i64) % 2 == 0;
    if blink {
        let x = origin.x + cx;
        p.line_segment([pos2(x, rect.top() + 6.0), pos2(x, rect.bottom() - 6.0)], Stroke::new(2.0, ACCENT));
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    if resp.clicked() {
        if let Some(pp) = resp.interact_pointer_pos() {
            doc.set_cursor(0, ll.hit(pp.x - origin.x));
        }
    }
}

// ───────────────────────── on-screen keyboard ─────────────────────────

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Page {
    #[default]
    En,
    Ar,
    Ar2,
    Sym,
}

#[derive(Default)]
pub struct KbState {
    pub page: Page,
    pub shift: bool,
    bs_start: Option<f64>,
    bs_last: f64,
}

const EN_L: [&[&str]; 3] = [
    &["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
    &["a", "s", "d", "f", "g", "h", "j", "k", "l"],
    &["z", "x", "c", "v", "b", "n", "m"],
];
const EN_U: [&[&str]; 3] = [
    &["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
    &["A", "S", "D", "F", "G", "H", "J", "K", "L"],
    &["Z", "X", "C", "V", "B", "N", "M"],
];
const AR: [&[&str]; 3] = [
    &["ض", "ص", "ث", "ق", "ف", "غ", "ع", "ه", "خ", "ح", "ج", "د"],
    &["ش", "س", "ي", "ب", "ل", "ا", "ت", "ن", "م", "ك", "ط"],
    &["ئ", "ء", "ؤ", "ر", "لا", "ى", "ة", "و", "ز", "ظ", "ذ"],
];
const AR2: [&[&str]; 3] = [
    &["\u{064E}", "\u{064F}", "\u{0650}", "\u{064B}", "\u{064C}", "\u{064D}", "\u{0651}", "\u{0652}", "\u{0670}", "\u{0640}"],
    &["پ", "چ", "ژ", "گ", "ک", "ی", "،", "؛", "؟", "٪"],
    &["٠", "١", "٢", "٣", "٤", "٥", "٦", "٧", "٨", "٩"],
];
const SYM: [&[&str]; 4] = [
    &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
    &["@", "#", "$", "%", "&", "*", "(", ")", "-", "+", "="],
    &["{", "}", "[", "]", "<", ">", "/", "\\", "|", ";", ":"],
    &["\"", "'", ",", ".", "!", "?", "_", "~", "`", "^"],
];

enum Ctl {
    Shift,
    Left,
    Up,
    Down,
    Right,
    Tab,
    Space,
    Bs,
    Enter,
}

pub fn keyboard_ui(ui: &mut egui::Ui, kb: &mut KbState) -> Vec<EditOp> {
    let mut ops = Vec::new();
    let rows: Vec<&[&str]> = match (kb.page, kb.shift) {
        (Page::En, false) => EN_L.to_vec(),
        (Page::En, true) => EN_U.to_vec(),
        (Page::Ar, _) => AR.to_vec(),
        (Page::Ar2, _) => AR2.to_vec(),
        (Page::Sym, _) => SYM.to_vec(),
    };
    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);

    // page selector
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 12.0) / 4.0;
        for (p, l) in [(Page::En, "ABC"), (Page::Ar, "عربي"), (Page::Ar2, "ـَ ـِ پ"), (Page::Sym, "123")] {
            let mut b = egui::Button::new(RichText::new(arabic::shape(l).into_owned()).size(15.0));
            if kb.page == p {
                b = b.fill(ACCENT_DIM);
            }
            if ui.add_sized([w, 34.0], b).clicked() {
                kb.page = p;
            }
        }
    });

    for row in rows {
        let n = row.len();
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 4.0 * (n as f32 - 1.0)) / n as f32;
            for &k in row {
                let is_mark = k.chars().next().map_or(false, |c| matches!(c as u32, 0x064B..=0x065F | 0x0670));
                let label = if is_mark { format!("\u{0640}{k}") } else { k.to_string() };
                let label = arabic::shape(&label).into_owned();
                if ui.add_sized([w, 40.0], egui::Button::new(RichText::new(label).size(18.0))).clicked() {
                    ops.push(EditOp::Insert(k.to_string()));
                    if kb.shift {
                        kb.shift = false;
                    }
                }
            }
        });
    }

    let ctl = [
        (Ctl::Shift, "⇧", 1.2f32),
        (Ctl::Left, "◀", 1.0),
        (Ctl::Up, "▲", 1.0),
        (Ctl::Down, "▼", 1.0),
        (Ctl::Right, "▶", 1.0),
        (Ctl::Tab, "Tab", 1.3),
        (Ctl::Space, "space", 3.0),
        (Ctl::Bs, "⌫", 1.4),
        (Ctl::Enter, "↵", 1.4),
    ];
    let mut bs_down = false;
    ui.horizontal(|ui| {
        let items: Vec<&(Ctl, &str, f32)> = ctl
            .iter()
            .filter(|t| !matches!(t.0, Ctl::Shift) || kb.page == Page::En)
            .collect();
        let sum: f32 = items.iter().map(|t| t.2).sum();
        let avail = ui.available_width() - 4.0 * (items.len() as f32 - 1.0);
        for t in items {
            let mut b = egui::Button::new(RichText::new(t.1).size(16.0));
            if matches!(t.0, Ctl::Shift) && kb.shift {
                b = b.fill(ACCENT_DIM);
            }
            let r = ui.add_sized([avail * t.2 / sum, 40.0], b);
            if matches!(t.0, Ctl::Bs) {
                bs_down = r.is_pointer_button_down_on();
                continue;
            }
            if r.clicked() {
                match t.0 {
                    Ctl::Shift => kb.shift = !kb.shift,
                    Ctl::Left => ops.push(EditOp::Left),
                    Ctl::Up => ops.push(EditOp::Up),
                    Ctl::Down => ops.push(EditOp::Down),
                    Ctl::Right => ops.push(EditOp::Right),
                    Ctl::Tab => ops.push(EditOp::Insert("    ".into())),
                    Ctl::Space => ops.push(EditOp::Insert(" ".into())),
                    Ctl::Enter => ops.push(EditOp::Enter),
                    Ctl::Bs => {}
                }
            }
        }
    });

    // backspace with key repeat
    let now = ui.input(|i| i.time);
    if bs_down {
        match kb.bs_start {
            None => {
                kb.bs_start = Some(now);
                kb.bs_last = now;
                ops.push(EditOp::Backspace);
            }
            Some(s) => {
                if now - s > 0.4 && now - kb.bs_last > 0.06 {
                    ops.push(EditOp::Backspace);
                    kb.bs_last = now;
                }
            }
        }
        ui.ctx().request_repaint();
    } else {
        kb.bs_start = None;
    }
    ops
}
