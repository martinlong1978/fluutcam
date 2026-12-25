// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finding fonts, in folders that the test makes.

mod common;

use common::*;
use fluut_art::system::{Os, font_dirs, load, scan};
use std::path::{Path, PathBuf};

fn env(name: &str) -> Option<String> {
    match name {
        "WINDIR" => Some("win".into()),
        "LOCALAPPDATA" => Some("local".into()),
        "HOME" => Some("home".into()),
        _ => None,
    }
}

#[test]
fn folders_of_each_system() {
    let p = |a: &str| PathBuf::from(a);
    let win = font_dirs(Os::Windows, env);
    assert_eq!(
        win,
        [
            p("win").join("Fonts"),
            p("local").join("Microsoft").join("Windows").join("Fonts")
        ]
    );
    let linux = font_dirs(Os::Linux, env);
    for d in [
        p("/usr/share/fonts"),
        p("/usr/local/share/fonts"),
        p("home").join(".local/share").join("fonts"),
        p("home").join(".fonts"),
        p("/run/host/fonts"),
    ] {
        assert!(linux.contains(&d), "{d:?} not in {linux:?}");
    }
    let xdg = font_dirs(Os::Linux, |n| match n {
        "XDG_DATA_HOME" => Some("/x/home".into()),
        "XDG_DATA_DIRS" => Some("/x/a:/usr/share".into()),
        _ => env(n),
    });
    assert!(xdg.contains(&p("/x/home").join("fonts")));
    assert!(xdg.contains(&p("/x/a").join("fonts")));
    assert_eq!(
        xdg.iter().filter(|d| **d == p("/usr/share/fonts")).count(),
        1
    );
    let mac = font_dirs(Os::Mac, env);
    assert!(mac.contains(&p("/System/Library/Fonts")));
    assert!(mac.contains(&p("home").join("Library").join("Fonts")));
    assert!(font_dirs(Os::Windows, |_| None).is_empty());
}

fn folder(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn scans_folders() {
    let dir = folder("scan");
    let mut a = Spec::new(vec![glyph('H', 600, vec![cw(0, 0, 500, 700)])]);
    a.family = "Zed".into();
    let mut b = a.clone();
    b.family = "Alpha".into();
    std::fs::write(dir.join("z.TTF"), a.build()).unwrap();
    std::fs::create_dir(dir.join("sub")).unwrap();
    std::fs::write(dir.join("sub/two.ttc"), collection(&[b.clone(), a])).unwrap();
    std::fs::write(dir.join("broken.ttf"), b"not a font").unwrap();
    std::fs::write(dir.join("readme.txt"), b"not looked at").unwrap();
    std::fs::write(
        dir.join("own.linefont"),
        "font Own\nstyle Regular\ncap 10\nxheight 7\nline 16\nglyph I 2\npath M 0 0 L 0 10\n",
    )
    .unwrap();
    std::fs::write(dir.join("bad.linefont"), "font Bad\nnonsense\n").unwrap();

    let found = scan(&[dir.clone(), dir.clone(), dir.join("not there")]);
    let names: Vec<(&str, u32)> = found
        .fonts
        .iter()
        .map(|f| (f.info.family.as_str(), f.info.index))
        .collect();
    assert_eq!(names, [("Alpha", 0), ("Own", 0), ("Zed", 1), ("Zed", 0)]);
    assert!(found.fonts[1].info.single_line);
    let skipped: Vec<_> = found
        .skipped
        .iter()
        .map(|s| s.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(skipped, ["bad.linefont", "broken.ttf"]);
    for f in &found.fonts {
        let font = load(&f.path, f.info.index).unwrap();
        assert_eq!(font.info(), &f.info);
    }
    assert_eq!(
        load(&dir.join("gone.ttf"), 0).unwrap_err().code(),
        "art.font.io"
    );
}
