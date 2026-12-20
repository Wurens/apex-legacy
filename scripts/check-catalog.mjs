// Optional developer check. Only public metadata is requested, never media or local user data.
import { readFile } from "node:fs/promises";
import assert from "node:assert/strict";

const catalog = JSON.parse(
  await readFile(
    new URL("../crates/core/src/seasons.json", import.meta.url),
    "utf8",
  ),
);
const listing = new URL(
  "https://cloud-api.yandex.net/v1/disk/public/resources",
);
listing.search = new URLSearchParams({
  public_key: "https://disk.yandex.com/d/D6Me1SRZ-2V_Hg",
  path: "/Intro/original",
  limit: "100",
  fields:
    "_embedded.total,_embedded.items.name,_embedded.items.sha256,_embedded.items.size",
});
async function getMetadata(url) {
  const response = await fetch(url, { signal: AbortSignal.timeout(15000) });
  if (!response.ok) throw new Error(`${url.hostname}: HTTP ${response.status}`);
  return response.json();
}

const { _embedded: archive } = await getMetadata(listing);
assert.equal(archive.items.length, archive.total, "Incomplete listing");
const remote = new Map(
  archive.items
    .filter((item) => /\.bik$/i.test(item.name))
    .map((item) => [item.name, item]),
);
const problems = [];
let verified = 0;
for (const { season, variants } of catalog) {
  for (const { file, sha256, size, video } of variants) {
    try {
      const item = remote.get(file);
      assert.ok(item, "File missing from source");
      remote.delete(file);
      assert.equal(item.size, size, "Size changed");
      assert.equal(item.sha256, sha256, "SHA-256 changed");
      const endpoint = new URL("https://www.youtube.com/oembed");
      endpoint.search = new URLSearchParams({
        format: "json",
        url: `https://www.youtube.com/watch?v=${video}`,
      });
      const { title } = await getMetadata(endpoint);
      assert.ok(title.includes(`[Season ${season}]`), "Season mismatch");
      assert.equal(
        title.includes("Panic Button"),
        file.endsWith("pb.bik"),
        "Variant mismatch",
      );
      verified++;
    } catch (error) {
      problems.push(`${file}: ${error.message}`);
    }
  }
}
for (const name of remote.keys()) problems.push(`Unlisted file: ${name}`);
console.log(
  `Matched ${verified} catalog entries with archive metadata and YouTube titles.`,
);
if (problems.length) {
  console.error(problems.join("\n"));
  process.exitCode = 1;
}
