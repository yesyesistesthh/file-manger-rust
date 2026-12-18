use eframe::egui::Color32;
use std::{collections::HashSet, sync::OnceLock};

const PLAIN: Color32 = Color32::from_rgb(212, 212, 212);
const KEYWORD: Color32 = Color32::from_rgb(197, 134, 192);
const STRING: Color32 = Color32::from_rgb(206, 145, 120);
const COMMENT: Color32 = Color32::from_rgb(106, 153, 85);
const NUMBER: Color32 = Color32::from_rgb(181, 206, 168);
const TYPE: Color32 = Color32::from_rgb(78, 201, 176);
const FUNC: Color32 = Color32::from_rgb(220, 220, 170);

#[derive(Clone, Copy, PartialEq)]
enum Sq {
    None,
    Str,  // 'text' is a string
    Char, // 'x' is a char literal (Rust, C, Java...)
}

pub struct Lang {
    pub name: &'static str,
    exts: &'static [&'static str],
    kw: HashSet<&'static str>,
    line: &'static [&'static str],
    block: &'static [(&'static str, &'static str)],
    sq: Sq,
    triple: bool,
    hash_dir: bool,
    markup: bool,
    lua_long: bool,
    bt: bool,
}

fn mk(
    name: &'static str,
    exts: &'static [&'static str],
    kw: &'static str,
    line: &'static [&'static str],
    block: &'static [(&'static str, &'static str)],
    sq: Sq,
) -> Lang {
    Lang {
        name,
        exts,
        kw: kw.split_whitespace().collect(),
        line,
        block,
        sq,
        triple: false,
        hash_dir: false,
        markup: false,
        lua_long: false,
        bt: false,
    }
}

const SLASH: &[&str] = &["//"];
const CBLOCK: &[(&str, &str)] = &[("/*", "*/")];

const C_KW: &str = "auto break case char const continue default do double else enum extern float for goto if inline int long register restrict return short signed sizeof static struct switch typedef union unsigned void volatile while NULL true false bool";
const LUA_KW: &str = "and break do else elseif end false for function goto if in local nil not or repeat return then true until while";

fn build() -> Vec<Lang> {
    vec![
        mk("Rust", &["rs"], "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while macro_rules i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize f32 f64 bool char str", SLASH, CBLOCK, Sq::Char),
        Lang { hash_dir: true, ..mk("C", &["c", "h"], C_KW, SLASH, CBLOCK, Sq::Char) },
        Lang { hash_dir: true, ..mk("C++", &["cpp", "cc", "cxx", "hpp", "hh", "hxx", "ino"], "auto break case char const continue default do double else enum extern float for goto if inline int long register return short signed sizeof static struct switch typedef union unsigned void volatile while NULL true false bool class namespace template typename using public private protected virtual override new delete this try catch throw operator nullptr constexpr noexcept explicit friend mutable final decltype static_cast dynamic_cast reinterpret_cast const_cast", SLASH, CBLOCK, Sq::Char) },
        Lang { hash_dir: true, ..mk("C#", &["cs", "csx"], "abstract as async await base bool break byte case catch char checked class const continue decimal default delegate do double else enum event explicit extern false finally fixed float for foreach goto if implicit in int interface internal is lock long namespace new null object operator out override params private protected public readonly ref return sbyte sealed short sizeof static string struct switch this throw true try typeof uint ulong unchecked unsafe ushort using var virtual void volatile while yield record get set init", SLASH, CBLOCK, Sq::Char) },
        mk("Java", &["java"], "abstract assert boolean break byte case catch char class const continue default do double else enum extends final finally float for goto if implements import instanceof int interface long native new null package private protected public return short static strictfp super switch synchronized this throw throws transient true false try var void volatile while record", SLASH, CBLOCK, Sq::Char),
        Lang { triple: true, ..mk("Kotlin", &["kt", "kts"], "abstract as break by catch class companion const constructor continue data do else enum false finally for fun if import in interface is lateinit null object open override package private protected public return sealed super this throw true try typealias val var when while", SLASH, CBLOCK, Sq::Char) },
        Lang { bt: true, ..mk("Go", &["go"], "break case chan const continue default defer else fallthrough for func go goto if import interface map package range return select struct switch type var nil true false", SLASH, CBLOCK, Sq::Char) },
        Lang { bt: true, ..mk("JS/TS", &["js", "mjs", "cjs", "ts", "jsx", "tsx"], "async await break case catch class const continue debugger default delete do else export extends false finally for function if import in instanceof let new null of return super switch this throw true try typeof undefined var void while with yield static get set interface type enum implements readonly number string boolean any", SLASH, CBLOCK, Sq::Str) },
        mk("JSON", &["json"], "true false null", &[], &[], Sq::Str),
        Lang { triple: true, ..mk("Python", &["py", "pyw", "pyi"], "False None True and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield self match case", &["#"], &[], Sq::Str) },
        Lang { lua_long: true, ..mk("Lua", &["lua"], LUA_KW, &["--"], &[("--[[", "]]")], Sq::Str) },
        Lang { lua_long: true, ..mk("Luau", &["luau"], "and break continue do else elseif end export false for function if in local nil not or repeat return then true type typeof until while", &["--"], &[("--[[", "]]")], Sq::Str) },
        Lang { markup: true, ..mk("HTML/XML", &["html", "htm", "xml", "svg", "xaml", "vue"], "", &[], &[("<!--", "-->")], Sq::None) },
        mk("CSS", &["css", "scss", "less"], "important", &[], CBLOCK, Sq::Str),
        mk("Shell", &["sh", "bash", "zsh"], "if then else elif fi for while do done case esac function in return export local echo exit", &["#"], &[], Sq::Str),
        mk("Config", &["toml", "yaml", "yml", "ini", "cfg", "conf"], "true false", &["#"], &[], Sq::Str),
    ]
}

static LANGS: OnceLock<Vec<Lang>> = OnceLock::new();

pub fn for_ext(ext: &str) -> Option<&'static Lang> {
    let e = ext.to_ascii_lowercase();
    LANGS
        .get_or_init(build)
        .iter()
        .find(|l| l.exts.contains(&e.as_str()))
}

fn find_from(b: &[u8], from: usize, pat: &[u8]) -> Option<usize> {
    if from > b.len() {
        return None;
    }
    b[from..].windows(pat.len()).position(|w| w == pat).map(|p| p + from)
}

/// Colour spans covering the whole text: (start_byte, end_byte, colour), sorted.
pub fn spans(text: &str, lang: Option<&Lang>) -> Vec<(usize, usize, Color32)> {
    let mut out: Vec<(usize, usize, Color32)> = Vec::new();
    let Some(l) = lang else {
        if !text.is_empty() {
            out.push((0, text.len(), PLAIN));
        }
        return out;
    };
    let b = text.as_bytes();
    let n = b.len();
    let bound = |mut e: usize| {
        e = e.min(n);
        while e < n && !text.is_char_boundary(e) {
            e += 1;
        }
        e
    };

    let mut i = 0;
    let mut ps = 0; // start of pending plain text
    while i < n {
        let c = b[i];
        let mut tok: Option<(usize, Color32)> = None;

        // block comments (checked before line comments: Lua --[[ vs --)
        for (o, cl) in l.block {
            if b[i..].starts_with(o.as_bytes()) {
                let end = find_from(b, i + o.len(), cl.as_bytes())
                    .map(|p| p + cl.len())
                    .unwrap_or(n);
                tok = Some((end, COMMENT));
                break;
            }
        }
        if tok.is_none() {
            for p in l.line {
                if b[i..].starts_with(p.as_bytes()) {
                    let end = b[i..].iter().position(|&x| x == b'\n').map(|k| i + k).unwrap_or(n);
                    tok = Some((end, COMMENT));
                    break;
                }
            }
        }

        if tok.is_none() {
            if l.markup && c == b'<' {
                let mut j = i + 1;
                if j < n && matches!(b[j], b'/' | b'!' | b'?') {
                    j += 1;
                }
                while j < n && (b[j].is_ascii_alphanumeric() || matches!(b[j], b'-' | b':' | b'_')) {
                    j += 1;
                }
                if j > i + 1 {
                    tok = Some((j, KEYWORD));
                }
            } else if l.hash_dir && c == b'#' {
                let mut j = i + 1;
                while j < n && b[j].is_ascii_alphabetic() {
                    j += 1;
                }
                if j > i + 1 {
                    tok = Some((j, KEYWORD));
                }
            } else if l.lua_long && b[i..].starts_with(b"[[") {
                let end = find_from(b, i + 2, b"]]").map(|p| p + 2).unwrap_or(n);
                tok = Some((end, STRING));
            } else if c == b'"' || (c == b'\'' && l.sq == Sq::Str && !l.markup) || (c == b'`' && l.bt) {
                let end = if l.triple && (b[i..].starts_with(b"\"\"\"") || b[i..].starts_with(b"'''")) {
                    find_from(b, i + 3, &b[i..i + 3]).map(|p| p + 3).unwrap_or(n)
                } else {
                    let multi = c == b'`';
                    let mut j = i + 1;
                    while j < n {
                        let x = b[j];
                        if x == b'\\' {
                            j += 2;
                            continue;
                        }
                        if x == c {
                            j += 1;
                            break;
                        }
                        if x == b'\n' && !multi {
                            break;
                        }
                        j += 1;
                    }
                    j
                };
                tok = Some((end, STRING));
            } else if c == b'\'' && l.sq == Sq::Char && i + 1 < n {
                if b[i + 1] == b'\\' {
                    let lim = (i + 12).min(n);
                    if let Some(p) = b[i + 2..lim].iter().position(|&x| x == b'\'' || x == b'\n') {
                        if b[i + 2 + p] == b'\'' {
                            tok = Some((i + 3 + p, STRING));
                        }
                    }
                } else {
                    let len = match b[i + 1] {
                        0..=0x7f => 1,
                        0xc0..=0xdf => 2,
                        0xe0..=0xef => 3,
                        _ => 4,
                    };
                    if i + 1 + len < n && b[i + 1 + len] == b'\'' && b[i + 1] != b'\n' {
                        tok = Some((i + 2 + len, STRING));
                    }
                }
            } else if c.is_ascii_digit() {
                let mut j = i + 1;
                while j < n
                    && (b[j].is_ascii_alphanumeric()
                        || b[j] == b'_'
                        || (b[j] == b'.' && j + 1 < n && b[j + 1].is_ascii_digit()))
                {
                    j += 1;
                }
                tok = Some((j, NUMBER));
            } else if c.is_ascii_alphabetic() || c == b'_' || c == b'$' {
                let mut j = i + 1;
                while j < n && (b[j].is_ascii_alphanumeric() || b[j] == b'_' || b[j] == b'$') {
                    j += 1;
                }
                let w = &text[i..j];
                if l.kw.contains(w) {
                    tok = Some((j, KEYWORD));
                } else {
                    let mut k = j;
                    while k < n && (b[k] == b' ' || b[k] == b'\t') {
                        k += 1;
                    }
                    let call = k < n && b[k] == b'(';
                    let mac = l.name == "Rust"
                        && k + 1 < n
                        && b[k] == b'!'
                        && matches!(b[k + 1], b'(' | b'[' | b'{');
                    if call || mac {
                        tok = Some((j, FUNC));
                    } else if c.is_ascii_uppercase() {
                        tok = Some((j, TYPE));
                    } else {
                        i = j; // plain identifier: stay in the pending plain run
                        continue;
                    }
                }
            }
        }

        match tok {
            Some((e, col)) => {
                let e = bound(e).max(i + 1);
                if ps < i {
                    out.push((ps, i, PLAIN));
                }
                out.push((i, e, col));
                i = e;
                ps = e;
            }
            None => i += 1,
        }
    }
    if ps < n {
        out.push((ps, n, PLAIN));
    }
    out
}
