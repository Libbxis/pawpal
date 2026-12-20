//! Settings window, custom drawn: a sidebar with a live preview, pages of cards, tiles,
//! swatches and switches. Shapes are drawn with tiny-skia, text with GDI (ClearType) on top.
//! Every clickable item carries a command id, so changes go through the same `crate::cmd`
//! as the right-click menu. Follows the Windows light/dark setting.
use crate::cfg::*;
use crate::draw::{arc, coat_for, draw_desk, fill, hue, kb_base, mix, oval, poly, render_icon, rr, strk, PATS, PAT_NAMES};
use crate::state::{St, W, H};
use crate::i18n::{t, LANGS};
use crate::sys::{dark_mode, style_frame, wide};
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use tiny_skia::{Pixmap, PixmapPaint, Transform};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::{GetKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_SHIFT}, WindowsAndMessaging::*},
};

const CW: f32 = 780.0; // client size, logical px
const CH: f32 = 560.0;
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
    (ID_BUDDY, "Second pet", "A friend that naps while you type"),
];

#[derive(Clone, Copy)]
struct Pal { bg: u32, side: u32, card: u32, line: u32, text: u32, sub: u32, acc: u32, acc_text: u32, hover: u32 }
const LIGHT: Pal = Pal { bg: 0xF6F6F8, side: 0xEDEDF1, card: 0xFFFFFF, line: 0xE2E2E8, text: 0x1C1C1F, sub: 0x6E6E76, acc: 0xEE7B3A, acc_text: 0xFFFFFF, hover: 0xF0F0F4 };
const DARK: Pal = Pal { bg: 0x1D1E21, side: 0x17181A, card: 0x28292D, line: 0x36373C, text: 0xF1F1F4, sub: 0x9C9CA4, acc: 0xF08A4B, acc_text: 0x1D1E21, hover: 0x313237 };

/// What the window shows; set by `sync`.
#[derive(Clone)]
pub struct Info { pub cfg: Cfg, pub autostart: bool, pub pomo: Option<(bool, f32)>, pub day: i32 }

struct Txt { r: (f32, f32, f32, f32), s: String, c: u32, f: usize, fmt: u32 }
struct Win {
    h: HWND, cat: HWND, d: f32, page: usize, info: Info, dark: bool,
    hits: Vec<((f32, f32, f32, f32), usize)>, hover: usize, focus: Option<usize>,
    fonts: [HFONT; 5], dib: (HDC, HBITMAP, *mut u8, i32, i32),
}
thread_local! { static WIN: RefCell<Option<Win>> = const { RefCell::new(None) }; }

pub fn hwnd() -> HWND { WIN.with(|w| w.borrow().as_ref().map_or(null_mut(), |w| w.h)) }
fn with<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> { WIN.with(|w| w.try_borrow_mut().ok()?.as_mut().map(f)) }

unsafe fn font(px: f32, weight: i32) -> HFONT {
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
    }));
    let h = CreateWindowExW(WS_EX_APPWINDOW, cls.as_ptr(), wide("Pawpal").as_ptr(), style,
        CW_USEDEFAULT, CW_USEDEFAULT, r.right - r.left, r.bottom - r.top, null_mut(), null_mut(), inst, null());
    if h.is_null() { WIN.with(|w| *w.borrow_mut() = None); return; }
    with(|w| w.h = h);
    style_frame(h, dark);
    ShowWindow(h, SW_SHOWNORMAL);
    SetForegroundWindow(h);
}

/// Show the current settings (after any change from the menu, a hotkey or here).
pub fn sync(info: Info) {
    let h = with(|w| { w.info = info; w.h });
    if let Some(h) = h { unsafe { InvalidateRect(h, null(), 0); } }
}
/// Once a second while open: only the focus page shows a running clock.
pub fn tick(pomo: Option<(bool, f32)>) {
    if let Some(h) = with(|w| { let ch = w.page == 4 && w.info.pomo.is_some(); w.info.pomo = pomo; (ch || pomo.is_some() && w.page == 4).then_some(w.h) }).flatten() {
        unsafe { InvalidateRect(h, null(), 0); }
    }
}

// ---------- painting ----------
struct Ui<'a> {
    pm: Pixmap, t: Transform, p: Pal, texts: Vec<Txt>, hits: Vec<((f32, f32, f32, f32), usize)>, hover: usize, dc: HDC, fonts: &'a [HFONT; 5], d: f32,
}
const LEFT: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
const CENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
const WM_MOUSELEAVE: u32 = 0x02A3;

impl Ui<'_> {
    /// Text is translated here, so callers pass the English words.
    fn text(&mut self, x: f32, y: f32, w: f32, h: f32, s: &str, c: u32, f: usize, fmt: u32) { self.texts.push(Txt { r: (x, y, w, h), s: t(s).into(), c, f, fmt }); }
    fn tw(&self, s: &str, f: usize) -> f32 {
        unsafe {
            SelectObject(self.dc, self.fonts[f]);
            let w = wide(t(s));
            let mut sz: SIZE = zeroed();
            GetTextExtentPoint32W(self.dc, w.as_ptr(), w.len() as i32 - 1, &mut sz);
            sz.cx as f32 / self.d
        }
    }
    fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, id: usize) -> bool { self.hits.push(((x, y, w, h), id)); self.hover == id }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) { fill(&mut self.pm, self.t, rr(x, y, w, h, r), c, 255); }
    fn card(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let (card, line) = (self.p.card, self.p.line);
        fill(&mut self.pm, self.t, rr(x, y + 1.0, w, h, 12.0), 0x000000, 10);
        self.rect(x, y, w, h, 12.0, card);
        strk(&mut self.pm, self.t, rr(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 12.0), 1.0, line, 255);
    }
    fn section(&mut self, y: f32, s: &str) { let c = self.p.sub; self.text(X0, y, CWID, 18.0, s, c, 2, LEFT); }
    fn chip(&mut self, x: f32, y: f32, s: &str, on: bool, id: usize) -> f32 {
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
    fn chips(&mut self, y0: f32, items: &[(String, bool, usize)]) {
        let (mut x, mut y) = (X0, y0);
        for (s, on, id) in items {
            if x + self.tw(s, 0) + 30.0 > X0 + CWID { x = X0; y += 40.0; }
            x += self.chip(x, y, s, *on, *id) + 8.0;
        }
    }
    /// Segmented control: equal parts on a sunken track.
    fn seg(&mut self, x: f32, y: f32, w: f32, items: &[&str], sel: usize, id0: usize) {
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
    fn switch(&mut self, x: f32, y: f32, on: bool) {
        let p = self.p;
        self.rect(x, y, 40.0, 22.0, 11.0, if on { p.acc } else { mix(p.line, p.sub, 0.35) });
        let kx = if on { x + 29.0 } else { x + 11.0 };
        fill(&mut self.pm, self.t, oval(kx, y + 12.0, 8.5, 8.5), 0x000000, 30);
        fill(&mut self.pm, self.t, oval(kx, y + 11.0, 8.5, 8.5), 0xFFFFFF, 255);
    }
    fn toggle(&mut self, x: f32, y: f32, w: f32, title: &str, desc: &str, on: bool, id: usize) {
        let hov = self.hit(x, y, w, 56.0, id);
        let p = self.p;
        if hov { self.rect(x + 4.0, y + 4.0, w - 8.0, 48.0, 8.0, p.hover); }
        self.text(x + 16.0, y + 9.0, w - 80.0, 20.0, title, p.text, 0, LEFT);
        self.text(x + 16.0, y + 28.0, w - 80.0, 18.0, desc, p.sub, 1, LEFT);
        self.switch(x + w - 56.0, y + 17.0, on);
    }
    fn button(&mut self, x: f32, y: f32, w: f32, s: &str, primary: bool, id: usize) {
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
    fn swatch(&mut self, cx: f32, cy: f32, r: f32, a: u32, b: u32, on: bool, id: usize) {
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
    fn tile(&mut self, x: f32, y: f32, w: f32, h: f32, on: bool, id: usize) {
        let hov = self.hit(x, y, w, h, id);
        let p = self.p;
        self.rect(x, y, w, h, 12.0, if on { mix(p.card, p.acc, 0.10) } else if hov { p.hover } else { p.card });
        strk(&mut self.pm, self.t, rr(x + 0.75, y + 0.75, w - 1.5, h - 1.5, 12.0), if on { 2.0 } else { 1.0 }, if on { p.acc } else { p.line }, 255);
    }
    fn img(&mut self, pm: &Pixmap, x: f32, y: f32) {
        self.pm.draw_pixmap((x * self.d) as i32, (y * self.d) as i32, pm.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
}

fn coat_pair(cfg: &Cfg, i: usize) -> (u32, u32) {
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
        let (px, py, pww, phh) = (12.0, 350.0, SIDE - 24.0, 194.0);
        u.rect(px, py, pww, phh, 14.0, mix(p.card, p.acc, 0.08));
        let pv = preview(&info, pww - 16.0, phh - 34.0, d);
        let (iw, ih) = (pv.width() as f32 / d, pv.height() as f32 / d);
        u.img(&pv, px + (pww - iw) / 2.0, py + 8.0 + (phh - 34.0 - ih) / 2.0);
        let name = if c.species == crate::draw::FROG { "Frog".to_string() } else { format!("{} {}", t(coat_name(c.coat)), t(SPECIES[c.species]).to_lowercase()) };
        u.text(px, py + phh - 28.0, pww, 20.0, &name, p.sub, 1, CENTER);

        // page
        let title = ["Your pet", "Look", "Keyboard", "Behaviour", "Focus", "General"][w.page];
        u.text(X0, 18.0, CWID, 32.0, title, p.text, 3, LEFT);
        match w.page {
            0 => {
                u.section(64.0, "Animal");
                for (i, sp) in SPECIES.iter().enumerate() {
                    let x = X0 + i as f32 * 100.0;
                    u.tile(x, 88.0, 92.0, 104.0, c.species == i, ID_SPECIES + i);
                    let ic = render_icon(c, i, c.coat, (58.0 * d) as u32);
                    u.img(&ic, x + 17.0, 96.0);
                    u.text(x, 160.0, 92.0, 22.0, sp, p.text, 0, CENTER);
                }
                if c.species != crate::draw::FROG {
                    u.section(210.0, &format!("{}  ·  {}", t("Coat"), t(coat_name(c.coat))));
                    for i in 0..NCOATS {
                        let (a, b) = coat_pair(c, i);
                        u.swatch(X0 + 16.0 + i as f32 * 34.5, 252.0, 12.0, a, b, c.coat == i, ID_COAT + i);
                    }
                    u.text(X0, 274.0, CWID, 18.0, "The last three are custom coats: change them on the Look page.", p.sub, 1, LEFT);
                }
                u.card(X0, 306.0, CWID, 56.0);
                u.toggle(X0, 306.0, CWID, "Second pet", "A small friend sits next to the desk. It naps while you type.", c.buddy, ID_BUDDY);
                if c.buddy {
                    u.section(376.0, "Friend");
                    for (i, sp) in SPECIES.iter().enumerate() {
                        let x = X0 + i as f32 * 76.0;
                        u.tile(x, 400.0, 68.0, 76.0, c.buddy_species == i, ID_BUDDY_SPECIES + i);
                        let ic = render_icon(c, i, c.buddy_coat, (40.0 * d) as u32);
                        u.img(&ic, x + 14.0, 404.0);
                        u.text(x, 448.0, 68.0, 20.0, sp, p.text, 1, CENTER);
                    }
                    if c.buddy_species != crate::draw::FROG {
                        for i in 0..NCOATS {
                            let (a, b) = coat_pair(c, i);
                            u.swatch(X0 + 16.0 + i as f32 * 34.5, 504.0, 12.0, a, b, c.buddy_coat == i, ID_BUDDY_COAT + i);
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
                let vals = [c.follow, c.roam, c.perch, c.feather, c.tricks, c.music, c.auto_pw, c.weather, c.hide_fs, c.locked, c.privacy, c.green, info.autostart, c.buddy];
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
            }
        }
        // keyboard focus ring
        if let Some(f) = w.focus {
            if let Some(&((x, y, ww, hh), _)) = u.hits.get(f) {
                strk(&mut u.pm, u.t, rr(x - 2.0, y - 2.0, ww + 4.0, hh + 4.0, 10.0), 2.0, p.acc, 255);
            }
        }

        // pixels to the DIB, then text with GDI on top, then to the window
        let dst = std::slice::from_raw_parts_mut(w.dib.2, (pw * ph * 4) as usize);
        for (o, s) in dst.chunks_exact_mut(4).zip(u.pm.data().chunks_exact(4)) {
            o[0] = s[2]; o[1] = s[1]; o[2] = s[0]; o[3] = 255;
        }
        let dc = w.dib.0;
        SetBkMode(dc, TRANSPARENT as i32);
        for t in &u.texts {
            SelectObject(dc, w.fonts[t.f]);
            SetTextColor(dc, ((t.c & 0xFF) << 16) | (t.c & 0xFF00) | ((t.c >> 16) & 0xFF));
            let mut r = RECT { left: (t.r.0 * d) as i32, top: (t.r.1 * d) as i32, right: ((t.r.0 + t.r.2) * d) as i32, bottom: ((t.r.1 + t.r.3) * d) as i32 };
            let s = wide(&t.s);
            DrawTextW(dc, s.as_ptr(), s.len() as i32 - 1, &mut r, t.fmt);
        }
        w.hits = u.hits;
        let mut ps: PAINTSTRUCT = zeroed();
        let wdc = BeginPaint(w.h, &mut ps);
        BitBlt(wdc, 0, 0, pw, ph, dc, 0, 0, SRCCOPY);
        EndPaint(w.h, &ps);
    }
}

fn hit_at(w: &Win, lp: LPARAM) -> usize {
    let (x, y) = (((lp & 0xFFFF) as i16) as f32 / w.d, (((lp >> 16) & 0xFFFF) as i16) as f32 / w.d);
    w.hits.iter().rev().find(|((hx, hy, hw, hh), _)| x >= *hx && x < hx + hw && y >= *hy && y < hy + hh).map_or(0, |h| h.1)
}

unsafe fn activate(h: HWND, id: usize) {
    if id >= NAV {
        with(|w| { w.page = id - NAV; w.focus = None; });
        InvalidateRect(h, null(), 0);
    } else if id != 0 {
        let Some(cat) = with(|w| w.cat) else { return };
        crate::cmd(cat, id); // never with our borrow held: cmd may open a colour dialog
    }
}

unsafe extern "system" fn proc_(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => {
            if with(paint).is_none() { return DefWindowProcW(h, m, wp, lp); }
            0
        }
        WM_ERASEBKGND => 1,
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
            let id = with(|w| { w.focus = None; hit_at(w, lp) }).unwrap_or(0);
            activate(h, id);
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
            let info = Info { cfg, autostart: true, pomo: Some((true, 0.62)), day: today() };
            for (page, dark) in [(0, false), (1, false), (2, false), (3, false), (4, true), (5, true), (0, true)] {
                let mut w = Win { h: null_mut(), cat: null_mut(), d, page, info: info.clone(), dark, hits: vec![], hover: 0, focus: None, fonts, dib: (null_mut(), null_mut(), null_mut(), 0, 0) };
                paint(&mut w);
                let (pw, ph) = (w.dib.3 as u32, w.dib.4 as u32);
                let src = std::slice::from_raw_parts(w.dib.2, (pw * ph * 4) as usize);
                let mut pm = Pixmap::new(pw, ph).unwrap();
                for (o, s) in pm.data_mut().chunks_exact_mut(4).zip(src.chunks_exact(4)) { o.copy_from_slice(&[s[2], s[1], s[0], 255]); }
                pm.save_png(format!("{dir}/settings_{page}{}.png", if dark { "_dark" } else { "" })).unwrap();
            }
        }
    }
}
