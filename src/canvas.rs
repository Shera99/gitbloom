//! Рисование поверх `tiny-skia`: свечение сложением цветов, линии, круги и текст.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use tiny_skia::{BlendMode, FillRule, LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};

pub type Rgb = [u8; 3];

pub struct Canvas {
    pub pixmap: Pixmap,
    background: Vec<u8>,
    font: FontRef<'static>,
}

fn paint(color: Rgb, alpha: f64) -> Paint<'static> {
    let mut p = Paint::default();
    let a = (alpha.clamp(0.0, 1.0) * 255.0) as u8;
    p.set_color_rgba8(color[0], color[1], color[2], a);
    p.blend_mode = BlendMode::Plus;
    p.anti_alias = true;
    p
}

/// Тёмный фон с мягким пятном в центре и лёгким шумом против полос при сжатии.
fn background(width: u32, height: u32) -> Vec<u8> {
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let reach = width.max(height) as f32 * 0.55;
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let d = (x as f32 - cx).hypot(y as f32 - cy) / reach;
            let k = (1.0 - d).max(0.0);
            let noise = ((x.wrapping_mul(73) ^ y.wrapping_mul(151)) % 7) as f32 / 7.0;
            for (base, glow) in [(6.0, 14.0), (7.0, 18.0), (14.0, 38.0)] {
                out.push((base + glow * k * k + noise) as u8);
            }
            out.push(255);
        }
    }
    out
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Result<Self, String> {
        let pixmap = Pixmap::new(width, height).ok_or("bad video size")?;
        let font = FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            pixmap,
            background: background(width, height),
            font,
        })
    }

    pub fn clear(&mut self) {
        self.pixmap.data_mut().copy_from_slice(&self.background);
    }

    /// Мягкое пятно света: цвет прибавляется к тому, что уже нарисовано.
    pub fn glow(&mut self, x: f64, y: f64, radius: f64, color: Rgb, alpha: f64) {
        let (w, h) = (self.pixmap.width() as i64, self.pixmap.height() as i64);
        let (x0, x1) = (
            ((x - radius) as i64).max(0),
            ((x + radius) as i64 + 1).min(w),
        );
        let (y0, y1) = (
            ((y - radius) as i64).max(0),
            ((y + radius) as i64 + 1).min(h),
        );
        let inv = 1.0 / (radius * radius).max(1.0) as f32;
        let tint = color.map(|c| c as f32 * alpha as f32 * 0.75);
        let data = self.pixmap.data_mut();
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - y as f32;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - x as f32;
                let k = 1.0 - (dx * dx + dy * dy) * inv;
                if k <= 0.0 {
                    continue;
                }
                let falloff = k * k * k;
                let at = ((py * w + px) * 4) as usize;
                for c in 0..3 {
                    data[at + c] = data[at + c].saturating_add((tint[c] * falloff) as u8);
                }
            }
        }
    }

    pub fn disc(&mut self, x: f64, y: f64, r: f64, color: Rgb, alpha: f64) {
        if let Some(path) = PathBuilder::from_circle(x as f32, y as f32, r as f32) {
            self.pixmap.fill_path(
                &path,
                &paint(color, alpha),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    pub fn ring(&mut self, x: f64, y: f64, r: f64, width: f64, color: Rgb, alpha: f64) {
        if let Some(path) = PathBuilder::from_circle(x as f32, y as f32, r as f32) {
            let stroke = Stroke {
                width: width as f32,
                ..Stroke::default()
            };
            self.pixmap.stroke_path(
                &path,
                &paint(color, alpha),
                &stroke,
                Transform::identity(),
                None,
            );
        }
    }

    pub fn curve(
        &mut self,
        from: (f64, f64),
        control: (f64, f64),
        to: (f64, f64),
        width: f64,
        color: Rgb,
        alpha: f64,
    ) {
        let mut pb = PathBuilder::new();
        pb.move_to(from.0 as f32, from.1 as f32);
        pb.quad_to(control.0 as f32, control.1 as f32, to.0 as f32, to.1 as f32);
        if let Some(path) = pb.finish() {
            let stroke = Stroke {
                width: width as f32,
                line_cap: LineCap::Round,
                ..Stroke::default()
            };
            self.pixmap.stroke_path(
                &path,
                &paint(color, alpha),
                &stroke,
                Transform::identity(),
                None,
            );
        }
    }

    /// Прямоугольник обычным наложением (полоса прогресса).
    pub fn bar(&mut self, x: f64, y: f64, w: f64, h: f64, color: Rgb) {
        if let Some(rect) = tiny_skia::Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            let mut p = Paint::default();
            p.set_color_rgba8(color[0], color[1], color[2], 255);
            self.pixmap.fill_rect(rect, &p, Transform::identity(), None);
        }
    }

    pub fn text_width(&self, text: &str, size: f64) -> f64 {
        let font = self.font.as_scaled(PxScale::from(size as f32));
        let mut prev = None;
        let mut width = 0.0;
        for ch in text.chars() {
            let id = font.glyph_id(ch);
            if let Some(p) = prev {
                width += font.kern(p, id);
            }
            width += font.h_advance(id);
            prev = Some(id);
        }
        width as f64
    }

    /// Обрезает строку многоточием, чтобы она помещалась в `max` пикселей.
    pub fn fit(&self, text: &str, size: f64, max: f64) -> String {
        if self.text_width(text, size) <= max {
            return text.to_string();
        }
        let mut chars: Vec<char> = text.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            let s: String = chars.iter().collect::<String>() + "…";
            if self.text_width(&s, size) <= max {
                return s;
            }
        }
        String::new()
    }

    fn glyphs(&mut self, text: &str, x: f64, baseline: f64, size: f64, color: Rgb, alpha: f64) {
        let (w, h) = (self.pixmap.width() as i32, self.pixmap.height() as i32);
        let scale = PxScale::from(size as f32);
        let font = self.font.as_scaled(scale);
        let data = self.pixmap.data_mut();
        let mut at = x as f32;
        let mut prev = None;
        for ch in text.chars() {
            let id = font.glyph_id(ch);
            if let Some(p) = prev {
                at += font.kern(p, id);
            }
            prev = Some(id);
            let glyph = id.with_scale_and_position(scale, point(at, baseline as f32));
            at += font.h_advance(id);
            let Some(outline) = self.font.outline_glyph(glyph) else {
                continue;
            };
            let b = outline.px_bounds();
            outline.draw(|gx, gy, cover| {
                let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if px < 0 || py < 0 || px >= w || py >= h {
                    return;
                }
                let k = (cover * alpha as f32).clamp(0.0, 1.0);
                let i = ((py * w + px) * 4) as usize;
                for c in 0..3 {
                    data[i + c] = (data[i + c] as f32 * (1.0 - k) + color[c] as f32 * k) as u8;
                }
            });
        }
    }

    /// Текст с тенью. `anchor`: 0 — от левого края, 0.5 — по центру, 1 — по правому.
    /// `bold` имитирует жирное начертание двойным проходом.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        text: &str,
        x: f64,
        baseline: f64,
        size: f64,
        color: Rgb,
        alpha: f64,
        anchor: f64,
        bold: bool,
    ) {
        let x = x - self.text_width(text, size) * anchor;
        let shadow = (size * 0.06).max(1.0);
        self.glyphs(
            text,
            x + shadow,
            baseline + shadow,
            size,
            [0, 0, 0],
            alpha * 0.8,
        );
        self.glyphs(text, x, baseline, size, color, alpha);
        if bold {
            self.glyphs(text, x + size * 0.028, baseline, size, color, alpha);
        }
    }
}
