"use strict";

const { listen } = window.__TAURI__.event;
const { t } = i18n;
const body = document.body;
const byId = (id) => document.getElementById(id);
const pill = byId("pill");
const barBox = byId("bars");
const textBox = byId("text");
const line = byId("line");
const ellipsis = byId("ellipsis");
const committed = byId("committed");
const interim = byId("interim");
const untyped = byId("untyped");
const state = byId("state");
const announce = byId("announce");
const bars = [...barBox.children];
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

const STATE_KEYS = {
  listening: "overlay.listening", finishing: "overlay.finishing", done: "overlay.done", error: "overlay.error",
};
// Each bar reacts a little differently so the bars read as a voice and not as one gauge; at full
// level every bar stays above 80 % of its range (lowest weight 0.92 times the lowest drift 0.96).
const BAR_WEIGHTS = [0.92, 0.95, 0.98, 0.94, 1, 0.96, 0.99, 0.93, 1, 0.92, 0.97, 0.95, 0.93];
// While a level is held, each bar drifts a little on its own (radians per second, phase).
const BAR_DRIFT = BAR_WEIGHTS.map((_, index) => ({ speed: 6 + ((index * 7) % 5) * 1.3, phase: index * 1.7 }));
// Drift around the bar's own height, up or down by this share (the height is capped at full).
const DRIFT_DEPTH = 0.04;
// The shown level follows a new level quickly (per frame) and holds it as long as level events
// keep coming (session.rs sends one at most every 40 ms); after HOLD_MS without one it falls back,
// at the same speed on any display refresh rate.
const RISE = 0.45;
const HOLD_MS = 90;
const FALL_PER_SECOND = 0.02;
// With reduced motion the bars show the level as steps, at most four times a second, without drift.
const STEP_INTERVAL_MS = 250;

const tokens = getComputedStyle(document.documentElement);
const BAR_MIN = parseFloat(tokens.getPropertyValue("--pill-bar-min")) || 4;
const BAR_MAX = parseFloat(tokens.getPropertyValue("--pill-bar-max")) || 20;

let target = 0;
let current = 0;
let frame = 0;
let lastFrame = 0;
let lastLevel = 0;
let metering = false;
let lastStep = 0;
// The window is shown (overlay://visible from the Rust side) and the page is visible.
let windowShown = false;
let pageVisible = document.visibilityState === "visible";
// The last state shown, so a language change can redraw its label.
let shown = null;
// The whole live text; the line may show only its end.
let fullText = "";
let fullPending = "";
// While the pill widens, the frame that keeps the live text revealed in step with its width.
let revealFrame = 0;

/** Sizes the pill to what it shows: the bars, the live text (up to the widest pill) and the state
    label. The width transition in overlay.css makes the pill widen smoothly. A line longer than
    the pill is anchored right and starts with a leading ellipsis and the first whole word, so the
    cut start is marked and no cut syllable shows. */
function layout() {
  cancelAnimationFrame(revealFrame);
  revealFrame = 0;
  textBox.style.removeProperty("-webkit-mask-image");
  textBox.style.removeProperty("mask-image");
  line.classList.remove("overflow", "cut");
  const style = getComputedStyle(pill);
  const widest = parseFloat(style.maxWidth);
  if (body.dataset.phase === "error") {
    textBox.style.width = "";
    pill.style.width = widest + "px";
    return;
  }
  committed.textContent = fullText;
  const spacer = fullText && fullPending && !/\s$/.test(fullText) ? " " : "";
  interim.textContent = spacer + fullPending;
  const gap = parseFloat(style.columnGap) || 0;
  const pads = parseFloat(style.paddingLeft) + parseFloat(style.paddingRight);
  const label = state.getClientRects().length && getComputedStyle(state).position !== "absolute" ? state.offsetWidth : 0;
  const fixed = pads + barBox.offsetWidth + (label ? gap + label : 0);
  let lineWidth = 0;
  if (fullText || fullPending) {
    const room = Math.max(0, widest - fixed - gap);
    textBox.style.width = room + "px";
    const natural = committed.offsetWidth + interim.offsetWidth;
    lineWidth = Math.min(natural, room);
    textBox.style.width = Math.ceil(lineWidth) + "px";
    if (natural > room + 0.5) cutLine();
  } else {
    textBox.style.width = "";
  }
  pill.style.width = Math.ceil(fixed + (lineWidth ? gap + lineWidth : 0)) + "px";
  reveal();
}

/** Keeps the live text from showing cut by the pill's growing edge: while the pill is narrower
    than its text, only the whole words that fit are shown (a mask ends in the gap after the last
    one) and each next word appears once the edge has passed it. Runs once per frame only while
    the pill is still widening; no mask once everything fits. */
function reveal() {
  revealFrame = 0;
  const edge = pill.getBoundingClientRect().right - parseFloat(getComputedStyle(pill).paddingRight);
  const box = textBox.getBoundingClientRect();
  if (!box.width || box.right <= edge + 0.5) {
    textBox.style.removeProperty("-webkit-mask-image");
    textBox.style.removeProperty("mask-image");
    return;
  }
  let shown = box.left;
  for (const node of [ellipsis, committed, interim]) {
    const text = node.firstChild;
    if (!text || !node.getClientRects().length || getComputedStyle(node).visibility === "hidden") continue;
    for (const word of text.textContent.matchAll(/\S+/g)) {
      const range = document.createRange();
      range.setStart(text, word.index);
      range.setEnd(text, word.index + word[0].length);
      const right = range.getBoundingClientRect().right;
      if (right > edge + 0.5) break;
      shown = Math.max(shown, right);
    }
  }
  const mask = "linear-gradient(90deg, #000 " + (shown - box.left + 1).toFixed(1) + "px, transparent " + (shown - box.left + 1).toFixed(1) + "px)";
  textBox.style.setProperty("-webkit-mask-image", mask);
  textBox.style.setProperty("mask-image", mask);
  revealFrame = requestAnimationFrame(reveal);
}

/** Keeps the end of a line too long for the pill: drops the words cut by the left edge, leaving
    room for the ellipsis in front of the first kept word. */
function cutLine() {
  line.classList.add("overflow");
  // The kept words stay where they are (the line keeps its right edge).
  const left = line.getBoundingClientRect().left + ellipsis.getBoundingClientRect().width;
  for (const span of [committed, interim]) {
    const node = span.firstChild;
    if (!node) continue;
    for (const word of node.textContent.matchAll(/\S+/g)) {
      const range = document.createRange();
      range.setStart(node, word.index);
      range.setEnd(node, word.index + 1);
      if (range.getBoundingClientRect().left >= left - 0.5) {
        const rest = node.textContent.slice(word.index);
        if (span === interim) committed.textContent = "";
        span.textContent = rest;
        // The ellipsis and the kept words start right after the bars.
        line.classList.add("cut");
        return;
      }
    }
  }
  // Not even the last word fits after the ellipsis: the line's end shows with the left fade instead.
}

/** Sets the pill's width at once (a new dictation starts compact, not shrinking from the last). */
function layoutAtOnce() {
  pill.style.transition = "none";
  layout();
  void pill.offsetWidth;
  pill.style.removeProperty("transition");
}

function setText(text, pending) {
  fullText = text;
  fullPending = pending;
  layout();
}

/* The label on the right: the phase, or a notice (a message key from the Rust side) instead. */
function renderState() {
  if (!shown) return;
  state.textContent = t(shown.notice ?? STATE_KEYS[shown.phase]);
  state.classList.toggle("notice", Boolean(shown.notice));
}

/** level 0..1; time in seconds lets each bar drift, null holds them still. */
function drawBars(level, time) {
  bars.forEach((bar, index) => {
    const drift = time === null ? 1 : 1 + DRIFT_DEPTH * Math.sin(time * BAR_DRIFT[index].speed + BAR_DRIFT[index].phase);
    const value = Math.min(1, level * BAR_WEIGHTS[index] * drift);
    bar.style.height = (BAR_MIN + (BAR_MAX - BAR_MIN) * value).toFixed(2) + "px";
  });
}

/* The bars animate only while listening and while the pill can be seen; otherwise no frame is
   requested at all. */
function animate(now) {
  const elapsed = lastFrame ? Math.min(now - lastFrame, 100) : 16;
  lastFrame = now;
  if (now - lastLevel > HOLD_MS) target *= Math.pow(FALL_PER_SECOND, elapsed / 1000);
  current += (target - current) * RISE;
  drawBars(current, now / 1000);
  frame = requestAnimationFrame(animate);
}

function updateFrames() {
  const run = metering && windowShown && pageVisible && !reducedMotion.matches;
  if (run && !frame) {
    lastFrame = 0;
    frame = requestAnimationFrame(animate);
  } else if (!run && frame) {
    cancelAnimationFrame(frame);
    frame = 0;
  }
}

function setMetering(on) {
  metering = on;
  if (!on) {
    target = 0;
    current = 0;
    bars.forEach((bar) => bar.style.removeProperty("height"));
  }
  updateFrames();
}

listen("overlay://state", ({ payload }) => {
  const previous = body.dataset.phase;
  body.dataset.phase = payload.phase;
  body.dataset.route = String(payload.provider).toLowerCase() === "codex" ? "codex" : "claude";
  const starting = payload.phase === "listening" && previous !== "listening";
  if (starting) {
    // Restart the entry motion for a new dictation, on the first frame the window paints.
    body.classList.remove("enter");
    requestAnimationFrame(() => body.classList.add("enter"));
    fullText = "";
    fullPending = "";
  }
  shown = { phase: payload.phase, notice: payload.notice };
  renderState();
  setMetering(payload.phase === "listening");
  const message = payload.message ?? t("error.unexpected");
  announce.textContent = payload.phase === "error" ? [message, payload.untyped].filter(Boolean).join(" ") : "";
  untyped.textContent = "";
  textBox.classList.remove("has-untyped");
  if (payload.phase === "error") {
    line.classList.remove("overflow", "cut");
    committed.textContent = message;
    interim.textContent = "";
    // The text that was not typed goes on its own lines under the message.
    untyped.textContent = payload.untyped ?? "";
    textBox.classList.toggle("has-untyped", Boolean(payload.untyped));
    layout();
    return;
  }
  if (payload.text !== null || payload.interim !== null) {
    fullText = payload.text ?? fullText;
    fullPending = payload.interim ?? "";
  }
  if (starting) layoutAtOnce();
  else layout();
});

listen("overlay://level", ({ payload }) => {
  // RMS of normal speech is roughly 0.02 to 0.2; the square root spreads it over the bar height.
  target = Math.min(1, Math.sqrt(payload) * 2.4);
  lastLevel = performance.now();
  if (metering && reducedMotion.matches && performance.now() - lastStep >= STEP_INTERVAL_MS) {
    lastStep = performance.now();
    drawBars(target, null);
  }
});

// The pill is hidden between dictations; the bars stop with it and start again when it shows.
listen("overlay://visible", ({ payload }) => {
  windowShown = payload === true;
  updateFrames();
});
document.addEventListener("visibilitychange", () => {
  pageVisible = document.visibilityState === "visible";
  updateFrames();
});

// Another language changes the state label's width.
i18n.onChange(() => {
  renderState();
  layout();
});
i18n.start().catch((error) => console.error("strings not loaded:", error));
