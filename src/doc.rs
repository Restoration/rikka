//! Collage document model and the rendering shared by preview and export

use crate::layout::{Computed, Node, R};
use fast_image_resize::{self as fir, images::Image, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::RgbaImage;
use tiny_skia::{
    Color, FillRule, FilterQuality, Paint, Path, PathBuilder, Pattern, Pixmap, Rect, SpreadMode, Transform,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub photo: Option<usize>,
    /// 1.0 = the smallest scale that covers the whole cell
    pub zoom: f32,
    /// Center of the visible area (normalized image coordinates, 0..1)
    pub cx: f32,
    pub cy: f32,
}

impl Cell {
    pub fn empty() -> Self {
        Self { photo: None, zoom: 1.0, cx: 0.5, cy: 0.5 }
    }
    pub fn with_photo(id: usize) -> Self {
        Self { photo: Some(id), ..Self::empty() }
    }
}

/// All lengths are fractions of the canvas's shorter side, so they are resolution independent
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Width / height
    pub aspect: f32,
    pub spacing: f32,
    pub margin: f32,
    pub radius: f32,
    pub bg: [u8; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    pub layout: Node,
    pub cells: Vec<Cell>,
    pub style: Style,
}

impl Doc {
    /// Cell and divider positions when laid out in a w x h area
    pub fn geometry(&self, x: f32, y: f32, w: f32, h: f32) -> Computed {
        let short = w.min(h);
        let m = self.style.margin * short;
        let outer = R::new(x + m, y + m, (w - 2.0 * m).max(0.0), (h - 2.0 * m).max(0.0));
        self.layout.compute(outer, self.style.spacing * short)
    }

    /// Corner radius of a cell, in pixels
    pub fn radius_px(&self, w: f32, h: f32, cell: &R) -> f32 {
        (self.style.radius * w.min(h)).min(cell.w / 2.0).min(cell.h / 2.0).max(0.0)
    }
}

/// Fraction of an image (iw x ih) that is visible when it covers a cell (cw x ch)
pub fn visible_frac(iw: f32, ih: f32, cw: f32, ch: f32, zoom: f32) -> (f32, f32) {
    if iw <= 0.0 || ih <= 0.0 || cw <= 0.0 || ch <= 0.0 {
        return (1.0, 1.0);
    }
    let scale = (cw / iw).max(ch / ih) * zoom.max(1.0);
    (((cw / scale) / iw).min(1.0), ((ch / scale) / ih).min(1.0))
}

/// Clamp the center so the visible area stays inside the image
pub fn clamp_center(c: f32, frac: f32) -> f32 {
    let half = frac / 2.0;
    if half >= 0.5 { 0.5 } else { c.clamp(half, 1.0 - half) }
}

pub fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    if r < 0.5 {
        return Some(PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?));
    }
    const K: f32 = 0.552_284_8;
    let (x1, y1) = (x + w, y + h);
    let k = r * K;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x1 - r, y);
    pb.cubic_to(x1 - r + k, y, x1, y + r - k, x1, y + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    pb.line_to(x + r, y1);
    pb.cubic_to(x + r - k, y1, x, y1 - r + k, x, y1 - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

#[derive(Clone, Copy)]
pub enum Quality {
    Preview,
    Export,
}

/// Render the collage at w x h pixels. `photo(id)` returns a photo's pixels (proxy or full size)
pub fn render<'a>(doc: &Doc, w: u32, h: u32, photo: impl Fn(usize) -> Option<&'a RgbaImage>, q: Quality) -> Option<Pixmap> {
    let mut pm = Pixmap::new(w.max(1), h.max(1))?;
    let [r, g, b, a] = doc.style.bg;
    pm.fill(Color::from_rgba8(r, g, b, a));

    let (wf, hf) = (w as f32, h as f32);
    let geo = doc.geometry(0.0, 0.0, wf, hf);
    let mut resizer = Resizer::new();
    let alg = match q {
        Quality::Preview => ResizeAlg::Convolution(fir::FilterType::Bilinear),
        Quality::Export => ResizeAlg::Convolution(fir::FilterType::Lanczos3),
    };

    for (cell, rect) in doc.cells.iter().zip(&geo.cells) {
        let Some(img) = cell.photo.and_then(&photo) else { continue };
        // Snap to whole pixels so seams don't blur
        let x0 = rect.x.round();
        let y0 = rect.y.round();
        let cw = ((rect.x + rect.w).round() - x0) as u32;
        let ch = ((rect.y + rect.h).round() - y0) as u32;
        if cw == 0 || ch == 0 || img.width() == 0 || img.height() == 0 {
            continue;
        }
        let (iw, ih) = (img.width() as f32, img.height() as f32);
        let (fx, fy) = visible_frac(iw, ih, cw as f32, ch as f32, cell.zoom);
        let cx = clamp_center(cell.cx, fx);
        let cy = clamp_center(cell.cy, fy);
        let crop_w = (fx * iw) as f64;
        let crop_h = (fy * ih) as f64;
        let left = ((cx - fx / 2.0) * iw) as f64;
        let top = ((cy - fy / 2.0) * ih) as f64;

        let mut dst = Image::new(cw, ch, PixelType::U8x4);
        let opts = ResizeOptions::new().crop(left, top, crop_w, crop_h).resize_alg(alg);
        if resizer.resize(img, &mut dst, &opts).is_err() {
            continue;
        }
        let mut data = dst.into_vec();
        premultiply(&mut data);
        let Some(size) = tiny_skia::IntSize::from_wh(cw, ch) else { continue };
        let Some(cell_pm) = Pixmap::from_vec(data, size) else { continue };

        let radius = doc.radius_px(wf, hf, rect);
        let Some(path) = rounded_rect(x0, y0, cw as f32, ch as f32, radius) else { continue };
        let paint = Paint {
            shader: Pattern::new(
                cell_pm.as_ref(),
                SpreadMode::Pad,
                FilterQuality::Nearest,
                1.0,
                Transform::from_translate(x0, y0),
            ),
            anti_alias: true,
            ..Default::default()
        };
        pm.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
    Some(pm)
}

fn premultiply(data: &mut [u8]) {
    for px in data.chunks_exact_mut(4) {
        let a = px[3] as u16;
        if a != 255 {
            for c in &mut px[..3] {
                *c = ((*c as u16 * a + 127) / 255) as u8;
            }
        }
    }
}

/// Premultiplied Pixmap -> straight RGBA image
pub fn to_rgba(pm: &Pixmap) -> RgbaImage {
    let mut out = Vec::with_capacity(pm.data().len());
    for p in pm.pixels() {
        let c = p.demultiply();
        out.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    RgbaImage::from_raw(pm.width(), pm.height(), out).expect("size matches")
}

/// Load an image, applying its EXIF orientation
pub fn load_oriented(path: &std::path::Path) -> Result<RgbaImage, String> {
    use image::{DynamicImage, ImageDecoder, ImageReader};
    let reader = ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    Ok(img.into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::grid;

    #[test]
    fn render_fills_cells() {
        let img = RgbaImage::from_pixel(40, 20, image::Rgba([255, 0, 0, 255]));
        let doc = Doc {
            layout: grid(2, 1),
            cells: vec![Cell::with_photo(0), Cell::empty()],
            style: Style { aspect: 2.0, spacing: 0.1, margin: 0.0, radius: 0.0, bg: [0, 0, 255, 255] },
        };
        let pm = render(&doc, 200, 100, |_| Some(&img), Quality::Export).unwrap();
        let out = to_rgba(&pm);
        assert_eq!(out.get_pixel(20, 50).0, [255, 0, 0, 255]); // photo
        assert_eq!(out.get_pixel(150, 50).0, [0, 0, 255, 255]); // empty cell = background
        assert_eq!(out.get_pixel(100, 50).0, [0, 0, 255, 255]); // gap
    }

    #[test]
    fn visible_frac_cover() {
        // Landscape image in a square cell: only half the width is visible
        let (fx, fy) = visible_frac(200.0, 100.0, 50.0, 50.0, 1.0);
        assert!((fx - 0.5).abs() < 1e-6 && (fy - 1.0).abs() < 1e-6);
    }
}
