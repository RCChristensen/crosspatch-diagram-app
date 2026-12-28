// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! A small renderer for Windows Enhanced Metafiles (EMF), the picture format most vendor
//! Visio stencils use. It draws the GDI records (paths, polygons, curves, pens, brushes,
//! clipping and embedded bitmaps) with tiny-skia. Text records and EMF+ comments are skipped;
//! files that carry EMF+ also carry the GDI version, which is what we draw.

use resvg::tiny_skia::{
    self as sk, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, PixmapPaint, Rect as SkRect, Transform,
};

pub fn is_emf(b: &[u8]) -> bool {
    b.len() > 88 && u32::from_le_bytes([b[0], b[1], b[2], b[3]]) == 1 && &b[40..44] == b" EMF"
}

#[derive(Clone, Copy, Debug)]
struct Xf {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Xf {
    const ID: Xf = Xf { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
    /// Apply `self` first, then `o`.
    fn then(self, o: Xf) -> Xf {
        Xf {
            a: o.a * self.a + o.c * self.b,
            b: o.b * self.a + o.d * self.b,
            c: o.a * self.c + o.c * self.d,
            d: o.b * self.c + o.d * self.d,
            e: o.a * self.e + o.c * self.f + o.e,
            f: o.b * self.e + o.d * self.f + o.f,
        }
    }
    fn scale(&self) -> f32 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }
    fn sk(&self) -> Transform {
        Transform::from_row(self.a, self.b, self.c, self.d, self.e, self.f)
    }
}

#[derive(Clone, Copy, Debug)]
struct Pen {
    color: Option<[u8; 3]>,
    width: f32,
    cosmetic: bool,
    cap: LineCap,
    join: LineJoin,
}

#[derive(Clone, Copy, Debug)]
enum Obj {
    Pen(Pen),
    Brush(Option<[u8; 3]>),
    Other,
}

#[derive(Clone)]
struct Dc {
    world: Xf,
    win_org: (f32, f32),
    win_ext: (f32, f32),
    vp_org: (f32, f32),
    vp_ext: (f32, f32),
    map_mode: u32,
    pen: Pen,
    brush: Option<[u8; 3]>,
    fill_rule: FillRule,
    cur: (f32, f32),
    clip: Option<Mask>,
    nop: bool,
    miter: f32,
}

const BLACK_PEN: Pen = Pen { color: Some([0, 0, 0]), width: 0.0, cosmetic: true, cap: LineCap::Round, join: LineJoin::Round };

struct R<'a> {
    d: &'a [u8],
}

impl R<'_> {
    fn u32(&self, o: usize) -> u32 {
        self.d.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).unwrap_or(0)
    }
    fn i32(&self, o: usize) -> i32 {
        self.u32(o) as i32
    }
    fn i16(&self, o: usize) -> i16 {
        self.d.get(o..o + 2).map(|s| i16::from_le_bytes([s[0], s[1]])).unwrap_or(0)
    }
    fn f32(&self, o: usize) -> f32 {
        f32::from_bits(self.u32(o))
    }
    fn color(&self, o: usize) -> [u8; 3] {
        let c = self.u32(o);
        [c as u8, (c >> 8) as u8, (c >> 16) as u8]
    }
}

struct Renderer {
    pix: Pixmap,
    out: Xf,
    device_scale: (f32, f32),
    dc: Dc,
    stack: Vec<Dc>,
    objects: std::collections::HashMap<u32, Obj>,
    path: Option<PathBuilder>,
}

/// The widest pen drawn, in picture pixels, and the longest corner spike of a mitred join, in pen widths.
const MAX_PEN_WIDTH: f32 = 4000.0;
const MAX_MITER: f32 = 20.0;

impl Renderer {
    /// Logical -> output pixel transform.
    fn m(&self) -> Xf {
        let dc = &self.dc;
        let page = match dc.map_mode {
            7 | 8 => {
                let sx = if dc.win_ext.0.abs() > 1e-9 { dc.vp_ext.0 / dc.win_ext.0 } else { 1.0 };
                let mut sy = if dc.win_ext.1.abs() > 1e-9 { dc.vp_ext.1 / dc.win_ext.1 } else { 1.0 };
                if dc.map_mode == 7 {
                    // Isotropic keeps the aspect ratio.
                    let s = sx.abs().min(sy.abs());
                    sy = s * sy.signum();
                    let sx = s * sx.signum();
                    return dc.world.then(Xf { a: sx, b: 0.0, c: 0.0, d: sy, e: dc.vp_org.0 - dc.win_org.0 * sx, f: dc.vp_org.1 - dc.win_org.1 * sy }).then(self.out);
                }
                Xf { a: sx, b: 0.0, c: 0.0, d: sy, e: dc.vp_org.0 - dc.win_org.0 * sx, f: dc.vp_org.1 - dc.win_org.1 * sy }
            }
            2..=6 => {
                // Metric/English modes: fixed units, y axis up.
                let per_mm = self.device_scale;
                let mm = match dc.map_mode {
                    2 => 0.1,
                    3 => 0.01,
                    4 => 0.254,
                    5 => 0.0254,
                    _ => 25.4 / 1440.0,
                };
                let (sx, sy) = (mm * per_mm.0, -mm * per_mm.1);
                Xf { a: sx, b: 0.0, c: 0.0, d: sy, e: dc.vp_org.0 - dc.win_org.0 * sx, f: dc.vp_org.1 - dc.win_org.1 * sy }
            }
            _ => Xf { e: dc.vp_org.0 - dc.win_org.0, f: dc.vp_org.1 - dc.win_org.1, ..Xf::ID },
        };
        dc.world.then(page).then(self.out)
    }

    fn pt(&self, x: f32, y: f32) -> (f32, f32) {
        self.m().apply(x, y)
    }

    fn paint(rgb: [u8; 3]) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color_rgba8(rgb[0], rgb[1], rgb[2], 255);
        p.anti_alias = true;
        p
    }

    /// Is this path safe to hand to the painter? Its corners must be finite and within a sane distance of the picture: the painter's
    /// scan-line code asserts (panics) on paths with coordinates far outside it, which a damaged or crafted picture can make.
    fn drawable(path: &sk::Path) -> bool {
        let b = path.bounds();
        [b.left(), b.top(), b.right(), b.bottom()].iter().all(|v| v.is_finite() && v.abs() < 1.0e5)
    }

    fn fill(&mut self, path: &sk::Path) {
        if self.dc.nop || !Self::drawable(path) {
            return;
        }
        if let Some(c) = self.dc.brush {
            self.pix.fill_path(path, &Self::paint(c), self.dc.fill_rule, Transform::identity(), self.dc.clip.as_ref());
        }
    }

    fn stroke(&mut self, path: &sk::Path) {
        if self.dc.nop || !Self::drawable(path) {
            return;
        }
        let pen = self.dc.pen;
        let Some(c) = pen.color else { return };
        let w = if pen.cosmetic || pen.width <= 0.0 { 0.0 } else { pen.width * self.m().scale() };
        // A pen thousands of times wider than the picture (or a sharp corner with a huge miter) gives the painter an outline far outside it, and the
        // painter's scan-line code asserts on that: the width is held to a size no real picture uses, and the corner spike to a few widths.
        let w = if w.is_finite() { w.min(MAX_PEN_WIDTH) } else { 0.0 };
        let miter = if self.dc.miter.is_finite() { self.dc.miter.clamp(1.0, MAX_MITER) } else { 10.0 };
        let stroke = sk::Stroke { width: if w < 1.0 { 0.0 } else { w }, miter_limit: miter, line_cap: pen.cap, line_join: pen.join, dash: None };
        self.pix.stroke_path(path, &Self::paint(c), &stroke, Transform::identity(), self.dc.clip.as_ref());
    }

    fn poly(&self, pts: &[(f32, f32)], close: bool) -> Option<sk::Path> {
        let mut pb = PathBuilder::new();
        self.poly_into(&mut pb, pts, close);
        pb.finish()
    }

    fn poly_into(&self, pb: &mut PathBuilder, pts: &[(f32, f32)], close: bool) {
        for (i, (x, y)) in pts.iter().enumerate() {
            let (x, y) = self.pt(*x, *y);
            if i == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        if close && pts.len() > 2 {
            pb.close();
        }
    }

    fn set_clip(&mut self, path: Option<&sk::Path>, mode: u32) {
        let (w, h) = (self.pix.width(), self.pix.height());
        match (path, mode) {
            (None, _) => self.dc.clip = None,
            (Some(p), _) if !Self::drawable(p) => {}
            (Some(p), 1) if self.dc.clip.is_some() => {
                if let Some(m) = self.dc.clip.as_mut() {
                    m.intersect_path(p, FillRule::Winding, true, Transform::identity());
                }
            }
            (Some(p), _) => {
                if let Some(mut m) = Mask::new(w, h) {
                    m.fill_path(p, FillRule::Winding, true, Transform::identity());
                    self.dc.clip = Some(m);
                }
            }
        }
    }

    /// Draw a DIB from a STRETCHDIBITS/BITBLT record onto the logical rectangle.
    fn bitmap(&mut self, r: &R, off_bmi: usize, off_bits: usize, src: (i32, i32, i32, i32), dest: (f32, f32, f32, f32), rop: u32) {
        let bpp = r.d.get(off_bmi + 14).copied().unwrap_or(0);
        // Raster operations used for masking: approximate them with transparency.
        let key: Option<[u8; 3]> = match rop {
            0x00EE_0086 if bpp == 1 => return, // OR with a 1-bit mask: the mask itself isn't drawn
            0x00EE_0086 => Some([0, 0, 0]),     // OR: black leaves the page as it was
            0x0088_00C6 => Some([255, 255, 255]), // AND: white leaves the page as it was
            0x00AA_0029 => return,              // no-op
            _ => None,
        };
        let Some(mut img) = decode_dib(r.d, off_bmi, off_bits) else { return };
        if let Some(k) = key {
            for px in img.pixels_mut() {
                let c = px.demultiply();
                if c.red() == k[0] && c.green() == k[1] && c.blue() == k[2] {
                    *px = sk::PremultipliedColorU8::TRANSPARENT;
                }
            }
        }
        let (bw, bh) = (img.width() as i32, img.height() as i32);
        let (sx, sy, mut sw, mut sh) = src;
        if sw <= 0 || sh <= 0 {
            sw = bw;
            sh = bh;
        }
        let (sx, sy) = (sx.clamp(0, bw - 1), sy.clamp(0, bh - 1));
        let (sw, sh) = (sw.min(bw - sx).max(1), sh.min(bh - sy).max(1));
        let Some(crop) = img.clone_rect(sk::IntRect::from_xywh(sx, sy, sw as u32, sh as u32).unwrap_or(sk::IntRect::from_xywh(0, 0, bw as u32, bh as u32).unwrap())) else { return };
        let (dx, dy, dw, dh) = dest;
        let to_logical = Xf { a: dw / sw as f32, b: 0.0, c: 0.0, d: dh / sh as f32, e: dx, f: dy };
        let t = to_logical.then(self.m());
        let paint = PixmapPaint { quality: sk::FilterQuality::Bilinear, ..Default::default() };
        self.pix.draw_pixmap(0, 0, crop.as_ref(), &paint, t.sk(), self.dc.clip.as_ref());
    }
}

pub fn decode_dib(d: &[u8], off_bmi: usize, off_bits: usize) -> Option<Pixmap> {
    let r = R { d };
    let hsize = r.u32(off_bmi) as usize;
    let w = r.i32(off_bmi + 4);
    let h = r.i32(off_bmi + 8);
    let bpp = r.d.get(off_bmi + 14..off_bmi + 16).map(|s| u16::from_le_bytes([s[0], s[1]]))? as usize;
    let comp = r.u32(off_bmi + 16);
    if w <= 0 || h == 0 || w > 8192 || h.unsigned_abs() > 8192 || !(comp == 0 || comp == 3) {
        return None;
    }
    let (w, top_down, hh) = (w as usize, h < 0, h.unsigned_abs() as usize);
    let used = r.u32(off_bmi + 32) as usize;
    // (The file's own palette count is trusted only up to what the bit depth can address.)
    let pal_n = if bpp <= 8 { if used > 0 { used.min(1 << bpp) } else { 1 << bpp } } else { 0 };
    let pal_off = off_bmi + hsize + if comp == 3 && hsize == 40 { 12 } else { 0 };
    let pal: Vec<[u8; 3]> = (0..pal_n).map(|i| {
        let o = pal_off + i * 4;
        [*d.get(o + 2).unwrap_or(&0), *d.get(o + 1).unwrap_or(&0), *d.get(o).unwrap_or(&0)]
    }).collect();
    let stride = (w * bpp).div_ceil(32) * 4;
    let mut px = vec![0u8; w * hh * 4];
    let mut any_alpha = false;
    for row in 0..hh {
        let src_row = if top_down { row } else { hh - 1 - row };
        let base = off_bits + src_row * stride;
        for x in 0..w {
            let (rgb, a) = match bpp {
                32 => {
                    let o = base + x * 4;
                    let s = d.get(o..o + 4)?;
                    any_alpha |= s[3] != 0;
                    ([s[2], s[1], s[0]], s[3])
                }
                24 => {
                    let o = base + x * 3;
                    let s = d.get(o..o + 3)?;
                    ([s[2], s[1], s[0]], 255)
                }
                16 => {
                    let o = base + x * 2;
                    let v = u16::from_le_bytes([*d.get(o)?, *d.get(o + 1)?]);
                    let c = |s: u16| ((s & 31) as u32 * 255 / 31) as u8;
                    ([c(v >> 10), c(v >> 5), c(v)], 255)
                }
                1 | 4 | 8 => {
                    let bit = x * bpp;
                    let byte = *d.get(base + bit / 8)?;
                    let idx = (byte >> (8 - bpp - bit % 8)) & ((1u16 << bpp) - 1) as u8;
                    (*pal.get(idx as usize).unwrap_or(&[0, 0, 0]), 255)
                }
                _ => return None,
            };
            let o = (row * w + x) * 4;
            px[o..o + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], a]);
        }
    }
    if bpp == 32 && !any_alpha {
        px.chunks_mut(4).for_each(|c| c[3] = 255);
    }
    // tiny-skia wants premultiplied pixels.
    for c in px.chunks_mut(4) {
        let a = c[3] as u16;
        for v in &mut c[..3] {
            *v = ((*v as u16 * a + 127) / 255) as u8;
        }
    }
    Pixmap::from_vec(px, sk::IntSize::from_wh(w as u32, hh as u32)?)
}

fn stock(i: u32) -> Obj {
    match i & 0x7fff_ffff {
        0 | 18 => Obj::Brush(Some([255, 255, 255])),
        1 => Obj::Brush(Some([0xc0, 0xc0, 0xc0])),
        2 => Obj::Brush(Some([0x80, 0x80, 0x80])),
        3 => Obj::Brush(Some([0x40, 0x40, 0x40])),
        4 => Obj::Brush(Some([0, 0, 0])),
        5 => Obj::Brush(None),
        6 => Obj::Pen(Pen { color: Some([255, 255, 255]), ..BLACK_PEN }),
        7 | 19 => Obj::Pen(BLACK_PEN),
        8 => Obj::Pen(Pen { color: None, ..BLACK_PEN }),
        _ => Obj::Other,
    }
}

fn pen_style(style: u32, width: f32, color: [u8; 3], geometric: bool) -> Pen {
    let cap = match style & 0xf00 {
        0x100 => LineCap::Square,
        0x200 => LineCap::Butt,
        _ => LineCap::Round,
    };
    let join = match style & 0xf000 {
        0x1000 => LineJoin::Bevel,
        0x2000 => LineJoin::Miter,
        _ => LineJoin::Round,
    };
    Pen { color: if style & 0xf == 5 { None } else { Some(color) }, width, cosmetic: !geometric && width <= 1.0, cap, join }
}

/// Render an EMF into an RGBA picture whose longest side is at most `max_px`. (A panic inside the renderer, on a damaged picture, gives `None`.)
pub fn render(data: &[u8], max_px: u32) -> Option<image::RgbaImage> {
    crate::limits::guard_value(|| render_unguarded(data, max_px))
}

fn render_unguarded(data: &[u8], max_px: u32) -> Option<image::RgbaImage> {
    if !is_emf(data) {
        return None;
    }
    let r = R { d: data };
    let mut bounds = (r.i32(8) as f32, r.i32(12) as f32, r.i32(16) as f32 + 1.0, r.i32(20) as f32 + 1.0);
    let dev = (r.i32(72) as f32, r.i32(76) as f32);
    let mm = (r.i32(80) as f32, r.i32(84) as f32);
    let device_scale = (if mm.0 > 0.0 { dev.0 / mm.0 } else { 3.78 }, if mm.1 > 0.0 { dev.1 / mm.1 } else { 3.78 });
    if bounds.2 - bounds.0 < 2.0 || bounds.3 - bounds.1 < 2.0 {
        // Fall back to the frame (0.01 mm units).
        let f = |o: usize, s: f32| r.i32(o) as f32 / 100.0 * s;
        bounds = (f(24, device_scale.0), f(28, device_scale.1), f(32, device_scale.0), f(36, device_scale.1));
    }
    let (bw, bh) = ((bounds.2 - bounds.0).max(1.0), (bounds.3 - bounds.1).max(1.0));
    let scale = max_px as f32 / bw.max(bh);
    let (w, h) = (((bw * scale).ceil() as u32).max(1), ((bh * scale).ceil() as u32).max(1));
    let mut rd = Renderer {
        pix: Pixmap::new(w, h)?,
        out: Xf { a: scale, b: 0.0, c: 0.0, d: scale, e: -bounds.0 * scale, f: -bounds.1 * scale },
        device_scale,
        dc: Dc {
            world: Xf::ID,
            win_org: (0.0, 0.0),
            win_ext: (1.0, 1.0),
            vp_org: (0.0, 0.0),
            vp_ext: (1.0, 1.0),
            map_mode: 1,
            pen: BLACK_PEN,
            brush: Some([255, 255, 255]),
            fill_rule: FillRule::EvenOdd,
            cur: (0.0, 0.0),
            clip: None,
            nop: false,
            miter: 10.0,
        },
        stack: Vec::new(),
        objects: Default::default(),
        path: None,
    };

    let mut i = 0usize;
    let mut guard = 0u32;
    while i + 8 <= data.len() && guard < 2_000_000 {
        guard += 1;
        let t = r.u32(i);
        let size = r.u32(i + 4) as usize;
        if size < 8 || i + size > data.len() {
            break;
        }
        let rec = R { d: &data[i..i + size] };
        handle(&mut rd, t, &rec);
        if t == 14 {
            break;
        }
        i += size;
    }

    // Back to straight (non-premultiplied) RGBA.
    let mut out = image::RgbaImage::new(w, h);
    for (p, c) in out.pixels_mut().zip(rd.pix.pixels()) {
        let d = c.demultiply();
        *p = image::Rgba([d.red(), d.green(), d.blue(), d.alpha()]);
    }
    Some(out)
}

fn points(r: &R, small: bool, off: usize, n: usize) -> Vec<(f32, f32)> {
    (0..n)
        .map(|k| if small { (r.i16(off + k * 4) as f32, r.i16(off + k * 4 + 2) as f32) } else { (r.i32(off + k * 8) as f32, r.i32(off + k * 8 + 4) as f32) })
        .collect()
}

fn handle(rd: &mut Renderer, t: u32, r: &R) {
    let small = matches!(t, 85..=91);
    match t {
        9 => rd.dc.win_ext = (r.i32(8) as f32, r.i32(12) as f32),
        10 => rd.dc.win_org = (r.i32(8) as f32, r.i32(12) as f32),
        11 => rd.dc.vp_ext = (r.i32(8) as f32, r.i32(12) as f32),
        12 => rd.dc.vp_org = (r.i32(8) as f32, r.i32(12) as f32),
        31 | 32 => {
            let (xn, xd, yn, yd) = (r.i32(8) as f32, r.i32(12) as f32, r.i32(16) as f32, r.i32(20) as f32);
            let e = if t == 31 { &mut rd.dc.vp_ext } else { &mut rd.dc.win_ext };
            if xd != 0.0 && yd != 0.0 {
                *e = (e.0 * xn / xd, e.1 * yn / yd);
            }
        }
        17 => rd.dc.map_mode = r.u32(8),
        19 => rd.dc.fill_rule = if r.u32(8) == 2 { FillRule::Winding } else { FillRule::EvenOdd },
        20 => rd.dc.nop = r.u32(8) == 11,
        58 => rd.dc.miter = r.f32(8),
        35 | 36 => {
            let x = Xf { a: r.f32(8), b: r.f32(12), c: r.f32(16), d: r.f32(20), e: r.f32(24), f: r.f32(28) };
            let mode = if t == 35 { 4 } else { r.u32(32) };
            rd.dc.world = match mode {
                1 => Xf::ID,
                2 => x.then(rd.dc.world),
                3 => rd.dc.world.then(x),
                _ => x,
            };
        }
        33 => rd.stack.push(rd.dc.clone()),
        34 => {
            let n = r.i32(8);
            let keep = if n < 0 { rd.stack.len() as i32 + n } else { n - 1 };
            if keep >= 0 && (keep as usize) < rd.stack.len() {
                rd.dc = rd.stack[keep as usize].clone();
                rd.stack.truncate(keep as usize);
            }
        }
        38 => {
            let pen = pen_style(r.u32(12), r.i32(16) as f32, r.color(24), false);
            rd.objects.insert(r.u32(8), Obj::Pen(Pen { cosmetic: r.i32(16) <= 1, ..pen }));
        }
        95 => {
            let style = r.u32(28);
            let brush_style = r.u32(36);
            let mut pen = pen_style(style, r.u32(32) as f32, r.color(40), style & 0x10000 != 0);
            if brush_style == 1 {
                pen.color = None;
            }
            rd.objects.insert(r.u32(8), Obj::Pen(pen));
        }
        39 => {
            let style = r.u32(12);
            rd.objects.insert(r.u32(8), Obj::Brush(if style == 1 { None } else { Some(r.color(16)) }));
        }
        93 | 94 => {
            rd.objects.insert(r.u32(8), Obj::Brush(Some([0x99, 0x99, 0x99])));
        }
        82 | 49 | 96 => {
            rd.objects.insert(r.u32(8), Obj::Other);
        }
        37 => {
            let ih = r.u32(8);
            let obj = if ih & 0x8000_0000 != 0 { stock(ih) } else { rd.objects.get(&ih).copied().unwrap_or(Obj::Other) };
            match obj {
                Obj::Pen(p) => rd.dc.pen = p,
                Obj::Brush(b) => rd.dc.brush = b,
                Obj::Other => {}
            }
        }
        40 => {
            rd.objects.remove(&r.u32(8));
        }
        27 => {
            rd.dc.cur = (r.i32(8) as f32, r.i32(12) as f32);
            let p = rd.pt(rd.dc.cur.0, rd.dc.cur.1);
            if let Some(pb) = rd.path.as_mut() {
                pb.move_to(p.0, p.1);
            }
        }
        54 => {
            let to = (r.i32(8) as f32, r.i32(12) as f32);
            let (a, b) = (rd.pt(rd.dc.cur.0, rd.dc.cur.1), rd.pt(to.0, to.1));
            match rd.path.as_mut() {
                Some(pb) => {
                    if pb.is_empty() {
                        pb.move_to(a.0, a.1);
                    }
                    pb.line_to(b.0, b.1);
                }
                None => {
                    let mut pb = PathBuilder::new();
                    pb.move_to(a.0, a.1);
                    pb.line_to(b.0, b.1);
                    if let Some(p) = pb.finish() {
                        rd.stroke(&p);
                    }
                }
            }
            rd.dc.cur = to;
        }
        // Polygons, polylines and Béziers (16- and 32-bit point versions).
        2..=6 | 85..=89 => {
            let n = r.u32(24) as usize;
            let pts = points(r, small, 28, n.min(1_000_000));
            if pts.is_empty() {
                return;
            }
            let kind = if small { t - 83 } else { t };
            let mut own = PathBuilder::new();
            let in_path = rd.path.is_some();
            let cur = rd.pt(rd.dc.cur.0, rd.dc.cur.1);
            let mapped: Vec<(f32, f32)> = pts.iter().map(|p| rd.pt(p.0, p.1)).collect();
            {
                let pb = rd.path.as_mut().unwrap_or(&mut own);
                match kind {
                    2 => {
                        pb.move_to(mapped[0].0, mapped[0].1);
                        for c in mapped[1..].chunks(3) {
                            if c.len() == 3 {
                                pb.cubic_to(c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1);
                            }
                        }
                    }
                    5 => {
                        if pb.is_empty() {
                            pb.move_to(cur.0, cur.1);
                        }
                        for c in mapped.chunks(3) {
                            if c.len() == 3 {
                                pb.cubic_to(c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1);
                            }
                        }
                    }
                    6 => {
                        if pb.is_empty() {
                            pb.move_to(cur.0, cur.1);
                        }
                        for p in &mapped {
                            pb.line_to(p.0, p.1);
                        }
                    }
                    _ => {
                        pb.move_to(mapped[0].0, mapped[0].1);
                        for p in &mapped[1..] {
                            pb.line_to(p.0, p.1);
                        }
                        if kind == 3 {
                            pb.close();
                        }
                    }
                }
            }
            if matches!(kind, 5 | 6) {
                rd.dc.cur = *pts.last().unwrap();
            }
            if !in_path
                && let Some(p) = own.finish() {
                    if kind == 3 {
                        rd.fill(&p);
                    }
                    rd.stroke(&p);
                }
        }
        7 | 8 | 90 | 91 => {
            let np = (r.u32(24) as usize).min(100_000);
            let counts: Vec<usize> = (0..np).map(|k| r.u32(32 + k * 4) as usize).collect();
            let mut off = 32 + np * 4;
            let polygon = t == 8 || t == 91;
            let mut pb = PathBuilder::new();
            for c in counts {
                let pts = points(r, small, off, c.min(1_000_000));
                off += c * if small { 4 } else { 8 };
                rd.poly_into(&mut pb, &pts, polygon);
            }
            if let Some(p) = pb.finish() {
                if polygon {
                    rd.fill(&p);
                }
                rd.stroke(&p);
            }
        }
        42..=44 => {
            let (l, tp, rr, b) = (r.i32(8) as f32, r.i32(12) as f32, r.i32(16) as f32, r.i32(20) as f32);
            let path = if t == 43 {
                rd.poly(&[(l, tp), (rr, tp), (rr, b), (l, b)], true)
            } else {
                let (rx, ry) = if t == 44 { (r.i32(24) as f32 / 2.0, r.i32(28) as f32 / 2.0) } else { ((rr - l) / 2.0, (b - tp) / 2.0) };
                let (rx, ry) = (rx.abs().min((rr - l).abs() / 2.0), ry.abs().min((b - tp).abs() / 2.0));
                // Rounded rectangle / ellipse as a polygon in logical space.
                let mut pts = Vec::new();
                let corners = [(rr - rx, tp + ry, -90.0f32), (rr - rx, b - ry, 0.0), (l + rx, b - ry, 90.0), (l + rx, tp + ry, 180.0)];
                for (cx, cy, a0) in corners {
                    for k in 0..=8 {
                        let a = (a0 + 90.0 * k as f32 / 8.0).to_radians();
                        pts.push((cx + rx * a.cos(), cy + ry * a.sin()));
                    }
                }
                rd.poly(&pts, true)
            };
            if let Some(p) = path {
                rd.fill(&p);
                rd.stroke(&p);
            }
        }
        59 => rd.path = Some(PathBuilder::new()),
        61 => {
            if let Some(pb) = rd.path.as_mut() {
                pb.close();
            }
        }
        68 => rd.path = None,
        62..=64 | 67 => {
            let pb = rd.path.take();
            let path = pb.and_then(|p| p.finish());
            match t {
                62 => {
                    if let Some(p) = &path {
                        rd.fill(p);
                    }
                }
                63 => {
                    if let Some(p) = &path {
                        rd.fill(p);
                        rd.stroke(p);
                    }
                }
                64 => {
                    if let Some(p) = &path {
                        rd.stroke(p);
                    }
                }
                _ => {
                    let mode = r.u32(8);
                    if let Some(p) = &path {
                        rd.set_clip(Some(p), mode);
                    }
                }
            }
        }
        60 => {}
        30 => {
            let (l, tp, rr, b) = (r.i32(8) as f32, r.i32(12) as f32, r.i32(16) as f32, r.i32(20) as f32);
            if let Some(p) = rd.poly(&[(l, tp), (rr, tp), (rr, b), (l, b)], true) {
                rd.set_clip(Some(&p), 1);
            }
        }
        75 => {
            let cb = r.u32(8) as usize;
            let mode = r.u32(12);
            if cb == 0 || mode == 5 && cb < 32 {
                rd.set_clip(None, 5);
                return;
            }
            let n = (r.u32(16 + 8) as usize).min(10_000);
            let mut pb = PathBuilder::new();
            for k in 0..n {
                let o = 16 + 32 + k * 16;
                let (l, tp, rr, b) = (r.i32(o) as f32, r.i32(o + 4) as f32, r.i32(o + 8) as f32, r.i32(o + 12) as f32);
                // Region rectangles are in device units.
                let (x0, y0) = rd.out.apply(l, tp);
                let (x1, y1) = rd.out.apply(rr, b);
                if let Some(rect) = SkRect::from_ltrb(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)) {
                    pb.push_rect(rect);
                }
            }
            match pb.finish() {
                Some(p) => rd.set_clip(Some(&p), if mode == 1 { 1 } else { 5 }),
                None => rd.set_clip(None, 5),
            }
        }
        81 => {
            let dest = (r.i32(24) as f32, r.i32(28) as f32, r.i32(72) as f32, r.i32(76) as f32);
            let src = (r.i32(32), r.i32(36), r.i32(40), r.i32(44));
            if r.u32(52) > 0 && r.u32(60) > 0 {
                rd.bitmap(r, r.u32(48) as usize, r.u32(56) as usize, src, dest, r.u32(68));
            }
        }
        76 | 77 => {
            let dest = (r.i32(24) as f32, r.i32(28) as f32, r.i32(32) as f32, r.i32(36) as f32);
            let cb_bmi = r.u32(88);
            let rop = r.u32(40);
            if cb_bmi == 0 {
                // No bitmap: only these operations paint; the rest leave the page alone.
                let fill = match rop {
                    0x00F0_0021 => rd.dc.brush,
                    0x00FF_0062 => Some([255, 255, 255]),
                    0x0000_0042 => Some([0, 0, 0]),
                    _ => None,
                };
                if let (Some(c), Some(p)) = (fill, rd.poly(&[(dest.0, dest.1), (dest.0 + dest.2, dest.1), (dest.0 + dest.2, dest.1 + dest.3), (dest.0, dest.1 + dest.3)], true)) {
                    let keep = rd.dc.brush;
                    rd.dc.brush = Some(c);
                    rd.fill(&p);
                    rd.dc.brush = keep;
                }
            } else {
                let src = if t == 77 { (r.i32(44), r.i32(48), r.i32(100), r.i32(104)) } else { (r.i32(44), r.i32(48), dest.2 as i32, dest.3 as i32) };
                rd.bitmap(r, r.u32(84) as usize, r.u32(92) as usize, src, dest, rop);
            }
        }
        _ => {}
    }
}

/// A Windows DIB (bitmap without file header) as PNG bytes.
pub fn dib_to_png(d: &[u8]) -> Option<Vec<u8>> {
    let hsize = u32::from_le_bytes(d.get(0..4)?.try_into().ok()?) as usize;
    let bpp = u16::from_le_bytes(d.get(14..16)?.try_into().ok()?) as usize;
    let used = u32::from_le_bytes(d.get(32..36)?.try_into().ok()?) as usize;
    let pal = if bpp <= 8 { if used > 0 { used.min(1 << bpp) } else { 1 << bpp } } else { 0 };
    let comp = u32::from_le_bytes(d.get(16..20)?.try_into().ok()?);
    let bits = hsize + pal * 4 + if comp == 3 && hsize == 40 { 12 } else { 0 };
    let pix = decode_dib(d, 0, bits)?;
    pix.encode_png().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(t: u32, body: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&t.to_le_bytes());
        v.extend_from_slice(&((8 + body.len()) as u32).to_le_bytes());
        v.extend_from_slice(body);
        v
    }
    fn i(v: &[i32]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    #[test]
    fn draws_a_red_polygon() {
        let mut h = vec![0u8; 100];
        h[0..4].copy_from_slice(&1u32.to_le_bytes());
        h[4..8].copy_from_slice(&100u32.to_le_bytes());
        h[8..24].copy_from_slice(&i(&[0, 0, 99, 99]));
        h[40..44].copy_from_slice(b" EMF");
        h[72..88].copy_from_slice(&i(&[1000, 1000, 260, 260]));
        let mut d = h;
        d.extend(rec(39, &i(&[1, 0, 0x0000ff, 0])));
        d.extend(rec(37, &i(&[1])));
        let mut poly = i(&[0, 0, 99, 99, 3]);
        for p in [(10i16, 10i16), (90, 10), (50, 90)] {
            poly.extend(p.0.to_le_bytes());
            poly.extend(p.1.to_le_bytes());
        }
        d.extend(rec(86, &poly));
        d.extend(rec(14, &i(&[0, 0, 0])));
        let img = render(&d, 100).unwrap();
        assert_eq!(img.get_pixel(50, 40).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(5, 95).0[3], 0, "outside stays transparent");
        // A panic inside the renderer (a damaged picture) is caught: that one picture is skipped, the program goes on.
        let _forced = crate::limits::force_reader_panics();
        assert!(render(&d, 100).is_none());
    }
}
