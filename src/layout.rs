//! Раскладка дерева папок в «созвездия». Строится один раз по всем путям,
//! поэтому во время ролика узлы не прыгают.

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::{PI, TAU};

/// Расстояние между соседними файлами в скоплении.
const SPACING: f64 = 11.0;
/// Больше этого числа папок на экране не различить; глубокие объединяются с родителями.
const MAX_DIRS: usize = 450;

pub struct Dir {
    pub name: String,
    pub parent: usize,
    pub depth: usize,
    /// Номер папки верхнего уровня (0 — корень), задаёт цвет.
    pub group: usize,
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub files: Vec<usize>,
    children: BTreeMap<String, usize>,
}

pub struct Layout {
    /// `dirs[0]` — корень, дети всегда идут после родителей.
    pub dirs: Vec<Dir>,
    /// Для каждого файла: его папка и место.
    pub files: Vec<(usize, f64, f64)>,
}

fn depth_limit(paths: &[String]) -> usize {
    let mut prefixes: HashMap<&str, usize> = HashMap::new();
    for p in paths {
        for (depth, (at, _)) in p.match_indices('/').enumerate() {
            prefixes.insert(&p[..at], depth + 1);
        }
    }
    let deepest = prefixes.values().copied().max().unwrap_or(0);
    (1..=deepest)
        .rev()
        .find(|limit| prefixes.values().filter(|d| *d <= limit).count() <= MAX_DIRS)
        .unwrap_or(1)
}

fn new_dir(name: &str, parent: usize, depth: usize) -> Dir {
    Dir {
        name: name.to_string(),
        parent,
        depth,
        group: 0,
        x: 0.0,
        y: 0.0,
        radius: 0.0,
        files: Vec::new(),
        children: BTreeMap::new(),
    }
}

fn weight(dirs: &[Dir], i: usize) -> f64 {
    let kids: f64 = dirs[i].children.values().map(|&k| weight(dirs, k)).sum();
    dirs[i].files.len() as f64 + 4.0 + kids
}

/// Начальная расстановка: каждой ветви — сектор пропорционально её размеру.
fn place(dirs: &mut [Dir], i: usize, from: f64, to: f64, group: usize) {
    dirs[i].group = group;
    if i != 0 {
        let p = dirs[i].parent;
        let angle = (from + to) / 2.0;
        let dist = dirs[p].radius + dirs[i].radius + 40.0;
        dirs[i].x = dirs[p].x + angle.cos() * dist;
        dirs[i].y = dirs[p].y + angle.sin() * dist;
    }
    let kids: Vec<usize> = dirs[i].children.values().copied().collect();
    let sum: f64 = kids.iter().map(|&k| weight(dirs, k)).sum();
    let mut at = from;
    for (n, k) in kids.into_iter().enumerate() {
        let span = (to - from) * weight(dirs, k) / sum.max(1.0);
        let g = if i == 0 { n + 1 } else { group };
        place(dirs, k, at, at + span, g);
        at += span;
    }
}

/// Расталкивает скопления и подтягивает их к родителям.
fn relax(dirs: &mut [Dir]) {
    const STEPS: usize = 700;
    for step in 0..STEPS {
        let heat = 1.0 - step as f64 / STEPS as f64;
        for i in 0..dirs.len() {
            for j in i + 1..dirs.len() {
                let mut dx = dirs[j].x - dirs[i].x;
                let mut dy = dirs[j].y - dirs[i].y;
                let need = dirs[i].radius + dirs[j].radius + 22.0;
                if dx.abs() >= need || dy.abs() >= need {
                    continue;
                }
                let mut dist = dx.hypot(dy);
                if dist < 0.01 {
                    (dx, dy) = (1.0, (i % 3) as f64 - 1.0);
                    dist = dx.hypot(dy);
                }
                if dist < need {
                    let push = (need - dist) / dist * 0.25;
                    if i != 0 {
                        dirs[i].x -= dx * push;
                        dirs[i].y -= dy * push;
                    }
                    dirs[j].x += dx * push;
                    dirs[j].y += dy * push;
                }
            }
        }
        for i in 1..dirs.len() {
            let p = dirs[i].parent;
            let (dx, dy) = (dirs[i].x - dirs[p].x, dirs[i].y - dirs[p].y);
            let dist = dx.hypot(dy).max(0.01);
            let want = dirs[p].radius + dirs[i].radius + 34.0;
            let pull = (dist - want) / dist * 0.045 * (0.3 + heat);
            dirs[i].x -= dx * pull;
            dirs[i].y -= dy * pull;
        }
    }
}

/// Поворачивает раскладку так, чтобы она крупнее всего заполняла кадр `width`×`height`.
fn orient(dirs: &mut [Dir], width: f64, height: f64) {
    let fit = |angle: f64| {
        let (sin, cos) = angle.sin_cos();
        let mut b = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
        for d in dirs.iter() {
            let (x, y) = (d.x * cos - d.y * sin, d.x * sin + d.y * cos);
            b = [
                b[0].min(x - d.radius),
                b[1].max(x + d.radius),
                b[2].min(y - d.radius),
                b[3].max(y + d.radius),
            ];
        }
        (width / (b[1] - b[0])).min(height / (b[3] - b[2]))
    };
    let best = (0..360)
        .map(|d| d as f64 * PI / 180.0)
        .max_by(|a, b| fit(*a).total_cmp(&fit(*b)))
        .unwrap_or(0.0);
    let (sin, cos) = best.sin_cos();
    // Лёгкое растяжение по длинной стороне кадра; сами скопления остаются круглыми.
    let (sx, sy) = if width >= height {
        (1.3, 1.0)
    } else {
        (1.0, 1.3)
    };
    for d in dirs.iter_mut() {
        (d.x, d.y) = ((d.x * cos - d.y * sin) * sx, (d.x * sin + d.y * cos) * sy);
    }
}

pub fn build(paths: &[String], width: f64, height: f64) -> Layout {
    let limit = depth_limit(paths);
    let mut dirs = vec![new_dir("", 0, 0)];
    let mut files = Vec::with_capacity(paths.len());
    for (file, path) in paths.iter().enumerate() {
        let mut at = 0;
        let mut parts: Vec<&str> = path.split('/').collect();
        parts.pop();
        for part in parts.into_iter().take(limit) {
            at = match dirs[at].children.get(part) {
                Some(&k) => k,
                None => {
                    let k = dirs.len();
                    dirs.push(new_dir(part, at, dirs[at].depth + 1));
                    dirs[at].children.insert(part.to_string(), k);
                    k
                }
            };
        }
        dirs[at].files.push(file);
        files.push((at, 0.0, 0.0));
    }
    for d in &mut dirs {
        d.radius = SPACING * (d.files.len() as f64 + 1.2).sqrt();
    }
    place(&mut dirs, 0, -PI / 2.0, -PI / 2.0 + TAU, 0);
    relax(&mut dirs);
    orient(&mut dirs, width, height);
    for d in &dirs {
        for (k, &f) in d.files.iter().enumerate() {
            let angle = k as f64 * 2.399_963 + d.depth as f64;
            let r = SPACING * (k as f64 + 0.9).sqrt();
            files[f].1 = d.x + angle.cos() * r;
            files[f].2 = d.y + angle.sin() * r;
        }
    }
    Layout { dirs, files }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_gets_a_finite_place_under_its_folder() {
        let paths: Vec<String> = ["a.txt", "src/x.rs", "src/y/z.rs", "docs/r.md"]
            .map(String::from)
            .into();
        let l = build(&paths, 1600.0, 800.0);
        assert_eq!(l.files.len(), 4);
        assert_eq!(l.dirs.len(), 4);
        assert!(l.files.iter().all(|f| f.1.is_finite() && f.2.is_finite()));
        assert_eq!(l.dirs[l.files[2].0].name, "y");
    }

    #[test]
    fn huge_trees_are_collapsed() {
        let paths: Vec<String> = (0..3000).map(|i| format!("a/b{i}/c/f.rs")).collect();
        assert!(build(&paths, 1600.0, 800.0).dirs.len() <= 3002);
        assert_eq!(depth_limit(&paths), 1);
    }
}
