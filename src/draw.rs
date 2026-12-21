//! Everything visual, drawn with tiny-skia into premultiplied RGBA pixmaps.
//! A pet is flat shapes merged into one silhouette: one soft outline around the whole body,
//! flat fills, and markings clipped inside it.
use crate::cfg::*;
use crate::state::*;
use std::f32::consts::PI;
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, Transform};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pat { Solid, Tabby, Tux, Calico, Points }
pub const PATS: [Pat; 5] = [Pat::Solid, Pat::Tabby, Pat::Tux, Pat::Calico, Pat::Points];
pub const PAT_NAMES: [&str; 5] = ["Solid", "Tabby", "Tuxedo", "Patches", "Points"];
pub const CAT: usize = 0;
pub const DOG: usize = 1;
pub const FOX: usize = 2;
pub const BUNNY: usize = 3;
pub const FROG: usize = 4;
pub const HAMSTER: usize = 5;
pub const PANDA: usize = 6;
pub const PENGUIN: usize = 7;
pub const REDPANDA: usize = 8;
pub const FOLD: usize = 9;
pub const RAGDOLL: usize = 10;
pub const AXOLOTL: usize = 11;
pub const SIAMESE: usize = 12;
const FROG_COAT: Coat = Coat { base: 0x86C873, accent: 0x5A9E4B, extra: 0, belly: 0xE8F3CF, eye: 0xF2D14B, pat: Pat::Solid };
/// Animals that always wear their own colours.
const FIXED: [(usize, Coat); 9] = [
    (FROG, FROG_COAT),
    (HAMSTER, Coat { base: 0xE9B57E, accent: 0xC98B52, extra: 0, belly: 0xFFF6EA, eye: 0x2A2020, pat: Pat::Solid }),
    (PANDA, Coat { base: 0xFAF8F4, accent: 0x2E2C30, extra: 0, belly: NONE, eye: 0x4A3A30, pat: Pat::Solid }),
    (PENGUIN, Coat { base: 0x34405A, accent: 0xF2A03D, extra: 0, belly: 0xFBFBF8, eye: 0x2A2020, pat: Pat::Solid }),
    (REDPANDA, Coat { base: 0xC9622F, accent: 0x3B2520, extra: 0xFFF4E8, belly: 0x3B2520, eye: 0x3A2A22, pat: Pat::Solid }),
    (RAGDOLL, Coat { base: 0xF5EEE3, accent: 0x7A6152, extra: 0, belly: 0xFFFFFF, eye: 0x5DA9E9, pat: Pat::Points }),
    (AXOLOTL, Coat { base: 0xF6B3C6, accent: 0xE45C82, extra: 0, belly: 0xFCE0E8, eye: 0x2A2020, pat: Pat::Solid }),
    // blue Scottish fold: smoky blue-gray, big copper eyes
    (FOLD, Coat { base: 0x5B606A, accent: 0x4A4F58, extra: 0, belly: 0x868B94, eye: 0xE9791C, pat: Pat::Solid }),
    (SIAMESE, Coat { base: 0xF2E4CC, accent: 0x4A362C, extra: 0, belly: NONE, eye: 0x63B0F0, pat: Pat::Points }),
];
/// Cats of any breed share ears, whiskers and markings.
fn catlike(sp: usize) -> bool { matches!(sp, CAT | FOLD | RAGDOLL | SIAMESE) }
const INK: u32 = 0x2A2020;
const PINK: u32 = 0xF2A0AC;

/// Fixed-colour animals (frog, panda, siamese...) ignore the chosen coat.
pub fn coat_for(cfg: &Cfg, sp: usize, i: usize) -> Coat { FIXED.iter().find(|f| f.0 == sp).map_or_else(|| cfg.coat_at(i), |f| f.1) }
/// Whether this animal wears the chosen coat.
pub fn own_coat(sp: usize) -> bool { !FIXED.iter().any(|f| f.0 == sp) }

#[derive(Clone, Copy, PartialEq)]
pub enum Eyes { Open, Closed, Happy }
#[derive(Clone, Copy, PartialEq)]
pub enum Mouth { Smile, Frown, Open, Tongue }
pub struct Face {
    pub eyes: Eyes, pub look: (f32, f32), pub dil: f32, pub blush: u8, pub ear: (f32, f32), pub mouth: Mouth, pub lid: f32,
    pub wink: bool, pub shock: bool,
    /// grumpy brows
    pub brow: bool,
}
impl Face {
    pub fn calm() -> Face {
        Face { eyes: Eyes::Open, look: (0.0, 0.0), dil: 0.3, blush: 60, ear: (0.0, 0.0), mouth: Mouth::Smile, lid: 0.0, wink: false, shock: false, brow: false }
    }
}

// ---------- primitives ----------
fn pt(c: u32, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, a);
    p.anti_alias = true;
    p
}
fn fill_m(pm: &mut Pixmap, t: Transform, pb: PathBuilder, c: u32, a: u8, m: Option<&Mask>) {
    if let Some(p) = pb.finish() { pm.fill_path(&p, &pt(c, a), FillRule::Winding, t, m); }
}
pub fn fill(pm: &mut Pixmap, t: Transform, pb: PathBuilder, c: u32, a: u8) { fill_m(pm, t, pb, c, a, None); }
fn strk_m(pm: &mut Pixmap, t: Transform, pb: PathBuilder, w: f32, c: u32, a: u8, m: Option<&Mask>) {
    if let Some(p) = pb.finish() {
        let s = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        pm.stroke_path(&p, &pt(c, a), &s, t, m);
    }
}
pub fn strk(pm: &mut Pixmap, t: Transform, pb: PathBuilder, w: f32, c: u32, a: u8) { strk_m(pm, t, pb, w, c, a, None); }
/// Fill with a thin soft outline (props and small things).
fn shape(pm: &mut Pixmap, t: Transform, pb: PathBuilder, c: u32, ol: u32) {
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &pt(c, 255), FillRule::Winding, t, None);
        let s = Stroke { width: 1.8, line_join: LineJoin::Round, ..Default::default() };
        pm.stroke_path(&p, &pt(ol, 120), &s, t, None);
    }
}
pub fn oval(cx: f32, cy: f32, rx: f32, ry: f32) -> PathBuilder {
    let mut pb = PathBuilder::new();
    if let Some(r) = Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0) { pb.push_oval(r); }
    pb
}
pub fn rr(x: f32, y: f32, w: f32, h: f32, r: f32) -> PathBuilder {
    let r = r.min(w / 2.0).min(h / 2.0);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y); p.line_to(x + w - r, y); p.quad_to(x + w, y, x + w, y + r);
    p.line_to(x + w, y + h - r); p.quad_to(x + w, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h); p.quad_to(x, y + h, x, y + h - r);
    p.line_to(x, y + r); p.quad_to(x, y, x + r, y); p.close();
    p
}
pub fn poly(pts: &[(f32, f32)], close: bool) -> PathBuilder {
    let mut p = PathBuilder::new();
    p.move_to(pts[0].0, pts[0].1);
    for q in &pts[1..] { p.line_to(q.0, q.1); }
    if close { p.close(); }
    p
}
fn qd(a: (f32, f32), c: (f32, f32), b: (f32, f32)) -> PathBuilder {
    let mut p = PathBuilder::new();
    p.move_to(a.0, a.1);
    p.quad_to(c.0, c.1, b.0, b.1);
    p
}
pub fn heart(x: f32, y: f32, s: f32) -> PathBuilder {
    let mut p = PathBuilder::new();
    p.move_to(x, y + s * 0.9);
    p.cubic_to(x - s * 1.6, y - s * 0.1, x - s * 0.6, y - s * 1.2, x, y - s * 0.35);
    p.cubic_to(x + s * 0.6, y - s * 1.2, x + s * 1.6, y - s * 0.1, x, y + s * 0.9);
    p.close();
    p
}
/// Arc as a polyline, angles in degrees clockwise from 12 o'clock.
pub fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> PathBuilder {
    let steps = ((a1 - a0).abs() / 6.0).ceil().max(1.0) as i32;
    let pts: Vec<(f32, f32)> = (0..=steps).map(|i| {
        let a = (a0 + (a1 - a0) * i as f32 / steps as f32 - 90.0).to_radians();
        (cx + r * a.cos(), cy + r * a.sin())
    }).collect();
    poly(&pts, false)
}
fn flame(x: f32, y: f32, w: f32, h: f32) -> PathBuilder {
    let mut p = PathBuilder::new();
    p.move_to(x, y - h);
    p.cubic_to(x + w, y - h * 0.45, x + w * 0.9, y, x, y);
    p.cubic_to(x - w * 0.9, y, x - w, y - h * 0.45, x, y - h);
    p.close();
    p
}
pub fn mix(a: u32, b: u32, f: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        ((x + (y - x) * f) as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}
fn lum(c: u32) -> f32 { (0.3 * ((c >> 16) & 255) as f32 + 0.59 * ((c >> 8) & 255) as f32 + 0.11 * (c & 255) as f32) / 255.0 }
pub fn hue(h: f32) -> u32 {
    let f = |n: f32| {
        let k = (n + h / 60.0) % 6.0;
        let v = 1.0 - 0.72 * (k.min(4.0 - k)).clamp(0.0, 1.0);
        (v * 255.0) as u32
    };
    (f(5.0) << 16) | (f(3.0) << 8) | f(1.0)
}
fn lerp(a: (f32, f32), b: (f32, f32), f: f32) -> (f32, f32) { (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f) }
fn rot(t: Transform, deg: f32, x: f32, y: f32) -> Transform { t.pre_concat(Transform::from_rotate_at(deg, x, y)) }
fn outline(c: &Coat) -> u32 { mix(c.base, 0x24160F, 0.6) }
fn paw_color(c: &Coat) -> u32 { match c.pat { Pat::Points => c.accent, Pat::Tux => c.belly, _ => c.base } }
/// Leg and paw colours.
fn limbs(c: &Coat, sp: usize) -> (u32, u32) {
    match sp {
        PANDA | REDPANDA => (c.accent, c.accent),
        RAGDOLL => (c.base, 0xFFFFFF), // white mitts
        _ => (c.base, paw_color(c)),
    }
}
fn tail_color(c: &Coat) -> u32 { if c.pat == Pat::Points { c.accent } else { c.base } }
fn fade(ph: f32) -> u8 { ((ph * PI).sin() * 255.0) as u8 }

// ---------- silhouette ----------
struct Part { path: Path, t: Transform, color: u32 }
fn part(pb: PathBuilder, t: Transform, color: u32) -> Option<Part> { pb.finish().map(|path| Part { path, t, color }) }
fn line_part(pb: PathBuilder, w: f32, t: Transform, color: u32) -> Option<Part> {
    let s = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    pb.finish()?.stroke(&s, 4.0).map(|path| Part { path, t, color })
}
/// One soft outline around the union of all parts, then flat fills. Returns the silhouette as a mask for markings.
fn silhouette(pm: &mut Pixmap, parts: &[Part], ol: u32) -> Option<Mask> {
    let s = Stroke { width: 3.6, line_join: LineJoin::Round, ..Default::default() };
    for p in parts { pm.stroke_path(&p.path, &pt(ol, 105), &s, p.t, None); }
    let mut m = Mask::new(pm.width(), pm.height())?;
    for p in parts {
        pm.fill_path(&p.path, &pt(p.color, 255), FillRule::Winding, p.t, None);
        m.fill_path(&p.path, FillRule::Winding, true, p.t);
    }
    Some(m)
}

fn ear_t(t: Transform, side: f32, deg: f32) -> Transform { rot(t, deg * side, 125.0 + side * 40.0, 62.0) }
/// Soft ear: inner base, tip, outer base. Sides bow out a little and the tip is rounded.
fn ear(a: (f32, f32), tip: (f32, f32), b: (f32, f32)) -> PathBuilder {
    let c = ((a.0 + tip.0 + b.0) / 3.0, (a.1 + tip.1 + b.1) / 3.0);
    let bow = |p: (f32, f32), q: (f32, f32)| {
        let m = lerp(p, q, 0.5);
        (m.0 + (m.0 - c.0) * 0.18, m.1 + (m.1 - c.1) * 0.18)
    };
    let (p1, p2) = (lerp(a, tip, 0.72), lerp(b, tip, 0.72));
    let mut p = PathBuilder::new();
    p.move_to(a.0, a.1);
    let k = bow(a, p1);
    p.quad_to(k.0, k.1, p1.0, p1.1);
    p.quad_to(tip.0, tip.1, p2.0, p2.1);
    let k = bow(p2, b);
    p.quad_to(k.0, k.1, b.0, b.1);
    p.close();
    p
}
/// The inner ear: the same shape shrunk toward its middle and nudged down.
fn inner_ear(a: (f32, f32), tip: (f32, f32), b: (f32, f32), k: f32) -> PathBuilder {
    let c = ((a.0 + tip.0 + b.0) / 3.0, (a.1 + tip.1 + b.1) / 3.0 + 5.0);
    let s = |p: (f32, f32)| (c.0 + (p.0 - c.0) * k, c.1 + (p.1 - c.1) * k);
    ear(s(a), s(tip), s(b))
}
/// Ear corners (inner base, tip, outer base) for cats and foxes; `x` mirrors per side.
fn ear_pts(sp: usize, x: impl Fn(f32) -> f32) -> [(f32, f32); 3] {
    match sp {
        FOX => [(x(10.0), 58.0), (x(50.0), 8.0), (x(62.0), 86.0)],
        SIAMESE => [(x(11.0), 58.0), (x(49.0), 12.0), (x(60.0), 86.0)], // big ears
        REDPANDA => [(x(14.0), 60.0), (x(44.0), 22.0), (x(60.0), 80.0)],
        _ => [(x(12.0), 58.0), (x(45.0), 21.0), (x(59.0), 84.0)],
    }
}
/// Long ear with a rounded tip, narrow at the base (bunny).
fn lobe(cx: f32, by: f32, ty: f32, w: f32) -> PathBuilder {
    let mid = by - (by - ty) * 0.45;
    let mut p = PathBuilder::new();
    p.move_to(cx - w * 0.55, by);
    p.cubic_to(cx - w * 1.2, mid, cx - w * 0.95, ty, cx, ty);
    p.cubic_to(cx + w * 0.95, ty, cx + w * 1.2, mid, cx + w * 0.55, by);
    p.close();
    p
}
/// Floppy ear hanging from the top of the head, widest at the bottom (dog).
fn drop_ear(cx: f32, top: f32, bot: f32, w: f32) -> PathBuilder {
    let mid = top + (bot - top) * 0.4;
    let mut p = PathBuilder::new();
    p.move_to(cx - w * 0.45, top);
    p.cubic_to(cx - w * 1.25, mid, cx - w * 1.05, bot, cx, bot);
    p.cubic_to(cx + w * 1.05, bot, cx + w * 1.25, mid, cx + w * 0.45, top);
    p.close();
    p
}
/// Left-right symmetric head from its right half: top, two curves to the widest point, two to the chin.
fn mirrored(top: f32, a: (f32, f32), b: (f32, f32), side: (f32, f32), c: (f32, f32), d: (f32, f32), bottom: f32) -> PathBuilder {
    let mut p = PathBuilder::new();
    p.move_to(125.0, top);
    p.cubic_to(125.0 + a.0, a.1, 125.0 + b.0, b.1, 125.0 + side.0, side.1);
    p.cubic_to(125.0 + c.0, c.1, 125.0 + d.0, d.1, 125.0, bottom);
    p.cubic_to(125.0 - d.0, d.1, 125.0 - c.0, c.1, 125.0 - side.0, side.1);
    p.cubic_to(125.0 - b.0, b.1, 125.0 - a.0, a.1, 125.0, top);
    p.close();
    p
}
fn head_path(sp: usize) -> PathBuilder {
    let mut p = PathBuilder::new();
    match sp {
        FROG => return mirrored(64.0, (45.0, 64.0), (67.0, 82.0), (67.0, 102.0), (67.0, 126.0), (37.0, 138.0), 138.0),
        AXOLOTL => return mirrored(58.0, (48.0, 58.0), (72.0, 78.0), (72.0, 100.0), (72.0, 128.0), (40.0, 140.0), 140.0),
        HAMSTER => return mirrored(50.0, (38.0, 50.0), (64.0, 70.0), (66.0, 100.0), (68.0, 128.0), (38.0, 142.0), 142.0),
        PENGUIN => return mirrored(44.0, (40.0, 44.0), (58.0, 66.0), (58.0, 96.0), (58.0, 124.0), (34.0, 138.0), 138.0),
        FOLD => return mirrored(46.0, (44.0, 46.0), (64.0, 66.0), (64.0, 96.0), (64.0, 126.0), (38.0, 139.0), 139.0),
        _ => {}
    }
    {
        // soft rounded head, widest at the cheeks
        p.move_to(125.0, 46.0);
        p.cubic_to(163.0, 46.0, 185.0, 67.0, 186.0, 95.0);
        p.cubic_to(187.0, 113.0, 179.0, 125.0, 166.0, 130.0);
        p.cubic_to(153.0, 135.0, 139.0, 137.0, 125.0, 137.0);
        p.cubic_to(111.0, 137.0, 97.0, 135.0, 84.0, 130.0);
        p.cubic_to(71.0, 125.0, 63.0, 113.0, 64.0, 95.0);
        p.cubic_to(65.0, 67.0, 87.0, 46.0, 125.0, 46.0);
    }
    p.close();
    p
}
/// Ears and head as silhouette parts (head coordinates: centre 125, 92).
fn head_parts(t: Transform, c: &Coat, sp: usize, f: &Face) -> Vec<Part> {
    let earc = if c.pat == Pat::Points { c.accent } else { c.base };
    let mut v = vec![];
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let et = ear_t(t, s, [f.ear.0, f.ear.1][i]);
        let x = |d: f32| 125.0 + s * d;
        match sp {
            CAT | FOX | RAGDOLL | SIAMESE | REDPANDA => {
                let [a, tp, b] = ear_pts(sp, x);
                v.extend(part(ear(a, tp, b), et, if sp == REDPANDA { c.base } else { earc }));
            }
            FOLD => v.extend(part(oval(x(36.0), 52.0, 19.0, 12.0), rot(et, s * 22.0, x(36.0), 52.0), earc)), // low, close to the head
            BUNNY => v.extend(part(lobe(x(22.0), 70.0, 4.0, 13.0), rot(et, s * 10.0, x(22.0), 62.0), earc)),
            HAMSTER => v.extend(part(oval(x(46.0), 56.0, 14.0, 13.0), et, c.base)),
            PANDA => v.extend(part(oval(x(47.0), 56.0, 17.0, 16.0), et, c.accent)),
            AXOLOTL => {
                // three gill stalks a side, swaying with the ears
                for (a, b) in [((60.0, 86.0), (94.0, 56.0)), ((68.0, 100.0), (104.0, 92.0)), ((64.0, 114.0), (98.0, 128.0))] {
                    v.extend(line_part(qd((x(a.0), a.1), (x((a.0 + b.0) / 2.0 + 4.0), (a.1 + b.1) / 2.0 - 6.0), (x(b.0), b.1)), 9.0, et, c.accent));
                    v.extend(part(oval(x(b.0), b.1, 7.0, 7.0), et, c.accent));
                }
            }
            FROG => v.extend(part(oval(x(22.0), 68.0, 21.0, 19.0), t, c.base)),
            _ => {}
        }
    }
    v.extend(part(head_path(sp), t, c.base));
    if matches!(sp, FOX | RAGDOLL | REDPANDA) {
        for s in [-1.0f32, 1.0] {
            let x = |d: f32| 125.0 + s * d;
            v.extend(part(poly(&[(x(58.0), 100.0), (x(72.0), 128.0), (x(48.0), 124.0)], true), t, c.base)); // cheek tufts
            if sp == RAGDOLL { v.extend(part(poly(&[(x(50.0), 116.0), (x(64.0), 140.0), (x(36.0), 134.0)], true), t, c.base)); }
        }
    }
    if sp == DOG {
        let ec = if c.pat == Pat::Solid { mix(c.base, 0x000000, 0.22) } else { c.accent };
        for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            let r = [f.ear.0, f.ear.1][i];
            v.extend(part(drop_ear(125.0 + s * 56.0, 56.0, 122.0, 16.0), rot(t, s * (14.0 + r * 0.5), 125.0 + s * 50.0, 60.0), ec));
        }
    }
    v
}

/// Markings, eyes, nose, mouth, whiskers and hats, drawn over the head silhouette.
fn draw_face(pm: &mut Pixmap, t: Transform, c: &Coat, sp: usize, f: &Face, outfit: u32, m: Option<&Mask>) {
    let ink = if lum(c.base) < 0.35 && sp != PENGUIN { 0xEDE6DC } else { INK };
    // inner ears
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let et = ear_t(t, s, [f.ear.0, f.ear.1][i]);
        let x = |d: f32| 125.0 + s * d;
        match sp {
            CAT | RAGDOLL | SIAMESE => {
                let [a, tp, b] = ear_pts(sp, x);
                fill(pm, et, inner_ear(a, tp, b, 0.56), PINK, 190);
            }
            REDPANDA => {
                let [a, tp, b] = ear_pts(sp, x);
                fill(pm, et, inner_ear(a, tp, b, 0.7), c.extra, 255);
                fill(pm, et, inner_ear(a, tp, b, 0.42), c.accent, 255);
            }
            FOLD => {
                // the folded flap: tip pointing forward and down, toward the eye
                let ft = rot(et, s * 22.0, x(36.0), 52.0);
                let flap = || poly(&[(x(20.0), 48.0), (x(52.0), 48.0), (x(38.0), 64.0)], true);
                fill(pm, ft, flap(), mix(c.base, c.accent, 0.5), 255);
                strk(pm, ft, flap(), 3.0, mix(c.base, c.accent, 0.5), 255); // rounds the corners
                strk(pm, ft, qd((x(18.0), 47.0), (x(36.0), 44.0), (x(54.0), 47.0)), 2.0, outline(c), 120);
            }
            HAMSTER => fill(pm, et, oval(x(46.0), 57.0, 8.0, 7.5), PINK, 200),
            FOX => {
                let [a, tp, b] = ear_pts(sp, x);
                fill(pm, et, inner_ear(a, tp, b, 0.56), 0xFFF3E6, 255);
                fill_m(pm, et, oval(tp.0, tp.1 + 2.0, 11.0, 11.0), INK, 255, m); // dark tips
            }
            BUNNY => fill(pm, rot(et, s * 10.0, x(22.0), 62.0), lobe(x(22.0), 62.0, 14.0, 6.5), PINK, 200),
            _ => {}
        }
    }
    // markings, clipped to the silhouette
    let patterned = catlike(sp) || matches!(sp, DOG | BUNNY);
    if patterned {
        match c.pat {
            Pat::Tabby => {
                for (a, b, w) in [((125.0, 47.0), (125.0, 64.0), 5.0), ((110.0, 50.0), (113.0, 62.0), 4.0), ((140.0, 50.0), (137.0, 62.0), 4.0)] {
                    strk_m(pm, t, poly(&[a, b], false), w, c.accent, 255, m);
                }
                for s in [-1.0f32, 1.0] {
                    for dy in [0.0, 9.0] {
                        strk_m(pm, t, poly(&[(125.0 + s * 66.0, 98.0 + dy), (125.0 + s * 50.0, 101.0 + dy)], false), 4.0, c.accent, 255, m);
                    }
                }
            }
            Pat::Calico => {
                fill_m(pm, t, oval(86.0, 60.0, 38.0, 30.0), c.accent, 255, m);
                fill_m(pm, t, oval(172.0, 86.0, 22.0, 22.0), c.extra, 255, m);
            }
            Pat::Points => {
                fill_m(pm, t, oval(125.0, 110.0, 40.0, 32.0), c.accent, 90, m);
                fill_m(pm, t, oval(125.0, 112.0, 30.0, 23.0), c.accent, 230, m);
            }
            Pat::Tux => {
                fill_m(pm, t, poly(&[(125.0, 76.0), (110.0, 112.0), (140.0, 112.0)], true), c.belly, 255, m);
                fill_m(pm, t, oval(125.0, 122.0, 30.0, 17.0), c.belly, 255, m);
            }
            Pat::Solid => {}
        }
        if c.belly != NONE && matches!(c.pat, Pat::Tabby | Pat::Solid) { fill_m(pm, t, oval(125.0, 121.0, 22.0, 14.0), c.belly, 255, m); }
    }
    if sp == FOX {
        for x in [97.0, 153.0] { fill_m(pm, t, oval(x, 122.0, 30.0, 16.0), 0xFFF6EE, 255, m); }
        fill_m(pm, t, oval(125.0, 124.0, 16.0, 12.0), 0xFFF6EE, 255, m);
    }
    if sp == FROG { fill_m(pm, t, oval(125.0, 124.0, 40.0, 16.0), c.belly, 255, m); }
    match sp {
        PANDA => for s in [-1.0f32, 1.0] {
            fill_m(pm, rot(t, -s * 28.0, 125.0 + s * 22.0, 99.0), oval(125.0 + s * 22.0, 99.0, 14.0, 18.0), c.accent, 255, m);
        },
        PENGUIN => {
            for x in [106.0, 144.0] { fill_m(pm, t, oval(x, 98.0, 25.0, 30.0), c.belly, 255, m); }
            fill_m(pm, t, oval(125.0, 120.0, 34.0, 18.0), c.belly, 255, m);
        }
        REDPANDA => {
            fill_m(pm, t, oval(125.0, 120.0, 24.0, 17.0), c.extra, 255, m);
            for s in [-1.0f32, 1.0] {
                let x = |d: f32| 125.0 + s * d;
                fill_m(pm, t, oval(x(46.0), 112.0, 14.0, 12.0), c.extra, 255, m);
                fill_m(pm, t, oval(x(24.0), 78.0, 7.0, 5.0), c.extra, 255, m);
                strk_m(pm, t, qd((x(23.0), 106.0), (x(27.0), 118.0), (x(22.0), 132.0)), 5.0, mix(c.base, c.accent, 0.6), 255, m);
            }
        }
        HAMSTER => {
            for s in [-1.0f32, 1.0] { fill_m(pm, t, oval(125.0 + s * 40.0, 118.0, 17.0, 15.0), c.belly, 255, m); }
            fill_m(pm, t, oval(125.0, 121.0, 22.0, 16.0), c.belly, 255, m);
        }
        _ => {}
    }

    // eyes
    let ey = match sp { FROG => 68.0, AXOLOTL => 100.0, PENGUIN => 94.0, _ => 96.0 };
    let er = match sp { HAMSTER | PENGUIN | AXOLOTL => 0.72, FOLD => 1.15, _ => 1.0 }; // beady eyes, big owl eyes
    let exs = [103.0f32, 147.0];
    let lidc = if c.pat == Pat::Points && sp != FROG { mix(c.base, c.accent, 0.8) } else { c.base };
    for (i, ex) in exs.into_iter().enumerate() {
        let kind = if f.wink && i == 1 { Eyes::Happy } else { f.eyes };
        match kind {
            Eyes::Open => {
                fill(pm, t, oval(ex, ey, 8.6 * er, 9.6 * er), c.eye, 255);
                strk(pm, t, oval(ex, ey, 8.6 * er, 9.6 * er), 1.4, mix(c.eye, INK, 0.55), 170);
                let (pw, ph) = if f.shock { (2.0, 3.2) } else { (2.2 + f.dil * 3.4, 6.8) };
                fill(pm, t, oval(ex + f.look.0 * er, ey + f.look.1 * er, pw * er, ph * er), 0x1A1618, 255);
                fill(pm, t, oval(ex + f.look.0 - 2.6, ey - 3.6 + f.look.1, 2.3, 2.5), 0xFFFFFF, 240);
                fill(pm, t, oval(ex + f.look.0 + 2.4, ey + 2.8 + f.look.1, 1.1, 1.1), 0xFFFFFF, 190);
                if f.lid > 0.0 {
                    let edge = ey - 9.6 + 19.2 * f.lid;
                    fill(pm, t, oval(ex, edge - 11.0, 11.0, 11.0), lidc, 255);
                    strk(pm, t, qd((ex - 8.4, edge), (ex, edge + 1.5), (ex + 8.4, edge)), 1.8, ink, 200);
                }
            }
            Eyes::Closed => strk(pm, t, qd((ex - 8.0, ey), (ex, ey + 5.5), (ex + 8.0, ey)), 2.2, ink, 255),
            Eyes::Happy => strk(pm, t, qd((ex - 8.0, ey + 3.5), (ex, ey - 5.5), (ex + 8.0, ey + 3.5)), 2.4, ink, 255),
        }
        if f.brow {
            let s = if ex < 125.0 { 1.0 } else { -1.0 };
            strk(pm, t, poly(&[(ex - s * 9.0, ey - 16.0), (ex + s * 7.0, ey - 11.0)], false), 2.6, ink, 230);
        }
    }
    // nose and mouth
    let nose = |pm: &mut Pixmap, col: u32| {
        fill(pm, t, poly(&[(120.5, 106.0), (129.5, 106.0), (125.0, 111.0)], true), col, 255);
        strk(pm, t, poly(&[(120.5, 106.0), (129.5, 106.0), (125.0, 111.0)], true), 2.0, col, 255); // rounds the corners
    };
    match sp {
        CAT | BUNNY | RAGDOLL | HAMSTER => nose(pm, 0xE88595),
        FOLD => nose(pm, 0x33363C),
        SIAMESE => nose(pm, 0x6A4A44),
        FOX | REDPANDA => nose(pm, INK),
        PENGUIN => {
            let beak = [(114.0, 108.0), (136.0, 108.0), (125.0, 121.0)];
            fill(pm, t, poly(&beak, true), c.accent, 255);
            strk(pm, t, poly(&beak, true), 3.0, c.accent, 255);
            strk(pm, t, poly(&[(117.0, 111.0), (133.0, 111.0)], false), 1.2, mix(c.accent, INK, 0.4), 200);
        }
        DOG | PANDA => {
            fill(pm, t, oval(125.0, 107.0, 7.5, 5.5), INK, 255);
            fill(pm, t, oval(123.0, 105.5, 2.2, 1.4), 0xFFFFFF, 150);
        }
        _ => {}
    }
    if sp == PENGUIN {
        if f.mouth == Mouth::Open { fill(pm, t, oval(125.0, 125.0, 5.0, 4.0), 0x5A2A2A, 255); }
    } else if matches!(sp, FROG | AXOLOTL) {
        match f.mouth {
            Mouth::Open => fill(pm, t, oval(125.0, 118.0, 10.0, 7.0), 0x5A2A2A, 255),
            Mouth::Frown => strk(pm, t, qd((106.0, 122.0), (125.0, 110.0), (144.0, 122.0)), 2.0, INK, 230),
            _ => strk(pm, t, qd((100.0, 112.0), (125.0, 126.0), (150.0, 112.0)), 2.0, INK, 230),
        }
    } else {
        match f.mouth {
            Mouth::Open => {
                fill(pm, t, oval(125.0, 118.5, 5.5, 6.5), 0x5A2A2A, 255);
                fill(pm, t, oval(125.0, 122.0, 3.5, 2.5), 0xF48FA0, 255);
            }
            Mouth::Frown => strk(pm, t, qd((118.0, 119.0), (125.0, 112.0), (132.0, 119.0)), 1.6, ink, 230),
            mo => {
                strk(pm, t, qd((125.0, 111.0), (122.5, 116.5), (117.5, 114.0)), 1.6, ink, 220);
                strk(pm, t, qd((125.0, 111.0), (127.5, 116.5), (132.5, 114.0)), 1.6, ink, 220);
                if mo == Mouth::Tongue { fill(pm, t, oval(128.0, 119.0, 4.0, 5.0), 0xF4778A, 255); }
            }
        }
        if sp == BUNNY && f.mouth != Mouth::Open {
            fill(pm, t, rr(122.0, 113.0, 6.0, 5.5, 1.5), 0xFFFFFF, 255);
        }
    }
    if catlike(sp) || matches!(sp, FOX | BUNNY | HAMSTER | REDPANDA) {
        let (wc, wa) = if sp == FOLD { (0xF2F2F2, 190) } else { (ink, 110) }; // pale whiskers show on dark fur
        for s in [-1.0f32, 1.0] {
            let x = |v: f32| 125.0 + s * v;
            strk(pm, t, poly(&[(x(30.0), 110.0), (x(62.0), 105.0)], false), 1.0, wc, wa);
            strk(pm, t, poly(&[(x(30.0), 114.0), (x(63.0), 116.0)], false), 1.0, wc, wa);
        }
    }
    let (bx, by) = match sp { FROG => (44.0, 104.0), AXOLOTL => (46.0, 116.0), _ => (35.0, 116.0) };
    for s in [-1.0f32, 1.0] { fill(pm, t, oval(125.0 + s * bx, by, 7.5, 4.2), 0xF48FA0, f.blush); }
    draw_hats(pm, t, outfit, exs, ey);
}

/// Head on its own (icons, walker, friend): silhouette + face.
pub fn draw_head(pm: &mut Pixmap, t: Transform, c: &Coat, sp: usize, f: &Face, outfit: u32) {
    let parts = head_parts(t, c, sp, f);
    let m = silhouette(pm, &parts, outline(c));
    draw_face(pm, t, c, sp, f, outfit, m.as_ref());
}

fn draw_hats(pm: &mut Pixmap, t: Transform, o: u32, exs: [f32; 2], ey: f32) {
    if o & SUNGLASSES != 0 {
        for ex in exs { fill(pm, t, rr(ex - 12.0, ey - 8.0, 24.0, 16.0, 7.0), 0x1F1F24, 240); }
        strk(pm, t, poly(&[(exs[0] + 12.0, ey - 3.0), (exs[1] - 12.0, ey - 3.0)], false), 2.6, 0x1F1F24, 255);
        for ex in exs { strk(pm, t, poly(&[(ex - 7.0, ey - 4.0), (ex - 3.0, ey - 6.0)], false), 1.6, 0xFFFFFF, 150); }
    } else if o & GLASSES != 0 {
        for ex in exs { strk(pm, t, oval(ex, ey, 13.0, 12.0), 2.4, 0x1F1F24, 255); }
        strk(pm, t, qd((exs[0] + 13.0, ey - 1.0), (125.0, ey - 5.0), (exs[1] - 13.0, ey - 1.0)), 2.2, 0x1F1F24, 255);
    }
    if o & HEADPHONES != 0 {
        strk(pm, t, qd((66.0, 96.0), (125.0, 14.0), (184.0, 96.0)), 7.0, 0x2D3142, 255);
        for x in [56.0, 176.0] {
            shape(pm, t, rr(x, 80.0, 18.0, 34.0, 8.0), 0x2D3142, 0x15171F);
            strk(pm, t, poly(&[(x + 9.0, 86.0), (x + 9.0, 108.0)], false), 3.0, 0xFF6B6B, 255);
        }
    }
    if o & BOW != 0 {
        fill(pm, t, poly(&[(84.0, 52.0), (68.0, 42.0), (68.0, 62.0)], true), 0xFF5C8D, 255);
        fill(pm, t, poly(&[(84.0, 52.0), (100.0, 42.0), (100.0, 62.0)], true), 0xFF5C8D, 255);
        fill(pm, t, oval(84.0, 52.0, 4.0, 4.0), 0xD93A6B, 255);
    }
    if o & CROWN != 0 {
        shape(pm, t, poly(&[(97.0, 54.0), (97.0, 30.0), (110.0, 42.0), (125.0, 22.0), (140.0, 42.0), (153.0, 30.0), (153.0, 54.0)], true), 0xF5C542, 0xB8860B);
        fill(pm, t, oval(125.0, 45.0, 3.5, 3.5), 0xE23D5B, 255);
        for x in [108.0, 142.0] { fill(pm, t, oval(x, 47.0, 2.5, 2.5), 0x3FA7F5, 255); }
    }
    if o & RAINHAT != 0 {
        shape(pm, t, oval(125.0, 54.0, 68.0, 12.0), 0xF5C518, 0xB38B00);
        shape(pm, t, rr(88.0, 22.0, 74.0, 36.0, 18.0), 0xF5C518, 0xB38B00);
        strk(pm, t, poly(&[(90.0, 46.0), (160.0, 46.0)], false), 2.0, 0xD9A900, 200);
    }
    if o & BEANIE != 0 {
        shape(pm, t, rr(80.0, 22.0, 90.0, 40.0, 22.0), 0x4F7CAC, 0x2E4D70);
        shape(pm, t, rr(78.0, 48.0, 94.0, 14.0, 6.0), 0x3E6590, 0x2E4D70);
        shape(pm, t, oval(125.0, 18.0, 9.0, 9.0), 0xF7F4EF, 0xB9B2A8);
    }
    if o & SANTA != 0 {
        shape(pm, t, poly(&[(84.0, 56.0), (112.0, 20.0), (150.0, 12.0), (196.0, 40.0), (166.0, 56.0)], true), 0xD7263D, 0x8A1424);
        shape(pm, t, rr(78.0, 49.0, 96.0, 14.0, 7.0), 0xF7F4EF, 0xB9B2A8);
        shape(pm, t, oval(196.0, 41.0, 8.0, 8.0), 0xF7F4EF, 0xB9B2A8);
    }
    if o & WITCH != 0 {
        shape(pm, t, oval(125.0, 52.0, 56.0, 9.0), 0x2A2238, 0x120E18);
        shape(pm, t, poly(&[(98.0, 50.0), (134.0, -2.0), (152.0, 50.0)], true), 0x2A2238, 0x120E18);
        fill(pm, t, rr(99.0, 40.0, 52.0, 7.0, 2.0), 0x8E5BD9, 255);
    }
    if o & PARTY != 0 {
        shape(pm, t, poly(&[(104.0, 54.0), (125.0, 8.0), (146.0, 54.0)], true), 0x4CC3FF, 0x1F7FB0);
        for (a, b) in [((112.0, 38.0), (134.0, 46.0)), ((117.0, 26.0), (131.0, 31.0))] { strk(pm, t, poly(&[a, b], false), 3.0, 0xFF6FB5, 255); }
        fill(pm, t, oval(125.0, 8.0, 6.0, 6.0), 0xFFD93D, 255);
    }
}

fn tail_part(t: Transform, c: &Coat, sp: usize, sw: f32) -> Option<Part> {
    let tc = tail_color(c);
    match sp {
        CAT | FOLD | SIAMESE | RAGDOLL => line_part(qd((160.0, 186.0), (222.0 + sw, 176.0), (206.0 + sw * 1.6, 118.0)), if sp == RAGDOLL { 21.0 } else { 13.0 }, t, tc),
        DOG => line_part(qd((160.0, 184.0), (200.0 + sw * 2.0, 178.0), (200.0 + sw * 2.6, 136.0)), 12.0, t, tc),
        FOX | REDPANDA => {
            let (p0, c1, p1) = fox_tail(sw);
            line_part(qd(p0, c1, p1), if sp == FOX { 24.0 } else { 21.0 }, t, tc)
        }
        BUNNY => part(oval(178.0, 186.0, 13.0, 12.0), t, 0xFAF7F2),
        PANDA => part(oval(176.0, 192.0, 10.0, 9.0), t, c.base),
        AXOLOTL => line_part(qd((160.0, 192.0), (214.0 + sw, 198.0), (228.0 + sw * 1.4, 160.0)), 15.0, t, c.base),
        _ => None,
    }
}
/// The bushy tail curve (fox, red panda): start, control, tip.
fn fox_tail(sw: f32) -> ((f32, f32), (f32, f32), (f32, f32)) { ((156.0, 188.0), (228.0 + sw, 176.0), (212.0 + sw * 1.6, 110.0)) }
fn body_path(sp: usize) -> PathBuilder {
    let (top, side) = match sp { FROG | AXOLOTL => (22.0, 66.0), HAMSTER => (24.0, 66.0), PENGUIN => (24.0, 62.0), _ => (27.0, 59.0) };
    let mut p = PathBuilder::new();
    p.move_to(125.0 - top, 118.0);
    p.cubic_to(125.0 - side + 6.0, 134.0, 125.0 - side, 160.0, 125.0 - side, 204.0);
    p.line_to(125.0 + side, 204.0);
    p.cubic_to(125.0 + side, 160.0, 125.0 + side - 6.0, 134.0, 125.0 + top, 118.0);
    p.close();
    p
}
/// Body markings, clipped to the silhouette.
fn body_marks(pm: &mut Pixmap, t: Transform, c: &Coat, sp: usize, m: Option<&Mask>) {
    if sp == PANDA { fill_m(pm, t, oval(125.0, 150.0, 70.0, 12.0), c.accent, 255, m); } // shoulder band, below the chin
    if catlike(sp) || matches!(sp, DOG | BUNNY) {
        match c.pat {
            Pat::Tabby => for s in [-1.0f32, 1.0] {
                for dy in [0.0, 16.0, 32.0] {
                    strk_m(pm, t, poly(&[(125.0 + s * 62.0, 146.0 + dy), (125.0 + s * 44.0, 152.0 + dy)], false), 5.0, c.accent, 255, m);
                }
            },
            Pat::Calico => {
                fill_m(pm, t, oval(160.0, 150.0, 26.0, 22.0), c.accent, 255, m);
                fill_m(pm, t, oval(86.0, 178.0, 24.0, 20.0), c.extra, 255, m);
            }
            _ => {}
        }
    }
    let belly = match sp { FOX => 0xFFF6EE, FROG => c.belly, _ => c.belly };
    let (bw, bh) = if matches!(sp, PENGUIN | HAMSTER) { (40.0, 46.0) } else { (30.0, 40.0) };
    if belly != NONE { fill_m(pm, t, oval(125.0, 172.0, bw, bh), belly, 255, m); }
    if sp == FOX {
        // white tail tip
        fill_m(pm, t, oval(212.0, 108.0, 16.0, 18.0), 0xFFF6EE, 255, m);
    }
}

fn draw_sign(pm: &mut Pixmap, t: Transform) {
    shape(pm, t, rr(78.0, 112.0, 94.0, 56.0, 8.0), 0xD9A066, 0x8A5A2B);
    fill(pm, t, rr(83.0, 117.0, 84.0, 46.0, 5.0), 0xF6E7CF, 255);
    shape(pm, t, rr(100.0, 130.0, 24.0, 24.0, 4.0), 0xFFFFFF, 0x8A5A2B);
    strk(pm, t, oval(127.0, 141.0, 5.0, 6.0), 3.0, 0x8A5A2B, 255);
    fill(pm, t, rr(103.0, 134.0, 18.0, 4.0, 2.0), 0x8A5A2B, 200);
    for x in [106.0, 116.0] { strk(pm, t, qd((x, 126.0), (x - 4.0, 121.0), (x + 1.0, 116.0)), 2.0, 0x8A5A2B, 150); }
    shape(pm, t, oval(150.0, 140.0, 11.0, 11.0), 0xFFFFFF, 0x8A5A2B);
    strk(pm, t, poly(&[(150.0, 140.0), (150.0, 133.0)], false), 2.0, INK, 255);
    strk(pm, t, poly(&[(150.0, 140.0), (155.0, 142.0)], false), 2.0, INK, 255);
}

fn zs(pm: &mut Pixmap, t: Transform, n: f32, x0: f32, y0: f32) {
    for i in 0..3 {
        let ph = (n * 0.45 + i as f32 / 3.0).fract();
        let (x, y, z) = (x0 + ph * 30.0, y0 - ph * 50.0, 5.0 + ph * 7.0);
        strk(pm, t, poly(&[(x, y), (x + z, y), (x, y + z), (x + z, y + z)], false), 2.2, 0x4E5F86, fade(ph));
    }
}

fn mug(pm: &mut Pixmap, t: Transform, x: f32, y: f32, steam: f32) {
    strk(pm, t, oval(x + 7.0, y, 4.0, 4.5), 2.6, 0xD8CFC4, 255);
    shape(pm, t, rr(x - 7.0, y - 7.0, 14.0, 15.0, 3.5), 0xF4EFE8, 0x9C8F80);
    fill(pm, t, oval(x, y - 6.0, 6.0, 1.8), 0x6B4226, 255);
    fill(pm, t, rr(x - 7.0, y - 1.0, 14.0, 3.0, 1.0), 0xF28C38, 220);
    if steam > 0.0 {
        for dx in [-2.5, 2.5] {
            strk(pm, t, qd((x + dx, y - 10.0), (x + dx - 3.0, y - 15.0), (x + dx + 1.0, y - 20.0)), 1.6, 0xB8B0A8, (steam * 150.0) as u8);
        }
    }
}

fn treat(pm: &mut Pixmap, t: Transform, kind: u8, x: f32, y: f32, s: f32) {
    let t = t.pre_translate(x, y).pre_scale(s, s);
    if kind == 0 {
        // fish
        shape(pm, t, oval(0.0, 0.0, 9.0, 5.0), 0x7FB8E6, 0x3C6E99);
        shape(pm, t, poly(&[(7.0, 0.0), (14.0, -5.0), (14.0, 5.0)], true), 0x7FB8E6, 0x3C6E99);
        fill(pm, t, oval(-5.0, -1.0, 1.2, 1.2), INK, 255);
    } else {
        // biscuit bone
        for (bx, by) in [(-8.0, -2.5), (-8.0, 2.5), (8.0, -2.5), (8.0, 2.5)] { fill(pm, t, oval(bx, by, 3.6, 3.6), 0xD9A066, 255); }
        fill(pm, t, rr(-8.0, -3.0, 16.0, 6.0, 2.0), 0xD9A066, 255);
    }
}

fn look_at(s: &St, origin: (i32, i32), ex: f32, ey: f32, sc: f32) -> ((f32, f32), f32) {
    if !s.cfg.follow { return ((0.0, 0.0), 0.3); }
    let (dx, dy) = (s.cur.0 as f32 - (origin.0 as f32 + ex * sc), s.cur.1 as f32 - (origin.1 as f32 + ey * sc));
    let d = (dx * dx + dy * dy).sqrt().max(1.0);
    let m = (d / (80.0 * sc)).min(1.0) * 3.4;
    ((dx / d * m, dy / d * m * 0.8), (1.0 - d / (260.0 * sc)).clamp(0.0, 1.0))
}

/// Keyboard plate and unlit keys, cached as one small pixmap per scale and theme.
pub fn kb_base(cfg: &Cfg, sc: f32) -> (Pixmap, i32, i32) {
    let pal = cfg.kb_pal();
    let x0 = ((KX - 7.0) * sc).floor() as i32;
    let y0 = ((KY - 7.0) * sc).floor() as i32;
    let w = ((15.0 * U + 14.0) * sc).ceil() as u32 + 2;
    let h = ((4.0 * RP + KH + 14.0) * sc).ceil() as u32 + 2;
    let mut pm = Pixmap::new(w, h).expect("kb pixmap");
    let t = Transform::from_translate(-x0 as f32, -y0 as f32).pre_scale(sc, sc);
    shape(&mut pm, t, rr(KX - 5.0, KY - 5.0, 15.0 * U + 10.0, 4.0 * RP + KH + 10.0, 7.0), pal[0], mix(pal[0], 0, 0.45));
    if cfg.kb_theme == THEME_WOOD {
        for y in [KY - 2.0, KY + 17.0, KY + 38.0] {
            strk(&mut pm, t, qd((KX - 3.0, y), (KX + 75.0, y + 4.0), (KX + 15.0 * U + 3.0, y - 1.0)), 1.4, mix(pal[0], 0, 0.35), 120);
        }
    }
    for k in layout() {
        let key = if cfg.kb_theme == THEME_RETRO && k.w > 1.1 * U && k.code != 0x39 { 0xC9BFA6 } else { pal[1] };
        fill(&mut pm, t, rr(k.x + 0.7, k.y + 0.7, k.w - 1.4, k.h - 1.4, 2.0), key, 255);
    }
    (pm, x0, y0)
}

/// What the pet's face does this frame.
fn face_now(s: &St, n: f32, sc: f32) -> (Face, f32, f32) {
    let mode = s.mode_at(n);
    let sp = s.cfg.species;
    let tr = s.trick_kind(n);
    let react = s.react_kind(n);
    let wake = n - s.wake_at;
    let yawn = wake < 1.3 || n - s.yawn_at < 1.4;
    let surprised = s.held_up || s.caps;
    let dizzy = n - s.shake_at < 0.9;
    let dance = s.dancing(n);
    let eating = s.treat.is_some_and(|(t0, _)| (2.0..3.0).contains(&(n - t0)));
    let purr = s.purring(n);
    let chin = n - s.chin_burst < 1.2;
    let grumpy = s.mood < -0.4 && !purr && !chin && s.pat.is_none();
    let blink = n >= s.blink_at && n < s.blink_at + 0.14;
    let eyes = if (mode == 2 && tr == 0) || s.pw || yawn || dizzy || react == FACEPALM || tr == GROOM {
        Eyes::Closed
    } else if surprised {
        Eyes::Open
    } else if s.pat.is_some() || dance || react == NOD || eating || purr || chin {
        Eyes::Happy
    } else if blink {
        Eyes::Closed
    } else {
        Eyes::Open
    };
    let (look, dil) = if tr == TAIL { ((3.4, 1.8), 0.7) }
        else if tr == KNOCK { ((3.0, 3.0), 0.8) }
        else if mode == 1 { ((0.0, 1.0), 0.2) }
        else if let Some(tx) = s.toy_focus(n) { ((((tx - 125.0) / 30.0).clamp(-3.4, 3.4), 3.0), 0.85) }
        else { look_at(s, s.win, 125.0, 96.0, sc) };
    let tw = n - s.twitch.0;
    let twr = if tw < 0.3 { (tw / 0.3 * PI).sin() * 16.0 } else { 0.0 };
    let wpm = s.wpm(n);
    let both = if surprised || n - s.alert < 1.5 { 10.0 } else if wpm > 60.0 { -7.0 } else if dance { (n * 7.5).sin() * 5.0 } else { 0.0 };
    let both = if grumpy { both - 12.0 } else { both };
    let ear = (both + if s.twitch.1 < 0.0 { twr } else { 0.0 }, both + if s.twitch.1 > 0.0 { twr } else { 0.0 });
    let mouth = if (yawn && (wake > 0.2 || n - s.yawn_at > 0.2)) || surprised || eating { Mouth::Open }
        else if s.frown(n) || grumpy { Mouth::Frown }
        else if chin { Mouth::Tongue }
        else if tr == GROOM || (sp == DOG && (s.pat.is_some() || dance || n < s.active_until)) { Mouth::Tongue }
        else { Mouth::Smile };
    let lid = if surprised { 0.0 } else if mode == 1 && tr == 0 { 0.6 } else if s.night() { 0.45 } else if wpm > 60.0 { 0.35 } else { 0.0 };
    let blush = if s.pat.is_some() || react == WINK || purr || chin { 150 } else if s.mood > 0.5 { 110 } else { 60 };
    // head motion: nod, pat tilt, shake after a throw, turn toward the tail
    let mut ang = 0.0;
    let mut hy = if mode == 2 { 5.0 } else { 0.0 };
    if let Some(p0) = s.pat { ang += 6.0 + ((n - p0) * 3.0).sin() * 3.0; }
    if react == NOD { hy += ((n - s.react.0) / 0.6 * 2.0 * PI).sin().abs() * 6.0; }
    if dizzy { ang += (n * 40.0).sin() * 9.0 * (1.0 - (n - s.shake_at) / 0.9); }
    if tr == TAIL { ang += 9.0; }
    if eating { hy += 6.0; }
    if purr { ang += (n * 52.0).sin() * 0.6; } // purring makes the head buzz a little
    if chin { ang -= 7.0; hy -= 3.0; }
    if let Some(tx) = s.toy_focus(n) { ang += ((tx - 125.0) / 125.0 * 7.0).clamp(-7.0, 7.0); }
    if dance { ang += (n * 3.75).sin() * 2.0; hy -= (n * 7.5).sin().abs() * 3.0 * s.music.min(0.5) * 2.0; }
    if n - s.alert < 1.5 { hy -= 4.0; }
    (Face { eyes, look, dil, blush, ear, mouth, lid, wink: react == WINK, shock: surprised, brow: grumpy }, ang, hy)
}

// ---------- the desk scene ----------
pub fn draw_desk(s: &St, pm: &mut Pixmap, sc: f32, kb: &(Pixmap, i32, i32)) {
    let n = s.now();
    let cfg = &s.cfg;
    let sp = cfg.species;
    let c = coat_for(cfg, sp, cfg.coat);
    let ol = outline(&c);
    let mode = s.mode_at(n);
    let out = cfg.outfit | s.season;
    let pal = cfg.kb_pal();
    let right = W + s.bud();
    pm.fill(if cfg.green { Color::from_rgba8(0, 255, 0, 255) } else { Color::TRANSPARENT });
    let t = Transform::from_scale(sc, sc);
    fill(pm, t, oval(right / 2.0, 241.0, right / 2.0 - 6.0, 7.0), 0x000000, 34);
    let home = s.roam == Roam::Desk;
    let wpm = s.wpm(n);
    let dance = s.dancing(n);
    let tr = s.trick_kind(n);
    let hidden_keys = cfg.privacy || s.pw;

    if home {
        let fl = n - s.flick;
        let flick = if fl < 0.6 { (fl * 20.0).sin() * 10.0 * (1.0 - fl / 0.6) } else { 0.0 };
        let chase = if tr == TAIL { (n * 14.0).sin() * 16.0 } else { 0.0 };
        let sw = s.tail.sin() * 8.0 + flick + chase;
        let breathe = if mode == 2 { (n * 2.0).sin() * 1.2 } else { 0.0 };
        let sway = if dance { (n * 3.75).sin() * 2.0 } else { 0.0 };
        let bt = t.pre_translate(sway, -breathe);
        let (face, ang, hy) = face_now(s, n, sc);
        let ht = rot(t, ang, 125.0, 135.0).pre_translate(sway, hy);
        let mut parts: Vec<Part> = vec![];
        parts.extend(tail_part(bt, &c, sp, sw));
        parts.extend(part(body_path(sp), bt, c.base));
        parts.extend(head_parts(ht, &c, sp, &face));
        let m = silhouette(pm, &parts, ol);
        body_marks(pm, bt, &c, sp, m.as_ref());
        if sp == FOX { fill_m(pm, bt, oval(212.0 + sw * 1.6, 112.0, 14.0, 16.0), 0xFFF6EE, 255, m.as_ref()); }
        if sp == REDPANDA {
            // rings across the tail: points and normals along its curve
            let (p0, c1, p1) = fox_tail(sw);
            for k in [0.42f32, 0.62, 0.82] {
                let q = |a: f32, c: f32, e: f32| (1.0 - k).powi(2) * a + 2.0 * k * (1.0 - k) * c + k * k * e;
                let d = |a: f32, c: f32, e: f32| 2.0 * (1.0 - k) * (c - a) + 2.0 * k * (e - c);
                let (x, y) = (q(p0.0, c1.0, p1.0), q(p0.1, c1.1, p1.1));
                let (tx, ty) = (d(p0.0, c1.0, p1.0), d(p0.1, c1.1, p1.1));
                let l = (tx * tx + ty * ty).sqrt().max(1.0);
                let (nx, ny) = (-ty / l * 14.0, tx / l * 14.0);
                strk_m(pm, bt, poly(&[(x - nx, y - ny), (x + nx, y + ny)], false), 6.0, mix(c.base, c.accent, 0.55), 255, m.as_ref());
            }
        }
        draw_face(pm, ht, &c, sp, &face, out, m.as_ref());
        if out & SCARF != 0 {
            strk(pm, bt, qd((84.0, 132.0), (125.0, 148.0), (166.0, 132.0)), 12.0, 0xD7263D, 255);
            shape(pm, bt, rr(140.0, 138.0, 14.0, 30.0, 4.0), 0xD7263D, 0x8A1424);
            for y in [156.0, 162.0] { strk(pm, bt, poly(&[(142.0, y), (152.0, y)], false), 2.0, 0xF7F4EF, 255); }
        }
        if out & BANDANA != 0 {
            shape(pm, bt, poly(&[(88.0, 132.0), (162.0, 132.0), (125.0, 166.0)], true), 0x3A6EA5, 0x23466B);
            for (x, y) in [(110.0, 139.0), (140.0, 139.0), (125.0, 152.0)] { fill(pm, bt, oval(x, y, 2.2, 2.2), 0xFFFFFF, 230); }
        }
        if s.brk_show { draw_sign(pm, t); }
    }

    // desk props on the right
    if let Some(p) = s.pen(n) {
        let pt_ = t.pre_translate(PEN.0 + p * 26.0, PEN.1 + p * p * 40.0).pre_rotate(-6.0 + p * 140.0);
        let a = ((1.0 - p) * 255.0) as u8;
        strk(pm, pt_, poly(&[(-14.0, 0.0), (11.0, 0.0)], false), 3.6, 0x3A6EA5, a);
        fill(pm, pt_, poly(&[(11.0, -1.8), (16.0, 0.0), (11.0, 1.8)], true), 0xE8D9B5, a);
        strk(pm, pt_, poly(&[(-14.0, 0.0), (-10.0, 0.0)], false), 3.6, 0x24466B, a);
    }
    if let Some((focus, left)) = s.pomo_left(n) {
        let (x, y) = TOMATO;
        fill(pm, t, oval(x, y + 9.0, 10.0, 2.5), 0x000000, 30);
        shape(pm, t, oval(x, y, 9.5, 8.5), 0xE4572E, 0x8E2A12);
        fill(pm, t, oval(x - 3.0, y - 3.0, 2.5, 1.6), 0xFFFFFF, 110);
        fill(pm, t, poly(&[(x - 5.0, y - 8.5), (x, y - 6.0), (x + 5.0, y - 8.5), (x, y - 10.5)], true), 0x4CAF50, 255);
        strk(pm, t, arc(x, y, 13.5, 0.0, 360.0), 2.2, 0x000000, 35);
        if left > 0.0 { strk(pm, t, arc(x, y, 13.5, 0.0, 360.0 * left), 2.4, if focus { 0xE4572E } else { 0x4CAF50 }, 255); }
    }
    if s.morning() && tr != SIP && home { mug(pm, t, MUG.0, MUG.1, 1.0); }

    // keyboard: cached plate and keys, then RGB wave and lit keys pressed in
    pm.draw_pixmap(kb.1, kb.2, kb.0.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    if cfg.kb_theme == THEME_RGB {
        for k in &s.keys {
            fill(pm, t, rr(k.x + 0.7, k.y + 0.7, k.w - 1.4, k.h - 1.4, 2.0), hue((k.x * 2.2 + n * 90.0) % 360.0), 235);
        }
    }
    if !hidden_keys {
        for k in s.keys.iter().filter(|k| s.held.contains(&k.code)) {
            fill(pm, t, rr(k.x - 1.0, k.y - 1.0, k.w + 2.0, k.h + 2.0, 3.0), pal[2], 80);
            fill(pm, t, rr(k.x + 0.7, k.y + 1.5, k.w - 1.4, k.h - 2.0, 2.0), pal[2], 255);
        }
    }
    if s.fire > 0.0 {
        let (x, y) = (KX + 15.0 * U + 1.0, KY - 3.0);
        let f = s.fire;
        let fl = (n * 13.0).sin() * 1.5;
        let a = (f * 255.0) as u8;
        fill(pm, t, flame(x, y, 5.0 + 4.0 * f, 10.0 + 12.0 * f + fl), 0xFF7A1A, a);
        fill(pm, t, flame(x, y, 3.0 + 2.5 * f, 6.0 + 7.0 * f - fl * 0.5), 0xFFD23F, a);
    }
    // mouse, turned 180° like the keyboard: buttons point at you, the pet's left button is on your right
    let (mx, my) = (MX + s.mdx, MY + s.mdy);
    let dark = mix(pal[3], 0x000000, 0.7);
    shape(pm, t, oval(mx, my, 13.0, 19.0), pal[3], dark);
    if s.mbtn[0] { fill(pm, t, rr(mx + 1.0, my + 4.0, 10.0, 12.0, 4.0), pal[2], 255); }
    if s.mbtn[1] { fill(pm, t, rr(mx - 11.0, my + 4.0, 10.0, 12.0, 4.0), pal[2], 255); }
    strk(pm, t, poly(&[(mx, my + 4.0), (mx, my + 19.0)], false), 1.2, dark, 200);
    fill(pm, t, rr(mx - 2.5, my + 6.0, 5.0, 9.0, 2.5), if s.mbtn[2] { pal[2] } else { dark }, 255);
    let wy = my + 14.0 - (s.wheel * 2.5).rem_euclid(7.0);
    strk(pm, t, poly(&[(mx - 1.5, wy), (mx + 1.5, wy)], false), 1.0, pal[3], 255);

    if home {
        // front legs: paws travel in an arc, press the key, bounce on release
        let (lc, pc) = limbs(&c, sp);
        for (i, (p, sh)) in [(s.lp, (96.0, 140.0)), (s.rp, (154.0, 140.0))].into_iter().enumerate() {
            let d = ((p.tx - p.x).powi(2) + (p.ty - p.y).powi(2)).sqrt();
            let arc_ = -d.min(40.0) * 0.3;
            let up = n - p.up;
            let bounce = if !p.down && up < 0.3 { -3.0 * (up / 0.3 * PI).sin() } else { 0.0 };
            let lift = if p.down { 1.5 } else { -3.0 };
            let hand = (p.x, p.y + lift + arc_ + bounce - 11.0); // toes on the key's top edge so its glow shows
            let leg = || poly(&[sh, (hand.0, hand.1 - 3.0)], false);
            strk(pm, t, leg(), 19.5, ol, 105);
            strk(pm, t, leg(), 16.0, lc, 255);
            fill(pm, t, oval(hand.0, hand.1, 9.6, 8.2), ol, 105);
            fill(pm, t, oval(hand.0, hand.1, 8.0, 6.8), pc, 255);
            let toes: &[f32] = if sp == PENGUIN { &[] } else { &[-3.5, 0.0, 3.5] };
            for dx in toes {
                strk(pm, t, poly(&[(hand.0 + dx, hand.1 + 3.2), (hand.0 + dx, hand.1 + 5.6)], false), 1.1, ol, 110);
            }
            if i == 1 && tr == SIP { mug(pm, t, hand.0 + 2.0, hand.1 - 8.0, 0.6); }
        }
        if let Some((t0, kind)) = s.treat {
            let p = n - t0;
            if p < 2.0 {
                treat(pm, t, kind, TREAT.0, TREAT.1 - (p * 4.0).sin().abs() * 3.0, 1.0);
            } else if p < 3.0 {
                treat(pm, t, kind, TREAT.0, TREAT.1, 1.0 - (p - 2.0));
            } else {
                let ph = (p - 3.0) / (TREAT_LEN - 3.0);
                fill(pm, t, heart(TREAT.0, 60.0 - ph * 20.0, 6.0), 0xFF5C8D, fade(ph));
            }
        }
        if mode == 2 { zs(pm, t, n, 206.0, 78.0); }
        if s.purring(n) {
            // purr: little waves beside the head
            for i in 0..3 {
                let ph = (n * 1.4 + i as f32 / 3.0).fract();
                let (x, y) = (186.0 + ph * 18.0, 112.0 - i as f32 * 12.0);
                strk(pm, t, poly(&[(x, y), (x + 3.0, y - 3.0), (x + 6.0, y), (x + 9.0, y - 3.0)], false), 1.8, 0xB07CC6, fade(ph));
            }
        }
        let cb = n - s.chin_burst;
        if cb < 1.2 {
            // chin rub: a ring of hearts
            for i in 0..7 {
                let a = (i as f32 / 7.0) * 2.0 * PI - PI / 2.0;
                let r = 26.0 + cb * 44.0;
                fill(pm, t, heart(125.0 + a.cos() * r, 96.0 + a.sin() * r * 0.8, 4.0 + cb * 3.0), 0xFF5C8D, fade(cb / 1.2));
            }
        }
        if s.hungry() && n % 10.0 < 3.0 && mode != 2 && s.treat.is_none() {
            // thought bubble: it wants a treat
            for (x, y, r) in [(176.0, 70.0, 3.0), (184.0, 58.0, 5.0)] { shape(pm, t, oval(x, y, r, r), 0xFFFFFF, 0xB8B0A8); }
            shape(pm, t, oval(206.0, 36.0, 22.0, 17.0), 0xFFFFFF, 0xB8B0A8);
            treat(pm, t, (sp == DOG) as u8, 205.0, 36.0, 1.1);
        }
        let ea = n - s.earned_at;
        if ea < 1.6 {
            // a treat earned for the bag rises from the keyboard
            treat(pm, t, 0, KX + 15.0 * U + 6.0, KY - 10.0 - ea / 1.6 * 30.0, 0.9);
        }
        if let Some(p0) = s.pat {
            for i in 0..2 {
                let ph = (n - p0 - i as f32 * 0.6) / 1.5; // each heart rises once, both done before PAT_LEN
                if !(0.0..1.0).contains(&ph) { continue; }
                let x = 125.0 + (i as f32 * 2.0 - 1.0) * 50.0 + (ph * 9.0).sin() * 3.0;
                fill(pm, t, heart(x, 44.0 - ph * 30.0, 6.0), 0xFF5C8D, fade(ph));
            }
        }
        if wpm > 100.0 {
            fill(pm, t, oval(178.0, 74.0, 4.0, 5.0), 0x7CC7FF, 230);
            fill(pm, t, poly(&[(174.2, 72.5), (178.0, 62.0), (181.8, 72.5)], true), 0x7CC7FF, 230);
        }
        if n - s.alert < 1.5 {
            fill(pm, t, rr(194.0, 26.0, 6.0, 18.0, 3.0), 0xFF5C5C, 255);
            fill(pm, t, oval(197.0, 50.0, 3.5, 3.5), 0xFF5C5C, 255);
        }
        if dance {
            for i in 0..2 {
                let ph = (n * 0.6 + i as f32 * 0.5).fract();
                let (x, y) = (192.0 + i as f32 * 18.0 + (ph * 6.0).sin() * 4.0, 70.0 - ph * 40.0);
                fill(pm, t, oval(x, y, 3.5, 2.8), 0x6C5CE7, fade(ph));
                strk(pm, t, poly(&[(x + 3.0, y), (x + 3.0, y - 11.0), (x + 7.0, y - 8.0)], false), 1.6, 0x6C5CE7, fade(ph));
            }
        }
    }
    if let Some(ty) = s.toy { draw_toy(pm, t, &ty, n); }
    if cfg.buddy { draw_friend(s, pm, t, sc, n, mode); }
    draw_event(pm, t, s.event, n);
}

/// The toy in front of the desk: a striped ball or a ball of yarn with a loose thread.
fn draw_toy(pm: &mut Pixmap, t: Transform, ty: &Toy, n: f32) {
    let (x, y, r) = (ty.x, TOY_Y, TOY_R);
    fill(pm, t, oval(x, y + r - 0.5, r + 2.0, 2.0), 0x000000, 40);
    let rt = t.pre_concat(Transform::from_rotate_at(ty.spin.to_degrees(), x, y));
    if ty.kind == 0 {
        shape(pm, rt, oval(x, y, r, r), 0xE4572E, 0x8E2A12);
        strk(pm, rt, qd((x - r + 1.0, y - 2.0), (x, y + 3.0), (x + r - 1.0, y - 2.0)), 2.4, 0xFFFFFF, 255);
        fill(pm, rt, oval(x + 2.5, y - 3.5, 1.6, 1.6), 0xFFD23F, 255);
    } else {
        let (c, d) = (0xC77DFF, 0x8A4FBF);
        strk(pm, t, qd((x - r * 0.6, y + r * 0.4), (x - r - 8.0 - ty.vx.signum() * 4.0, y + r), (x - r - 14.0, y + r - 1.0)), 1.4, d, 220); // loose thread
        shape(pm, rt, oval(x, y, r, r), c, d);
        for k in [-3.0, 0.0, 3.0] { strk(pm, rt, qd((x - r + 1.5, y + k), (x, y + k - 3.0), (x + r - 1.5, y + k)), 1.0, d, 200); }
        strk(pm, rt, qd((x - 2.0, y - r + 1.5), (x + 3.0, y), (x - 2.0, y + r - 1.5)), 1.0, d, 200);
    }
    let sw = n - ty.swat_at;
    if sw < 0.35 {
        // swat marks on the side the paw came from
        let side = if ty.vx > 0.0 { -1.0 } else { 1.0 };
        for k in [-5.0f32, 0.0, 5.0] {
            strk(pm, t, poly(&[(x + side * (r + 3.0), y + k), (x + side * (r + 9.0), y + k * 1.3)], false), 1.6, 0x6C5CE7, fade(1.0 - sw / 0.35));
        }
    }
}

/// Holiday decorations: fireworks at New Year, a lantern in Ramadan, sweets at Eid, a flag on national days.
fn draw_event(pm: &mut Pixmap, t: Transform, ev: u8, n: f32) {
    match ev {
        EV_NEWYEAR => {
            let p = n % 12.0;
            for (i, (x, y, col)) in [(30.0, 40.0, 0xFFD23F), (238.0, 30.0, 0xFF6FB5), (214.0, 70.0, 0x7CC7FF)].into_iter().enumerate() {
                let ph = (p - i as f32 * 0.5) / 1.4;
                if !(0.0..1.0).contains(&ph) { continue; }
                for k in 0..10 {
                    let a = k as f32 / 10.0 * 2.0 * PI;
                    let (r0, r1) = (3.0 + ph * 14.0, 6.0 + ph * 22.0);
                    strk(pm, t, poly(&[(x + a.cos() * r0, y + a.sin() * r0), (x + a.cos() * r1, y + a.sin() * r1)], false), 2.0, col, fade(ph));
                }
            }
        }
        EV_RAMADAN => {
            // hanging lantern and a crescent, top left
            let (x, y) = (22.0, 44.0);
            strk(pm, t, poly(&[(x, 0.0), (x, y - 18.0)], false), 1.4, 0x8A6A2B, 220);
            fill(pm, t, oval(x, y, 18.0, 20.0), 0xFFC864, 60);
            shape(pm, t, poly(&[(x - 6.0, y - 18.0), (x + 6.0, y - 18.0), (x + 10.0, y - 12.0), (x - 10.0, y - 12.0)], true), 0xC9A227, 0x7A5C14);
            shape(pm, t, rr(x - 10.0, y - 12.0, 20.0, 24.0, 5.0), 0xFFD889, 0x7A5C14);
            for dx in [-4.0, 4.0] { strk(pm, t, poly(&[(x + dx, y - 11.0), (x + dx, y + 11.0)], false), 1.4, 0xC9A227, 255); }
            shape(pm, t, poly(&[(x - 10.0, y + 12.0), (x + 10.0, y + 12.0), (x + 5.0, y + 18.0), (x - 5.0, y + 18.0)], true), 0xC9A227, 0x7A5C14);
            // crescent: a disc with a smaller one cleared out of it
            fill(pm, t, oval(50.0, 14.0, 8.0, 8.0), 0xFFE08A, 255);
            let cut = Paint { blend_mode: tiny_skia::BlendMode::Clear, anti_alias: true, ..Default::default() };
            if let Some(p) = oval(53.5, 12.0, 7.0, 7.0).finish() { pm.fill_path(&p, &cut, FillRule::Winding, t, None); }
        }
        EV_EID => {
            // a bowl of wrapped sweets, left of the keyboard
            let (x, y) = (24.0, 168.0);
            for (dx, dy, col) in [(-7.0, -6.0, 0xFF6FB5), (5.0, -7.0, 0x4CC3FF), (-1.0, -11.0, 0xFFD23F)] {
                let (cx, cy) = (x + dx, y + dy);
                fill(pm, t, poly(&[(cx - 9.0, cy - 3.0), (cx - 9.0, cy + 3.0), (cx - 4.0, cy)], true), col, 255);
                fill(pm, t, poly(&[(cx + 9.0, cy - 3.0), (cx + 9.0, cy + 3.0), (cx + 4.0, cy)], true), col, 255);
                shape(pm, t, oval(cx, cy, 5.0, 4.0), col, mix(col, 0, 0.4));
            }
            let mut b = PathBuilder::new();
            b.move_to(x - 16.0, y - 4.0);
            b.quad_to(x, y + 22.0, x + 16.0, y - 4.0);
            b.close();
            shape(pm, t, b, 0xF4EFE8, 0x9C8F80);
        }
        EV_NATIONAL => {
            // a small flag on a stand, left of the keyboard
            let (x, y) = (18.0, 118.0);
            strk(pm, t, poly(&[(x, y), (x, y + 62.0)], false), 2.2, 0x8A6A4B, 255);
            fill(pm, t, oval(x, y + 62.0, 7.0, 2.5), 0x8A6A4B, 255);
            shape(pm, t, rr(x + 1.0, y, 36.0, 24.0, 2.0), 0xE30A17, 0x9E0710);
            let (cx, cy) = (x + 13.0, y + 12.0);
            fill(pm, t, oval(cx, cy, 6.6, 6.6), 0xFFFFFF, 255);
            fill(pm, t, oval(cx + 1.7, cy, 5.3, 5.3), 0xE30A17, 255);
            let star: Vec<(f32, f32)> = (0..10).map(|k| {
                let a = k as f32 * PI / 5.0 + PI; // one point faces the crescent
                let r = if k % 2 == 0 { 3.0 } else { 1.2 };
                (cx + 8.6 + a.cos() * r, cy + a.sin() * r)
            }).collect();
            fill(pm, t, poly(&star, true), 0xFFFFFF, 255);
        }
        _ => {}
    }
}

/// A smaller second pet right of the desk. It sleeps while you type and wakes when you rest.
fn draw_friend(s: &St, pm: &mut Pixmap, t: Transform, sc: f32, n: f32, mode: u8) {
    let sp = s.cfg.buddy_species;
    let c = coat_for(&s.cfg, sp, s.cfg.buddy_coat);
    let kx = W + 26.0;
    let k = 0.42;
    let ft = t.pre_translate(kx - 125.0 * k, 142.0).pre_scale(k, k);
    let asleep = mode == 2 || s.wstate == 3 || n - s.last_key < 6.0;
    let swat = !asleep && s.mbtn.iter().any(|&b| b) && s.roam == Roam::Desk;
    let (look, dil) = look_at(s, s.win, kx, 142.0 + 96.0 * k, sc);
    let face = Face {
        eyes: if asleep { Eyes::Closed } else if s.pat.is_some() { Eyes::Happy } else { Eyes::Open },
        look: (look.0 * 1.4, look.1 * 1.4), dil, ..Face::calm()
    };
    let mut body = PathBuilder::new(); // sitting body with a round bottom
    body.move_to(98.0, 118.0);
    body.cubic_to(66.0, 140.0, 58.0, 196.0, 80.0, 212.0);
    body.cubic_to(100.0, 222.0, 150.0, 222.0, 170.0, 212.0);
    body.cubic_to(192.0, 196.0, 184.0, 140.0, 152.0, 118.0);
    body.close();
    let mut parts: Vec<Part> = vec![];
    parts.extend(match sp {
        BUNNY => part(oval(178.0, 204.0, 14.0, 13.0), ft, 0xFAF7F2),
        PANDA => part(oval(176.0, 206.0, 10.0, 9.0), ft, c.base),
        FROG | HAMSTER | PENGUIN => None,
        _ => line_part(qd((160.0, 210.0), (214.0, 214.0), (204.0, 168.0 + (s.tail * 1.3).sin() * 8.0)), if matches!(sp, FOX | REDPANDA | RAGDOLL) { 22.0 } else { 13.0 }, ft, tail_color(&c)),
    });
    parts.extend(part(body, ft, c.base));
    parts.extend(head_parts(ft, &c, sp, &face));
    let m = silhouette(pm, &parts, outline(&c));
    body_marks(pm, ft, &c, sp, m.as_ref());
    draw_face(pm, ft, &c, sp, &face, 0, m.as_ref());
    let pc = limbs(&c, sp).1;
    let paws: [(f32, f32); 2] = if swat { [(104.0, 214.0), (66.0, 158.0)] } else { [(104.0, 214.0), (146.0, 214.0)] };
    for (x, y) in paws { shape(pm, ft, oval(x, y, 13.0, 10.0), pc, outline(&c)); }
    if asleep { zs(pm, t.pre_scale(0.6, 0.6), n, (kx - 30.0) / 0.6, 150.0 / 0.6); }
}

// ---------- the wandering pet (side view) ----------
pub fn draw_walker(s: &St, pm: &mut Pixmap, sc: f32) {
    let n = s.now();
    let cfg = &s.cfg;
    let sp = cfg.species;
    let c = coat_for(cfg, sp, cfg.coat);
    let ol = outline(&c);
    let (lc, pc) = limbs(&c, sp);
    pm.fill(Color::TRANSPARENT);
    let t = Transform::from_scale(sc, sc);
    let (dir, walking) = match s.roam {
        Roam::Out { dir, .. } => (dir, s.wstate == 1),
        Roam::Back { dir, .. } => (dir, true),
        Roam::Desk => return,
    };
    let flip = if dir < 0.0 { Transform::from_row(-1.0, 0.0, 0.0, 1.0, WW, 0.0) } else { Transform::identity() };
    let ft = t.pre_concat(flip);
    let hx = |x: f32| if dir < 0.0 { WW - x } else { x };
    let hats = (cfg.outfit | s.season) & !(SCARF | BANDANA);
    fill(pm, t, oval(65.0, 91.0, 40.0, 3.5), 0x000000, 34);
    let face_t = |x: f32, y: f32, k: f32| t.pre_translate(hx(x), y).pre_scale(k, k).pre_translate(-125.0, -92.0);
    if s.wstate == 3 {
        let ht = face_t(88.0, 66.0, 0.34);
        let face = Face { eyes: Eyes::Closed, ..Face::calm() };
        let mut parts: Vec<Part> = vec![];
        parts.extend(line_part(qd((36.0, 82.0), (28.0, 92.0), (70.0, 90.0)), 8.0, ft, tail_color(&c)));
        parts.extend(part(oval(62.0, 78.0, 33.0, 13.0), ft, c.base));
        parts.extend(head_parts(ht, &c, sp, &face));
        let m = silhouette(pm, &parts, ol);
        draw_face(pm, ht, &c, sp, &face, hats, m.as_ref());
        zs(pm, t, n, hx(96.0), 36.0);
        return;
    }
    let sw = (s.tail * 2.0).sin() * 6.0;
    let bob = if walking { (s.wphase * 2.0).sin() * 1.2 } else { 0.0 };
    let ht = face_t(94.0, 38.0 + bob, 0.36);
    let (look, dil) = look_at(s, s.walk_pos, hx(94.0), 38.0, sc);
    let face = Face { eyes: if s.swat { Eyes::Happy } else { Eyes::Open }, look: (look.0 * 1.3, look.1 * 1.3), dil, ..Face::calm() };
    let mut parts: Vec<Part> = vec![];
    match sp {
        FROG | HAMSTER | PENGUIN => {}
        BUNNY => parts.extend(part(oval(30.0, 58.0, 8.0, 7.0), ft, 0xFAF7F2)),
        PANDA => parts.extend(part(oval(32.0, 56.0, 6.0, 5.5), ft, c.base)),
        FOX | REDPANDA => parts.extend(line_part(qd((38.0, 58.0), (14.0, 52.0 + sw), (10.0, 34.0 + sw)), 15.0, ft, c.base)),
        _ => parts.extend(line_part(qd((36.0, 56.0), (16.0, 46.0 + sw), (20.0, 26.0 + sw)), 8.0, ft, tail_color(&c))),
    }
    let sitting = !walking;
    let legs = [(44.0, 0.0), (54.0, PI), (78.0, PI), (88.0, 0.0)];
    let mut feet = vec![];
    for (i, &(lx, ph)) in legs.iter().enumerate() {
        if sitting && i < 2 { continue; }
        let swing = if walking { (s.wphase + ph).sin() * 7.0 } else { 0.0 };
        let lift = if walking { (s.wphase + ph).cos().max(0.0) * 3.0 } else { 0.0 };
        let foot = if s.swat && i == 3 { (104.0, 46.0) } else { (lx + swing, 86.0 - lift) };
        parts.extend(line_part(poly(&[(lx, 62.0), foot], false), 7.5, ft, lc));
        feet.push(foot);
    }
    if sitting {
        parts.extend(part(oval(62.0, 66.0, 28.0, 20.0), ft, c.base));
        parts.extend(part(oval(48.0, 82.0, 13.0, 7.0), ft, c.base));
    } else {
        parts.extend(part(rr(34.0, 46.0, 64.0, 30.0, 15.0), ft, c.base));
    }
    parts.extend(head_parts(ht, &c, sp, &face));
    let m = silhouette(pm, &parts, ol);
    if sp == FOX { fill_m(pm, ft, oval(10.0, 34.0 + sw, 7.0, 8.0), 0xFFF6EE, 255, m.as_ref()); }
    for f in feet { fill(pm, ft, oval(f.0, f.1, 4.6, 3.2), pc, 255); }
    draw_face(pm, ht, &c, sp, &face, hats, m.as_ref());
}

/// A feather on a string that hangs from the pointer while the pet chases it.
pub fn draw_feather(pm: &mut Pixmap, sc: f32, n: f32) {
    pm.fill(Color::TRANSPARENT);
    let t = Transform::from_scale(sc, sc).pre_concat(Transform::from_rotate_at((n * 4.0).sin() * 12.0, 4.0, 2.0));
    strk(pm, t, qd((4.0, 2.0), (6.0, 12.0), (12.0, 22.0)), 1.2, 0x8A8F99, 220);
    let mut p = PathBuilder::new();
    p.move_to(12.0, 22.0);
    p.cubic_to(24.0, 24.0, 30.0, 40.0, 26.0, 56.0);
    p.cubic_to(16.0, 50.0, 8.0, 36.0, 12.0, 22.0);
    p.close();
    fill(pm, t, p, 0xFF7EB3, 245);
    strk(pm, t, qd((12.0, 22.0), (20.0, 34.0), (26.0, 56.0)), 1.4, 0xC2185B, 230);
    for i in 0..4 {
        let y = 30.0 + i as f32 * 6.0;
        strk(pm, t, poly(&[(17.0 + i as f32 * 1.5, y), (24.0 + i as f32, y - 3.0)], false), 1.0, 0xFFFFFF, 160);
    }
}

pub fn render_icon(cfg: &Cfg, sp: usize, coat: usize, px: u32) -> Pixmap {
    let mut pm = Pixmap::new(px, px).expect("icon");
    let (k, tx, ty) = match sp {
        BUNNY => (px as f32 / 150.0, -50.0, 6.0),
        FOX => (px as f32 / 140.0, -55.0, 2.0),
        AXOLOTL => (px as f32 / 172.0, -39.0, -10.0),
        FOLD => (px as f32 / 136.0, -57.0, -20.0),
        _ => (px as f32 / 128.0, -61.0, -12.0),
    };
    let t = Transform::from_scale(k, k).pre_translate(tx, ty);
    draw_head(&mut pm, t, &coat_for(cfg, sp, coat), sp, &Face::calm(), 0);
    pm
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Writes preview frames to $PAWPAL_PREVIEW (if set) and reports draw time.
    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("PAWPAL_PREVIEW") else { return };
        let save = |name: &str, pm: &Pixmap| pm.save_png(format!("{dir}/{name}.png")).unwrap();
        let mk = |f: &dyn Fn(&mut Cfg)| {
            let mut c = Cfg::default();
            c.seasonal = false;
            f(&mut c);
            let mut s = St::new(c);
            s.blink_at = 1e9;
            s.next_twitch_off();
            s.hour = 14;
            s
        };
        let frame = |s: &St, sc: f32| {
            let mut pm = Pixmap::new(((W + s.bud()) * sc) as u32, (H * sc) as u32).unwrap();
            let kb = kb_base(&s.cfg, sc);
            draw_desk(s, &mut pm, sc, &kb);
            pm
        };
        // fast typing: focus, sweat, streak fire, headphones
        let mut s = mk(&|c| c.outfit = HEADPHONES);
        for i in 0..90 { s.presses.push_back(s.now() - i as f32 * 0.1); }
        s.key(0x20, true); s.key(0x25, true);
        s.fire = 1.0;
        s.settle(); s.cur = (700, 100);
        save("typing", &frame(&s, 2.0));
        // dog on the mouse, friend awake, wood keyboard
        let mut s = mk(&|c| { c.species = DOG; c.coat = 1; c.buddy = true; c.buddy_coat = 8; c.kb_theme = THEME_WOOD; });
        s.mouse(windows_sys::Win32::UI::WindowsAndMessaging::WM_LBUTTONDOWN, 900, 400, 0);
        s.step(); s.settle(); s.cur = (100, 600);
        save("dog_friend_wood", &frame(&s, 2.0));
        // tuxedo cat asleep, Santa outfit, RGB keyboard, pomodoro running
        let mut s = mk(&|c| { c.coat = 4; c.outfit = SANTA | SCARF; c.kb_theme = THEME_RGB; });
        s.last_in = -100.0; s.wake_at = -200.0;
        s.pomo = Some((s.now() - 600.0, true));
        save("tux_sleep_rgb_pomodoro", &frame(&s, 2.0));
        // calico grooming in the morning, pastel keyboard
        let mut s = mk(&|c| { c.coat = 8; c.kb_theme = 3; c.outfit = BOW; });
        s.hour = 8; s.last_in = -30.0; s.trick = (s.now() - 0.5, GROOM);
        s.step(); s.settle();
        save("calico_groom_morning", &frame(&s, 2.0));
        // Caps Lock surprise with a treat, fox in a rain hat
        let mut s = mk(&|c| { c.species = FOX; });
        s.season = RAINHAT; s.caps = true; s.treat = Some((s.now() - 0.5, 0));
        save("fox_caps_treat", &frame(&s, 2.0));
        // bunny with the break sign, frog covering its eyes
        let mut s = mk(&|c| { c.species = BUNNY; c.coat = 6; c.outfit = CROWN; });
        s.brk_show = true; s.step(); s.settle();
        save("bunny_break", &frame(&s, 2.0));
        let mut s = mk(&|c| { c.species = FROG; c.outfit = GLASSES; });
        s.pw = true; s.step(); s.settle();
        save("frog_password", &frame(&s, 2.0));
        // siamese wink after copy-paste
        let mut s = mk(&|c| { c.coat = 10; });
        s.react = (s.now(), WINK);
        save("siamese_wink", &frame(&s, 2.0));
        // every animal's head in a row, then moods, care and holidays
        let cfg = Cfg::default();
        let mut row = Pixmap::new(13 * 96, 96).unwrap();
        for sp in 0..13 {
            let ic = render_icon(&cfg, sp, 1, 96);
            row.draw_pixmap(sp as i32 * 96, 0, ic.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        }
        save("animals", &row);
        for (sp, name) in [(PANDA, "panda_purr"), (PENGUIN, "penguin_hungry"), (REDPANDA, "redpanda_grumpy"), (AXOLOTL, "axolotl_newyear"),
            (FOLD, "fold_ramadan"), (RAGDOLL, "ragdoll_flag_chin"), (SIAMESE, "siamese_eid_earned"), (HAMSTER, "hamster_eating"), (DOG, "dog_ears"), (BUNNY, "bunny_ears")] {
            let mut s = mk(&|c| { c.species = sp; c.coat = 3; });
            match sp {
                PANDA => { s.petting = true; s.pet_since = s.now() - 2.0; s.pat = Some(s.now() - 3.0); }
                PENGUIN => s.cfg.hunger = 0.9,
                REDPANDA => s.mood = -0.8,
                AXOLOTL => s.event = EV_NEWYEAR,
                RAGDOLL => { s.event = EV_NATIONAL; s.chin_burst = s.now() - 0.4; }
                SIAMESE => { s.event = EV_EID; s.earned_at = s.now() - 0.5; }
                HAMSTER => s.treat = Some((s.now() - 2.4, 0)),
                FOLD => { s.event = EV_RAMADAN; s.give_toy(1); s.toy.as_mut().unwrap().x = 170.0; s.toy.as_mut().unwrap().swat_at = s.now() - 0.1; }
                _ => {}
            }
            save(name, &frame(&s, 2.0));
        }
        // walker and feather
        let mut s = mk(&|c| { c.coat = 0; c.outfit = BOW; });
        s.roam = Roam::Out { x: 500.0, y: 900.0, target: 900.0, pause: 0.0, dir: 1.0, hop: None };
        s.wstate = 1; s.wphase = 0.8;
        let mut pm = Pixmap::new((WW * 2.0) as u32, (WH * 2.0) as u32).unwrap();
        draw_walker(&s, &mut pm, 2.0);
        save("walker", &pm);
        let mut pm = Pixmap::new(80, 130).unwrap();
        draw_feather(&mut pm, 2.0, 0.0);
        save("feather", &pm);
        // timing at 1.5x scale: full frame vs keyboard drawn every frame (no cache)
        let s = mk(&|_| {});
        let kb = kb_base(&s.cfg, 1.5);
        let mut pm = Pixmap::new((W * 1.5) as u32, (H * 1.5) as u32).unwrap();
        let t0 = std::time::Instant::now();
        for _ in 0..200 { draw_desk(&s, &mut pm, 1.5, &kb); }
        let cached = t0.elapsed().as_secs_f64() * 1000.0 / 200.0;
        let t0 = std::time::Instant::now();
        for _ in 0..200 { let kb = kb_base(&s.cfg, 1.5); draw_desk(&s, &mut pm, 1.5, &kb); }
        let uncached = t0.elapsed().as_secs_f64() * 1000.0 / 200.0;
        println!("frame: {cached:.2} ms cached keyboard, {uncached:.2} ms redrawing it");
    }
}
