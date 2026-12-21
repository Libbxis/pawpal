//! Settings file, coat data, keystroke stats and dates.
use crate::draw::{Pat, PATS};
use crate::i18n::t;
use std::mem::zeroed;
use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};

#[derive(Clone, Copy, PartialEq)]
pub struct Coat { pub base: u32, pub accent: u32, pub extra: u32, pub belly: u32, pub eye: u32, pub pat: Pat }
pub const NONE: u32 = u32::MAX;
const fn coat(base: u32, accent: u32, extra: u32, belly: u32, eye: u32, pat: Pat) -> Coat {
    Coat { base, accent, extra, belly, eye, pat }
}
pub const BUILTIN: [(&str, Coat); 12] = [
    ("Orange tabby", coat(0xF2A24A, 0xD47428, 0, 0xFCE6C8, 0x7CC24E, Pat::Tabby)),
    ("Brown tabby", coat(0xA77B53, 0x6A4529, 0, 0xEBD7BC, 0xD9B23A, Pat::Tabby)),
    ("Gray tabby", coat(0xA4A9B0, 0x6B7179, 0, 0xE9EBEE, 0x93C64F, Pat::Tabby)),
    ("Cream", coat(0xF3DDB6, 0xE0B884, 0, 0xFBF2E1, 0xB08A3C, Pat::Tabby)),
    ("Tuxedo", coat(0x2B2B30, 0x2B2B30, 0, 0xF5F4F0, 0xE3C443, Pat::Tux)),
    ("Black", coat(0x2A2A30, 0x2A2A30, 0, NONE, 0xF2C230, Pat::Solid)),
    ("White", coat(0xF8F6F1, 0xF8F6F1, 0, NONE, 0x58A8E6, Pat::Solid)),
    ("Blue-gray", coat(0x7E8B9A, 0x7E8B9A, 0, 0xB4BEC9, 0xE9B53B, Pat::Solid)),
    ("Calico", coat(0xF8F4EC, 0xE8954A, 0x34343A, NONE, 0xC9A63B, Pat::Calico)),
    ("Tortoiseshell", coat(0x3B302C, 0xC56F2E, 0xE2B27A, NONE, 0xD99A2B, Pat::Calico)),
    ("Siamese", coat(0xF0E5D2, 0x5B4337, 0, NONE, 0x5AA8EA, Pat::Points)),
    ("Flame point", coat(0xF7EBDD, 0xE39555, 0, NONE, 0x6FB4F0, Pat::Points)),
];
pub const NCOATS: usize = 15; // 12 built-in + 3 custom slots
pub fn coat_name(i: usize) -> &'static str {
    if i < 12 { BUILTIN[i].0 } else { ["Custom 1", "Custom 2", "Custom 3"][(i - 12).min(2)] }
}

pub const SPECIES: [&str; 13] = ["Cat", "Dog", "Fox", "Bunny", "Frog", "Hamster", "Panda", "Penguin", "Red panda", "Scottish fold", "Ragdoll", "Axolotl", "Siamese"];
pub const SIZES: [(&str, f32); 4] = [("Mini", 0.55), ("Small", 0.75), ("Normal", 1.0), ("Big", 1.35)];
pub const OPAC: [(&str, u8); 4] = [("100%", 100), ("85%", 85), ("70%", 70), ("50%", 50)];
pub const BREAKS: [(&str, u32); 4] = [("Off", 0), ("Every 25 min", 25), ("Every 50 min", 50), ("Every 90 min", 90)];
pub const OUTFITS: [&str; 7] = ["Santa hat", "Scarf", "Bow", "Headphones", "Glasses", "Crown", "Bandana"];
pub const SANTA: u32 = 1;
pub const SCARF: u32 = 2;
pub const BOW: u32 = 4;
pub const HEADPHONES: u32 = 8;
pub const GLASSES: u32 = 16;
pub const CROWN: u32 = 32;
pub const BANDANA: u32 = 64;
pub const WITCH: u32 = 256; // seasonal only
pub const PARTY: u32 = 512; // seasonal only
pub const RAINHAT: u32 = 1024; // weather only
pub const BEANIE: u32 = 2048; // weather only
pub const SUNGLASSES: u32 = 4096; // weather only
pub const KB_DEFAULT: [u32; 4] = [0x2B2E36, 0xECE8E1, 0xFFB547, 0xECE8E1]; // plate, keys, glow, mouse
pub const KB_THEMES: [(&str, [u32; 4]); 6] = [
    ("Classic", KB_DEFAULT),
    ("Light", [0xD5D9E2, 0xFFFFFF, 0x5B8DEF, 0xFFFFFF]),
    ("Wood", [0x8B5A2B, 0xF3E6D0, 0xFFB547, 0xF3E6D0]),
    ("Pastel", [0xF5C6D6, 0xFFF7FA, 0x8FD6C4, 0xCDE6F7]),
    ("Retro", [0xD6CDB6, 0xEFE8D6, 0xE0703A, 0xE6DECB]),
    ("RGB", [0x1D1F24, 0x30333B, 0xFFFFFF, 0x30333B]),
];
pub const THEME_WOOD: usize = 2;
pub const THEME_RETRO: usize = 4;
pub const THEME_RGB: usize = 5;
pub const THEME_CUSTOM: usize = 6;
pub const FOCUS_MIN: f32 = 25.0;
pub const REST_MIN: f32 = 5.0;

// command ids shared by the menu, hotkeys and the settings window
pub const ID_COAT: usize = 100;
pub const ID_BUDDY_COAT: usize = 150;
pub const ID_SIZE: usize = 200;
pub const ID_SPECIES: usize = 250; // +0..12
pub const SP_END: usize = ID_SPECIES + 12;
pub const ID_BUDDY_SPECIES: usize = 270; // +0..12
pub const BSP_END: usize = ID_BUDDY_SPECIES + 12;
pub const ID_OPAC: usize = 300;
pub const ID_BREAK: usize = 350;
pub const ID_THEME: usize = 360; // +0..6
pub const ID_LANG: usize = 370; // +0 English, +1 Turkish
pub const ID_OUTFIT: usize = 400;
pub const ID_SEASONAL: usize = 410;
pub const ID_LOCK: usize = 500;
pub const ID_PRIV: usize = 501;
pub const ID_GREEN: usize = 502;
pub const ID_FOLLOW: usize = 503;
pub const ID_ROAM: usize = 504;
pub const ID_MUSIC: usize = 505;
pub const ID_HIDEFS: usize = 506;
pub const ID_PW: usize = 507;
pub const ID_AUTOSTART: usize = 508;
pub const ID_BUDDY: usize = 509;
pub const ID_WEATHER: usize = 510;
pub const ID_PERCH: usize = 511;
pub const ID_FEATHER: usize = 512;
pub const ID_TRICKS: usize = 513;
pub const ID_SOUND: usize = 514;
pub const ID_AUTOUPD: usize = 515;
pub const ID_TOY: usize = 516; // +0 ball, +1 yarn
pub const ID_TOY_AWAY: usize = 518;
pub const ID_DISMISS: usize = 600;
pub const ID_SETTINGS: usize = 601;
pub const ID_UPDATE: usize = 602;
pub const ID_RESET_KB: usize = 603;
pub const ID_POMO: usize = 604;
pub const ID_FEED: usize = 605;
pub const ID_COLOR: usize = 700; // +0..4 base, accent, patch, belly, eyes
pub const ID_PAT: usize = 710; // +pattern index
pub const ID_KBCOLOR: usize = 720; // +0..3 plate, keys, glow, mouse
pub const ID_QUIT: usize = 799;

#[derive(Clone)]
pub struct Cfg {
    pub species: usize, pub coat: usize, pub buddy_species: usize, pub buddy_coat: usize, pub size: usize, pub opac: usize, pub brk: usize,
    /// each animal's own coat, for the pet and for the friend; `coat` / `buddy_coat` are the current animal's
    pub coats: [usize; 13], pub buddy_coats: [usize; 13],
    pub outfit: u32, pub custom: [Coat; 3], pub kb: [u32; 4], pub kb_theme: usize,
    pub seasonal: bool, pub locked: bool, pub privacy: bool, pub green: bool, pub follow: bool,
    pub roam: bool, pub music: bool, pub hide_fs: bool, pub auto_pw: bool, pub buddy: bool,
    pub weather: bool, pub perch: bool, pub feather: bool, pub tricks: bool,
    pub x: i32, pub y: i32,
    pub sound: bool, pub auto_update: bool,
    pub day: i32, pub today: u32, pub total: u64, pub peak: u32, pub streak: u32, pub treats: u64,
    /// treats waiting in the bag, and how hungry the pet is (0 full .. 1 starving)
    pub bag: u32, pub hunger: f32,
    pub update_repo: String, pub weather_city: String,
    /// Turkish (default) or English
    pub tr: bool,
}

impl Default for Cfg {
    fn default() -> Cfg {
        Cfg {
            species: 0, coat: 0, buddy_species: 0, buddy_coat: 10, coats: DEFAULT_COATS, buddy_coats: BUDDY_COATS, size: 2, opac: 0, brk: 2, outfit: 0, custom: [BUILTIN[0].1; 3],
            kb: KB_DEFAULT, kb_theme: 0,
            seasonal: true, locked: false, privacy: false, green: false, follow: true,
            roam: true, music: true, hide_fs: true, auto_pw: true, buddy: false,
            weather: false, perch: true, feather: true, tricks: true, sound: true, auto_update: true, bag: 3, hunger: 0.2,
            x: i32::MIN, y: i32::MIN, day: 0, today: 0, total: 0, peak: 0, streak: 0, treats: 0, update_repo: String::new(), weather_city: String::new(), tr: true,
        }
    }
}

/// Starting coat of each animal: orange cat, brown dog, orange fox, cream bunny (the others wear their own colours).
const DEFAULT_COATS: [usize; 13] = [0, 1, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const BUDDY_COATS: [usize; 13] = [10, 5, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0];

pub fn theme_name(i: usize) -> &'static str { if i < KB_THEMES.len() { KB_THEMES[i].0 } else { "Custom" } }

impl Cfg {
    /// Plate, keys, glow, mouse colours for the chosen keyboard theme.
    pub fn kb_pal(&self) -> [u32; 4] { if self.kb_theme < KB_THEMES.len() { KB_THEMES[self.kb_theme].1 } else { self.kb } }
    pub fn coat_at(&self, i: usize) -> Coat {
        if i < 12 { BUILTIN[i].1 } else { self.custom[(i - 12).min(2)] }
    }
    /// The coat animal `sp` wears as the pet, and as the friend.
    pub fn coat_of(&self, sp: usize) -> usize { if sp == self.species { self.coat } else { self.coats[sp] } }
    pub fn buddy_coat_of(&self, sp: usize) -> usize { if sp == self.buddy_species { self.buddy_coat } else { self.buddy_coats[sp] } }
    /// Switch animal: the old one keeps its coat, the new one gets back its own.
    pub fn set_species(&mut self, sp: usize) {
        self.coats[self.species] = self.coat;
        self.species = sp;
        self.coat = self.coats[sp];
    }
    pub fn set_buddy_species(&mut self, sp: usize) {
        self.buddy_coats[self.buddy_species] = self.buddy_coat;
        self.buddy_species = sp;
        self.buddy_coat = self.buddy_coats[sp];
    }
    /// Editing a built-in coat copies it into a custom slot first: one no other animal wears, if there is one.
    pub fn ensure_custom(&mut self) {
        if self.coat < 12 {
            let used = |i: usize| (0..13).any(|sp| sp != self.species && self.coat_of(sp) == i) || self.buddy_coat == i;
            let slot = (0..3).find(|&k| !used(12 + k)).unwrap_or(0);
            self.custom[slot] = BUILTIN[self.coat].1;
            self.coat = 12 + slot;
        }
    }
    pub fn stats_text(&self, day: i32) -> String {
        let today = if self.day == day { self.today } else { 0 };
        let streak = if self.day >= day - 1 { self.streak } else { 0 };
        let days = if streak == 1 && !crate::i18n::tr() { "day" } else { t("days") };
        format!("{}: {today} {}\n{}: {} WPM\n{}: {streak} {days}\n{}: {} {}",
            t("Today"), t("keys"), t("Peak"), self.peak, t("Streak"), t("All time"), self.total, t("keys"))
    }
    /// (today, streak) as of `day`.
    pub fn today_streak(&self, day: i32) -> (u32, u32) {
        (if self.day == day { self.today } else { 0 }, if self.day >= day - 1 { self.streak } else { 0 })
    }
    pub fn path() -> std::path::PathBuf {
        std::path::PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into())).join("Pawpal")
    }
    pub fn load() -> Cfg {
        std::fs::read_to_string(Self::path().join("config.txt")).map_or_else(|_| Cfg::default(), |s| Cfg::parse(&s))
    }
    pub fn parse(s: &str) -> Cfg {
        let mut c = Cfg::default();
        let mut per_animal = false;
        for l in s.lines() {
            let Some((k, v)) = l.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let n = v.parse::<i64>().unwrap_or(0);
            let ix = |len: usize| (n.max(0) as usize).min(len - 1);
            let b = n != 0;
            let nums = || v.split(',').map(|x| x.trim().parse::<i64>().unwrap_or(0) as u32).collect::<Vec<u32>>();
            match k {
                "species" => c.species = ix(SPECIES.len()),
                "buddy_species" => c.buddy_species = ix(SPECIES.len()),
                "kb_theme" => c.kb_theme = ix(THEME_CUSTOM + 1),
                "weather" => c.weather = b,
                "perch" => c.perch = b,
                "feather" => c.feather = b,
                "tricks" => c.tricks = b,
                "treats" => c.treats = n.max(0) as u64,
                "bag" => c.bag = n.clamp(0, 999) as u32,
                "hunger" => c.hunger = v.parse::<f32>().unwrap_or(0.2).clamp(0.0, 1.0),
                "sound" => c.sound = b,
                "auto_update" => c.auto_update = b,
                "coat" => c.coat = ix(NCOATS),
                "coats" | "buddy_coats" => {
                    let v = nums();
                    let a = if k == "coats" { &mut c.coats } else { &mut c.buddy_coats };
                    for (o, x) in a.iter_mut().zip(v) { *o = (x as usize).min(NCOATS - 1); }
                    per_animal = true;
                }
                "buddy_coat" => c.buddy_coat = ix(NCOATS),
                "size" => c.size = ix(SIZES.len()),
                "opacity" => c.opac = ix(OPAC.len()),
                "break" => c.brk = ix(BREAKS.len()),
                "outfit" => c.outfit = n as u32 & 0x7F,
                "kb" => { let v = nums(); if v.len() == 4 { c.kb.copy_from_slice(&v); } }
                "custom0" | "custom1" | "custom2" => {
                    let v = nums();
                    if v.len() == 6 {
                        let i = (k.as_bytes()[6] - b'0') as usize;
                        c.custom[i] = Coat { base: v[0], accent: v[1], extra: v[2], belly: v[3], eye: v[4], pat: PATS[(v[5] as usize).min(4)] };
                    }
                }
                "seasonal" => c.seasonal = b,
                "locked" => c.locked = b,
                "privacy" => c.privacy = b,
                "green" => c.green = b,
                "follow" => c.follow = b,
                "roam" => c.roam = b,
                "music" => c.music = b,
                "hide_fullscreen" => c.hide_fs = b,
                "password_guard" => c.auto_pw = b,
                "buddy" => c.buddy = b,
                "x" => c.x = n as i32,
                "y" => c.y = n as i32,
                "day" => c.day = n as i32,
                "today" => c.today = n.max(0) as u32,
                "total" => c.total = n.max(0) as u64,
                "peak" => c.peak = n.max(0) as u32,
                "streak" => c.streak = n.max(0) as u32,
                "update_repo" => c.update_repo = v.to_string(),
                "weather_city" => c.weather_city = v.to_string(),
                "lang" => c.tr = v != "en",
                _ => {}
            }
        }
        if per_animal {
            c.coat = c.coats[c.species];
            c.buddy_coat = c.buddy_coats[c.buddy_species];
        } else {
            // config from before 0.6: the one coat belongs to the current animal
            c.coats[c.species] = c.coat;
            c.buddy_coats[c.buddy_species] = c.buddy_coat;
        }
        c
    }
    pub fn save(&self) {
        let p = Self::path();
        let _ = std::fs::create_dir_all(&p);
        // write a temp file, then swap it in: a crash or force close mid-write never leaves a half file
        let tmp = p.join("config.tmp");
        if std::fs::write(&tmp, self.text()).is_ok() { let _ = std::fs::rename(&tmp, p.join("config.txt")); }
    }
    pub fn text(&self) -> String {
        let b = |v: bool| v as u8;
        let list = |f: &dyn Fn(usize) -> usize| (0..13).map(|i| f(i).to_string()).collect::<Vec<_>>().join(",");
        let mut s = format!(
            "species={}\ncoat={}\nbuddy_coat={}\nsize={}\nopacity={}\nbreak={}\noutfit={}\nkb={},{},{},{}\n",
            self.species, self.coat, self.buddy_coat, self.size, self.opac, self.brk, self.outfit, self.kb[0], self.kb[1], self.kb[2], self.kb[3]);
        for (i, c) in self.custom.iter().enumerate() {
            let pat = PATS.iter().position(|&p| p == c.pat).unwrap_or(0);
            s += &format!("custom{i}={},{},{},{},{},{pat}\n", c.base, c.accent, c.extra, c.belly, c.eye);
        }
        s += &format!(
            "seasonal={}\nlocked={}\nprivacy={}\ngreen={}\nfollow={}\nroam={}\nmusic={}\nhide_fullscreen={}\npassword_guard={}\nbuddy={}\nx={}\ny={}\nday={}\ntoday={}\ntotal={}\npeak={}\nstreak={}\nupdate_repo={}\n",
            b(self.seasonal), b(self.locked), b(self.privacy), b(self.green), b(self.follow), b(self.roam), b(self.music), b(self.hide_fs),
            b(self.auto_pw), b(self.buddy), self.x, self.y, self.day, self.today, self.total, self.peak, self.streak, self.update_repo);
        s += &format!("weather_city={}\nlang={}\n", self.weather_city, if self.tr { "tr" } else { "en" });
        s += &format!("bag={}\nhunger={:.3}\nsound={}\nauto_update={}\n", self.bag, self.hunger, b(self.sound), b(self.auto_update));
        s += &format!("buddy_species={}\nkb_theme={}\nweather={}\nperch={}\nfeather={}\ntricks={}\ntreats={}\n",
            self.buddy_species, self.kb_theme, b(self.weather), b(self.perch), b(self.feather), b(self.tricks), self.treats);
        s += &format!("coats={}\nbuddy_coats={}\n", list(&|i| self.coat_of(i)), list(&|i| self.buddy_coat_of(i)));
        s
    }
}

fn local() -> SYSTEMTIME {
    unsafe {
        let mut t: SYSTEMTIME = zeroed();
        GetLocalTime(&mut t);
        t
    }
}
/// Days since 1970-01-01 for a civil date (proleptic Gregorian).
pub fn days(y: i32, m: i32, d: i32) -> i32 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
pub fn today() -> i32 {
    let t = local();
    days(t.wYear as i32, t.wMonth as i32, t.wDay as i32)
}
pub fn hour() -> u8 { local().wHour as u8 }
pub fn seasonal_for(m: u16, d: u16) -> u32 {
    match (m, d) {
        (10, 24..=31) => WITCH,
        (12, 1..=26) => SANTA | SCARF,
        (12, 31) | (1, 1) => PARTY,
        (2, 14) => BOW,
        _ => 0,
    }
}
pub fn seasonal_bits() -> u32 {
    let t = local();
    seasonal_for(t.wMonth, t.wDay)
}

// holiday scenes on the desk
pub const EV_NEWYEAR: u8 = 1;
pub const EV_RAMADAN: u8 = 2;
pub const EV_EID: u8 = 3;
pub const EV_NATIONAL: u8 = 4; // Turkish national days: a flag on the desk
/// First day of Ramadan (as announced in Turkey; may differ by a day elsewhere).
const RAMADAN: [(i32, i32, i32); 11] = [
    (2026, 2, 19), (2027, 2, 8), (2028, 1, 28), (2029, 1, 16), (2030, 1, 6), (2030, 12, 26),
    (2031, 12, 15), (2032, 12, 4), (2033, 11, 23), (2034, 11, 12), (2035, 11, 1),
];
pub fn event_for(y: i32, m: i32, d: i32) -> u8 {
    let day = days(y, m, d);
    for &(ry, rm, rd) in &RAMADAN {
        let start = days(ry, rm, rd);
        if (start..start + 29).contains(&day) { return EV_RAMADAN; }
        if (start + 29..start + 33).contains(&day) { return EV_EID; }
    }
    match (m, d) {
        (12, 31) | (1, 1) => EV_NEWYEAR,
        (4, 23) | (5, 19) | (8, 30) | (10, 29) => EV_NATIONAL,
        _ => 0,
    }
}
pub fn event_now() -> u8 {
    let t = local();
    event_for(t.wYear as i32, t.wMonth as i32, t.wDay as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_animal_keeps_its_coat() {
        let mut c = Cfg::default();
        c.coat = 5; // black cat
        c.set_species(1);
        assert_eq!(c.coat, 1); // the dog still has its brown coat
        c.coat = 6;
        c.set_species(0);
        assert_eq!(c.coat, 5);
        let back = Cfg::parse(&c.text());
        assert_eq!((back.species, back.coat, back.coats[1]), (0, 5, 6));
        // an old config with one coat gives it to the current animal only
        let old = Cfg::parse("species=1\ncoat=7\n");
        assert_eq!((old.coat, old.coats[0], old.coats[1]), (7, 0, 7));
        // editing a built-in coat never takes a custom slot another animal wears
        c.coats[1] = 12;
        c.ensure_custom();
        assert_eq!(c.coat, 13);
    }
    #[test]
    fn day_numbers() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(days(2000, 3, 1) - days(2000, 2, 28), 2); // leap year
        assert_eq!(days(2027, 1, 1) - days(2026, 12, 31), 1);
    }
    #[test]
    fn seasons() {
        assert_eq!(seasonal_for(12, 20), SANTA | SCARF);
        assert_eq!(seasonal_for(10, 31), WITCH);
        assert_eq!(seasonal_for(7, 4), 0);
        assert_eq!(event_for(2026, 12, 31), EV_NEWYEAR);
        assert_eq!(event_for(2027, 2, 20), EV_RAMADAN);
        assert_eq!(event_for(2027, 3, 9), EV_EID);
        assert_eq!(event_for(2027, 10, 29), EV_NATIONAL);
        assert_eq!(event_for(2027, 7, 4), 0);
    }
}
