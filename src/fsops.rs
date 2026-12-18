use eframe::egui;
use rayon::prelude::*;
use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc,
    },
};

pub struct Entry {
    pub name: String,
    pub lc: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
}

pub fn list_dir(p: &Path, hidden: bool) -> io::Result<Vec<Entry>> {
    let mut v = Vec::new();
    for e in fs::read_dir(p)? {
        let Ok(e) = e else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        if !hidden && name.starts_with('.') {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        let (is_dir, size) = if ft.is_symlink() {
            match fs::metadata(e.path()) {
                Ok(m) => (m.is_dir(), m.len()),
                Err(_) => (false, 0),
            }
        } else if ft.is_dir() {
            (true, 0)
        } else {
            (false, e.metadata().map(|m| m.len()).unwrap_or(0))
        };
        v.push(Entry {
            lc: name.to_lowercase(),
            name,
            path: e.path(),
            is_dir,
            size,
        });
    }
    v.sort_unstable_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.lc.cmp(&b.lc)));
    Ok(v)
}

pub fn human(n: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut f = n as f64;
    let mut i = 0;
    while f >= 1024.0 && i < 4 {
        f /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{n} B")
    } else {
        format!("{f:.1} {}", U[i])
    }
}

pub fn unique_dest(dir: &Path, name: &OsStr) -> PathBuf {
    let p = dir.join(name);
    if fs::symlink_metadata(&p).is_err() {
        return p;
    }
    let s = name.to_string_lossy();
    let (stem, ext) = match s.rfind('.') {
        Some(i) if i > 0 => (s[..i].to_string(), s[i..].to_string()),
        _ => (s.to_string(), String::new()),
    };
    let mut n = 1;
    loop {
        let c = dir.join(format!("{stem} ({n}){ext}"));
        if fs::symlink_metadata(&c).is_err() {
            return c;
        }
        n += 1;
    }
}

fn copy_tree(src: &Path, dst: &Path, done: &AtomicUsize) -> io::Result<()> {
    let ft = fs::symlink_metadata(src)?.file_type();
    if ft.is_symlink() {
        let t = fs::read_link(src)?;
        std::os::unix::fs::symlink(t, dst)?;
    } else if ft.is_dir() {
        fs::create_dir(dst)?;
        let entries: Vec<_> = fs::read_dir(src)?.collect::<Result<_, _>>()?;
        entries
            .par_iter()
            .try_for_each(|e| copy_tree(&e.path(), &dst.join(e.file_name()), done))?;
    } else {
        // std::fs::copy uses copy_file_range / sendfile on Linux (kernel-side copy)
        fs::copy(src, dst)?;
    }
    done.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

fn delete_tree(p: &Path, done: &AtomicUsize) -> io::Result<()> {
    let md = fs::symlink_metadata(p)?;
    if md.is_dir() {
        let entries: Vec<_> = fs::read_dir(p)?.collect::<Result<_, _>>()?;
        entries
            .par_iter()
            .try_for_each(|e| delete_tree(&e.path(), done))?;
        fs::remove_dir(p)?;
    } else {
        fs::remove_file(p)?;
    }
    done.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

fn into_itself(src: &Path, dst_dir: &Path) -> bool {
    src.is_dir() && dst_dir.starts_with(src)
}

fn copy_item(src: &Path, dst_dir: &Path, done: &AtomicUsize) -> io::Result<()> {
    if into_itself(src, dst_dir) {
        return Err(io::Error::new(io::ErrorKind::Other, "cannot copy a folder into itself"));
    }
    let name = src.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::Other, "bad name"))?;
    copy_tree(src, &unique_dest(dst_dir, name), done)
}

fn move_item(src: &Path, dst_dir: &Path, done: &AtomicUsize) -> io::Result<()> {
    if src.parent() == Some(dst_dir) {
        return Ok(());
    }
    if into_itself(src, dst_dir) {
        return Err(io::Error::new(io::ErrorKind::Other, "cannot move a folder into itself"));
    }
    let name = src.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::Other, "bad name"))?;
    let target = unique_dest(dst_dir, name);
    match fs::rename(src, &target) {
        Ok(()) => {
            done.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        // EXDEV (18): different mount -> parallel copy then parallel delete
        Err(e) if e.raw_os_error() == Some(18) => {
            copy_tree(src, &target, done)?;
            delete_tree(src, done)
        }
        Err(e) => Err(e),
    }
}

#[derive(Clone, Copy)]
pub enum Op {
    Copy,
    Move,
    Delete,
}

pub struct Job {
    pub label: String,
    pub done: Arc<AtomicUsize>,
    pub rx: mpsc::Receiver<Vec<String>>,
}

pub fn spawn(op: Op, srcs: Vec<PathBuf>, dst: Option<PathBuf>, ctx: egui::Context) -> Job {
    let done = Arc::new(AtomicUsize::new(0));
    let d2 = done.clone();
    let (tx, rx) = mpsc::channel();
    let label = match op {
        Op::Copy => "Copying",
        Op::Move => "Moving",
        Op::Delete => "Deleting",
    }
    .to_string();

    std::thread::spawn(move || {
        let errs: Vec<String> = srcs
            .par_iter()
            .filter_map(|s| {
                let r = match op {
                    Op::Delete => delete_tree(s, &d2),
                    Op::Copy => copy_item(s, dst.as_ref().unwrap(), &d2),
                    Op::Move => move_item(s, dst.as_ref().unwrap(), &d2),
                };
                r.err().map(|e| {
                    let n = s
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    format!("{n}: {e}")
                })
            })
            .collect();
        let _ = tx.send(errs);
        ctx.request_repaint();
    });

    Job { label, done, rx }
}
