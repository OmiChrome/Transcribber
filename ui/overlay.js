"use strict";

const { listen } = window.__TAURI__.event;
const body = document.body;
const line = document.getElementById("line");
const committed = document.getElementById("committed");
const interim = document.getElementById("interim");
const state = document.getElementById("state");
const announce = document.getElementById("announce");
const bars = [...document.querySelectorAll(".meter i")];
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

const STATE_LABELS = { listening: "Hört zu", finishing: "Schließt ab", done: "Fertig", error: "Fehler" };
// Each bar reacts a little differently so the meter reads as a voice, not a single gauge.
const BAR_WEIGHTS = [0.55, 0.85, 1, 0.8, 0.6];
// With reduced motion the meter shows the level as steps, at most four times a second.
const STEP_INTERVAL_MS = 250;

let target = 0;
let current = 0;
let frame = 0;
let metering = false;
let lastStep = 0;

function fitLine() {
  line.classList.remove("overflow");
  if (body.dataset.phase !== "error" && line.scrollWidth > line.clientWidth) line.classList.add("overflow");
}

function setText(text, pending) {
  committed.textContent = text;
  if (!text && !pending && body.dataset.phase === "listening") {
    interim.textContent = "Sprich einfach los …";
  } else {
    const spacer = text && pending && !/\s$/.test(text) ? " " : "";
    interim.textContent = spacer + pending;
  }
  fitLine();
}

function drawBars(level) {
  bars.forEach((bar, index) => {
    bar.style.transform = "scaleY(" + (0.14 + level * BAR_WEIGHTS[index] * 0.86).toFixed(3) + ")";
  });
}

/* The meter animates only while listening; otherwise no frame is requested at all. */
function animate() {
  current += (target - current) * 0.35;
  target *= 0.9;
  drawBars(current);
  frame = requestAnimationFrame(animate);
}

function setMetering(on) {
  metering = on;
  if (on && !frame && !reducedMotion.matches) {
    frame = requestAnimationFrame(animate);
  } else if (!on) {
    cancelAnimationFrame(frame);
    frame = 0;
    target = 0;
    current = 0;
    bars.forEach((bar) => bar.style.removeProperty("transform"));
  }
}

listen("overlay://state", ({ payload }) => {
  const previous = body.dataset.phase;
  body.dataset.phase = payload.phase;
  if (payload.phase === "listening" && previous !== "listening") {
    // Restart the entry motion for a new dictation, on the first frame the window paints.
    body.classList.remove("enter");
    requestAnimationFrame(() => body.classList.add("enter"));
  }
  state.textContent = payload.notice ?? payload.provider + " · " + STATE_LABELS[payload.phase];
  setMetering(payload.phase === "listening");
  announce.textContent = payload.phase === "error" ? payload.message ?? "" : "";
  if (payload.phase === "error") {
    committed.textContent = payload.message ?? "Unbekannter Fehler";
    interim.textContent = "";
    fitLine();
    return;
  }
  if (payload.text !== null || payload.interim !== null) {
    setText(payload.text ?? committed.textContent, payload.interim ?? "");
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
