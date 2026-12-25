// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fonts of the computer: the font folders of the system and of the
//! user. The folders are a parameter of [`scan`].

use crate::font::{FontError, faces};
use crate::{FaceInfo, Font, MAX_FONT_BYTES};
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Folders below a font folder that are looked into.
const MAX_DEPTH: usize = 8;
/// The most font files that are read.
const MAX_FILES: usize = 20_000;
/// File name endings of fonts.
const ENDINGS: [&str; 5] = ["ttf", "otf", "ttc", "otc", "linefont"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Linux,
    Mac,
}

impl Os {
    pub fn this() -> Os {
        if cfg!(target_os = "windows") {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Linux
        }
    }
}

/// A font that was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundFont {
    pub path: PathBuf,
    pub info: FaceInfo,
}

/// A file or folder that could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    pub path: PathBuf,
    pub error: FontError,
}

#[derive(Debug, Clone, Default)]
pub struct FontScan {
    /// Ordered by family, style, path and number in the file.
    pub fonts: Vec<FoundFont>,
    /// Ordered by path.
    pub skipped: Vec<Skipped>,
}

/// The font folders of a system; `var` gives environment variables. Under
/// Linux they hold the folders where a Flatpak sandbox shows the fonts of
/// the host.
pub fn font_dirs(os: Os, var: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let var = |n: &str| var(n).filter(|v| !v.is_empty());
    let home = var("HOME").map(PathBuf::from);
    let mut out: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    match os {
        Os::Windows => {
            if let Some(w) = var("WINDIR").or_else(|| var("SystemRoot")) {
                add(Path::new(&w).join("Fonts"));
            }
            if let Some(l) = var("LOCALAPPDATA") {
                add(Path::new(&l)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Fonts"));
            }
        }
        Os::Linux => {
            if let Some(d) = var("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| home.as_ref().map(|h| h.join(".local/share")))
            {
                add(d.join("fonts"));
            }
            if let Some(h) = &home {
                add(h.join(".fonts"));
            }
            let dirs = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
            for d in dirs.split(':').filter(|d| !d.is_empty()) {
                add(Path::new(d).join("fonts"));
            }
            for d in [
                "/usr/share/fonts",
                "/usr/local/share/fonts",
                "/run/host/fonts",
                "/run/host/local-fonts",
                "/run/host/user-fonts",
            ] {
                add(PathBuf::from(d));
            }
        }
        Os::Mac => {
            add(PathBuf::from("/System/Library/Fonts"));
            add(PathBuf::from("/Library/Fonts"));
            if let Some(h) = &home {
                add(h.join("Library").join("Fonts"));
            }
        }
    }
    out
}

/// The font folders of this computer.
pub fn system_font_dirs() -> Vec<PathBuf> {
    font_dirs(Os::this(), |name| std::env::var(name).ok())
}

fn io(e: std::io::Error) -> FontError {
    FontError::Io(e.to_string())
}

/// The bytes of a font file, refused above [`MAX_FONT_BYTES`].
fn read(path: &Path) -> Result<Vec<u8>, FontError> {
    let file = std::fs::File::open(path).map_err(io)?;
    let meta = file.metadata().map_err(io)?;
    if !meta.is_file() {
        return Err(FontError::Io("not a file".into()));
    }
    if meta.len() > MAX_FONT_BYTES as u64 {
        return Err(FontError::TooLarge(meta.len()));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_FONT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    Ok(bytes)
}

fn walk(dir: &Path, depth: usize, files: &mut BTreeSet<PathBuf>, out: &mut FontScan) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => {
            out.skipped.push(Skipped {
                path: dir.to_owned(),
                error: io(e),
            });
            return;
        }
    };
    // In the order of the names, so that the limit cuts the same every time.
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| Some(e.ok()?.path())).collect();
    paths.sort();
    for path in paths {
        if files.len() >= MAX_FILES {
            return;
        }
        if path.is_dir() {
            if depth < MAX_DEPTH {
                walk(&path, depth + 1, files, out);
            }
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ENDINGS.iter().any(|x| e.eq_ignore_ascii_case(x)))
        {
            files.insert(path);
        }
    }
}

/// The fonts in the folders and their subfolders. A folder that is not there
/// is passed over; what cannot be read is listed.
pub fn scan(dirs: &[PathBuf]) -> FontScan {
    let mut out = FontScan::default();
    let mut files = BTreeSet::new();
    for dir in dirs {
        walk(dir, 0, &mut files, &mut out);
    }
    for path in files {
        match read(&path).and_then(|b| faces(&b)) {
            Ok(all) => out.fonts.extend(all.into_iter().map(|info| FoundFont {
                path: path.clone(),
                info,
            })),
            Err(error) => out.skipped.push(Skipped { path, error }),
        }
    }
    out.fonts.sort_by(|a, b| {
        (&a.info.family, &a.info.style, &a.path, a.info.index).cmp(&(
            &b.info.family,
            &b.info.style,
            &b.path,
            b.info.index,
        ))
    });
    out.skipped.sort_by(|a, b| a.path.cmp(&b.path));
    out.skipped.dedup();
    out
}

/// Face `index` of the font file at `path`.
pub fn load(path: &Path, index: u32) -> Result<Font, FontError> {
    Font::from_bytes(read(path)?, index)
}
