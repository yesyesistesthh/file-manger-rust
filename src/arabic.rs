//! egui does not shape Arabic, so letters appear isolated and left-to-right.
//! This module joins letters (presentation forms B) and reorders RTL text visually.

use std::borrow::Cow;
use unicode_bidi::{BidiInfo, Level};

// (char, [isolated, final, initial, medial]) - 0 = form does not exist
const T: &[(u32, [u32; 4])] = &[
    (0x0621, [0xFE80, 0, 0, 0]),
    (0x0622, [0xFE81, 0xFE82, 0, 0]),
    (0x0623, [0xFE83, 0xFE84, 0, 0]),
    (0x0624, [0xFE85, 0xFE86, 0, 0]),
    (0x0625, [0xFE87, 0xFE88, 0, 0]),
    (0x0626, [0xFE89, 0xFE8A, 0xFE8B, 0xFE8C]),
    (0x0627, [0xFE8D, 0xFE8E, 0, 0]),
    (0x0628, [0xFE8F, 0xFE90, 0xFE91, 0xFE92]),
    (0x0629, [0xFE93, 0xFE94, 0, 0]),
    (0x062A, [0xFE95, 0xFE96, 0xFE97, 0xFE98]),
    (0x062B, [0xFE99, 0xFE9A, 0xFE9B, 0xFE9C]),
    (0x062C, [0xFE9D, 0xFE9E, 0xFE9F, 0xFEA0]),
    (0x062D, [0xFEA1, 0xFEA2, 0xFEA3, 0xFEA4]),
    (0x062E, [0xFEA5, 0xFEA6, 0xFEA7, 0xFEA8]),
    (0x062F, [0xFEA9, 0xFEAA, 0, 0]),
    (0x0630, [0xFEAB, 0xFEAC, 0, 0]),
    (0x0631, [0xFEAD, 0xFEAE, 0, 0]),
    (0x0632, [0xFEAF, 0xFEB0, 0, 0]),
    (0x0633, [0xFEB1, 0xFEB2, 0xFEB3, 0xFEB4]),
    (0x0634, [0xFEB5, 0xFEB6, 0xFEB7, 0xFEB8]),
    (0x0635, [0xFEB9, 0xFEBA, 0xFEBB, 0xFEBC]),
    (0x0636, [0xFEBD, 0xFEBE, 0xFEBF, 0xFEC0]),
    (0x0637, [0xFEC1, 0xFEC2, 0xFEC3, 0xFEC4]),
    (0x0638, [0xFEC5, 0xFEC6, 0xFEC7, 0xFEC8]),
    (0x0639, [0xFEC9, 0xFECA, 0xFECB, 0xFECC]),
    (0x063A, [0xFECD, 0xFECE, 0xFECF, 0xFED0]),
    (0x0640, [0x0640, 0x0640, 0x0640, 0x0640]),
    (0x0641, [0xFED1, 0xFED2, 0xFED3, 0xFED4]),
    (0x0642, [0xFED5, 0xFED6, 0xFED7, 0xFED8]),
    (0x0643, [0xFED9, 0xFEDA, 0xFEDB, 0xFEDC]),
    (0x0644, [0xFEDD, 0xFEDE, 0xFEDF, 0xFEE0]),
    (0x0645, [0xFEE1, 0xFEE2, 0xFEE3, 0xFEE4]),
    (0x0646, [0xFEE5, 0xFEE6, 0xFEE7, 0xFEE8]),
    (0x0647, [0xFEE9, 0xFEEA, 0xFEEB, 0xFEEC]),
    (0x0648, [0xFEED, 0xFEEE, 0, 0]),
    (0x0649, [0xFEEF, 0xFEF0, 0, 0]),
    (0x064A, [0xFEF1, 0xFEF2, 0xFEF3, 0xFEF4]),
    // Persian / Urdu extras
    (0x067E, [0xFB56, 0xFB57, 0xFB58, 0xFB59]),
    (0x0686, [0xFB7A, 0xFB7B, 0xFB7C, 0xFB7D]),
    (0x0698, [0xFB8A, 0xFB8B, 0, 0]),
    (0x06A9, [0xFB8E, 0xFB8F, 0xFB90, 0xFB91]),
    (0x06AF, [0xFB92, 0xFB93, 0xFB94, 0xFB95]),
    (0x06CC, [0xFBFC, 0xFBFD, 0xFBFE, 0xFBFF]),
];

fn entry(c: char) -> Option<[u32; 4]> {
    let c = c as u32;
    T.iter().find(|(k, _)| *k == c).map(|(_, v)| *v)
}

fn is_transparent(c: char) -> bool {
    matches!(c as u32, 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06ED)
}

pub fn has_arabic(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c as u32, 0x0600..=0x06FF | 0x0750..=0x077F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
    })
}

/// Returns text ready to be drawn left-to-right by egui. No-op for non-Arabic text.
pub fn shape(s: &str) -> Cow<'_, str> {
    if !has_arabic(s) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    for (i, line) in s.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&visual(line));
    }
    Cow::Owned(out)
}

fn visual(line: &str) -> String {
    let joined = reshape(line, true);
    let info = BidiInfo::new(&joined, None);
    let mut r = String::with_capacity(joined.len());
    for p in &info.paragraphs {
        r.push_str(&info.reorder_line(p, p.range.clone()));
    }
    r
}

fn next_non_transparent(cs: &[char], mut i: usize) -> Option<char> {
    while i < cs.len() {
        if !is_transparent(cs[i]) {
            return Some(cs[i]);
        }
        i += 1;
    }
    None
}

fn reshape(line: &str, lig: bool) -> String {
    let cs: Vec<char> = line.chars().collect();
    let n = cs.len();
    let mut out = String::with_capacity(line.len());
    let mut prev_dual = false;
    let mut i = 0;
    while i < n {
        let c = cs[i];
        if is_transparent(c) {
            out.push(c);
            i += 1;
            continue;
        }
        let Some(f) = entry(c) else {
            out.push(c);
            prev_dual = false;
            i += 1;
            continue;
        };
        // lam + alef ligatures
        if lig && c == '\u{0644}' {
            if let Some(&nx) = cs.get(i + 1) {
                let lig = match nx {
                    '\u{0622}' => Some((0xFEF5, 0xFEF6)),
                    '\u{0623}' => Some((0xFEF7, 0xFEF8)),
                    '\u{0625}' => Some((0xFEF9, 0xFEFA)),
                    '\u{0627}' => Some((0xFEFB, 0xFEFC)),
                    _ => None,
                };
                if let Some((iso, fin)) = lig {
                    out.push(char::from_u32(if prev_dual { fin } else { iso }).unwrap());
                    prev_dual = false;
                    i += 2;
                    continue;
                }
            }
        }
        let dual = f[2] != 0;
        let next_conn = dual
            && next_non_transparent(&cs, i + 1)
                .and_then(entry)
                .map_or(false, |e| e[1] != 0);
        let form = match (prev_dual, next_conn) {
            (true, true) => f[3],
            (true, false) => f[1],
            (false, true) => f[2],
            (false, false) => f[0],
        };
        let form = if form == 0 { f[0] } else { form };
        out.push(char::from_u32(form).unwrap());
        prev_dual = dual;
        i += 1;
    }
    out
}

// ───────────── 1:1 layout for the editor (no ligatures, so char counts match) ─────────────

pub struct LineView {
    pub chars: Vec<char>, // shaped chars, logical order (same count as the input line)
    pub vis: Vec<usize>,  // visual position -> logical index
    pub rtl: Vec<bool>,   // per logical char: drawn right-to-left
}

fn has_rtl(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
    })
}

pub fn mirror(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '\u{00AB}' => '\u{00BB}',
        '\u{00BB}' => '\u{00AB}',
        _ => c,
    }
}

/// `force_ltr`: keep a left-to-right base direction (code files); otherwise auto-detect.
pub fn layout_line(line: &str, force_ltr: bool) -> LineView {
    let orig: Vec<char> = line.chars().collect();
    let n = orig.len();
    let ident = |orig: Vec<char>| LineView {
        vis: (0..n).collect(),
        rtl: vec![false; n],
        chars: orig,
    };
    if n == 0 || !has_rtl(line) {
        return ident(orig);
    }
    let shaped = reshape(line, false);
    let chars: Vec<char> = shaped.chars().collect();
    if chars.len() != n {
        return ident(orig);
    }
    let info = BidiInfo::new(&shaped, if force_ltr { Some(Level::ltr()) } else { None });
    if info.paragraphs.len() != 1 {
        return ident(orig);
    }
    let para = &info.paragraphs[0];
    let (levels, runs) = info.visual_runs(para, para.range.clone());
    let mut b2c = vec![0usize; shaped.len() + 1];
    let mut rtl = vec![false; n];
    for (ci, (bo, _)) in shaped.char_indices().enumerate() {
        b2c[bo] = ci;
        rtl[ci] = levels[bo].is_rtl();
    }
    let mut vis = Vec::with_capacity(n);
    for run in runs {
        let lvl = levels[run.start];
        let mut idx: Vec<usize> = shaped[run.clone()]
            .char_indices()
            .map(|(bo, _)| b2c[run.start + bo])
            .collect();
        if lvl.is_rtl() {
            idx.reverse();
        }
        vis.extend(idx);
    }
    if vis.len() != n {
        return ident(orig);
    }
    LineView { chars, vis, rtl }
}
