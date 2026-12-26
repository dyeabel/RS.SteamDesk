# RS SteamDesk

Jeden nativní plugin pro Stream Deck (Rust, bez Node.js) místo pěti samostatných.

| Tlačítko | Nahrazuje | Stisk |
|---|---|---|
| Hodiny | Nova Clock – Numeral Duo | krátký: barva, dlouhý: datum |
| Monitor systému | SysMon | Správce úloh |
| Hlasitost zařízení | Volume Controller – vstupní a výstupní zařízení | ztlumit / nastavit / změnit (lze podržet) |
| Právě hraje | – (nové) | krátký: přehrát / pozastavit, dlouhý: další skladba |
| Počasí, Předpověď | Weather | podrobnosti na 5 s |
| Avengers Key | Avengers Key | vlastní funkce a efekty |

Názvy nastavení jsou stejné jako v původních pluginech. Na stránce nastavení je proto tlačítko
**Převzít nastavení z původního pluginu**, které je načte z profilů Stream Decku (profily jen čte).

Chybí: otočné ovladače (Stream Deck +), hlasitost jednotlivých aplikací, kvalita ovzduší a ostatní
ciferníky Nova Clock.

## Sestavení

```powershell
.\build.ps1
```

Vznikne `dist\com.rs.steamdesk.streamDeckPlugin`; nainstaluje se poklepáním.

## Testy

```powershell
cargo test                  # jednotkové testy
python tools\check_pi.py    # stránky nastavení v Edge
python tools\check.py       # celý plugin proti simulovanému Stream Decku, obrázky v target\check
```

## Struktura

- `src/main.rs` – smyčka událostí; tlačítko se budí jen tehdy, když má co dělat
- `src/deck.rs`, `src/ws.rs` – protokol Stream Decku
- `src/clock.rs`, `sysmon.rs`, `volume.rs`, `media/`, `weather.rs`, `avengers/` – jednotlivá tlačítka
- `src/ryzen.rs` – teplota CPU z AMD Ryzen Master Monitoring SDK, když neběží LibreHardwareMonitor
- `src/legacy.rs` – převzetí nastavení
- `plugin/` – manifest, ikony a stránky nastavení

Avengers Key je port projektu [streamdeck-avengers](https://github.com/artrointel/streamdeck-avengers) (MIT).
