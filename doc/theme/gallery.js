// The print edition also contains the chapter markup. Leave its controls hidden.
if (/\/themes\/(index\.html)?$/.test(location.pathname)) {
  const gallery = document.getElementById("theme-gallery");
  if (gallery) initializeGallery(gallery);
}

async function initializeGallery(gallery) {
  const byId = id => gallery.querySelector("#" + id);
  const catalogUrl = new URL("../catalog.json", document.baseURI);
  gallery.hidden = false;
  const pageSize = 24;
  const selected = new Map();
  let themes = [];
  let page = 0;
  let copyRequest;

  const appearance = byId("mode");
  const search = byId("search");
  const dialog = byId("preview");
  const argument = byId("argument");
  const imageError = "Preview unavailable. Reload the gallery to try again.";

  byId("close-preview").addEventListener("click", () => dialog.close());

  // Keep mdBook shortcuts from navigating away while the modal is open.
  dialog.addEventListener("keydown", event => event.stopPropagation());

  function loadPreviewImage(image, path, status) {
    status.textContent = "";
    status.hidden = true;
    image.hidden = false;
    image.onerror = () => {
      image.hidden = true;
      status.textContent = imageError;
      status.hidden = false;
    };
    image.src = new URL(path, catalogUrl).href;
  }

  function imageMode(theme) {
    return appearance.value || Object.keys(theme.images)[0];
  }

  function openPreview(theme, mode) {
    byId("preview-title").textContent = `${theme.name} · ${mode}`;
    loadPreviewImage(byId("preview-image"), theme.images[mode], byId("preview-status"));
    argument.value = "--theme='" + theme.name.replaceAll("'", "'\\''") + "'" + ` --mode=${mode}`;
    copyRequest = undefined;
    byId("copy-status").textContent = "";
    dialog.showModal();
  }

  function card(theme, mode, comparing) {
    const article = document.createElement("article");
    const preview = document.createElement("button");
    preview.className = "preview";
    preview.setAttribute("aria-label", `Enlarge ${theme.name} (${mode})`);
    preview.addEventListener("click", () => openPreview(theme, mode));

    const image = document.createElement("img");
    // Load the bounded page before printing, including offscreen cards.
    image.loading = "eager";
    image.decoding = "async";
    image.alt = "";
    const imageStatus = document.createElement("span");
    loadPreviewImage(image, theme.images[mode], imageStatus);
    const name = document.createElement("span");
    name.textContent = comparing ? `${theme.name} · ${mode}` : theme.name;
    preview.append(image, imageStatus);

    const key = theme.images[mode];
    const toggle = document.createElement("button");
    toggle.textContent = selected.has(key) ? "Remove" : "Compare";
    toggle.setAttribute("aria-label", `${toggle.textContent} ${theme.name} (${mode})`);
    toggle.disabled = selected.size === 2 && !selected.has(key);
    toggle.addEventListener("click", () => {
      if (selected.has(key)) selected.delete(key);
      else selected.set(key, { theme, mode });
      render();
      const restored = [...gallery.querySelectorAll("article button:last-child")]
        .find(button => button.dataset.key === key && !button.disabled);
      (restored || search).focus();
    });
    toggle.dataset.key = key;
    article.append(preview, name, toggle);
    return article;
  }

  function normalized(text) {
    return text.normalize("NFC").toLowerCase();
  }

  function render() {
    const query = normalized(search.value.trim());
    const matches = themes.filter(theme =>
      (!appearance.value || theme.modes.includes(appearance.value)) &&
      normalized(theme.name).includes(query)
    );
    const pages = Math.ceil(matches.length / pageSize);
    byId("status").textContent = `${matches.length} themes`;
    byId("grid").replaceChildren(...matches.slice(page * pageSize, (page + 1) * pageSize)
      .map(theme => card(theme, imageMode(theme), false)));
    byId("selected").replaceChildren(...Array.from(selected.values(),
      ({ theme, mode }) => card(theme, mode, true)));
    byId("comparison").hidden = selected.size === 0;
    byId("pages").hidden = pages < 2;
    byId("page").textContent = `Page ${page + 1} of ${pages}`;
    byId("previous").disabled = page === 0;
    byId("next").disabled = page + 1 >= pages;
  }

  function changePage(offset) {
    page += offset;
    render();
    byId("grid").querySelector("button").focus();
  }

  byId("copy").addEventListener("click", async () => {
    const request = Symbol();
    copyRequest = request;
    try {
      await navigator.clipboard.writeText(argument.value);
      if (dialog.open && copyRequest === request) byId("copy-status").textContent = "Copied";
    } catch {
      if (dialog.open && copyRequest === request) {
        argument.select();
        byId("copy-status").textContent = "Copy the selected argument.";
      }
    }
  });

  try {
    const response = await fetch(catalogUrl);
    if (!response.ok) throw new Error(`Catalog request failed (${response.status})`);
    const catalog = await response.json();
    themes = catalog.themes;
    byId("version").textContent = catalog.version;
    for (const [input, event] of [[search, "input"], [appearance, "change"]]) {
      input.addEventListener(event, () => {
        page = 0;
        render();
      });
    }
    byId("previous").addEventListener("click", () => changePage(-1));
    byId("next").addEventListener("click", () => changePage(1));
    render();
  } catch (error) {
    byId("status").textContent = "The theme catalog could not be loaded.";
    console.error(error);
  }
}
