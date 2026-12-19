# Glass Island for PC

A dynamic island for Windows 10 and 11, written in Rust. A black pill sits at
the top centre of your main screen and grows to show what's happening:

- **Music** from any app that shows up in Windows' own media controls
  (Spotify, YouTube in Chrome or Edge, Media Player and others): title,
  artist, album art, progress, and play, pause, next and previous.
- **Volume** when it changes, and mute.
- **Battery** when you plug in or unplug, and when it runs low.
- **Caps Lock** on and off.
- **Clock** (and the date, if you like) when nothing else is going on.
- **Notifications** (experimental, off at first; see below).

Rest the mouse on the island to open it. Move away and it closes.
It hides itself while a game, video or presentation is full screen.
It works offline and never uses the internet.

## Run it

1. Put `GlassIslandPC.exe` somewhere it can stay, for example
   `Documents\Glass Island\`.
2. Double-click it.
3. Windows may show a blue "Windows protected your PC" box, because the app
   isn't signed. Click **More info**, then **Run anyway**. You only do this once.

There's nothing to install. Right-click the island when it's open, or the
tray icon by the clock (it may be under the ^ arrow), for the menu.

## The menu

- **Settings**: turn each part on or off, pick a size, choose 12 or 24-hour time.
- **Clipboard**: turn the copied-text list on or off, keep it after a restart,
  make a click also paste, or clear it.
- **Where it sits**: top of the screen, or on the taskbar.
- **Move back to the centre**: glides the island back to the middle.
- **Hide the island / Show the island**: for when you want it gone for a while.
- **Start with Windows**: off at first. Tick it to start the island when you sign in.
- **Reset to defaults**: puts every setting back and turns off Start with Windows.
- **Remove from this PC**: see below.
- **Quit**

Settings live in `%APPDATA%\GlassIslandPC\settings.json`. You can also edit
that file by hand (Settings > Open settings file); the island picks up the
change within a second.

## On the taskbar (new in 1.3)

Right-click the island or the tray icon, open **Where it sits** and pick
**On the taskbar**. The small island then sits inside your taskbar and
opens upwards when you hover over it. It starts left of the middle when
your app icons are in the middle (Windows 11), and in the middle when they
sit on the left (Windows 10). Drag it to any free spot; it remembers it.

- It follows the taskbar's size, your screen scaling, and the screen the
  taskbar is on.
- A taskbar along the top works too: the island sits in it and opens
  downwards.
- A taskbar on the left or right side has no room for it, so the island
  stays at the top of the screen.
- At the top of the screen it always sits below a taskbar that's up there.

## Move it (new in 1.2)

Hover so the island opens, then press and drag it left or right along the
top of the screen. It stays where you leave it, also after a restart. It
snaps to the middle when you drag near it. To bring it back to the centre,
double-click an empty part of the island, or choose **Move back to the
centre** in the menu.

## Clipboard list (new in 1.2)

When the island is open, a row along its bottom shows the last things you
copied. Click one to copy it again, then paste with Ctrl+V as usual. Click
the clipboard icon or **All** to see the full list: scroll with the wheel,
pin the ones you want to keep (pinned ones stay at the top and aren't
cleared), and **Clear** the rest.

- Only text is kept: the last 25 copies, plus up to 10 pinned.
- Windows tells the island when something is copied; it doesn't check over
  and over.
- Copies that password managers mark as private (KeePass, Bitwarden,
  1Password and others do this) are left out.
- The list is kept in memory only, so it's gone when the island quits.
  If you tick **Remember the list after a restart**, it's saved to
  `%APPDATA%\GlassIslandPC\clipboard.json`; unticking deletes that file.
  Nothing is ever sent anywhere.
- **Clicking a clip also pastes it** (off at first) closes the island and
  presses Ctrl+V in the app you were typing in.
- Turning the list off forgets everything in it.

## Remove it

1. In the menu, choose **Remove from this PC…** and say yes. This turns off
   Start with Windows, deletes the settings folder and closes the island.
   File Explorer opens with `GlassIslandPC.exe` selected.
2. Delete `GlassIslandPC.exe`.

That's everything; the app writes nothing else. If you'd rather do it by hand:
quit from the menu, delete the exe, delete `%APPDATA%\GlassIslandPC`, and if you
had turned on Start with Windows, delete the "Glass Island" value under
`HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run`.

## Notifications

Windows only lets an app read your notifications after you allow it, and it
often refuses apps that aren't installed from the Microsoft Store. If you
turn this on and Windows says no, the island tells you and switches the
option back off. Everything else works either way.

## Build it yourself

Needs Rust. On Windows: `cargo build --release`. From Linux:

```
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64
cargo build --release --target x86_64-pc-windows-gnu
```

`cargo test --lib` runs the tests, and `cargo run --bin preview` draws
pictures of every state into `../shots`.

## Smoothness (new in 1.1)

Every animation now draws once per screen refresh (60 times a second on a
60 Hz screen, more on faster screens), timed to the refresh itself. Version
1.0 used a Windows timer that only ticks every 15.6 ms, so it ran at about
30 frames a second and unevenly. Drawing is also about four times faster,
and only the part of the island that changed is sent to Windows.

To check it, open the menu and choose **Settings > Show frame rate**. A
small label appears under the island: the frames per second while
something moves, and the slowest frame's drawing time (anything under
16 ms keeps up with 60 fps). It says "idle" when nothing moves, because
then the island draws nothing and uses no CPU.

## How much it uses (1.3)

- The exe is about 1.7 MB and needs nothing else installed.
- When nothing moves, it draws nothing. It only checks the mouse when the
  island could open (30 times a second when the mouse is near, 10 when it's
  far, not at all while it's hidden or when hover-to-open is off), and the
  clock and battery every 2 seconds.
- After 20 quiet seconds it hands spare memory back to Windows, so Task
  Manager shows less; it comes back by itself the next time it animates.
- An animation costs about 1 to 2 ms of drawing per frame at 200% scaling,
  only while it plays.
- Memory: about 11 MB measured for the drawing part on Linux; on Windows
  expect roughly 15 to 25 MB while busy, less once it has been quiet.

## Looks (new in 1.3)

- A light glass edge and a soft sheen across the top of the open island.
- Buttons, clips and pins light up under the mouse and darken a touch when
  pressed.
- The song's progress bar takes a soft tint from the album art.
- The clipboard row only appears once you've copied something.

## Status

Version 1.3. Built and tested on Linux: the logic tests pass, the pictures
are drawn by the same code the app uses, and partial redraws are checked
against full redraws. It hasn't been run on Windows while it was being
built, so how it feels on your PC is the real test.

## Download

[**GlassIslandPC-1.3.exe**](downloads/GlassIslandPC-1.3.exe) (1.7M). Download it on Windows and run it. If SmartScreen warns you, choose More info, then Run anyway.
