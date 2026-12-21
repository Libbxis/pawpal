#![windows_subsystem = "windows"]
//! Pawpal: a desktop pet that types along with you.
//! Native Win32 layered windows + tiny-skia software drawing. No webview, no GPU runtime.
//! Redraws only while something moves; idle it ticks a few times a second and draws nothing.
//! Privacy: keys are tracked by scan code only while held, to light that key; stats are counts only.
//! Nothing is logged or sent. Network: the update check (GitHub, can be turned off) and opt-in weather.

mod cfg;
mod draw;
mod i18n;
mod settings;
mod state;
mod sys;

use cfg::*;
use draw::*;
use i18n::t;
use state::*;
use std::{
    cell::RefCell,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};
use sys::*;
use tiny_skia::Pixmap;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{Com::{CoInitializeEx, COINIT_APARTMENTTHREADED}, LibraryLoader::GetModuleHandleW},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

struct App {
    st: St,
    desk: Layer,
    walker: Layer,
    walker_shown: bool,
    feather: Layer,
    feather_shown: bool,
    /// thrown: window top-left and velocity (screen px, px/s)
    fly: Option<(f32, f32, f32, f32)>,
    /// dragging: grab offset inside the window, last two cursor samples (x, y, t)
    drag: Option<((i32, i32), [(f32, f32, f32); 2])>,
    last_t: f32,
    work: RECT,
    dpi: f32,
    iv: u32,
    kb: (Pixmap, i32, i32),
    meter: Meter,
    next_sys: f32,
    hidden: bool,
    autostart: bool,
    nid: NOTIFYICONDATAW,
    tip: String,
    /// last pointer position while petting (client px)
    pet_last: (f32, f32),
    purr_on: bool,
    next_update: f32,
}

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }
/// Never hold this across a modal loop (menus, drags, dialogs): hooks fire inside them.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| {
        let mut g = a.try_borrow_mut().ok()?;
        g.as_mut().map(f)
    })
}

const TRAY_MSG: u32 = WM_APP + 1;
/// Sent by a second copy started while this one runs: show the settings instead.
const OPEN_MSG: u32 = WM_APP + 2;
const EX_BASE: u32 = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
const HSHELL_FLASH: usize = 0x8006;
static SHELL_MSG: AtomicU32 = AtomicU32::new(u32::MAX);

/// The GitHub repository updates come from: the config's, else the one built in (PAWPAL_REPO).
fn update_repo(cfg: &Cfg) -> String {
    if cfg.update_repo.is_empty() { option_env!("PAWPAL_REPO").unwrap_or("").to_string() } else { cfg.update_repo.clone() }
}

impl App {
    fn scale(&self) -> f32 { SIZES[self.st.cfg.size].1 * self.dpi }
    fn alpha(&self) -> u8 { (OPAC[self.st.cfg.opac].1 as u32 * 255 / 100) as u8 }
    fn resize(&mut self) {
        let sc = self.scale();
        let (w, h) = (((W + self.st.bud()) * sc).ceil() as i32, (H * sc).ceil() as i32);
        if self.desk.pm.width() as i32 != w || self.desk.pm.height() as i32 != h {
            self.desk.resize(w as u32, h as u32);
            self.walker.resize((WW * sc).ceil() as u32, (WH * sc).ceil() as u32);
            unsafe {
                let mut r: RECT = zeroed();
                GetWindowRect(self.desk.hwnd, &mut r);
                if r.right - r.left > 1 {
                    // keep the pet where it was, feet on the same line
                    let left = (self.st.desk_cx - 125.0 * sc).round() as i32;
                    SetWindowPos(self.desk.hwnd, null_mut(), left, r.bottom - h, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
        }
        self.kb = kb_base(&self.st.cfg, sc);
        self.geom();
    }
    /// Screen geometry the walker needs: desk position, floor line, monitor work area.
    fn geom(&mut self) {
        unsafe {
            let mut r: RECT = zeroed();
            GetWindowRect(self.desk.hwnd, &mut r);
            let sc = self.scale();
            self.st.sc = sc;
            self.st.win = (r.left, r.top);
            self.st.floor = r.bottom;
            self.st.desk_cx = r.left as f32 + 125.0 * sc;
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(MonitorFromWindow(self.desk.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
                self.st.mon = (mi.rcWork.left, mi.rcWork.right);
                self.work = mi.rcWork;
            }
        }
    }
    fn present(&mut self) {
        if self.hidden { return; }
        let sc = self.scale();
        draw_desk(&self.st, &mut self.desk.pm, sc, &self.kb);
        let a = self.alpha();
        self.desk.present(a, None);
    }
    fn present_walker(&mut self) {
        let (x, y) = match self.st.roam {
            Roam::Out { x, y, .. } | Roam::Back { x, y, .. } => (x, y),
            Roam::Desk => {
                if self.walker_shown {
                    unsafe { ShowWindow(self.walker.hwnd, SW_HIDE); }
                    self.walker_shown = false;
                }
                return;
            }
        };
        if self.hidden { return; }
        let sc = self.scale();
        let pos = ((x - WW * sc / 2.0) as i32, (y - WH * sc) as i32);
        self.st.walk_pos = pos;
        draw_walker(&self.st, &mut self.walker.pm, sc);
        let a = self.alpha();
        self.walker.present(a, Some(pos));
        if !self.walker_shown {
            unsafe { ShowWindow(self.walker.hwnd, SW_SHOWNOACTIVATE); }
            self.walker_shown = true;
        }
    }
    fn set_iv(&mut self, iv: u32) {
        if iv != self.iv {
            self.iv = iv;
            unsafe { SetTimer(self.desk.hwnd, 1, iv, None); }
        }
    }
    fn tick(&mut self) {
        let n = self.st.now();
        if n >= self.next_sys { self.sys_tick(n); }
        let pw = self.st.cfg.auto_pw && PW.load(Relaxed);
        if pw != self.st.pw {
            self.st.pw = pw;
            self.st.active_until = n + 0.8;
        }
        self.st.music = if self.st.cfg.music && !self.hidden { self.meter.peak(n) } else { 0.0 };
        let dt = (n - self.last_t).clamp(0.0, 0.05);
        self.last_t = n;
        let flying = self.fly.is_some();
        if flying { self.fly_step(n, dt); }
        let s = self.st.step();
        if s.desk { self.present(); }
        if s.walker { self.present_walker(); }
        self.present_feather(n);
        let purr = self.st.purring(n) && self.st.cfg.sound && !self.hidden;
        if purr != self.purr_on { self.purr_on = purr; sys::purr(purr); }
        let busy = flying || self.feather_shown;
        self.set_iv(if self.hidden { 1000 } else if busy { 16 } else { s.iv });
    }
    /// A thrown pet arcs under gravity, bounces off the screen sides and lands on the taskbar.
    fn fly_step(&mut self, n: f32, dt: f32) {
        let Some((mut x, mut y, mut vx, mut vy)) = self.fly else { return };
        let sc = self.scale();
        let (w, h) = (self.desk.pm.width() as f32, self.desk.pm.height() as f32);
        let wr = self.work;
        vy += 2600.0 * sc * dt;
        x += vx * dt;
        y += vy * dt;
        if x < wr.left as f32 { x = wr.left as f32; vx = vx.abs() * 0.6; }
        if x + w > wr.right as f32 { x = wr.right as f32 - w; vx = -vx.abs() * 0.6; }
        if y < wr.top as f32 { y = wr.top as f32; vy = vy.abs() * 0.5; }
        let ground = wr.bottom as f32 - h;
        if y >= ground {
            y = ground;
            if vy > 500.0 * sc { vy = -vy * 0.32; vx *= 0.7; } else { vy = 0.0; vx = 0.0; }
        }
        unsafe { SetWindowPos(self.desk.hwnd, null_mut(), x as i32, y as i32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
        if vy == 0.0 && vx == 0.0 {
            self.fly = None;
            self.st.held_up = false;
            self.st.shake_at = n;
            self.st.active_until = n + 1.0;
            self.save_pos();
            self.geom();
        } else {
            self.fly = Some((x, y, vx, vy));
            self.st.active_until = n + 0.5;
        }
    }
    /// The feather toy hangs from the pointer while the pet chases it.
    fn present_feather(&mut self, n: f32) {
        let on = self.st.cfg.feather && self.st.chasing && !self.hidden;
        if on {
            let sc = self.scale();
            draw_feather(&mut self.feather.pm, sc, n);
            let pos = (self.st.cur.0 - (4.0 * sc) as i32, self.st.cur.1 + (6.0 * sc) as i32);
            self.feather.present(255, Some(pos));
        }
        if on != self.feather_shown {
            unsafe { ShowWindow(self.feather.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }); }
            self.feather_shown = on;
        }
    }
    fn info(&self) -> settings::Info {
        settings::Info { cfg: self.st.cfg.clone(), autostart: self.autostart, pomo: self.st.pomo_left(self.st.now()), day: self.st.day }
    }
    /// Once a second: date, season, full-screen check, geometry, tray tooltip.
    fn sys_tick(&mut self, n: f32) {
        self.next_sys = n + 1.0;
        self.st.day = today();
        self.st.hour = hour();
        let caps = unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 != 0;
        if caps != self.st.caps { self.st.caps = caps; self.st.active_until = n + 0.8; }
        WX_ON.store(self.st.cfg.weather, Relaxed);
        let wx = if self.st.cfg.weather { WX.load(Relaxed) } else { 0 };
        let mut season = if self.st.cfg.seasonal { seasonal_bits() } else { 0 };
        if wx & (RAINHAT | BEANIE) != 0 { season &= !(SANTA | WITCH | PARTY); } // one hat at a time
        season |= wx;
        // the active window's top edge, if the pet has room to sit on it
        let sc = self.scale();
        let own = [self.desk.hwnd, self.walker.hwnd, self.feather.hwnd, settings::hwnd()];
        self.st.edge = active_edge(&own).and_then(|(l, r, t)| {
            let (l, r) = (l.max(self.work.left), r.min(self.work.right));
            (t > self.work.top + (WH * sc) as i32 && t < self.st.floor - (80.0 * sc) as i32 && r - l > (120.0 * sc) as i32).then_some((l, r, t))
        });
        settings::tick(self.st.pomo_left(n));
        self.st.event = if self.st.cfg.seasonal { event_now() } else { 0 };
        // automatic update check: 30 s after start, then every 6 hours
        if self.st.cfg.auto_update && n >= self.next_update {
            self.next_update = n + 6.0 * 3600.0;
            let repo = update_repo(&self.st.cfg);
            if !repo.is_empty() { check_update(repo, self.desk.hwnd, self.desk.hwnd, true); }
        }
        let hide = self.st.cfg.hide_fs && fullscreen_busy();
        if hide != self.hidden {
            self.hidden = hide;
            let cmd = if hide { SW_HIDE } else { SW_SHOWNOACTIVATE };
            unsafe {
                ShowWindow(self.desk.hwnd, cmd);
                if self.walker_shown { ShowWindow(self.walker.hwnd, cmd); }
            }
        }
        self.geom();
        if season != self.st.season || (!hide && self.iv == 1000) {
            self.st.season = season;
            self.present();
            self.present_walker();
        }
        let tip = format!("Pawpal\n{}", self.st.cfg.stats_text(self.st.day));
        if tip != self.tip {
            self.nid.szTip = [0; 128];
            for (d, s) in self.nid.szTip.iter_mut().take(127).zip(tip.encode_utf16()) { *d = s; }
            self.nid.uFlags = NIF_TIP;
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.nid); }
            self.tip = tip;
        }
    }
    fn apply_style(&self) {
        let ex = EX_BASE | if self.st.cfg.locked { WS_EX_TRANSPARENT } else { 0 };
        unsafe { SetWindowLongPtrW(self.desk.hwnd, GWL_EXSTYLE, ex as isize); }
    }
    fn save_pos(&mut self) {
        let mut r: RECT = unsafe { zeroed() };
        unsafe { GetWindowRect(self.desk.hwnd, &mut r); }
        self.st.cfg.x = r.left;
        self.st.cfg.y = r.top;
        self.st.cfg.save();
    }
    fn update_icon(&mut self) {
        unsafe {
            let px = GetSystemMetrics(SM_CXSMICON).max(16) as u32;
            let old = self.nid.hIcon;
            self.nid.hIcon = make_hicon(&render_icon(&self.st.cfg, self.st.cfg.species, self.st.cfg.coat, px));
            self.nid.uFlags = NIF_ICON;
            Shell_NotifyIconW(NIM_MODIFY, &self.nid);
            if !old.is_null() { DestroyIcon(old); }
        }
    }
    /// After any settings change: resize, restyle, redraw, save.
    fn refresh(&mut self) {
        self.resize();
        PW_ON.store(self.st.cfg.auto_pw, Relaxed);
        self.apply_style();
        self.update_icon();
        self.next_sys = 0.0;
        self.save_pos();
        self.present();
        self.present_walker();
        self.set_iv(33);
    }
}

unsafe extern "system" fn kb_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = &*(lp as *const KBDLLHOOKSTRUCT);
        let m = wp as u32;
        let down = m == WM_KEYDOWN || m == WM_SYSKEYDOWN;
        if down || m == WM_KEYUP || m == WM_SYSKEYUP {
            // physical position, independent of the keyboard layout
            let mut sc = if k.scanCode != 0 { k.scanCode } else { MapVirtualKeyW(k.vkCode, MAPVK_VK_TO_VSC) };
            if k.flags & LLKHF_EXTENDED != 0 { sc |= 0xE000; }
            with(|a| {
                a.st.key(sc & 0xE0FF, down);
                a.set_iv(33);
            });
        }
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}

unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let m = &*(lp as *const MSLLHOOKSTRUCT);
        with(|a| {
            a.st.mouse(wp as u32, m.pt.x, m.pt.y, m.mouseData);
            a.set_iv(33);
        });
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}

unsafe fn add(m: HMENU, id: usize, text: &str, checked: bool) {
    AppendMenuW(m, MF_STRING | if checked { MF_CHECKED } else { 0 }, id, wide(text).as_ptr());
}

unsafe fn menu(h: HWND) {
    // no borrow held while the menu's modal loop runs
    let Some((c, brk, pomo, toy)) = with(|a| (a.st.cfg.clone(), a.st.brk_show, a.st.pomo.is_some(), a.st.toy.map(|t| t.kind))) else { return };
    let m = CreatePopupMenu();
    let sub = |title: &str, items: Vec<(usize, String, bool)>| {
        let s = CreatePopupMenu();
        for (id, t, on) in items { add(s, id, &t, on); }
        AppendMenuW(m, MF_POPUP, s as usize, wide(title).as_ptr());
    };
    add(m, ID_SETTINGS, t("Settings…"), false);
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    sub(t("Animal"), SPECIES.iter().enumerate().map(|(i, s)| (ID_SPECIES + i, t(s).to_string(), c.species == i)).collect());
    if own_coat(c.species) {
        sub(t("Coat"), (0..NCOATS).map(|i| (ID_COAT + i, t(coat_name(i)).to_string(), c.coat == i)).collect());
    }
    let mut outfit: Vec<_> = OUTFITS.iter().enumerate().map(|(i, s)| (ID_OUTFIT + i, t(s).to_string(), c.outfit & (1 << i) != 0)).collect();
    outfit.push((ID_SEASONAL, t("Seasonal outfits").into(), c.seasonal));
    sub(t("Outfit"), outfit);
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    if c.bag > 0 { add(m, ID_FEED, &format!("{} ({})", t("Feed a treat"), c.bag), false); }
    let mut toys: Vec<(usize, String, bool)> = ["Ball", "Yarn"].iter().enumerate().map(|(i, s)| (ID_TOY + i, t(s).to_string(), toy == Some(i as u8))).collect();
    if toy.is_some() { toys.push((ID_TOY_AWAY, t("Put toys away").to_string(), false)); }
    sub(t("Toys"), toys);
    add(m, ID_POMO, t("Focus timer (25 + 5 min)"), pomo);
    add(m, ID_LOCK, &format!("{}\tCtrl+Alt+L", t("Click-through lock")), c.locked);
    add(m, ID_PRIV, &format!("{}\tCtrl+Alt+P", t("Privacy mode")), c.privacy);
    if brk { add(m, ID_DISMISS, t("Dismiss break reminder"), false); }
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    add(m, ID_QUIT, t("Quit Pawpal"), false);
    let mut p = POINT { x: 0, y: 0 };
    GetCursorPos(&mut p);
    SetForegroundWindow(h);
    let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, null());
    DestroyMenu(m);
    if id > 0 { cmd(h, id as usize); }
}

/// One entry point for menu items, hotkeys and settings-window controls.
pub(crate) unsafe fn cmd(h: HWND, id: usize) {
    let mut picked = 0;
    match id {
        ID_QUIT => { DestroyWindow(h); return; }
        ID_SETTINGS => {
            let Some((info, d)) = with(|a| (a.info(), a.dpi)) else { return };
            settings::open(h, d, info);
            return;
        }
        ID_UPDATE => {
            let Some(r) = with(|a| update_repo(&a.st.cfg)) else { return };
            let s = settings::hwnd();
            check_update(r, if s.is_null() { h } else { s }, h, false);
            return;
        }
        ID_COLOR..=704 | ID_KBCOLOR..=723 => {
            let Some(cur) = with(|a| {
                let c = &a.st.cfg;
                if id >= ID_KBCOLOR { return c.kb_pal()[id - ID_KBCOLOR]; }
                let k = c.coat_at(c.coat);
                [k.base, k.accent, k.extra, k.belly, k.eye][id - ID_COLOR]
            }) else { return };
            // the settings window's colour picker calls back here with the result
            let Some(v) = settings::take_picked() else { settings::pick(id, if cur == NONE { 0xFFFFFF } else { cur }); return };
            picked = v;
        }
        _ => {}
    }
    let synced = with(|a| {
        let c = &mut a.st.cfg;
        match id {
            ID_COAT..=114 => c.coat = id - ID_COAT,
            ID_BUDDY_COAT..=164 => c.buddy_coat = id - ID_BUDDY_COAT,
            ID_SIZE..=203 => c.size = id - ID_SIZE,
            ID_SPECIES..=SP_END => c.species = id - ID_SPECIES,
            ID_BUDDY_SPECIES..=BSP_END => c.buddy_species = id - ID_BUDDY_SPECIES,
            ID_FEED => { a.st.feed(); }
            ID_TOY..=517 => a.st.give_toy((id - ID_TOY) as u8),
            ID_TOY_AWAY => a.st.toy = None,
            ID_SOUND => c.sound ^= true,
            ID_AUTOUPD => c.auto_update ^= true,
            ID_THEME..=366 => c.kb_theme = id - ID_THEME,
            ID_LANG..=371 => { c.tr = id == ID_LANG + 1; i18n::set_lang(c.tr); a.tip.clear(); }
            ID_WEATHER => c.weather ^= true,
            ID_PERCH => c.perch ^= true,
            ID_FEATHER => c.feather ^= true,
            ID_TRICKS => c.tricks ^= true,
            ID_POMO => a.st.toggle_pomo(),
            ID_OPAC..=303 => c.opac = id - ID_OPAC,
            ID_BREAK..=353 => {
                c.brk = id - ID_BREAK;
                a.st.work_since = a.st.now();
            }
            ID_OUTFIT..=406 => c.outfit ^= 1 << (id - ID_OUTFIT),
            ID_SEASONAL => c.seasonal ^= true,
            ID_LOCK => c.locked ^= true,
            ID_PRIV => {
                c.privacy ^= true;
                a.st.held.clear();
            }
            ID_GREEN => c.green ^= true,
            ID_FOLLOW => c.follow ^= true,
            ID_ROAM => c.roam ^= true,
            ID_MUSIC => c.music ^= true,
            ID_HIDEFS => c.hide_fs ^= true,
            ID_PW => c.auto_pw ^= true,
            ID_BUDDY => c.buddy ^= true,
            ID_AUTOSTART => {
                autostart_set(!a.autostart);
                a.autostart = autostart_get();
            }
            ID_DISMISS => a.st.dismiss_break(),
            ID_RESET_KB => { c.kb = KB_DEFAULT; c.kb_theme = 0; }
            ID_PAT..=714 => {
                c.ensure_custom();
                let i = c.coat - 12;
                c.custom[i].pat = PATS[id - ID_PAT];
            }
            ID_COLOR..=704 => {
                c.ensure_custom();
                let k = &mut c.custom[c.coat - 12];
                *[&mut k.base, &mut k.accent, &mut k.extra, &mut k.belly, &mut k.eye][id - ID_COLOR] = picked;
            }
            ID_KBCOLOR..=723 => {
                if c.kb_theme != THEME_CUSTOM { c.kb = c.kb_pal(); c.kb_theme = THEME_CUSTOM; }
                c.kb[id - ID_KBCOLOR] = picked;
            }
            _ => return None,
        }
        a.refresh();
        Some(a.info())
    })
    .flatten();
    if let Some(info) = synced { settings::sync(info); }
}

fn lxy(lp: LPARAM) -> (f32, f32) { ((lp & 0xFFFF) as i16 as f32, ((lp >> 16) & 0xFFFF) as i16 as f32) }

unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == SHELL_MSG.load(Relaxed) {
        if wp == HSHELL_FLASH {
            // some app is flashing its taskbar button
            with(|a| {
                let n = a.st.now();
                a.st.alert = n;
                a.st.active_until = n + 1.5;
                a.set_iv(33);
            });
        }
        return 0;
    }
    match m {
        WM_TIMER => { with(|a| a.tick()); 0 }
        WM_LBUTTONDOWN => {
            let (x, y) = lxy(lp);
            // a click on the toy kicks it
            if with(|a| { let s = a.scale(); a.st.roam == Roam::Desk && a.st.kick_toy(x / s, y / s) }) == Some(true) {
                with(|a| a.set_iv(16));
                return 0;
            }
            let head = with(|a| {
                let s = a.scale();
                a.st.roam == Roam::Desk && a.st.on_head(x / s, y / s)
            })
            .unwrap_or(false);
            if head {
                let pet = with(|a| {
                    // one click plays the whole pat; holding on keeps petting (purr), rubbing under the chin builds a burst
                    if a.st.brk_show { a.st.dismiss_break(); return false; }
                    let n = a.st.now();
                    a.st.pat = Some(n);
                    a.st.petting = true;
                    a.st.pet_since = n;
                    a.pet_last = (x, y);
                    a.set_iv(33);
                    true
                });
                if pet == Some(true) { SetCapture(h); }
            } else {
                // pick the pet up: it follows the pointer, and keeps your throw when let go
                let mut p = POINT { x: 0, y: 0 };
                GetCursorPos(&mut p);
                let mut r: RECT = zeroed();
                GetWindowRect(h, &mut r);
                with(|a| {
                    let n = a.st.now();
                    a.fly = None;
                    a.drag = Some(((p.x - r.left, p.y - r.top), [(p.x as f32, p.y as f32, n); 2]));
                    a.st.held_up = true;
                    a.st.active_until = n + 1.0;
                    a.set_iv(16);
                });
                SetCapture(h);
            }
            0
        }
        WM_MOUSEMOVE => {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            let (x, y) = lxy(lp);
            with(|a| {
                if a.st.petting {
                    let s = a.scale();
                    let d = ((x - a.pet_last.0).powi(2) + (y - a.pet_last.1).powi(2)).sqrt() / s;
                    a.pet_last = (x, y);
                    a.st.rub(x / s, y / s, d);
                    return;
                }
                let Some((off, s)) = a.drag else { return };
                let n = a.st.now();
                a.drag = Some((off, [s[1], (p.x as f32, p.y as f32, n)]));
                a.st.active_until = n + 0.5;
                SetWindowPos(h, null_mut(), p.x - off.0, p.y - off.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            });
            0
        }
        WM_LBUTTONUP => { ReleaseCapture(); 0 }
        WM_CAPTURECHANGED => {
            with(|a| {
                if a.st.petting {
                    // let go: a long pet winds down instead of stopping at once
                    let n = a.st.now();
                    a.st.petting = false;
                    if a.st.pat.is_some_and(|p0| n - p0 > PAT_LEN - 0.6) { a.st.pat = Some(n - PAT_LEN + 0.6); }
                    a.st.active_until = n + 0.6;
                    return;
                }
                let Some((_, s)) = a.drag.take() else { return };
                let n = a.st.now();
                let dt = (s[1].2 - s[0].2).max(0.008);
                let (vx, vy) = ((s[1].0 - s[0].0) / dt, (s[1].1 - s[0].1) / dt);
                let mut r: RECT = zeroed();
                GetWindowRect(a.desk.hwnd, &mut r);
                let fresh = n - s[1].2 < 0.08; // still moving when let go
                if fresh && (vx * vx + vy * vy).sqrt() > 900.0 * a.scale() {
                    let k = 0.75;
                    a.fly = Some((r.left as f32, r.top as f32, vx * k, vy * k));
                    a.last_t = n;
                } else {
                    a.st.held_up = false;
                    if s[1].0 != s[0].0 || s[1].1 != s[0].1 { a.st.shake_at = n; }
                    a.save_pos();
                    a.geom();
                }
                a.st.active_until = n + 1.0;
                a.set_iv(16);
            });
            0
        }
        WM_RBUTTONUP => { menu(h); 0 }
        TRAY_MSG => {
            match (lp as u32) & 0xFFFF {
                WM_LBUTTONUP => cmd(h, ID_SETTINGS),
                WM_RBUTTONUP => menu(h),
                _ => {}
            }
            0
        }
        WM_HOTKEY => {
            match wp { 1 => cmd(h, ID_LOCK), 2 => cmd(h, ID_PRIV), _ => {} }
            0
        }
        OPEN_MSG => { cmd(h, ID_SETTINGS); 0 }
        // Windows is shutting down or signing out: no WM_DESTROY comes, so save now
        WM_QUERYENDSESSION => { with(|a| a.save_pos()); 1 }
        WM_ENDSESSION => { with(|a| a.save_pos()); 0 }
        WM_DESTROY => { with(|a| a.save_pos()); sys::purr(false); PostQuitMessage(0); 0 }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

fn main() {
    unsafe {
        // `pawpal --icon file.ico` writes the app icon (used by install.ps1 for the shortcut)
        let args: Vec<String> = std::env::args().collect();
        if args.len() == 3 && args[1] == "--icon" {
            let c = Cfg::default();
            std::process::exit(write_ico(&args[2], &render_icon(&c, c.species, c.coat, 64)).is_err() as i32);
        }
        SetProcessDPIAware();
        let cls = wide("PawpalCat");
        if args.iter().any(|a| a == "--updated") {
            // started by the updater: give the old copy a few seconds to close
            for _ in 0..50 {
                if FindWindowW(cls.as_ptr(), null()).is_null() { break; }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        let running = FindWindowW(cls.as_ptr(), null());
        if !running.is_null() {
            // already running: open its settings rather than start a second copy that would overwrite the config
            AllowSetForegroundWindow(ASFW_ANY);
            PostMessageW(running, OPEN_MSG, 0, 0);
            return;
        }
        cleanup_update();
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
        enable_visual_styles();
        let inst = GetModuleHandleW(null());
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: cls.as_ptr(), hCursor: LoadCursorW(null_mut(), IDC_HAND), ..zeroed() };
        RegisterClassW(&wc);
        let wcls = wide("PawpalWalker");
        let wc = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: inst, lpszClassName: wcls.as_ptr(), ..zeroed() };
        RegisterClassW(&wc);
        let sdc = GetDC(null_mut());
        let dpi = GetDeviceCaps(sdc, LOGPIXELSX as _) as f32 / 96.0;
        ReleaseDC(null_mut(), sdc);
        let cfg = Cfg::load();
        i18n::set_lang(cfg.tr);
        PW_ON.store(cfg.auto_pw, Relaxed);
        let title = wide("Pawpal");
        let h = CreateWindowExW(EX_BASE, cls.as_ptr(), title.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), inst, null());
        // the walker is always click-through: clicks reach whatever is under it, and call the cat home
        let wh = CreateWindowExW(EX_BASE | WS_EX_TRANSPARENT, wcls.as_ptr(), title.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), inst, null());
        let fh = CreateWindowExW(EX_BASE | WS_EX_TRANSPARENT, wcls.as_ptr(), title.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), inst, null());
        let mut feather = Layer::new(fh);
        feather.resize((40.0 * dpi * 1.35).ceil() as u32, (64.0 * dpi * 1.35).ceil() as u32);
        WX_ON.store(cfg.weather, Relaxed);
        spawn_weather(cfg.weather_city.clone());

        let mut nid: NOTIFYICONDATAW = zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = h;
        nid.uID = 1;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = TRAY_MSG;
        nid.hIcon = make_hicon(&render_icon(&cfg, cfg.species, cfg.coat, GetSystemMetrics(SM_CXSMICON).max(16) as u32));
        for (d, s) in nid.szTip.iter_mut().zip(wide("Pawpal")) { *d = s; }
        Shell_NotifyIconW(NIM_ADD, &nid);

        let app = App {
            st: St::new(cfg), desk: Layer::new(h), walker: Layer::new(wh), walker_shown: false, feather, feather_shown: false,
            fly: None, drag: None, last_t: 0.0, work: zeroed(), dpi, iv: 0,
            kb: (Pixmap::new(1, 1).expect("pixmap"), 0, 0), meter: Meter::new(), next_sys: 0.0, hidden: false,
            autostart: autostart_get(), nid, tip: String::new(), pet_last: (0.0, 0.0), purr_on: false, next_update: 0.0,
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        with(|a| {
            a.resize();
            let (w, hh) = (a.desk.pm.width() as i32, a.desk.pm.height() as i32);
            let (mut x, mut y) = (a.st.cfg.x, a.st.cfg.y);
            if x == i32::MIN || MonitorFromPoint(POINT { x: x + w / 2, y: y + hh / 2 }, MONITOR_DEFAULTTONULL).is_null() {
                let mut wa: RECT = zeroed();
                SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut RECT as *mut _, 0);
                x = wa.right - w - 24;
                y = wa.bottom - hh;
            }
            SetWindowPos(h, HWND_TOPMOST, x, y, w, hh, SWP_NOACTIVATE);
            a.geom();
            a.apply_style();
            a.present();
            a.set_iv(33);
        });
        ShowWindow(h, SW_SHOWNOACTIVATE);

        let kh = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_hook), inst, 0);
        let mh = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), inst, 0);
        RegisterHotKey(h, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'L' as u32);
        RegisterHotKey(h, 2, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'P' as u32);
        SHELL_MSG.store(RegisterWindowMessageW(wide("SHELLHOOK").as_ptr()), Relaxed);
        RegisterShellHookWindow(h);
        spawn_pw_watch();

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if let Some(nid) = APP.with(|a| a.borrow().as_ref().map(|a| a.nid)) {
            Shell_NotifyIconW(NIM_DELETE, &nid);
            DestroyIcon(nid.hIcon);
        }
        DeregisterShellHookWindow(h);
        UnhookWindowsHookEx(kh);
        UnhookWindowsHookEx(mh);
    }
}
