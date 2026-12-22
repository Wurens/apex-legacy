import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { previewStore } from "./preview-store";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";
import { emptySnapshot } from "./api";
import { dictionaries, errorMessage } from "./i18n";
import { filterIntros } from "./library-model";
import type { Snapshot } from "./types";
import catalog from "../crates/core/src/seasons.json";

const api = vi.hoisted(() => ({ command: vi.fn() }));
vi.mock("./preview-store", () => ({ previewStore: vi.fn(async () => null) }));
vi.mock("./api", async () => ({
  ...(await vi.importActual<typeof import("./api")>("./api")),
  desktop: true,
  command: api.command,
}));
let state: Snapshot;
beforeEach(() => {
  state = structuredClone(emptySnapshot);
  api.command.mockReset();
  vi.mocked(previewStore).mockReset().mockResolvedValue(null);
  api.command.mockImplementation(async (name: string) =>
    name === "snapshot" ? state : null,
  );
  HTMLDialogElement.prototype.showModal = function () {
    this.setAttribute("open", "");
  };
  HTMLDialogElement.prototype.close = function () {
    this.removeAttribute("open");
  };
});
const intro = {
  id: "a".repeat(64),
  title: "Shockwave",
  season: 22,
  size: 1024,
  imported_at: 20,
  cover: null,
  available: true,
};
describe("manual pack journal", () => {
  const start = {
    revision: 0,
    baseline: null,
    recorded: 0,
    total: null,
    remaining: null,
    history: [],
  };
  const recorded = {
    ...start,
    revision: 1,
    recorded: 10,
    history: [{ created_at: 123, action: { kind: "add", count: 10 } }],
  };
  const known = {
    ...recorded,
    revision: 2,
    baseline: 340,
    total: 350,
    remaining: 150,
  };
  const t = dictionaries.ru;
  async function open(data: typeof start | typeof recorded | typeof known) {
    api.command.mockResolvedValueOnce(state).mockResolvedValueOnce(data);
    render(<App />);
    await screen.findByTestId("overview");
    fireEvent.click(
      screen.getByRole("button", {
        name: dictionaries[state.settings.language].packs,
      }),
    );
    await screen.findByText("+1");
  }
  it("tracks without a game path and keeps earlier openings separate", async () => {
    await open(start);
    expect(screen.queryByRole("progressbar")).toBeNull();
    api.command.mockResolvedValueOnce(recorded);
    fireEvent.click(screen.getByText("+10"));
    expect(api.command).toHaveBeenLastCalledWith("pack_tracker", {
      revision: 0,
      action: { kind: "add", count: 10 },
    });
    await screen.findByText("10");
    expect(screen.queryByRole("progressbar")).toBeNull();
    fireEvent.click(screen.getByText(t.packsSet));
    const input = screen.getByRole("spinbutton", { name: t.packsBase });
    fireEvent.change(input, { target: { value: "500" } });
    expect(screen.getByText(t.packsSave)).toBeDisabled();
    fireEvent.change(input, { target: { value: "340" } });
    api.command.mockResolvedValueOnce(known);
    fireEvent.click(screen.getByText(t.packsSave));
    expect(await screen.findByRole("progressbar")).toHaveValue(350);
    expect(screen.getByText("150")).toBeInTheDocument();
    expect(api.command).toHaveBeenLastCalledWith("pack_tracker", {
      revision: 1,
      action: { kind: "baseline", count: 340 },
    });
  });
  it("waits for confirmation and supports undo after a drop", async () => {
    await open(known);
    fireEvent.click(screen.getByText(t.packsShards));
    fireEvent.click(screen.getByText(t.cancel));
    expect(api.command).toHaveBeenCalledTimes(2);
    fireEvent.click(screen.getByText(t.packsShards));
    api.command.mockResolvedValueOnce({
      ...known,
      revision: 3,
      baseline: 0,
      recorded: 0,
      total: 0,
      remaining: 500,
    });
    fireEvent.click(screen.getByText(t.packsRestart));
    await screen.findByText("500");
    expect(api.command).toHaveBeenLastCalledWith("pack_tracker", {
      revision: 2,
      action: { kind: "shards" },
    });
    api.command.mockResolvedValueOnce({ ...known, revision: 4 });
    fireEvent.click(screen.getByText(t.packsUndo));
    await screen.findByText("150");
    expect(api.command).toHaveBeenLastCalledWith("pack_tracker", {
      revision: 3,
      action: { kind: "undo" },
    });
  });
  it("validates batch counts and reloads after conflicts without replaying the action", async () => {
    state.settings.language = "en";
    const en = dictionaries.en;
    await open(recorded);
    const input = screen.getByRole("spinbutton", { name: en.packsAmount });
    for (const value of ["0", "501", "2.5", "-1"]) {
      fireEvent.change(input, { target: { value } });
      expect(screen.getByText(en.packsAdd)).toBeDisabled();
    }
    fireEvent.change(input, { target: { value: "42" } });
    api.command.mockRejectedValueOnce({ code: "packs_changed" });
    fireEvent.click(screen.getByText(en.packsAdd));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      en.errors.packs_changed,
    );
    expect(api.command).toHaveBeenLastCalledWith("pack_tracker", {
      revision: 1,
      action: { kind: "add", count: 42 },
    });
    api.command.mockResolvedValueOnce(known);
    fireEvent.click(within(screen.getByRole("alert")).getByRole("button"));
    await screen.findByText("150");
    expect(api.command).toHaveBeenLastCalledWith("pack_tracker", {
      revision: null,
      action: null,
    });
  });
});
describe("season catalog", () => {
  const hash = catalog[22].variants[0].sha256;
  it("opens the right preview from the card artwork without installing", async () => {
    state.current_hash = hash;
    state.settings.game = { media_dir: "C:\\fixture", platform: "manual" };
    render(<App />);
    const home = await screen.findByTestId("overview");
    expect(home.querySelectorAll("img")).toHaveLength(5);
    fireEvent.click(screen.getByRole("button", { name: "Сезоны" }));
    const cards = screen.getAllByRole("article");
    for (const card of cards)
      expect(card.querySelector(".season-art img")).toHaveAttribute("src");
    fireEvent.click(
      screen.getByRole("button", { name: "Смотреть · Shockwave" }),
    );
    await waitFor(() => expect(previewStore).toHaveBeenCalledWith(hash));
    expect(api.command.mock.calls.map(([name]) => name)).toEqual(["snapshot"]);
  });
  it("opens a shelf preview before asking to install the exact bundled variant", async () => {
    const other = catalog[7].variants[0].sha256;
    state.settings.game = { media_dir: "C:\\fixture", platform: "manual" };
    state.current_hash = hash;
    state.bundled = [hash, other];
    state.running = false;
    render(<App />);
    const home = within(await screen.findByTestId("overview"));
    expect(
      home.getByRole("button", { name: "Смотреть · Shockwave" }),
    ).toBeEnabled();
    expect(document.querySelector("iframe")).toBeNull();
    fireEvent.click(home.getByRole("button", { name: /Ascension/ }));
    expect(await screen.findByText("Сезон 7 · Ascension")).toBeInTheDocument();
    fireEvent.click(screen.getByText(dictionaries.ru.chooseSeason));
    expect(screen.getByText(dictionaries.ru.confirm)).toBeDisabled();
    expect(api.command).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByText(dictionaries.ru.confirm));
    await waitFor(() =>
      expect(api.command).toHaveBeenCalledWith("install_intro", {
        id: other,
        bundled: true,
        acknowledged: true,
      }),
    );
  });
  it("restricts the overview restore shortcut to a different file in the same folder", async () => {
    const media_dir = "C:\\fixture";
    state.settings.game = { media_dir, platform: "manual" };
    state.current_hash = hash;
    state.running = false;
    const previous = {
      media_dir,
      sha256: catalog[7].variants[0].sha256,
      size: 1234,
      id: "prior",
      created_at: 10,
      origin: "unknown" as const,
    };
    state.backups = [
      { ...previous, id: "other", media_dir: "C:\\other" },
      { ...previous, id: "same", sha256: hash },
      previous,
    ];
    render(<App />);
    const home = within(await screen.findByTestId("overview"));
    fireEvent.click(
      home.getByRole("button", { name: dictionaries.ru.restore }),
    );
    expect(screen.getByText(dictionaries.ru.confirm)).toBeDisabled();
    expect(api.command).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByText(dictionaries.ru.confirm));
    await waitFor(() =>
      expect(api.command).toHaveBeenCalledWith(
        "restore_backup",
        expect.objectContaining({ id: "prior" }),
      ),
    );
  });
  it("stars a single variant, combines favorites with search and removes it", async () => {
    await showCatalog();
    const key = catalog[8].variants.find((v) =>
      v.file.endsWith("pb.bik"),
    )!.sha256;
    const name = "Mayhem · Panic Button";
    api.command.mockResolvedValueOnce([key]);
    fireEvent.change(screen.getByLabelText(dictionaries.ru.catalogSearch), {
      target: { value: "8" },
    });
    const card = within(screen.getByRole("article", { name }));
    fireEvent.click(card.getByTitle(dictionaries.ru.favorite));
    expect(api.command).toHaveBeenLastCalledWith("set_favorite", {
      key,
      enabled: true,
    });
    fireEvent.click(await screen.findByText("Избранное · 1"));
    expect(screen.getAllByRole("article")).toHaveLength(1);
    expect(screen.getByRole("article")).toHaveAccessibleName(name);
    api.command.mockResolvedValueOnce([]);
    fireEvent.click(card.getByTitle(dictionaries.ru.unfavorite));
    expect(
      await screen.findByText(dictionaries.ru.favoritesEmpty),
    ).toBeInTheDocument();
    expect(api.command).toHaveBeenLastCalledWith("set_favorite", {
      key,
      enabled: false,
    });
  });
  it("picks only another visible offline favorite and waits for confirmation", async () => {
    const other = catalog[7].variants[0].sha256;
    state.settings.game = { media_dir: "C:\\fixture", platform: "manual" };
    state.bundled = [hash, other, catalog[12].variants[0].sha256];
    state.current_hash = other;
    state.running = false;
    state.settings.favorites = [hash, other, catalog[15].variants[0].sha256];
    await showCatalog();
    fireEvent.click(screen.getByText("Избранное · 3"));
    fireEvent.click(screen.getByText("Случайная заставка · 1"));
    expect(screen.getByText("Сезон 22 · Shockwave")).toBeInTheDocument();
    expect(screen.getByText(dictionaries.ru.confirm)).toBeDisabled();
    expect(api.command).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByText(dictionaries.ru.confirm));
    await waitFor(() =>
      expect(api.command).toHaveBeenCalledWith("install_intro", {
        id: hash,
        bundled: true,
        acknowledged: true,
      }),
    );
    expect(api.command.mock.calls.map(([name]) => name)).toEqual([
      "snapshot",
      "install_intro",
      "snapshot",
    ]);
  });
  it("excludes missing and active intros from the random pick", async () => {
    state.settings.game = { media_dir: "C:\\fixture", platform: "manual" };
    state.running = false;
    state.current_hash = hash;
    state.bundled = [hash];
    state.intros = [
      { ...intro, id: catalog[7].variants[0].sha256, available: false },
    ];
    await showCatalog();
    expect(screen.getByText("Случайная заставка · 0")).toBeDisabled();
    expect(screen.getByText(dictionaries.ru.shuffleEmpty)).toBeInTheDocument();
  });
  it("shows included intros first and sends only the bundled hash after confirmation", async () => {
    state.settings.game = { media_dir: "C:\\fixture", platform: "manual" };
    state.bundled = [hash];
    state.running = false;
    render(<App />);
    fireEvent.click(await screen.findByText(dictionaries.ru.packChoose));
    expect(screen.getAllByRole("article")[0]).toHaveAccessibleName("Shockwave");
    fireEvent.change(screen.getByLabelText(dictionaries.ru.filterLabel), {
      target: { value: "pack" },
    });
    const card = within(screen.getByRole("article"));
    expect(card.getByText(dictionaries.ru.inPack)).toBeInTheDocument();
    fireEvent.click(card.getByText(dictionaries.ru.chooseSeason));
    expect(screen.getByText(dictionaries.ru.confirm)).toBeDisabled();
    expect(api.command).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByText(dictionaries.ru.confirm));
    await waitFor(() =>
      expect(api.command).toHaveBeenCalledWith("install_intro", {
        id: hash,
        bundled: true,
        acknowledged: true,
      }),
    );
    expect(api.command.mock.calls.map(([name]) => name)).toEqual([
      "snapshot",
      "install_intro",
      "snapshot",
    ]);
  });
  it("skips bundled variants in the download queue", async () => {
    state.bundled = [hash];
    await showCatalog();
    fireEvent.click(screen.getByRole("button", { name: /Скачать остальные/ }));
    await screen.findByText(dictionaries.ru.catalogReport);
    const queued = api.command.mock.calls.filter(
      ([name]) => name === "download_season",
    );
    expect(queued).toHaveLength(27);
    expect(queued.map(([, args]) => args.expected)).not.toContain(hash);
  });
  async function showCatalog() {
    render(<App />);
    await screen.findByTestId("overview");
    fireEvent.click(screen.getByRole("button", { name: "Сезоны" }));
  }
  it("recognizes the current intro by hash without adding a library file", async () => {
    state.settings.game = { media_dir: "C:\\fixture", platform: "manual" };
    state.current_hash = hash;
    render(<App />);
    expect(await screen.findByText("Shockwave")).toBeInTheDocument();
    expect(screen.getByText(dictionaries.ru.catalogMatch)).toBeInTheDocument();
    expect(state.intros).toHaveLength(0);
  });
  it("embeds the selected video only on demand and keeps the compilation separate", async () => {
    await showCatalog();
    expect(screen.getAllByRole("article")).toHaveLength(34);
    expect(screen.getAllByRole("button", { name: "Смотреть" })).toHaveLength(
      28,
    );
    expect(
      screen.getAllByRole("button", { name: dictionaries.ru.chooseSeason }),
    ).toHaveLength(34);
    expect(document.querySelector("iframe")).toBeNull();
    const search = screen.getByLabelText(dictionaries.ru.catalogSearch);
    fireEvent.change(search, { target: { value: "S22" } });
    expect(screen.getAllByRole("article")).toHaveLength(1);
    fireEvent.click(screen.getByText("Смотреть"));
    expect(await screen.findByTitle("Shockwave")).toHaveAttribute(
      "src",
      expect.stringContaining(
        "https://www.youtube-nocookie.com/embed/WKz9VfIK_dM?",
      ),
    );
    expect(previewStore).toHaveBeenCalledWith(hash);
    fireEvent.click(screen.getByLabelText(dictionaries.ru.close));
    expect(document.querySelector("iframe")).toBeNull();
    fireEvent.change(search, { target: { value: "Panic Button" } });
    expect(screen.getAllByRole("article")).toHaveLength(2);
    fireEvent.change(search, { target: { value: "4" } });
    expect(screen.getByText("Assimilation")).toBeInTheDocument();
    fireEvent.click(screen.getByText(dictionaries.ru.catalogCompilation));
    expect(await screen.findByTitle("Assimilation")).toHaveAttribute(
      "src",
      expect.stringContaining("/embed/Cz6viv1f9VA?"),
    );
    expect(api.command).toHaveBeenCalledTimes(1);
  });
  it("requires a local hash match and acknowledgement even for a catalog entry", async () => {
    state.settings.game = { media_dir: "C:\\fixture", platform: "steam" };
    state.running = false;
    state.intros = [intro, { ...intro, id: hash, title: "renamed" }];
    await showCatalog();
    fireEvent.change(screen.getByLabelText(dictionaries.ru.filterLabel), {
      target: { value: "local" },
    });
    expect(screen.getAllByRole("article")).toHaveLength(1);
    fireEvent.click(screen.getByText(dictionaries.ru.chooseSeason));
    expect(screen.getByText("Подтвердить")).toBeDisabled();
    expect(api.command).toHaveBeenCalledTimes(1);
  });
  it("shows a saved MP4 without loading any remote iframe", async () => {
    const make = vi.fn(() => "blob:local");
    const revoke = vi.fn();
    const oldCreate = URL.createObjectURL,
      oldRevoke = URL.revokeObjectURL;
    URL.createObjectURL = make;
    URL.revokeObjectURL = revoke;
    try {
      vi.mocked(previewStore).mockResolvedValue(
        new Blob(["test"], { type: "video/mp4" }),
      );
      await showCatalog();
      fireEvent.click(
        within(screen.getByRole("article", { name: "Shockwave" })).getByText(
          "Смотреть",
        ),
      );
      await screen.findByText(dictionaries.ru.offlinePreview);
      await waitFor(() =>
        expect(document.querySelector("video")).toHaveAttribute(
          "src",
          "blob:local",
        ),
      );
      expect(document.querySelector("iframe")).toBeNull();
      fireEvent.click(screen.getByLabelText(dictionaries.ru.close));
      expect(revoke).toHaveBeenCalledWith("blob:local");
    } finally {
      URL.createObjectURL = oldCreate;
      URL.revokeObjectURL = oldRevoke;
    }
  });
  it("fetches a missing file without a picker and installs only after confirmation", async () => {
    state.settings.game = { media_dir: "C:\\fixture", platform: "steam" };
    state.running = false;
    api.command.mockImplementation(async (name: string) => {
      if (name === "download_season") {
        const selected = { ...intro, id: hash };
        state = { ...state, intros: [selected] };
        return selected;
      }
      return state;
    });
    await showCatalog();
    fireEvent.click(
      within(screen.getByRole("article", { name: "Shockwave" })).getByText(
        dictionaries.ru.chooseSeason,
      ),
    );
    expect(await screen.findByText(dictionaries.ru.confirm)).toBeDisabled();
    expect(api.command).toHaveBeenCalledWith("download_season", {
      season: 22,
      expected: hash,
    });
    expect(api.command.mock.calls.map(([n]) => n)).toEqual([
      "snapshot",
      "download_season",
      "snapshot",
    ]);
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByText(dictionaries.ru.confirm));
    await waitFor(() =>
      expect(api.command).toHaveBeenCalledWith("install_intro", {
        id: hash,
        acknowledged: true,
      }),
    );
  });
  it("offers a local fallback after a failed download", async () => {
    state.settings.game = { media_dir: "C:\\fixture", platform: "manual" };
    state.running = false;
    api.command.mockImplementation(async (name: string) => {
      if (name === "download_season") throw { code: "archive" };
      return name === "snapshot" ? state : null;
    });
    await showCatalog();
    fireEvent.click(
      within(screen.getByRole("article", { name: "Shockwave" })).getByText(
        dictionaries.ru.chooseSeason,
      ),
    );
    const dialog = within(await screen.findByRole("dialog"));
    expect(dialog.getByRole("alert")).toHaveTextContent(
      dictionaries.ru.errors.archive,
    );
    fireEvent.click(dialog.getByText(dictionaries.ru.pickSeason));
    await waitFor(() =>
      expect(api.command).toHaveBeenCalledWith("prepare_season", {
        season: 22,
        expected: hash,
      }),
    );
  });
  it("queues only uncached variants and never installs during download all", async () => {
    state.intros = [{ ...intro, id: hash }];
    await showCatalog();
    fireEvent.click(screen.getByRole("button", { name: /Скачать все/ }));
    await screen.findByText(dictionaries.ru.catalogReport);
    const downloads = api.command.mock.calls.filter(
      ([name]) => name === "download_season",
    );
    expect(downloads).toHaveLength(27);
    expect(downloads.map(([, args]) => args.expected)).not.toContain(hash);
    expect(downloads.filter(([, args]) => args.season === 8)).toHaveLength(2);
    expect(
      api.command.mock.calls.some(([name]) => name === "install_intro"),
    ).toBe(false);
  });
  it("cancels the remaining queue after the current file", async () => {
    let done!: () => void;
    const pending = new Promise<void>((resolve) => {
      done = resolve;
    });
    api.command.mockImplementation(async (name: string) =>
      name === "snapshot" ? state : pending,
    );
    await showCatalog();
    fireEvent.click(screen.getByRole("button", { name: /Скачать все/ }));
    fireEvent.click(await screen.findByText(dictionaries.ru.stopQueue));
    done();
    await screen.findByText(dictionaries.ru.catalogReport);
    expect(api.command.mock.calls.map(([name]) => name)).toEqual([
      "snapshot",
      "download_season",
      "snapshot",
    ]);
  });
  it("never fetches an unlisted intro and stops if the game starts during download", async () => {
    state.settings.game = { media_dir: "C:\\fixture", platform: "manual" };
    state.running = false;
    api.command.mockImplementation(async (name: string) => {
      if (name === "download_season") {
        const selected = { ...intro, id: hash };
        state = { ...state, running: true, intros: [selected] };
        return selected;
      }
      return state;
    });
    await showCatalog();
    fireEvent.click(
      within(screen.getByRole("article", { name: "Assimilation" })).getByText(
        dictionaries.ru.chooseSeason,
      ),
    );
    expect(screen.getByText(dictionaries.ru.pickEarlyHint)).toBeInTheDocument();
    expect(api.command).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByText(dictionaries.ru.cancel));
    fireEvent.click(
      within(screen.getByRole("article", { name: "Shockwave" })).getByText(
        dictionaries.ru.chooseSeason,
      ),
    );
    expect(
      await screen.findByText(dictionaries.ru.recheckSelection),
    ).toBeInTheDocument();
    expect(screen.queryByText(dictionaries.ru.confirm)).not.toBeInTheDocument();
  });
  it("prevents selection while the game runs, but allows playback", async () => {
    state.running = true;
    await showCatalog();
    const card = within(screen.getByRole("article", { name: "Cipher" }));
    expect(card.getByText(dictionaries.ru.chooseSeason)).toBeDisabled();
    expect(card.getByText(dictionaries.ru.catalogWatch)).toBeEnabled();
  });
  it("reports partial imports and does not send paths from the UI", async () => {
    api.command.mockImplementation(async (name: string) =>
      name === "snapshot"
        ? state
        : [
            { file: "ok.bik", error: null },
            { file: "other.bik", error: { code: "unrecognized" } },
          ],
    );
    await showCatalog();
    fireEvent.click(screen.getByText(dictionaries.ru.catalogImport));
    expect(await screen.findByText("Добавлено · 1 / 2")).toBeInTheDocument();
    expect(
      screen.getByText(dictionaries.ru.errors.unrecognized),
    ).toBeInTheDocument();
    expect(api.command).toHaveBeenCalledWith("import_catalog", undefined);
  });
  it("imports a collection through the native picker without sending any path", async () => {
    api.command.mockImplementation(async (name: string) =>
      name === "snapshot"
        ? state
        : [
            { file: "22/media/respawn.bik", title: "Shockwave", error: null },
            { file: "copy/respawn.bik", error: { code: "duplicate" } },
          ],
    );
    await showCatalog();
    fireEvent.click(screen.getByText(dictionaries.ru.catalogFolder));
    expect(await screen.findByText("Добавлено · 1 / 2")).toBeInTheDocument();
    expect(screen.getByText("22/media/respawn.bik")).toBeInTheDocument();
    expect(
      screen.getByText(`${dictionaries.ru.imported} · Shockwave`),
    ).toBeInTheDocument();
    expect(
      screen.getByText(dictionaries.ru.errors.duplicate),
    ).toBeInTheDocument();
    expect(
      api.command.mock.calls.filter(([name]) => name !== "snapshot"),
    ).toEqual([["import_catalog", { folder: true }]]);
  });
  it("distinguishes a cancelled folder picker from an empty collection", async () => {
    await showCatalog();
    const button = screen.getByText(dictionaries.ru.catalogFolder);
    fireEvent.click(button);
    await waitFor(() => expect(button).toBeEnabled());
    expect(screen.queryByRole("dialog")).toBeNull();
    api.command.mockResolvedValueOnce([]);
    fireEvent.click(button);
    expect(
      await screen.findByText(dictionaries.ru.catalogFolderEmpty),
    ).toBeInTheDocument();
  });
  it("disables importing while recovery is pending", async () => {
    state.pending = true;
    await showCatalog();
    expect(screen.getByText(dictionaries.ru.catalogImport)).toBeDisabled();
    expect(screen.getByText(dictionaries.ru.catalogFolder)).toBeDisabled();
  });
});
describe("GitHub update checks", () => {
  const t = dictionaries.ru;
  const next = { newer: true, preview: true, version: "0.10.0" };
  const installer = { size: 3000000, sha256: "b".repeat(64) };
  it("only requests setup on click and handles a native cancellation", async () => {
    state.settings.check_updates = true;
    api.command.mockImplementation(async (name: string) => {
      if (name === "snapshot") return state;
      if (name === "check_updates") return { ...next, installer };
      return false;
    });
    render(<App />);
    const button = await screen.findByRole("button", {
      name: /Скачать обновление/,
    });
    expect(api.command).toHaveBeenCalledTimes(2);
    fireEvent.click(button);
    expect(api.command).toHaveBeenLastCalledWith("download_update", {
      request: {
        version: next.version,
        preview: true,
        sha256: installer.sha256,
      },
    });
    expect(await screen.findByText(t.updateCancelled)).toBeInTheDocument();
    expect(api.command).toHaveBeenCalledTimes(3);
  });
  it("reports failed verification without launching anything and keeps the release link", async () => {
    api.command.mockImplementation(async (name: string) => {
      if (name === "snapshot") return state;
      if (name === "check_updates") return { ...next, installer };
      throw { code: "integrity" };
    });
    render(<App />);
    await screen.findByTestId("overview");
    fireEvent.click(screen.getByRole("button", { name: t.about }));
    fireEvent.click(screen.getByText(t.checkUpdates));
    fireEvent.click(
      await screen.findByRole("button", { name: /Скачать обновление/ }),
    );
    expect(await screen.findByText(t.errors.integrity)).toBeInTheDocument();
    expect(screen.getByText(t.viewReleases)).toBeInTheDocument();
    expect(api.command.mock.calls.map(([name]) => name)).toEqual([
      "snapshot",
      "check_updates",
      "download_update",
      "snapshot",
    ]);
  });
  it("never offers a downgrade even if an installer is attached", async () => {
    state.settings.check_updates = true;
    api.command.mockImplementation(async (name: string) =>
      name === "snapshot" ? state : { ...next, newer: false, installer },
    );
    render(<App />);
    await screen.findByTestId("overview");
    fireEvent.click(screen.getByRole("button", { name: t.about }));
    expect(
      await screen.findByText(/Более новых версий нет/),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Скачать обновление/)).toBeNull();
  });
  it("checks once, labels a preview and opens only the fixed releases link on request", async () => {
    state.settings.check_updates = true;
    api.command.mockImplementation(async (name: string) =>
      name === "snapshot" ? state : next,
    );
    render(<App />);
    const text = `${t.updateAvailable} 0.10.0 (${t.releasePreview})`;
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(api.command.mock.calls.map(([name]) => name)).toEqual([
      "snapshot",
      "check_updates",
    ]);
    fireEvent.click(screen.getByText(t.viewReleases));
    expect(api.command).toHaveBeenCalledWith("open_catalog_link", {
      key: "releases",
    });
    fireEvent.click(screen.getByRole("button", { name: t.close }));
    expect(screen.queryByText(text)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: t.about }));
    expect(screen.getByText(text)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: t.home }));
    expect(screen.queryByText(text)).toBeNull();
    expect(api.command).toHaveBeenCalledTimes(3);
  });
  it("supports manual checks in English with automatic checks off", async () => {
    state.settings.language = "en";
    render(<App />);
    await screen.findByTestId("overview");
    fireEvent.click(
      screen.getByRole("button", { name: dictionaries.en.about }),
    );
    expect(api.command).toHaveBeenCalledTimes(1);
    api.command.mockResolvedValueOnce({
      newer: false,
      version: "0.2.1",
      preview: false,
    });
    fireEvent.click(screen.getByText(dictionaries.en.checkUpdates));
    expect(
      await screen.findByText(`${dictionaries.en.noUpdate} 0.2.1`),
    ).toBeInTheDocument();
    expect(api.command).toHaveBeenLastCalledWith("check_updates");
  });
  it("keeps the home page usable offline and offers a retry in About", async () => {
    state.settings.check_updates = true;
    api.command
      .mockResolvedValueOnce(state)
      .mockRejectedValueOnce({ code: "updates" });
    render(<App />);
    await screen.findByTestId("overview");
    expect(screen.queryByText(t.errors.updates)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: t.about }));
    expect(await screen.findByText(t.errors.updates)).toBeInTheDocument();
    api.command.mockResolvedValueOnce(null);
    fireEvent.click(screen.getByText(t.checkUpdates));
    expect(await screen.findByText(t.updatesEmpty)).toBeInTheDocument();
  });
  it("persists the switch without changing notifications or language", async () => {
    state.settings.check_updates = true;
    state.settings.notifications = false;
    api.command.mockImplementation(async (name: string) => {
      if (name === "save_preferences") state.settings.check_updates = false;
      return name === "snapshot" ? structuredClone(state) : null;
    });
    render(<App />);
    await screen.findByTestId("overview");
    fireEvent.click(screen.getByRole("button", { name: t.settings }));
    const toggle = screen.getByRole("checkbox", { name: t.autoUpdates });
    expect(toggle).toBeChecked();
    fireEvent.click(toggle);
    await waitFor(() => expect(toggle).not.toBeChecked());
    expect(api.command).toHaveBeenCalledWith("save_preferences", {
      language: "ru",
      notifications: false,
      checkUpdates: false,
    });
  });
  it("defers automatic checks during recovery", async () => {
    state.pending = true;
    state.settings.check_updates = true;
    render(<App />);
    await screen.findByTestId("overview");
    expect(api.command).toHaveBeenCalledTimes(1);
  });
});
describe("UI safety flows", () => {
  it("loads the saved platform and uses the new language for confirmation", async () => {
    state.settings.game = { media_dir: "C:\\fixture", platform: "manual" };
    api.command.mockImplementation(
      async (name: string, args?: { language: "ru" | "en" }) => {
        if (name === "save_preferences") {
          state = {
            ...state,
            settings: { ...state.settings, language: args!.language },
          };
        }
        return name === "snapshot" ? state : null;
      },
    );
    render(<App />);
    await screen.findByTestId("overview");
    fireEvent.click(screen.getByRole("button", { name: "Настройки" }));
    expect(screen.getByRole("combobox", { name: "Платформа" })).toHaveValue(
      "manual",
    );
    fireEvent.change(
      screen.getByRole("combobox", { name: "Язык интерфейса" }),
      { target: { value: "en" } },
    );
    expect(
      await screen.findByText(dictionaries.en.success),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("combobox", { name: "Interface language" }),
    ).toHaveValue("en");
  });
  it("shows an honest empty library", async () => {
    render(<App />);
    await screen.findByTestId("overview");
    fireEvent.click(screen.getByRole("button", { name: /Библиотека/ }));
    expect(
      await screen.findByText(dictionaries.ru.emptyTitle),
    ).toBeInTheDocument();
    expect(screen.queryByText("Shockwave")).not.toBeInTheDocument();
  });
  it("shows the media folder and delegates its selection to the native picker", async () => {
    state.settings.game = {
      media_dir: "\\\\?\\D:\\Example\\Мои ролики",
      platform: "manual",
    };
    state.current_hash = "b".repeat(64);
    state.running = false;
    render(<App />);
    await screen.findByText(dictionaries.ru.unknown);
    fireEvent.click(
      screen.getByRole("button", { name: dictionaries.ru.settings }),
    );
    expect(screen.getByText("D:\\Example\\Мои ролики")).toBeInTheDocument();
    fireEvent.click(
      screen.getByRole("button", { name: dictionaries.ru.chooseGame }),
    );
    await waitFor(() =>
      expect(api.command).toHaveBeenCalledWith("choose_game", {
        platform: "manual",
      }),
    );
  });
  it("keeps the exact selected folder after restart and restricts restores to it", async () => {
    const dir = "\\\\?\\E:\\Game\\Apex\\media";
    state.running = false;
    api.command.mockImplementation(async (name: string) => {
      if (name === "choose_game") {
        state = {
          ...state,
          settings: {
            ...state.settings,
            game: { media_dir: dir, platform: "manual" },
          },
          current_hash: "b".repeat(64),
          backups: [dir, dir + "\\another"].map((media_dir, index) => ({
            id: String(index),
            sha256: index ? "c".repeat(64) : catalog[22].variants[0].sha256,
            origin: "unknown",
            size: 128,
            created_at: index,
            media_dir,
          })),
        };
        return true;
      }
      return state;
    });
    const app = render(<App />);
    fireEvent.click(
      await screen.findByRole("button", { name: dictionaries.ru.settings }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: dictionaries.ru.chooseGame }),
    );
    expect(
      await screen.findByText("E:\\Game\\Apex\\media"),
    ).toBeInTheDocument();
    app.unmount();
    render(<App />);
    expect(
      await screen.findByText("E:\\Game\\Apex\\media"),
    ).toBeInTheDocument();
    fireEvent.click(
      screen.getByRole("button", { name: dictionaries.ru.backups }),
    );
    const restores = screen.getAllByRole("button", {
      name: dictionaries.ru.restore,
    });
    expect(restores[0]).toBeEnabled();
    expect(restores[1]).toBeDisabled();
    expect(screen.getByText("Сезон 22 · Shockwave")).toBeInTheDocument();
    expect(screen.getByText(dictionaries.ru.unknown)).toBeInTheDocument();
    fireEvent.click(restores[0]);
    expect(
      within(screen.getByRole("dialog")).getByText(/Сезон 22 · Shockwave/),
    ).toBeInTheDocument();
  });
  it("rechecks a saved path once on refresh and explains why it cannot be used", async () => {
    state.settings.game = { media_dir: "C:\\fixture", platform: "steam" };
    state.current_hash = "b".repeat(64);
    state.running = false;
    render(<App />);
    await screen.findByText(dictionaries.ru.unknown);
    state = { ...state, current_hash: null, current_error: "game" };
    fireEvent.click(
      screen.getByRole("button", { name: dictionaries.ru.refresh }),
    );
    expect(
      await screen.findByText(dictionaries.ru.errors.game),
    ).toBeInTheDocument();
    expect(api.command).toHaveBeenCalledTimes(2);
    expect(
      screen.queryByText(dictionaries.ru.unknownHint),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: dictionaries.ru.launch }),
    ).toBeDisabled();
    fireEvent.click(
      screen.getByRole("button", { name: dictionaries.ru.settings }),
    );
    expect(
      screen.queryByText(dictionaries.ru.gameFound),
    ).not.toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent(
      dictionaries.ru.errors.game,
    );
    expect(
      screen.getByRole("button", { name: dictionaries.ru.chooseGame }),
    ).toBeEnabled();
  });
  it("does not claim unknown files are factory originals", async () => {
    state.settings.game = { media_dir: "C:\\fixture", platform: "steam" };
    state.current_hash = "b".repeat(64);
    state.running = false;
    render(<App />);
    expect(await screen.findByText("Неизвестная заставка")).toBeInTheDocument();
    expect(
      screen.queryByText("Подтверждённый заводской файл"),
    ).not.toBeInTheDocument();
  });
  it("requires acknowledgement before installation IPC", async () => {
    state.settings.game = { media_dir: "C:\\fixture", platform: "steam" };
    state.running = false;
    state.intros = [intro];
    render(<App />);
    await screen.findByRole("button", { name: "Запустить игру" });
    fireEvent.click(screen.getByRole("button", { name: /Библиотека/ }));
    fireEvent.click(await screen.findByRole("button", { name: "Установить" }));
    expect(screen.getByRole("button", { name: "Подтвердить" })).toBeDisabled();
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByRole("button", { name: "Подтвердить" }));
    await waitFor(() =>
      expect(api.command).toHaveBeenCalledWith("install_intro", {
        id: intro.id,
        acknowledged: true,
      }),
    );
  });
  it("blocks install and launch while the game runs", async () => {
    state.settings.game = { media_dir: "C:\\fixture", platform: "steam" };
    state.running = true;
    state.intros = [intro];
    render(<App />);
    expect(
      await screen.findByRole("button", { name: "Запустить игру" }),
    ).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: /Библиотека/ }));
    expect(
      await screen.findByRole("button", { name: "Установить" }),
    ).toBeDisabled();
  });
  it("exposes recovery while blocking new installs", async () => {
    state.pending = true;
    state.intros = [intro];
    state.running = false;
    state.settings.game = { media_dir: "C:\\fixture", platform: "steam" };
    render(<App />);
    expect(
      await screen.findByText("Незавершённая операция"),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Библиотека/ }));
    expect(
      await screen.findByRole("button", { name: "Установить" }),
    ).toBeDisabled();
  });
  it("does not delete without confirmation", async () => {
    state.intros = [intro];
    render(<App />);
    await screen.findByTestId("overview");
    fireEvent.click(screen.getByRole("button", { name: /Библиотека/ }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Удалить: Shockwave" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Отмена" }));
    expect(
      api.command.mock.calls.some((call) => call[0] === "remove_intro"),
    ).toBe(false);
  });
  it("renders persisted English preferences", async () => {
    state.settings.language = "en";
    render(<App />);
    expect(
      await screen.findByText(dictionaries.en.connect),
    ).toBeInTheDocument();
    expect(document.documentElement.lang).toBe("en");
  });
  it("surfaces IPC errors instead of claiming success", async () => {
    api.command.mockRejectedValue({ code: "permission" });
    render(<App />);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      dictionaries.ru.errors.permission,
    );
  });
});
describe("localization and library model", () => {
  it("has matching dictionary and error keys", () => {
    expect(Object.keys(dictionaries.en).sort()).toEqual(
      Object.keys(dictionaries.ru).sort(),
    );
    expect(Object.keys(dictionaries.en.errors).sort()).toEqual(
      Object.keys(dictionaries.ru.errors).sort(),
    );
  });
  it("falls back safely for unexpected errors", () => {
    expect(errorMessage({ code: "not-real" }, "en")).toBe(
      dictionaries.en.errors.io,
    );
  });
  it("searches and filters without mutating source entries", () => {
    const items = [
      intro,
      {
        ...intro,
        id: "b".repeat(64),
        title: "Other",
        season: 2,
        available: false,
      },
    ];
    expect(filterIntros(items, "22", "all", "season", null)).toEqual([intro]);
    expect(filterIntros(items, "", "installed", "name", intro.id)).toEqual([
      intro,
    ]);
    expect(filterIntros(items, "", "available", "recent", null)).toEqual([
      intro,
    ]);
    expect(filterIntros(items, "", "all", "season", null)[0].season).toBe(2);
    expect(items[0].season).toBe(22);
  });
});
