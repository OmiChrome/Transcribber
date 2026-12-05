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
const ROUTE_TEXT = {
  claude: { name: "route.claude.name", kind: "route.claude.kind" },
  codex: { name: "route.codex.name", kind: "route.codex.kind" },
};
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
// How long the route text takes to blur out before the new text sharpens in (--swap-out), and
// the old keycaps to press away when a recording starts.
const SWAP_OUT_MS = 140;

let settings = null;
let capturing = false;
// Shown messages, kept as {key, params} so they follow a language change; a plain string is a
// message from the Rust side, already in the language it was made in.
let hotkeyMessage = { text: "", kind: "" };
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

function renderKeys(parts, waiting = false) {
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
  const box = byId("hotkey-keys");
  box.replaceChildren(...nodes);
  box.classList.remove("leaving");
  box.classList.toggle("capturing", waiting);
  fitKeys();
}

// Keycap sizes from large to small; the shortcut stays on one line with the Change button.
const KEY_SIZES = ["large", "medium", "small"];

/** Picks the largest keycaps that fit on one line; wraps (plus signs stay with their key) only if
    even the smallest do not fit. */
function fitKeys() {
  const box = byId("hotkey-keys");
  box.classList.remove("wrap");
  for (const size of KEY_SIZES) {
    box.dataset.size = size;
    if (box.scrollWidth <= box.clientWidth + 0.5) return;
  }
  box.classList.add("wrap");
}

/** message: {key, params} from the tables, a string from the Rust side, or "" for none. */
function setHotkeyMessage(message, kind = "") {
  hotkeyMessage = { text: message, kind };
  const node = byId("hotkey-message");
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

/** The hotkey message after the Rust side said whether the hotkey is registered. */
function showHotkeyState(registered) {
  if (!registered) setHotkeyMessage({ key: "hotkey.unavailable" }, "error");
  else if (hotkeyMessage.text?.key === "hotkey.unavailable") setHotkeyMessage("");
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
function microphoneHint(names) {
  if (microphoneFailure) return t("mic.listFailed");
  if (names.length === 0) return t("mic.noneConnected");
  if (settings.microphone && !names.includes(settings.microphone)) return t("mic.selectedMissing");
  return "";
}

let microphoneNames = null;

function renderMicrophones() {
  const hint = byId("microphone-hint");
  if (microphoneNames === null) {
    // The disabled select says it is loading, so it never shows as an empty capsule.
    byId("microphone").replaceChildren(new Option(t("mic.loading"), ""));
    hint.textContent = "";
    hint.dataset.kind = "";
    return;
  }
  const select = byId("microphone");
  const options = [new Option(t("mic.default"), "")];
  for (const name of microphoneNames) options.push(new Option(name, name));
  if (settings.microphone && !microphoneNames.includes(settings.microphone)) {
    options.push(new Option(t("mic.notConnectedOption", { name: settings.microphone }), settings.microphone));
  }
  select.replaceChildren(...options);
  select.value = settings.microphone ?? "";
  select.disabled = false;
  const text = microphoneHint(microphoneNames);
  hint.textContent = text;
  hint.dataset.kind = text ? "error" : "";
}

function render() {
  renderRoute();
  byId("language").value = settings.language;
  byId("appLanguage").value = settings.appLanguage;
  byId("liveTyping").checked = settings.liveTyping;
  byId("pressEnter").checked = settings.pressEnter;
  byId("copyToClipboard").checked = settings.copyToClipboard;
  byId("autostart").checked = settings.autostart;
  if (!capturing) renderKeys(settings.hotkey.split("+"));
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
  const auth = byId("route-auth");
  const status = authState[route];
  // Signed in is one neutral word; only a state that needs action is coloured (spec D2).
  auth.textContent = status ? status.detail : t("auth.checking");
  auth.dataset.state = status ? (status.ok ? "ok" : "error") : "loading";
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
    showHotkeyState(report?.hotkeyOk ?? true);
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
  return capturing || busy;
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

/* Hotkey recording. The current global hotkey is released meanwhile, so it can be recorded too. */

function setChangeButton(active) {
  const button = byId("hotkey-change");
  button.textContent = t(active ? "hotkey.cancel" : "hotkey.change");
  button.classList.toggle("capturing", active);
}

async function startCapture() {
  busy = true;
  let released = false;
  try {
    // A waiting change is saved first: once the hotkey is released, saves wait for the end of
    // the recording, so none can register the current hotkey again in the middle of it.
    await flushSave(true);
    await invoke("set_hotkey_capture", { capturing: true });
    released = true;
  } catch (error) {
    setHotkeyMessage(errorMessage(error, "hotkey.releaseFailed"), "error");
  } finally {
    busy = false;
  }
  if (!released) {
    flushSave();
    return;
  }
  // Recording starts the moment the hotkey is released; the animation runs alongside.
  capturing = true;
  setChangeButton(true);
  showEmptySlot();
  setHotkeyMessage({ key: "hotkey.escToCancel" });
  // Keys are recorded while the Change button has the focus; moving the focus away ends it.
  const button = byId("hotkey-change");
  if (document.activeElement !== button) button.focus();
  // The window may have lost the focus while the hotkey was being released.
  if (!document.hasFocus()) endCapture({ key: "hotkey.focusLost" });
}

/** The empty slot that asks for the new shortcut. With motion the current keycaps press away
    first; a key pressed meanwhile is recorded and drawn at once (renderKeys ends the animation),
    and the slot then stays away. */
function showEmptySlot() {
  const box = byId("hotkey-keys");
  clearTimeout(slotTimer);
  if (reducedMotion.matches) {
    renderKeys([], true);
    return;
  }
  box.classList.add("leaving");
  slotTimer = setTimeout(() => {
    slotTimer = 0;
    if (capturing && box.classList.contains("leaving")) renderKeys([], true);
  }, SWAP_OUT_MS + 90);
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
    setHotkeyMessage(errorMessage(error, "hotkey.unavailable"), "error");
  } finally {
    busy = false;
  }
  // Changes made during the recording are saved now that the hotkey is registered again.
  flushSave();
}

async function applyHotkey(hotkey, typesCharacter) {
  capturing = false;
  // No new recording can start until this one is saved and the hotkey is registered again.
  busy = true;
  const previous = settings.hotkey;
  settings = { ...settings, hotkey };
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
    settings = { ...settings, hotkey: previous };
    dirty = waiting;
    message = errorMessage(error, "settings.saveFailed");
    kind = "error";
  }
  await endCapture(message, kind);
}

window.addEventListener("keydown", (event) => {
  if (!capturing) return;
  const plain = !event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey;
  const noCommand = !event.ctrlKey && !event.altKey && !event.metaKey;
  // Keyboard users keep Tab and Shift+Tab for moving on, and Enter or Space for the focused
  // cancel button.
  const onButton = event.target instanceof Element && event.target.closest("#hotkey-change");
  if (noCommand && event.key === "Tab") return;
  // Keys are recorded only while the Change button has the focus.
  if (!onButton) {
    endCapture({ key: "hotkey.unchanged" });
    return;
  }
  if (plain && onButton && (event.key === "Enter" || event.key === " ")) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.key === "Escape" && plain) {
    endCapture({ key: "hotkey.unchanged" });
    return;
  }
  const modifiers = modifiersOf(event);
  if (MODIFIER_KEYS.has(event.key)) {
    renderKeys(modifiers, true);
    return;
  }
  // Single keys are allowed too (owner decision 2026-12-03), e.g. Pause, F9 or Scroll Lock.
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
    endCapture({ key: "hotkey.unchanged" });
  }
}, true);

window.addEventListener("blur", () => {
  if (capturing) endCapture({ key: "hotkey.focusLost" });
});

byId("hotkey-change").addEventListener("click", () => {
  if (busy) return;
  if (capturing) endCapture({ key: "hotkey.unchanged" });
  else startCapture();
});

// Tab moves the focus on and ends the recording, so Enter on the next control is not recorded.
// When the whole window loses the focus, "blur" above says so instead.
byId("hotkey-change").addEventListener("focusout", (event) => {
  if (!capturing) return;
  if (event.relatedTarget) {
    endCapture({ key: "hotkey.unchanged" });
    return;
  }
  // Focus went nowhere: the window lost it (handled by "blur") or the page itself took it.
  setTimeout(() => {
    if (capturing && document.hasFocus() && document.activeElement !== byId("hotkey-change")) {
      endCapture({ key: "hotkey.unchanged" });
    }
  }, 0);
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
byId("microphone").addEventListener("change", (event) => {
  update({ microphone: event.target.value || null });
  renderMicrophones();
});
byId("language").addEventListener("change", (event) => update({ language: event.target.value }));
byId("appLanguage").addEventListener("change", (event) => update({ appLanguage: event.target.value }));
byId("liveTyping").addEventListener("change", (event) => update({ liveTyping: event.target.checked }));
byId("pressEnter").addEventListener("change", (event) => update({ pressEnter: event.target.checked }));
byId("copyToClipboard").addEventListener("change", (event) => update({ copyToClipboard: event.target.checked }));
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

new ResizeObserver(() => fitKeys()).observe(byId("hotkey-keys"));

byId("btn-min").addEventListener("click", () => appWindow.minimize());
// The Close button, Alt+F4 and closing from the taskbar all arrive here; a change made just
// before is saved first.
appWindow.onCloseRequested(() => flushBeforeLeaving());
byId("btn-close").addEventListener("click", () => appWindow.close());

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
  setChangeButton(capturing);
  render();
  if (capturing) renderKeys([], true);
  renderMicrophones();
  renderRouteText(settings.provider);
  if (authFailure) renderAuthFailure();
  setStatus(statusMessage.text, statusMessage.kind);
  if (typeof hotkeyMessage.text === "string" && hotkeyMessage.text) {
    setHotkeyMessage("");
    checkHotkey().catch((error) => setStatus(errorMessage(error, "error.unexpected"), "error"));
  } else {
    setHotkeyMessage(hotkeyMessage.text, hotkeyMessage.kind);
  }
  refreshEnvironment().catch((error) => setStatus(errorMessage(error, "error.unexpected"), "error"));
});

/* Start: the form stays inert (main has the inert attribute) until the settings are loaded, so
   no control can change a setting that is not there yet. */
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
  setChangeButton(false);
  render();
  renderMicrophones();
  // The first state is styled while the form is inert (no transitions), so nothing slides into
  // place when the window opens; then the sections enter one after another and route changes
  // start to cross-fade.
  void content.offsetHeight;
  content.inert = false;
  byId("segments").inert = false;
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
