"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const appWindow = window.__TAURI__.window.getCurrentWindow();
const { t } = i18n;
const byId = (id) => document.getElementById(id);

// Named keys, in the words of the app language; codes follow KeyboardEvent.code.
const KEY_NAMES = {
  Ctrl: "key.ctrl", Shift: "key.shift", Alt: "key.alt", Super: "key.win", Space: "key.space",
  Enter: "key.enter", Tab: "key.tab", Backspace: "key.backspace", Insert: "key.insert",
  Delete: "key.delete", Home: "key.home", End: "key.end", PageUp: "key.pageUp",
  PageDown: "key.pageDown", ArrowUp: "key.arrowUp", ArrowDown: "key.arrowDown",
  ArrowLeft: "key.arrowLeft", ArrowRight: "key.arrowRight", Pause: "key.pause",
  ScrollLock: "key.scrollLock", CapsLock: "key.capsLock", NumLock: "key.numLock",
};
// Characters printed on the keycaps of a German keyboard, for when the browser cannot report the
// active layout (navigator.keyboard): the same in every app language.
const KEY_GLYPHS = {
  Backquote: "^", Minus: "ß", Equal: "´", BracketLeft: "Ü", BracketRight: "+", Semicolon: "Ö",
  Quote: "Ä", Backslash: "#", Comma: ",", Period: ".", Slash: "-",
};
// Numpad keys show the symbol printed on them; the decimal key differs by language (table).
const NUMPAD_SYMBOLS = { Add: "+", Subtract: "-", Multiply: "*", Divide: "/", Equal: "=" };
const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta", "AltGraph", "OS"]);
const ROUTES = ["claude", "codex"];
// The dictation-language hint depends on the route: only Claude Code uses the setting.
const LANGUAGE_HINTS = { claude: "dictationLanguage.hint", codex: "dictationLanguage.hintCodex" };
// How live typing goes (settings field liveMode): word by word with the sentence fixed afterwards,
// or each sentence once it is done. Only Claude Code types live, and only with live typing on.
const LIVE_MODES = ["words", "sentences"];
// "Keep recordings": how many of the newest dictations stay, 0 is Off. The Rust side stores only
// these and loads anything else as the default (settings.rs KEEP_RECORDINGS).
const KEEP_RECORDINGS = [0, 1, 5, 10, 20];
const DEFAULT_KEEP_RECORDINGS = 5;
const LIVE_MODE_HINTS = {
  words: "typing.liveModeHint.words", sentences: "typing.liveModeHint.sentences",
  off: "typing.liveModeOff", codex: "typing.liveModeCodex",
};
const ROUTE_TEXT = {
  claude: { name: "route.claude.name", kind: "route.claude.kind" },
  codex: { name: "route.codex.name", kind: "route.codex.kind" },
};
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
// How long the route text takes to blur out before the new text sharpens in (--swap-out), and
// the old keycaps to press away when a recording starts.
const SWAP_OUT_MS = 140;

// The two shortcuts: the first one, and the optional second one that records from its own
// microphone. Both use the same capture control; field is the settings field of each.
const SLOTS = {
  first: { field: "hotkey", keys: "hotkey-keys", change: "hotkey-change", message: "hotkey-message" },
  second: { field: "secondHotkey", keys: "second-keys", change: "second-change", message: "second-message" },
};
const SLOT_NAMES = Object.keys(SLOTS);
// Each microphone select: the settings field, the select and its hint.
const MICROPHONES = [
  { field: "microphone", select: "microphone", hint: "microphone-hint" },
  { field: "secondMicrophone", select: "second-microphone", hint: "second-microphone-hint" },
];

let settings = null;
// The slot whose shortcut is being recorded, or null.
let capturing = null;
// Shown messages, kept as {key, params} so they follow a language change; a plain string is a
// message from the Rust side, already in the language it was made in.
const hotkeyMessages = { first: { text: "", kind: "" }, second: { text: "", kind: "" } };
let statusMessage = { text: "", kind: "" };
let microphoneFailure = false;
let authFailure = false;
// Sign-in state per route as last reported ({ok, detail}); null while it is being checked.
const authState = { claude: null, codex: null };
// The route whose text is on screen, and the timer of a route text change under way.
let shownRoute = null;
let swapTimer = 0;
// The timer that shows the empty key slot once the old keycaps have pressed away.
let slotTimer = 0;
// True while the hotkey is being released, saved or registered again; the button waits for it.
let busy = false;
// Saving: a change waits SAVE_DELAY for more changes, saves run one after another, and while a
// hotkey is being recorded (the current one is released) changes wait until the recording ends.
const SAVE_DELAY = 120;
let saveTimer = 0;
let dirty = false;
let saving = Promise.resolve();
// What each key of the active keyboard layout prints (code -> character), when the browser can
// tell (navigator.keyboard); otherwise the German glyphs above.
let layoutMap = null;

async function loadLayout() {
  try {
    layoutMap = (await navigator.keyboard?.getLayoutMap?.()) ?? null;
  } catch (error) {
    console.error("keyboard layout not read:", error);
    layoutMap = null;
  }
}

/** A capital letter on the keycap, unless it has none of one character (ß). */
function capital(character) {
  const upper = character.toUpperCase();
  return upper.length === 1 ? upper : character;
}

function keyLabel(part) {
  if (KEY_NAMES[part]) return t(KEY_NAMES[part]);
  if (part.startsWith("Numpad")) {
    const key = part.slice("Numpad".length);
    if (key === "Decimal") return t("key.numpadDecimal");
    if (key === "Enter") return t("key.numpad", { key: t("key.enter") });
    return t("key.numpad", { key: NUMPAD_SYMBOLS[key] ?? key });
  }
  const printed = layoutMap?.get(part);
  if (printed) return capital(printed);
  if (KEY_GLYPHS[part]) return KEY_GLYPHS[part];
  return part.replace(/^Key/, "").replace(/^Digit/, "");
}

function messageText(message) {
  return typeof message === "string" ? message : t(message.key, message.params);
}

/** What to show for a failed command: a message the Rust side made from the tables as it is,
    anything else (a framework error) as the table text `fallbackKey`. */
function errorMessage(error, fallbackKey) {
  if (typeof error === "string" && i18n.isMessage(error)) return error;
  console.error(error);
  return { key: fallbackKey };
}

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  node.textContent = text;
  return node;
}

/** The keys of a slot's saved shortcut; none for a second key that is not set. */
function shortcutParts(slot) {
  const value = settings[SLOTS[slot].field];
  return value ? value.split("+") : [];
}

function renderKeys(slot, parts, waiting = false) {
  const nodes = [];
  parts.forEach((part, index) => {
    const key = element("kbd", "", keyLabel(part));
    if (index === 0) {
      nodes.push(key);
      return;
    }
    // A plus sign wraps to the next line together with its key, never alone.
    const step = element("span", "step", "");
    step.append(element("span", "plus", "+"), key);
    nodes.push(step);
  });
  if (waiting) nodes.push(element("span", "waiting", parts.length ? "+ …" : t("hotkey.prompt")));
  else if (!parts.length) nodes.push(element("span", "unset", t("secondKey.unset")));
  const box = byId(SLOTS[slot].keys);
  box.replaceChildren(...nodes);
  box.classList.remove("leaving");
  box.classList.toggle("capturing", waiting);
  fitKeys(slot);
}

// Keycap sizes from large to small; the shortcut stays on one line with the Change button.
const KEY_SIZES = ["large", "medium", "small"];

/** Picks the largest keycaps that fit on one line; wraps (plus signs stay with their key) only if
    even the smallest do not fit. */
function fitKeys(slot) {
  const box = byId(SLOTS[slot].keys);
  box.classList.remove("wrap");
  for (const size of KEY_SIZES) {
    box.dataset.size = size;
    if (box.scrollWidth <= box.clientWidth + 0.5) return;
  }
  box.classList.add("wrap");
}

/** message: {key, params} from the tables, a string from the Rust side, or "" for none. */
function setHotkeyMessage(slot, message, kind = "") {
  hotkeyMessages[slot] = { text: message, kind };
  const node = byId(SLOTS[slot].message);
  // Errors interrupt the screen reader, everything else waits its turn.
  node.setAttribute("role", kind === "error" ? "alert" : "status");
  node.textContent = message ? messageText(message) : "";
  node.dataset.kind = kind;
}

function setStatus(message, kind = "") {
  statusMessage = { text: message, kind };
  const node = byId("status");
  node.textContent = message ? messageText(message) : "";
  // The footer shows at most three lines; the whole text stays readable on hover.
  node.title = node.textContent;
  node.dataset.kind = kind;
}

/** The message of each key after the Rust side said whether it is registered
    ({hotkeyOk, secondHotkeyOk}; a second key that is not set counts as registered). */
function showHotkeyState(report) {
  const registered = { first: report.hotkeyOk, second: report.secondHotkeyOk };
  for (const slot of SLOT_NAMES) {
    if (!registered[slot]) setHotkeyMessage(slot, { key: "hotkey.unavailable" }, "error");
    else if (hotkeyMessages[slot].text?.key === "hotkey.unavailable") setHotkeyMessage(slot, "");
  }
}

function modifiersOf(event) {
  const parts = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Super");
  return parts;
}

/** Only a problem gets a hint; a working microphone needs no words. */
function microphoneHint(names, chosen) {
  if (microphoneFailure) return t("mic.listFailed");
  if (names.length === 0) return t("mic.noneConnected");
  if (chosen && !names.includes(chosen)) return t("mic.selectedMissing");
  return "";
}

let microphoneNames = null;

/** Both microphone selects, the first key's and the second key's, with the same list and hints. */
function renderMicrophones() {
  for (const { field, select: selectId, hint: hintId } of MICROPHONES) {
    const hint = byId(hintId);
    const select = byId(selectId);
    if (microphoneNames === null) {
      // The disabled select says it is loading, so it never shows as an empty capsule.
      select.replaceChildren(new Option(t("mic.loading"), ""));
      hint.textContent = "";
      hint.dataset.kind = "";
      continue;
    }
    const chosen = settings[field];
    const options = [new Option(t("mic.default"), "")];
    for (const name of microphoneNames) options.push(new Option(name, name));
    if (chosen && !microphoneNames.includes(chosen)) {
      options.push(new Option(t("mic.notConnectedOption", { name: chosen }), chosen));
    }
    select.replaceChildren(...options);
    select.value = chosen ?? "";
    select.disabled = false;
    const text = microphoneHint(microphoneNames, chosen);
    hint.textContent = text;
    hint.dataset.kind = text ? "error" : "";
  }
}

function render() {
  renderRoute();
  byId("language").value = settings.language;
  byId("appLanguage").value = settings.appLanguage;
  byId("liveTyping").checked = settings.liveTyping;
  renderLiveMode();
  byId("pressEnter").checked = settings.pressEnter;
  byId("copyToClipboard").checked = settings.copyToClipboard;
  byId("keepRecordings").value = String(keepRecordings());
  byId("showPill").checked = settings.showPill;
  byId("showTrayIcon").checked = settings.showTrayIcon;
  byId("autostart").checked = settings.autostart;
  for (const slot of SLOT_NAMES) {
    if (capturing !== slot) renderKeys(slot, shortcutParts(slot));
  }
  byId("second-remove").hidden = !settings.secondHotkey;
}

/* The route theme: the whole window's colours (data-route on the root), the segmented switcher
   (radio semantics, one Tab stop on the chosen segment) and the chosen route's text. */
function renderRoute() {
  const route = settings.provider;
  document.documentElement.dataset.route = route;
  byId("segments").dataset.route = route;
  for (const segment of document.querySelectorAll(".segment")) {
    const chosen = segment.dataset.route === route;
    segment.setAttribute("aria-checked", String(chosen));
    segment.tabIndex = chosen ? 0 : -1;
  }
  if (shownRoute !== null && shownRoute !== route) swapRouteText(route);
  else if (!swapTimer) renderRouteText(route);
}

/** The text that depends on the route: its mark, name, mode and sign-in, and the language hint. */
function renderRouteText(route) {
  shownRoute = route;
  const mark = byId("route-mark");
  mark.dataset.route = route;
  mark.firstElementChild.setAttribute("href", "#mark-" + route);
  byId("route-name").textContent = t(ROUTE_TEXT[route].name);
  byId("route-kind").textContent = t(ROUTE_TEXT[route].kind);
  byId("language-hint").textContent = t(LANGUAGE_HINTS[route]);
  renderLiveModeHint();
  const auth = byId("route-auth");
  const status = authState[route];
  // Signed in is one neutral word; only a state that needs action is coloured (spec D2).
  auth.textContent = status ? status.detail : t("auth.checking");
  auth.dataset.state = status ? (status.ok ? "ok" : "error") : "loading";
}

/** The live typing mode: inactive while live typing is off or the route is Codex; its hint says
    why, or what the chosen mode does. During a route change the hint changes with the route text. */
function renderLiveMode() {
  const select = byId("liveMode");
  select.value = liveMode();
  select.disabled = !settings.liveTyping || settings.provider !== "claude";
  if (!swapTimer) renderLiveModeHint();
}

/** The saved mode; anything else reads as the first (the Rust side stores only these two). */
function liveMode() {
  return LIVE_MODES.includes(settings.liveMode) ? settings.liveMode : LIVE_MODES[0];
}

/** The saved number of recordings to keep; anything else reads as the default. */
function keepRecordings() {
  return KEEP_RECORDINGS.includes(settings.keepRecordings) ? settings.keepRecordings : DEFAULT_KEEP_RECORDINGS;
}

function renderLiveModeHint() {
  let state = liveMode();
  if (settings.provider !== "claude") state = "codex";
  else if (!settings.liveTyping) state = "off";
  byId("liveMode-hint").textContent = t(LIVE_MODE_HINTS[state]);
}

/** A route change by the user: the old text blurs out, the new one sharpens in row by row. Without
    motion the text is replaced at once. */
function swapRouteText(route) {
  const nodes = [...document.querySelectorAll(".swap")];
  clearTimeout(swapTimer);
  if (reducedMotion.matches) {
    swapTimer = 0;
    renderRouteText(route);
    return;
  }
  shownRoute = route;
  for (const node of nodes) {
    node.classList.remove("swap-in");
    node.classList.add("swap-out");
  }
  swapTimer = setTimeout(() => {
    swapTimer = 0;
    renderRouteText(settings.provider);
    for (const node of nodes) {
      node.classList.remove("swap-out");
      void node.getBoundingClientRect();
      node.classList.add("swap-in");
    }
  }, SWAP_OUT_MS);
}

function renderAuth(route, status) {
  authState[route] = status;
  if (shownRoute === route && !swapTimer) renderRouteText(route);
}

async function persist() {
  try {
    const report = await invoke("save_settings", { settings });
    setStatus({ key: "status.saved" });
    // An unchanged hotkey that another app holds does not stop the save; it is reported here.
    showHotkeyState(report);
  } catch (error) {
    setStatus(errorMessage(error, "settings.saveFailed"), "error");
    // Back to what is stored, unless newer changes wait to be saved.
    if (!dirty) {
      try {
        settings = await invoke("get_settings");
        render();
      } catch (reload) {
        console.error("settings not reloaded:", reload);
      }
    }
  }
}

function savesHeld() {
  return capturing !== null || busy;
}

function scheduleSave() {
  dirty = true;
  clearTimeout(saveTimer);
  saveTimer = savesHeld() ? 0 : setTimeout(flushSave, SAVE_DELAY);
}

/** Saves a waiting change now; `force` also while a hotkey is recorded (the window closes).
    Resolves when every save so far has finished. */
function flushSave(force = false) {
  clearTimeout(saveTimer);
  saveTimer = 0;
  if (dirty && (force || !savesHeld())) {
    dirty = false;
    saving = saving.then(persist);
  }
  return saving;
}

/** Before the window closes or the app quits: the last change is saved, but a hanging save does
    not keep the window open. */
function flushBeforeLeaving() {
  return Promise.race([flushSave(true), new Promise((resolve) => setTimeout(resolve, 1500))]);
}

function update(changes) {
  if (!settings) return;
  settings = { ...settings, ...changes };
  render();
  scheduleSave();
}

async function refreshEnvironment() {
  const [names, auth] = await Promise.allSettled([invoke("list_microphones"), invoke("auth_status")]);
  microphoneFailure = names.status === "rejected";
  if (microphoneFailure) console.error("list_microphones failed:", names.reason);
  microphoneNames = microphoneFailure ? (microphoneNames ?? []) : names.value;
  renderMicrophones();
  authFailure = auth.status === "rejected";
  if (authFailure) {
    console.error("auth_status failed:", auth.reason);
    renderAuthFailure();
  } else {
    renderAuth("claude", auth.value.claude);
    renderAuth("codex", auth.value.codex);
  }
}

function renderAuthFailure() {
  const detail = t("auth.checkFailed");
  renderAuth("claude", { ok: false, detail });
  renderAuth("codex", { ok: false, detail });
}

/* Hotkey recording, for either slot. Both global hotkeys are released meanwhile, so either can be
   recorded too. */

function setChangeButton(slot, active) {
  const button = byId(SLOTS[slot].change);
  button.textContent = t(active ? "hotkey.cancel" : "hotkey.change");
  button.classList.toggle("capturing", active);
}

async function startCapture(slot) {
  busy = true;
  let released = false;
  try {
    // A waiting change is saved first: once the hotkeys are released, saves wait for the end of
    // the recording, so none can register the current hotkeys again in the middle of it.
    await flushSave(true);
    await invoke("set_hotkey_capture", { capturing: true });
    released = true;
  } catch (error) {
    setHotkeyMessage(slot, errorMessage(error, "hotkey.releaseFailed"), "error");
  } finally {
    busy = false;
  }
  if (!released) {
    flushSave();
    return;
  }
  // Recording starts the moment the hotkeys are released; the animation runs alongside.
  capturing = slot;
  setChangeButton(slot, true);
  showEmptySlot(slot);
  setHotkeyMessage(slot, { key: "hotkey.escToCancel" });
  // Keys are recorded while the Change button has the focus; moving the focus away ends it.
  const button = byId(SLOTS[slot].change);
  if (document.activeElement !== button) button.focus();
  // The window may have lost the focus while the hotkeys were being released.
  if (!document.hasFocus()) endCapture(slot, { key: "hotkey.focusLost" });
}

/** The empty slot that asks for the new shortcut. With motion the current keycaps press away
    first; a key pressed meanwhile is recorded and drawn at once (renderKeys ends the animation),
    and the slot then stays away. */
function showEmptySlot(slot) {
  const box = byId(SLOTS[slot].keys);
  clearTimeout(slotTimer);
  if (reducedMotion.matches) {
    renderKeys(slot, [], true);
    return;
  }
  box.classList.add("leaving");
  slotTimer = setTimeout(() => {
    slotTimer = 0;
    if (capturing === slot && box.classList.contains("leaving")) renderKeys(slot, [], true);
  }, SWAP_OUT_MS + 90);
}

async function endCapture(slot, message = "", kind = "") {
  capturing = null;
  busy = true;
  setChangeButton(slot, false);
  render();
  setHotkeyMessage(slot, message, kind);
  try {
    // Both hotkeys are registered again; the report says which are.
    const report = await invoke("set_hotkey_capture", { capturing: false });
    if (report) showHotkeyState(report);
  } catch (error) {
    setHotkeyMessage(slot, errorMessage(error, "hotkey.unavailable"), "error");
  } finally {
    busy = false;
  }
  // Changes made during the recording are saved now that the hotkeys are registered again.
  flushSave();
}

async function applyHotkey(slot, hotkey, typesCharacter) {
  capturing = null;
  // No new recording can start until this one is saved and the hotkeys are registered again.
  busy = true;
  const field = SLOTS[slot].field;
  const previous = settings[field];
  settings = { ...settings, [field]: hotkey };
  // This save carries every change made during the recording as well.
  const waiting = dirty;
  dirty = false;
  // A global hotkey is taken away from every other app, including what the key normally types.
  let message = typesCharacter ? { key: "hotkey.typesNothing" } : "";
  let kind = "";
  try {
    await invoke("save_settings", { settings });
    setStatus({ key: "status.saved" });
  } catch (error) {
    settings = { ...settings, [field]: previous };
    dirty = waiting;
    message = errorMessage(error, "settings.saveFailed");
    kind = "error";
  }
  await endCapture(slot, message, kind);
}

window.addEventListener("keydown", (event) => {
  if (!capturing) return;
  const slot = capturing;
  const plain = !event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey;
  const noCommand = !event.ctrlKey && !event.altKey && !event.metaKey;
  // Keyboard users keep Tab and Shift+Tab for moving on, and Enter or Space for the focused
  // cancel button.
  const onButton = event.target instanceof Element && event.target.closest("#" + SLOTS[slot].change);
  if (noCommand && event.key === "Tab") return;
  // Keys are recorded only while the Change button has the focus.
  if (!onButton) {
    endCapture(slot, { key: "hotkey.unchanged" });
    return;
  }
  if (plain && onButton && (event.key === "Enter" || event.key === " ")) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.key === "Escape" && plain) {
    endCapture(slot, { key: "hotkey.unchanged" });
    return;
  }
  const modifiers = modifiersOf(event);
  if (MODIFIER_KEYS.has(event.key)) {
    renderKeys(slot, modifiers, true);
    return;
  }
  // Single keys are allowed too (owner decision 2026-12-03), e.g. Pause, F9 or Scroll Lock.
  // Ctrl+Alt is AltGr on German keyboards, so those combinations type characters as well.
  const altGr = event.ctrlKey && event.altKey && !event.metaKey;
  const unmodified = !event.ctrlKey && !event.altKey && !event.metaKey;
  const typesCharacter = (unmodified || altGr)
    && (event.key.length === 1 || ["Dead", "Enter", "Backspace"].includes(event.key));
  applyHotkey(slot, [...modifiers, event.code].join("+"), typesCharacter);
}, true);

window.addEventListener("keyup", (event) => {
  if (capturing && MODIFIER_KEYS.has(event.key)) {
    event.preventDefault();
    renderKeys(capturing, modifiersOf(event), true);
  }
}, true);

// Clicking any other control ends the recording first, so its save cannot race with it.
window.addEventListener("pointerdown", (event) => {
  if (capturing && !event.target.closest("#" + SLOTS[capturing].change)) {
    endCapture(capturing, { key: "hotkey.unchanged" });
  }
}, true);

window.addEventListener("blur", () => {
  if (capturing) endCapture(capturing, { key: "hotkey.focusLost" });
});

for (const slot of SLOT_NAMES) {
  const button = byId(SLOTS[slot].change);
  button.addEventListener("click", () => {
    if (busy) return;
    if (capturing === slot) endCapture(slot, { key: "hotkey.unchanged" });
    else if (!capturing) startCapture(slot);
  });

  // Tab moves the focus on and ends the recording, so Enter on the next control is not recorded.
  // When the whole window loses the focus, "blur" above says so instead.
  button.addEventListener("focusout", (event) => {
    if (capturing !== slot) return;
    if (event.relatedTarget) {
      endCapture(slot, { key: "hotkey.unchanged" });
      return;
    }
    // Focus went nowhere: the window lost it (handled by "blur") or the page itself took it.
    setTimeout(() => {
      if (capturing === slot && document.hasFocus() && document.activeElement !== button) {
        endCapture(slot, { key: "hotkey.unchanged" });
      }
    }, 0);
  });
}

// Removing the second key saves it as not set; only the first key stays registered. The focus
// moves to its Change button, because the Remove button disappears.
byId("second-remove").addEventListener("click", () => {
  if (!settings?.secondHotkey || capturing) return;
  setHotkeyMessage("second", "");
  update({ secondHotkey: "" });
  byId("second-change").focus();
});

/* Route switcher: a radio group of two segments. Click, Space or Enter choose a segment; the arrow
   keys (and Home, End) move to the other one and choose it, as in a native radio group. */
function chooseRoute(route) {
  if (settings && route !== settings.provider) update({ provider: route });
}

for (const segment of document.querySelectorAll(".segment")) {
  segment.addEventListener("click", () => chooseRoute(segment.dataset.route));
}
byId("segments").addEventListener("keydown", (event) => {
  const segment = event.target.closest(".segment");
  if (!segment || event.ctrlKey || event.altKey || event.metaKey) return;
  const index = ROUTES.indexOf(segment.dataset.route);
  const moves = {
    ArrowLeft: index - 1, ArrowUp: index - 1, ArrowRight: index + 1, ArrowDown: index + 1,
    Home: 0, End: ROUTES.length - 1,
  };
  if (!(event.key in moves)) return;
  event.preventDefault();
  const route = ROUTES[(moves[event.key] + ROUTES.length) % ROUTES.length];
  chooseRoute(route);
  document.querySelector('.segment[data-route="' + route + '"]').focus();
});
for (const { field, select } of MICROPHONES) {
  byId(select).addEventListener("change", (event) => {
    update({ [field]: event.target.value || null });
    renderMicrophones();
  });
}
byId("language").addEventListener("change", (event) => update({ language: event.target.value }));
byId("appLanguage").addEventListener("change", (event) => update({ appLanguage: event.target.value }));
byId("liveTyping").addEventListener("change", (event) => update({ liveTyping: event.target.checked }));
byId("liveMode").addEventListener("change", (event) => update({ liveMode: event.target.value }));
byId("pressEnter").addEventListener("change", (event) => update({ pressEnter: event.target.checked }));
byId("copyToClipboard").addEventListener("change", (event) => update({ copyToClipboard: event.target.checked }));
byId("keepRecordings").addEventListener("change", (event) => update({ keepRecordings: Number(event.target.value) }));
// The folder of the kept dictations opens in Explorer, also while keeping is off (older ones). The
// Rust side creates it if needed; a failure says what to do in the status line, and a later success
// clears that message.
let folderMessage = null;
byId("recordings-open").addEventListener("click", async () => {
  try {
    await invoke("open_recordings_folder");
    if (folderMessage !== null && statusMessage.text === folderMessage) setStatus("");
    folderMessage = null;
  } catch (error) {
    folderMessage = errorMessage(error, "error.unexpected");
    setStatus(folderMessage, "error");
  }
});
byId("showPill").addEventListener("change", (event) => update({ showPill: event.target.checked }));
byId("showTrayIcon").addEventListener("change", (event) => update({ showTrayIcon: event.target.checked }));
byId("autostart").addEventListener("change", (event) => update({ autostart: event.target.checked }));

/* The content scrolls between the title bar and the dock and fades out at an edge only where more
   lies beyond it: the fade grows with the distance scrolled, up to --edge-fade, so the first and
   the last section are not dimmed at rest. The dock can wrap a long status, so its height is
   measured for the space the content leaves it. */
const content = document.querySelector("main");
const footer = document.querySelector("footer");
let edgeFade = 0;

function updateEdges() {
  if (!edgeFade) edgeFade = parseFloat(getComputedStyle(content).getPropertyValue("--edge-fade")) || 20;
  const fade = (distance) => (distance < 1 ? 0 : Math.min(distance, edgeFade)).toFixed(1) + "px";
  const below = content.scrollHeight - content.clientHeight - content.scrollTop;
  content.style.setProperty("--fade-top", fade(content.scrollTop));
  content.style.setProperty("--fade-bottom", fade(below));
}

new ResizeObserver(() => {
  document.documentElement.style.setProperty("--dock-height", footer.offsetHeight + "px");
  updateEdges();
}).observe(footer);
const contentSize = new ResizeObserver(updateEdges);
contentSize.observe(content);
for (const section of content.children) contentSize.observe(section);
content.addEventListener("scroll", updateEdges, { passive: true });

for (const slot of SLOT_NAMES) new ResizeObserver(() => fitKeys(slot)).observe(byId(SLOTS[slot].keys));

byId("btn-min").addEventListener("click", () => appWindow.minimize());
// The Close button, Alt+F4 and closing from the taskbar all arrive here; a change made just
// before is saved first.
appWindow.onCloseRequested(() => flushBeforeLeaving());
byId("btn-close").addEventListener("click", () => appWindow.close());

/* The risk notice (spec 2026-12-13c, D4 to D6). Until it is accepted it lies over the card, and no
   dictation starts. The card (main and the dock) is inert meanwhile, so neither mouse, Tab nor a
   screen reader reaches a setting; Tab and Shift+Tab stay on the notice's two buttons, and Escape
   or a click beside the panel does nothing. The title bar stays usable: closing the window hides
   it as always, and the notice comes back the next time it opens. */
const riskNotice = byId("risk-notice");
const riskPanel = riskNotice.querySelector(".notice");
let riskNoticeOpen = false;

function openRiskNotice() {
  riskNoticeOpen = true;
  document.body.classList.add("notice-open");
  content.inert = true;
  footer.inert = true;
  riskNotice.hidden = false;
  riskPanel.focus();
}

function closeRiskNotice() {
  riskNoticeOpen = false;
  riskNotice.hidden = true;
  content.inert = false;
  footer.inert = false;
  document.body.classList.remove("notice-open");
  byId("hotkey-change").focus();
}

window.addEventListener("keydown", (event) => {
  if (!riskNoticeOpen) return;
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    return;
  }
  if (event.key !== "Tab") return;
  event.preventDefault();
  const buttons = [...riskPanel.querySelectorAll("button")];
  const index = buttons.indexOf(document.activeElement);
  const step = event.shiftKey ? -1 : 1;
  const next = index === -1 ? (event.shiftKey ? buttons.length - 1 : 0) : (index + step + buttons.length) % buttons.length;
  buttons[next].focus();
}, true);

// A click on the dimmed card or on the text keeps the focus where it is.
riskNotice.addEventListener("mousedown", (event) => {
  if (!event.target.closest("button")) event.preventDefault();
});

byId("risk-notice-accept").addEventListener("click", async (event) => {
  const button = event.currentTarget;
  const message = byId("risk-notice-message");
  if (button.disabled) return;
  button.disabled = true;
  try {
    await invoke("accept_risk_notice");
    message.textContent = "";
    message.dataset.kind = "";
    closeRiskNotice();
  } catch (error) {
    // The acceptance was not stored: the notice stays, with the reason.
    message.textContent = messageText(errorMessage(error, "settings.saveFailed"));
    message.dataset.kind = "error";
  } finally {
    button.disabled = false;
  }
});

// Quits the app as the tray menu's Quit does.
byId("risk-notice-quit").addEventListener("click", () => {
  invoke("decline_risk_notice").catch((error) => console.error("quit not done:", error));
});

window.addEventListener("focus", async () => {
  if (!settings) return;
  // The keyboard layout may have been switched while the window was in the background.
  await loadLayout();
  if (!capturing) render();
  refreshEnvironment().catch((error) => setStatus(errorMessage(error, "error.unexpected"), "error"));
});

/** A message from the Rust side (e.g. "already running"): it is stored there and taken once, on
    start and whenever the event says one is waiting. */
async function takeNotice() {
  const notice = await invoke("take_notice");
  if (notice) setStatus(notice, "error");
}

async function checkHotkey() {
  showHotkeyState(await invoke("hotkey_status"));
}

/* A language change redraws every text. Texts from the Rust side (sign-in states, errors) are
   asked for again, because they were made in the previous language. */
i18n.onChange(() => {
  if (!settings) return;
  for (const slot of SLOT_NAMES) setChangeButton(slot, capturing === slot);
  render();
  if (capturing) renderKeys(capturing, [], true);
  renderMicrophones();
  renderRouteText(settings.provider);
  if (authFailure) renderAuthFailure();
  setStatus(statusMessage.text, statusMessage.kind);
  let recheck = false;
  for (const slot of SLOT_NAMES) {
    const { text, kind } = hotkeyMessages[slot];
    if (typeof text === "string" && text) {
      setHotkeyMessage(slot, "");
      recheck = true;
    } else {
      setHotkeyMessage(slot, text, kind);
    }
  }
  if (recheck) checkHotkey().catch((error) => setStatus(errorMessage(error, "error.unexpected"), "error"));
  refreshEnvironment().catch((error) => setStatus(errorMessage(error, "error.unexpected"), "error"));
});

/* Start: the form stays inert (main has the inert attribute) until the settings are loaded, so
   no control can change a setting that is not there yet. If the state of the risk notice cannot
   be read, the notice is shown (fail closed). */
let riskNoticePending = true;
(async () => {
  try {
    await i18n.start();
    await listen("settings://notice", () => {
      takeNotice().catch((error) => console.error("notice not taken:", error));
    });
    await loadLayout();
    settings = await invoke("get_settings");
  } catch (error) {
    console.error("settings not loaded:", error);
    if (i18n.has("settings.loadFailed")) setStatus({ key: "settings.loadFailed" }, "error");
    return;
  }
  // Fails closed: if the state of the risk notice cannot be read, the notice is shown.
  try {
    riskNoticePending = await invoke("risk_notice_pending");
  } catch (error) {
    console.error("risk notice state not read:", error);
    riskNoticePending = true;
  }
  for (const slot of SLOT_NAMES) setChangeButton(slot, false);
  render();
  renderMicrophones();
  // The first state is styled while the form is inert (no transitions), so nothing slides into
  // place when the window opens; then the sections enter one after another and route changes
  // start to cross-fade.
  void content.offsetHeight;
  content.inert = false;
  byId("segments").inert = false;
  if (riskNoticePending) openRiskNotice();
  document.documentElement.classList.add("themed");
  document.body.classList.add("entering");
  try {
    await takeNotice();
    await checkHotkey();
    await refreshEnvironment();
  } catch (error) {
    setStatus(errorMessage(error, "error.unexpected"), "error");
  }
})();
