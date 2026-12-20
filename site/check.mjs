import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createHash } from "node:crypto";
import { JSDOM } from "jsdom";
const load = (name) =>
  readFile(new URL("../artifacts/site/" + name, import.meta.url));
const script = (await load("client.js")).toString();
const sums = (await load("SHA256SUMS.txt")).toString().trim().split("\n");
assert.equal(sums.length, 2);
for (const [file, lang] of [
  ["index.html", "ru"],
  ["en.html", "en"],
]) {
  const dom = new JSDOM(await load(file), {
    url: "https://preview.invalid/" + file,
    runScripts: "outside-only",
  });
  const { window } = dom;
  const doc = window.document;
  const $ = (selector) => doc.querySelector(selector);
  const all = (selector) => [...doc.querySelectorAll(selector)];
  window.HTMLDialogElement.prototype.showModal = function () {
    this.open = true;
  };
  window.HTMLDialogElement.prototype.close = function () {
    this.open = false;
    this.dispatchEvent(new window.Event("close"));
  };
  window.eval(script);
  assert.equal(doc.documentElement.lang, lang);
  assert.equal($(".languages [aria-current]").lang, lang);
  assert.equal(all(".video-row").length, 29);
  assert.equal(all(".poster").length, 4);
  assert.ok($("details summary"));
  assert.equal($("iframe"), null);
  $("#menu").click();
  assert.equal($("#menu").getAttribute("aria-expanded"), "true");
  $("#expand").click();
  assert.equal($("#catalog").hidden, false);
  const search = (q) => {
    const input = $("input[type=search]");
    input.value = q;
    input.dispatchEvent(new window.Event("input"));
    return all(".video-row").filter((el) => !el.hidden);
  };
  assert.equal(search("4")[0].dataset.season, "0");
  assert.equal(search("08").length, 2);
  assert.equal(search("100").length, 0);
  const rows = search("#22");
  assert.equal(rows.length, 1);
  assert.match(rows[0].dataset.title, /Shockwave/);
  rows[0].click();
  assert.ok($("#player").open);
  assert.ok(
    $("iframe").src.startsWith(
      "https://www.youtube-nocookie.com/embed/" + rows[0].dataset.video + "?",
    ),
  );
  $("#player .close").click();
  assert.equal($("iframe"), null);
  for (const step of all(".step")) {
    step.click();
    assert.equal(step.getAttribute("aria-pressed"), "true");
    assert.equal(all(".stage>div").filter((el) => !el.hidden).length, 1);
    assert.equal(all(".stage>div")[step.dataset.step].hidden, false);
  }
  $("[data-download]").click();
  assert.ok($("#release").open);
  assert.equal(all("a[download]").length, 2);
  for (const link of all("a[download]")) {
    const name = link.getAttribute("href").slice(2);
    assert.match(
      name,
      /^Apex-Legacy-\d+\.\d+\.\d+-(setup\.exe|windows-x64\.zip)$/,
    );
    const hash = createHash("sha256")
      .update(await load(name))
      .digest("hex");
    assert.ok(sums.includes(hash + "  " + name));
  }
  dom.window.close();
  console.log(file + " OK");
}
