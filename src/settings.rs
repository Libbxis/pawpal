//! Settings window, custom drawn: a sidebar with a live preview, pages of cards, tiles,
//! swatches and switches. Shapes are drawn with tiny-skia, text with GDI (ClearType) on top.
//! Every clickable item carries a command id, so changes go through the same `crate::cmd`
//! as the right-click menu. Follows the Windows light/dark setting.
use crate::cfg::*;
use crate::draw::{arc, coat_for, draw_desk, fill, hue, kb_base, mix, oval, own_coat, poly, render_icon, rr, strk, PATS, PAT_NAMES};
use crate::state::{St, W, H};
use crate::i18n::{t, LANGS};
use crate::sys::{dark_mode, make_hicon, style_frame, wide};
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use tiny_skia::{Color, FillRule, GradientStop, LinearGradient, Paint, Pixmap, PixmapPaint, Point, SpreadMode, Transform};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_SHIFT}, WindowsAndMessaging::*},
};

const CW: f32 = 780.0; // client size, logical px
const CH: f32 = 616.0;
const SIDE: f32 = 210.0;
const X0: f32 = SIDE + 28.0; // content left
const CWID: f32 = CW - X0 - 28.0; // content width
const NAV: usize = 1000;
const PAGES: [&str; 6] = ["Pet", "Look", "Keyboard", "Behaviour", "Focus", "General"];
const TOGGLES: [(usize, &str, &str); 14] = [
    (ID_FOLLOW, "Watch the pointer", "Eyes follow your mouse"),
    (ID_ROAM, "Wander when idle", "Walks along the taskbar"),
    (ID_PERCH, "Sit on windows", "Jumps onto the active window"),
    (ID_FEATHER, "Feather toy", "Chases a feather on the pointer"),
    (ID_TRICKS, "Idle tricks", "Grooms, chases tail, knocks the pen"),
    (ID_MUSIC, "Dance to music", "Bops when audio plays"),
    (ID_PW, "Shy on passwords", "Covers its eyes on password fields"),
    (ID_WEATHER, "Weather outfits", "Asks wttr.in (sends your IP)"),
    (ID_HIDEFS, "Hide in full screen", "Games, videos, slides"),
    (ID_LOCK, "Click-through", "Ctrl+Alt+L"),
    (ID_PRIV, "Privacy mode", "Hide which keys light up  ·  Ctrl+Alt+P"),
    (ID_GREEN, "Green screen", "For streaming overlays"),
    (ID_AUTOSTART, "Start with Windows", "Launch when you sign in"),
    (ID_SOUND, "Purr sound", "Purrs while you hold its head"),
];

#[derive(Clone, Copy)]
pub(crate) struct Pal { pub bg: u32, pub side: u32, pub card: u32, pub line: u32, pub text: u32, pub sub: u32, pub acc: u32, pub acc_text: u32, pub hover: u32 }
pub(crate) const LIGHT: Pal = Pal { bg: 0xF6F6F8, side: 0xEDEDF1, card: 0xFFFFFF, line: 0xE2E2E8, text: 0x1C1C1F, sub: 0x6E6E76, acc: 0xEE7B3A, acc_text: 0xFFFFFF, hover: 0xF0F0F4 };
pub(crate) const DARK: Pal = Pal { bg: 0x1D1E21, side: 0x17181A, card: 0x28292D, line: 0x36373C, text: 0xF1F1F4, sub: 0x9C9CA4, acc: 0xF08A4B, acc_text: 0x1D1E21, hover: 0x313237 };

/// What the window shows; set by `sync`.
#[derive(Clone)]
pub struct Info { pub cfg: Cfg, pub autostart: bool, pub pomo: Option<(bool, f32)>, pub day: i32, pub toy: Option<u8>, pub brk: bool }

pub(crate) struct Txt { r: (f32, f32, f32, f32), s: String, c: u32, f: usize, fmt: u32 }
struct Win {
    h: HWND, cat: HWND, d: f32, page: usize, info: Info, dark: bool,
    hits: Vec<((f32, f32, f32, f32), usize)>, hover: usize, focus: Option<usize>,
    fonts: [HFONT; 5], dib: (HDC, HBITMAP, *mut u8, i32, i32),
    /// the colour picker sheet, when open
    pick: Option<Pick>,
    /// dragging in the picker: 1 the colour square, 2 the hue bar
    drag: u8,
    /// title bar and taskbar icons, and the pet they show (species, coat)
    icons: [HICON; 2], icon_of: (usize, usize),
}
thread_local! {
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
    static PICKED: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

// ---------- colour picker ----------
/// Which colour is being picked (its command id), what it was, and the new one as hue/saturation/value.
#[derive(Clone)]
struct Pick { id: usize, orig: u32, h: f32, s: f32, v: f32, hex: Option<String> }
const PK_SV: usize = 2000;
const PK_HUE: usize = 2001;
const PK_HEX: usize = 2002;
const PK_CANCEL: usize = 2003;
const PK_OK: usize = 2004;
const PK_OLD: usize = 2005;
const PK_PRESET: usize = 2010; // +0..15
const PRESETS: [u32; 16] = [
    0xFFFFFF, 0xF3E6D0, 0xE8B07A, 0xD9822B, 0x8A5A2B, 0x4A362C, 0x9AA3AD, 0x2B2B2E,
    0xF2A0AC, 0xE4572E, 0xF5C518, 0x4CAF50, 0x6FCFC0, 0x5DA9E9, 0x3A6EA5, 0x9B6CE6,
];
// sheet layout (logical px)
const PX: f32 = 150.0;
const PY: f32 = 56.0;
const PW: f32 = 480.0;
const PH: f32 = 448.0;
const SVX: f32 = PX + 24.0;
const SVY: f32 = PY + 64.0;
const SVS: f32 = 240.0;
const HUX: f32 = PX + 278.0;
const HUW: f32 = 22.0;
const RX: f32 = PX + 318.0;
const RW: f32 = 138.0;

pub fn hsv(h: f32, s: f32, v: f32) -> u32 {
    let c = v * s;
    let hp = (h / 60.0).rem_euclid(6.0);
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 { 0 => (c, x, 0.0), 1 => (x, c, 0.0), 2 => (0.0, c, x), 3 => (0.0, x, c), 4 => (x, 0.0, c), _ => (c, 0.0, x) };
    let k = |f: f32| ((f + v - c) * 255.0).round().clamp(0.0, 255.0) as u32;
    (k(r) << 16) | (k(g) << 8) | k(b)
}
pub fn to_hsv(c: u32) -> (f32, f32, f32) {
    let (r, g, b) = (((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let d = mx - mn;
    let h = if d == 0.0 { 0.0 } else if mx == r { 60.0 * ((g - b) / d).rem_euclid(6.0) } else if mx == g { 60.0 * ((b - r) / d + 2.0) } else { 60.0 * ((r - g) / d + 4.0) };
    (h, if mx == 0.0 { 0.0 } else { d / mx }, mx)
}
fn rgba(c: u32, a: u8) -> Color { Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, a) }

/// Open the picker for colour command `id`, starting at `cur`.
pub fn pick(id: usize, cur: u32) {
    let (h, s, v) = to_hsv(cur);
    if let Some(hw) = with(|w| { w.pick = Some(Pick { id, orig: cur, h, s, v, hex: None }); w.focus = None; w.h }) {
        unsafe { InvalidateRect(hw, null(), 0); }
    }
}
/// The colour the picker just applied, taken once.
pub fn take_picked() -> Option<u32> { PICKED.with(|p| p.take()) }

pub fn hwnd() -> HWND { WIN.with(|w| w.borrow().as_ref().map_or(null_mut(), |w| w.h)) }
fn with<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> { WIN.with(|w| w.try_borrow_mut().ok()?.as_mut().map(f)) }

pub(crate) unsafe fn font(px: f32, weight: i32) -> HFONT {
    CreateFontW(-(px.round() as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32, (DEFAULT_PITCH | FF_SWISS) as u32, wide("Segoe UI").as_ptr())
}

pub unsafe fn open(cat: HWND, d: f32, info: Info) {
    let h = hwnd();
    if !h.is_null() {
        ShowWindow(h, SW_RESTORE);
        SetForegroundWindow(h);
        return;
    }
    let inst = GetModuleHandleW(null());
    let cls = wide("PawpalSettings");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc_), hInstance: inst, lpszClassName: cls.as_ptr(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW), hIcon: LoadIconW(null_mut(), IDI_APPLICATION), ..zeroed()
    };
    RegisterClassW(&wc); // fails harmlessly once registered
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let mut r = RECT { left: 0, top: 0, right: (CW * d) as i32, bottom: (CH * d) as i32 };
    AdjustWindowRectEx(&mut r, style, 0, WS_EX_APPWINDOW);
    let fonts = [font(14.0 * d, 400), font(12.0 * d, 400), font(14.0 * d, 600), font(22.0 * d, 600), font(26.0 * d, 600)];
    let dark = dark_mode();
    WIN.with(|w| *w.borrow_mut() = Some(Win {
        h: null_mut(), cat, d, page: 0, info, dark, hits: vec![], hover: 0, focus: None, fonts, dib: (null_mut(), null_mut(), null_mut(), 0, 0),
        pick: None, drag: 0, icons: [null_mut(); 2], icon_of: (usize::MAX, 0),
    }));
    let h = CreateWindowExW(WS_EX_APPWINDOW, cls.as_ptr(), wide("Pawpal").as_ptr(), style,
        CW_USEDEFAULT, CW_USEDEFAULT, r.right - r.left, r.bottom - r.top, null_mut(), null_mut(), inst, null());
    if h.is_null() { WIN.with(|w| *w.borrow_mut() = None); return; }
    with(|w| { w.h = h; set_icons(w); });
    style_frame(h, dark);
    ShowWindow(h, SW_SHOWNORMAL);
    SetForegroundWindow(h);
}

/// The pet's head as the window's title bar and taskbar icon; redone when the pet changes.
fn set_icons(w: &mut Win) {
    let c = &w.info.cfg;
    if w.icon_of == (c.species, c.coat) || w.h.is_null() { return; }
    w.icon_of = (c.species, c.coat);
    unsafe {
        for (i, (kind, metric)) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)].into_iter().enumerate() {
            let px = ((GetSystemMetrics(metric).max(16) as f32) * w.d).round() as u32;
            let new = make_hicon(&render_icon(c, c.species, c.coat, px));
            SendMessageW(w.h, WM_SETICON, kind as usize, new as isize);
            if !w.icons[i].is_null() { DestroyIcon(w.icons[i]); }
            w.icons[i] = new;
        }
    }
}

/// Show the current settings (after any change from the menu, a hotkey or here).
pub fn sync(info: Info) {
    let h = with(|w| { w.info = info; set_icons(w); w.h });
    if let Some(h) = h { unsafe { InvalidateRect(h, null(), 0); } }
}
/// Once a second while open: only the focus page shows a running clock.
pub fn tick(pomo: Option<(bool, f32)>) {
    if let Some(h) = with(|w| { let ch = w.page == 4 && w.info.pomo.is_some(); w.info.pomo = pomo; (ch || pomo.is_some() && w.page == 4).then_some(w.h) }).flatten() {
        unsafe { InvalidateRect(h, null(), 0); }
    }
}

// ---------- painting ----------
pub(crate) struct Ui<'a> {
    pub pm: Pixmap, pub t: Transform, pub p: Pal, pub texts: Vec<Txt>, pub hits: Vec<((f32, f32, f32, f32), usize)>, pub hover: usize, pub dc: HDC, pub fonts: &'a [HFONT; 5], pub d: f32,
}
pub(crate) const LEFT: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
pub(crate) const CENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
pub(crate) const WM_MOUSELEAVE: u32 = 0x02A3;

impl Ui<'_> {
    /// Text is translated here, so callers pass the English words.
    pub(crate) fn text(&mut self, x: f32, y: f32, w: f32, h: f32, s: &str, c: u32, f: usize, fmt: u32) { self.texts.push(Txt { r: (x, y, w, h), s: t(s).into(), c, f, fmt }); }
    pub(crate) fn tw(&self, s: &str, f: usize) -> f32 {
        unsafe {
            SelectObject(self.dc, self.fonts[f]);
            let w = wide(t(s));
            let mut sz: SIZE = zeroed();
            GetTextExtentPoint32W(self.dc, w.as_ptr(), w.len() as i32 - 1, &mut sz);
            sz.cx as f32 / self.d
        }
    }
    pub(crate) fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, id: usize) -> bool { self.hits.push(((x, y, w, h), id)); self.hover == id }
    pub(crate) fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) { fill(&mut self.pm, self.t, rr(x, y, w, h, r), c, 255); }
    pub(crate) fn card(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let (card, line) = (self.p.card, self.p.line);
        fill(&mut self.pm, self.t, rr(x, y + 1.0, w, h, 12.0), 0x000000, 10);
        self.rect(x, y, w, h, 12.0, card);
        strk(&mut self.pm, self.t, rr(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 12.0), 1.0, line, 255);
    }
    pub(crate) fn section(&mut self, y: f32, s: &str) { let c = self.p.sub; self.text(X0, y, CWID, 18.0, s, c, 2, LEFT); }
    pub(crate) fn chip(&mut self, x: f32, y: f32, s: &str, on: bool, id: usize) -> f32 {
        let w = self.tw(s, 0) + 30.0;
        let hov = self.hit(x, y, w, 32.0, id);
        let p = self.p;
        if on {
            self.rect(x, y, w, 32.0, 16.0, p.acc);
        } else {
            self.rect(x, y, w, 32.0, 16.0, if hov { p.hover } else { p.card });
            strk(&mut self.pm, self.t, rr(x + 0.5, y + 0.5, w - 1.0, 31.0, 16.0), 1.0, if hov { mix(p.line, p.acc, 0.5) } else { p.line }, 255);
        }
        self.text(x, y, w, 32.0, s, if on { p.acc_text } else { p.text }, 0, CENTER);
        w
    }
    pub(crate) fn chips(&mut self, y0: f32, items: &[(String, bool, usize)]) {
        let (mut x, mut y) = (X0, y0);
        for (s, on, id) in items {
            if x + self.tw(s, 0) + 30.0 > X0 + CWID { x = X0; y += 40.0; }
            x += self.chip(x, y, s, *on, *id) + 8.0;
        }
    }
    /// Segmented control: equal parts on a sunken track.
    pub(crate) fn seg(&mut self, x: f32, y: f32, w: f32, items: &[&str], sel: usize, id0: usize) {
        let p = self.p;
        self.rect(x, y, w, 34.0, 10.0, mix(p.bg, p.line, 0.6));
        let iw = (w - 6.0) / items.len() as f32;
        for (i, s) in items.iter().enumerate() {
            let ix = x + 3.0 + i as f32 * iw;
            let hov = self.hit(ix, y, iw, 34.0, id0 + i);
            if i == sel {
                fill(&mut self.pm, self.t, rr(ix, y + 4.0, iw, 28.0, 8.0), 0x000000, 18);
                self.rect(ix, y + 3.0, iw, 28.0, 8.0, p.card);
            } else if hov {
                self.rect(ix, y + 3.0, iw, 28.0, 8.0, mix(p.bg, p.line, 0.3));
            }
            self.text(ix, y, iw, 34.0, s, if i == sel { p.text } else { p.sub }, if i == sel { 2 } else { 0 }, CENTER);
        }
    }
    pub(crate) fn switch(&mut self, x: f32, y: f32, on: bool) {
        let p = self.p;
        self.rect(x, y, 40.0, 22.0, 11.0, if on { p.acc } else { mix(p.line, p.sub, 0.35) });
        let kx = if on { x + 29.0 } else { x + 11.0 };
        fill(&mut self.pm, self.t, oval(kx, y + 12.0, 8.5, 8.5), 0x000000, 30);
        fill(&mut self.pm, self.t, oval(kx, y + 11.0, 8.5, 8.5), 0xFFFFFF, 255);
    }
    pub(crate) fn toggle(&mut self, x: f32, y: f32, w: f32, title: &str, desc: &str, on: bool, id: usize) {
        let hov = self.hit(x, y, w, 56.0, id);
        let p = self.p;
        if hov { self.rect(x + 4.0, y + 4.0, w - 8.0, 48.0, 8.0, p.hover); }
        self.text(x + 16.0, y + 9.0, w - 80.0, 20.0, title, p.text, 0, LEFT);
        self.text(x + 16.0, y + 28.0, w - 80.0, 18.0, desc, p.sub, 1, LEFT);
        self.switch(x + w - 56.0, y + 17.0, on);
    }
    pub(crate) fn button(&mut self, x: f32, y: f32, w: f32, s: &str, primary: bool, id: usize) {
        let hov = self.hit(x, y, w, 36.0, id);
        let p = self.p;
        if primary {
            self.rect(x, y, w, 36.0, 10.0, if hov { mix(p.acc, 0x000000, 0.08) } else { p.acc });
        } else {
            self.rect(x, y, w, 36.0, 10.0, if hov { p.hover } else { p.card });
            strk(&mut self.pm, self.t, rr(x + 0.5, y + 0.5, w - 1.0, 35.0, 10.0), 1.0, p.line, 255);
        }
        self.text(x, y, w, 36.0, s, if primary { p.acc_text } else { p.text }, 2, CENTER);
    }
    /// Round colour swatch: two colours split diagonally; ring when selected.
    pub(crate) fn swatch(&mut self, cx: f32, cy: f32, r: f32, a: u32, b: u32, on: bool, id: usize) {
        let hov = self.hit(cx - r - 3.0, cy - r - 3.0, 2.0 * r + 6.0, 2.0 * r + 6.0, id);
        let p = self.p;
        if on || hov { strk(&mut self.pm, self.t, oval(cx, cy, r + 4.0, r + 4.0), 2.2, if on { p.acc } else { p.line }, 255); }
        fill(&mut self.pm, self.t, oval(cx, cy, r, r), a, 255);
        if b != a {
            let mut half = arc(cx, cy, r, 45.0, 225.0); // lower-right half disc
            half.close();
            fill(&mut self.pm, self.t, half, b, 255);
        }
        strk(&mut self.pm, self.t, oval(cx, cy, r, r), 1.0, 0x000000, 28);
    }
    pub(crate) fn tile(&mut self, x: f32, y: f32, w: f32, h: f32, on: bool, id: usize) {
        let hov = self.hit(x, y, w, h, id);
        let p = self.p;
        self.rect(x, y, w, h, 12.0, if on { mix(p.card, p.acc, 0.10) } else if hov { p.hover } else { p.card });
        strk(&mut self.pm, self.t, rr(x + 0.75, y + 0.75, w - 1.5, h - 1.5, 12.0), if on { 2.0 } else { 1.0 }, if on { p.acc } else { p.line }, 255);
    }
    /// Rounded rectangle filled with a gradient between two colours (top-left to bottom-right along a, b).
    pub(crate) fn grad(&mut self, r: (f32, f32, f32, f32), rad: f32, a: (f32, f32), b: (f32, f32), stops: Vec<GradientStop>) {
        let Some(sh) = LinearGradient::new(Point::from_xy(a.0, a.1), Point::from_xy(b.0, b.1), stops, SpreadMode::Pad, Transform::identity()) else { return };
        let paint = Paint { shader: sh, anti_alias: true, ..Default::default() };
        if let Some(p) = rr(r.0, r.1, r.2, r.3, rad).finish() { self.pm.fill_path(&p, &paint, FillRule::Winding, self.t, None); }
    }
    pub(crate) fn img(&mut self, pm: &Pixmap, x: f32, y: f32) {
        self.pm.draw_pixmap((x * self.d) as i32, (y * self.d) as i32, pm.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
}

pub(crate) fn coat_pair(cfg: &Cfg, i: usize) -> (u32, u32) {
    let c = cfg.coat_at(i);
    let b = match c.pat { crate::draw::Pat::Solid => c.base, crate::draw::Pat::Tux | crate::draw::Pat::Calico => if c.pat == crate::draw::Pat::Tux { c.belly } else { c.accent }, _ => c.accent };
    (c.base, if b == NONE { c.base } else { b })
}

/// The live pet preview for the sidebar.
fn preview(info: &Info, w: f32, h: f32, d: f32) -> Pixmap {
    let mut cfg = info.cfg.clone();
    cfg.follow = false;
    cfg.green = false;
    let mut s = St::new(cfg);
    s.blink_at = 1e9;
    s.season = if s.cfg.seasonal { seasonal_bits() } else { 0 };
    let sc = (w / (W + s.bud())).min(h / H) * d;
    let mut pm = Pixmap::new(((W + s.bud()) * sc).ceil() as u32, (H * sc).ceil() as u32).expect("preview");
    let kb = kb_base(&s.cfg, sc);
    draw_desk(&s, &mut pm, sc, &kb);
    pm
}

fn icon_glyph(u: &mut Ui, i: usize, x: f32, y: f32, c: u32) {
    let (pm, t) = (&mut u.pm, u.t);
    match i {
        0 => {
            fill(pm, t, oval(x + 8.0, y + 11.0, 4.5, 3.8), c, 255);
            for (dx, dy) in [(2.5, 6.0), (6.0, 3.5), (10.0, 3.5), (13.5, 6.0)] { fill(pm, t, oval(x + dx, y + dy, 1.8, 2.1), c, 255); }
        }
        1 => {
            strk(pm, t, oval(x + 8.0, y + 8.0, 6.5, 6.5), 1.8, c, 255);
            for (dx, dy) in [(5.5, 5.5), (10.5, 5.5), (5.0, 10.0)] { fill(pm, t, oval(x + dx, y + dy, 1.4, 1.4), c, 255); }
        }
        2 => {
            strk(pm, t, rr(x + 1.0, y + 3.5, 14.0, 9.0, 2.0), 1.6, c, 255);
            strk(pm, t, poly(&[(x + 5.0, y + 9.5), (x + 11.0, y + 9.5)], false), 1.6, c, 255);
        }
        3 => {
            strk(pm, t, rr(x + 1.0, y + 4.0, 14.0, 8.0, 4.0), 1.6, c, 255);
            fill(pm, t, oval(x + 11.0, y + 8.0, 2.4, 2.4), c, 255);
        }
        4 => {
            strk(pm, t, oval(x + 8.0, y + 8.5, 6.5, 6.5), 1.6, c, 255);
            strk(pm, t, poly(&[(x + 8.0, y + 8.5), (x + 8.0, y + 5.0)], false), 1.6, c, 255);
            strk(pm, t, poly(&[(x + 8.0, y + 8.5), (x + 10.5, y + 10.0)], false), 1.6, c, 255);
        }
        _ => for (k, hh) in [4.0, 9.0, 6.0].into_iter().enumerate() {
            fill(pm, t, rr(x + 2.0 + k as f32 * 4.5, y + 14.0 - hh, 3.2, hh, 1.2), c, 255);
        },
    }
}

fn mini_kb(u: &mut Ui, x: f32, y: f32, w: f32, theme: usize, cfg: &Cfg) {
    let pal = if theme < KB_THEMES.len() { KB_THEMES[theme].1 } else { cfg.kb };
    let (pm, t) = (&mut u.pm, u.t);
    fill(pm, t, rr(x, y, w, 34.0, 5.0), pal[0], 255);
    let kw = (w - 8.0) / 10.0;
    for r in 0..3 {
        for k in 0..10 {
            let (kx, ky) = (x + 4.0 + k as f32 * kw, y + 4.0 + r as f32 * 9.0);
            let c = if theme == THEME_RGB { hue(k as f32 * 36.0 + r as f32 * 20.0) } else if r == 1 && k == 4 { pal[2] } else { pal[1] };
            fill(pm, t, rr(kx + 0.6, ky + 0.6, kw - 1.2, 7.4, 1.5), c, 255);
        }
    }
}

fn paint(w: &mut Win) {
    unsafe {
        let d = w.d;
        let (pw, ph) = ((CW * d).ceil() as i32, (CH * d).ceil() as i32);
        // backing DIB, made once
        if w.dib.0.is_null() || w.dib.3 != pw || w.dib.4 != ph {
            let mut bi: BITMAPINFO = zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = pw;
            bi.bmiHeader.biHeight = -ph;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let dc = if w.dib.0.is_null() { CreateCompatibleDC(null_mut()) } else { w.dib.0 };
            let mut bits = null_mut();
            let bmp = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            SelectObject(dc, bmp);
            if !w.dib.1.is_null() { DeleteObject(w.dib.1); }
            w.dib = (dc, bmp, bits as *mut u8, pw, ph);
        }
        let p = if w.dark { DARK } else { LIGHT };
        let mut pm = Pixmap::new(pw as u32, ph as u32).expect("settings pixmap");
        pm.fill(tiny_skia::Color::from_rgba8((p.bg >> 16) as u8, (p.bg >> 8) as u8, p.bg as u8, 255));
        let mut u = Ui { pm, t: Transform::from_scale(d, d), p, texts: vec![], hits: vec![], hover: w.hover, dc: w.dib.0, fonts: &w.fonts, d };
        let info = w.info.clone();
        let c = &info.cfg;

        // sidebar
        u.rect(0.0, 0.0, SIDE, CH, 0.0, p.side);
        let head = render_icon(c, c.species, c.coat, (34.0 * d) as u32);
        u.img(&head, 20.0, 20.0);
        u.text(62.0, 18.0, 140.0, 24.0, "Pawpal", p.text, 3, LEFT);
        u.text(63.0, 42.0, 140.0, 16.0, &format!("{}{}", t("Version "), env!("CARGO_PKG_VERSION")), p.sub, 1, LEFT);
        for (i, name) in PAGES.iter().enumerate() {
            let y = 80.0 + i as f32 * 42.0;
            let on = w.page == i;
            let hov = u.hit(12.0, y, SIDE - 24.0, 36.0, NAV + i);
            if on { u.rect(12.0, y, SIDE - 24.0, 36.0, 10.0, p.card); u.rect(12.0, y + 9.0, 3.5, 18.0, 2.0, p.acc); }
            else if hov { u.rect(12.0, y, SIDE - 24.0, 36.0, 10.0, mix(p.side, p.line, 0.5)); }
            icon_glyph(&mut u, i, 28.0, y + 10.0, if on { p.acc } else { p.sub });
            u.text(56.0, y, 130.0, 36.0, name, p.text, if on { 2 } else { 0 }, LEFT);
        }
        // live preview
        let (px, py, pww, phh) = (12.0, CH - 210.0, SIDE - 24.0, 194.0);
        u.rect(px, py, pww, phh, 14.0, mix(p.card, p.acc, 0.08));
        let pv = preview(&info, pww - 16.0, phh - 34.0, d);
        let (iw, ih) = (pv.width() as f32 / d, pv.height() as f32 / d);
        u.img(&pv, px + (pww - iw) / 2.0, py + 8.0 + (phh - 34.0 - ih) / 2.0);
        let name = if !own_coat(c.species) { t(SPECIES[c.species]).to_string() } else { format!("{} {}", t(coat_name(c.coat)), t(SPECIES[c.species]).to_lowercase()) };
        u.text(px, py + phh - 28.0, pww, 20.0, &name, p.sub, 1, CENTER);

        // page
        let title = ["Your pet", "Look", "Keyboard", "Behaviour", "Focus", "General"][w.page];
        u.text(X0, 18.0, CWID, 32.0, title, p.text, 3, LEFT);
        match w.page {
            0 => {
                u.section(64.0, "Animal");
                let pitch = (CWID + 6.0) / 7.0;
                for (i, sp) in SPECIES.iter().enumerate() {
                    let (x, y) = (X0 + (i % 7) as f32 * pitch, 88.0 + (i / 7) as f32 * 86.0);
                    u.tile(x, y, pitch - 6.0, 80.0, c.species == i, ID_SPECIES + i);
                    let ic = render_icon(c, i, c.coat_of(i), (44.0 * d) as u32);
                    u.img(&ic, x + (pitch - 50.0) / 2.0, y + 6.0);
                    u.text(x, y + 54.0, pitch - 6.0, 20.0, sp, p.text, 1, CENTER);
                }
                if own_coat(c.species) {
                    u.section(266.0, &format!("{}  ·  {}", t("Coat"), t(coat_name(c.coat))));
                    for i in 0..NCOATS {
                        let (a, b) = coat_pair(c, i);
                        u.swatch(X0 + 16.0 + i as f32 * 34.5, 302.0, 12.0, a, b, c.coat == i, ID_COAT + i);
                    }
                } else {
                    u.section(266.0, "Coat");
                    u.text(X0, 292.0, CWID, 20.0, "This animal always wears its own colours.", p.sub, 0, LEFT);
                }
                // care: hunger and the treat bag
                u.card(X0, 330.0, CWID, 118.0);
                u.text(X0 + 16.0, 338.0, 120.0, 22.0, "Hunger", p.text, 2, LEFT);
                u.rect(X0 + 16.0, 368.0, 200.0, 8.0, 4.0, p.line);
                let hc = if c.hunger < 0.4 { 0x4CAF50 } else if c.hunger < 0.7 { 0xF5A623 } else { 0xE4572E };
                u.rect(X0 + 16.0, 368.0, (200.0 * c.hunger).max(8.0), 8.0, 4.0, hc);
                u.text(X0 + 236.0, 338.0, 150.0, 22.0, &format!("{}: {}", t("Treats in the bag"), c.bag), p.text, 0, LEFT);
                u.text(X0 + 236.0, 360.0, 150.0, 20.0, "One every 1000 keys", p.sub, 1, LEFT);
                u.button(X0 + CWID - 16.0 - 100.0, 345.0, 100.0, "Feed", c.bag > 0 && c.hunger > 0.3, ID_FEED);
                // toys: click again to put it away
                u.rect(X0 + 16.0, 397.0, CWID - 32.0, 1.0, 0.0, p.line);
                u.text(X0 + 16.0, 406.0, 110.0, 32.0, "Toys", p.text, 2, LEFT);
                let mut tx = X0 + 120.0;
                for (k, name) in ["Ball", "Yarn"].iter().enumerate() {
                    tx += u.chip(tx, 406.0, name, info.toy == Some(k as u8), ID_TOY + k) + 8.0;
                }
                u.text(tx + 6.0, 406.0, X0 + CWID - tx - 22.0, 32.0, "It plays when you rest.", p.sub, 1, LEFT);
                u.card(X0, 460.0, CWID, 56.0);
                u.toggle(X0, 460.0, CWID, "Second pet", "A small friend sits next to the desk. It naps while you type.", c.buddy, ID_BUDDY);
                if c.buddy {
                    let pitch = CWID / 13.0;
                    for i in 0..SPECIES.len() {
                        let x = X0 + i as f32 * pitch;
                        u.tile(x, 526.0, pitch - 4.0, 42.0, c.buddy_species == i, ID_BUDDY_SPECIES + i);
                        let ic = render_icon(c, i, c.buddy_coat_of(i), (32.0 * d) as u32);
                        u.img(&ic, x + (pitch - 36.0) / 2.0, 531.0);
                    }
                    if own_coat(c.buddy_species) {
                        for i in 0..NCOATS {
                            let (a, b) = coat_pair(c, i);
                            u.swatch(X0 + 13.0 + i as f32 * 34.5, 590.0, 9.0, a, b, c.buddy_coat == i, ID_BUDDY_COAT + i);
                        }
                    }
                }
            }
            1 => {
                let k = coat_for(c, c.species, c.coat);
                u.section(64.0, "Pattern");
                let pats: Vec<_> = PAT_NAMES.iter().enumerate().map(|(i, s)| (s.to_string(), k.pat == PATS[i], ID_PAT + i)).collect();
                u.chips(88.0, &pats);
                u.section(138.0, "Custom colours");
                for (i, (name, col)) in ["Base", "Accent", "Patch", "Belly", "Eyes"].iter().zip([k.base, k.accent, k.extra, k.belly, k.eye]).enumerate() {
                    let x = X0 + i as f32 * 72.0;
                    let col = if col == NONE { k.base } else { col };
                    u.swatch(x + 24.0, 180.0, 16.0, col, col, false, ID_COLOR + i);
                    u.text(x, 202.0, 48.0, 18.0, name, p.sub, 1, CENTER);
                }
                u.text(X0 + 370.0, 166.0, CWID - 370.0, 28.0, "Edits a custom coat", p.sub, 1, LEFT);
                u.section(236.0, "Size");
                u.seg(X0, 260.0, CWID, &SIZES.map(|s| s.0), c.size, ID_SIZE);
                u.section(310.0, "Opacity");
                u.seg(X0, 334.0, CWID, &OPAC.map(|s| s.0), c.opac, ID_OPAC);
                u.section(384.0, "Outfits");
                let mut o: Vec<_> = OUTFITS.iter().enumerate().map(|(i, s)| (s.to_string(), c.outfit & (1 << i) != 0, ID_OUTFIT + i)).collect();
                o.push(("Seasonal".into(), c.seasonal, ID_SEASONAL));
                u.chips(408.0, &o);
            }
            2 => {
                u.section(64.0, "Theme");
                for i in 0..=THEME_CUSTOM {
                    let (x, y) = (X0 + (i % 4) as f32 * 128.0, 88.0 + (i / 4) as f32 * 102.0);
                    u.tile(x, y, 120.0, 92.0, c.kb_theme == i, ID_THEME + i);
                    mini_kb(&mut u, x + 12.0, y + 14.0, 96.0, i, c);
                    u.text(x, y + 56.0, 120.0, 28.0, theme_name(i), p.text, 0, CENTER);
                }
                u.section(306.0, "Custom colours");
                let pal = c.kb_pal();
                for (i, name) in ["Plate", "Keys", "Glow", "Mouse"].iter().enumerate() {
                    let x = X0 + i as f32 * 72.0;
                    u.swatch(x + 24.0, 348.0, 16.0, pal[i], pal[i], false, ID_KBCOLOR + i);
                    u.text(x, 370.0, 48.0, 18.0, name, p.sub, 1, CENTER);
                }
                u.button(X0 + 300.0, 330.0, 100.0, "Reset", false, ID_RESET_KB);
                u.text(X0, 410.0, CWID, 18.0, "Pick any colour to switch to the Custom theme. RGB animates while you type.", p.sub, 1, LEFT);
            }
            3 => {
                let vals = [c.follow, c.roam, c.perch, c.feather, c.tricks, c.music, c.auto_pw, c.weather, c.hide_fs, c.locked, c.privacy, c.green, info.autostart, c.sound];
                let cw = (CWID - 12.0) / 2.0;
                for col in 0..2 {
                    let x = X0 + col as f32 * (cw + 12.0);
                    u.card(x, 64.0, cw, 7.0 * 64.0);
                    for r in 0..7 {
                        let i = col * 7 + r;
                        let (id, t, ds) = TOGGLES[i];
                        u.toggle(x, 68.0 + r as f32 * 64.0, cw, t, ds, vals[i], id);
                    }
                }
            }
            4 => {
                u.card(X0, 64.0, CWID, 220.0);
                let (cx, cy) = (X0 + 120.0, 174.0);
                strk(&mut u.pm, u.t, oval(cx, cy, 78.0, 78.0), 12.0, mix(p.card, p.line, 0.9), 255);
                let (label, big, left) = match info.pomo {
                    Some((focus, left)) => {
                        let mins = ((if focus { FOCUS_MIN } else { REST_MIN }) * left).ceil();
                        (if focus { "Focus" } else { "Break" }, format!("{mins:.0} {}", t("min")), left)
                    }
                    None => ("Ready", format!("{FOCUS_MIN:.0} {}", t("min")), 1.0),
                };
                if info.pomo.is_some() && left > 0.0 {
                    let col = if info.pomo.is_some_and(|p| p.0) { p.acc } else { 0x4CAF50 };
                    strk(&mut u.pm, u.t, arc(cx, cy, 78.0, 0.0, 360.0 * left), 12.0, col, 255);
                }
                fill(&mut u.pm, u.t, oval(cx, cy - 4.0, 30.0, 27.0), 0xE4572E, 255);
                fill(&mut u.pm, u.t, oval(cx - 9.0, cy - 13.0, 7.0, 4.5), 0xFFFFFF, 90);
                fill(&mut u.pm, u.t, poly(&[(cx - 14.0, cy - 30.0), (cx, cy - 22.0), (cx + 14.0, cy - 30.0), (cx, cy - 36.0)], true), 0x4CAF50, 255);
                u.text(cx - 78.0, cy + 26.0, 156.0, 22.0, &big, p.text, 2, CENTER);
                u.text(X0 + 240.0, 92.0, CWID - 260.0, 30.0, &format!("Pomodoro  ·  {}", t(label)), p.text, 3, LEFT);
                u.text(X0 + 240.0, 128.0, CWID - 260.0, 20.0, &format!("{FOCUS_MIN:.0} {} {REST_MIN:.0} {}", t("min focus,"), t("min break.")), p.sub, 0, LEFT);
                u.text(X0 + 240.0, 150.0, CWID - 260.0, 20.0, "A tomato timer sits on the desk.", p.sub, 0, LEFT);
                u.text(X0 + 240.0, 170.0, CWID - 260.0, 20.0, "On breaks your pet holds a sign.", p.sub, 0, LEFT);
                u.button(X0 + 240.0, 214.0, 150.0, if info.pomo.is_some() { "Stop" } else { "Start focus" }, info.pomo.is_none(), ID_POMO);
                u.section(306.0, "Break reminder (when the timer is off)");
                u.seg(X0, 330.0, CWID, &BREAKS.map(|s| s.0), c.brk, ID_BREAK);
            }
            _ => {
                let (today, streak) = c.today_streak(info.day);
                let cards = [
                    (today.to_string(), "keys today"),
                    (format!("{}", c.peak), "peak WPM"),
                    (format!("{streak}"), if streak == 1 { "day streak" } else { "days streak" }),
                    (c.total.to_string(), "keys all time"),
                    (c.treats.to_string(), "treats eaten"),
                    ((1000 - c.total % 1000).to_string(), "keys to the next treat"),
                ];
                let cw = (CWID - 24.0) / 3.0;
                for (i, (big, small)) in cards.iter().enumerate() {
                    let (x, y) = (X0 + (i % 3) as f32 * (cw + 12.0), 64.0 + (i / 3) as f32 * 112.0);
                    u.card(x, y, cw, 100.0);
                    u.rect(x + 16.0, y + 18.0, 26.0, 4.0, 2.0, [p.acc, 0x5B8DEF, 0x4CAF50, 0x9B6CE6, 0xE4572E, 0xF5C518][i]);
                    u.text(x + 16.0, y + 30.0, cw - 32.0, 34.0, big, p.text, 4, LEFT);
                    u.text(x + 16.0, y + 66.0, cw - 32.0, 20.0, small, p.sub, 1, LEFT);
                }
                u.text(X0, 300.0, CWID, 20.0, "Only counts are stored, never which keys.", p.sub, 1, LEFT);
                u.button(X0, 336.0, 210.0, "Check for updates", false, ID_UPDATE);
                u.button(X0 + 222.0, 336.0, 160.0, "Quit Pawpal", false, ID_QUIT);
                u.section(396.0, "Language");
                u.seg(X0, 420.0, 280.0, &LANGS, c.tr as usize, ID_LANG);
                u.card(X0, 478.0, CWID, 56.0);
                u.toggle(X0, 478.0, CWID, "Automatic update checks", "Looks for a new version every 6 hours", c.auto_update, ID_AUTOUPD);
            }
        }
        if let Some(pk) = w.pick.clone() {
            // flatten the page (shapes and text) first, so the sheet covers its text too
            to_dib(&u, w.dib.0, w.dib.2, pw, ph, d);
            let src = std::slice::from_raw_parts(w.dib.2, (pw * ph * 4) as usize);
            for (o, s) in u.pm.data_mut().chunks_exact_mut(4).zip(src.chunks_exact(4)) { o.copy_from_slice(&[s[2], s[1], s[0], 255]); }
            u.texts.clear();
            picker(&mut u, &pk, w.dark);
        }
        // keyboard focus ring
        if let Some(f) = w.focus {
            if let Some(&((x, y, ww, hh), _)) = u.hits.get(f) {
                strk(&mut u.pm, u.t, rr(x - 2.0, y - 2.0, ww + 4.0, hh + 4.0, 10.0), 2.0, p.acc, 255);
            }
        }

        to_dib(&u, w.dib.0, w.dib.2, pw, ph, d);
        let dc = w.dib.0;
        w.hits = u.hits;
        let mut ps: PAINTSTRUCT = zeroed();
        let wdc = BeginPaint(w.h, &mut ps);
        BitBlt(wdc, 0, 0, pw, ph, dc, 0, 0, SRCCOPY);
        EndPaint(w.h, &ps);
    }
}

/// The colour picker: a sheet over the page with a colour square, a hue bar, presets and hex entry.
fn picker(u: &mut Ui, pk: &Pick, dark: bool) {
    let p = u.p;
    u.hits.clear(); // only the sheet is clickable
    fill(&mut u.pm, u.t, rr(0.0, 0.0, CW, CH, 0.0), 0x000000, if dark { 120 } else { 80 });
    fill(&mut u.pm, u.t, rr(PX - 1.0, PY + 3.0, PW + 2.0, PH + 3.0, 18.0), 0x000000, 40);
    u.rect(PX, PY, PW, PH, 16.0, p.card);
    u.text(PX + 24.0, PY + 18.0, 300.0, 30.0, "Pick a colour", p.text, 3, LEFT);
    let cur = hsv(pk.h, pk.s, pk.v);
    // colour square: the pure hue, white fading in from the left, black from the bottom
    u.hit(SVX, SVY, SVS, SVS, PK_SV);
    u.rect(SVX, SVY, SVS, SVS, 12.0, hsv(pk.h, 1.0, 1.0));
    let r = (SVX, SVY, SVS, SVS);
    u.grad(r, 12.0, (SVX, 0.0), (SVX + SVS, 0.0), vec![GradientStop::new(0.0, rgba(0xFFFFFF, 255)), GradientStop::new(1.0, rgba(0xFFFFFF, 0))]);
    u.grad(r, 12.0, (0.0, SVY), (0.0, SVY + SVS), vec![GradientStop::new(0.0, rgba(0, 0)), GradientStop::new(1.0, rgba(0, 255))]);
    strk(&mut u.pm, u.t, rr(SVX, SVY, SVS, SVS, 12.0), 1.0, 0x000000, 30);
    let (mx, my) = (SVX + pk.s * SVS, SVY + (1.0 - pk.v) * SVS);
    fill(&mut u.pm, u.t, oval(mx, my, 9.0, 9.0), cur, 255);
    strk(&mut u.pm, u.t, oval(mx, my, 9.0, 9.0), 3.0, 0xFFFFFF, 255);
    strk(&mut u.pm, u.t, oval(mx, my, 10.8, 10.8), 1.0, 0x000000, 70);
    // hue bar
    u.hit(HUX - 4.0, SVY, HUW + 8.0, SVS, PK_HUE);
    let stops = (0..=6).map(|i| GradientStop::new(i as f32 / 6.0, rgba(hsv(i as f32 * 60.0, 1.0, 1.0), 255))).collect();
    u.grad((HUX, SVY, HUW, SVS), HUW / 2.0, (0.0, SVY), (0.0, SVY + SVS), stops);
    let hy = SVY + pk.h / 360.0 * SVS;
    fill(&mut u.pm, u.t, rr(HUX - 3.0, hy - 5.0, HUW + 6.0, 10.0, 5.0), 0xFFFFFF, 255);
    strk(&mut u.pm, u.t, rr(HUX - 3.0, hy - 5.0, HUW + 6.0, 10.0, 5.0), 1.0, 0x000000, 70);
    // new over current; click current to go back to it
    let ink = |c: u32| if 0.3 * ((c >> 16) & 255) as f32 + 0.59 * ((c >> 8) & 255) as f32 + 0.11 * (c & 255) as f32 > 150.0 { 0x1C1C1F } else { 0xFFFFFF };
    u.rect(RX, SVY, RW, 92.0, 12.0, pk.orig);
    u.rect(RX, SVY, RW, 60.0, 12.0, cur);
    u.rect(RX, SVY + 46.0, RW, 14.0, 0.0, cur);
    strk(&mut u.pm, u.t, rr(RX, SVY, RW, 92.0, 12.0), 1.0, 0x000000, 30);
    u.text(RX + 12.0, SVY + 6.0, RW - 24.0, 20.0, "New", ink(cur), 1, LEFT);
    u.hit(RX, SVY + 60.0, RW, 32.0, PK_OLD);
    u.text(RX + 12.0, SVY + 60.0, RW - 24.0, 32.0, "Current", ink(pk.orig), 1, LEFT);
    // hex field: click, then type six hex digits
    let editing = pk.hex.is_some();
    let hov = u.hit(RX, SVY + 108.0, RW, 36.0, PK_HEX);
    u.rect(RX, SVY + 108.0, RW, 36.0, 10.0, if hov && !editing { p.hover } else { p.bg });
    strk(&mut u.pm, u.t, rr(RX + 0.5, SVY + 108.5, RW - 1.0, 35.0, 10.0), if editing { 2.0 } else { 1.0 }, if editing { p.acc } else { p.line }, 255);
    let hex = match &pk.hex { Some(s) => format!("#{s}|"), None => format!("#{cur:06X}") };
    u.text(RX + 14.0, SVY + 108.0, RW - 28.0, 36.0, &hex, p.text, 0, LEFT);
    // presets
    for (i, &c) in PRESETS.iter().enumerate() {
        let (cx, cy) = (RX + 17.0 + (i % 4) as f32 * 34.5, SVY + 172.0 + (i / 4) as f32 * 34.0);
        u.swatch(cx, cy, 12.0, c, c, c == cur, PK_PRESET + i);
    }
    u.button(PX + PW - 24.0 - 120.0, PY + PH - 60.0, 120.0, "Apply", true, PK_OK);
    u.button(PX + PW - 24.0 - 120.0 - 12.0 - 110.0, PY + PH - 60.0, 110.0, "Cancel", false, PK_CANCEL);
}

/// Pointer at (x, y) in logical px while dragging in the square (1) or the hue bar (2).
fn pick_drag(w: &mut Win, x: f32, y: f32) {
    let Some(pk) = w.pick.as_mut() else { return };
    let fy = ((y - SVY) / SVS).clamp(0.0, 1.0);
    if w.drag == 1 {
        pk.s = ((x - SVX) / SVS).clamp(0.0, 1.0);
        pk.v = 1.0 - fy;
    } else {
        pk.h = (fy * 360.0).min(359.9);
    }
    pk.hex = None;
}
/// A click in the picker sheet. Returns the colour command and value to apply, if any.
fn pick_click(w: &mut Win, id: usize) -> Option<(usize, u32)> {
    let pk = w.pick.as_mut()?;
    match id {
        PK_OK => {
            let v = hsv(pk.h, pk.s, pk.v);
            let id = pk.id;
            w.pick = None;
            return Some((id, v));
        }
        PK_CANCEL => w.pick = None,
        PK_OLD => { (pk.h, pk.s, pk.v) = to_hsv(pk.orig); pk.hex = None; }
        PK_HEX => pk.hex = Some(String::new()),
        _ if (PK_PRESET..PK_PRESET + PRESETS.len()).contains(&id) => { (pk.h, pk.s, pk.v) = to_hsv(PRESETS[id - PK_PRESET]); pk.hex = None; }
        _ => {}
    }
    None
}
unsafe fn pick_apply(h: HWND, r: Option<(usize, u32)>) {
    InvalidateRect(h, null(), 0);
    let Some((id, v)) = r else { return };
    let Some(cat) = with(|w| w.cat) else { return };
    PICKED.with(|p| p.set(Some(v)));
    crate::cmd(cat, id);
}

/// Pixels to the DIB, then text with GDI on top.
pub(crate) unsafe fn to_dib(u: &Ui, dc: HDC, bits: *mut u8, pw: i32, ph: i32, d: f32) {
    let dst = std::slice::from_raw_parts_mut(bits, (pw * ph * 4) as usize);
    for (o, s) in dst.chunks_exact_mut(4).zip(u.pm.data().chunks_exact(4)) {
        o[0] = s[2]; o[1] = s[1]; o[2] = s[0]; o[3] = 255;
    }
    SetBkMode(dc, TRANSPARENT as i32);
    for t in &u.texts {
        SelectObject(dc, u.fonts[t.f]);
        SetTextColor(dc, ((t.c & 0xFF) << 16) | (t.c & 0xFF00) | ((t.c >> 16) & 0xFF));
        let mut r = RECT { left: (t.r.0 * d) as i32, top: (t.r.1 * d) as i32, right: ((t.r.0 + t.r.2) * d) as i32, bottom: ((t.r.1 + t.r.3) * d) as i32 };
        let s = wide(&t.s);
        DrawTextW(dc, s.as_ptr(), s.len() as i32 - 1, &mut r, t.fmt);
    }
}

fn hit_at(w: &Win, lp: LPARAM) -> usize {
    let (x, y) = (((lp & 0xFFFF) as i16) as f32 / w.d, (((lp >> 16) & 0xFFFF) as i16) as f32 / w.d);
    w.hits.iter().rev().find(|((hx, hy, hw, hh), _)| x >= *hx && x < hx + hw && y >= *hy && y < hy + hh).map_or(0, |h| h.1)
}

unsafe fn activate(h: HWND, id: usize) {
    if with(|w| w.pick.is_some()) == Some(true) {
        let r = with(|w| pick_click(w, id)).flatten();
        pick_apply(h, r);
    } else if id >= NAV {
        with(|w| { w.page = id - NAV; w.focus = None; });
        InvalidateRect(h, null(), 0);
    } else if id != 0 {
        let Some(cat) = with(|w| w.cat) else { return };
        crate::cmd(cat, id); // never with our borrow held: cmd calls back into this window
    }
}

unsafe extern "system" fn proc_(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => {
            if with(paint).is_none() { return DefWindowProcW(h, m, wp, lp); }
            0
        }
        WM_ERASEBKGND => 1,
        WM_LBUTTONDOWN => {
            let dragging = with(|w| {
                let id = hit_at(w, lp);
                if w.pick.is_none() || !(id == PK_SV || id == PK_HUE) { return false; }
                w.drag = if id == PK_SV { 1 } else { 2 };
                pick_drag(w, ((lp & 0xFFFF) as i16) as f32 / w.d, (((lp >> 16) & 0xFFFF) as i16) as f32 / w.d);
                true
            });
            if dragging == Some(true) { SetCapture(h); InvalidateRect(h, null(), 0); }
            0
        }
        WM_MOUSEMOVE if with(|w| w.drag != 0) == Some(true) => {
            with(|w| pick_drag(w, ((lp & 0xFFFF) as i16) as f32 / w.d, (((lp >> 16) & 0xFFFF) as i16) as f32 / w.d));
            InvalidateRect(h, null(), 0);
            0
        }
        WM_CAPTURECHANGED => { with(|w| w.drag = 0); 0 }
        WM_MOUSEMOVE => {
            let ch = with(|w| {
                let id = hit_at(w, lp);
                let ch = id != w.hover;
                w.hover = id;
                ch
            });
            if ch == Some(true) {
                InvalidateRect(h, null(), 0);
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
            }
            0
        }
        WM_MOUSELEAVE => {
            with(|w| w.hover = 0);
            InvalidateRect(h, null(), 0);
            0
        }
        WM_SETCURSOR if (lp & 0xFFFF) as u32 == HTCLIENT => {
            let hand = with(|w| w.hover != 0).unwrap_or(false);
            SetCursor(LoadCursorW(null_mut(), if hand { IDC_HAND } else { IDC_ARROW }));
            1
        }
        WM_LBUTTONUP => {
            if with(|w| w.drag != 0) == Some(true) { ReleaseCapture(); return 0; }
            let id = with(|w| { w.focus = None; hit_at(w, lp) }).unwrap_or(0);
            activate(h, id);
            0
        }
        WM_CHAR if with(|w| w.pick.as_ref().is_some_and(|p| p.hex.is_some())) == Some(true) => {
            // typing a hex colour
            let ch = char::from_u32(wp as u32).unwrap_or('\0');
            with(|w| {
                let Some(pk) = w.pick.as_mut() else { return };
                let Some(hex) = pk.hex.as_mut() else { return };
                if ch == '\u{8}' { hex.pop(); } else if ch.is_ascii_hexdigit() && hex.len() < 6 { hex.push(ch.to_ascii_uppercase()); }
                if hex.len() == 6 { if let Ok(v) = u32::from_str_radix(hex, 16) { (pk.h, pk.s, pk.v) = to_hsv(v); } }
            });
            InvalidateRect(h, null(), 0);
            0
        }
        WM_KEYDOWN if with(|w| w.pick.is_some()) == Some(true) => {
            let r = match wp as u16 {
                0x1B => with(|w| pick_click(w, PK_CANCEL)).flatten(),
                0x0D => with(|w| pick_click(w, PK_OK)).flatten(),
                _ => return 0,
            };
            pick_apply(h, r);
            0
        }
        WM_KEYDOWN => {
            match wp as u16 {
                0x1B => { DestroyWindow(h); }
                0x09 => {
                    let back = GetKeyState(VK_SHIFT as i32) < 0;
                    with(|w| {
                        let n = w.hits.len().max(1);
                        w.focus = Some(match w.focus { None => if back { n - 1 } else { 0 }, Some(f) => if back { (f + n - 1) % n } else { (f + 1) % n } });
                    });
                    InvalidateRect(h, null(), 0);
                }
                0x0D | 0x20 => {
                    let id = with(|w| w.focus.and_then(|f| w.hits.get(f)).map_or(0, |h| h.1)).unwrap_or(0);
                    activate(h, id);
                }
                0x21 | 0x22 => {
                    // Page Up / Page Down switch pages
                    with(|w| { w.page = (w.page + if wp == 0x22 { 1 } else { PAGES.len() - 1 }) % PAGES.len(); w.focus = None; });
                    InvalidateRect(h, null(), 0);
                }
                _ => {}
            }
            0
        }
        WM_SETTINGCHANGE => {
            let dark = dark_mode();
            if with(|w| { let ch = w.dark != dark; w.dark = dark; ch }) == Some(true) {
                style_frame(h, dark);
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_CLOSE => { DestroyWindow(h); 0 }
        WM_DESTROY => {
            if let Some(w) = WIN.with(|w| w.borrow_mut().take()) {
                for f in w.fonts { DeleteObject(f); }
                for i in w.icons { if !i.is_null() { DestroyIcon(i); } }
                if !w.dib.1.is_null() { DeleteObject(w.dib.1); }
                if !w.dib.0.is_null() { DeleteDC(w.dib.0); }
            }
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Renders every page (light and dark) to $PAWPAL_PREVIEW/settings_*.png.
    #[test]
    fn settings_preview() {
        let Ok(dir) = std::env::var("PAWPAL_PREVIEW") else { return };
        unsafe {
            let d = 1.25;
            let fonts = [font(14.0 * d, 400), font(12.0 * d, 400), font(14.0 * d, 600), font(22.0 * d, 600), font(26.0 * d, 600)];
            let mut cfg = Cfg::default();
            cfg.coat = 1;
            cfg.buddy = true;
            cfg.buddy_coat = 8;
            cfg.total = 48_210;
            cfg.peak = 96;
            cfg.treats = 48;
            let info = Info { cfg, autostart: true, pomo: Some((true, 0.62)), day: today(), toy: Some(1), brk: false };
            for (page, dark) in [(0, false), (1, false), (2, false), (3, false), (4, true), (5, true), (0, true), (9, false), (9, true)] {
                let pick = (page == 9).then(|| { let (h, s, v) = to_hsv(0xE8B07A); Pick { id: ID_COLOR, orig: 0x8A5A2B, h, s, v, hex: None } });
                let page = page % 9;
                let mut w = Win { h: null_mut(), cat: null_mut(), d, page, info: info.clone(), dark, hits: vec![], hover: 0, focus: None, fonts, dib: (null_mut(), null_mut(), null_mut(), 0, 0), pick: pick.clone(), drag: 0, icons: [null_mut(); 2], icon_of: (0, 0) };
                paint(&mut w);
                let (pw, ph) = (w.dib.3 as u32, w.dib.4 as u32);
                let src = std::slice::from_raw_parts(w.dib.2, (pw * ph * 4) as usize);
                let mut pm = Pixmap::new(pw, ph).unwrap();
                for (o, s) in pm.data_mut().chunks_exact_mut(4).zip(src.chunks_exact(4)) { o.copy_from_slice(&[s[2], s[1], s[0], 255]); }
                let name = if pick.is_some() { "picker".to_string() } else { page.to_string() };
                pm.save_png(format!("{dir}/settings_{name}{}.png", if dark { "_dark" } else { "" })).unwrap();
            }
        }
    }
    #[test]
    fn hsv_round_trip() {
        for c in [0x000000, 0xFFFFFF, 0xE8B07A, 0x3A6EA5, 0x4CAF50, 0xFF0000, 0x00FF00, 0x0000FF, 0x7F7F7F] {
            let (h, s, v) = to_hsv(c);
            assert_eq!(hsv(h, s, v), c, "{c:06X}");
        }
    }
}
