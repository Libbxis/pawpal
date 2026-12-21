# Pawpal

A small desktop pet for Windows that types along with you. Press a key and its paw presses the same key; use the mouse and it holds its mouse. Leave it alone and it wanders, naps, or sits on your windows.

Masaüstünde seninle birlikte yazan küçük bir evcil hayvan. Bir tuşa bastığında patisi de aynı tuşa basar; fareyi kullanınca o da faresini tutar.

![Pawpal typing](docs/typing.png)

## Download / İndir

1. Open [Releases](../../releases/latest) and download **pawpal.exe**.
2. Double-click it. Pawpal appears above the taskbar; right-click it or the tray icon for settings.

Windows may show a SmartScreen warning because the app is not code-signed: choose **More info → Run anyway**.

Prefer a Start Menu entry? Download **Pawpal-setup.zip**, unzip it, and run `install.ps1` (no admin rights needed).

Pawpal checks this page for new versions when it starts and offers to update itself.

## Features

- 13 animals: cat, Scottish fold, Ragdoll, Siamese, dog, fox, bunny, frog, hamster, panda, penguin, red panda, axolotl
- 12 coats plus custom colours with a built-in colour picker; outfits and seasonal hats
- Moods: happy after a good session, grumpy after a backspace storm; hold its head to pet it and hear it purr, rub under the chin
- Care: it gets hungry; earn a treat every 1,000 keys and feed it from the menu or settings
- Toys: give it a ball or yarn from the menu or settings; it bats it around, and you can kick it too
- Every animal keeps its own colours
- Right-click menu: pick an animal, coat and outfit, feed, play and more from one card
- Holidays: New Year fireworks, a Ramadan lantern, sweets at Eid, a flag on Turkish national days
- Checks for updates by itself every 6 hours (can be turned off)
- Keys light up on a 60% keyboard by physical position, in any keyboard layout
- Typing streak fire, reactions to Ctrl+S / Ctrl+Z / copy-paste, Caps Lock face
- Wanders the taskbar, sits on the active window, chases a feather on your pointer, can be thrown
- Pomodoro timer, break reminders, a second pet, keyboard themes, dancing to music
- Covers its eyes on password fields; privacy mode hides which keys light up
- Turkish and English; light and dark mode

![Settings](docs/settings.png)

## Privacy

Pawpal stores only counts (keys today, peak speed, streak), never which keys you pressed. Settings live in `%APPDATA%\Pawpal\config.txt`. Network use: the update check (GitHub) and, only if you turn it on, weather outfits (wttr.in, which sees your IP address).

## Build

Rust (stable). `cargo build --release`. Set `PAWPAL_REPO=owner/name` at build time to enable update checks against that repository's releases. `cargo test` runs the tests; set `PAWPAL_PREVIEW` to a folder to also render preview images.
