//! Ход ролика: расписание коммитов, состояние файлов, камера и отрисовка кадра.

use crate::canvas::{Canvas, Rgb};
use crate::history::History;
use crate::layout::{self, Layout};

const INTRO: f64 = 0.8;
const OUTRO: f64 = 3.5;
/// Начиная с этого числа файлов свечение и кольца упрощаются ради скорости.
const CROWD: usize = 4000;

const PALETTE: [Rgb; 9] = [
    [217, 224, 255],
    [64, 204, 255],
    [255, 115, 140],
    [255, 194, 64],
    [115, 255, 158],
    [184, 133, 255],
    [255, 140, 56],
    [77, 255, 242],
    [255, 115, 230],
];

const WHITE: Rgb = [237, 242, 255];

fn color(group: usize) -> Rgb {
    if group == 0 {
        PALETTE[0]
    } else {
        PALETTE[1 + (group - 1) % (PALETTE.len() - 1)]
    }
}

pub struct Options {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub seconds: f64,
    pub title: Option<String>,
    pub messages: bool,
}

#[derive(Clone, Copy)]
struct File {
    lines: u64,
    alive: bool,
    born: f64,
    touched: f64,
    died: f64,
}

pub struct Scene {
    history: History,
    layout: Layout,
    options: Options,
    canvas: Canvas,
    files: Vec<File>,
    dir_born: Vec<f64>,
    times: Vec<f64>,
    next: usize,
    lines: u64,
    alive: usize,
    shown_lines: f64,
    camera: (f64, f64, f64),
}

/// Выход с лёгким перелётом: новый файл «вылетает» из своей папки.
fn ease(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.7 * x.powi(3) + 1.7 * x.powi(2)
}

/// Моменты появления коммитов: крупным даётся чуть больше времени.
fn schedule(sizes: &[usize], seconds: f64) -> Vec<f64> {
    let weights: Vec<f64> = sizes
        .iter()
        .map(|&n| 1.0 + (n as f64).powf(0.45) * 0.55)
        .collect();
    let sum: f64 = weights.iter().sum();
    let mut at = 0.0;
    weights
        .iter()
        .map(|w| {
            let t = INTRO + at / sum * seconds;
            at += w;
            t
        })
        .collect()
}

/// Дата по григорианскому календарю из Unix-времени (UTC).
fn date(time: i64) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let z = time.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{day} {} {year}", MONTHS[(month - 1) as usize])
}

fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl Scene {
    pub fn new(history: History, options: Options) -> Result<Self, String> {
        let (w, h) = (options.width as f64, options.height as f64);
        let layout = layout::build(&history.paths, w, h * 0.7);
        let sizes: Vec<usize> = history.commits.iter().map(|c| c.changes.len()).collect();
        let empty = File {
            lines: 0,
            alive: false,
            born: -1.0,
            touched: -10.0,
            died: -10.0,
        };
        Ok(Self {
            canvas: Canvas::new(options.width, options.height)?,
            files: vec![empty; history.paths.len()],
            dir_born: vec![-1.0; layout.dirs.len()],
            times: schedule(&sizes, options.seconds),
            next: 0,
            lines: 0,
            alive: 0,
            shown_lines: 0.0,
            camera: (0.0, 0.0, 2.4 * w.min(h) / 1080.0),
            history,
            layout,
            options,
        })
    }

    pub fn frames(&self) -> usize {
        ((INTRO + self.options.seconds + OUTRO) * self.options.fps as f64) as usize
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    pub fn commit_count(&self) -> usize {
        self.history.commits.len()
    }

    /// Применяет все коммиты, наступившие к моменту `t`.
    fn advance(&mut self, t: f64) {
        while self.next < self.history.commits.len() && self.times[self.next] <= t {
            let now = self.times[self.next];
            for change in &self.history.commits[self.next].changes {
                let file = &mut self.files[change.file];
                if change.deleted {
                    if file.alive {
                        self.alive -= 1;
                        self.lines -= file.lines;
                        file.lines = 0;
                        file.alive = false;
                        file.died = now;
                    }
                    continue;
                }
                if !file.alive {
                    self.alive += 1;
                    file.alive = true;
                    // Небольшой разброс, чтобы файлы одного коммита не появлялись разом.
                    file.born = now + (change.file % 17) as f64 * 0.02;
                }
                let lines = (file.lines + change.added).saturating_sub(change.removed);
                self.lines = self.lines - file.lines + lines;
                file.lines = lines;
                file.touched = now;
                let mut dir = self.layout.files[change.file].0;
                while self.dir_born[dir] < 0.0 {
                    self.dir_born[dir] = now;
                    dir = self.layout.dirs[dir].parent;
                }
            }
            self.next += 1;
        }
    }

    /// Камера плавно отъезжает, чтобы всё появившееся помещалось между подписями.
    fn follow(&mut self) {
        let unit = self.unit();
        let (w, h) = (self.options.width as f64, self.options.height as f64);
        let mut b = [-60.0f64, 60.0, -60.0, 60.0];
        for (i, d) in self.layout.dirs.iter().enumerate() {
            if self.dir_born[i] >= 0.0 {
                b = [
                    b[0].min(d.x - d.radius),
                    b[1].max(d.x + d.radius),
                    b[2].min(d.y - d.radius),
                    b[3].max(d.y + d.radius),
                ];
            }
        }
        let room_w = w - 200.0 * unit;
        let room_h = h - self.top() - 200.0 * unit;
        let want = (room_w / (b[1] - b[0]))
            .min(room_h / (b[3] - b[2]))
            .min(2.4 * unit);
        let k = 1.0 - 0.955f64.powf(30.0 / self.options.fps as f64);
        self.camera.0 += ((b[0] + b[1]) / 2.0 - self.camera.0) * k;
        self.camera.1 += ((b[2] + b[3]) / 2.0 - self.camera.1) * k;
        self.camera.2 += (want - self.camera.2) * k;
    }

    /// Единица размера: 1 пиксель при короткой стороне 1080.
    fn unit(&self) -> f64 {
        self.options.width.min(self.options.height) as f64 / 1080.0
    }

    /// Высота шапки; в узком кадре счётчики переезжают под дату.
    fn top(&self) -> f64 {
        let portrait = self.options.height > self.options.width * 9 / 10;
        (if portrait { 300.0 } else { 190.0 }) * self.unit()
    }

    fn project(&self, x: f64, y: f64) -> (f64, f64) {
        let (w, h) = (self.options.width as f64, self.options.height as f64);
        let cy = self.top() + (h - self.top() - 130.0 * self.unit()) / 2.0;
        (
            w / 2.0 + (x - self.camera.0) * self.camera.2,
            cy + (y - self.camera.1) * self.camera.2,
        )
    }

    fn draw_branches(&mut self, t: f64) {
        for i in 1..self.layout.dirs.len() {
            if self.dir_born[i] < 0.0 {
                continue;
            }
            let d = &self.layout.dirs[i];
            let (group, depth) = (d.group, d.depth);
            let parent = &self.layout.dirs[d.parent];
            let grow = ((t - self.dir_born[i]) / 0.6).clamp(0.0, 1.0);
            let a = self.project(parent.x, parent.y);
            let b = self.project(
                parent.x + (d.x - parent.x) * grow,
                parent.y + (d.y - parent.y) * grow,
            );
            let bend = (
                (a.0 + b.0) / 2.0 - (b.1 - a.1) * 0.12,
                (a.1 + b.1) / 2.0 + (b.0 - a.0) * 0.12,
            );
            let thick = (1.5 - depth as f64 * 0.2).max(0.6) * self.unit();
            self.canvas
                .curve(a, bend, b, 9.0 * thick, color(group), 0.05);
            self.canvas
                .curve(a, bend, b, 2.0 * thick, color(group), 0.42);
            self.canvas
                .disc(b.0, b.1, 3.0 * self.unit(), color(group), 0.8);
        }
    }

    fn draw_files(&mut self, t: f64) {
        let crowded = self.alive > CROWD;
        let unit = self.unit();
        for (i, f) in self.files.iter().enumerate() {
            if f.born < 0.0 || t < f.born {
                continue;
            }
            let fade = if f.alive {
                1.0
            } else {
                1.0 - (t - f.died) / 0.7
            };
            if fade <= 0.0 {
                continue;
            }
            let (dir, x, y) = self.layout.files[i];
            let home = &self.layout.dirs[dir];
            let grow = ease((t - f.born) / 0.55);
            let (px, py) = self.project(home.x + (x - home.x) * grow, home.y + (y - home.y) * grow);
            let base = color(home.group);
            let size = (2.2 + (f.lines as f64).sqrt() * 0.17).min(7.5)
                * (self.camera.2 / unit).sqrt()
                * unit
                * grow.min(1.25);
            let hot = (1.0 - (t - f.touched) / 0.9).max(0.0);
            if !crowded || hot > 0.0 {
                self.canvas.glow(
                    px,
                    py,
                    size * (3.0 + hot * 4.0),
                    base,
                    (0.30 + hot * 0.55) * fade,
                );
            }
            let tint = base.map(|c| c + ((255 - c) as f64 * hot) as u8);
            self.canvas
                .disc(px, py, size * (1.0 + hot * 0.35), tint, 0.92 * fade);
            let age = (t - f.born) / 0.6;
            if age < 1.0 && !crowded {
                self.canvas.ring(
                    px,
                    py,
                    size + age * 30.0 * unit,
                    1.5 * unit,
                    base,
                    0.5 * (1.0 - age),
                );
            }
        }
    }

    /// Названия папок верхнего уровня — снаружи своего созвездия.
    fn draw_labels(&mut self, t: f64) {
        let unit = self.unit();
        let size = 30.0 * unit;
        let (w, h) = (self.options.width as f64, self.options.height as f64);
        let top: Vec<usize> = (1..self.layout.dirs.len())
            .filter(|&i| self.layout.dirs[i].depth == 1 && self.dir_born[i] >= 0.0)
            .collect();
        let mut taken: Vec<(f64, f64, f64)> = Vec::new();
        for i in top {
            let group = self.layout.dirs[i].group;
            let (mut sx, mut sy, mut members) = (0.0, 0.0, Vec::new());
            for (f, state) in self.files.iter().enumerate() {
                let (dir, x, y) = self.layout.files[f];
                if state.alive && state.born <= t && self.layout.dirs[dir].group == group {
                    sx += x;
                    sy += y;
                    members.push((x, y));
                }
            }
            if members.len() < 3 || taken.len() >= 10 {
                continue;
            }
            let len = f64::hypot(sx, sy).max(0.01);
            let (ux, uy) = (sx / len, sy / len);
            let far = members
                .iter()
                .map(|(x, y)| x * ux + y * uy)
                .fold(0.0f64, f64::max);
            let (px, py) = self.project(ux * far, uy * far);
            let name = self.layout.dirs[i].name.clone();
            let width = self.canvas.text_width(&name, size);
            let left = (px + ux * 34.0 * unit - width * (0.5 - ux * 0.5))
                .clamp(10.0 * unit, w - width - 10.0 * unit);
            let low = self.top() + 20.0 * unit;
            let mut base = (py + uy * 34.0 * unit + size * 0.3).clamp(low, h - 130.0 * unit);
            while taken
                .iter()
                .any(|&(x, y, tw)| (base - y).abs() < size && left < x + tw && x < left + width)
            {
                base += size;
            }
            taken.push((left, base, width));
            let alpha = ((t - self.dir_born[i]) / 0.8).min(1.0) * 0.95;
            self.canvas
                .text(&name, left, base, size, color(group), alpha, 0.0, false);
        }
    }

    fn draw_hud(&mut self, t: f64) {
        let unit = self.unit();
        let (w, h) = (self.options.width as f64, self.options.height as f64);
        let portrait = self.top() > 250.0 * unit;
        let margin = 70.0 * unit;
        let cur = self.next.saturating_sub(1);

        let title = self
            .options
            .title
            .clone()
            .unwrap_or(self.history.name.clone());
        let room = if portrait { w - margin * 2.0 } else { w * 0.55 };
        let title = self.canvas.fit(&title, 58.0 * unit, room);
        self.canvas.text(
            &title,
            margin,
            100.0 * unit,
            58.0 * unit,
            WHITE,
            1.0,
            0.0,
            true,
        );
        let day = date(self.history.commits[cur].time);
        self.canvas.text(
            &day,
            margin,
            145.0 * unit,
            30.0 * unit,
            WHITE,
            0.6,
            0.0,
            false,
        );

        self.shown_lines += (self.lines as f64 - self.shown_lines) * 0.2;
        let stats = [
            ("commits", self.next as u64),
            ("files", self.alive as u64),
            ("lines", self.shown_lines.round() as u64),
        ];
        for (k, (label, value)) in stats.into_iter().enumerate() {
            let (x, y, anchor) = if portrait {
                (margin + k as f64 * 250.0 * unit, 225.0 * unit, 0.0)
            } else {
                (
                    w - margin - (2 - k) as f64 * 220.0 * unit,
                    100.0 * unit,
                    1.0,
                )
            };
            let value = thousands(value);
            self.canvas
                .text(&value, x, y, 50.0 * unit, WHITE, 1.0, anchor, true);
            self.canvas.text(
                label,
                x,
                y + 34.0 * unit,
                26.0 * unit,
                WHITE,
                0.55,
                anchor,
                false,
            );
        }

        if self.options.messages && self.next > 0 {
            let size = 34.0 * unit;
            let subject =
                self.canvas
                    .fit(&self.history.commits[cur].subject, size, w - margin * 2.0);
            let alpha = ((t - self.times[cur]) / 0.12).min(1.0) * 0.9;
            self.canvas.text(
                &subject,
                w / 2.0,
                h - 60.0 * unit,
                size,
                WHITE,
                alpha,
                0.5,
                false,
            );
        }

        let done = ((t - INTRO) / self.options.seconds).clamp(0.0, 1.0);
        self.canvas.bar(
            0.0,
            h - 6.0 * unit,
            w * done.max(0.001),
            6.0 * unit,
            [115, 191, 255],
        );
    }

    /// Рисует кадр номер `n` и возвращает пиксели RGBA.
    /// Кадры нужно запрашивать по порядку: камера и счётчики движутся плавно.
    pub fn frame(&mut self, n: usize) -> &[u8] {
        let t = n as f64 / self.options.fps as f64;
        self.advance(t);
        self.follow();
        self.canvas.clear();
        self.draw_branches(t);
        self.draw_files(t);
        let core = self.project(0.0, 0.0);
        let unit = self.unit();
        let pulse = 1.0 + 0.06 * (t * 3.0).sin();
        self.canvas.glow(
            core.0,
            core.1,
            70.0 * unit * (self.camera.2 / unit).sqrt() * pulse,
            PALETTE[0],
            0.85,
        );
        self.canvas.disc(core.0, core.1, 6.0 * unit, WHITE, 0.95);
        self.draw_labels(t);
        self.draw_hud(t);
        self.canvas.pixmap.data()
    }

    pub fn save_png(&self, path: &std::path::Path) -> Result<(), String> {
        self.canvas.pixmap.save_png(path).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_numbers() {
        assert_eq!(date(0), "1 January 1970");
        assert_eq!(date(1_709_164_800), "29 February 2024");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(999), "999");
    }

    #[test]
    fn schedule_is_ordered_and_fits() {
        let t = schedule(&[1, 100, 1, 0], 10.0);
        assert!(t.windows(2).all(|w| w[0] < w[1]));
        assert!(t[3] < INTRO + 10.0);
        assert!(t[2] - t[1] > t[1] - t[0]);
    }
}
