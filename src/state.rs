//! Input and animation state. Pure logic: no drawing, no window calls.
//! Keys are tracked by physical scan code, so the lit key matches the physical keyboard in any layout.
use crate::cfg::*;
use crate::draw::{DOG, FROG};
use std::{collections::VecDeque, f32::consts::PI, time::Instant};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
};

// ---------- scene geometry (logical px) ----------
pub const W: f32 = 270.0;
pub const H: f32 = 250.0;
pub const U: f32 = 10.0; // key unit
pub const KX: f32 = 50.0;
pub const KY: f32 = 186.0; // top key row (space bar, nearest the pet)
pub const RP: f32 = 10.0; // row pitch
pub const KH: f32 = 9.0;
pub const MX: f32 = 23.0; // mouse centre: the pet's right = your left
pub const MY: f32 = 210.0;
pub const HOME_Y: f32 = KY + 2.0 * RP + 4.5;
pub const LREST: (f32, f32) = (KX + 4.75 * U, HOME_Y);
pub const RREST: (f32, f32) = (KX + 10.25 * U, HOME_Y);
pub const BUDDY_W: f32 = 60.0; // extra room on the right for the friend
pub const WW: f32 = 130.0; // walker window
pub const WH: f32 = 95.0;
pub const MOUSE: u32 = 0x1_0000; // pseudo key: paw is on the mouse
pub const DREAM: f32 = 20.0;
pub const SLEEP: f32 = 60.0;
pub const ROAM_AT: f32 = 40.0; // seconds without keys/clicks before it wanders off
pub const ROAM_NAP: f32 = 150.0;
pub const BACKSPACE: u32 = 0x0E;
const SPACE: u32 = 0x39;
const CAPS: u32 = 0x3A;
// desk props, right of the keyboard
pub const PEN: (f32, f32) = (226.0, 238.0);
pub const TOMATO: (f32, f32) = (226.0, 216.0);
pub const MUG: (f32, f32) = (254.0, 222.0);
pub const TREAT: (f32, f32) = (125.0, 176.0);
pub const TRICK_LEN: f32 = 2.4;
pub const PAT_LEN: f32 = 2.2; // one click = one full pat (happy eyes, tilt, two rounds of hearts)
pub const TREAT_LEN: f32 = 3.4;
// idle tricks
pub const GROOM: u8 = 1;
pub const TAIL: u8 = 2;
pub const KNOCK: u8 = 3;
pub const SIP: u8 = 4;
// shortcut reactions
pub const NOD: u8 = 1; // Ctrl+S
pub const FACEPALM: u8 = 2; // Ctrl+Z
pub const WINK: u8 = 3; // Ctrl+V after Ctrl+C

pub struct Key { pub code: u32, pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

fn row(out: &mut Vec<Key>, r: usize, x0: f32, items: &[(u32, f32)]) {
    let mut x = x0;
    for &(code, w) in items {
        if code != 0 { out.push(Key { code, x, y: KY + r as f32 * RP, w: w * U, h: KH }); }
        x += w * U;
    }
}
fn run(a: u32, b: u32) -> Vec<(u32, f32)> { (a..=b).map(|c| (c, 1.0)).collect() }

/// 60% keyboard by set-1 scan code (0xE0xx = extended), as the pet sees it.
pub fn layout() -> Vec<Key> {
    let mut o = vec![];
    let cat = |parts: &[&[(u32, f32)]]| parts.concat();
    row(&mut o, 0, KX, &cat(&[&[(0x01, 1.0)], &run(0x02, 0x0D), &[(0x0E, 2.0)]])); // Esc takes the ` spot, as on 60% boards
    row(&mut o, 1, KX, &cat(&[&[(0x0F, 1.5)], &run(0x10, 0x1B), &[(0x2B, 1.5)]]));
    row(&mut o, 2, KX, &cat(&[&[(0x3A, 1.75)], &run(0x1E, 0x28), &[(0x1C, 2.25)]]));
    row(&mut o, 3, KX, &cat(&[&[(0x2A, 2.25)], &run(0x2C, 0x35), &[(0x36, 2.75)]]));
    row(&mut o, 4, KX, &[(0x1D, 1.5), (0xE05B, 1.25), (0x38, 1.25), (SPACE, 7.0), (0xE038, 1.25), (0xE05D, 1.25), (0xE01D, 1.5)]);
    // the pet sits behind the keyboard facing you, so its keyboard is turned 180° from your view
    for k in o.iter_mut() {
        k.x = 2.0 * KX + 15.0 * U - k.x - k.w;
        k.y = 2.0 * KY + 4.0 * RP + KH - k.y - k.h;
    }
    o
}

#[derive(Clone, Copy)]
pub struct Paw { pub x: f32, pub y: f32, pub tx: f32, pub ty: f32, pub down: bool, pub vk: u32, pub last: f32, pub up: f32 }
fn paw(p: (f32, f32)) -> Paw { Paw { x: p.0, y: p.1, tx: p.0, ty: p.1, down: false, vk: 0, last: -10.0, up: -10.0 } }

/// A jump: start time, from (x, y), to (x, y).
pub type Hop = (f32, f32, f32, f32, f32);

/// Where the pet is. Positions are screen px: x = centre of the walker, y = the line its feet stand on.
#[derive(Clone, Copy, PartialEq)]
pub enum Roam {
    Desk,
    Out { x: f32, y: f32, target: f32, pause: f32, dir: f32, hop: Option<Hop> },
    Back { x: f32, y: f32, dir: f32 },
}

pub struct Step { pub iv: u32, pub desk: bool, pub walker: bool }

pub struct St {
    pub cfg: Cfg, pub keys: Vec<Key>, pub held: Vec<u32>, pub lp: Paw, pub rp: Paw, pub on_mouse: bool, space_left: bool,
    pub mbtn: [bool; 3], pub wheel: f32, pub mdx: f32, pub mdy: f32,
    pub cur: (i32, i32), pub win: (i32, i32), pub floor: i32, pub mon: (i32, i32), pub sc: f32, pub desk_cx: f32, pub walk_pos: (i32, i32),
    t0: Instant, pub last_in: f32, last_hard: f32, last_move: f32, pub last_key: f32,
    pub active_until: f32, pub blink_at: f32, pub wake_at: f32, pub pat: Option<f32>,
    last_tick: f32, pub tail: f32, mode: u8, pub wstate: u8,
    pub presses: VecDeque<f32>, pub bs: VecDeque<f32>,
    pub twitch: (f32, f32), next_twitch: f32, pub flick: f32, next_flick: f32,
    pub alert: f32, pub music: f32, pub pw: bool,
    pub brk_show: bool, pub work_since: f32, snooze: f32,
    pub day: i32, stats_dirty: bool, last_save: f32, pub season: u32, pub hour: u8,
    pub roam: Roam, pub wphase: f32, pub swat: bool, pub chasing: bool,
    /// top edge of the active window the pet may sit on: left, right, top (screen px)
    pub edge: Option<(i32, i32, i32)>,
    pub caps: bool,
    pub react: (f32, u8), copied: f32,
    pub fire: f32, hot_since: f32,
    pub treat: Option<(f32, u8)>,
    pub yawn_at: f32, next_yawn: f32,
    pub trick: (f32, u8), next_trick: f32, pub pen_gone: f32,
    /// pomodoro: start of the current phase, true = focus
    pub pomo: Option<(f32, bool)>, pomo_drawn: f32,
    pub held_up: bool, pub shake_at: f32,
    /// -1 grumpy .. 1 happy; typing lifts it, backspace storms and hunger pull it down
    pub mood: f32,
    /// mouse held on the head; chin rubbing builds `chin` until a big happy burst
    pub petting: bool, pub pet_since: f32, pub chin: f32, pub chin_burst: f32,
    pub earned_at: f32, pub event: u8,
    pub toy: Option<Toy>,
}

/// A toy rolling along the front of the desk. `x` is in scene units, `spin` its turn in radians.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Toy { pub kind: u8, pub x: f32, pub vx: f32, pub spin: f32, pub play_until: f32, pub next_swat: f32, pub swat_at: f32, pub next_play: f32 }
pub const TOY_R: f32 = 7.0;
pub const TOY_Y: f32 = 241.0;

pub fn rnd(x: f32) -> f32 { ((x * 12.9898).sin() * 43758.545).fract().abs() }

impl St {
    pub fn new(cfg: Cfg) -> St {
        St {
            day: today(), hour: hour(), cfg, keys: layout(), held: vec![], lp: paw(LREST), rp: paw(RREST), on_mouse: false, space_left: false,
            mbtn: [false; 3], wheel: 0.0, mdx: 0.0, mdy: 0.0,
            cur: (0, 0), win: (0, 0), floor: 0, mon: (0, 1920), sc: 1.0, desk_cx: 0.0, walk_pos: (0, 0),
            t0: Instant::now(), last_in: 0.0, last_hard: 0.0, last_move: -10.0, last_key: -10.0,
            active_until: 1.0, blink_at: 2.0, wake_at: -10.0, pat: None,
            last_tick: 0.0, tail: 0.0, mode: 0, wstate: 0,
            presses: VecDeque::new(), bs: VecDeque::new(),
            twitch: (-10.0, 1.0), next_twitch: 4.0, flick: -10.0, next_flick: 7.0,
            alert: -10.0, music: 0.0, pw: false,
            brk_show: false, work_since: 0.0, snooze: 0.0,
            stats_dirty: false, last_save: 0.0, season: 0,
            roam: Roam::Desk, wphase: 0.0, swat: false, chasing: false, edge: None,
            caps: false, react: (-10.0, 0), copied: -100.0, fire: 0.0, hot_since: -1.0, treat: None,
            yawn_at: -10.0, next_yawn: 30.0, trick: (-10.0, 0), next_trick: 0.0, pen_gone: -100.0,
            pomo: None, pomo_drawn: 0.0, held_up: false, shake_at: -10.0,
            toy: None, mood: 0.0, petting: false, pet_since: 0.0, chin: 0.0, chin_burst: -10.0, earned_at: -10.0, event: 0,
        }
    }
    pub fn now(&self) -> f32 { self.t0.elapsed().as_secs_f32() }
    /// Extra scene width on the right for the friend.
    pub fn bud(&self) -> f32 { if self.cfg.buddy { BUDDY_W } else { 0.0 } }
    pub fn mode_at(&self, n: f32) -> u8 {
        let idle = n - self.last_in;
        if idle > SLEEP { 2 } else if idle > DREAM { 1 } else { 0 }
    }
    pub fn wpm(&self, n: f32) -> f32 { self.presses.iter().filter(|&&t| n - t < 10.0).count() as f32 * 1.2 }
    pub fn frown(&self, n: f32) -> bool { self.bs.iter().filter(|&&t| n - t < 2.0).count() >= 4 }
    pub fn dancing(&self, n: f32) -> bool { self.cfg.music && self.music > 0.04 && self.mode_at(n) < 2 }
    pub fn night(&self) -> bool { self.hour < 5 }
    /// Held on the head long enough to purr.
    pub fn purring(&self, n: f32) -> bool { self.petting && n - self.pet_since > 0.5 }
    /// Put a toy on the desk (or swap it); the pet plays with it straight away.
    pub fn give_toy(&mut self, kind: u8) {
        let n = self.now();
        self.toy = Some(Toy { kind, x: 236.0, vx: -260.0, spin: 0.0, play_until: n + 8.0, next_swat: n + 1.0, swat_at: -10.0, next_play: n + 50.0 });
        self.active_until = n + 0.5;
    }
    /// Where the pet is looking while it plays: the toy's x, if it is playing or the toy is rolling.
    pub fn toy_focus(&self, n: f32) -> Option<f32> {
        self.toy.filter(|t| n < t.play_until || t.vx != 0.0).map(|t| t.x)
    }
    /// A click at scene (x, y) on the toy kicks it away from the pointer. True if it hit.
    pub fn kick_toy(&mut self, x: f32, y: f32) -> bool {
        let n = self.now();
        let Some(t) = self.toy.as_mut() else { return false };
        if (x - t.x).abs() > TOY_R + 6.0 || (y - TOY_Y).abs() > TOY_R + 6.0 { return false; }
        t.vx = if x < t.x { 380.0 } else { -380.0 };
        t.play_until = t.play_until.max(n + 5.0);
        self.active_until = n + 0.5;
        true
    }
    fn toy_step(&mut self, n: f32, dt: f32, idle: bool) {
        let Some(t) = self.toy.as_mut() else { return };
        let playing = n < t.play_until;
        if playing && t.vx.abs() < 60.0 && n > t.next_swat {
            // a swat sends it back toward the middle, a bit at random
            let dir = if t.x < 125.0 { 1.0 } else { -1.0 };
            t.vx = dir * (170.0 + rnd(n) * 230.0);
            t.swat_at = n;
            t.next_swat = n + 0.8 + rnd(n * 1.7) * 0.9;
        }
        t.x += t.vx * dt;
        let (lo, hi) = (TOY_R + 6.0, W - TOY_R - 6.0);
        if t.x < lo { t.x = lo; t.vx = t.vx.abs() * 0.6; }
        if t.x > hi { t.x = hi; t.vx = -t.vx.abs() * 0.6; }
        t.vx *= (1.0 - dt * 1.8).max(0.0);
        if t.vx.abs() < 6.0 { t.vx = 0.0; }
        t.spin += t.vx * dt / TOY_R;
        if !playing && idle && n > t.next_play {
            t.play_until = n + 6.0;
            t.next_play = n + 40.0 + rnd(n * 0.7) * 30.0;
        }
    }
    pub fn hungry(&self) -> bool { self.cfg.hunger > 0.7 }
    /// Eat one treat from the bag. False when the bag is empty.
    pub fn feed(&mut self) -> bool {
        let n = self.now();
        if self.cfg.bag == 0 || self.treat.is_some() { return false; }
        self.cfg.bag -= 1;
        self.cfg.hunger = (self.cfg.hunger - 0.5).max(0.0);
        self.mood = (self.mood + 0.3).min(1.0);
        self.treat = Some((n, (self.cfg.treats % 2) as u8));
        self.stats_dirty = true;
        self.active_until = n + 0.8;
        true
    }
    /// Pointer moved while petting, in scene coordinates: rubbing under the chin builds up.
    pub fn rub(&mut self, x: f32, y: f32, dist: f32) {
        let n = self.now();
        if (x - 125.0).abs() < 34.0 && (112.0..146.0).contains(&y) {
            self.chin += dist * 0.012;
            if self.chin > 1.0 {
                self.chin = 0.0;
                self.chin_burst = n;
                self.mood = (self.mood + 0.25).min(1.0);
            }
        }
        self.active_until = n + 0.5;
    }
    pub fn morning(&self) -> bool { (6..11).contains(&self.hour) }
    pub fn trick_kind(&self, n: f32) -> u8 { if n - self.trick.0 < TRICK_LEN { self.trick.1 } else { 0 } }
    pub fn react_kind(&self, n: f32) -> u8 { if n - self.react.0 < 1.2 { self.react.1 } else { 0 } }
    /// The pen on the desk: None = gone, Some(0) = lying there, Some(p) = falling (p in 0..1].
    pub fn pen(&self, n: f32) -> Option<f32> {
        let t = n - self.pen_gone;
        if t < 0.0 || t > 60.0 { Some(0.0) } else if t < 0.7 { Some(t / 0.7 + 0.001) } else { None }
    }
    /// Pomodoro: (focus?, fraction of the phase left).
    pub fn pomo_left(&self, n: f32) -> Option<(bool, f32)> {
        self.pomo.map(|(t0, focus)| {
            let len = if focus { FOCUS_MIN } else { REST_MIN } * 60.0;
            (focus, (1.0 - (n - t0) / len).clamp(0.0, 1.0))
        })
    }
    pub fn toggle_pomo(&mut self) {
        let n = self.now();
        if self.pomo.take().is_some() {
            self.brk_show = false;
        } else {
            self.pomo = Some((n, true));
        }
        self.active_until = n + 0.8;
    }
    fn find(&self, code: u32) -> Option<&Key> {
        // some keyboards send "fake" extended shifts around nav keys; treat them as the real shifts
        let code = if code == 0xE02A || code == 0xE036 { code & 0xFF } else { code };
        self.keys.iter().find(|k| k.code == code)
    }
    fn poke(&mut self, hard: bool) {
        let n = self.now();
        let idle = n - self.last_in;
        if idle > 120.0 { self.work_since = n; } // came back from a break
        if idle > SLEEP && self.roam == Roam::Desk { self.wake_at = n; }
        if hard {
            self.last_hard = n;
            self.trick.0 = -10.0;
            if let Roam::Out { x, y, dir, .. } = self.roam { self.roam = Roam::Back { x, y, dir }; }
        }
        self.last_in = n;
        self.active_until = n + 0.8;
    }
    /// Which paw takes this key: true = the paw on your left (the pet's right, its mouse paw).
    fn hand(&mut self, code: u32, x: f32) -> bool {
        if code == SPACE {
            self.space_left = !self.space_left;
            !self.on_mouse && self.space_left
        } else {
            x < KX + 7.5 * U
        }
    }
    /// Stats keep counts and timestamps only, never which key.
    fn count(&mut self, n: f32, code: u32) {
        self.presses.push_back(n);
        while self.presses.front().is_some_and(|&t| n - t > 10.0) { self.presses.pop_front(); }
        if code == BACKSPACE {
            self.bs.push_back(n);
            self.mood = (self.mood - 0.03).max(-1.0);
        } else {
            self.mood = (self.mood + 0.004).min(1.0);
        }
        while self.bs.front().is_some_and(|&t| n - t > 2.0) { self.bs.pop_front(); }
        if self.cfg.day != self.day {
            self.cfg.streak = if self.cfg.day == self.day - 1 { self.cfg.streak + 1 } else { 1 };
            self.cfg.day = self.day;
            self.cfg.today = 0;
        }
        self.cfg.today += 1;
        self.cfg.total += 1;
        if self.cfg.total % 1000 == 0 {
            self.cfg.bag = (self.cfg.bag + 1).min(999); // a treat for the bag; you feed it when it is hungry
            self.earned_at = n;
        }
        let w = self.wpm(n) as u32;
        if w > self.cfg.peak { self.cfg.peak = w; }
        self.stats_dirty = true;
    }
    pub fn key(&mut self, raw: u32, down: bool) {
        self.poke(true);
        let n = self.now();
        let code = self.find(raw).map_or(raw, |k| k.code);
        if !down {
            self.held.retain(|&v| v != code);
            for p in [&mut self.lp, &mut self.rp] {
                if p.vk == code && p.down { p.down = false; p.up = n; }
            }
            return;
        }
        if self.held.contains(&code) { return; } // auto-repeat
        if self.held.iter().any(|&c| c == 0x1D || c == 0xE01D) {
            match code {
                0x1F => self.react = (n, NOD),
                0x2C => self.react = (n, FACEPALM),
                0x2E => self.copied = n,
                0x2F if n - self.copied < 20.0 => self.react = (n, WINK),
                _ => {}
            }
        }
        if code == CAPS { self.caps = !self.caps; }
        self.held.push(code);
        self.last_key = n;
        self.count(n, code);
        // keys a 60% board lacks (F-row, arrows, numpad, media) get a tap at its edge, unlit
        let (x, y) = self.find(code).map_or((KX + 0.5 * U, HOME_Y), |k| (k.x + k.w / 2.0, k.y + k.h / 2.0));
        let left = self.hand(code, x);
        if self.roam != Roam::Desk || self.pw || self.brk_show || self.held_up { return; } // paws are away or busy
        let (x, y) = if self.cfg.privacy { if left { LREST } else { RREST } } else { (x, y) };
        let p = if left { self.on_mouse = false; &mut self.lp } else { &mut self.rp };
        *p = Paw { tx: x, ty: y, down: true, vk: code, last: n, ..*p };
    }
    pub fn mouse(&mut self, msg: u32, x: i32, y: i32, data: u32) {
        let n = self.now();
        let (dx, dy) = ((x - self.cur.0) as f32, (y - self.cur.1) as f32);
        self.cur = (x, y);
        // moving the pointer doesn't call a wandering pet back (it chases it instead); clicks do
        if msg == WM_MOUSEMOVE { self.last_move = n; self.poke(false); } else { self.poke(true); }
        if msg == WM_MOUSEMOVE && self.lp.down && self.lp.vk != MOUSE { return; } // busy typing
        match msg {
            WM_MOUSEMOVE => {
                // the pet's mouse faces it, so its motion is turned 180° from yours
                self.mdx = (self.mdx - dx * 0.04).clamp(-5.0, 5.0);
                self.mdy = (self.mdy - dy * 0.04).clamp(-4.0, 4.0);
            }
            WM_LBUTTONDOWN => self.mbtn[0] = true,
            WM_LBUTTONUP => self.mbtn[0] = false,
            WM_RBUTTONDOWN => self.mbtn[1] = true,
            WM_RBUTTONUP => self.mbtn[1] = false,
            WM_MBUTTONDOWN => self.mbtn[2] = true,
            WM_MBUTTONUP => self.mbtn[2] = false,
            WM_MOUSEWHEEL => self.wheel += if (data >> 16) as i16 > 0 { 1.0 } else { -1.0 },
            _ => return,
        }
        if self.pw || self.brk_show || self.held_up { return; }
        self.on_mouse = true;
        let down = self.mbtn.iter().any(|&b| b);
        let up = if self.lp.down && !down { n } else { self.lp.up };
        self.lp = Paw { down, vk: MOUSE, last: n, up, ..self.lp };
    }
    pub fn on_head(&self, x: f32, y: f32) -> bool { ((x - 125.0) / 62.0).powi(2) + ((y - 90.0) / 50.0).powi(2) < 1.0 }
    pub fn dismiss_break(&mut self) {
        let n = self.now();
        self.brk_show = false;
        self.snooze = n + 600.0;
        self.active_until = n + 0.8;
    }

    /// Advance one frame. Says how soon to tick again and which windows need drawing.
    pub fn step(&mut self) -> Step {
        let n = self.now();
        let dt = (n - self.last_tick).clamp(0.0, 0.1);
        self.last_tick = n;
        let k = 1.0 - (-dt * 22.0).exp();
        let mode = self.mode_at(n);
        let was_desk = self.roam == Roam::Desk;
        let mut redraw = false;
        let idle_toy = mode == 0 && self.roam == Roam::Desk && n - self.last_key > 20.0;
        self.toy_step(n, dt, idle_toy);

        // pomodoro: 25 min focus, then a 5 min break with the sign up, repeat
        if let Some((focus, left)) = self.pomo_left(n) {
            if left <= 0.0 {
                self.pomo = Some((n, !focus));
                self.brk_show = focus;
                self.alert = n;
            }
            if n - self.pomo_drawn > 5.0 { self.pomo_drawn = n; redraw = true; } // the timer ring moves slowly
        } else {
            // break reminder
            let mins = BREAKS[self.cfg.brk].1 as f32;
            if mins > 0.0 && !self.brk_show && n > self.snooze && n - self.work_since > mins * 60.0 && n - self.last_in < 60.0 {
                self.brk_show = true;
                self.active_until = n + 0.8;
            }
            if self.brk_show && (mins == 0.0 || n - self.last_in > 120.0) {
                self.brk_show = false;
                self.active_until = n + 0.8;
            }
        }

        if !self.petting && self.pat.is_some_and(|p0| n - p0 > PAT_LEN) { self.pat = None; self.active_until = n + 0.3; }
        // hunger grows while you are at the computer (about 3 active hours from full to hungry)
        if n - self.last_in < 60.0 {
            self.cfg.hunger = (self.cfg.hunger + dt / (4.2 * 3600.0)).min(1.0);
            self.stats_dirty = true;
        }
        self.mood -= self.mood * (1.0 - (-dt / 900.0).exp());
        if self.cfg.hunger > 0.95 { self.mood = self.mood.min(-0.5); }

        // typing streak fire: builds after a few seconds above 80 WPM, fades when you slow down
        if self.wpm(n) > 80.0 {
            if self.hot_since < 0.0 { self.hot_since = n; }
            self.fire = self.fire.max(((n - self.hot_since - 3.0) / 6.0).clamp(0.0, 1.0));
        } else {
            self.hot_since = -1.0;
            self.fire = (self.fire - dt * 0.5).max(0.0);
        }
        if let Some((t0, _)) = self.treat {
            if n - t0 > TREAT_LEN {
                self.treat = None;
                self.cfg.treats += 1;
                self.stats_dirty = true;
            }
        }

        // wandering
        let mut walking = false;
        let mut wstate = 0u8; // 1 walk, 2 sit, 3 nap, 4 swat
        if was_desk && self.cfg.roam && n - self.last_hard > ROAM_AT && !self.brk_show && !self.pw && self.pat.is_none() && mode < 2
            && self.desk_cx > 0.0 && !self.held_up
        {
            self.roam = Roam::Out { x: self.desk_cx, y: self.floor as f32, target: self.desk_cx, pause: n + 0.5, dir: 1.0, hop: None };
        }
        let sc = self.sc;
        let fl = self.floor as f32;
        self.chasing = false;
        match self.roam {
            Roam::Desk => {}
            Roam::Out { mut x, mut y, mut target, mut pause, mut dir, mut hop } => {
                self.swat = false;
                let (lo, hi) = (self.mon.0 as f32 + 40.0 * sc, (self.mon.1 as f32 - 40.0 * sc).max(self.mon.0 as f32 + 40.0 * sc));
                let on_floor = (y - fl).abs() < 1.0;
                let edge = self.edge.filter(|_| self.cfg.perch).map(|(l, r, t)| (l as f32 + 30.0 * sc, r as f32 - 30.0 * sc, t as f32));
                let perched_ok = edge.is_some_and(|(l, r, t)| (t - y).abs() < 2.0 && x >= l - 1.0 && x <= r + 1.0);
                if let Some((t0, x0, y0, x1, y1)) = hop {
                    let p = ((n - t0) / 0.6).min(1.0);
                    x = x0 + (x1 - x0) * p;
                    y = y0 + (y1 - y0) * p - (p * PI).sin() * 70.0 * sc;
                    dir = if x1 >= x0 { 1.0 } else { -1.0 };
                    walking = true;
                    wstate = 1;
                    if p >= 1.0 {
                        hop = None;
                        (x, y) = (x1, y1);
                        pause = n + 3.0 + rnd(n) * 6.0;
                    }
                } else if !on_floor && !perched_ok {
                    hop = Some((n, x, y, x, fl)); // the window moved or closed under it
                } else if n - self.last_hard > ROAM_NAP {
                    wstate = 3;
                } else {
                    let (cx, cy) = (self.cur.0 as f32, self.cur.1 as f32);
                    let chase = on_floor && n - self.last_move < 2.0 && cy > fl - 320.0 * sc && cy < fl + 40.0 * sc;
                    self.chasing = chase;
                    if chase { target = cx.clamp(lo, hi); pause = 0.0; }
                    if !on_floor { if let Some((l, r, _)) = edge { target = target.clamp(l, r.max(l)); } }
                    let d = target - x;
                    self.swat = chase && d.abs() < 28.0 * sc;
                    if d.abs() > 3.0 && n > pause && !self.swat {
                        let speed = if chase { 120.0 } else { 55.0 } * sc;
                        x += (speed * dt).min(d.abs()) * d.signum();
                        dir = d.signum();
                        self.wphase += dt * if chase { 15.0 } else { 9.0 };
                        walking = true;
                        wstate = 1;
                    } else {
                        if n > pause && !chase {
                            pause = n + 3.0 + rnd(n) * 7.0;
                            let r = rnd(n * 5.7);
                            if on_floor {
                                match edge.filter(|e| r < 0.35 && e.1 > e.0) {
                                    Some((l, rr, t)) => hop = Some((n, x, y, l + rnd(n * 2.9) * (rr - l), t)), // jump onto the window
                                    None => target = lo + rnd(n * 3.1) * (hi - lo),
                                }
                            } else if r < 0.4 {
                                let tx = (x + (rnd(n * 4.1) - 0.5) * 200.0 * sc).clamp(lo, hi);
                                hop = Some((n, x, y, tx, fl)); // hop back down
                            } else if let Some((l, rr, _)) = edge {
                                target = l + rnd(n * 3.1) * (rr - l).max(0.0);
                            }
                        }
                        wstate = if self.swat { 4 } else { 2 };
                    }
                }
                self.roam = Roam::Out { x, y, target, pause, dir, hop };
            }
            Roam::Back { mut x, mut y, .. } => {
                let d = self.desk_cx - x;
                y = (y + 900.0 * sc * dt).min(fl); // drop down from a perch
                if d.abs() < 6.0 * sc && y >= fl {
                    self.roam = Roam::Desk;
                    self.wake_at = n; // stretch on arrival
                    self.active_until = n + 0.8;
                } else {
                    x += (520.0 * sc * dt).min(d.abs()) * d.signum();
                    self.wphase += dt * 18.0;
                    walking = true;
                    wstate = 1;
                    self.roam = Roam::Back { x, y, dir: d.signum() };
                }
            }
        }
        let home = self.roam == Roam::Desk;

        // night yawns and idle tricks
        if n > self.next_yawn {
            if self.night() && home && mode < 2 { self.yawn_at = n; }
            self.next_yawn = n + 25.0 + rnd(n * 1.9) * 35.0;
        }
        if self.cfg.tricks && home && mode == 1 && !self.pw && !self.brk_show && self.pat.is_none() && n > self.next_trick {
            let mut kinds = vec![GROOM, TAIL];
            if self.pen(n) == Some(0.0) { kinds.push(KNOCK); }
            if self.morning() { kinds.push(SIP); }
            let kind = kinds[(rnd(n * 6.3) * kinds.len() as f32) as usize % kinds.len()];
            self.trick = (n, kind);
            if kind == KNOCK { self.pen_gone = n + 1.0; }
            self.next_trick = n + 8.0 + rnd(n * 2.7) * 8.0;
        }
        let tr = self.trick_kind(n);
        let tt = n - self.trick.0;

        // paw targets: special poses first, then typing/mouse
        let wake = n - self.wake_at;
        let react = self.react_kind(n);
        let wiggle = (n * 10.0).sin() * 3.0;
        let (lo, ro): (Option<(f32, f32)>, Option<(f32, f32)>) = if self.pw {
            let ey = if self.cfg.species == FROG { 78.0 } else { 106.0 }; // frog eyes sit on top of the head
            (Some((104.0, ey)), Some((146.0, ey)))
        } else if self.brk_show {
            (Some((88.0, 184.0)), Some((162.0, 184.0)))
        } else if wake > 0.15 && wake < 1.1 {
            (Some((86.0, 72.0)), Some((164.0, 72.0)))
        } else if react == FACEPALM {
            (None, Some((140.0, 104.0)))
        } else if tr == GROOM {
            (Some((112.0 + wiggle, 124.0)), None)
        } else if tr == KNOCK && tt > 0.4 && tt < 1.4 {
            (None, Some((PEN.0 - 6.0 + (tt - 0.4).min(0.6) * 20.0, PEN.1 - 6.0)))
        } else if tr == SIP {
            (None, Some((146.0, 124.0)))
        } else {
            (None, None)
        };
        if let Some(t) = lo { self.lp = Paw { tx: t.0, ty: t.1, down: false, ..self.lp }; }
        if let Some(t) = ro { self.rp = Paw { tx: t.0, ty: t.1, down: false, ..self.rp }; }
        if ro.is_none() && !self.rp.down && n - self.rp.last > 1.2 { (self.rp.tx, self.rp.ty) = RREST; }
        if lo.is_none() {
            if self.on_mouse {
                // palm on the back of the mouse (the end nearest the pet), buttons toward you
                if !self.lp.down || self.lp.vk == MOUSE { (self.lp.tx, self.lp.ty) = (MX + self.mdx, MY - 2.0 + self.mdy); }
            } else if !self.lp.down && n - self.lp.last > 1.2 {
                (self.lp.tx, self.lp.ty) = LREST;
            }
        }
        let mut moving = false;
        for p in [&mut self.lp, &mut self.rp] {
            let (ex, ey) = (p.tx - p.x, p.ty - p.y);
            if ex.abs() + ey.abs() > 0.15 { p.x += ex * k; p.y += ey * k; moving = true; } else { p.x = p.tx; p.y = p.ty; }
        }
        let d = 1.0 - (-dt * 4.0).exp();
        self.mdx -= self.mdx * d;
        self.mdy -= self.mdy * d;

        // idle life: blinks, ear twitches, tail flicks
        if n > self.blink_at + 0.14 { self.blink_at = n + 2.5 + rnd(n) * 4.0; }
        let awake_home = mode == 0 && home;
        if n > self.next_twitch {
            if awake_home { self.twitch = (n, if rnd(n * 1.3) > 0.5 { 1.0 } else { -1.0 }); }
            self.next_twitch = n + 5.0 + rnd(n * 1.7) * 9.0;
        }
        if n > self.next_flick {
            if awake_home { self.flick = n; }
            self.next_flick = n + 6.0 + rnd(n * 2.3) * 10.0;
        }
        let anim = n - self.twitch.0 < 0.3 || n - self.flick < 0.6 || n - self.alert < 1.5 || wake < 1.3 || tr != 0 || react != 0
            || n - self.yawn_at < 1.5 || self.treat.is_some() || self.fire > 0.0 || self.pen(n).is_some_and(|p| p > 0.0)
            || n - self.shake_at < 1.0 || self.held_up || self.petting || n - self.chin_burst < 1.2 || n - self.earned_at < 1.6
            || (self.event == EV_NEWYEAR && (n % 12.0) < 2.6) || self.toy.is_some_and(|t| t.vx != 0.0 || n < t.play_until || n - t.swat_at < 0.4) || (self.hungry() && n % 10.0 < 3.3) || (self.cfg.kb_theme == THEME_RGB && n < self.active_until + 2.0);
        let fast_desk = n < self.active_until || moving || self.pat.is_some() || anim || (mode < 2 && self.blink_at - n < 0.3);
        let dance = self.dancing(n);
        // while away, the desk redraws only for input (keys, mouse) or on the frame the pet leaves
        let desk = if home { fast_desk || mode == 2 || dance || mode != self.mode || redraw } else { n < self.active_until || was_desk || redraw };
        let walker = (!home && (walking || wstate == 3 || wstate != self.wstate || n < self.active_until)) || (home && !was_desk);
        self.mode = mode;
        self.wstate = wstate;
        if desk || walker {
            let wag = self.cfg.species == DOG && n < self.active_until;
            self.tail += dt.min(0.05) * if mode == 2 { 0.6 } else if wag { 9.0 } else { 2.4 };
        }
        if self.stats_dirty && n - self.last_save > 10.0 {
            self.cfg.save();
            self.stats_dirty = false;
            self.last_save = n;
        }
        let fast = (home && fast_desk) || walking || (!home && n < self.active_until);
        let iv = if fast { 33 } else if dance && home { 66 } else if (home && mode == 2) || wstate == 3 { 90 } else { 300 };
        Step { iv, desk, walker }
    }
}

#[cfg(test)]
impl St {
    pub fn next_twitch_off(&mut self) { self.next_twitch = 1e9; self.next_flick = 1e9; self.next_trick = 1e9; self.next_yawn = 1e9; }
    pub fn settle(&mut self) { for p in [&mut self.lp, &mut self.rp] { p.x = p.tx; p.y = p.ty; } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rows_are_15_units_and_turned_toward_the_pet() {
        let keys = layout();
        for r in 0..5 {
            let y = KY + r as f32 * RP;
            let row: Vec<&Key> = keys.iter().filter(|k| k.y == y).collect();
            let w: f32 = row.iter().map(|k| k.w).sum();
            assert!((w - 15.0 * U).abs() < 0.01, "row {r} is {w}");
            assert!(row.iter().all(|k| k.x >= KX - 0.01 && k.x + k.w <= KX + 15.0 * U + 0.01));
        }
        let at = |c: u32| keys.iter().find(|k| k.code == c).unwrap();
        assert_eq!(at(0x39).y, KY); // space bar nearest the pet
        assert!(at(0x10).x > at(0x19).x); // Q on your right, P on your left
    }
    #[test]
    fn scancodes_split_hands_and_count_without_keys() {
        let mut s = St::new(Cfg::default());
        s.key(0x10, true); // Q: the pet's left paw, on your right
        assert!(s.rp.down && s.rp.vk == 0x10);
        s.key(0x19, true); // P
        assert!(s.lp.down && s.lp.vk == 0x19);
        s.key(0x10, false);
        assert!(!s.rp.down && !s.held.contains(&0x10));
        s.key(0xE036, true); // right shift reported as extended falls back to 0x36
        assert!(s.held.contains(&0x36));
        assert_eq!(s.cfg.today, 3);
        assert_eq!(s.presses.len(), 3);
    }
    #[test]
    fn backspace_spam_frowns() {
        let mut s = St::new(Cfg::default());
        for _ in 0..4 { s.key(BACKSPACE, true); s.key(BACKSPACE, false); }
        assert!(s.frown(s.now()));
    }
    #[test]
    fn shortcuts_caps_and_treats() {
        let mut s = St::new(Cfg::default());
        s.key(0x1D, true); // Ctrl
        s.key(0x2E, true); s.key(0x2E, false); // C
        s.key(0x2F, true); s.key(0x2F, false); // V
        assert_eq!(s.react_kind(s.now()), WINK);
        s.key(0x1F, true); // S
        assert_eq!(s.react_kind(s.now()), NOD);
        s.key(0x1D, false);
        s.key(CAPS, true); s.key(CAPS, true); // auto-repeat must not toggle twice
        assert!(s.caps);
        s.cfg.total = 999;
        let bag = s.cfg.bag;
        s.key(0x20, true); s.key(0x20, false);
        assert_eq!(s.cfg.bag, bag + 1);
        assert!(s.feed() && s.treat.is_some() && s.cfg.bag == bag);
    }
    #[test]
    fn pat_ends_by_itself() {
        let mut s = St::new(Cfg::default());
        s.pat = Some(s.now());
        s.step();
        assert!(s.pat.is_some());
        s.pat = Some(s.now() - PAT_LEN - 0.1);
        s.step();
        assert!(s.pat.is_none());
    }
    #[test]
    fn mood_and_petting() {
        let mut s = St::new(Cfg::default());
        for _ in 0..30 { s.key(BACKSPACE, true); s.key(BACKSPACE, false); }
        assert!(s.mood < -0.4);
        s.cfg.bag = 0;
        assert!(!s.feed());
        s.petting = true;
        s.pet_since = s.now() - 1.0;
        s.pat = Some(s.now() - 10.0);
        s.step();
        assert!(s.pat.is_some() && s.purring(s.now())); // held: does not run out
        for _ in 0..40 { s.rub(125.0, 128.0, 4.0); }
        assert!(s.now() - s.chin_burst < 1.0);
    }
    #[test]
    fn toy_rolls_and_stops() {
        let mut s = St::new(Cfg::default());
        s.give_toy(0);
        let t0 = s.toy.unwrap();
        s.toy.as_mut().unwrap().play_until = -1.0; // not playing: it should roll out and come to rest
        for _ in 0..400 { s.toy_step(s.now(), 0.02, false); }
        let t = s.toy.unwrap();
        assert!(t.x < t0.x && t.vx == 0.0 && t.x >= TOY_R);
        assert!(s.kick_toy(t.x + 3.0, TOY_Y) && s.toy.unwrap().vx < 0.0);
        assert!(!s.kick_toy(t.x + 60.0, TOY_Y));
    }
    #[test]
    fn pomodoro_cycles() {
        let mut s = St::new(Cfg::default());
        s.toggle_pomo();
        s.pomo = Some((s.now() - FOCUS_MIN * 60.0 - 1.0, true));
        s.step();
        assert!(s.brk_show && s.pomo.is_some_and(|p| !p.1));
        s.toggle_pomo();
        assert!(s.pomo.is_none() && !s.brk_show);
    }
}
