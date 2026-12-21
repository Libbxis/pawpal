//! Turkish / English. Text is written in English in the code and looked up here when Turkish is on.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub static TR: AtomicBool = AtomicBool::new(true);
pub const LANGS: [&str; 2] = ["English", "Türkçe"];
pub fn set_lang(tr: bool) { TR.store(tr, Relaxed); }
pub fn tr() -> bool { TR.load(Relaxed) }

/// The current language's version of `s`; `s` itself when English or not in the table.
pub fn t(s: &str) -> &str {
    if !tr() { return s; }
    TABLE.iter().find(|p| p.0 == s).map_or(s, |p| p.1)
}

const TABLE: &[(&str, &str)] = &[
    // animals, coats, patterns
    ("Cat", "Kedi"), ("Dog", "Köpek"), ("Fox", "Tilki"), ("Bunny", "Tavşan"), ("Frog", "Kurbağa"),
    ("Hamster", "Hamster"), ("Panda", "Panda"), ("Penguin", "Penguen"), ("Red panda", "Kızıl panda"),
    ("Scottish fold", "Scottish fold"), ("Ragdoll", "Ragdoll"), ("Axolotl", "Aksolotl"),
    ("Orange tabby", "Turuncu tekir"), ("Brown tabby", "Kahverengi tekir"), ("Gray tabby", "Gri tekir"), ("Cream", "Krem"),
    ("Tuxedo", "Smokin"), ("Black", "Siyah"), ("White", "Beyaz"), ("Blue-gray", "Mavi-gri"), ("Calico", "Üç renkli"),
    ("Tortoiseshell", "Kaplumbağa"), ("Siamese", "Siyam"), ("Flame point", "Alev uçlu"),
    ("Custom 1", "Özel 1"), ("Custom 2", "Özel 2"), ("Custom 3", "Özel 3"),
    ("Solid", "Düz"), ("Tabby", "Tekir"), ("Patches", "Benekli"), ("Points", "Uçlar"),
    // sizes, breaks, outfits, themes
    ("Small", "Küçük"), ("Big", "Büyük"),
    ("Off", "Kapalı"), ("Every 25 min", "25 dk'da bir"), ("Every 50 min", "50 dk'da bir"), ("Every 90 min", "90 dk'da bir"),
    ("Santa hat", "Noel şapkası"), ("Scarf", "Atkı"), ("Bow", "Fiyonk"), ("Headphones", "Kulaklık"), ("Glasses", "Gözlük"),
    ("Crown", "Taç"), ("Seasonal", "Mevsimlik"),
    ("Classic", "Klasik"), ("Light", "Açık"), ("Wood", "Ahşap"), ("Custom", "Özel"),
    // settings pages
    ("Pet", "Dostun"), ("Look", "Görünüm"), ("Keyboard", "Klavye"), ("Behaviour", "Davranış"), ("Focus", "Odak"), ("General", "Genel"),
    ("Your pet", "Dostun"), ("Version ", "Sürüm "),
    ("Animal", "Hayvan"), ("Coat", "Tüy"), ("Friend", "Arkadaş"),
    ("The last three are custom coats: change them on the Look page.", "Son üçü özel tüyler: Görünüm sayfasından değiştir."),
    ("Second pet", "İkinci dost"),
    ("A small friend sits next to the desk. It naps while you type.", "Masanın yanında küçük bir arkadaş oturur. Sen yazarken uyur."),
    ("Pattern", "Desen"), ("Custom colours", "Özel renkler"), ("Edits a custom coat", "Özel tüyü düzenler"),
    ("Base", "Ana"), ("Accent", "Vurgu"), ("Patch", "Leke"), ("Belly", "Karın"), ("Eyes", "Göz"),
    ("Size", "Boyut"), ("Opacity", "Opaklık"), ("Outfits", "Kıyafetler"),
    ("Theme", "Tema"), ("Plate", "Kasa"), ("Keys", "Tuşlar"), ("Glow", "Işık"), ("Mouse", "Fare"), ("Reset", "Sıfırla"),
    ("Pick any colour to switch to the Custom theme. RGB animates while you type.", "Renk seçince Özel temaya geçer. RGB sen yazarken hareket eder."),
    // behaviour switches
    ("Watch the pointer", "İmleci izle"), ("Eyes follow your mouse", "Gözleri fareni takip eder"),
    ("Wander when idle", "Boşta gezin"), ("Walks along the taskbar", "Görev çubuğunda yürür"),
    ("Sit on windows", "Pencerelere otur"), ("Jumps onto the active window", "Etkin pencerenin üstüne zıplar"),
    ("Feather toy", "Tüy oyuncak"), ("Chases a feather on the pointer", "İmleçteki tüyü kovalar"),
    ("Idle tricks", "Boşta numaralar"), ("Grooms, chases tail, knocks the pen", "Yalanır, kuyruk kovalar, kalemi düşürür"),
    ("Dance to music", "Müzikle dans"), ("Bops when audio plays", "Ses çalınca sallanır"),
    ("Shy on passwords", "Şifrede utangaç"), ("Covers its eyes on password fields", "Şifre alanında gözlerini kapatır"),
    ("Weather outfits", "Hava durumu kıyafeti"), ("Asks wttr.in (sends your IP)", "wttr.in'e sorar (IP adresin gider)"),
    ("Hide in full screen", "Tam ekranda gizlen"), ("Games, videos, slides", "Oyun, video, sunum"),
    ("Click-through", "Tıklama geçirgen"),
    ("Privacy mode", "Gizlilik modu"), ("Hide which keys light up  ·  Ctrl+Alt+P", "Basılan tuşları gösterme  ·  Ctrl+Alt+P"),
    ("Green screen", "Yeşil ekran"), ("For streaming overlays", "Yayın kaplamaları için"),
    ("Start with Windows", "Windows ile başlat"), ("Launch when you sign in", "Oturum açınca başlar"),
    ("A friend that naps while you type", "Sen yazarken uyuyan arkadaş"),
    // focus
    ("Ready", "Hazır"), ("Break", "Mola"), ("min", "dk"),
    ("min focus,", "dk odak,"), ("min break.", "dk mola."),
    ("A tomato timer sits on the desk.", "Masada bir domates sayacı durur."),
    ("On breaks your pet holds a sign.", "Molada dostun bir tabela tutar."),
    ("Stop", "Durdur"), ("Start focus", "Odaklan"),
    ("Break reminder (when the timer is off)", "Mola hatırlatıcı (sayaç kapalıyken)"),
    // general / stats
    ("keys today", "bugünkü tuş"), ("peak WPM", "en yüksek WPM"), ("day streak", "gün seri"), ("days streak", "gün seri"),
    ("keys all time", "toplam tuş"), ("treats eaten", "yenen ödül"), ("keys to the next treat", "sonraki ödüle kalan tuş"),
    ("Only counts are stored, never which keys.", "Yalnızca sayılar saklanır, hangi tuşlar olduğu asla."),
    ("Language", "Dil"), ("Check for updates", "Güncellemeleri denetle"), ("Quit Pawpal", "Pawpal'dan çık"),
    // menu
    ("Settings…", "Ayarlar…"), ("Outfit", "Kıyafet"), ("Seasonal outfits", "Mevsimlik kıyafetler"),
    ("Click-through lock", "Tıklama geçirgen kilit"), ("Focus timer (25 + 5 min)", "Odak sayacı (25 + 5 dk)"),
    ("Dismiss break reminder", "Mola hatırlatıcısını kapat"),
    // tray tooltip
    ("Today", "Bugün"), ("keys", "tuş"), ("Peak", "En yüksek"), ("Streak", "Seri"), ("days", "gün"), ("All time", "Toplam"),
    // updates
    ("No update source is set.", "Güncelleme kaynağı ayarlı değil."),
    ("Could not reach GitHub. Check your connection and try again.", "GitHub'a ulaşılamadı. Bağlantını kontrol edip tekrar dene."),
    ("Update now?", "Şimdi güncellensin mi?"),
    ("is available. You have", "çıktı. Sendeki sürüm"),
    ("Open the download page?", "İndirme sayfası açılsın mı?"),
    ("You have the latest version", "En son sürüm sende"),
    ("No releases found for that repository.", "Bu depoda sürüm bulunamadı."),
    ("The update could not be installed. Pawpal is unchanged.", "Güncelleme kurulamadı. Pawpal değişmedi."),
    // care, sound, updates, colour picker
    ("Feed a treat", "Ödül ver"), ("Feed", "Besle"), ("Hunger", "Açlık"), ("Care", "Bakım"),
    ("Treats in the bag", "Torbadaki ödül"), ("One every 1000 keys", "Her 1000 tuşta bir"),
    ("This animal always wears its own colours.", "Bu hayvanın renkleri sabittir."),
    ("Purr sound", "Mırlama sesi"), ("Purrs while you hold its head", "Başını tutunca mırlar"),
    ("Automatic update checks", "Otomatik güncelleme denetimi"), ("Looks for a new version every 6 hours", "6 saatte bir yeni sürüme bakar"),
    ("It plays when you rest.", "Sen dinlenirken oynar."), ("Treats", "Ödül"), ("Lock", "Kilit"), ("Privacy", "Gizlilik"),
    ("Toys", "Oyuncaklar"), ("Ball", "Top"), ("Yarn", "Yün yumağı"), ("Put toys away", "Oyuncakları kaldır"),
    ("Pick a colour", "Renk seç"), ("New", "Yeni"), ("Current", "Şimdiki"), ("Apply", "Uygula"), ("Cancel", "Vazgeç"),
    ("Hold its head to pet it longer. Rub under the chin.", "Daha uzun sevmek için başını tut. Çenesinin altını kaşı."),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lookup() {
        set_lang(true);
        assert_eq!(t("Cat"), "Kedi");
        assert_eq!(t("not in table"), "not in table");
        set_lang(false);
        assert_eq!(t("Cat"), "Cat");
        set_lang(true);
        // no duplicate English keys
        for (i, a) in TABLE.iter().enumerate() { assert!(TABLE[i + 1..].iter().all(|b| b.0 != a.0), "{}", a.0); }
    }
}
