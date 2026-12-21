//! Windows plumbing: layered windows, audio meter, password-field watch, autostart,
//! full-screen detection, purr sound, update check, icons.
//! COM objects are called through their vtables directly to avoid a COM crate.
use std::{
    ffi::c_void,
    mem::{size_of, transmute, zeroed},
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};
use tiny_skia::Pixmap;
use windows_sys::core::GUID;
use windows_sys::Win32::{
    Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE, POINT, RECT, SIZE},
    Graphics::Dwm::{DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
    Graphics::Gdi::{
        CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteObject, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
        BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
    },
    Media::Audio::{PlaySoundW, SND_ASYNC, SND_LOOP, SND_MEMORY, SND_NODEFAULT},
    Networking::WinHttp::*,
    System::{
        ApplicationInstallationAndServicing::{ActivateActCtx, CreateActCtxW, ACTCTXW},
        Com::{CoCreateInstance, CoInitializeEx, COINIT_APARTMENTTHREADED},
        Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ},
        Variant::VARIANT,
    },
    UI::{
        Accessibility::{AccessibleObjectFromEvent, SetWinEventHook, HWINEVENTHOOK},
        Controls::{InitCommonControlsEx, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX},
        Shell::{SHQueryUserNotificationState, ShellExecuteW},
        WindowsAndMessaging::{
            CreateIconIndirect, DispatchMessageW, PostMessageW, WM_CLOSE, GetClassNameW, GetForegroundWindow, GetMessageW, IsIconic, IsWindowVisible, IsZoomed, MessageBoxW, TranslateMessage, UpdateLayeredWindow, EVENT_OBJECT_FOCUS,
            HICON, ICONINFO, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_YESNO, MSG, SW_SHOWNORMAL, ULW_ALPHA, WINEVENT_OUTOFCONTEXT,
            WINEVENT_SKIPOWNPROCESS,
        },
    },
};

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

// ---------- layered window surface ----------
pub struct Layer { pub hwnd: HWND, dc: HDC, bmp: HBITMAP, bits: *mut u8, pub pm: Pixmap }
impl Layer {
    pub fn new(hwnd: HWND) -> Layer {
        Layer { hwnd, dc: unsafe { CreateCompatibleDC(null_mut()) }, bmp: null_mut(), bits: null_mut(), pm: Pixmap::new(1, 1).expect("pixmap") }
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        unsafe {
            let mut bi: BITMAPINFO = zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w as i32;
            bi.bmiHeader.biHeight = -(h as i32); // top-down
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let bmp = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            SelectObject(self.dc, bmp);
            if !self.bmp.is_null() { DeleteObject(self.bmp); }
            self.bmp = bmp;
            self.bits = bits as *mut u8;
            self.pm = Pixmap::new(w, h).expect("pixmap");
        }
    }
    /// Push the pixmap to the screen; `pos` also moves the window.
    pub fn present(&mut self, alpha: u8, pos: Option<(i32, i32)>) {
        unsafe {
            let len = (self.pm.width() * self.pm.height() * 4) as usize;
            let dst = std::slice::from_raw_parts_mut(self.bits, len);
            for (d, s) in dst.chunks_exact_mut(4).zip(self.pm.data().chunks_exact(4)) {
                d[0] = s[2]; d[1] = s[1]; d[2] = s[0]; d[3] = s[3]; // RGBA -> BGRA, both premultiplied
            }
            let size = SIZE { cx: self.pm.width() as i32, cy: self.pm.height() as i32 };
            let src = POINT { x: 0, y: 0 };
            let dst_pt = pos.map(|(x, y)| POINT { x, y });
            let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(self.hwnd, null_mut(), dst_pt.as_ref().map_or(null(), |p| p as *const POINT), &size, self.dc, &src, 0, &bf, ULW_ALPHA);
        }
    }
}

// ---------- raw COM helpers ----------
unsafe fn vfn(obj: *mut c_void, i: usize) -> usize { *(*(obj as *const *const usize)).add(i) }
unsafe fn release(obj: *mut c_void) {
    if !obj.is_null() {
        let f: unsafe extern "system" fn(*mut c_void) -> u32 = transmute(vfn(obj, 2));
        f(obj);
    }
}
const CLSCTX_ALL: u32 = 23;
const CLSID_MMDEVICEENUMERATOR: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
const IID_IMMDEVICEENUMERATOR: GUID = GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
const IID_IAUDIOMETERINFORMATION: GUID = GUID::from_u128(0xC02216F6_8C67_4B5B_9D00_D008E73E0064);

/// Peak level of whatever is playing on the default output device.
pub struct Meter { p: *mut c_void, refresh: f32 }
impl Meter {
    pub fn new() -> Meter { Meter { p: null_mut(), refresh: 0.0 } }
    pub fn peak(&mut self, n: f32) -> f32 {
        unsafe {
            if n > self.refresh {
                // re-open now and then so a changed default device is followed
                release(self.p);
                self.p = open_meter();
                self.refresh = n + 30.0;
            }
            if self.p.is_null() { return 0.0; }
            let get: unsafe extern "system" fn(*mut c_void, *mut f32) -> i32 = transmute(vfn(self.p, 3));
            let mut v = 0.0f32;
            if get(self.p, &mut v) < 0 { release(self.p); self.p = null_mut(); return 0.0; }
            v
        }
    }
}
unsafe fn open_meter() -> *mut c_void {
    let mut en: *mut c_void = null_mut();
    if CoCreateInstance(&CLSID_MMDEVICEENUMERATOR, null_mut(), CLSCTX_ALL, &IID_IMMDEVICEENUMERATOR, &mut en) < 0 || en.is_null() { return null_mut(); }
    let get_default: unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32 = transmute(vfn(en, 4));
    let mut dev: *mut c_void = null_mut();
    let hr = get_default(en, 0 /*eRender*/, 1 /*eMultimedia*/, &mut dev);
    release(en);
    if hr < 0 || dev.is_null() { return null_mut(); }
    let activate: unsafe extern "system" fn(*mut c_void, *const GUID, u32, *mut c_void, *mut *mut c_void) -> i32 = transmute(vfn(dev, 3));
    let mut m: *mut c_void = null_mut();
    let hr = activate(dev, &IID_IAUDIOMETERINFORMATION, CLSCTX_ALL, null_mut(), &mut m);
    release(dev);
    if hr < 0 { null_mut() } else { m }
}

// ---------- password field watch ----------
pub static PW: AtomicBool = AtomicBool::new(false);
pub static PW_ON: AtomicBool = AtomicBool::new(true);
const STATE_SYSTEM_PROTECTED: i32 = 0x2000_0000;

/// Watches keyboard focus on its own thread (the accessibility call can block on a hung app,
/// and must never stall the thread that owns the input hooks).
pub fn spawn_pw_watch() {
    std::thread::spawn(|| unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
        SetWinEventHook(EVENT_OBJECT_FOCUS, EVENT_OBJECT_FOCUS, null_mut(), Some(focus_cb), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}
unsafe extern "system" fn focus_cb(_h: HWINEVENTHOOK, _e: u32, hwnd: HWND, id_obj: i32, id_child: i32, _t: u32, _tm: u32) {
    if !PW_ON.load(Ordering::Relaxed) { PW.store(false, Ordering::Relaxed); return; }
    let mut acc: *mut c_void = null_mut();
    let mut child: VARIANT = zeroed();
    let mut protected = false;
    if AccessibleObjectFromEvent(hwnd, id_obj as u32, id_child as u32, &mut acc, &mut child) >= 0 && !acc.is_null() {
        // IAccessible::get_accState is vtable slot 14 (after IUnknown 0-2, IDispatch 3-6)
        let get_state: unsafe extern "system" fn(*mut c_void, VARIANT, *mut VARIANT) -> i32 = transmute(vfn(acc, 14));
        let mut st: VARIANT = zeroed();
        if get_state(acc, child, &mut st) >= 0 {
            let p = &st as *const VARIANT as *const u8;
            if *(p as *const u16) == 3 /*VT_I4*/ { protected = *(p.add(8) as *const i32) & STATE_SYSTEM_PROTECTED != 0; }
        }
        release(acc);
    }
    PW.store(protected, Ordering::Relaxed);
}

// ---------- start with Windows ----------
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
pub fn autostart_get() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("Pawpal").as_ptr(), RRF_RT_REG_SZ, null_mut(), null_mut(), null_mut()) == 0 }
}
pub fn autostart_set(on: bool) {
    unsafe {
        if on {
            let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
            let v = wide(&format!("\"{exe}\""));
            RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("Pawpal").as_ptr(), REG_SZ, v.as_ptr() as *const c_void, (v.len() * 2) as u32);
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("Pawpal").as_ptr());
        }
    }
}

/// True while a full-screen app, D3D game or presentation is in front.
pub fn fullscreen_busy() -> bool {
    let mut s = 0;
    unsafe { SHQueryUserNotificationState(&mut s) >= 0 && matches!(s, 2..=4) }
}

// ---------- visual styles and colour picker ----------
pub fn enable_visual_styles() {
    unsafe {
        // borrow shell32's common-controls v6 manifest so settings controls get the modern look
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let src = wide(&format!("{root}\\System32\\shell32.dll"));
        let mut ac: ACTCTXW = zeroed();
        ac.cbSize = size_of::<ACTCTXW>() as u32;
        ac.dwFlags = 0x8; // ACTCTX_FLAG_RESOURCE_NAME_VALID
        ac.lpSource = src.as_ptr();
        ac.lpResourceName = 124 as *const u16;
        let h: HANDLE = CreateActCtxW(&ac);
        if h != INVALID_HANDLE_VALUE {
            let mut cookie = 0usize;
            ActivateActCtx(h, &mut cookie);
        }
        let icc = INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_STANDARD_CLASSES };
        InitCommonControlsEx(&icc);
    }
}
// ---------- purr ----------
/// A one-second purr loop as a WAV file in memory (16-bit mono, 22.05 kHz), made once:
/// rumbling noise pulsed 24 times a second, a little louder on the in-breath.
fn purr_wav() -> &'static [u8] {
    static WAV: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    WAV.get_or_init(|| {
        use std::f32::consts::PI;
        let rate = 22050u32;
        let mut pcm = Vec::with_capacity(rate as usize * 2);
        let (mut seed, mut a, mut b) = (0x1234_5678u32, 0.0f32, 0.0f32);
        for i in 0..rate {
            let t = i as f32 / rate as f32;
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
            a += (noise - a) * 0.1; // two low-pass steps: hiss becomes rumble
            b += (a - b) * 0.1;
            let pulse = (PI * 24.0 * t).sin().powi(2); // zero at both ends, so the loop has no click
            let breath = if t < 0.45 { 1.0 } else { 0.65 };
            let v = (b * 6.0 + (2.0 * PI * 72.0 * t).sin() * 0.2) * pulse * breath * 0.55;
            pcm.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32000.0) as i16).to_le_bytes());
        }
        let mut w = Vec::with_capacity(44 + pcm.len());
        for part in [&b"RIFF"[..], &(36 + pcm.len() as u32).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes(),
            &rate.to_le_bytes(), &(rate * 2).to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &(pcm.len() as u32).to_le_bytes()] {
            w.extend_from_slice(part);
        }
        w.extend_from_slice(&pcm);
        w
    })
}
/// Start or stop the looping purr.
pub fn purr(on: bool) {
    unsafe {
        if on {
            PlaySoundW(purr_wav().as_ptr() as *const u16, null_mut(), SND_MEMORY | SND_ASYNC | SND_LOOP | SND_NODEFAULT);
        } else {
            PlaySoundW(null(), null_mut(), 0);
        }
    }
}

// ---------- update check (manual, opt-in) ----------
fn json_str(body: &str, key: &str) -> Option<String> {
    let i = body.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = body[i..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(rest[..rest.find('"')?].to_string())
}
fn version(s: &str) -> Vec<u32> { s.trim_start_matches(['v', 'V']).split('.').map(|p| p.parse().unwrap_or(0)).collect() }
pub fn newer(latest: &str, current: &str) -> bool { version(latest) > version(current) }

/// HTTPS GET; follows redirects (GitHub release downloads redirect to its file host). At most `max` bytes.
unsafe fn http_bytes(host: &str, path: &str, max: usize) -> Option<Vec<u8>> {
    let s = WinHttpOpen(wide("Pawpal").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0);
    if s.is_null() { return None; }
    let c = WinHttpConnect(s, wide(host).as_ptr(), 443, 0);
    let r = if c.is_null() { null_mut() } else { WinHttpOpenRequest(c, wide("GET").as_ptr(), wide(path).as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE) };
    let mut ok = !r.is_null() && WinHttpSendRequest(r, null(), 0, null(), 0, 0, 0) != 0 && WinHttpReceiveResponse(r, null_mut()) != 0;
    if ok {
        let mut code = 0u32;
        let mut len = 4u32;
        WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), &mut code as *mut u32 as *mut c_void, &mut len, null_mut());
        ok = code == 200;
    }
    let mut out = Vec::new();
    if ok {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut got = 0u32;
            if WinHttpReadData(r, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut got) == 0 { ok = false; break; }
            if got == 0 { break; }
            out.extend_from_slice(&buf[..got as usize]);
            if out.len() > max { ok = false; break; }
        }
    }
    for h in [r, c, s] { if !h.is_null() { WinHttpCloseHandle(h); } }
    ok.then_some(out)
}
unsafe fn http_get(host: &str, path: &str) -> Option<String> { String::from_utf8(http_bytes(host, path, 1 << 20)?).ok() }

/// First release asset whose name ends in .exe.
fn exe_asset(body: &str) -> Option<String> {
    body.match_indices("\"browser_download_url\"")
        .filter_map(|(i, _)| json_str(&body[i..], "browser_download_url"))
        .find(|u| u.to_ascii_lowercase().ends_with(".exe"))
}

/// Download the new exe and swap it in: the running exe is renamed to pawpal.old.exe
/// (Windows allows renaming a running exe), the new one takes its name and is started.
unsafe fn install_update(url: &str) -> Option<()> {
    let rest = url.strip_prefix("https://github.com/")?;
    let bytes = http_bytes("github.com", &format!("/{rest}"), 64 << 20)?;
    if bytes.len() < 100_000 || !bytes.starts_with(b"MZ") { return None; } // not a Windows program
    let exe = std::env::current_exe().ok()?;
    let new = exe.with_file_name("pawpal.new.exe");
    let old = exe.with_file_name("pawpal.old.exe");
    std::fs::write(&new, &bytes).ok()?;
    let _ = std::fs::remove_file(&old);
    if std::fs::rename(&exe, &old).is_err() { let _ = std::fs::remove_file(&new); return None; }
    if std::fs::rename(&new, &exe).is_err() { let _ = std::fs::rename(&old, &exe); return None; }
    std::process::Command::new(&exe).arg("--updated").spawn().ok()?;
    Some(())
}
/// Left over from the last update; removed on the next start.
pub fn cleanup_update() {
    if let Ok(exe) = std::env::current_exe() { let _ = std::fs::remove_file(exe.with_file_name("pawpal.old.exe")); }
}

/// A quiet check is running or showing its question (so checks never stack up).
static ASKING: AtomicBool = AtomicBool::new(false);
/// The version the user said no to; quiet checks do not ask about it again.
static DECLINED: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Asks GitHub for the latest release of `repo` (owner/name) on a worker thread.
/// If it is newer, offers to install it; `quiet` (the automatic check) says nothing unless there is an update.
pub fn check_update(repo: String, owner: HWND, app: HWND, quiet: bool) {
    if quiet && ASKING.swap(true, Ordering::Relaxed) { return; }
    let (owner, app) = (owner as usize, app as usize);
    std::thread::spawn(move || unsafe {
        check_update_now(&repo, owner as HWND, app as HWND, quiet);
        if quiet { ASKING.store(false, Ordering::Relaxed); }
    });
}
unsafe fn check_update_now(repo: &str, owner: HWND, app: HWND, quiet: bool) {
        use crate::i18n::t;
        if quiet { std::thread::sleep(std::time::Duration::from_secs(30)); }
        let title = wide("Pawpal");
        let say = |text: &str, style| MessageBoxW(owner, wide(text).as_ptr(), title.as_ptr(), style);
        let repo = repo.trim();
        let valid = repo.split('/').count() == 2 && repo.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c)) && !repo.contains("..");
        if !valid {
            if !quiet { say(t("No update source is set."), MB_ICONINFORMATION); }
            return;
        }
        let cur = env!("CARGO_PKG_VERSION");
        let Some(body) = http_get("api.github.com", &format!("/repos/{repo}/releases/latest")) else {
            if !quiet { say(t("Could not reach GitHub. Check your connection and try again."), MB_ICONINFORMATION); }
            return;
        };
        match (json_str(&body, "tag_name"), json_str(&body, "html_url")) {
            (Some(tag), _) if quiet && *DECLINED.lock().unwrap_or_else(|e| e.into_inner()) == tag => {}
            (Some(tag), Some(url)) if newer(&tag, cur) && url.starts_with("https://github.com/") => {
                let decline = || *DECLINED.lock().unwrap_or_else(|e| e.into_inner()) = tag.clone();
                let head = format!("Pawpal {tag} {} {cur}.", t("is available. You have"));
                match exe_asset(&body).filter(|u| u.starts_with("https://github.com/")) {
                    Some(asset) => {
                        if say(&format!("{head}\n\n{}", t("Update now?")), MB_YESNO | MB_ICONQUESTION) == IDYES {
                            if install_update(&asset).is_some() {
                                PostMessageW(app, WM_CLOSE, 0, 0); // the new copy waits for this one to exit
                            } else {
                                say(t("The update could not be installed. Pawpal is unchanged."), MB_ICONINFORMATION);
                            }
                        } else {
                            decline();
                        }
                    }
                    None => {
                        if say(&format!("{head}\n\n{}", t("Open the download page?")), MB_YESNO | MB_ICONQUESTION) == IDYES {
                            ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(&url).as_ptr(), null(), null(), SW_SHOWNORMAL);
                        } else {
                            decline();
                        }
                    }
                }
            }
            (Some(_), _) => { if !quiet { say(&format!("{} ({cur}).", t("You have the latest version")), MB_ICONINFORMATION); } }
            _ => { if !quiet { say(t("No releases found for that repository."), MB_ICONINFORMATION); } }
        }
}

// ---------- weather (opt-in) ----------
/// Outfit bits picked from the local weather; 0 when off or unknown.
pub static WX: AtomicU32 = AtomicU32::new(0);
pub static WX_ON: AtomicBool = AtomicBool::new(false);

/// "Light rain +12°C" (wttr.in one-line format) -> rain hat, beanie or sunglasses.
pub fn wx_bits(text: &str, hour: u8) -> u32 {
    use crate::cfg::{BEANIE, RAINHAT, SUNGLASSES};
    let t = text.to_lowercase();
    let temp = t.find('°').and_then(|i| {
        let j = t[..i].rfind(['+', '-', ' '])?;
        t[j..i].trim().parse::<i32>().ok()
    });
    if ["rain", "drizzle", "shower", "thunder"].iter().any(|w| t.contains(w)) { RAINHAT }
    else if t.contains("snow") || t.contains("sleet") || t.contains("ice") || temp.is_some_and(|c| c <= 4) { BEANIE }
    else if (t.contains("sunny") || t.contains("clear")) && (8..19).contains(&hour) { SUNGLASSES }
    else { 0 }
}

/// Asks wttr.in for the current weather every 30 minutes while weather outfits are on.
/// wttr.in sees your IP address (it uses it to find your city unless `weather_city` is set).
pub fn spawn_weather(city: String) {
    std::thread::spawn(move || {
        let enc: String = city.trim().chars().filter(|c| c.is_alphanumeric() || " -,".contains(*c)).map(|c| if c == ' ' { '+' } else { c }).collect();
        let path = format!("/{enc}?format=%25C+%25t&m");
        let mut next = std::time::Instant::now();
        loop {
            if !WX_ON.load(Ordering::Relaxed) {
                WX.store(0, Ordering::Relaxed);
                next = std::time::Instant::now();
            } else if std::time::Instant::now() >= next {
                let ok = unsafe { http_get("wttr.in", &path) };
                let bits = ok.as_deref().map_or(0, |b| wx_bits(b, crate::cfg::hour()));
                WX.store(bits, Ordering::Relaxed);
                next = std::time::Instant::now() + std::time::Duration::from_secs(if ok.is_some() { 1800 } else { 300 });
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    });
}

// ---------- the active window's top edge (for perching) ----------
/// (left, right, top) of the foreground window's visible frame, if it is a normal window.
pub fn active_edge(own: &[HWND]) -> Option<(i32, i32, i32)> {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() || own.contains(&h) || IsIconic(h) != 0 || IsZoomed(h) != 0 || IsWindowVisible(h) == 0 { return None; }
        let mut cls = [0u16; 32];
        let n = GetClassNameW(h, cls.as_mut_ptr(), 32) as usize;
        let name = String::from_utf16_lossy(&cls[..n]);
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&name.as_str()) { return None; }
        let mut r: RECT = zeroed();
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut RECT as *mut c_void, size_of::<RECT>() as u32) < 0 { return None; }
        (r.right - r.left >= 260 && r.bottom - r.top >= 150).then_some((r.left, r.right, r.top))
    }
}

// ---------- light / dark ----------
pub fn dark_mode() -> bool {
    let mut v = 1u32;
    let mut sz = 4u32;
    let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), wide("AppsUseLightTheme").as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut v as *mut u32 as *mut c_void, &mut sz) == 0 && v == 0 }
}
/// Dark or light title bar and rounded corners (Windows 11; ignored elsewhere).
pub fn style_frame(h: HWND, dark: bool) {
    unsafe {
        let d = dark as i32;
        DwmSetWindowAttribute(h, 20 /*DWMWA_USE_IMMERSIVE_DARK_MODE*/, &d as *const i32 as *const c_void, 4);
        let round = 2i32;
        DwmSetWindowAttribute(h, 33 /*DWMWA_WINDOW_CORNER_PREFERENCE*/, &round as *const i32 as *const c_void, 4);
    }
}

// ---------- icons ----------
pub fn make_hicon(pm: &Pixmap) -> HICON {
    unsafe {
        let (w, h) = (pm.width(), pm.height());
        let mut bi: BITMAPINFO = zeroed();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w as i32;
        bi.bmiHeader.biHeight = -(h as i32);
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let color = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
        for (d, p) in dst.chunks_exact_mut(4).zip(pm.pixels()) {
            let c = p.demultiply(); // icons want straight alpha
            d[0] = c.blue(); d[1] = c.green(); d[2] = c.red(); d[3] = c.alpha();
        }
        let mask_bits = vec![0u8; (w.div_ceil(32) * 4 * h) as usize];
        let mask = CreateBitmap(w as i32, h as i32, 1, 1, mask_bits.as_ptr() as *const c_void);
        let ii = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&ii);
        DeleteObject(mask);
        DeleteObject(color);
        icon
    }
}

/// .ico file with one 32-bit image, for the installer's shortcut.
pub fn write_ico(path: &str, pm: &Pixmap) -> std::io::Result<()> {
    let (w, h) = (pm.width(), pm.height());
    let mask_row = w.div_ceil(32) * 4;
    let img = 40 + w * h * 4 + mask_row * h;
    let mut b: Vec<u8> = vec![0, 0, 1, 0, 1, 0, w as u8, h as u8, 0, 0];
    b.extend(1u16.to_le_bytes());
    b.extend(32u16.to_le_bytes());
    b.extend(img.to_le_bytes());
    b.extend(22u32.to_le_bytes());
    b.extend(40u32.to_le_bytes());
    b.extend((w as i32).to_le_bytes());
    b.extend((h as i32 * 2).to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(32u16.to_le_bytes());
    b.extend(0u32.to_le_bytes());
    b.extend((w * h * 4).to_le_bytes());
    b.extend([0u8; 16]);
    for y in (0..h).rev() {
        for x in 0..w {
            let c = pm.pixel(x, y).expect("pixel").demultiply();
            b.extend([c.blue(), c.green(), c.red(), c.alpha()]);
        }
    }
    b.extend(vec![0u8; (mask_row * h) as usize]);
    std::fs::write(path, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn update_parsing() {
        let body = r#"{"url":"x","html_url": "https://github.com/a/b/releases/tag/v1.2.0","tag_name":"v1.2.0"}"#;
        assert_eq!(json_str(body, "tag_name").as_deref(), Some("v1.2.0"));
        assert!(newer("v1.2.0", "0.2.0"));
        assert!(!newer("v0.2.0", "0.2.0"));
        assert!(newer("0.10.0", "0.9.9"));
        let rel = r#"{"assets":[{"browser_download_url":"https://github.com/a/b/releases/download/v1/notes.txt"},{"browser_download_url":"https://github.com/a/b/releases/download/v1/pawpal.exe"}]}"#;
        assert_eq!(exe_asset(rel).as_deref(), Some("https://github.com/a/b/releases/download/v1/pawpal.exe"));
    }
    #[test]
    fn weather_words() {
        use crate::cfg::{BEANIE, RAINHAT, SUNGLASSES};
        assert_eq!(wx_bits("Light rain +12°C", 12), RAINHAT);
        assert_eq!(wx_bits("Partly cloudy -3°C", 12), BEANIE);
        assert_eq!(wx_bits("Sunny +25°C", 13), SUNGLASSES);
        assert_eq!(wx_bits("Sunny +25°C", 22), 0);
        assert_eq!(wx_bits("Overcast +9°C", 12), 0);
    }
}
