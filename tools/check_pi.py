"""Opens every settings page in headless Edge with a fake Stream Deck connection and checks it."""
import json
import os
import re
import shutil
import subprocess
import sys
import threading

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "target", "check-pi")
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
DEVICE = {"id": "dev1", "name": "Reproduktory"}
CASES = [
    ("clock", "clock", {"paletteId": "ice-silver", "numeralStyle": "outline"}, """
        ok($('.on').dataset.id === 'ice-silver', 'palette shown');
        $('[data-id=navy-mist]').click(); ok(last().payload.paletteId === 'navy-mist', 'palette saved');
        change('[data-key=use24Hour]', e => e.checked = true); ok(last().payload.use24Hour === true, 'checkbox');"""),
    ("sysmon", "sysmon", {"pollSeconds": "", "cpuTempOff": True}, """
        ok($('[data-key=cpuTempOff]').checked, 'checkbox shown');
        type('[data-key=pollSeconds]', '5'); ok(last().payload.pollSeconds === '5', 'number');"""),
    ("media", "media", {}, """
        ok($('[data-key=showTime]').checked, 'time shown by default');
        change('[data-key=showTime]', e => e.checked = false); ok(last().payload.showTime === false, 'time hidden');
        ok(!$('#legacy-find'), 'nothing to take over');"""),
    ("volume", "volume", {"action": "adjust", "deviceId": "gone", "friendlyName": "Sluchátka"}, """
        ok(sent.some(m => m.payload.cmd === 'devices'), 'asks for devices');
        reply({devices: [DEVICE]});
        ok($('#device').selectedOptions[0].text.includes('nepřipojeno'), 'missing device kept');
        change('#device', e => e.value = 'dev1');
        ok(last().payload.deviceId === 'dev1' && last().payload.friendlyName === 'Reproduktory', 'device saved');
        ok($('#volume').hidden && !$('#step').hidden, 'fields follow action');
        change('[data-key=flow]', e => e.value = 'input');
        ok(PI.settings.deviceId === 'default' && last().payload.cmd === 'devices', 'flow resets device');"""),
    ("weather", "forecast", {"location": {"name": "Praha"}, "backgroundTransparent": True}, """
        ok($('#place').textContent === 'Praha' && $('#theme').hidden && !$('#offset').hidden, 'place shown');
        window.fetch = async () => ({json: async () => ({results: [{name: 'Brno', country: 'Česko', country_code: 'CZ', latitude: 49.2, longitude: 16.6}]})});
        $('#search').value = 'Brno'; await find(); $('#found button').click();
        ok(last().payload.location.lat === 49.2 && $('#place').textContent === 'Brno', 'place saved');"""),
    ("avengers", "avengers", {"FunctionConfigurations": [{"mType": "Keycode", "mMetadata": "17 67"}],
                              "EffectConfigurations": [{"mType": "Pie", "mHexRgb": "#ff0000", "mAlpha": "100", "mMetadata": "true false"}]}, """
        ok($('#functions input').value === 'Ctrl + C', 'shortcut shown');
        const k = $('#functions input');
        for (const [t, c] of [['keydown', 18], ['keydown', 115], ['keyup', 115], ['keyup', 18]]) k['on' + t]({keyCode: c, preventDefault() {}});
        ok(last().payload.FunctionConfigurations[0].mMetadata === '18 115', 'shortcut recorded');
        $('#add-function').click(); change('#functions .card:last-child label input', e => e.value = 'C:\\\\Windows');
        ok(last().payload.FunctionConfigurations[1].mMetadata === 'C:\\\\Windows', 'function saved');
        $('#functions .card:last-child > button').click(); ok(last().payload.cmd === 'icon' && last().payload.path === 'C:\\\\Windows', 'icon command');
        const boxes = document.querySelectorAll('#effects [type=checkbox]'); ok(boxes[0].checked && !boxes[1].checked, 'pie flags');
        boxes[1].click(); ok(last().payload.EffectConfigurations[0].mMetadata === 'true true', 'pie saved');
        $('#effects .head button').click(); ok(last().payload.EffectConfigurations.length === 0, 'effect removed');"""),
]
COMMON = """
<script>
const sent = [], results = [], DEVICE = %s;
const $ = s => document.querySelector(s), last = () => sent[sent.length - 1];
const ok = (c, name) => results.push((c ? 'ok ' : 'FAIL ') + name);
const change = (s, f) => { const e = $(s); f(e); e.dispatchEvent(new Event('change')); };
const type = (s, v) => { const e = $(s); e.value = v; e.dispatchEvent(new Event('input')); };
const reply = payload => PI.ws.onmessage({data: JSON.stringify({event: 'sendToPropertyInspector', payload})});
window.WebSocket = class { send(m) { m = JSON.parse(m); if (m.payload) sent.push(m); } };
window.onerror = (m, _, line) => results.push('FAIL ' + m + ' @' + line);
(async () => {
  connectElgatoStreamDeckSocket(1, 'ctx', 'registerPropertyInspector', '{}', JSON.stringify({action: 'com.rs.steamdesk.%s', payload: {settings: %s}}));
  PI.ws.onopen();
  try { %s
    if (PI.replaces) {
      $('#legacy-find').click(); ok(last().payload.cmd === 'legacy', 'legacy asked');
      reply({legacy: [{label: 'x', settings: {marker: 1}}]}); $('#legacy-list button').click();
      const saved = sent.filter(m => m.event === 'setSettings').pop().payload;
      ok(saved.marker === 1 && !('deviceId' in saved), 'legacy taken over');
    }
  } catch (e) { results.push('FAIL ' + e); }
  document.body.append(Object.assign(document.createElement('pre'), {id: 'results', textContent: results.join('\\n')}));
})();
</script>"""


def run(page, action, settings, script, failures):
    html = open(os.path.join(ROOT, "plugin", "pi", page + ".html"), encoding="utf-8").read()
    # `$` is declared by the avengers page itself
    common = COMMON % (json.dumps(DEVICE), action, json.dumps(settings), script)
    if page == "avengers":
        common = common.replace("const $ = s => document.querySelector(s), last", "const last")
        common = re.sub(r"\$\((?=['s])", "document.querySelector(", common)
    path = os.path.join(OUT, page + ".html")
    open(path, "w", encoding="utf-8").write(html.replace("</body>", common + "</body>"))
    r = subprocess.run([EDGE, "--headless=new", "--disable-gpu", f"--user-data-dir={OUT}\\{page}", "--virtual-time-budget=3000",
                        "--dump-dom", "file:///" + path.replace("\\", "/")], capture_output=True, timeout=45)
    m = re.search(r'<pre id="results">(.*?)</pre>', r.stdout.decode("utf-8", "replace"), re.S)
    text = m.group(1) if m else "FAIL no result"
    if "FAIL" in text:
        failures.append(page)
    print(f"== {page}\n{text}")


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    os.makedirs(OUT)
    for f in ("pi.css", "pi.js"):
        shutil.copy(os.path.join(ROOT, "plugin", "pi", f), OUT)
    failures = []
    threads = [threading.Thread(target=run, args=(*c, failures)) for c in CASES]
    [t.start() for t in threads]
    [t.join() for t in threads]
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
