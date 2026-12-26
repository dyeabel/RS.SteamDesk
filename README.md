<h1 align="center">RS SteamDesk</h1>

<p align="center"><b>One small native Stream Deck plugin instead of five.</b><br>Clock, system monitor, volume, now playing, weather and animated keys, written in Rust.<br>Most keys together need under 5 MB of memory and almost no CPU.</p>

<p align="center">
  <a href="https://github.com/dyeabel/RS.SteamDesk/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/dyeabel/RS.SteamDesk?color=2a9d8f"></a>
  <img alt="Windows 10 | 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-2a9d8f">
  <img alt="Stream Deck 6.5+" src="https://img.shields.io/badge/Stream%20Deck-6.5%2B-2a9d8f">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-native-2a9d8f">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-2a9d8f"></a>
</p>

<p align="center"><img src="docs/hero.png" width="760" alt="Ten Stream Deck keys: clock, date, system monitor, now playing, Avengers Key, weather, forecast, a volume slider across two keys and mute"></p>

<p align="center"><b>English</b> · <a href="README.cs.md">Česky</a></p>

## Light on memory and CPU

Keys that are always on should not cost you anything you'd notice. RS SteamDesk is a single native program of about 1 MB, and all your keys share it.

| Keys in use | Memory | CPU |
|---|---|---|
| Clock only | **1.6 MB** | too little to measure |
| Six keys: clock, now playing, volume, weather, forecast, Avengers Key | **under 5 MB** | under 0.1% of one core |
| The same six and the system monitor | **27 MB** | under 0.2% of one core |

For comparison, an empty Node.js process takes about 19 MB before a plugin does anything, and every Node.js plugin runs its own.

- **No runtime.** No Node.js, no browser engine and nothing extra to install.
- **Sleeps most of the time.** A key wakes up only when it has something to do. The clock wakes once a minute.
- **Sends only changes.** A picture that looks the same as before isn't sent to Stream Deck again.
- **The system monitor pays for the GPU reading.** Most of its memory belongs to NVIDIA's own library.

<sub>Private memory and CPU time of version 0.3.0 on Windows 11 with a Ryzen 5 7600, an NVIDIA card and Stream Deck 8.0. Node.js 24 as shipped with Stream Deck.</sub>

## Keys

| &nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;| Key | What it shows | Press |
|:---:|---|---|---|
| <img src="docs/keys/clock.png" width="72" alt=""> | **Clock** | Time or date in large digits, 31 color palettes, 3 digit styles | Short: next color<br>Hold: time / date |
| <img src="docs/keys/sysmon.png" width="72" alt=""> | **System monitor** | CPU, GPU and RAM load, CPU and GPU temperature | Opens Task Manager |
| <img src="docs/keys/media.png" width="72" alt=""> | **Now playing** | Cover, remaining time and progress of what plays in an app or a browser | Short: play / pause<br>Hold: next track |
| <img src="docs/keys/volume.png" width="72" alt=""> | **Device volume** | Any output or microphone; a slider can span two keys | Mute, set or change<br>(hold to repeat) |
| <img src="docs/keys/weather.png" width="72" alt=""> | **Weather** | Current temperature and conditions | Details for 5 s |
| <img src="docs/keys/forecast.png" width="72" alt=""> | **Forecast** | The next two days | Details for 5 s |
| <img src="docs/keys/avengers.png" width="72" alt=""> | **Avengers Key** | Your own picture | Your own actions (file, website, command, shortcut, text, sound) and effects |

The names of the actions and the settings pages are in Czech. Dates and weekdays can be shown in English or Czech.

## Installation

1. Download `com.rs.steamdesk.streamDeckPlugin` from the [latest release](https://github.com/dyeabel/RS.SteamDesk/releases/latest).
2. Double-click it and confirm the installation in Stream Deck.
3. Drag the keys from the **RS SteamDesk** category onto your Stream Deck.

To update, install the newer version the same way. Your keys keep their settings.

## Moving from the original plugins

RS SteamDesk replaces Nova Clock (Numeral Duo), SysMon, Volume Controller (devices), Weather and Avengers Key. Setting names are the same, so the button **Převzít nastavení z původního pluginu** on a settings page can take the settings over. It only reads your Stream Deck profiles and never changes them.

Not included: Stream Deck + dials, volume of single applications, air quality and the other Nova Clock faces.

## Good to know

- **CPU temperature:** Windows does not provide it. The plugin reads it from [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) with its Remote Web Server turned on, or from the AMD Ryzen Master Monitoring SDK, if that is installed and Stream Deck runs as administrator.
- **GPU:** NVIDIA cards work out of the box. Other cards need LibreHardwareMonitor.
- **Now playing:** some apps and websites don't report the length, so the key shows no progress for them. Skipping works only where the player offers it.
- **Network:** only the weather keys go online. They send the chosen place to [Open-Meteo](https://open-meteo.com/).

## Building

You need [Rust](https://rustup.rs/) on Windows.

```powershell
.\build.ps1
```

This creates `dist\com.rs.steamdesk.streamDeckPlugin`.

```powershell
cargo test                  # unit tests
python tools\check_pi.py    # settings pages in Edge
python tools\check.py       # the whole plugin against a simulated Stream Deck
```

| Path | Contents |
|---|---|
| `src/main.rs`, `deck.rs`, `ws.rs` | Event loop and the Stream Deck protocol |
| `src/clock.rs`, `sysmon.rs`, `volume.rs`, `media/`, `weather.rs`, `avengers/` | The keys |
| `src/ryzen.rs` | CPU temperature from the AMD SDK |
| `src/legacy.rs` | Taking over settings of the original plugins |
| `plugin/` | Manifest, icons and settings pages |

## Credits

- Avengers Key is a port of [streamdeck-avengers](https://github.com/artrointel/streamdeck-avengers) by Artrointel (MIT).
- Weather data by [Open-Meteo.com](https://open-meteo.com/) (CC BY 4.0).

RS SteamDesk is an independent project, not affiliated with Elgato or the authors of the original plugins.

## License

[MIT](LICENSE)
