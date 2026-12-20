<div align="center">

<img src="docs/intro.gif" width="640" alt="The Lore logo: its pieces fly in from the sides and come together, then the name appears">

**Macros for Roblox Rivals**

Play with your own key binds. Find a macro in Discovery, or build one in the Macro Studio.<br>
**Free, and always will be.**

<br>

<a href="https://github.com/PirxcyFinal/Lore/releases/latest"><img src="https://img.shields.io/badge/Download-Lore-8b5cf6?style=for-the-badge&labelColor=111111" alt="Download Lore"></a>

<br><br>

<img src="https://img.shields.io/badge/Windows-111111?style=flat-square&logo=windows&logoColor=white" alt="Windows">
<img src="https://img.shields.io/badge/macOS-111111?style=flat-square&logo=apple&logoColor=white" alt="macOS">
<img src="https://img.shields.io/badge/Linux-111111?style=flat-square&logo=linux&logoColor=white" alt="Linux">
<img src="https://img.shields.io/badge/made_with-Rust-111111?style=flat-square&logo=rust&logoColor=white" alt="Made with Rust">
<img src="https://img.shields.io/badge/licence-MIT-111111?style=flat-square" alt="MIT licence">
<img src="https://img.shields.io/badge/price-free-d946ef?style=flat-square&labelColor=111111" alt="Free">

<br>

[Download](#download) · [What's new](#whats-new-in-v11) · [Getting started](#getting-started) · [Discovery](#discovery) · [Macro Studio](#making-a-macro)

</div>

<br>

> [!CAUTION]
> **Lore must not be sold**, neither alone nor as part of a bundle. If you paid for it, you were scammed: ask for your money back.

> [!NOTE]
> Macros may be against Roblox's rules or a game's. Whether to use them is your call.

<br>

## What's new in v1.1

- **A new look.** Choose the Simple sidebar or the Modern dock. The selection stretches into liquid drops between tabs, and pages slide in from the direction of their tab.
- **More ways to play.** Loop runs a macro while it's switched on. Take a point captures a spot in the game window for the macro to move to or click.
- **About and release notes.** Check for updates, browse older versions, and see what's changed the first time you open a new version.
- **27 interface languages.** Lore starts in your system language when available; change it anytime in Settings.

[Full changelog](changelog.json)

<p align="center">
  <img src="docs/macro.png" width="820" alt="A Discovery macro open in Lore, with its steps playing">
</p>

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Your own keys</h3>
      <p>Paste the settings code from Rivals and Lore reads your key binds, so a macro that crouches presses <i>your</i> crouch key, whatever it is.</p>
    </td>
    <td width="50%" valign="top">
      <h3>Discovery</h3>
      <p>Ready-made macros, and the ones other players publish, each with its author's Discord picture. Open one to watch its steps play before you add it.</p>
    </td>
  </tr>
  <tr>
    <td valign="top">
      <h3>A macro maker</h3>
      <p>Build one step by step, or press <b>Record keys</b> and play it. Keep it, send it as a <code>.lore</code> file, or publish it.</p>
    </td>
    <td valign="top">
      <h3>Hold one, tap another</h3>
      <p>Macros run side by side, so a hold-to-crouch and a tap-to-double-jump work together.</p>
    </td>
  </tr>
  <tr>
    <td valign="top">
      <h3>Out of the way</h3>
      <p>Lore only watches which keys are down. The game still sees every key you press, and a running macro ignores its key until it's done.</p>
    </td>
    <td valign="top">
      <h3>Discord</h3>
      <p>Log in with Discord to publish, and Lore can show on your Discord profile while it's open.</p>
    </td>
  </tr>
</table>

## Download

| System | File | |
| --- | --- | --- |
| Windows 10 and 11 | `Lore-<version>-windows-x86_64.exe` | Tested |
| macOS, Apple silicon | `Lore-<version>-macos-arm64.dmg` | Built and started in CI |
| macOS, Intel | `Lore-<version>-macos-x86_64.dmg` | Built and started in CI |
| Linux (X11) | `Lore-<version>-linux-x86_64` | Built in CI |

Every file is on the [latest release](https://github.com/PirxcyFinal/Lore/releases/latest). There's nothing to install on Windows or Linux: it's one file. Only the Windows build has been tried in a game so far.

<details>
<summary><b>Windows says "Windows protected your PC"</b></summary>
<br>

Lore isn't signed with a paid certificate, so SmartScreen doesn't know it yet. Click **More info**, then **Run anyway**.
</details>

<details>
<summary><b>macOS says Lore "can't be opened"</b></summary>
<br>

Open the `.dmg` and drag **Lore** into **Applications**. The first time you open it, macOS stops it because it isn't from the App Store or a paid developer account: go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway**.

Lore also needs **Accessibility** access to read and press keys. Allow it under **Privacy & Security → Accessibility**, then open Lore again.
</details>

<details>
<summary><b>Linux</b></summary>
<br>

Make the file runnable with `chmod +x Lore-*-linux-x86_64` and start it. Lore needs an X11 session to read the keyboard.
</details>

## Getting started

<table>
  <tr>
    <td width="45%" valign="top">

**1. Copy your settings code in Rivals.** Lore needs it before it can add or run a macro. It stays on your computer.

**2. Paste it in Settings.** Press **Paste your code**, and Lore lists the key binds it found. The code itself is tucked away after that: **Edit code** brings it back.

**3. Add a macro.** Open **Discovery**, pick one and press **Add**. Lore asks which key should start it: press that key.

**4. Play.** Open **Your macros**, switch the macro on, and press its key in game. On Windows a macro fires only while Roblox is the window in front, so its key does nothing anywhere else. **Turn all off** in Your macros (or the master switch in the navigation) stops every macro at once, and **Turn back on** brings back the ones that were on.

Under **Settings → Appearance**, pick **Simple** for the classic labeled sidebar or **Modern** for the glowing icon dock shown here. Pages slide vertically in Simple and horizontally in Modern, following the order of the tabs. Hover over a dock icon to see its name. Lore remembers your choice; both looks share the same library and settings.

At startup and when opening Discovery or the macro maker, Lore picks the **original v1** intro or one of seven variations: **Fracture**, **Scanline**, **Echo**, **Crossfire**, **Vortex**, **Cascade**, and **Tidal**. The pieces burst into glowing sparks as they meet. The same style won’t play twice in a row during a session. Press **Esc** to skip. With Windows animation effects turned off, startup shows a still logo and pages open directly.

</td>
    <td width="55%"><img src="docs/settings.png" alt="The Settings page with preferences and key binds"></td>
  </tr>
</table>

## Your macros

<img src="docs/library.png" alt="Two macros in the library, each with its steps and the key that starts it">

Every macro you've added, with its steps, its trigger (if it has one) and a switch. The pin keeps it at the top of the list, the pencil opens it in the maker to change it, and the grid publishes it to Discovery. A macro runs in one of five ways:

| | |
| --- | --- |
| **Once per press** | Runs its steps once each time you press the key. |
| **While held** | Repeats its steps for as long as you hold the key. |
| **Start and stop** | Press once to start it repeating, and again to stop. |
| **Snap tap** | No key starts it. It names two keys that oppose each other, such as A and D: while you hold both, the one you pressed last wins, so you change direction without letting go of the other. |
| **Loop** | Repeats while the macro is switched on. There is no trigger key. Use the optional on/off key to control it in game. |

Each key starts one macro: giving a second macro the same key switches the first one off, and Lore says so. Anything a macro is holding down is let go when it stops.

Under the list, hover over a key or mouse button to zoom in and see its assignment above the keyboard. Hover over mouse button **4** or **5**, or a macro assigned to one of them, and the mouse turns to show the thumb buttons. You can move straight to the wheel for middle click without losing the side view. With Windows animation effects turned off, the controls stay still.

Keys assigned to macros glow purple while on and are outlined while off. Drag a macro onto a key or mouse button to assign it, or click the control and pick a macro from the list. The keyboard button beside **Turn all off** hides the picture. The number pad isn't drawn; click a macro's key in the list to put it there.

## Discovery

<img src="docs/discovery.png" alt="Discovery with a search field, playback filters, and Lore's built-in macros">

Macros from Lore and from other players, with a search and filters for how they run. Sort them as featured, most downloaded, newest or A to Z. A player's macro shows how many players have added it, and authors Lore vouches for get a blue tick.

A Discovery macro comes without a trigger key. If its mode needs one, Lore asks you to pick it when you add the macro. If a macro slides and you have **Easy Slide** on in Rivals, Lore asks whether to use your Crouch key or your Slide key; with Easy Slide off it uses Slide.

The list is fetched from [lore.pirxcy.dev](https://lore.pirxcy.dev) each time you open the tab. Offline, you'll see the ones built into Lore.

## Making a macro

<img src="docs/maker.png" alt="The macro maker with setup on the left and a captured mouse coordinate on the right">

Give it a name, then add steps: a key, a wait, a mouse move, a turn of the mouse wheel, or an image to click. A key can be one of your binds (**Jump**, **Crouch**…), so it presses each player's own key once you share it. The steps run left to right, with the wait between two steps in the gap. Drag a step to move it: the others make room as it passes them, and it drops into the place it is over. A macro too long for the window scrolls sideways, with the bar under the steps or with the mouse wheel while the pointer is over them.

**Snap tap** is made here too: pick it beside the other ways to run, and its steps are just its two keys. Discovery has one for A and D and one for W and S.

**An image to click** waits until a picture is on your screen, then clicks the middle of it: a button that comes up between rounds, say. Snip the picture off your own screen with Win+Shift+S while it shows in game, then pick the saved PNG file (Windows keeps snips in `Pictures\Screenshots`). Lore goes by its shapes, so it is still found lit up under the pointer or with sparkles over it, but it has to be the same size as when you snipped it. Only the game's own window is searched, on your main screen, and a button that is still sliding in is waited for until it stops. It needs lettering or a shape in it, not one flat colour, and can be 400 pixels each way at most. Set the macro to **Start and stop** with a wait after the image, and Lore keeps watching for it. The line under the picture says how it is clicked, and opens the times to change: whether the pointer **glides** to it (over 100 ms, or however long you set) or **snaps** to it in one jump, how long it rests there before the click, and how long Lore looks before it gives up. With no limit it looks until the macro is stopped. A run that gives up ends there, and a macro that repeats starts again from its first step. Windows only. A macro with one can be shared as a file or published to Discovery, and its picture goes with it; Discovery takes 512 KB of pictures in one macro at most.

**Take a point** gives you three seconds to put the pointer where you want it. Lore captures that position and can move there or click it. Open the options under the point to pick **Click** or **Only move**, edit the X and Y coordinates, or change how the pointer gets there. Press **Esc** or **Cancel** to stop the countdown. The point keeps the same relative position if the Roblox window changes size. Where Lore can't read the Roblox window, it uses the main screen. Points can be shared in `.lore` files or published to Discovery.

Two more settings sit under the key that fires it. **On/off key** is a key that switches the macro on and off while you play, so you don't have to come back to Lore; the library shows it beside the macro. **Input limit** is the most keys it presses a second: it holds back a macro that's faster than the game can follow, and it paces a repeating macro that has no waits of its own.

**Record keys** writes down what you press, in Rivals or in Lore, with its timing, until you press **Stop** or Esc. The left and right mouse buttons are left out.

| When it's ready | |
| --- | --- |
| **Add to my macros** | Keeps it. |
| **Save as a file** | Writes a `.lore` file anyone with Lore can open by double-clicking. |
| **Publish** | Puts it in Discovery under your Discord name. Publishing one with the same name again replaces it. |

To take one of yours down, open it in Discovery and press **Remove from Discovery**, then press it again to confirm. It stays in your macros.

To change one of yours, open it in Discovery and press **Edit**: it opens in the maker, and **Save to Discovery** puts the change up, keeping its downloads. Admins (the Discord IDs in the API's `LORE_ADMINS`) get **Edit** and **Remove from Discovery** on everyone's macros.

Discovery lists each macro once: one that plays the same as a macro already there (the same keys, order and waits, whatever it's called) is turned down, and Lore says which one it matches.

**Logging in.** Publishing needs a Discord login. Press **Log in with Discord** in Settings (or **Log in to publish** in the maker), approve it in your browser, and come back to Lore. Lore only asks Discord who you are: your name and picture. The login lasts 30 days, and **Log out** in Settings ends it.

## Questions

<details>
<summary><b>Does Lore change how my keys work?</b></summary>
<br>

No. It only checks which keys are down, and presses keys of its own when a macro runs. The game still gets every key you press.
</details>

<details>
<summary><b>Can someone else's macro do anything harmful?</b></summary>
<br>

A macro can only press the keys Lore knows, click, move the mouse and wait. A repeating macro needs at least 5 ms of waits per cycle or an input limit. Review its steps before switching it on.
</details>

<details>
<summary><b>Can macros stop while I type in chat?</b></summary>
<br>

Switch on **Roblox Chat detection** in Settings. Pressing `/` in game opens the chat, so Lore stops every macro from then until you press Enter or Esc, and the master switch status says they are paused. Lore can't see a chat closed by clicking outside it: press Esc and they come back.
</details>

<details>
<summary><b>Can Lore stay on with its window closed?</b></summary>
<br>

On Windows, yes. Switch on **Close to system tray** in Settings: closing the window then tucks Lore into the system tray with your macros still on, and a notification says so. Click the icon to open Lore again, or right-click it to quit.
</details>

<details>
<summary><b>Can I use Lore in my language?</b></summary>
<br>

Lore uses your system's language on first launch, when available. Change it in **Settings → Language**. There are 27 interface languages, including English. If Lore doesn't have your language, it falls back to English. Japanese, Korean and Chinese need a system font; on Linux, install Noto Sans CJK if those options won't open.
</details>

<details>
<summary><b>Where's my stuff kept?</b></summary>
<br>

In one file: `%APPDATA%\Lore\data\app.ron` on Windows, `~/Library/Application Support/Lore` on macOS, `~/.local/share/lore` on Linux. That's your macros, your settings code, the macro you're making and your login.
</details>

<details>
<summary><b>What goes online?</b></summary>
<br>

Opening Discovery fetches the list from lore.pirxcy.dev, and the authors' pictures from Discord. Logging in and publishing talk to lore.pirxcy.dev too, and adding a player's macro tells it so, to be counted once. Your settings code and your library never leave your computer, and the Discord status only talks to the Discord app on your computer.

At launch and about once a minute, Lore checks the API for an update, an announcement or a playback pause. An update opens the official release page when you click it. A playback pause stops running macros without changing your library or which macros are switched on. If the check fails, Lore keeps the last status it received during that run.
</details>

<details>
<summary><b>Which keys can a macro use?</b></summary>
<br>

**To start a macro**, pick any key on the keyboard but `Escape`, or any mouse button. For left or right click, hold the button down while Lore is asking for the key. The side mouse buttons can start a macro on Windows only. On Windows a macro can be started by a key it also presses, so a crouch macro can sit on your crouch key.

**In its steps**, a macro can press `A`–`Z`, `0`–`9`, `F1`–`F12`, `Space`, `Tab`, `Enter`, `Escape`, `Backspace`, `CapsLock`, `LShift`, `RShift`, `LControl`, `LAlt`, and `Mouse1`–`Mouse5` (left, right, middle, back, forward). On Windows it can also press `RControl`, `RAlt`, the arrows, `Insert`, `Delete`, `Home`, `End`, `PageUp`, `PageDown`, `PrintScreen`, `ScrollLock`, `F13`–`F24`, the punctuation keys and the numpad's `+` `-` `*` `/`. The numpad's digits, `Pause`, `NumLock` and the Windows keys start a macro but are never pressed by one.
</details>

## Writing a macro by hand

A macro is a piece of JSON. Copy one, open **Your macros** and press Ctrl+V. A list of them in `[...]` works too. Pasted macros arrive switched off.

```json
{
  "name": "Bunny hop",
  "author": "you",
  "description": "Keeps jumping while the side button is held.",
  "trigger": "Mouse5",
  "mode": "hold",
  "steps": [{ "tap": "@Jump" }, { "wait": 30 }]
}
```

| Field | What it takes |
| --- | --- |
| `trigger` | The key that starts it. Leave it out and the player is asked for one if the mode needs it. |
| `mode` | `press` runs the steps once, `hold` repeats while held, `toggle` starts or stops repeating, `snap` picks the last pressed of two keys, and `loop` repeats while switched on. |
| `steps` | `{"tap": key}`, `{"down": key}`, `{"up": key}`, `{"wait": milliseconds}`, `{"move": [right, down]}`, `{"scroll": notches down, or below zero for up}`, `{"image": a PNG file as base64}`, or with its times in milliseconds `{"image": {"png": ..., "glide": 100, "rest": 120, "timeout": 0}}`. |
| `switch` | A key that switches it on and off from in game. Optional, and not the same as `trigger`. |
| `limit` | The most presses (and mouse moves) a second, up to 200. Optional; leave it out for no limit. |

A key in a step can be one of the player's binds: `"@Crouch"` presses whichever key they have on Crouch. The name after `@` is the action as Settings lists it; if Rivals names it more fully (`Crouch / Slide`), the one bind with that word in it is used.

> [!TIP]
> A `tap` presses and lets go at once. If the game needs the key held for a moment, use `down`, `wait`, `up`.

- A `hold`, `toggle` or `loop` macro's waits must add up to 5 ms or more, unless it has a `limit`. On macOS and Linux a macro can't press its own trigger key.
- Up to 500 steps, and no single wait over a minute.

<details>
<summary><b>.lore files</b></summary>
<br>

A `.lore` file is the same JSON. Each time Lore starts it makes `.lore` files open with itself, for your user only: under `HKEY_CURRENT_USER\Software\Classes` on Windows, `$XDG_DATA_HOME` on Linux, and a small `Lore opener.app` in `~/Applications` on macOS. If Lore is already open, that window takes the file. Lore keeps to one window, as two would fire every macro twice.
</details>

## Building from source

```sh
cargo build --release
cargo test
```

On Linux, install `libx11-dev`, `libxkbcommon-dev` and `libgtk-3-dev` first. The ignored tests press real keys for a moment, need Discord open, reach lore.pirxcy.dev or need a lore-api running; each says which.

| Variable | What it does |
| --- | --- |
| `LORE_DATA` | Keeps everything in another file and leaves the `.lore` file type alone, so a test copy doesn't touch your real library. |
| `LORE_API` | Points Lore at another copy of its API. |

`lore shot <png> [page] [seconds]` opens the window, saves a picture of it and exits; it's how the pictures here were made. `lore changelog` prints the bundled release notes.

Pushing a tag that matches `Cargo.toml` builds and verifies the four downloads in [GitHub Actions](https://github.com/PirxcyFinal/Lore/actions/workflows/release.yml). Publish them together with the notes from `changelog.json`; only then set `latest_version` on the Lore API.

## Credits

- The original v1 intro uses “Easing”, [Motion Prompt #009](https://showheyohtaki.github.io/motion-prompt/#009) by Shohei Ohtaki (MIT), with its timing and curve kept. The other intros use the same curve with a faster flight.
- The dock and sidebar selection adapt “Liquid motion”, [Motion Prompt #013](https://showheyohtaki.github.io/motion-prompt/#013) by Shohei Ohtaki (MIT © 2026).
- The text is set in Coolvetica by Typodermic Fonts, included in `assets/`. The logo's name flickers into Consolas, read from the system where it's installed.

<br>

<div align="center">
  <img src="docs/logo.png" width="48" alt="Lore">
  <br>
  <sub>Made by <a href="https://github.com/PirxcyFinal">pirxcy</a> · MIT licence</sub>
</div>
