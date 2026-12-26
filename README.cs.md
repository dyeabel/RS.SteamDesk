<h1 align="center">RS SteamDesk</h1>

<p align="center"><b>Jeden malý nativní plugin pro Stream Deck místo pěti.</b><br>Hodiny, monitor systému, hlasitost, právě hraje, počasí a animovaná tlačítka, napsané v Rustu.<br>Většina tlačítek si dohromady vystačí s pamětí pod 5 MB a skoro bez procesoru.</p>

<p align="center">
  <a href="https://github.com/dyeabel/RS.SteamDesk/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/dyeabel/RS.SteamDesk?color=2a9d8f"></a>
  <img alt="Windows 10 | 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-2a9d8f">
  <img alt="Stream Deck 6.5+" src="https://img.shields.io/badge/Stream%20Deck-6.5%2B-2a9d8f">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-native-2a9d8f">
  <a href="LICENSE"><img alt="Licence MIT" src="https://img.shields.io/badge/license-MIT-2a9d8f"></a>
</p>

<p align="center"><img src="docs/hero.png" width="760" alt="Deset tlačítek Stream Decku: hodiny, datum, monitor systému, právě hraje, Avengers Key, počasí, předpověď, posuvník hlasitosti přes dvě tlačítka a ztlumení"></p>

<p align="center"><a href="README.md">English</a> · <b>Česky</b></p>

## Nenáročný na paměť i procesor

Tlačítka, která běží pořád, by neměla počítač nijak znatelně zatěžovat. RS SteamDesk je jediný nativní program o velikosti asi 1 MB a všechna tlačítka ho sdílejí.

| Použitá tlačítka | Paměť | Procesor |
|---|---|---|
| Jen hodiny | **1,6 MB** | neměřitelně málo |
| Šest tlačítek: hodiny, právě hraje, hlasitost, počasí, předpověď, Avengers Key | **pod 5 MB** | pod 0,1 % jednoho jádra |
| Stejných šest a monitor systému | **27 MB** | pod 0,2 % jednoho jádra |

Pro srovnání: prázdný proces Node.js zabere asi 19 MB dřív, než plugin cokoli udělá, a každý plugin v Node.js má svůj vlastní.

- **Žádné běhové prostředí.** Žádný Node.js ani jádro prohlížeče a nic navíc k instalaci.
- **Většinu času spí.** Tlačítko se probudí, jen když má co dělat. Hodiny jednou za minutu.
- **Posílá jen změny.** Obrázek, který vypadá stejně jako předchozí, se do Stream Decku znovu neposílá.
- **Monitor systému platí za čtení grafické karty.** Většina jeho paměti patří knihovně od NVIDIA.

<sub>Soukromá paměť a čas procesoru verze 0.3.0 ve Windows 11 s Ryzenem 5 7600, kartou NVIDIA a Stream Deckem 8.0. Node.js 24 dodávaný se Stream Deckem.</sub>

## Tlačítka

| &nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;| Tlačítko | Co ukazuje | Stisk |
|:---:|---|---|---|
| <img src="docs/keys/clock.png" width="72" alt=""> | **Hodiny** | Čas nebo datum velkými číslicemi, 31 barevných palet, 3 styly číslic | Krátký: další barva<br>Podržení: čas / datum |
| <img src="docs/keys/sysmon.png" width="72" alt=""> | **Monitor systému** | Zatížení CPU, GPU a RAM, teplota CPU a GPU | Otevře Správce úloh |
| <img src="docs/keys/media.png" width="72" alt=""> | **Právě hraje** | Obal, zbývající čas a průběh toho, co hraje v aplikaci nebo v prohlížeči | Krátký: přehrát / pozastavit<br>Podržení: další skladba |
| <img src="docs/keys/volume.png" width="72" alt=""> | **Hlasitost zařízení** | Libovolný výstup nebo mikrofon, posuvník může jít přes dvě tlačítka | Ztlumit, nastavit nebo změnit<br>(lze podržet) |
| <img src="docs/keys/weather.png" width="72" alt=""> | **Počasí** | Aktuální teplota a stav | Podrobnosti na 5 s |
| <img src="docs/keys/forecast.png" width="72" alt=""> | **Předpověď** | Další dva dny | Podrobnosti na 5 s |
| <img src="docs/keys/avengers.png" width="72" alt=""> | **Avengers Key** | Vlastní obrázek | Vlastní funkce (soubor, web, příkaz, zkratka, text, zvuk) a efekty |

## Instalace

1. Stáhněte `com.rs.steamdesk.streamDeckPlugin` z [posledního vydání](https://github.com/dyeabel/RS.SteamDesk/releases/latest).
2. Poklepejte na něj a potvrďte instalaci ve Stream Decku.
3. Z kategorie **RS SteamDesk** přetáhněte tlačítka na svůj Stream Deck.

Novější verzi nainstalujete stejně, nastavení tlačítek zůstane.

## Přechod z původních pluginů

RS SteamDesk nahrazuje Nova Clock (Numeral Duo), SysMon, Volume Controller (zařízení), Weather a Avengers Key. Názvy nastavení jsou stejné, takže je tlačítko **Převzít nastavení z původního pluginu** na stránce nastavení umí převzít. Profily Stream Decku jen čte, nikdy je nemění.

Chybí: otočné ovladače (Stream Deck +), hlasitost jednotlivých aplikací, kvalita ovzduší a ostatní ciferníky Nova Clock.

## Dobré vědět

- **Teplota CPU:** Windows ji neposkytují. Plugin ji čte z [LibreHardwareMonitoru](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) se zapnutým Remote Web Serverem, nebo z AMD Ryzen Master Monitoring SDK, pokud je nainstalované a Stream Deck běží jako správce.
- **Grafická karta:** karty NVIDIA fungují rovnou, ostatní potřebují LibreHardwareMonitor.
- **Právě hraje:** některé aplikace a weby délku nehlásí, u nich se průběh nezobrazí. Přeskočit skladbu jde jen tam, kde to přehrávač nabízí.
- **Síť:** na internet chodí jen počasí. Posílá zvolené místo službě [Open-Meteo](https://open-meteo.com/).

Sestavení, testy a struktura projektu jsou popsané v [anglickém README](README.md#building).

## Poděkování

- Avengers Key je port projektu [streamdeck-avengers](https://github.com/artrointel/streamdeck-avengers) od Artrointel (MIT).
- Data o počasí poskytuje [Open-Meteo.com](https://open-meteo.com/) (CC BY 4.0).

RS SteamDesk je nezávislý projekt, nesouvisí s firmou Elgato ani s autory původních pluginů.

## Licence

[MIT](LICENSE)
