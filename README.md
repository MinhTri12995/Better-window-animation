# Lumen: Better window animation

**English** · [Tiếng Việt](README.vi.md)

A macOS-style desktop for Windows 11 with a memory cleaner built in. Written in Rust, one exe of about 1.5 MB, nothing else to install.

## What it does

- **Dock**: icons grow under the cursor, drag to reorder, hides while you work and returns when the mouse touches the bottom edge.
- **Minimize and restore**: windows fly into their dock icon. On the way back, a picture of the window flies out at once and covers for the app until it has drawn itself. The picture stays in memory and is never written to disk.
- **Slow, soft closing**: a window you close with its X, Alt+F4 or the dock sinks back a little and dissolves in 0.6 seconds. The screen compositor plays it, so a busy app cannot make it stutter. It can be switched off under Effects.
- **All windows**: Win+Tab, or the moon menu, lets every window fly out into a grid, still alive. Click one, or use the arrow keys and Enter, to go to it; Delete closes it, Esc leaves. Clicking the dock icon of the app in front shows just its own windows when it has several. To keep the one of Windows, switch it off under Effects.
- **Any refresh rate**: motion runs at the same speed on every screen, whatever its Hz.
- **Modes**, one click under the moon. *Film*: the screen stays on, no notifications, bar and island step back. *Game*: also rests every effect, cleans memory once and leaves it alone afterwards. *Study*: 25 minutes, then a 5 minute break, with a longer one every fourth time; the island counts down and notifications come through only during breaks. Everything goes back to how it was when you switch off, or after six hours at most.
- **Modes that start by themselves**: a game that stays in front turns on *Game*, a film in full screen turns on *Film*, and both end with it. *Game* can also close apps that have nothing to do with the game, the way their own X button does, and opens them again afterwards, minimised. Nothing is uninstalled. Browsers, editors, office apps, launchers, voice chat and the apps you protected from cleaning are never closed. *Film* gives the screen the warmer white of a cinema and gives your own colours back at the end. If Lumen gets an app wrong, right-click it in the dock and tick or untick *This is a game*. Each part has its switch under Settings, Modes.
- **Modes and statistics**, a card behind the moon: set the film colours by hand (warmth, depth, shadows) and see them on the screen at once, let the film pause and the screen turn off after 30 to 120 minutes, see how long you studied each day against your goal and how long you played each game in the last 7 days. The figures stay on your PC and are kept for 60 days.
- **Lumen assistant** in the Launchpad search field, with your own xKiro key. Describe an app ("something to edit photos") and it shows the ones you have; ask a question and the answer appears right there. Paste a picture with Ctrl+V or snip a part of the screen to ask about it. For news of the day it searches the web and names its pages, and *Need more* opens Google with your question. Press Tab to ask.
- **Menu bar**: the app in front, RAM, CPU, clipboard, alarms, volume, network, battery, clock. Hide what you don't need.
- **Dynamic Island**: shows in the middle of the menu bar while music plays, with the cover and bars in its colour. Click it for previous, pause and next.
- **Focus**: 30 minutes without Windows notifications, with a countdown in the island. They come back by themselves, also after a crash. Your alarms still ring. Apps that draw their own pop-ups are not covered.
- **Moon menu**: tasks, alarms, clipboard, settings, lock and power in one small panel.
- **Control Center**: Wi-Fi, Bluetooth, dark mode, music, brightness, volume and battery. The Wi-Fi and Bluetooth tiles open into lists of networks and devices.
- **Clipboard**: Win+V opens a history of text, images, links and files. Search, pin, click to paste. Copies that an app marks as private, such as passwords, are left out. The history is stored encrypted on your PC.
- **Tasks**: CPU and RAM per app, with close, end and clean.
- **Temperature and fan speed**: click CPU to see them. The temperature comes from the board's sensor through Windows, for a separate graphics card from its driver. Fans are read directly on ASUS laptops. HP business machines, Dell with Command Monitor, and any PC running LibreHardwareMonitor or OpenHardwareMonitor are supported in code but so far only ASUS has been tested. Where nothing answers, the tile stays away.
- **Alarms, reminders, timers**: type a line such as "tomorrow 9am meeting" or "in 20 min tea". A PC that is off cannot ring; Lumen tells you what you missed.
- **Memory**: see which apps use the most, clean with one button or automatically above a limit you set.
- **Startup**: apps that open with Windows, each with a switch. Those unused for 7 days are switched off and run only when you open them.
- **Launchpad**: all apps on one screen, sorted by how often you use them at this time of day, in groups made by an AI, or A to Z. Type to search, Tab changes the order.
- **Calendar**: a month view with the Vietnamese lunar date and holidays.
- **Two languages**: English and Vietnamese, under Settings, General.

## How the memory cleaner works

Lumen asks idle background apps to give back memory they are not using. It leaves alone the app in front, busy apps, apps you chose to protect, and parts of Windows. The figure it shows is how much free memory the whole PC gained, measured again after 20 seconds, once apps have taken back what they need. If an automatic clean brings little, the next one waits longer.

"Deep" also drops the least valuable part of the Windows cache, so Windows asks for administrator rights each time.

Startup switches are the same ones Task Manager uses and can be turned back on at any time. Input methods, VPNs, security, drivers, sync and updaters are never switched off automatically. Your data stays on your PC.

**Apps for money and security.** Lumen recognises banks, wallets, trading, antivirus, VPNs, password managers and authenticators by name, on your PC. It does not close them by itself or trim their memory, keeps no picture of their windows, leaves whatever is copied from them out of the clipboard history, and does not send their names to the AI. A banking tab in a browser is not pictured either if its title tells. If Lumen gets one wrong or misses it, right-click it in the dock and choose *Money or security app*. An app that Lumen does not recognise may still have its name sent once when the AI is asked.

**AI groups (off by default).** Lumen sends nothing anywhere until you paste your own [xKiro](https://docs.xkiro.com) key under Settings, Sorting apps, and press Sort. Then, once per press, it sends the names of your apps and how often each is used at which time of day. No window titles, no files, nothing about you. The key is encrypted for your Windows account and never leaves the PC except to that address. `ai_url` and `ai_model` in the settings file accept any OpenAI-compatible https service.

**AI for modes (off by default, uses the same key).** With *Let the AI recognise* on under Settings, Modes, Lumen sends the names and file names of open apps it does not know, once for each app, to learn which are games and which may be closed. When a film starts it sends the title of that one window, so that the colours can suit the film. A film in a browser means the title of that tab. Turn the switch off and only the built-in lists are used.

**The assistant (uses the same key).** Nothing is sent while you type. When you press Ask, Lumen sends the question, the names of your installed apps, the date and time and, if you added one, the picture. Questions that need today's facts go out a second time with web search on. Lumen stops searching after about 17 searches in 24 hours, below the 20 that xKiro gives away; the paid deep research of xKiro is never used. If the chosen model fails, up to two free ones are tried. Turn it off under Settings, Sorting apps.

## Install

**[Download Lumen-Setup.exe](https://github.com/MinhTri12995/Better-window-animation/releases/latest/download/Lumen-Setup.exe)** and open it. It installs for the current user, without administrator rights, starts with Windows and hides the Windows taskbar while it runs. Remove it under Windows Settings, Apps.

The file is not signed, so Windows may show "Windows protected your PC" the first time. Each release lists the SHA-256 of its file for you to compare, or build it yourself (below).

From a terminal:

```powershell
lumen.exe --install
lumen.exe --uninstall
lumen.exe --quit        # quits and brings the Windows taskbar back
lumen.exe --restore     # shows the taskbar again if something went wrong
```

Settings are behind the moon at the top left, or in `%LOCALAPPDATA%\Lumen\config.txt`.

## Build

Needs Rust with the `x86_64-pc-windows-gnu` toolchain, plus `windres` for the icon.

```powershell
cargo test
cargo build --release
```

## Good to know

- Made for Windows 11 and tested on one laptop with integrated graphics, at 60, 120 and 144 Hz. Reports from other PCs are welcome.
- Only the main screen gets a dock and a menu bar.
- Lumen draws with the CPU, so it does not wake a separate graphics card.
- A small second process brings the Windows taskbar back if Lumen ever crashes.

## Source

| File | Job |
| --- | --- |
| `main.rs` | main loop and events |
| `gfx.rs`, `motion.rs` | drawing with Windows.UI.Composition and Direct2D; springs and frame pacing |
| `habit.rs`, `ai.rs` | counting app use, AI groups |
| `sense.rs`, `color.rs` | what kind each app is, screen colours for films |
| `ask.rs`, `help.rs` | the assistant: questions and answers, its card |
| `view.rs` | the overview of all windows |
| `modes.rs`, `times.rs` | the card for the modes, time studied and played |
| `dock.rs`, `bar.rs`, `pad.rs`, `panel.rs` | dock, menu bar, Launchpad, memory card |
| `card.rs`, `rows.rs`, `menu.rs` | the glass card and moving list others build on; menus |
| `control.rs`, `device.rs`, `net.rs` | Control Center, radios, brightness, music, networks |
| `clip.rs`, `clips.rs` | clipboard history and its card |
| `island.rs`, `music.rs`, `focus.rs` | the island, what plays, time without notifications |
| `fan.rs` | temperature and fan speed, maker by maker |
| `tasks.rs`, `ram.rs`, `startup.rs` | tasks, measuring and cleaning memory, startup apps |
| `alarm.rs`, `bells.rs`, `calendar.rs` | alarms and the sentences they understand, calendar |
| `genie.rs`, `flight.rs`, `bye.rs`, `shot.rs` | windows flying in and out, and closing softly |
| `prefs.rs`, `config.rs`, `lang.rs`, `install.rs` | settings, languages, installing |
| `sys.rs` | everything asked of Windows |

## Comments

Tell us what works, what doesn't and what you miss in [Issues](https://github.com/MinhTri12995/Better-window-animation/issues), and share Lumen with anyone. Code contributions (pull requests) are not accepted. You are free to change your own copy.

## Who made it

TriNguyen had the idea, made the decisions and uses it every day. Claude wrote the code and tested it. We built it together from the first line.

[MIT licence](LICENSE).
