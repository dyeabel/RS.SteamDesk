// Shared by all settings pages. Elements with data-key are bound to the setting of that name.
const PI = {
  /** False for keys that did not exist as a separate plugin. */
  replaces: true,
  settings: {}, defaults: {}, onsettings() {}, onmessage() {}, onready() {},

  send(event, payload) {
    this.ws.send(JSON.stringify({ event, action: this.action, context: this.uuid, payload }));
  },
  save() { this.send("setSettings", this.settings); },
  set(key, value) { this.settings[key] = value; this.save(); this.show(); },
  value(key) { return this.settings[key] ?? this.defaults[key]; },

  show() {
    for (const el of document.querySelectorAll("[data-key]")) {
      const v = this.value(el.dataset.key);
      if (el.type === "checkbox") el.checked = v === true;
      else if (document.activeElement !== el || el.tagName === "SELECT") el.value = v ?? "";
    }
    this.onsettings();
  },

  legacy(list) {
    const box = document.getElementById("legacy-list");
    box.replaceChildren(...list.map(({ label, settings }) => {
      const b = document.createElement("button");
      b.textContent = label;
      b.onclick = () => { this.settings = settings; this.save(); this.show(); };
      return b;
    }));
    if (!list.length) box.textContent = "V profilech jsem nenašel žádné tlačítko původního pluginu.";
  },
};

window.connectElgatoStreamDeckSocket = (port, uuid, register, info, actionInfo) => {
  const a = JSON.parse(actionInfo);
  Object.assign(PI, { uuid, action: a.action, settings: a.payload.settings || {} });

  if (PI.replaces) {
    const section = document.createElement("div");
    section.id = "legacy";
    section.innerHTML = `<button id="legacy-find">Převzít nastavení z původního pluginu…</button>
      <div id="legacy-list" class="list" style="margin-top:8px"></div>`;
    document.body.append(section);
    document.getElementById("legacy-find").onclick = () => PI.send("sendToPlugin", { cmd: "legacy" });
  }

  for (const el of document.querySelectorAll("[data-key]")) {
    const typed = el.tagName === "TEXTAREA" || el.type === "text" || el.type === "number";
    el.addEventListener(typed ? "input" : "change", () =>
      PI.set(el.dataset.key, el.type === "checkbox" ? el.checked : el.value));
  }
  PI.show();
  PI.ws = new WebSocket(`ws://127.0.0.1:${port}`);
  PI.ws.onopen = () => {
    PI.ws.send(JSON.stringify({ event: register, uuid }));
    PI.onready();
  };
  PI.ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.event === "didReceiveSettings") { PI.settings = m.payload.settings || {}; PI.show(); }
    if (m.event === "sendToPropertyInspector") {
      if (m.payload.legacy) PI.legacy(m.payload.legacy);
      if (m.payload.settings) { PI.settings = m.payload.settings; PI.show(); }
      PI.onmessage(m.payload);
    }
  };
};
