// Share mdBook's preference without changing the terminal previews.
(() => {
  const picker = document.getElementById("site-theme");
  const dark = matchMedia("(prefers-color-scheme: dark)");
  const key = "mdbook-theme";
  const themes = new Set(Array.from(picker.options, option => option.value));

  function apply() {
    document.documentElement.className = "js " + (picker.value || (dark.matches ? "ayu" : "light"));
  }

  function restore() {
    let saved;
    try {
      saved = localStorage.getItem(key);
    } catch {
      // Storage may be disabled. Keep the current page's selection.
      apply();
      return;
    }
    picker.value = themes.has(saved) ? saved : "";
    apply();
  }

  picker.addEventListener("change", () => {
    apply();
    try {
      if (picker.value) localStorage.setItem(key, picker.value);
      else localStorage.removeItem(key);
    } catch {
      // A blocked write should not prevent a local theme change.
    }
  });
  dark.addEventListener("change", apply);
  window.addEventListener("storage", event => {
    if (event.key === key || event.key === null) restore();
  });
  window.addEventListener("pageshow", restore);
  restore();
})();
