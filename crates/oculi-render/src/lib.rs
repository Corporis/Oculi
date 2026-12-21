//! Turn an image and what is drawn on it into pixels.
//!
//! The pin and the capture overlay show exactly what [`flatten`] returns,
//! and copy and save write the same pixels, so what is seen is what is
//! exported. [`frame`] adds the optional rounded corners, border and shadow
//! an exported image can carry.

use std::sync::OnceLock;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use image::RgbaImage;
use oculi_core::{
    Rect,
    annot::{Fill, Kind, LINE_HEIGHT, Pt, Shape, Style, TEXT_PAD, number_radius},
    pin::{Filter, Look, Orientation},
};
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, IntSize, LineCap, LineJoin, Paint, PathBuilder,
    Pixmap, PixmapPaint, Stroke, StrokeDash, Transform,
};

/// The image as shown: the kept part of `source` with its filters, the
/// shapes on it, then turned and flipped.
pub fn flatten<'a>(
    source: &RgbaImage,
    crop: Option<Rect>,
    filter: Filter,
    shapes: impl IntoIterator<Item = &'a Shape>,
    orientation: Orientation,
) -> RgbaImage {
    let full = Rect::new(0, 0, source.width() as i32, source.height() as i32);
    let c = crop.and_then(|c| c.intersection(&full)).unwrap_or(full);
    let content =
        image::imageops::crop_imm(source, c.x as u32, c.y as u32, c.width as u32, c.height as u32)
            .to_image();
    let mut pm = to_pixmap(&content);
    apply_filter(&mut pm, filter);
    let offset = (c.x as f32, c.y as f32);
    for s in shapes {
        draw_shape(&mut pm, s, offset);
    }
    orient(from_pixmap(pm), orientation)
}

/// Draw one shape onto a pixmap whose top left is `offset` in shape space.
pub fn draw_shape(pm: &mut Pixmap, s: &Shape, offset: (f32, f32)) {
    let st = &s.style;
    let tf = Transform::from_translate(-offset.0, -offset.1);
    let at = |p: Pt| Pt::new(p.x - offset.0, p.y - offset.1);
    match &s.kind {
        Kind::Rect(b) => {
            if let Some(r) = tiny_skia::Rect::from_ltrb(b.x0, b.y0, b.x1, b.y1) {
                let path = PathBuilder::from_rect(r);
                fill_shape(pm, &path, st, tf);
                pm.stroke_path(&path, &paint(st.color), &stroke(st, LineJoin::Miter), tf, None);
            }
        }
        Kind::Ellipse(b) => {
            if let Some(path) =
                tiny_skia::Rect::from_ltrb(b.x0, b.y0, b.x1, b.y1).and_then(PathBuilder::from_oval)
            {
                fill_shape(pm, &path, st, tf);
                pm.stroke_path(&path, &paint(st.color), &stroke(st, LineJoin::Round), tf, None);
            }
        }
        Kind::Line(pts) | Kind::Pen(pts) => polyline(pm, pts, st.width, st.color, st.dashed, tf),
        Kind::Marker(pts) => {
            let mut c = st.color;
            c[3] = 0x66;
            polyline(pm, pts, (st.width * 4.0).max(14.0), c, false, tf);
        }
        Kind::Arrow(a, b) => arrow(pm, *a, *b, st, tf),
        Kind::Mosaic(b) => {
            let block = (st.width * 3.0).max(6.0) as i32;
            mosaic(pm, box_px(b, offset), block);
        }
        Kind::Blur(b) => {
            let radius = (st.width * 2.0).max(4.0) as i32;
            blur(pm, box_px(b, offset), radius);
        }
        Kind::Text { at: p, text } => text_box(pm, at(*p), text, st),
        Kind::Number { at: p, n } => number(pm, at(*p), *n, st),
        Kind::Magnifier { source, target } => magnifier(pm, *source, *target, st, offset),
    }
}

/// Rounded corners, a border and a drop shadow around an exported image.
/// `scale` is pixels per point, so a 2× capture gets a 2× shadow.
pub fn frame(img: &RgbaImage, look: &Look, scale: f32) -> RgbaImage {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let shadow = if look.shadow { 24.0 * scale } else { 0.0 };
    let border = look.border * scale;
    let radius = (look.radius * scale).min(w.min(h) / 2.0);
    if shadow == 0.0 && border == 0.0 && radius == 0.0 {
        return img.clone();
    }
    let pad = shadow.ceil();
    let (ow, oh) = ((w + 2.0 * pad) as u32, (h + 2.0 * pad) as u32);
    let Some(mut out) = Pixmap::new(ow, oh) else { return img.clone() };
    let Some(card) = rounded(pad, pad, w, h, radius) else { return img.clone() };
    if shadow > 0.0 {
        // Layered translucent fills: a soft shadow without a blur pass.
        let steps = 12;
        for i in (1..=steps).rev() {
            let grow = shadow * i as f32 / steps as f32;
            if let Some(p) =
                rounded(pad - grow, pad - grow * 0.6, w + grow * 2.0, h + grow * 2.0, radius + grow)
            {
                let a = (0.35 / steps as f32 * 255.0) as u8;
                out.fill_path(
                    &p,
                    &paint([0, 0, 0, a]),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
    }
    // The image through a rounded mask.
    let src = to_pixmap(img);
    let mut mask = tiny_skia::Mask::new(ow, oh).expect("non-zero size");
    mask.fill_path(&card, FillRule::Winding, true, Transform::identity());
    let mut clear = paint([0, 0, 0, 0]);
    clear.blend_mode = BlendMode::Clear;
    out.fill_path(&card, &clear, FillRule::Winding, Transform::identity(), None);
    out.draw_pixmap(
        pad as i32,
        pad as i32,
        src.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        Some(&mask),
    );
    if border > 0.0 {
        let s = Stroke { width: border, line_join: LineJoin::Round, ..Stroke::default() };
        out.stroke_path(&card, &paint(look.border_color), &s, Transform::identity(), None);
    }
    from_pixmap(out)
}

/// Text rendered into a card: what ⌥⇧V pins when the clipboard holds text.
pub fn text_card(text: &str, font_size: f32, dark: bool) -> RgbaImage {
    let style = Style {
        color: if dark { [0xf5, 0xf5, 0xf7, 0xff] } else { [0x1d, 0x1d, 0x1f, 0xff] },
        font_size,
        ..Style::default()
    };
    let (tw, th) = measure(text, font_size);
    let pad = font_size;
    let (w, h) = ((tw + pad * 2.0).ceil() as u32, (th + pad * 2.0).ceil() as u32);
    let Some(mut pm) = Pixmap::new(w.max(1), h.max(1)) else { return RgbaImage::new(1, 1) };
    pm.fill(if dark {
        Color::from_rgba8(0x1e, 0x1e, 0x1e, 0xff)
    } else {
        Color::from_rgba8(0xff, 0xff, 0xff, 0xff)
    });
    glyphs(&mut pm, Pt::new(pad, pad), text, font_size, style.color);
    from_pixmap(pm)
}

// Pixels.

fn to_pixmap(img: &RgbaImage) -> Pixmap {
    let mut data = img.as_raw().clone();
    for p in data.as_chunks_mut::<4>().0 {
        let a = p[3] as u16;
        if a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u16 * a + 127) / 255) as u8;
            }
        }
    }
    let size = IntSize::from_wh(img.width().max(1), img.height().max(1)).expect("non-zero size");
    Pixmap::from_vec(data, size).unwrap_or_else(|| Pixmap::new(1, 1).expect("1×1"))
}

fn from_pixmap(pm: Pixmap) -> RgbaImage {
    let (w, h) = (pm.width(), pm.height());
    RgbaImage::from_raw(w, h, pm.take_demultiplied()).unwrap_or_else(|| RgbaImage::new(w, h))
}

fn apply_filter(pm: &mut Pixmap, f: Filter) {
    if !f.invert && !f.gray {
        return;
    }
    for p in pm.data_mut().as_chunks_mut::<4>().0 {
        let a = p[3];
        if f.gray {
            // Rec. 709 luma on premultiplied values stays premultiplied.
            let y =
                (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32).round() as u8;
            p[0] = y;
            p[1] = y;
            p[2] = y;
        }
        if f.invert {
            for c in &mut p[..3] {
                *c = a - (*c).min(a);
            }
        }
    }
}

fn orient(img: RgbaImage, o: Orientation) -> RgbaImage {
    use image::imageops;
    let mut img = img;
    if o.flip_h {
        img = imageops::flip_horizontal(&img);
    }
    if o.flip_v {
        img = imageops::flip_vertical(&img);
    }
    match o.quarter % 4 {
        1 => imageops::rotate90(&img),
        2 => imageops::rotate180(&img),
        3 => imageops::rotate270(&img),
        _ => img,
    }
}

/// A box in pixmap pixels, clamped to the pixmap.
fn box_px(b: &oculi_core::annot::Bx, offset: (f32, f32)) -> (i32, i32, i32, i32) {
    (
        (b.x0 - offset.0).floor() as i32,
        (b.y0 - offset.1).floor() as i32,
        (b.x1 - offset.0).ceil() as i32,
        (b.y1 - offset.1).ceil() as i32,
    )
}

fn clamp_box(
    pm: &Pixmap,
    (x0, y0, x1, y1): (i32, i32, i32, i32),
) -> Option<(usize, usize, usize, usize)> {
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    let (x0, y0, x1, y1) = (x0.clamp(0, w), y0.clamp(0, h), x1.clamp(0, w), y1.clamp(0, h));
    (x1 > x0 && y1 > y0).then_some((x0 as usize, y0 as usize, x1 as usize, y1 as usize))
}

fn mosaic(pm: &mut Pixmap, b: (i32, i32, i32, i32), block: i32) {
    let Some((x0, y0, x1, y1)) = clamp_box(pm, b) else { return };
    let w = pm.width() as usize;
    let block = block.max(1) as usize;
    let data = pm.data_mut();
    let mut by = y0;
    while by < y1 {
        let ey = (by + block).min(y1);
        let mut bx = x0;
        while bx < x1 {
            let ex = (bx + block).min(x1);
            let mut sum = [0u32; 4];
            for y in by..ey {
                for x in bx..ex {
                    let i = (y * w + x) * 4;
                    for k in 0..4 {
                        sum[k] += data[i + k] as u32;
                    }
                }
            }
            let n = ((ey - by) * (ex - bx)) as u32;
            let avg = sum.map(|s| ((s + n / 2) / n) as u8);
            for y in by..ey {
                for x in bx..ex {
                    let i = (y * w + x) * 4;
                    data[i..i + 4].copy_from_slice(&avg);
                }
            }
            bx = ex;
        }
        by = ey;
    }
}

/// Three box-blur passes each way: close to a Gaussian.
fn blur(pm: &mut Pixmap, b: (i32, i32, i32, i32), radius: i32) {
    let Some((x0, y0, x1, y1)) = clamp_box(pm, b) else { return };
    let w = pm.width() as usize;
    let (rw, rh) = (x1 - x0, y1 - y0);
    let mut buf: Vec<[f32; 4]> = Vec::with_capacity(rw * rh);
    {
        let data = pm.data();
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * w + x) * 4;
                buf.push([
                    data[i] as f32,
                    data[i + 1] as f32,
                    data[i + 2] as f32,
                    data[i + 3] as f32,
                ]);
            }
        }
    }
    let r = radius.max(1) as usize;
    for _ in 0..3 {
        box_pass(&mut buf, rw, rh, r, true);
        box_pass(&mut buf, rw, rh, r, false);
    }
    let data = pm.data_mut();
    for y in 0..rh {
        for x in 0..rw {
            let i = ((y + y0) * w + x + x0) * 4;
            let v = buf[y * rw + x];
            for k in 0..4 {
                data[i + k] = v[k].round().clamp(0.0, 255.0) as u8;
            }
            // Keep premultiplied colour within alpha.
            for k in 0..3 {
                data[i + k] = data[i + k].min(data[i + 3]);
            }
        }
    }
}

fn box_pass(buf: &mut [[f32; 4]], w: usize, h: usize, r: usize, horizontal: bool) {
    let (lines, len) = if horizontal { (h, w) } else { (w, h) };
    let idx = |line: usize, k: usize| if horizontal { line * w + k } else { k * w + line };
    let mut row = vec![[0f32; 4]; len];
    for line in 0..lines {
        for (k, slot) in row.iter_mut().enumerate() {
            *slot = buf[idx(line, k)];
        }
        let mut acc = [0f32; 4];
        let get = |k: isize| row[k.clamp(0, len as isize - 1) as usize];
        for k in -(r as isize)..=(r as isize) {
            let v = get(k);
            for c in 0..4 {
                acc[c] += v[c];
            }
        }
        let n = (2 * r + 1) as f32;
        for k in 0..len {
            buf[idx(line, k)] = acc.map(|a| a / n);
            let (add, sub) = (get(k as isize + r as isize + 1), get(k as isize - r as isize));
            for c in 0..4 {
                acc[c] += add[c] - sub[c];
            }
        }
    }
}

// Vector shapes.

fn paint(c: [u8; 4]) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], c[3]);
    p.anti_alias = true;
    p
}

fn stroke(st: &Style, join: LineJoin) -> Stroke {
    Stroke {
        width: st.width.max(0.5),
        line_cap: if st.dashed { LineCap::Butt } else { LineCap::Round },
        line_join: join,
        dash: st
            .dashed
            .then(|| StrokeDash::new(vec![st.width * 3.0, st.width * 2.0], 0.0))
            .flatten(),
        ..Stroke::default()
    }
}

fn fill_shape(pm: &mut Pixmap, path: &tiny_skia::Path, st: &Style, tf: Transform) {
    let mut c = st.color;
    match st.fill {
        Fill::None => return,
        Fill::Solid => {}
        Fill::Translucent => c[3] /= 3,
    }
    pm.fill_path(path, &paint(c), FillRule::Winding, tf, None);
}

fn polyline(pm: &mut Pixmap, pts: &[Pt], width: f32, color: [u8; 4], dashed: bool, tf: Transform) {
    let Some(first) = pts.first() else { return };
    if pts.len() == 1 || pts.iter().all(|p| p == first) {
        if let Some(dot) = PathBuilder::from_circle(first.x, first.y, width / 2.0) {
            pm.fill_path(&dot, &paint(color), FillRule::Winding, tf, None);
        }
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(first.x, first.y);
    for p in &pts[1..] {
        pb.line_to(p.x, p.y);
    }
    let Some(path) = pb.finish() else { return };
    let st = Style { width, dashed, ..Style::default() };
    pm.stroke_path(&path, &paint(color), &stroke(&st, LineJoin::Round), tf, None);
}

fn arrow(pm: &mut Pixmap, a: Pt, b: Pt, st: &Style, tf: Transform) {
    let len = a.dist(b);
    if len < 1.0 {
        return;
    }
    let (ux, uy) = ((b.x - a.x) / len, (b.y - a.y) / len);
    let head = (st.width * 4.0).max(14.0).min(len);
    let half = head * 0.45;
    let base = Pt::new(b.x - ux * head, b.y - uy * head);
    polyline(
        pm,
        &[a, Pt::new(base.x + ux * 1.0, base.y + uy * 1.0)],
        st.width,
        st.color,
        st.dashed,
        tf,
    );
    let mut pb = PathBuilder::new();
    pb.move_to(b.x, b.y);
    pb.line_to(base.x - uy * half, base.y + ux * half);
    pb.line_to(base.x + uy * half, base.y - ux * half);
    pb.close();
    if let Some(path) = pb.finish() {
        pm.fill_path(&path, &paint(st.color), FillRule::Winding, tf, None);
    }
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if r == 0.0 {
        return tiny_skia::Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect);
    }
    // Quarter circles as cubics.
    let k = 0.552_284_8 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

fn magnifier(
    pm: &mut Pixmap,
    source: oculi_core::annot::Bx,
    target: oculi_core::annot::Bx,
    st: &Style,
    offset: (f32, f32),
) {
    let (sx0, sy0, sx1, sy1) = box_px(&source, offset);
    if let Some((x0, y0, x1, y1)) = clamp_box(pm, (sx0, sy0, sx1, sy1))
        && let Some(rect) =
            tiny_skia::IntRect::from_xywh(x0 as i32, y0 as i32, (x1 - x0) as u32, (y1 - y0) as u32)
        && let Some(piece) = pm.clone_rect(rect)
    {
        let (tx, ty) = (target.x0 - offset.0, target.y0 - offset.1);
        let s = (target.width() / piece.width() as f32, target.height() / piece.height() as f32);
        let paint = PixmapPaint { quality: FilterQuality::Nearest, ..PixmapPaint::default() };
        pm.draw_pixmap(
            0,
            0,
            piece.as_ref(),
            &paint,
            Transform::from_row(s.0, 0.0, 0.0, s.1, tx, ty),
            None,
        );
    }
    let tf = Transform::from_translate(-offset.0, -offset.1);
    let line = Style { dashed: false, ..*st };
    for b in [source, target] {
        if let Some(r) = tiny_skia::Rect::from_ltrb(b.x0, b.y0, b.x1, b.y1) {
            pm.stroke_path(
                &PathBuilder::from_rect(r),
                &paint(st.color),
                &stroke(&line, LineJoin::Miter),
                tf,
                None,
            );
        }
    }
    let (sc, tc) = (source.centre(), target.centre());
    let from = Pt::new(if tc.x >= sc.x { source.x1 } else { source.x0 }, sc.y);
    let to = Pt::new(if tc.x >= sc.x { target.x0 } else { target.x1 }, tc.y);
    polyline(pm, &[from, to], (st.width / 2.0).max(1.0), st.color, true, tf);
}

// Text.

/// Fonts with Chinese, tried in order. PingFang sits in a versioned asset
/// folder on recent macOS, so the fixed paths come first.
const FONT_PATHS: &[&str] = &[
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/System/Library/Fonts/STHeiti Medium.ttc",
    "/System/Library/Fonts/PingFang.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "C:\\Windows\\Fonts\\msyh.ttc",
];

fn font() -> Option<&'static FontVec> {
    static FONT: OnceLock<Option<FontVec>> = OnceLock::new();
    FONT.get_or_init(|| {
        FONT_PATHS.iter().find_map(|p| {
            let bytes = std::fs::read(p).ok()?;
            FontVec::try_from_vec_and_index(bytes, 0).ok()
        })
    })
    .as_ref()
}

/// Whether text can be drawn on this machine.
pub fn has_font() -> bool {
    font().is_some()
}

/// The width and height `text` takes at `size`.
pub fn measure(text: &str, size: f32) -> (f32, f32) {
    let lines: Vec<&str> = text.split('\n').collect();
    let h = lines.len() as f32 * size * LINE_HEIGHT;
    let Some(f) = font() else {
        let em = |l: &str| l.chars().map(|c| if c.is_ascii() { 0.6 } else { 1.0 }).sum::<f32>();
        return (lines.iter().map(|l| em(l)).fold(0.0, f32::max) * size, h);
    };
    let sf = f.as_scaled(PxScale::from(size));
    let w = lines
        .iter()
        .map(|l| l.chars().map(|c| sf.h_advance(f.glyph_id(c))).sum::<f32>())
        .fold(0.0, f32::max);
    (w, h)
}

fn text_box(pm: &mut Pixmap, at: Pt, text: &str, st: &Style) {
    let size = st.font_size;
    let pad = size * TEXT_PAD;
    let (w, h) = measure(text, size);
    let mut color = st.color;
    if st.fill != Fill::None {
        let mut bg = st.color;
        if st.fill == Fill::Translucent {
            bg[3] /= 3;
        } else {
            color = contrast(st.color);
        }
        if let Some(p) = rounded(at.x, at.y, w + pad * 2.0, h + pad * 2.0, size * 0.2) {
            pm.fill_path(&p, &paint(bg), FillRule::Winding, Transform::identity(), None);
        }
    }
    glyphs(pm, Pt::new(at.x + pad, at.y + pad), text, size, color);
}

fn number(pm: &mut Pixmap, at: Pt, n: u32, st: &Style) {
    let r = number_radius(st.font_size);
    if let Some(c) = PathBuilder::from_circle(at.x, at.y, r) {
        pm.fill_path(&c, &paint(st.color), FillRule::Winding, Transform::identity(), None);
    }
    let label = n.to_string();
    let size = st.font_size * if label.len() > 2 { 0.7 } else { 0.9 };
    let (w, _) = measure(&label, size);
    let top = at.y - size * LINE_HEIGHT / 2.0;
    glyphs(pm, Pt::new(at.x - w / 2.0, top), &label, size, contrast(st.color));
}

/// White on dark colours, near-black on light ones.
fn contrast(c: [u8; 4]) -> [u8; 4] {
    let l = 0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32;
    if l > 160.0 { [0x1d, 0x1d, 0x1f, 0xff] } else { [0xff, 0xff, 0xff, 0xff] }
}

/// Lines of text with their top left at `at`.
fn glyphs(pm: &mut Pixmap, at: Pt, text: &str, size: f32, color: [u8; 4]) {
    let Some(f) = font() else { return };
    let scale = PxScale::from(size);
    let sf = f.as_scaled(scale);
    let line_h = size * LINE_HEIGHT;
    let (pw, ph) = (pm.width() as i32, pm.height() as i32);
    let data = pm.data_mut();
    for (i, line) in text.split('\n').enumerate() {
        let baseline =
            at.y + i as f32 * line_h + (line_h - (sf.ascent() - sf.descent())) / 2.0 + sf.ascent();
        let mut x = at.x;
        for ch in line.chars() {
            let id = f.glyph_id(ch);
            let g = id.with_scale_and_position(scale, ab_glyph::point(x, baseline));
            if let Some(o) = f.outline_glyph(g) {
                let b = o.px_bounds();
                o.draw(|gx, gy, cov| {
                    let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                    if px >= 0 && py >= 0 && px < pw && py < ph {
                        blend(data, ((py * pw + px) * 4) as usize, color, cov);
                    }
                });
            }
            x += sf.h_advance(id);
        }
    }
}

/// Source-over of a straight colour at `coverage` onto a premultiplied pixel.
fn blend(data: &mut [u8], i: usize, c: [u8; 4], coverage: f32) {
    let sa = c[3] as f32 / 255.0 * coverage.clamp(0.0, 1.0);
    if sa <= 0.0 {
        return;
    }
    for k in 0..3 {
        data[i + k] = (c[k] as f32 * sa + data[i + k] as f32 * (1.0 - sa)).round() as u8;
    }
    data[i + 3] = (255.0 * sa + data[i + 3] as f32 * (1.0 - sa)).round() as u8;
}

#[cfg(test)]
mod tests {
    use super::*;
    use oculi_core::annot::{Bx, Document, Tool};

    fn gray_image(w: u32, h: u32, v: u8) -> RgbaImage {
        RgbaImage::from_pixel(w, h, image::Rgba([v, v, v, 255]))
    }

    fn one(kind: Kind, style: Style) -> Shape {
        Shape { id: 1, kind, style }
    }

    fn px(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
        img.get_pixel(x, y).0
    }

    #[test]
    fn nothing_drawn_is_the_image_itself() {
        let img = gray_image(10, 8, 120);
        assert_eq!(flatten(&img, None, Filter::default(), [], Orientation::default()), img);
    }

    #[test]
    fn a_rectangle_strokes_its_edge_and_leaves_the_inside() {
        let img = gray_image(100, 100, 255);
        let s =
            one(Kind::Rect(Bx::new(Pt::new(10.0, 10.0), Pt::new(90.0, 90.0))), Style::default());
        let out = flatten(&img, None, Filter::default(), [&s], Orientation::default());
        assert_eq!(px(&out, 10, 50), Style::default().color);
        assert_eq!(px(&out, 50, 50), [255, 255, 255, 255]);
    }

    #[test]
    fn a_solid_fill_covers_the_inside() {
        let img = gray_image(60, 60, 255);
        let style = Style { fill: Fill::Solid, color: [0, 0, 255, 255], ..Style::default() };
        let s = one(Kind::Ellipse(Bx::new(Pt::new(5.0, 5.0), Pt::new(55.0, 55.0))), style);
        let out = flatten(&img, None, Filter::default(), [&s], Orientation::default());
        assert_eq!(px(&out, 30, 30), [0, 0, 255, 255]);
        assert_eq!(px(&out, 1, 1), [255, 255, 255, 255]);
    }

    #[test]
    fn mosaic_blocks_take_their_average() {
        let mut img = RgbaImage::new(12, 12);
        for (x, _, p) in img.enumerate_pixels_mut() {
            *p = image::Rgba(if x % 2 == 0 { [0, 0, 0, 255] } else { [200, 100, 50, 255] });
        }
        let style = Style { width: 2.0, ..Style::default() }; // 6 px blocks
        let s = one(Kind::Mosaic(Bx::new(Pt::new(0.0, 0.0), Pt::new(12.0, 12.0))), style);
        let out = flatten(&img, None, Filter::default(), [&s], Orientation::default());
        assert_eq!(px(&out, 0, 0), [100, 50, 25, 255]);
        assert_eq!(px(&out, 5, 5), px(&out, 0, 0));
    }

    #[test]
    fn blur_smooths_an_edge_and_stays_inside_its_box() {
        let mut img = gray_image(40, 10, 0);
        for y in 0..10 {
            for x in 20..40 {
                img.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
            }
        }
        let s = one(Kind::Blur(Bx::new(Pt::new(10.0, 0.0), Pt::new(30.0, 10.0))), Style::default());
        let out = flatten(&img, None, Filter::default(), [&s], Orientation::default());
        let mid = px(&out, 20, 5)[0];
        assert!(mid > 40 && mid < 215, "edge blurred: {mid}");
        assert_eq!(px(&out, 5, 5), [0, 0, 0, 255], "outside the box untouched");
    }

    #[test]
    fn invert_and_gray() {
        let img = RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
        let inv =
            flatten(&img, None, Filter { invert: true, gray: false }, [], Orientation::default());
        assert_eq!(px(&inv, 0, 0), [0, 255, 255, 255]);
        let g =
            flatten(&img, None, Filter { invert: false, gray: true }, [], Orientation::default());
        assert_eq!(px(&g, 0, 0), [54, 54, 54, 255]);
    }

    #[test]
    fn crop_and_turn_move_pixels_where_the_pin_shows_them() {
        let mut img = gray_image(4, 2, 0);
        img.put_pixel(1, 0, image::Rgba([255, 0, 0, 255]));
        let crop = Some(Rect::new(1, 0, 3, 2));
        let o = Orientation { quarter: 1, ..Orientation::default() };
        let out = flatten(&img, crop, Filter::default(), [], o);
        assert_eq!(out.dimensions(), (2, 3));
        // Top left of the crop turns to the top right.
        assert_eq!(px(&out, 1, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn shapes_follow_the_crop() {
        let img = gray_image(100, 100, 255);
        let style = Style { fill: Fill::Solid, color: [0, 128, 0, 255], ..Style::default() };
        let s = one(Kind::Rect(Bx::new(Pt::new(50.0, 50.0), Pt::new(60.0, 60.0))), style);
        let out = flatten(
            &img,
            Some(Rect::new(40, 40, 30, 30)),
            Filter::default(),
            [&s],
            Orientation::default(),
        );
        assert_eq!(px(&out, 15, 15), [0, 128, 0, 255]);
    }

    #[test]
    fn a_number_badge_is_its_colour_around_the_digit() {
        let img = gray_image(100, 100, 255);
        let style = Style { color: [0, 0, 200, 255], font_size: 28.0, ..Style::default() };
        let s = one(Kind::Number { at: Pt::new(50.0, 50.0), n: 7 }, style);
        let out = flatten(&img, None, Filter::default(), [&s], Orientation::default());
        // Inside the circle, away from the digit.
        assert_eq!(px(&out, 50, 32), [0, 0, 200, 255]);
        assert_eq!(px(&out, 5, 5), [255, 255, 255, 255]);
    }

    #[test]
    fn text_draws_ink_when_a_font_is_present() {
        if !has_font() {
            return;
        }
        let img = gray_image(200, 60, 255);
        let style = Style { color: [0, 0, 0, 255], font_size: 24.0, ..Style::default() };
        let s = one(Kind::Text { at: Pt::new(4.0, 4.0), text: "Oculi 截图".into() }, style);
        let out = flatten(&img, None, Filter::default(), [&s], Orientation::default());
        let dark = out.pixels().filter(|p| p.0[0] < 100).count();
        assert!(dark > 50, "{dark} dark pixels");
        let (w, h) = measure("Oculi 截图", 24.0);
        assert!(w > 80.0 && h > 24.0);
    }

    #[test]
    fn the_magnifier_copies_its_source_enlarged() {
        let mut img = gray_image(100, 50, 255);
        for y in 10..20 {
            for x in 10..20 {
                img.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            }
        }
        let mut doc = Document::default();
        doc.begin(Tool::Magnifier, Pt::new(10.0, 10.0), Style { width: 1.0, ..Style::default() });
        doc.drag(Pt::new(10.0, 10.0), Pt::new(20.0, 20.0));
        doc.commit();
        let out = flatten(&img, None, Filter::default(), doc.shapes(), Orientation::default());
        // Target is 36..56 × 10..30: its middle is the red square, doubled.
        assert_eq!(px(&out, 46, 20), [255, 0, 0, 255]);
    }

    #[test]
    fn frame_rounds_corners_and_pads_for_the_shadow() {
        let img = gray_image(100, 80, 200);
        let look = Look { radius: 16.0, border: 0.0, shadow: false, ..Look::default() };
        let out = frame(&img, &look, 1.0);
        assert_eq!(out.dimensions(), (100, 80));
        assert_eq!(px(&out, 0, 0)[3], 0, "corner cut");
        assert_eq!(px(&out, 50, 40), [200, 200, 200, 255]);
        let shadowed = frame(&img, &Look { shadow: true, ..look }, 1.0);
        assert_eq!(shadowed.dimensions(), (148, 128));
    }

    #[test]
    fn a_text_card_fits_its_text() {
        let card = text_card("hello\nworld", 20.0, false);
        assert!(card.width() > 40 && card.height() > 50);
        assert_eq!(px(&card, 1, 1), [255, 255, 255, 255]);
    }
}
