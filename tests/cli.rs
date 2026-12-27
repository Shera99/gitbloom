//! Сквозная проверка: настоящий репозиторий со слиянием, удалением и юникодом → MP4 и PNG.

use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.test"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .expect("git runs")
        .status
        .success();
    assert!(ok, "git {args:?}");
}

fn commit(dir: &Path, file: &str, text: &str, message: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", message]);
}

fn sample_repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gitbloom-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    commit(&dir, "src/main.rs", "fn main() {}\n", "start");
    git(&dir, &["checkout", "-qb", "side"]);
    commit(&dir, "docs/заметки.md", "привет\n", "Заметки");
    git(&dir, &["checkout", "-q", "main"]);
    commit(&dir, "src/lib.rs", "pub fn a() {}\n", "lib");
    git(&dir, &["merge", "-q", "--no-ff", "side", "-m", "merge"]);
    git(&dir, &["rm", "-q", "src/lib.rs"]);
    git(&dir, &["commit", "-qm", "drop lib"]);
    dir
}

fn run(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_gitbloom"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("binary runs");
    let log = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{log}");
    log
}

#[test]
fn makes_a_video_and_a_poster() {
    let dir = sample_repo("video");
    let log = run(
        &dir,
        &[
            ".", "-o", "out.mp4", "-s", "3", "--size", "320x320", "--fps", "10",
        ],
    );
    assert!(log.contains("4 commits, 3 files"), "{log}");
    let video = std::fs::read(dir.join("out.mp4")).unwrap();
    assert_eq!(&video[4..8], b"ftyp");
    assert!(video.windows(4).any(|w| w == b"avc1"));
    assert!(video.windows(4).any(|w| w == b"moov"));

    run(&dir, &["--poster", "p.png", "-s", "3", "--size", "320x320"]);
    assert_eq!(&std::fs::read(dir.join("p.png")).unwrap()[1..4], b"PNG");
    std::fs::remove_dir_all(dir).unwrap();
}
