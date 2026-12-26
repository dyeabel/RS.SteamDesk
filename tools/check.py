"""Runs the release build against tools/mockdeck.py and renders what it draws.

    python tools/check.py [OUTDIR]

Uses the settings of the original plugins found in the local Stream Deck profiles, so nothing
personal is stored in the repository. Never presses a volume key.
"""
import base64
import glob
import json
import os
import shutil
import subprocess
import sys
import threading

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "target", "check"))
EXE = os.path.join(ROOT, "dist", "com.rs.steamdesk.sdPlugin", "rs-steamdesk.exe")
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
ORIGINALS = {
    "kr.co.postgresql.nova-clock.numeral-duo.key": "clock", "com.squierstream.sysmon.status": "sysmon",
    "com.elgato.volume-controller.output-device-control": "volume", "com.elgato.weather.weather": "weather",
    "com.elgato.weather.forecast": "forecast", "com.artrointel.avengerskey": "avengers",
}


def own_keys():
    for path in glob.glob(os.path.expandvars(r"%APPDATA%\Elgato\StreamDeck\ProfilesV3\**\manifest.json"), recursive=True):
        for controller in json.load(open(path, encoding="utf-8")).get("Controllers") or []:
            for action in (controller.get("Actions") or {}).values():
                if action["UUID"] in ORIGINALS:
                    yield ORIGINALS[action["UUID"]], action["Settings"]


def run(name, keys, steps):
    out = os.path.join(OUT, name)
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    keys = [{"context": c, "action": "com.rs.steamdesk." + a, "settings": s} for c, a, s in keys]
    path = os.path.join(out, "scenario.json")
    json.dump({"keys": keys, "steps": steps}, open(path, "w", encoding="utf-8"))
    r = subprocess.run([sys.executable, os.path.join(ROOT, "tools", "mockdeck.py"), path, out, "--", EXE],
                       capture_output=True, text=True, timeout=90)
    print(f"== {name}\n{r.stdout}{r.stderr}")


def press(ctx, hold=0.1):
    return [{"down": ctx}, {"wait": hold}, {"up": ctx}]


def main():
    own = [(f"{a}{i}", a, s) for i, (a, s) in enumerate(own_keys())]
    base = next((s["Base64ImageString"] for _, a, s in own if a == "avengers"), "")
    volume = {"deviceId": "default", "volume": "50"}
    fader = dict(volume, action="adjust")
    effect = {"mTrigger": "OnKeyPressed", "mHexRgb": "#ff3030", "mAlpha": "200", "mDelay": 0, "mDuration": 1.2}
    marker = os.path.join(OUT, "marker.txt")
    if os.path.exists(marker):
        os.remove(marker)
    command = {"mTrigger": "OnKeyPressed", "mType": "ExecuteCommand", "mMetadata": f'echo ok> "{marker}"'}
    kinds = ["Flash", "ColorOverlay", "CircleSpread", "Pie", "BorderWave", "BlendGrayscaleFiltering"]
    looks = [(f"{i:02d}-{a}", a, s) for i, (a, s) in enumerate([
        *[("clock", {"numeralStyle": st, "use24Hour": True, "paletteId": p})
          for st, p in (("solid", "teal-orange"), ("hybrid", "violet-rose"), ("outline", "ice-silver"))],
        ("clock", {"showDate": True, "lang": "cs", "numeralStyle": "hybrid", "paletteId": "smoke-pearl"}),
        ("clock", {"showDate": True, "numeralStyle": "hybrid", "paletteId": "slate-fog"}), ("sysmon", {}),
        ("volume", dict(fader, volumeStep=5)), ("volume", dict(fader, volumeStep=-5)),
        ("volume", dict(fader, volumeStep=-5, style="horizontal")), ("volume", dict(fader, volumeStep=5, style="horizontal")),
        ("volume", dict(fader, volumeStep=5, style="static")), ("volume", dict(volume, action="set")),
        ("volume", dict(volume, action="mute", flow="input")), ("volume", {"deviceId": "missing"}),
        ("weather", {}), ("media", {}), ("media", {"showTime": False}),
    ])]
    effects = [(k, "avengers", {"Base64ImageString": base, "FunctionConfigurations": [command] if k == "Pie" else [],
                                "EffectConfigurations": [dict(effect, mType=k, mMetadata="false true")]}) for k in kinds]
    pressed = [c for c, a, _ in own if a in ("clock", "weather", "forecast")]
    jobs = [
        ("own", own, [{"wait": 4}] + [s for c in pressed for s in press(c)] + [{"wait": 1}]
         + [{"mem": "after presses"}, {"wait": 12}, {"mem": "12 s later"}]),
        ("looks", looks, [{"wait": 3}]),
        ("effects", effects, [{"wait": 1}] + [s for k in kinds for s in press(k, 0)] + [{"wait": 2.5}, {"mem": "after effects"}]),
    ]
    threads = [threading.Thread(target=run, args=j) for j in jobs]
    [t.start() for t in threads]
    [t.join() for t in threads]
    print("command ran:", os.path.exists(marker))

    html = ['<body style="background:#333;color:#ccc;font:10px sans-serif;margin:6px">']
    for name, keys, _ in jobs:
        html.append(f"<div>{name}</div>")
        for ctx, _, _ in keys:
            files = sorted(glob.glob(os.path.join(OUT, name, ctx + "-????.*")))
            wanted = files[:: max(1, len(files) // 5)][:6] if name == "effects" else files[-1:] if name == "looks" else files[:1] + files[len(files) // 2:len(files) // 2 + 1] + files[-1:]
            for f in dict.fromkeys(wanted):
                kind = "svg+xml" if f.endswith("svg") else "png"
                data = base64.b64encode(open(f, "rb").read()).decode()
                html.append(f'<div style="display:inline-block;margin:2px;text-align:center"><img width=96 height=96 '
                            f'style="background:#000" src="data:image/{kind};base64,{data}"><br>{os.path.basename(f)[:-4]}</div>')
    sheet = os.path.join(OUT, "sheet.html")
    open(sheet, "w", encoding="utf-8").write("".join(html))
    subprocess.run([EDGE, "--headless=new", "--disable-gpu", f"--user-data-dir={OUT}\\edge", "--window-size=1450,1000",
                    f"--screenshot={OUT}\\sheet.png", "file:///" + sheet.replace("\\", "/")], capture_output=True, timeout=40)


if __name__ == "__main__":
    main()
