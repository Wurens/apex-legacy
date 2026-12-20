import fs from "node:fs";
import path from "node:path";

const cargo = JSON.parse(
  fs.readFileSync(".tools/cargo-metadata.json", "utf8").replace(/^\uFEFF/, ""),
);
const npm = JSON.parse(fs.readFileSync("package-lock.json", "utf8"));
const rows = new Map();
const licenses = [fs.readFileSync("site/fonts/oswald-LICENSE.txt", "utf8")];
function licenseFiles(directory, label) {
  if (!fs.existsSync(directory)) return;
  for (const file of fs.readdirSync(directory)) {
    if (/^(licen[cs]e|copying|notice)([-._].*)?$/i.test(file)) {
      const location = path.join(directory, file);
      const stat = fs.statSync(location);
      if (stat.isFile() && stat.size < 256 * 1024)
        licenses.push(
          `\n${"=".repeat(80)}\n${label} — ${file}\n${"=".repeat(80)}\n${fs.readFileSync(location, "utf8")}\n`,
        );
    }
  }
}
for (const item of cargo.packages) {
  if (!item.source) continue;
  rows.set(`Rust/${item.name}/${item.version}`, [
    "Rust",
    item.name,
    item.version,
    item.license ?? "See upstream license",
  ]);
  licenseFiles(
    path.dirname(item.manifest_path),
    `${item.name} ${item.version}`,
  );
}
for (const [location, item] of Object.entries(npm.packages)) {
  if (!location) continue;
  const name = location.split("node_modules/").at(-1);
  rows.set(`npm/${name}/${item.version}`, [
    "npm",
    name,
    item.version,
    item.license ?? "See upstream license",
  ]);
  licenseFiles(location, `${name} ${item.version}`);
}
const lines = [...rows.values()]
  .sort((a, b) => a.join("/").localeCompare(b.join("/")))
  .map(
    (row) =>
      `| ${row.map((value) => String(value).replaceAll("|", "\\|")).join(" | ")} |`,
  );
fs.writeFileSync(
  "THIRD_PARTY_NOTICES.md",
  "# Third-party dependency inventory\n\nGenerated from Cargo.lock / cargo metadata and package-lock.json. Includes development and platform-specific dependencies. The project itself has no license selected yet. Dependency licenses remain in effect. Full available license/notice texts are collected in artifacts/THIRD_PARTY_LICENSES.txt for local distribution review. This inventory does not grant rights to game assets.\n\n| Ecosystem | Package | Version | Declared license |\n| --- | --- | --- | --- |\n" +
    lines.join("\n") +
    "\n",
);
fs.mkdirSync("artifacts", { recursive: true });
fs.writeFileSync(
  "THIRD_PARTY_LICENSES.txt",
  (
    "Third-party notices collected from installed upstream packages. No game resources included.\n" +
    licenses.join("\n")
  )
    .replaceAll("\r\n", "\n")
    .replace(/[ \t]+$/gm, "")
    .trimEnd() + "\n",
);
fs.copyFileSync(
  "THIRD_PARTY_LICENSES.txt",
  "artifacts/THIRD_PARTY_LICENSES.txt",
);
console.log(
  `Inventoried ${rows.size} dependencies; collected ${licenses.length} license/notice files.`,
);
