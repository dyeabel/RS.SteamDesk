<h1 align="center">RS SteamDesk</h1>

<p align="center"><b>Jeden malý nativní plugin pro Stream Deck místo pěti.</b><br>Hodiny, monitor systému, hlasitost, právě hraje, počasí a animovaná tlačítka, napsané v Rustu. Bez Node.js.</p>

<p align="center">
  <a href="https://github.com/dyeabel/RS.SteamDesk/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/dyeabel/RS.SteamDesk?color=2a9d8f"></a>
  <img alt="Windows 10 | 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-2a9d8f">
  <img alt="Stream Deck 6.5+" src="https://img.shields.io/badge/Stream%20Deck-6.5%2B-2a9d8f">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-native-2a9d8f">
  <a href="LICENSE"><img alt="Licence MIT" src="https://img.shields.io/badge/license-MIT-2a9d8f"></a>
</p>

<p align="center"><img src="docs/hero.png" width="760" alt="Deset tlačítek Stream Decku: hodiny, datum, monitor systému, právě hraje, Avengers Key, počasí, předpověď, posuvník hlasitosti přes dvě tlačítka a ztlumení"></p>

<p align="center"><a href="README.md">English</a> · <b>Česky</b></p>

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
