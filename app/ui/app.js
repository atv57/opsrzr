"use strict";

const tauri = window.__TAURI__;
const backend = {
  call: (cmd, args) => tauri.core.invoke(cmd, args),
  onChange: (fn) => tauri.event.listen("devices-changed", (e) => fn(e.payload)),
};

let devices = [];
let selectedKey = null;
let view = "device";
let settings = { launch_at_startup: false, start_in_tray: true, close_to_tray: true, theme: "system", dpi_step: 50, version: "" };
const $ = (s, el = document) => el.querySelector(s);
const panel = $("#panel");
const list = $("#devices");

const KIND = { mouse: "Mouse", keyboard: "Keyboard", mousepad: "Mousepad", headset: "Headset", keypad: "Keypad", dock: "Dock", laptop: "Laptop", accessory: "Accessory", unknown: "Device" };
const EFFECT_IDS = { off: 0x00, static: 0x01, breathing: 0x02, spectrum: 0x03 };
const EFFECT_NAMES = { off: "Off", static: "Static", breathing: "Breathing", spectrum: "Spectrum", custom: "Custom", other: "Other" };
const lightZone = new Map();
const lastColor = new Map();
const stageDraft = new Map();

const chevron = '<svg viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M1.5 3.5 5 7l3.5-3.5"/></svg>';
const tick = '<svg viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d="M1.5 5.2 4 7.6l4.5-5"/></svg>';

function esc(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

function renderList() {
  $("#count").textContent = devices.length === 1 ? "1 device connected" : `${devices.length} devices connected`;
  list.innerHTML = devices.map((d) => {
    const quick = d.dpi
      ? `${d.dpi.x}<span>DPI</span>${d.polling ?? "-"}<span>Hz</span>`
      : d.leds[0]?.brightness != null
        ? `${Math.round(d.leds[0].brightness / 2.55)}<span>% brightness</span>`
        : `<span>${d.known ? "Connected" : "Autodetected"}</span>`;
    return `<button class="dev" role="option" type="button" data-key="${esc(d.key)}" aria-selected="${view === "device" && d.key === selectedKey}">
      <div class="n">${esc(d.name)}</div>
      <div class="m">${KIND[d.kind] ?? "Device"} · ${d.battery != null ? `Battery ${d.battery}%` : "Wired"}</div>
      <div class="q">${quick}</div>
    </button>`;
  }).join("");
}

list.addEventListener("click", (e) => {
  const b = e.target.closest(".dev");
  if (b) select(b.dataset.key);
});
list.addEventListener("keydown", (e) => {
  if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
  const i = devices.findIndex((d) => d.key === selectedKey);
  const next = devices[Math.max(0, Math.min(devices.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))];
  if (next) { select(next.key); list.querySelector(`[data-key="${CSS.escape(next.key)}"]`)?.focus(); }
  e.preventDefault();
});

function select(key) {
  selectedKey = key;
  setView("device");
}

function setView(next) {
  view = next;
  $("#settings-btn").setAttribute("aria-pressed", String(view === "settings"));
  renderList();
  renderPanel();
}

function renderPanel() {
  if (view === "settings") return renderSettings();
  const d = devices.find((x) => x.key === selectedKey);
  if (!d) {
    panel.replaceChildren($("#tpl-empty").content.cloneNode(true));
    return;
  }
  const meta = [KIND[d.kind] ?? "Device", d.battery != null ? `Battery ${d.battery}%` : "Wired", d.firmware ? `Firmware ${d.firmware}` : null]
    .filter(Boolean).join(" · ");
  const rows = [];
  if (d.dpi) rows.push(dpiRow(d));
  if (d.stages && d.stages.stages.length) rows.push(stagesRow(d));
  if (d.polling != null) rows.push(pollingRow(d));
  if (d.lighting || d.leds.length) rows.push(lightingRow(d));

  panel.innerHTML = `
    <div class="hd">
      <h1>${esc(d.name)}</h1>
      <p>${meta}</p>
      ${d.known ? "" : `<p class="note"><b>Not in the device list.</b> Settings were autodetected and some may be missing.</p>`}
    </div>
    <div class="spec">${rows.join("") || `<div class="row"><div class="k lbl">Settings</div><div class="v" style="grid-column:2/-1;color:var(--muted)">This device answered, but its supported settings aren't known yet.</div></div>`}</div>`;
  wirePanel(d);
}

const stamp = (id) => `<span class="stamp" id="stamp-${id}" role="status"></span>`;

function dpiRow(d) {
  const max = d.dpi_max ?? 20000;
  const pct = ((d.dpi.x - 100) / (max - 100)) * 100;
  return `<div class="row tall" id="row-dpi">
    <div class="k lbl">DPI<small>Sensitivity</small></div>
    <div class="v"><input class="big" id="dpi-num" inputmode="numeric" value="${d.dpi.x}" aria-label="DPI" maxlength="5"><span class="u">DPI</span></div>
    <div class="range">
      <input type="range" id="dpi-range" min="100" max="${max}" step="${settings.dpi_step}" value="${d.dpi.x}" aria-label="DPI slider" style="--fill:${pct}%">
      ${tickScale(100, max)}
      <div class="ends"><span>100</span><span>${max}</span></div>
    </div>
    ${stamp("dpi")}
  </div>`;
}

function tickScale(min, max) {
  const span = max - min, lines = [];
  for (let v = Math.ceil(min / 100) * 100; v <= max; v += 100) {
    const x = ((v - min) / span) * 1000;
    const major = v % 1000 === 0;
    lines.push(`<line ${major ? 'class="major" ' : ""}x1="${x.toFixed(2)}" x2="${x.toFixed(2)}" y1="0" y2="${major ? 7 : 3}" vector-effect="non-scaling-stroke"/>`);
  }
  return `<svg class="ticks" viewBox="0 0 1000 7" preserveAspectRatio="none" aria-hidden="true">${lines.join("")}</svg>`;
}

function bigSelect(id, labelledBy, value, options, cls = "", unit = "") {
  // options: [value, text, selected, disabled]
  return `<label class="big-select ${cls}"><span class="big face">${value}</span>${unit ? `<span class="u">${unit}</span>` : ""}${chevron}
    <select id="${id}" aria-labelledby="${labelledBy}">${options.map(([v, t, sel, dis]) => `<option value="${v}" ${sel ? "selected" : ""} ${dis ? "disabled" : ""}>${esc(t)}</option>`).join("")}</select></label>`;
}

const hex = (rgb) => "#" + rgb.map((v) => v.toString(16).padStart(2, "0")).join("");
const toRgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));

function stagesRow(d) {
  const s = d.stages;
  const draft = stageDraft.get(d.key);
  const opts = s.stages.map((st, i) => [i + 1, `Stage ${i + 1} · ${st.x} DPI`, i + 1 === s.active]);
  const max = d.dpi_max ?? 20000;
  const values = draft
    ? `<div class="chips editing" style="--n:5">
        ${draft.map((v, i) => `<input class="chip chip-input" data-i="${i}" inputmode="numeric" maxlength="5" value="${esc(v)}" aria-label="Stage ${i + 1} DPI, 100 to ${max}">`).join("")}
        ${draft.length < 5 ? `<button class="chip chip-add" type="button" data-stage-act="add" aria-label="Add a stage">+</button>` : ""}
      </div>`
    : `<div class="chips" role="radiogroup" aria-label="Active DPI stage" style="--n:${s.stages.length}">
        ${s.stages.map((st, i) => `<button class="chip" type="button" role="radio" data-stage="${i + 1}" aria-checked="${i + 1 === s.active}" title="Double-click to edit">${st.x}</button>`).join("")}
      </div>`;
  const actions = draft
    ? `<span class="row-actions"><button class="btn small" type="button" data-stage-act="save">Save</button><button class="btn small quiet" type="button" data-stage-act="cancel">Cancel</button></span>`
    : `<button class="edit-link" type="button" data-stage-act="edit">Edit stages</button>`;
  return `<div class="row" id="row-stages">
    <div class="k lbl" id="stages-l">DPI stages<small>${draft ? `100 to ${max}; clear one to remove it` : "Button cycles"}</small>${actions}</div>
    <div class="v">${bigSelect("stage-sel", "stages-l", s.active, opts, "", `of ${s.stages.length}`)}</div>
    ${values}
    ${stamp("stages")}
  </div>`;
}

function pollingRow(d) {
  const opts = d.polling_rates.map((hz) => [hz, `${hz} Hz`, hz === d.polling]);
  return `<div class="row" id="row-polling">
    <div class="k lbl" id="poll-l">Polling rate<small>Reports per second</small></div>
    <div class="v">${bigSelect("poll-sel", "poll-l", d.polling, opts, "", "Hz")}</div>
    <div><div class="seg" role="radiogroup" aria-label="Polling rate">
      ${d.polling_rates.map((hz) => `<button type="button" role="radio" data-hz="${hz}" aria-checked="${hz === d.polling}">${hz}</button>`).join("")}
    </div></div>
    ${stamp("polling")}
  </div>`;
}

function lightingRow(d) {
  const led = d.leds.find((l) => l.id === lightZone.get(d.key)) ?? d.leds[0];
  const live = led?.effect ?? null;
  const cur = live?.type ?? null;
  const bright = led?.brightness != null ? Math.round(led.brightness / 2.55) : 100;
  const supported = Object.keys(EFFECT_IDS).filter((k) => !led?.effects?.length || led.effects.includes(EFFECT_IDS[k]));
  const opts = supported.map((k) => [k, EFFECT_NAMES[k], k === cur, false]);
  if (!cur) opts.unshift(["", "Unknown", true, true]);
  else if (!supported.includes(cur)) opts.unshift([cur, cur === "custom" ? "Custom (another app)" : EFFECT_NAMES[cur] ?? "Other", true, true]);
  const label = cur ? EFFECT_NAMES[cur] ?? "Other" : "Unknown";
  const color = Array.isArray(live?.color) ? hex(live.color) : null;
  const colour = color
    ? `<label class="field swatch"><input type="color" id="col" value="${color}" aria-labelledby="col-l"><span id="col-hex">${color.toUpperCase()}</span></label>`
    : `<div class="field swatch" aria-disabled="true"><span class="none" aria-hidden="true"></span><span class="nil" aria-label="No colour">-</span></div>`;
  const zone = d.leds.length > 1
    ? `<div><span class="lbl" id="zone-l">Zone</span><label class="field"><span class="face">${esc(led.name)}</span>${chevron}
        <select id="zone" aria-labelledby="zone-l">${d.leds.map((l) => `<option value="${l.id}" ${l.id === led.id ? "selected" : ""}>${esc(l.name)}</option>`).join("")}</select></label></div>`
    : "";
  const sub = cur === "custom" ? "Set by another app" : d.leds.length > 1 ? "Effect" : esc(led?.name ?? "Effect");
  return `<div class="row tall" id="row-light">
    <div class="k lbl" id="fx-l">Lighting<small>${sub}</small></div>
    <div class="v">${bigSelect("fx", "fx-l", label, opts, `effect${cur && supported.includes(cur) ? "" : " unset"}`)}</div>
    <div class="lt${zone ? " has-zone" : ""}">
      ${zone}
      <div><span class="lbl" id="col-l">Colour</span>${colour}</div>
      <div><span class="lbl" id="br-l">Brightness</span>
        <div class="br"><div class="range"><input type="range" id="br" min="0" max="100" step="1" value="${bright}" aria-labelledby="br-l" style="--fill:${bright}%"></div><b><span id="br-val">${bright}</span><small>%</small></b></div></div>
    </div>
    ${stamp("light")}
  </div>`;
}

function wirePanel(d) {
  const num = $("#dpi-num"), range = $("#dpi-range");
  if (num && range) {
    const max = Number(range.max);
    const setFill = (v) => range.style.setProperty("--fill", `${((v - 100) / (max - 100)) * 100}%`);
    range.addEventListener("input", () => { num.value = range.value; setFill(range.value); num.removeAttribute("aria-invalid"); });
    range.addEventListener("change", () => commitDpi(d, Number(range.value)));
    num.addEventListener("input", () => { num.value = num.value.replace(/\D/g, ""); });
    num.addEventListener("keydown", (e) => {
      if (e.key === "Enter") num.blur();
      if (e.key === "Escape") { num.value = d.dpi.x; num.blur(); }
      if (e.key === "ArrowUp" || e.key === "ArrowDown") {
        const step = settings.dpi_step;
        const v = Math.max(100, Math.min(max, (Number(num.value) || d.dpi.x) + (e.key === "ArrowUp" ? step : -step)));
        num.value = v; range.value = v; setFill(v); e.preventDefault();
      }
    });
    num.addEventListener("blur", () => {
      const v = Number(num.value);
      if (v === d.dpi.x) return;
      if (!v || v < 100 || v > max) {
        num.setAttribute("aria-invalid", "true");
        show("dpi", "failed", `Enter 100 to ${max}`);
        return;
      }
      num.removeAttribute("aria-invalid");
      range.value = v; setFill(v);
      commitDpi(d, v);
    });
  }

  const setStage = async (active) => {
    if (active === d.stages.active) return;
    const values = d.stages.stages.map((s) => s.x);
    await write("stages", "set_stages", { key: d.key, stages: values, active }, () => {
      d.stages.active = active;
      d.dpi = { x: values[active - 1], y: values[active - 1] };
    });
  };
  const editStages = (focusIndex = 0) => {
    stageDraft.set(d.key, d.stages.stages.map((s) => String(s.x)));
    renderPanel();
    panel.querySelector(`.chip-input[data-i="${focusIndex}"]`)?.select();
  };
  const saveStages = async () => {
    const max = d.dpi_max ?? 20000;
    const raw = [...panel.querySelectorAll(".chip-input")].map((i) => i.value.trim());
    const values = raw.filter((v) => v !== "").map(Number);
    if (!values.length) return show("stages", "failed", "Keep at least one stage");
    const bad = values.find((v) => !Number.isInteger(v) || v < 100 || v > max);
    if (bad !== undefined) return show("stages", "failed", `Stages must be 100 to ${max}`);
    const active = Math.min(d.stages.active, values.length);
    stageDraft.delete(d.key);
    await write("stages", "set_stages", { key: d.key, stages: values, active }, () => {
      d.stages = { active, stages: values.map((v) => ({ x: v, y: v })) };
      d.dpi = { x: values[active - 1], y: values[active - 1] };
    });
  };
  panel.querySelectorAll(".chip[data-stage]").forEach((c) => {
    c.addEventListener("click", () => setStage(Number(c.dataset.stage)));
    c.addEventListener("dblclick", () => editStages(Number(c.dataset.stage) - 1));
  });
  $("#stage-sel")?.addEventListener("change", (e) => setStage(Number(e.target.value)));
  panel.querySelectorAll("[data-stage-act]").forEach((b) => b.addEventListener("click", () => {
    const act = b.dataset.stageAct;
    if (act === "edit") editStages();
    if (act === "cancel") { stageDraft.delete(d.key); renderPanel(); }
    if (act === "save") saveStages();
    if (act === "add") {
      const draft = [...panel.querySelectorAll(".chip-input")].map((i) => i.value);
      const last = Number(draft[draft.length - 1]) || 800;
      draft.push(String(Math.min(d.dpi_max ?? 20000, last * 2)));
      stageDraft.set(d.key, draft);
      renderPanel();
      panel.querySelector(`.chip-input[data-i="${draft.length - 1}"]`)?.select();
    }
  }));
  panel.querySelectorAll(".chip-input").forEach((inp) => {
    inp.addEventListener("input", () => { inp.value = inp.value.replace(/\D/g, ""); });
    inp.addEventListener("keydown", (e) => {
      if (e.key === "Enter") saveStages();
      if (e.key === "Escape") { stageDraft.delete(d.key); renderPanel(); }
    });
  });

  const setPolling = async (hz) => {
    if (hz === d.polling) return;
    await write("polling", "set_polling", { key: d.key, hz }, () => { d.polling = hz; });
  };
  panel.querySelectorAll(".seg button").forEach((b) => b.addEventListener("click", () => setPolling(Number(b.dataset.hz))));
  $("#poll-sel")?.addEventListener("change", (e) => setPolling(Number(e.target.value)));

  const fx = $("#fx"), br = $("#br"), zone = $("#zone");
  const led = () => d.leds.find((l) => l.id === lightZone.get(d.key)) ?? d.leds[0];
  const applyEffect = async (effect, colorHex) => {
    if (!(effect in EFFECT_IDS)) return;
    const l = led();
    const usesColor = effect === "static" || effect === "breathing";
    const rgb = toRgb(colorHex ?? (Array.isArray(l?.effect?.color) ? hex(l.effect.color) : lastColor.get(d.key) ?? "#ffffff"));
    const payload = usesColor ? { type: effect, color: rgb } : { type: effect };
    await write("light", "set_effect", { key: d.key, led: l?.id ?? 4, effect: payload }, () => {
      if (l) l.effect = usesColor ? { type: effect, color: rgb } : { type: effect };
    });
  };
  fx?.addEventListener("change", () => applyEffect(fx.value));
  const col = $("#col");
  col?.addEventListener("input", () => { $("#col-hex").textContent = col.value.toUpperCase(); });
  col?.addEventListener("change", () => { lastColor.set(d.key, col.value); applyEffect(led()?.effect?.type ?? "static", col.value); });
  zone?.addEventListener("change", () => { lightZone.set(d.key, Number(zone.value)); renderPanel(); });
  br?.addEventListener("input", () => { $("#br-val").textContent = br.value; br.style.setProperty("--fill", `${br.value}%`); });
  br?.addEventListener("change", () => {
    const value = Math.round(Number(br.value) * 2.55);
    const l = led();
    write("light", "set_brightness", { key: d.key, led: l?.id ?? 4, value }, () => { if (l) l.brightness = value; });
  });
}

function commitDpi(d, v) {
  return write("dpi", "set_dpi", { key: d.key, x: v, y: v }, () => { d.dpi = { x: v, y: v }; });
}

const SETTING_ROWS = [
  { id: "signin", key: "At sign-in", sub: "What happens when you sign in to Windows",
    options: [["off", "Don't start"], ["window", "Open window"], ["tray", "Start in tray"]],
    get: (s) => (!s.launch_at_startup ? "off" : s.start_in_tray ? "tray" : "window"),
    set: (s, v) => ({ ...s, launch_at_startup: v !== "off", start_in_tray: v === "off" ? s.start_in_tray : v === "tray" }) },
  { id: "close", key: "Close button", sub: "What closing the window does. From the tray, right-click the icon to quit.",
    options: [["quit", "Quit"], ["tray", "Hide to tray"]],
    get: (s) => (s.close_to_tray ? "tray" : "quit"),
    set: (s, v) => ({ ...s, close_to_tray: v === "tray" }) },
  { id: "theme", key: "Theme", sub: "System follows your Windows light or dark mode",
    options: [["system", "System"], ["dark", "Dark"], ["light", "Light"]],
    get: (s) => s.theme,
    set: (s, v) => ({ ...s, theme: v }) },
  { id: "step", key: "DPI step", sub: "How far the DPI slider and arrow keys move. Typed values can be anything.",
    options: [[1, "1"], [10, "10"], [50, "50"], [100, "100"]],
    get: (s) => s.dpi_step,
    set: (s, v) => ({ ...s, dpi_step: Number(v) }) },
];

function renderSettings() {
  panel.innerHTML = `
    <div class="hd">
      <h1>Settings</h1>
      <p>${settings.version ? `opsrzr ${esc(settings.version)}` : "opsrzr"}</p>
    </div>
    <div class="spec">${SETTING_ROWS.map((r) => {
      const cur = r.get(settings);
      return `<div class="row set" id="row-${r.id}">
        <div class="k lbl" id="${r.id}-l">${r.key}<small>${r.sub}</small></div>
        <div><div class="seg" role="radiogroup" aria-labelledby="${r.id}-l">
          ${r.options.map(([v, t]) => `<button type="button" role="radio" data-set="${r.id}" data-v="${v}" aria-checked="${String(v) === String(cur)}">${t}</button>`).join("")}
        </div></div>
        ${stamp(`set-${r.id}`)}
      </div>`;
    }).join("")}</div>`;
  panel.querySelectorAll("[data-set]").forEach((b) => b.addEventListener("click", () => {
    const row = SETTING_ROWS.find((r) => r.id === b.dataset.set);
    if (String(row.get(settings)) === b.dataset.v) return;
    const next = row.set(settings, b.dataset.v);
    write(`set-${row.id}`, "set_settings", { settings: next }, (saved) => applySettings(saved ?? next));
  }));
}

function applySettings(next) {
  settings = next;
  window.setTheme?.(settings.theme);
}

const stampTimers = {};
function show(id, kind, text) {
  const el = $(`#stamp-${id}`);
  if (!el) return;
  clearTimeout(stampTimers[id]);
  el.className = `stamp ${kind} on`;
  el.innerHTML = kind === "saved" ? `${tick}${id.startsWith("set-") ? "Saved" : "Saved to device"}` : esc(text);
  const row = el.closest(".row");
  if (kind === "saved") {
    row.classList.add("flash");
    stampTimers[id] = setTimeout(() => { el.classList.remove("on"); row.classList.remove("flash"); }, 1600);
  }
}

async function write(id, cmd, args, onOk) {
  const row = $(`#stamp-${id}`)?.closest(".row");
  row?.querySelectorAll("button").forEach((b) => (b.disabled = true));
  show(id, "busy", "Writing…");
  try {
    onOk(await backend.call(cmd, args));
    renderList();
    renderPanel();
    show(id, "saved");
  } catch (err) {
    const msg = String(err);
    const text = id.startsWith("set-") ? `Couldn't save: ${msg}`
      : msg.includes("disconnected") ? "Device disconnected"
      : msg.includes("busy") ? "Device busy, try again"
      : msg.includes("not supported") || msg.includes("NotSupported") ? "Not supported by this device"
      : `Couldn't write: ${msg}`;
    row?.querySelectorAll("button").forEach((b) => (b.disabled = false));
    show(id, "failed", text);
    if (msg.includes("disconnected")) refresh(true);
  }
}

function skeleton() {
  list.innerHTML = '<div class="skel"><i></i><i></i><i></i></div>'.repeat(2);
}

async function refresh(rescan = false) {
  const btn = $("#rescan");
  btn.setAttribute("aria-busy", "true");
  btn.disabled = true;
  try {
    apply(await backend.call(rescan ? "rescan" : "list_devices"));
  } finally {
    btn.removeAttribute("aria-busy");
    btn.disabled = false;
  }
}

function apply(next) {
  devices = next;
  if (!devices.some((d) => d.key === selectedKey)) {
    selectedKey = (devices.find((d) => d.kind === "mouse") ?? devices[0])?.key ?? null;
  }
  renderList();
  if (view === "device") renderPanel();
}

document.addEventListener("click", (e) => {
  if (e.target.closest("#rescan, [data-act='rescan']")) refresh(true);
  if (e.target.closest("#settings-btn")) setView(view === "settings" ? "device" : "settings");
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && view === "settings") setView("device");
});
backend.onChange(apply);
skeleton();
backend.call("get_settings").then(applySettings, () => {}).finally(() => refresh(false));
