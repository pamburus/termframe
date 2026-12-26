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
  showModal() { this.open = true; }
  select() { this.selected = true; }
}
const elements = new Map();
const get = id => {
  if (!elements.has(id)) elements.set(id, new Element());
  return elements.get(id);
};
const grid = () => get("grid").children;
globalThis.document = {createElement: () => new Element(), getElementById: get,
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
globalThis.fetch = async () => ({ok: true, json: async () => catalog});
let copied;
Object.defineProperty(globalThis, "navigator", {value: {clipboard: {writeText: async value => { copied = value; }}}});
await import("data:text/javascript;base64," + fs.readFileSync(new URL("./gallery.js", import.meta.url)).toString("base64"));
assert.equal(grid().length, 24);
assert.equal(grid()[0].children[0].children[0].loading, "lazy");
const name = () => grid()[0].children[0].children[1].textContent;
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
  grid()[0].children[1].events.click();
  grid()[0].children[0].events.click();
  assert.equal(get("preview").open, true);
  assert.equal(get("preview-image").src, mode + ".svg");
  await get("copy").events.click();
  assert.equal(get("copy-status").textContent, "Copied");
  const shell = spawnSync("sh", ["-c", "set -- " + copied + "; printf '%s\\n' \"$#\" \"$1\" \"$2\""], {encoding:"utf8"});
  assert.equal(shell.stdout, "2\n--theme=Élan d'Or\n--mode=" + mode + "\n");
}
assert.equal(get("selected").children.length, 2);
get("search").value = "Theme 0";
get("search").events.input();
assert.equal(grid().length, 1);
assert.equal(grid()[0].children[1].disabled, true);
for (const method of ["resolve", "reject"]) {
  let complete;
  navigator.clipboard.writeText = () => new Promise((resolve, reject) => {
    complete = method === "resolve" ? resolve : reject;
  });
  grid()[0].children[0].events.click();
  const pendingCopy = get("copy").events.click();
  get("preview").open = false;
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
assert.equal(previewButton.children[2].hidden, false);
assert.match(previewButton.children[2].textContent, /Reload the gallery/);
get("preview-image").onerror();
assert.equal(get("preview-image").hidden, true);
assert.equal(get("preview-status").hidden, false);
assert.match(get("preview-status").textContent, /Reload the gallery/);
previewButton.events.click();
assert.equal(get("preview-image").hidden, false);
assert.equal(get("preview-status").hidden, true);
console.log("Gallery interaction, missing previews, POSIX quoting and clipboard races passed (DOM fixture)");
