"use strict";

// Live glass behaviour of the settings window (DESIGN.md, "Material: Live glass"). Nothing here runs
// at rest: the pointer highlight is computed once per frame while the pointer moves, the press and
// the route lens only on input.
//
// - Pointer highlight: every glass object gets the pointer position in its own coordinates (--lx,
//   --ly) and how near the pointer is (--lo, 0 far to 1 inside); the CSS lights its rim and surface.
// - Liquid press: a pressed .liquid object gets .pressed and the press point (--px, --py); the CSS
//   lets it swell and spring back.
// - Route lens: one glass lens over the chosen route card that slides to the newly chosen card.
//
// No refraction: CSS backdrop-filter does not blur or bend anything in the transparent WebView2
// window (DESIGN.md, "Material: Live glass"), so the glass is drawn with light only.
const glass = (() => {
  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

  /* Pointer highlight */
  let pointer = null;
  let frame = 0;

  function light() {
    frame = 0;
    if (!pointer) return;
    const { x, y } = pointer;
    const set = (el, r) => {
      const dx = Math.max(r.left - x, 0, x - r.right);
      const dy = Math.max(r.top - y, 0, y - r.bottom);
      el.style.setProperty("--lx", (x - r.left).toFixed(1) + "px");
      el.style.setProperty("--ly", (y - r.top).toFixed(1) + "px");
      el.style.setProperty("--lo", Math.max(0, 1 - Math.hypot(dx, dy) / 160).toFixed(3));
    };
    set(document.body, { left: 0, top: 0, right: innerWidth, bottom: innerHeight });
    for (const el of document.querySelectorAll(".glass")) set(el, el.getBoundingClientRect());
  }

  function follow(event) {
    pointer = { x: event.clientX, y: event.clientY };
    if (!frame) frame = requestAnimationFrame(light);
  }

  document.addEventListener("pointermove", follow, { passive: true });
  document.documentElement.addEventListener("pointerleave", () => {
    pointer = null;
    for (const el of [document.body, ...document.querySelectorAll(".glass")]) el.style.setProperty("--lo", "0");
  });

  /* Liquid press */
  document.addEventListener("pointerdown", (event) => {
    const el = event.target instanceof Element ? event.target.closest(".liquid") : null;
    if (!el || event.button !== 0 || el.querySelector(":disabled") || el.matches(":disabled")) return;
    const r = el.getBoundingClientRect();
    el.style.setProperty("--px", (event.clientX - r.left).toFixed(1) + "px");
    el.style.setProperty("--py", (event.clientY - r.top).toFixed(1) + "px");
    el.classList.add("pressed");
    const release = () => {
      el.classList.remove("pressed");
      window.removeEventListener("pointerup", release, true);
      window.removeEventListener("pointercancel", release, true);
    };
    window.addEventListener("pointerup", release, true);
    window.addEventListener("pointercancel", release, true);
  }, true);

  /* Route lens. It rests on the chosen card (accent rim and light). When another card is chosen it
     turns clear, slides there, stretching a little on the way, and settles. With reduced motion, or
     when the settings are shown or redrawn, it is placed at once. */
  const routes = document.querySelector(".routes");
  const routeLens = routes?.querySelector(".route-lens");
  let slideAnimation = null;

  const chosenCard = () => routes.querySelector("input:checked")?.closest(".route") ?? null;

  function placeLens(card) {
    routeLens.classList.toggle("shown", Boolean(card));
    if (!card) return;
    routeLens.style.width = card.offsetWidth + "px";
    routeLens.style.height = card.offsetHeight + "px";
    routeLens.style.top = card.offsetTop + "px";
    routeLens.style.transform = "translateX(" + card.offsetLeft + "px)";
  }

  function slideLens() {
    const card = chosenCard();
    const from = new DOMMatrix(getComputedStyle(routeLens).transform).m41;
    if (slideAnimation) slideAnimation.cancel();
    slideAnimation = null;
    if (!card || !routeLens.classList.contains("shown") || reduceMotion.matches || from === card.offsetLeft) {
      routeLens.classList.remove("moving");
      placeLens(card);
      return;
    }
    const to = card.offsetLeft;
    const step = (share) => from + (to - from) * share;
    placeLens(card);
    routeLens.classList.add("moving");
    const duration = parseFloat(getComputedStyle(routeLens).getPropertyValue("--slide")) || 620;
    slideAnimation = routeLens.animate(
      [
        { transform: "translateX(" + from + "px) scale(1, 1)" },
        { transform: "translateX(" + step(0.12) + "px) scale(1.04, 1.04)", offset: 0.14 },
        { transform: "translateX(" + step(0.5) + "px) scale(1.1, 0.95)", offset: 0.48 },
        { transform: "translateX(" + (to + Math.sign(to - from) * 6) + "px) scale(1.02, 1.01)", offset: 0.8 },
        { transform: "translateX(" + to + "px) scale(1, 1)" },
      ],
      { duration, easing: "cubic-bezier(0.45, 0.05, 0.35, 1)" },
    );
    slideAnimation.id = "route-lens";
    slideAnimation.onfinish = () => {
      slideAnimation = null;
      routeLens.classList.remove("moving");
    };
  }

  /** Puts the lens on the chosen card at once, unless it is sliding there. */
  function syncRoute() {
    if (!routeLens || slideAnimation) return;
    placeLens(chosenCard());
  }

  if (routeLens) {
    // Capture phase: the slide starts before the page redraws the form for the change.
    routes.addEventListener("change", slideLens, true);
    new ResizeObserver(() => syncRoute()).observe(routes);
    for (const card of routes.querySelectorAll(".route")) new ResizeObserver(() => syncRoute()).observe(card);
  }

  return { syncRoute };
})();
