//! Чтение истории репозитория через системный `git`.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

/// Изменение одного файла в коммите.
pub struct Change {
    pub file: usize,
    pub added: u64,
    pub removed: u64,
    pub deleted: bool,
}

/// Один коммит.
pub struct Commit {
    pub time: i64,
    pub subject: String,
    pub changes: Vec<Change>,
}

/// История проекта: коммиты от старых к новым и все встречавшиеся пути.
pub struct History {
    pub name: String,
    pub commits: Vec<Commit>,
    pub paths: Vec<String>,
}

/// Файлы, которые раздувают картину и ничего не говорят о проекте.
fn is_noise(path: &str) -> bool {
    let file = path.rsplit('/').next().unwrap_or(path);
    path.split('/')
        .any(|p| p == "node_modules" || p == "vendor")
        || file.ends_with(".lock")
        || matches!(file, "package-lock.json" | "pnpm-lock.yaml" | "go.sum")
}

fn git(repo: &Path) -> Command {
    let mut c = Command::new("git");
    c.arg("-C").arg(repo).args(["-c", "core.quotepath=false"]);
    c
}

fn output(repo: &Path, args: &[&str]) -> Result<String, String> {
    let out = git(repo)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Накопитель разбора вывода `git log --raw --numstat`.
#[derive(Default)]
struct Parser {
    commits: Vec<Commit>,
    paths: Vec<String>,
    index: HashMap<String, usize>,
    deleted: HashSet<String>,
}

impl Parser {
    fn line(&mut self, line: &str, exclude: &[String]) {
        if let Some(head) = line.strip_prefix('\u{1}') {
            let (time, subject) = head.split_once('\u{2}').unwrap_or((head, ""));
            self.commits.push(Commit {
                time: time.parse().unwrap_or(0),
                subject: subject.to_string(),
                changes: Vec::new(),
            });
            self.deleted.clear();
        } else if line.starts_with(':') {
            // Строки --raw идут раньше --numstat и несут признак удаления.
            if let Some((meta, path)) = line.split_once('\t')
                && meta.ends_with('D')
            {
                self.deleted.insert(path.to_string());
            }
        } else {
            let mut parts = line.splitn(3, '\t');
            let (Some(added), Some(removed), Some(path)) =
                (parts.next(), parts.next(), parts.next())
            else {
                return;
            };
            if is_noise(path) || exclude.iter().any(|e| path.contains(e.as_str())) {
                return;
            }
            let Some(commit) = self.commits.last_mut() else {
                return;
            };
            let next = self.paths.len();
            let file = *self.index.entry(path.to_string()).or_insert(next);
            if file == next {
                self.paths.push(path.to_string());
            }
            commit.changes.push(Change {
                file,
                // У двоичных файлов вместо чисел стоит «-».
                added: added.parse().unwrap_or(0),
                removed: removed.parse().unwrap_or(0),
                deleted: self.deleted.contains(path),
            });
        }
    }
}

/// Читает историю репозитория; `exclude` — подстроки путей, которые пропускаются.
pub fn load(repo: &Path, exclude: &[String]) -> Result<History, String> {
    let top = output(repo, &["rev-parse", "--show-toplevel"])
        .map_err(|_| format!("{} is not a git repository", repo.display()))?;
    let name = Path::new(top.trim())
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".into());

    let mut child = git(repo)
        .args([
            "log",
            "--no-merges",
            "--date-order",
            "--reverse",
            "--no-renames",
            "--raw",
            "--numstat",
            "--format=%x01%at%x02%s",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run git: {e}"))?;
    let mut reader = BufReader::new(child.stdout.take().ok_or("no git output")?);
    let mut parser = Parser::default();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if reader
            .read_until(b'\n', &mut buf)
            .map_err(|e| e.to_string())?
            == 0
        {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        parser.line(line.trim_end_matches('\n'), exclude);
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if !status.success() || parser.commits.is_empty() {
        return Err("the repository has no commits".into());
    }

    // Слияния пропущены, поэтому сверяемся с деревом HEAD: лишние файлы убираем в конце.
    let head: HashSet<String> = output(
        repo,
        &["ls-tree", "-r", "--name-only", "--full-tree", "HEAD"],
    )?
    .lines()
    .map(str::to_string)
    .collect();
    let mut alive = vec![false; parser.paths.len()];
    for c in &parser.commits {
        for ch in &c.changes {
            alive[ch.file] = !ch.deleted;
        }
    }
    if let Some(last) = parser.commits.last_mut() {
        for (file, path) in parser.paths.iter().enumerate() {
            if alive[file] && !head.contains(path) {
                last.changes.push(Change {
                    file,
                    added: 0,
                    removed: 0,
                    deleted: true,
                });
            }
        }
    }

    Ok(History {
        name,
        commits: parser.commits,
        paths: parser.paths,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_additions_deletions_and_noise() {
        let mut p = Parser::default();
        for line in [
            "\u{1}100\u{2}first",
            ":000000 100644 0 a A\tsrc/main.rs",
            "10\t0\tsrc/main.rs",
            "900\t0\tCargo.lock",
            "-\t-\tlogo.png",
            "\u{1}200\u{2}second",
            ":100644 000000 a 0 D\tsrc/main.rs",
            "0\t10\tsrc/main.rs",
        ] {
            p.line(line, &[]);
        }
        assert_eq!(p.paths, ["src/main.rs", "logo.png"]);
        assert_eq!(p.commits.len(), 2);
        assert_eq!(p.commits[0].changes[0].added, 10);
        assert!(p.commits[1].changes[0].deleted);
    }
}
