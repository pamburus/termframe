import assert from "node:assert/strict";
import fs from "node:fs";
import {spawnSync} from "node:child_process";
class Element {
  events = {}; children = []; dataset = {}; value = "";
  setAttribute() {}
  addEventListener(name, fn) { this.events[name] = fn; }
  append(...children) { this.children.push(...children); }
  replaceChildren(...children) { this.children = children; }
  querySelector() { return this.children[0].children[0]; }
  focus() {}
  close() { this.open = false; }
  showModal() { this.open = true; }
  select() { this.selected = true; }
}
const elements = new Map();
const get = id => {
  if (!elements.has(id)) elements.set(id, new Element());
  return elements.get(id);
};
const grid = () => get("grid").children;
const gallery = {querySelector: selector => get(selector.slice(1)),
  querySelectorAll: () => [...grid(), ...get("selected").children].map(card => card.children.at(-1))};
const catalog = {
  version: "termframe fixture",
  themes: Array.from({ length: 25 }, (_, index) => ({
    name: `Theme ${index}`,
    modes: ["dark"],
    images: { dark: `preview-${index}.svg` },
  })),
};
catalog.themes.push({name: "Élan d'Or", modes: ["light", "dark"],
  images: {light: "light.svg", dark: "dark.svg"}});
const root = "https://example.org/termframe/";
globalThis.document = {createElement: () => new Element(), getElementById: id => {
  assert.equal(id, "theme-gallery");
  return gallery;
}};
const requests = [];
globalThis.fetch = async url => {
  requests.push(url.href);
  return {ok: true, json: async () => catalog};
};
let copied;
Object.defineProperty(globalThis, "navigator", {value: {clipboard: {writeText: async value => { copied = value; }}}});
const script = fs.readFileSync(new URL("../../doc/theme/gallery.js", import.meta.url), "utf8");
async function visit(path) {
  document.baseURI = root + path;
  globalThis.location = new URL(document.baseURI);
  await import("data:text/javascript;base64," + Buffer.from(script).toString("base64") + "#" + path);
  await new Promise(resolve => setImmediate(resolve));
}
await visit("print.html");
await visit("appearance.html");
assert.deepEqual(requests, []);
for (const path of ["themes/index.html", "themes/"]) {
  gallery.hidden = true;
  await visit(path);
  assert.equal(gallery.hidden, false, path);
}
assert.deepEqual(requests, [root + "catalog.json", root + "catalog.json"]);
let stopped = false;
get("preview").events.keydown({stopPropagation: () => { stopped = true; }});
assert.equal(stopped, true);
assert.equal(grid().length, 24);
assert.equal(grid().at(-1).children[0].children[0].loading, "eager");
const name = () => grid()[0].children[1].textContent;
const first = name();
get("next").events.click();
assert.notEqual(name(), first);
get("search").value = "e\u0301LAN";
get("search").events.input();
assert.equal(grid().length, 1);
assert.equal(name(), "Élan d'Or");
for (const mode of ["light", "dark"]) {
  get("mode").value = mode;
  get("mode").events.change();
  grid()[0].children.at(-1).events.click();
  grid()[0].children[0].events.click();
  assert.equal(get("preview").open, true);
  assert.equal(get("preview-image").src, root + mode + ".svg");
  await get("copy").events.click();
  assert.equal(get("copy-status").textContent, "Copied");
  const shell = spawnSync("sh", ["-c", "set -- " + copied + "; printf '%s\\n' \"$#\" \"$1\" \"$2\""], {encoding:"utf8"});
  assert.equal(shell.stdout, "2\n--theme=Élan d'Or\n--mode=" + mode + "\n");
}
assert.equal(get("selected").children.length, 2);
for (const card of [...grid(), ...get("selected").children]) {
  assert.equal(card.children[0].children[0].loading, "eager");
}
get("search").value = "Theme 0";
get("search").events.input();
assert.equal(grid().length, 1);
assert.equal(grid()[0].children.at(-1).disabled, true);
for (const method of ["resolve", "reject"]) {
  let complete;
  navigator.clipboard.writeText = () => new Promise((resolve, reject) => {
    complete = method === "resolve" ? resolve : reject;
  });
  grid()[0].children[0].events.click();
  const pendingCopy = get("copy").events.click();
  get("close-preview").events.click();
  assert.equal(get("preview").open, false);
  get("selected").children[0].children[0].events.click();
  complete();
  await pendingCopy;
  assert.equal(get("copy-status").textContent, "");
  assert.equal(get("argument").selected, undefined);
}
navigator.clipboard.writeText = async () => { throw new Error("Clipboard unavailable"); };
await get("copy").events.click();
assert.equal(get("argument").selected, true);
assert.equal(get("copy-status").textContent, "Copy the selected argument.");
const previewButton = grid()[0].children[0];
previewButton.children[0].onerror();
assert.equal(previewButton.children[0].hidden, true);
assert.equal(previewButton.children[1].hidden, false);
assert.match(previewButton.children[1].textContent, /Reload the gallery/);
get("preview-image").onerror();
assert.equal(get("preview-image").hidden, true);
assert.equal(get("preview-status").hidden, false);
assert.match(get("preview-status").textContent, /Reload the gallery/);
previewButton.events.click();
assert.equal(get("preview-image").hidden, false);
assert.equal(get("preview-status").hidden, true);
console.log("Gallery interaction, missing previews, POSIX quoting and clipboard races passed (DOM fixture)");
