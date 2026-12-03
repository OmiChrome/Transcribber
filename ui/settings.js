"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const appWindow = window.__TAURI__.window.getCurrentWindow();
const byId = (id) => document.getElementById(id);

// Labels as printed on a German keyboard; codes follow KeyboardEvent.code.
const KEY_LABELS = {
  Ctrl: "Strg", Shift: "Umschalt", Alt: "Alt", Super: "Win", Space: "Leertaste", Enter: "Enter",
  Tab: "Tab", Backspace: "Rücktaste", Insert: "Einfg", Delete: "Entf", Home: "Pos1", End: "Ende",
  PageUp: "Bild auf", PageDown: "Bild ab", ArrowUp: "Pfeil hoch", ArrowDown: "Pfeil runter",
  ArrowLeft: "Pfeil links", ArrowRight: "Pfeil rechts", Backquote: "^", Minus: "ß", Equal: "´",
  BracketLeft: "Ü", BracketRight: "+", Semicolon: "Ö", Quote: "Ä", Backslash: "#", Comma: ",",
  Period: ".", Slash: "-", Pause: "Pause", ScrollLock: "Rollen", CapsLock: "Feststell",
  NumLock: "Num",
};
const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta", "AltGraph", "OS"]);

let settings = null;
let capturing = false;
// True while the hotkey is being released, saved or registered again; the button waits for it.
let busy = false;
let saveTimer = 0;

function keyLabel(part) {
  return KEY_LABELS[part] ?? part.replace(/^Key/, "").replace(/^Digit/, "").replace(/^Numpad/, "Num ");
}

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  node.textContent = text;
  return node;
}

function renderKeys(parts, waiting = false) {
  const nodes = [];
  parts.forEach((part, index) => {
    if (index > 0) nodes.push(element("span", "plus", "+"));
    nodes.push(element("kbd", "", keyLabel(part)));
  });
  if (waiting) nodes.push(element("span", "waiting", parts.length ? "+ …" : "Drücke die neue Kombination"));
  const box = byId("hotkey-keys");
  box.replaceChildren(...nodes);
  box.classList.toggle("capturing", waiting);
}

function setHotkeyMessage(text, kind = "") {
  const message = byId("hotkey-message");
  // Errors interrupt the screen reader, everything else waits its turn.
  message.setAttribute("role", kind === "error" ? "alert" : "status");
  message.textContent = text;
  message.dataset.kind = kind;
}

function setStatus(text, kind = "") {
  const status = byId("status");
  status.textContent = text;
  status.dataset.kind = kind;
}

function modifiersOf(event) {
  const parts = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Super");
  return parts;
}

function microphoneHint(names) {
  if (names.length === 0) {
    return ["Kein Mikrofon gefunden. Schließ eins an; die Liste lädt neu, sobald du zu diesem Fenster zurückkehrst.", "error"];
  }
  if (settings.microphone && !names.includes(settings.microphone)) {
    return ["Das gewählte Mikrofon ist nicht verbunden. Bis es zurück ist, schlägt die Aufnahme fehl.", "error"];
  }
  if (!settings.microphone) return ["Folgt dem Standardgerät aus den Windows-Einstellungen.", ""];
  return ["Bleibt fest eingestellt, auch wenn Windows das Standardgerät wechselt.", ""];
}

let microphoneNames = [];

function renderMicrophones(failure = "") {
  const select = byId("microphone");
  const options = [new Option("Windows-Standard", "")];
  for (const name of microphoneNames) options.push(new Option(name, name));
  if (settings.microphone && !microphoneNames.includes(settings.microphone)) {
    options.push(new Option(settings.microphone + " (nicht verbunden)", settings.microphone));
  }
  select.replaceChildren(...options);
  select.value = settings.microphone ?? "";
  select.disabled = false;
  const [text, kind] = failure
    ? ["Mikrofone konnten nicht gelesen werden (" + failure + "). Wechsle kurz in ein anderes Fenster und zurück, dann versucht es die App erneut.", "error"]
    : microphoneHint(microphoneNames);
  const hint = byId("microphone-hint");
  hint.textContent = text;
  hint.dataset.kind = kind;
}

function render() {
  for (const radio of document.querySelectorAll('input[name="provider"]')) {
    radio.checked = radio.value === settings.provider;
  }
  byId("language").value = settings.language;
  byId("liveTyping").checked = settings.liveTyping;
  byId("pressEnter").checked = settings.pressEnter;
  byId("autostart").checked = settings.autostart;
  if (!capturing) renderKeys(settings.hotkey.split("+"));
}

function renderAuth(id, status) {
  const target = byId(id);
  target.textContent = status.detail;
  target.dataset.state = status.ok ? "ok" : "error";
}

async function persist() {
  saveTimer = 0;
  try {
    await invoke("save_settings", { settings });
    setStatus("Gespeichert");
  } catch (error) {
    setStatus(String(error), "error");
    settings = await invoke("get_settings");
    render();
  }
}

function update(changes) {
  settings = { ...settings, ...changes };
  render();
  clearTimeout(saveTimer);
  saveTimer = setTimeout(persist, 120);
}

async function refreshEnvironment() {
  const [names, auth] = await Promise.allSettled([invoke("list_microphones"), invoke("auth_status")]);
  if (names.status === "fulfilled") {
    microphoneNames = names.value;
    renderMicrophones();
  } else {
    renderMicrophones(String(names.reason));
  }
  if (auth.status === "fulfilled") {
    renderAuth("auth-claude", auth.value.claude);
    renderAuth("auth-codex", auth.value.codex);
  } else {
    const detail = "Anmeldung nicht prüfbar (" + String(auth.reason) + "). Fenster schließen und neu öffnen.";
    renderAuth("auth-claude", { ok: false, detail });
    renderAuth("auth-codex", { ok: false, detail });
  }
}

/* Hotkey recording. The current global hotkey is released meanwhile, so it can be recorded too. */

function setChangeButton(active) {
  const button = byId("hotkey-change");
  button.textContent = active ? "Abbrechen" : "Ändern";
  button.classList.toggle("capturing", active);
}

async function startCapture() {
  busy = true;
  try {
    // A pending save would register the current hotkey again in the middle of recording.
    if (saveTimer) {
      clearTimeout(saveTimer);
      await persist();
    }
    await invoke("set_hotkey_capture", { capturing: true });
  } catch (error) {
    setHotkeyMessage(String(error), "error");
    return;
  } finally {
    busy = false;
  }
  capturing = true;
  setChangeButton(true);
  renderKeys([], true);
  setHotkeyMessage("Drücke eine Taste oder Kombination. Esc bricht ab.");
  // The window may have lost the focus while the hotkey was being released.
  if (!document.hasFocus()) endCapture("Abgebrochen, weil das Fenster den Fokus verloren hat.");
}

async function endCapture(message = "", kind = "") {
  capturing = false;
  busy = true;
  setChangeButton(false);
  render();
  setHotkeyMessage(message, kind);
  try {
    await invoke("set_hotkey_capture", { capturing: false });
  } catch (error) {
    setHotkeyMessage(String(error), "error");
  } finally {
    busy = false;
  }
}

async function applyHotkey(hotkey, typesCharacter) {
  capturing = false;
  // No new recording can start until this one is saved and the hotkey is registered again.
  busy = true;
  const previous = settings.hotkey;
  settings = { ...settings, hotkey };
  const label = hotkey.split("+").map(keyLabel).join(" + ");
  let message = "Gespeichert: " + label;
  // A global hotkey is taken away from every other app, including what the key normally types.
  if (typesCharacter) message += ". Diese Taste startet jetzt überall das Diktat und tippt selbst nichts mehr.";
  let kind = "";
  try {
    await invoke("save_settings", { settings });
  } catch (error) {
    settings = { ...settings, hotkey: previous };
    message = String(error);
    kind = "error";
  }
  await endCapture(message, kind);
}

window.addEventListener("keydown", (event) => {
  if (!capturing) return;
  const plain = !event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey;
  const noCommand = !event.ctrlKey && !event.altKey && !event.metaKey;
  // Keyboard users keep Tab and Shift+Tab for moving on, and Enter or Space for the focused
  // "Abbrechen" button.
  const onButton = event.target instanceof Element && event.target.closest("#hotkey-change");
  if (noCommand && event.key === "Tab") return;
  if (plain && onButton && (event.key === "Enter" || event.key === " ")) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.key === "Escape" && plain) {
    endCapture("Abgebrochen, das bisherige Tastenkürzel gilt weiter.");
    return;
  }
  const modifiers = modifiersOf(event);
  if (MODIFIER_KEYS.has(event.key)) {
    renderKeys(modifiers, true);
    return;
  }
  // Single keys are allowed too (owner decision 2026-12-03), e.g. Pause, F9 or Rollen.
  // Ctrl+Alt is AltGr on German keyboards, so those combinations type characters as well.
  const altGr = event.ctrlKey && event.altKey && !event.metaKey;
  const unmodified = !event.ctrlKey && !event.altKey && !event.metaKey;
  const typesCharacter = (unmodified || altGr)
    && (event.key.length === 1 || ["Dead", "Enter", "Backspace"].includes(event.key));
  applyHotkey([...modifiers, event.code].join("+"), typesCharacter);
}, true);

window.addEventListener("keyup", (event) => {
  if (capturing && MODIFIER_KEYS.has(event.key)) {
    event.preventDefault();
    renderKeys(modifiersOf(event), true);
  }
}, true);

// Clicking any other control ends the recording first, so its save cannot race with it.
window.addEventListener("pointerdown", (event) => {
  if (capturing && !event.target.closest("#hotkey-change")) {
    endCapture("Abgebrochen, das bisherige Tastenkürzel gilt weiter.");
  }
}, true);

window.addEventListener("blur", () => {
  if (capturing) endCapture("Abgebrochen, weil das Fenster den Fokus verloren hat.");
});

byId("hotkey-change").addEventListener("click", () => {
  if (busy) return;
  if (capturing) endCapture("Abgebrochen, das bisherige Tastenkürzel gilt weiter.");
  else startCapture();
});

for (const radio of document.querySelectorAll('input[name="provider"]')) {
  radio.addEventListener("change", () => update({ provider: radio.value }));
}
byId("microphone").addEventListener("change", (event) => {
  update({ microphone: event.target.value || null });
  renderMicrophones();
});
byId("language").addEventListener("change", (event) => update({ language: event.target.value }));
byId("liveTyping").addEventListener("change", (event) => update({ liveTyping: event.target.checked }));
byId("pressEnter").addEventListener("change", (event) => update({ pressEnter: event.target.checked }));
byId("autostart").addEventListener("change", (event) => update({ autostart: event.target.checked }));

byId("btn-min").addEventListener("click", () => appWindow.minimize());
byId("btn-close").addEventListener("click", () => appWindow.close());
byId("btn-quit").addEventListener("click", () => invoke("quit_app"));

window.addEventListener("focus", () => {
  if (settings) refreshEnvironment().catch((error) => setStatus(String(error), "error"));
});

listen("settings://notice", ({ payload }) => setStatus(payload, "error"));

(async () => {
  settings = await invoke("get_settings");
  render();
  const notice = await invoke("take_notice");
  if (notice) setStatus(notice, "error");
  if (!(await invoke("hotkey_status"))) {
    setHotkeyMessage("Dieses Tastenkürzel ist belegt oder ungültig. Wähle mit „Ändern“ ein anderes.", "error");
  }
  await refreshEnvironment();
})().catch((error) => setStatus(String(error), "error"));
