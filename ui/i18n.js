"use strict";

// The app's text. Every user-visible word comes from the string table of the current app language
// (src-tauri/i18n/<language>.json), handed over by the Rust side: once when the page starts and
// again through "app://language" whenever the language changes. Pages mark static text with
// data-i18n (text) and data-i18n-label (aria-label); "{name}" in a text is filled from params.
const i18n = (() => {
  let table = {};
  const listeners = [];

  function t(key, params = {}) {
    // A missing key shows itself, so it is noticed (cargo test also checks every key in ui/).
    const template = table[key] ?? key;
    return template.replace(/\{(\w+)\}/g, (match, name) => (name in params ? String(params[name]) : match));
  }

  function applyStatic() {
    for (const node of document.querySelectorAll("[data-i18n]")) node.textContent = t(node.dataset.i18n);
    for (const node of document.querySelectorAll("[data-i18n-label]")) {
      node.setAttribute("aria-label", t(node.dataset.i18nLabel));
    }
  }

  function use({ language, strings }) {
    table = strings;
    document.documentElement.lang = language;
    applyStatic();
    for (const listener of listeners) listener(language);
  }

  /** Loads the current table and follows every later language change. */
  async function start() {
    use(await window.__TAURI__.core.invoke("get_strings"));
    window.__TAURI__.event.listen("app://language", ({ payload }) => use(payload));
  }

  /** Runs after each language change, once the static text is replaced. */
  function onChange(listener) {
    listeners.push(listener);
  }

  function has(key) {
    return key in table;
  }

  /** True if `text` is one of the table's texts with its placeholders filled in: a message the
      Rust side made, which can be shown as it is (anything else is a raw framework error). */
  function isMessage(text) {
    const escape = (part) => part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    return Object.values(table).some((template) => {
      const parts = template.split(/\{\w+\}/);
      if (parts.length === 1) return template === text;
      return new RegExp("^" + parts.map(escape).join("[\\s\\S]+") + "$").test(text);
    });
  }

  return { t, start, onChange, has, isMessage };
})();
