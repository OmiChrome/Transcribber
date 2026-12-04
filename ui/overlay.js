"use strict";

const { listen } = window.__TAURI__.event;
const { t } = i18n;
const body = document.body;
const line = document.getElementById("line");
const ellipsis = document.getElementById("ellipsis");
const committed = document.getElementById("committed");
const interim = document.getElementById("interim");
const untyped = document.getElementById("untyped");
const state = document.getElementById("state");
const announce = document.getElementById("announce");
const bars = [...document.querySelectorAll(".meter i")];
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

const STATE_KEYS = {
  listening: "overlay.listening", finishing: "overlay.finishing", done: "overlay.done", error: "overlay.error",
};
// Each bar reacts a little differently so the meter reads as a voice, not a single gauge.
const BAR_WEIGHTS = [0.55, 0.85, 1, 0.8, 0.6];
// With reduced motion the meter shows the level as steps, at most four times a second.
const STEP_INTERVAL_MS = 250;

let target = 0;
let current = 0;
let frame = 0;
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

/** Shows the live text. A line too long for the bar is anchored right and starts with a leading
    ellipsis and the first word that is not cut by the left edge, so the cut start is marked and no
    cut syllable shows. */
function fitLine() {
  line.classList.remove("overflow", "cut");
  if (body.dataset.phase === "error") return;
  committed.textContent = fullText;
  const spacer = fullText && fullPending && !/\s$/.test(fullText) ? " " : "";
  interim.textContent = spacer + fullPending;
  if (line.scrollWidth <= line.clientWidth) return;
  line.classList.add("overflow", "cut");
  // The kept words stay where they are (the line keeps its right edge); the first one must leave
  // room for the ellipsis in front of it.
  const left = line.getBoundingClientRect().left + ellipsis.getBoundingClientRect().width;
  for (const span of [committed, interim]) {
    const node = span.firstChild;
    if (!node) continue;
    for (const word of node.textContent.matchAll(/\S+/g)) {
      const range = document.createRange();
      range.setStart(node, word.index);
      range.setEnd(node, word.index + 1);
      if (range.getBoundingClientRect().left >= left - 0.5) {
        // The line keeps its right edge, so the remaining words stay where they are.
        const rest = node.textContent.slice(word.index);
        if (span === interim) committed.textContent = "";
        span.textContent = rest;
        return;
      }
    }
  }
  // Not even the last word fits after the ellipsis: show the line's end with the left fade instead.
  line.classList.remove("cut");
}

function setText(text, pending) {
  fullText = text;
  fullPending = pending;
  fitLine();
}

/* The label on the right: the phase, or a notice (a message key from the Rust side) instead. */
function renderState() {
  if (!shown) return;
  state.textContent = t(shown.notice ?? STATE_KEYS[shown.phase]);
}

function drawBars(level) {
  bars.forEach((bar, index) => {
    bar.style.transform = "scaleY(" + (0.14 + level * BAR_WEIGHTS[index] * 0.86).toFixed(3) + ")";
  });
}

/* The meter animates only while listening and while the bar can be seen; otherwise no frame is
   requested at all. */
function animate() {
  current += (target - current) * 0.35;
  target *= 0.9;
  drawBars(current);
  frame = requestAnimationFrame(animate);
}

function updateFrames() {
  const run = metering && windowShown && pageVisible && !reducedMotion.matches;
  if (run && !frame) {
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
    bars.forEach((bar) => bar.style.removeProperty("transform"));
  }
  updateFrames();
}

listen("overlay://state", ({ payload }) => {
  const previous = body.dataset.phase;
  body.dataset.phase = payload.phase;
  if (payload.phase === "listening" && previous !== "listening") {
    // Restart the entry motion for a new dictation, on the first frame the window paints.
    body.classList.remove("enter");
    requestAnimationFrame(() => body.classList.add("enter"));
  }
  shown = { phase: payload.phase, notice: payload.notice };
  renderState();
  setMetering(payload.phase === "listening");
  const message = payload.message ?? t("error.unexpected");
  announce.textContent = payload.phase === "error" ? [message, payload.untyped].filter(Boolean).join(" ") : "";
  untyped.textContent = "";
  line.classList.remove("has-untyped");
  if (payload.phase === "error") {
    line.classList.remove("overflow", "cut");
    committed.textContent = message;
    interim.textContent = "";
    // The text that was not typed goes on its own line under the message.
    untyped.textContent = payload.untyped ?? "";
    line.classList.toggle("has-untyped", Boolean(payload.untyped));
    return;
  }
  if (payload.text !== null || payload.interim !== null) {
    setText(payload.text ?? fullText, payload.interim ?? "");
  }
});

listen("overlay://level", ({ payload }) => {
  // RMS of normal speech is roughly 0.02 to 0.2; the square root spreads it over the bar height.
  target = Math.min(1, Math.sqrt(payload) * 2.4);
  if (metering && reducedMotion.matches && performance.now() - lastStep >= STEP_INTERVAL_MS) {
    lastStep = performance.now();
    drawBars(target);
  }
});

// The bar is hidden between dictations; the meter stops with it and starts again when it shows.
listen("overlay://visible", ({ payload }) => {
  windowShown = payload === true;
  updateFrames();
});
document.addEventListener("visibilitychange", () => {
  pageVisible = document.visibilityState === "visible";
  updateFrames();
});

// The line is as wide as what the lens and the state chip leave; a wider chip (another phase, a
// notice, another language) or a resized window fits the line again.
new ResizeObserver(() => fitLine()).observe(line);

i18n.onChange(renderState);
i18n.start().catch((error) => console.error("strings not loaded:", error));
