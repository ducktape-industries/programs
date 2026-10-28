/* Draws each <i class="kit-icon" data-icon="NAME"> as the Lucide glyph the app bundles
   (icons/NAME.svg beside this script), in the colour the element inherits. */
(() => {
  const base = new URL(".", document.currentScript.src);
  const asked = new Map();
  const glyph = (name) => {
    if (!asked.has(name)) {
      asked.set(name, fetch(new URL(`icons/${name}.svg`, base)).then((answer) => (answer.ok ? answer.text() : "")));
    }
    return asked.get(name);
  };
  const draw = (root) => {
    for (const slot of root.querySelectorAll("[data-icon]:not([data-drawn])")) {
      slot.dataset.drawn = "";
      glyph(slot.dataset.icon).then((svg) => {
        slot.innerHTML = svg;
      });
    }
  };
  const start = () => {
    draw(document);
    new MutationObserver(() => draw(document)).observe(document.documentElement, { childList: true, subtree: true });
  };
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start, { once: true });
  } else {
    start();
  }
})();
