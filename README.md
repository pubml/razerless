# razerless

Offline replacement for Razer Synapse, for exactly three devices:

| Device | USB id |
|---|---|
| Razer Huntsman Elite | 1532:0226 |
| Razer Viper Ultimate (cable / dongle) | 1532:007A / 1532:007B |
| Razer Mouse Dock (Chroma) | 1532:007E |

No account, no network, no services. Three programs:

- **`razerless-gui`**: settings window. Sidebar with your devices and profiles, live
  preview on the devices, a keyboard map to paint per-key colours, DPI stages, save.
- **`razerctl`**: one-shot command line, for testing and scripting.
- **`razerless`**: tray app. Applies a profile at start-up, re-applies when a device is
  plugged back in, when the mouse wakes, or after the PC resumes from sleep. Shows the mouse
  battery in the tray icon and warns when it runs low. Switch profiles from the tray menu.

## Status: untested on real hardware

The protocol is taken from the OpenRazer driver and OpenRGB, which both support these exact
devices, and every command builder is unit-tested against the byte layouts those projects
use. But this code has **not yet talked to a real device**. Expect a round of fixes on first
contact. The test sequence below is designed to find problems quickly and safely.

Nothing here touches firmware. The worst a wrong command can do is leave a setting wrong;
re-installing Synapse once would reset everything.

## Build (Windows)

1. Install Rust with <https://rustup.rs> (default MSVC toolchain; it will offer to install the
   Visual Studio Build Tools if you don't have them). Rust 1.88 or newer.
2. In this folder:
   ```
   cargo build --release
   ```
3. Binaries: `target\release\razerless.exe`, `razerless-gui.exe` and `razerctl.exe`.
   Keep `razerless.exe` and `razerless-gui.exe` in the same folder: the tray menu's
   *Settings…* starts the window from there.

**Uninstall Synapse first** (or at least quit it and stop its services). Two programs
writing to the same devices will fight.

Linux builds the same way. You'll need `libudev-dev`, `libgtk-3-dev`, `libxdo-dev` and
`libayatana-appindicator3-dev`, plus a udev rule giving your user access to the hidraw
nodes of vendor `1532`.

## First run: test sequence

Run these one at a time with `razerctl`. Add `-vv` to any command to see every report
sent and received; paste that output if something fails.

```
razerctl list                     # each device should appear (often several interfaces)
razerctl info                     # firmware, serial, device mode, current settings

razerctl keyboard effect static red
razerctl keyboard brightness 50
razerctl keyboard effect wave ltr          # check it goes left to right; if not, the
                                           # mapping in device.rs is flipped
razerctl keyboard effect breathing red blue
razerctl keyboard effect reactive white --speed 3
razerctl keyboard effect starlight
razerctl keyboard game-mode on             # Windows key should stop working
razerctl keyboard game-mode off

razerctl keyboard key esc red              # only Esc lit: checks the key map
razerctl keyboard key wasd orange
razerctl keyboard probe 6 5                # lights one LED; rows 6-8 are the underglow

razerctl mouse battery
razerctl mouse dpi
razerctl mouse stages 400 800 1600 3200 --active 2
razerctl mouse stages                      # read back; active stage in [brackets]
razerctl mouse poll 1000
razerctl mouse effect static green
razerctl mouse brightness 30
razerctl mouse sleep 300
razerctl mouse low-battery 10
razerctl mouse charge-color blue           # dock LED while charging (via the dongle)

razerctl dock effect spectrum
razerctl dock brightness 50
```

Things most likely to need adjusting, in order:

0. **Keyboard effects.** Solved: the Huntsman Elite ignores lighting commands sent with the
   "store" flag, so they are sent with the "no store" flag instead (found with
   `razerctl keyboard diagnose`). If the mouse or dock lighting does nothing either, the same
   change in `MODELS` (`lighting_storage`) is the first thing to try.
1. **Interface selection.** If `info` says a device does not answer, run `razerctl -v list`
   and `razerctl -vv info` and send me the output. Each model has a preferred interface in
   `MODELS` (`crates/razer-core/src/device.rs`); the app also tries the others automatically.
2. **Key map.** `razerctl keys` prints the assumed row/column of every key. If
   `razerctl keyboard key <name>` lights the wrong key, use `probe` to find the right
   position and fix `KEYS` in `crates/razer-core/src/layout.rs`. ISO keys (`iso_hash`,
   `iso_backslash`) are the most likely to be off.
3. **Mouse logo LED id.** OpenRazer and OpenRGB disagree (0x04 vs 0x05). The code tries 0x04
   and falls back to 0x05 automatically, so this should sort itself out.

## Settings window

![Keyboard page](docs/screenshot-keyboard.png)
![Mouse page](docs/screenshot-mouse.png)

Run `razerless-gui.exe`, or *Settings…* from the tray menu.

- **Sidebar**: your three devices (with connection state and mouse battery), your profiles
  (the start-up one is marked), *New profile* (starts as a copy of the current one), and the
  tray app's own settings.
- **Device pages**: settings grouped in cards. Each setting has a switch: on = this profile
  sets it, off = left as it is on the device.
- **Live preview** (top right, on by default) sends each change to the device as you make it.
  Nothing is stored until you press **Save changes** in the bar that appears at the bottom;
  **Reset** goes back to the saved file.
- **Per-key lighting**: choose *Per-key*, pick a brush colour, click or drag over keys,
  right-click a key to reset it. The strip under the keys is the underglow.
- **Use in tray now** switches the running tray app to the profile you are editing. The tray
  app also notices saved changes by itself within a few seconds.

Saving rewrites the config file, so comments you added by hand are lost.

## Tray app

```
razerctl config init        # writes the example config (or just start razerless once)
razerless.exe
```

Config file: `%APPDATA%\razerless\config.toml` (Linux: `~/.config/razerless/config.toml`).
It is fully commented. Use *Edit config…* in the tray menu, then *Reload config*. Errors are
reported as notifications and the previous settings are kept. The log is
`razerless.log` in the same folder.

Tray menu: battery level, settings window, profile switcher (remembered across restarts), re-apply, reload,
edit config, start with Windows, quit.

![Tray icon at 32 px and 16 px](docs/tray-icons.png)

The tray icon **is** the mouse battery: the percentage in large digits on a tile coloured
green (> 50 %), amber (> 15 %), red (below), blue while charging, grey with a dash when the
mouse is asleep or absent. To keep it always visible on Windows 11: *Settings → Personalisation
→ Taskbar → Other system tray icons* → switch **razerless** on (or drag it out of the `^`
overflow onto the taskbar). Windows remembers this per executable path, so keep the .exe in
the same place.

Release builds have no console window. Run a debug build (`cargo run -p razerless`) to see
the log in a terminal.

## What Synapse does that this does not (yet)

Being explicit, since you asked for "all features":

| Missing | Why | Possible route |
|---|---|---|
| Key remapping / Hypershift on the keyboard | Synapse stores keymaps with undocumented commands; OpenRazer never decoded them | Software remap through a keyboard hook (Windows) / uinput (Linux), or capture Synapse's USB traffic with USBPcap to decode the onboard format |
| Mouse button remapping | Same | Same |
| Media dial remapping | Done in software by Synapse | Keyboard hook |
| Gaming mode "disable Alt+Tab / Alt+F4" | Software in Synapse; the Elite hardware only blocks the Windows key | Keyboard hook |
| Ripple and Chroma Studio animations | Rendered by Synapse in software | Animate custom frames from the tray app |
| Turn lighting off when idle | Software in Synapse | Idle detection in the tray app |
| Keyboard polling rate | Not documented for the Elite | USB capture |
| Mouse lift-off distance / surface calibration | Not documented | USB capture |
| Separate effect for the underglow | Not exposed by the protocol | Use `custom` with an `underglow` colour |
| Macros | Left out on purpose for now | |

Static per-key and per-zone colours are covered by the `custom` effect.

## Layout

```
crates/razer-core   protocol, devices, config (no UI)
  report.rs         90-byte report, checksum
  commands.rs       one function per command, byte-for-byte as OpenRazer builds them
  transport.rs      hidapi feature reports, retries; mock for tests
  device.rs         models, discovery, typed API (set_effect, set_dpi_stages, battery...)
  layout.rs         Huntsman Elite key positions
  config.rs         TOML profiles, validation, apply
crates/razerctl     CLI
crates/razerless    tray app (tao + tray-icon), device worker thread
crates/razerless-gui  settings window (egui / eframe), own device thread
```

`cargo test` runs the unit tests (no hardware needed).

## Licence

The settings window bundles the Inter font (SIL Open Font License 1.1,
`crates/razerless-gui/assets/Inter-LICENSE.txt`).

GPL-2.0-or-later. The protocol details come from
[OpenRazer](https://github.com/openrazer/openrazer) (GPL-2.0-or-later) and
[OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0), so the same licence keeps
this clean if you ever publish it.
