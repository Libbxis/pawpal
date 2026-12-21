//! The right-click menu: a small card drawn like the settings window, with the animal and coat pickers,
//! quick actions and outfits on one surface. Every item is a command id for `crate::cmd`. Picking an
//! animal, coat or outfit keeps it open so you can try things; anything else closes it.
use crate::cfg::*;
use crate::draw::{arc, fill, mix, oval, own_coat, poly, render_icon, rr, strk};
use crate::i18n::t;
use crate::settings::{coat_pair, font, to_dib, Info, Pal, Ui, CENTER, DARK, LEFT, LIGHT, WM_MOUSELEAVE};
use crate::sys::{dark_mode, style_frame, wide};
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use tiny_skia::{Pixmap, Transform};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT}, WindowsAndMessaging::*},
};

const MW: f32 = 300.0; // width, logical px
const PAD: f32 = 10.0;
const MAXH: f32 = 640.0;

struct Menu {
    h: HWND, cat: HWND, d: f32, info: Info, dark: bool, hover: usize,
    hits: Vec<((f32, f32, f32, f32), usize)>, fonts: [HFONT; 5], dc: HDC,
}
thread_local! { static MENU: RefCell<Option<Menu>> = const { RefCell::new(None) }; }
fn with<R>(f: impl FnOnce(&mut Menu) -> R) -> Option<R> { MENU.with(|m| m.try_borrow_mut().ok()?.as_mut().map(f)) }

/// Ids that leave the menu open after a click.
fn stays_open(id: usize) -> bool {
    matches!(id, ID_SPECIES..=SP_END | ID_COAT..=114 | ID_OUTFIT..=406 | ID_SEASONAL | ID_LOCK | ID_PRIV)
}

/// Lays out and draws the whole menu; returns it with the height it used, in logical px.
fn build<'a>(info: &Info, hover: usize, d: f32, p: Pal, fonts: &'a [HFONT; 5], dc: HDC) -> (Ui<'a>, f32) {
    let c = &info.cfg;
    let pm = Pixmap::new((MW * d).ceil() as u32, (MAXH * d).ceil() as u32).expect("menu pixmap");
    let mut u = Ui { pm, t: Transform::from_scale(d, d), p, texts: vec![], hits: vec![], hover, dc, fonts, d };
    u.rect(0.0, 0.0, MW, MAXH, 0.0, p.card);
    let inner = MW - 2.0 * PAD;
    let mut y = PAD;

    // header: the pet, its name, hunger and treats
    u.rect(PAD, y, inner, 60.0, 12.0, mix(p.card, p.acc, 0.10));
    let head = render_icon(c, c.species, c.coat, (42.0 * d) as u32);
    u.img(&head, PAD + 8.0, y + 9.0);
    let name = if own_coat(c.species) { format!("{} {}", t(coat_name(c.coat)), t(SPECIES[c.species]).to_lowercase()) } else { t(SPECIES[c.species]).to_string() };
    u.text(PAD + 60.0, y + 9.0, inner - 68.0, 22.0, &name, p.text, 2, LEFT);
    let lw = u.tw("Hunger", 1) + 8.0;
    u.text(PAD + 60.0, y + 33.0, lw, 18.0, "Hunger", p.sub, 1, LEFT);
    let bx = PAD + 60.0 + lw;
    u.rect(bx, y + 39.0, 64.0, 6.0, 3.0, p.line);
    let hc = if c.hunger < 0.4 { 0x4CAF50 } else if c.hunger < 0.7 { 0xF5A623 } else { 0xE4572E };
    u.rect(bx, y + 39.0, (64.0 * c.hunger).max(6.0), 6.0, 3.0, hc);
    u.text(bx + 74.0, y + 33.0, inner - (bx + 74.0 - PAD), 18.0, &format!("{}: {}", t("Treats"), c.bag), p.sub, 1, LEFT);
    y += 60.0 + 10.0;

    // animals: the hovered one's name shows in the label
    let hov_sp = (ID_SPECIES..=SP_END).contains(&hover).then(|| hover - ID_SPECIES).unwrap_or(c.species);
    u.text(PAD + 2.0, y, inner, 18.0, &format!("{}  ·  {}", t("Animal"), t(SPECIES[hov_sp])), p.sub, 1, LEFT);
    y += 20.0;
    let cell = inner / 7.0;
    for i in 0..SPECIES.len() {
        let (x, yy) = (PAD + (i % 7) as f32 * cell, y + (i / 7) as f32 * cell);
        u.tile(x + 2.0, yy + 2.0, cell - 4.0, cell - 4.0, c.species == i, ID_SPECIES + i);
        let ic = render_icon(c, i, c.coat_of(i), ((cell - 12.0) * d) as u32);
        let iw = ic.width() as f32 / d;
        u.img(&ic, x + (cell - iw) / 2.0, yy + (cell - iw) / 2.0);
    }
    y += 2.0 * cell + 8.0;

    if own_coat(c.species) {
        let hov_coat = (ID_COAT..ID_COAT + NCOATS).contains(&hover).then(|| hover - ID_COAT).unwrap_or(c.coat);
        u.text(PAD + 2.0, y, inner, 18.0, &format!("{}  ·  {}", t("Coat"), t(coat_name(hov_coat))), p.sub, 1, LEFT);
        y += 22.0;
        let pitch = inner / NCOATS as f32;
        for i in 0..NCOATS {
            let (a, b) = coat_pair(c, i);
            u.swatch(PAD + pitch * (i as f32 + 0.5), y + 9.0, 7.0, a, b, c.coat == i, ID_COAT + i);
        }
        y += 28.0;
    }
    u.rect(PAD, y, inner, 1.0, 0.0, p.line);
    y += 10.0;

    // quick actions
    let on = [false, info.toy == Some(0), info.toy == Some(1), info.pomo.is_some(), c.locked, c.privacy];
    let acts = [(ID_FEED, "Feed"), (ID_TOY, "Ball"), (ID_TOY + 1, "Yarn"), (ID_POMO, "Focus"), (ID_LOCK, "Lock"), (ID_PRIV, "Privacy")];
    let (tw, th) = ((inner - 16.0) / 3.0, 56.0);
    for (k, (id, label)) in acts.iter().enumerate() {
        let (x, yy) = (PAD + (k % 3) as f32 * (tw + 8.0), y + (k / 3) as f32 * (th + 8.0));
        let enabled = *id != ID_FEED || c.bag > 0;
        if enabled {
            u.tile(x, yy, tw, th, on[k], *id);
        } else {
            u.rect(x, yy, tw, th, 12.0, mix(p.card, p.line, 0.3));
        }
        let col = if on[k] { p.acc } else if enabled { p.text } else { mix(p.sub, p.card, 0.4) };
        glyph(&mut u, k, x + tw / 2.0, yy + 20.0, col);
        let s = if *id == ID_FEED { format!("{} ({})", t("Feed"), c.bag) } else { t(label).to_string() };
        u.text(x, yy + 34.0, tw, 18.0, &s, if enabled { p.text } else { p.sub }, 1, CENTER);
    }
    y += 2.0 * th + 8.0 + 12.0;

    // outfits
    u.text(PAD + 2.0, y, inner, 18.0, "Outfit", p.sub, 1, LEFT);
    y += 22.0;
    let mut chips: Vec<(String, bool, usize)> = OUTFITS.iter().enumerate().map(|(i, s)| (t(s).to_string(), c.outfit & (1 << i) != 0, ID_OUTFIT + i)).collect();
    chips.push((t("Seasonal").to_string(), c.seasonal, ID_SEASONAL));
    // each chip as wide as its words, wrapping to a new row when full
    let ch = 28.0;
    let (mut x, mut yy) = (PAD, y);
    for (s, sel, id) in chips.iter() {
        let cw = u.tw(s, 1) + 22.0;
        if x + cw > PAD + inner { x = PAD; yy += ch + 6.0; }
        let hov = u.hit(x, yy, cw, ch, *id);
        if *sel {
            u.rect(x, yy, cw, ch, 14.0, p.acc);
        } else {
            u.rect(x, yy, cw, ch, 14.0, if hov { p.hover } else { p.card });
            strk(&mut u.pm, u.t, rr(x + 0.5, yy + 0.5, cw - 1.0, ch - 1.0, 14.0), 1.0, if hov { mix(p.line, p.acc, 0.5) } else { p.line }, 255);
        }
        u.text(x, yy, cw, ch, s, if *sel { p.acc_text } else { p.text }, 1, CENTER);
        x += cw + 6.0;
    }
    y = yy + ch + 12.0;
    u.rect(PAD, y, inner, 1.0, 0.0, p.line);
    y += 6.0;

    // rows
    let mut rows = vec![];
    if info.brk { rows.push((ID_DISMISS, "Dismiss break reminder", p.text)); }
    rows.push((ID_SETTINGS, "Settings…", p.text));
    rows.push((ID_QUIT, "Quit Pawpal", 0xE4572E));
    for (id, s, col) in rows {
        if u.hit(PAD, y, inner, 34.0, id) { u.rect(PAD, y, inner, 34.0, 8.0, p.hover); }
        u.text(PAD + 12.0, y, inner - 24.0, 34.0, s, col, 0, LEFT);
        y += 36.0;
    }
    (u, y + PAD - 4.0)
}

/// Little line icons for the quick actions.
fn glyph(u: &mut Ui, k: usize, cx: f32, cy: f32, c: u32) {
    let (pm, t) = (&mut u.pm, u.t);
    match k {
        0 => { // fish treat
            fill(pm, t, oval(cx - 2.0, cy, 7.5, 4.8), c, 255);
            fill(pm, t, poly(&[(cx + 3.5, cy), (cx + 10.0, cy - 5.5), (cx + 10.0, cy + 5.5)], true), c, 255);
        }
        1 => { // ball
            fill(pm, t, oval(cx, cy, 8.5, 8.5), 0xE4572E, 255);
            strk(pm, t, arc(cx, cy - 12.0, 13.0, 142.0, 218.0), 2.2, 0xFFFFFF, 255);
            fill(pm, t, oval(cx + 3.0, cy - 3.5, 1.8, 1.8), 0xFFD23F, 255);
        }
        2 => { // yarn
            fill(pm, t, oval(cx, cy, 8.5, 8.5), 0xC77DFF, 255);
            for dx in [-12.0, -8.5, -5.0] { strk(pm, t, arc(cx + dx, cy, 11.0, 42.0, 138.0), 1.1, 0x8A4FBF, 230); }
            strk(pm, t, arc(cx, cy + 12.0, 13.0, -36.0, 36.0), 1.1, 0x8A4FBF, 230);
        }
        3 => { // timer
            strk(pm, t, oval(cx, cy + 1.0, 8.0, 8.0), 1.8, c, 255);
            strk(pm, t, poly(&[(cx, cy - 3.5), (cx, cy + 1.0), (cx + 3.5, cy + 3.0)], false), 1.8, c, 255);
            strk(pm, t, poly(&[(cx - 2.5, cy - 9.5), (cx + 2.5, cy - 9.5)], false), 1.8, c, 255);
        }
        4 => { // lock
            strk(pm, t, arc(cx, cy - 2.0, 4.5, 180.0, 360.0), 1.8, c, 255);
            strk(pm, t, poly(&[(cx - 4.5, cy - 2.0), (cx - 4.5, cy)], false), 1.8, c, 255);
            strk(pm, t, poly(&[(cx + 4.5, cy - 2.0), (cx + 4.5, cy)], false), 1.8, c, 255);
            fill(pm, t, rr(cx - 7.0, cy, 14.0, 10.0, 2.5), c, 255);
        }
        _ => { // eye with a slash
            strk(pm, t, oval(cx, cy, 9.0, 5.5), 1.6, c, 255);
            fill(pm, t, oval(cx, cy, 2.6, 2.6), c, 255);
            strk(pm, t, poly(&[(cx - 8.0, cy + 7.0), (cx + 8.0, cy - 7.0)], false), 1.6, c, 255);
        }
    }
}

/// Opens the menu at the cursor (above it when there is no room below).
pub unsafe fn open(cat: HWND, d: f32, info: Info) {
    close();
    let inst = GetModuleHandleW(null());
    let cls = wide("PawpalMenu");
    let wc = WNDCLASSW {
        style: CS_DROPSHADOW, lpfnWndProc: Some(proc_), hInstance: inst, lpszClassName: cls.as_ptr(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW), ..zeroed()
    };
    RegisterClassW(&wc); // fails harmlessly once registered
    let fonts = [font(14.0 * d, 400), font(12.0 * d, 400), font(14.0 * d, 600), font(22.0 * d, 600), font(26.0 * d, 600)];
    let dc = CreateCompatibleDC(null_mut());
    let dark = dark_mode();
    MENU.with(|m| *m.borrow_mut() = Some(Menu { h: null_mut(), cat, d, info, dark, hover: 0, hits: vec![], fonts, dc }));
    let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, cls.as_ptr(), wide("Pawpal").as_ptr(), WS_POPUP,
        0, 0, 10, 10, null_mut(), null_mut(), inst, null());
    if h.is_null() { free(); return; }
    with(|m| m.h = h);
    style_frame(h, dark);
    let mut p = POINT { x: 0, y: 0 };
    GetCursorPos(&mut p);
    place(h, p, true);
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
}

/// Sizes the window to its content; `at` is the cursor when opening, else the top-left is kept.
unsafe fn place(h: HWND, at: POINT, opening: bool) {
    let Some((d, info)) = with(|m| (m.d, m.info.clone())) else { return };
    let Some(fonts) = with(|m| m.fonts) else { return };
    let (_, hh) = build(&info, 0, d, LIGHT, &fonts, with(|m| m.dc).unwrap_or(null_mut()));
    let (w, hpx) = ((MW * d).ceil() as i32, (hh * d).ceil() as i32);
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut mi);
    let wa = mi.rcWork;
    let (mut x, mut y) = (at.x, at.y);
    if opening {
        if x + w > wa.right { x -= w; }
        if y + hpx > wa.bottom { y -= hpx; }
    }
    x = x.clamp(wa.left, (wa.right - w).max(wa.left));
    y = y.clamp(wa.top, (wa.bottom - hpx).max(wa.top));
    SetWindowPos(h, HWND_TOPMOST, x, y, w, hpx, SWP_NOACTIVATE);
}

/// After any change (from here or elsewhere): redraw, resized if the coat row came or went.
pub fn sync(info: Info) {
    let Some(h) = with(|m| { m.info = info; m.h }) else { return };
    unsafe {
        let mut r: RECT = zeroed();
        GetWindowRect(h, &mut r);
        place(h, POINT { x: r.left, y: r.top }, false);
        InvalidateRect(h, null(), 0);
    }
}

pub fn close() {
    let h = with(|m| m.h).unwrap_or(null_mut());
    if !h.is_null() { unsafe { DestroyWindow(h); } }
}

fn free() {
    if let Some(m) = MENU.with(|m| m.borrow_mut().take()) {
        unsafe {
            for f in m.fonts { DeleteObject(f); }
            DeleteDC(m.dc);
        }
    }
}

unsafe fn paint(m: &mut Menu) {
    let d = m.d;
    let p = if m.dark { DARK } else { LIGHT };
    let (u, hh) = build(&m.info, m.hover, d, p, &m.fonts, m.dc);
    let (pw, ph) = ((MW * d).ceil() as i32, (hh * d).ceil() as i32);
    let mut bi: BITMAPINFO = zeroed();
    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = pw;
    bi.bmiHeader.biHeight = -ph;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    let bmp = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let old = SelectObject(m.dc, bmp);
    // only the used rows of the tall pixmap
    let mut top = Pixmap::new(pw as u32, ph as u32).expect("menu");
    top.data_mut().copy_from_slice(&u.pm.data()[..(pw * ph * 4) as usize]);
    let u = Ui { pm: top, ..u };
    to_dib(&u, m.dc, bits as *mut u8, pw, ph, d);
    m.hits = u.hits;
    let mut ps: PAINTSTRUCT = zeroed();
    let wdc = BeginPaint(m.h, &mut ps);
    BitBlt(wdc, 0, 0, pw, ph, m.dc, 0, 0, SRCCOPY);
    EndPaint(m.h, &ps);
    SelectObject(m.dc, old);
    DeleteObject(bmp);
}

fn hit_at(m: &Menu, lp: LPARAM) -> usize {
    let (x, y) = (((lp & 0xFFFF) as i16) as f32 / m.d, (((lp >> 16) & 0xFFFF) as i16) as f32 / m.d);
    m.hits.iter().rev().find(|((hx, hy, hw, hh), _)| x >= *hx && x < hx + hw && y >= *hy && y < hy + hh).map_or(0, |h| h.1)
}

unsafe extern "system" fn proc_(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            if with(|m| paint(m)).is_none() { return DefWindowProcW(h, msg, wp, lp); }
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            if with(|m| { let id = hit_at(m, lp); let ch = id != m.hover; m.hover = id; ch }) == Some(true) {
                InvalidateRect(h, null(), 0);
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
            }
            0
        }
        WM_MOUSELEAVE => { with(|m| m.hover = 0); InvalidateRect(h, null(), 0); 0 }
        WM_SETCURSOR if (lp & 0xFFFF) as u32 == HTCLIENT => {
            let hand = with(|m| m.hover != 0).unwrap_or(false);
            SetCursor(LoadCursorW(null_mut(), if hand { IDC_HAND } else { IDC_ARROW }));
            1
        }
        WM_LBUTTONUP => {
            let Some((id, cat)) = with(|m| (hit_at(m, lp), m.cat)) else { return 0 };
            if id == 0 { return 0; }
            if !stays_open(id) { DestroyWindow(h); }
            crate::cmd(cat, id); // never with our borrow held: cmd calls `sync` back
            0
        }
        WM_ACTIVATE if (wp & 0xFFFF) as u32 == WA_INACTIVE => { DestroyWindow(h); 0 }
        WM_KEYDOWN if wp == 0x1B => { DestroyWindow(h); 0 }
        WM_DESTROY => { free(); 0 }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Renders the menu (light and dark) to $PAWPAL_PREVIEW/menu_*.png.
    #[test]
    fn menu_preview() {
        let Ok(dir) = std::env::var("PAWPAL_PREVIEW") else { return };
        unsafe {
            let d = 1.25;
            let fonts = [font(14.0 * d, 400), font(12.0 * d, 400), font(14.0 * d, 600), font(22.0 * d, 600), font(26.0 * d, 600)];
            let mut cfg = Cfg::default();
            cfg.outfit = SCARF;
            let info = Info { cfg, autostart: true, pomo: None, day: 0, toy: Some(0), brk: true };
            for (dark, hover) in [(false, ID_SPECIES + 2), (true, ID_TOY + 1)] {
                let p = if dark { DARK } else { LIGHT };
                let dc = CreateCompatibleDC(null_mut());
                let (u, hh) = build(&info, hover, d, p, &fonts, dc);
                let (pw, ph) = ((MW * d).ceil() as i32, (hh * d).ceil() as i32);
                let mut bi: BITMAPINFO = zeroed();
                bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                bi.bmiHeader.biWidth = pw;
                bi.bmiHeader.biHeight = -ph;
                bi.bmiHeader.biPlanes = 1;
                bi.bmiHeader.biBitCount = 32;
                let mut bits = null_mut();
                let bmp = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                SelectObject(dc, bmp);
                let mut top = Pixmap::new(pw as u32, ph as u32).unwrap();
                top.data_mut().copy_from_slice(&u.pm.data()[..(pw * ph * 4) as usize]);
                let u = Ui { pm: top, ..u };
                to_dib(&u, dc, bits as *mut u8, pw, ph, d);
                let src = std::slice::from_raw_parts(bits as *const u8, (pw * ph * 4) as usize);
                let mut out = Pixmap::new(pw as u32, ph as u32).unwrap();
                for (o, s) in out.data_mut().chunks_exact_mut(4).zip(src.chunks_exact(4)) { o.copy_from_slice(&[s[2], s[1], s[0], 255]); }
                out.save_png(format!("{dir}/menu_{}.png", if dark { "dark" } else { "light" })).unwrap();
                DeleteObject(bmp);
                DeleteDC(dc);
            }
        }
    }
}
