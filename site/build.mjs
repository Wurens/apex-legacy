import { readFile, writeFile, mkdir, rename } from "node:fs/promises";
import { createHash, randomUUID } from "node:crypto";
import { fileURLToPath } from "node:url";
import { resolve, dirname, join } from "node:path";
import { render } from "./render.mjs";
import assert from "node:assert/strict";
const src = dirname(fileURLToPath(import.meta.url)),
  root = resolve(src, ".."),
  artifacts = join(root, "artifacts");
const folder = join(artifacts, "site");
const target = join(artifacts, "site-stage-" + randomUUID());
const json = async (name) =>
  JSON.parse(await readFile(join(root, name), "utf8"));
const { version } = await json("package.json");
assert.match(version, /^\d+\.\d+\.\d+$/);
const catalog = await json("crates/core/src/seasons.json");
const videos = catalog.flatMap((row) => row.variants);
assert.equal(videos.length, 28);
assert.ok(videos.every((v) => /^[\w-]{11}$/.test(v.video)));
const manifest = (await readFile(join(artifacts, "SHA256SUMS.txt"), "utf8"))
  .trim()
  .split(/\r?\n/);
const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");
const write = async (name, bytes) => {
  assert.ok(Buffer.byteLength(bytes) < 25 * 1024 * 1024, name);
  await mkdir(dirname(join(target, name)), { recursive: true });
  await writeFile(join(target, name), bytes, { flag: "wx" });
};
const releases = [];
for (const [original, filename] of [
  [`Apex Legacy_${version}_x64-setup.exe`, `Apex-Legacy-${version}-setup.exe`],
  [
    `Apex-Legacy-${version}-windows-x64.zip`,
    `Apex-Legacy-${version}-windows-x64.zip`,
  ],
]) {
  const bytes = await readFile(join(artifacts, original));
  const sha = hash(bytes);
  assert.ok(
    manifest.includes(sha + "  " + original),
    "Build hash mismatch: " + original,
  );
  await write(filename, bytes);
  releases.push({ filename, sha, size: bytes.length / 1024 / 1024 });
}
await write(
  "SHA256SUMS.txt",
  releases.map((r) => r.sha + "  " + r.filename).join("\n") + "\n",
);
for (const name of [
  "client.js",
  "style.css",
  "assets/horizon.webp",
  "assets/seasons.webp",
  "_headers",
  ...["oswald", "manrope"].flatMap((f) =>
    [
      "-LICENSE.txt",
      "-latin-wght-normal.woff2",
      "-cyrillic-wght-normal.woff2",
    ].map((s) => "fonts/" + f + s),
  ),
])
  await write(name, await readFile(join(src, name)));
await write("logo.svg", await readFile(join(root, "public/logo.svg")));
for (const lang of ["ru", "en"]) {
  const html = render(lang, catalog, releases, version);
  assert.ok(!/undefined|with-intros|[A-Z]:\\|offline-intros/i.test(html));
  await write(lang === "ru" ? "index.html" : "en.html", html);
}
await mkdir(join(root, ".test-data"), { recursive: true });
try {
  await rename(
    folder,
    join(root, ".test-data", "previous-site-" + randomUUID()),
  );
} catch (e) {
  if (e.code !== "ENOENT") throw e;
}
await rename(target, folder);
console.log("Site built in artifacts/site");
