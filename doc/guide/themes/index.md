# Bundled themes

Choose a theme by name and set its appearance independently of the guide.

```sh
termframe --theme one-double --mode dark -o status.svg -- git status --short
```

Run `termframe --list-themes` to see what your installed version includes.

<!-- markdownlint-disable MD033 -->
<div id="theme-gallery" hidden>
  <p>Browse themes from <span id="version">the latest release</span>. Select a preview to copy its arguments or compare up to two previews.</p>
  <section id="comparison" hidden aria-labelledby="comparison-title">
    <h2 id="comparison-title">Compare themes</h2>
    <div id="selected"></div>
  </section>
  <div class="controls">
    <label>Search themes <input id="search" type="search"></label>
    <label>Preview appearance
      <select id="mode">
        <option value="">All</option>
        <option value="light">Light</option>
        <option value="dark">Dark</option>
      </select>
    </label>
  </div>
  <p id="status" role="status">Loading themes…</p>
  <div id="grid"></div>
  <nav id="pages" aria-label="Theme pages" hidden>
    <button id="previous">Previous</button>
    <span id="page"></span>
    <button id="next">Next</button>
  </nav>
  <dialog id="preview" aria-labelledby="preview-title">
    <h2 id="preview-title"></h2>
    <img id="preview-image" alt="">
    <p id="preview-status" role="status" hidden></p>
    <label>Theme arguments <input id="argument" readonly></label>
    <div class="preview-actions">
      <button id="copy">Copy</button>
      <button type="button" id="close-preview" autofocus>Close preview</button>
    </div>
    <span id="copy-status" role="status"></span>
  </dialog>
</div>
<!-- markdownlint-enable MD033 -->
