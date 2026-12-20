import { fireEvent, render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { posterEntries } from "../scripts/season-covers";
import seasons from "../crates/core/src/seasons.json";
import covers from "virtual:season-covers";
import { Poster } from "./Posters";

describe("built-in season covers", () => {
  it("only imports bounded catalog JPEGs and leaves the private pack optional", () => {
    const temp = resolve(".test-data");
    mkdirSync(temp, { recursive: true });
    const root = mkdtempSync(join(temp, "poster-build-"));
    try {
      expect(posterEntries(root)).toEqual([]);
      const dir = join(root, "offline-intros", "covers");
      mkdirSync(dir, { recursive: true });
      const { video, sha256 } = seasons[22].variants[0];
      const file = join(dir, video + ".jpg");
      const sample = Uint8Array.from([255, 216, 255, 0, 255, 217]);
      writeFileSync(join(dir, "other.jpg"), sample);
      writeFileSync(join(dir, "respawn_22.bik"), sample);
      expect(posterEntries(root)).toEqual([]);
      writeFileSync(file, "invalid header");
      expect(() => posterEntries(root)).toThrow(/JPEG/);
      writeFileSync(file, new Uint8Array(512 * 1024 + 1));
      expect(() => posterEntries(root)).toThrow(/Invalid cover/);
      writeFileSync(file, sample);
      expect(posterEntries(root)).toEqual([{ video, sha256 }]);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  it("maps each supplied variant to a bundled image without needing the desktop bridge", () => {
    const entries = posterEntries(process.cwd());
    expect(Object.keys(covers)).toHaveLength(entries.length);
    for (const { sha256, video } of entries) {
      expect(covers[sha256]).toContain(video + ".jpg");
      expect(covers[sha256]).not.toMatch(/^https?:/);
    }
    const { container, rerender } = render(
      <Poster season={22} id={seasons[22].variants[0].sha256} />,
    );
    const image = container.querySelector("img")!;
    expect(image).toHaveAttribute("src");
    fireEvent.error(image);
    expect(container.querySelector("img")).toHaveClass("collection-art");
    rerender(<Poster season={1} />);
    expect(container.querySelector("img")).toHaveClass("collection-art");
  });
});
