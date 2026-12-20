import { lstatSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { Plugin } from "vite";
import seasons from "../crates/core/src/seasons.json" with { type: "json" };

// Include only catalogued JPEGs. Never glob the adjacent private video collection.
export function posterEntries(root: string) {
  const pack = join(root, "offline-intros");
  const covers = join(pack, "covers");
  for (const dir of [pack, covers]) {
    const stat = lstatSync(dir, { throwIfNoEntry: false });
    if (!stat) return [];
    if (!stat.isDirectory() || stat.isSymbolicLink())
      throw new Error("Invalid cover directory");
  }

  return seasons
    .flatMap(({ variants }) => variants)
    .flatMap(({ sha256, video }) => {
      if (!/^[\w-]{11}$/.test(video) || !/^[a-f0-9]{64}$/.test(sha256))
        throw new Error("Invalid cover identifier");
      const file = join(covers, video + ".jpg");
      const stat = lstatSync(file, { throwIfNoEntry: false });
      if (!stat) return [];
      if (
        !stat.isFile() ||
        stat.isSymbolicLink() ||
        stat.size > 512 * 1024 ||
        stat.size < 5
      )
        throw new Error("Invalid cover file: " + video);
      const bytes = readFileSync(file);
      if (
        bytes.readUIntBE(0, 3) !== 0xffd8ff ||
        bytes.readUInt16BE(bytes.length - 2) !== 0xffd9
      )
        throw new Error("Invalid JPEG: " + video);
      return [{ sha256, video }];
    });
}

// Vite emits fingerprinted files in dist. Tauri embeds dist in the Windows EXE.
export function seasonCovers(): Plugin {
  const name = "virtual:season-covers";
  return {
    name: "season-covers",
    resolveId(id) {
      if (id === name) return "\0" + name;
    },
    load(id) {
      if (id !== "\0" + name) return;
      const entries = posterEntries(process.cwd());
      const imports = entries.map(
        ({ video }, i) =>
          `import p${i} from "/offline-intros/covers/${video}.jpg?url&no-inline";`,
      );
      const pairs = entries.map(({ sha256 }, i) => `"${sha256}": p${i}`);
      return imports.join("\n") + "\nexport default {" + pairs.join(",") + "};";
    },
  };
}
