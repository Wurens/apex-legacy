import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type FormEvent,
} from "react";
import {
  ArrowDownToLine,
  ArrowRight,
  Box,
  ChevronRight,
  CheckCircle2,
  CircleAlert,
  Film,
  FolderOpen,
  HardDrive,
  Layers3,
  History,
  Home,
  Info,
  LoaderCircle,
  LockKeyhole,
  Plus,
  RefreshCw,
  Search,
  Settings2,
  ShieldCheck,
  X,
} from "lucide-react";
import { command, desktop, emptySnapshot } from "./api";
import { Overview } from "./Overview";
import { Packs } from "./Packs";
import { Updates, type UpdateRequest } from "./Updates";
import { version } from "../package.json";
import { Dialog, IntroCard, Mark } from "./components";
import { Catalog, catalogMatch, type DownloadItem } from "./Catalog";
import { bytes, date, dictionaries, errorMessage } from "./i18n";
import { filterIntros } from "./library-model";
import type {
  Backup,
  Game,
  ImportItem,
  Intro,
  Language,
  Page,
  Platform,
  Snapshot,
} from "./types";

type Confirmation = {
  bundled?: boolean;
  kind: "install" | "remove" | "restore" | "recover";
  id?: string;
  title?: string;
};
const navigation = [
  { id: "home", icon: Home },
  { id: "library", icon: Film },
  { id: "catalog", icon: Layers3 },
  { id: "packs", icon: Box },
  { id: "backups", icon: History },
  { id: "settings", icon: Settings2 },
  { id: "about", icon: Info },
] as const;

// Display only. Rust resolves and validates the actual paths.
function mediaPath(path: string) {
  return path.replace(/^\\\\\?\\(?=[a-z]:\\)/i, "");
}

export default function App() {
  const [data, setData] = useState<Snapshot>(emptySnapshot);
  const [page, setPage] = useState<Page>("home");
  const [loading, setLoading] = useState(desktop);
  const [busy, setBusy] = useState(false);
  const [updating, setUpdating] = useState(false);
  const [transfer, setTransfer] = useState<{
    file: string;
    index: number;
    total: number;
  } | null>(null);
  const stopQueue = useRef(false);
  const [stopping, setStopping] = useState(false);
  const [notice, setNotice] = useState<{ text: string; error: boolean } | null>(
    null,
  );
  const [showImport, setShowImport] = useState(false);
  const [report, setReport] = useState<ImportItem[] | null>(null);
  const [confirmation, setConfirmation] = useState<Confirmation | null>(null);
  const [acknowledged, setAcknowledged] = useState(false);
  const [platform, setPlatform] = useState<Platform>("steam");
  const [candidates, setCandidates] = useState<Game[] | null>(null);
  const [log, setLog] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState("all");
  const [sort, setSort] = useState("recent");
  const language = data.settings.language;
  const t = dictionaries[language];
  const reload = useCallback(async () => {
    if (desktop) {
      const next = await command<Snapshot>("snapshot");
      setData(next);
      setPlatform(next.settings.game?.platform ?? "manual");
      return next;
    }
    return emptySnapshot;
  }, []);
  useEffect(() => {
    void reload()
      .catch((error) =>
        setNotice({ text: errorMessage(error, "ru"), error: true }),
      )
      .finally(() => setLoading(false));
  }, [reload]);
  useEffect(() => {
    document.documentElement.lang = language;
  }, [language]);
  const act = async (
    name: string,
    args?: Record<string, unknown>,
    success = t.success,
  ) => {
    if (busy) return;
    setBusy(true);
    setNotice(null);
    try {
      const result =
        name === "snapshot" ? true : await command<unknown>(name, args);
      if (name === "import_catalog") {
        if (result === null) return;
        setReport(result as ImportItem[]);
        await reload();
        return;
      }
      const next = await reload();
      if (result !== false && next.settings.notifications)
        setNotice({
          text:
            next.settings.language === language
              ? success
              : dictionaries[next.settings.language].success,
          error: false,
        });
    } catch (error) {
      setNotice({ text: errorMessage(error, language), error: true });
      if (name === "snapshot") return;
      try {
        await reload();
      } catch {
        /* Keep the original, actionable failure. */
      }
    } finally {
      setBusy(false);
    }
  };
  const confirm = (value: Confirmation) => {
    setAcknowledged(false);
    setConfirmation(value);
  };
  const downloadAll = async (items: DownloadItem[]) => {
    if (busy || data.pending || !items.length) return;
    stopQueue.current = false;
    setStopping(false);
    setBusy(true);
    setNotice(null);
    const results: ImportItem[] = [];
    try {
      for (const { season, variant } of items) {
        if (stopQueue.current) break;
        const { file, sha256: expected } = variant;
        setTransfer({ file, index: results.length + 1, total: items.length });
        try {
          await command("download_season", { season, expected });
          results.push({ file, error: null });
        } catch (error) {
          const code =
            error && typeof error === "object" && "code" in error
              ? String(error.code)
              : "io";
          results.push({ file, error: { code } });
          if (
            ["pending", "quota", "space", "busy", "permission"].includes(
              code,
            ) ||
            (code === "archive" &&
              results.slice(-2).filter((r) => r.error?.code === code).length ===
                2)
          )
            break;
        }
      }
      setReport(results);
      await reload();
    } catch (error) {
      setNotice({ text: errorMessage(error, language), error: true });
    } finally {
      setTransfer(null);
      setBusy(false);
    }
  };
  const prepareSeason = async (
    season: number,
    expected: string | null,
    automatic: boolean,
  ) => {
    if (busy || !canChange) return;
    setBusy(true);
    setNotice(null);
    try {
      const variant = catalogMatch(expected)?.variant;
      if (automatic && variant)
        setTransfer({ file: variant.file, index: 1, total: 1 });
      const selected = await command<Pick<
        Intro,
        "id" | "season" | "title"
      > | null>(automatic ? "download_season" : "prepare_season", {
        season,
        expected,
      });
      if (!selected) return;
      const next = await reload();
      if (
        next.pending ||
        next.running !== false ||
        !next.settings.game ||
        next.current_error ||
        next.settings.game.media_dir !== data.settings.game?.media_dir ||
        next.current_hash !== data.current_hash ||
        !next.intros.some(
          (intro) => intro.available && intro.id === selected.id,
        ) ||
        (expected && expected !== selected.id) ||
        selected.season !== season
      ) {
        setNotice({ text: t.recheckSelection, error: true });
        document.documentElement.scrollTop = 0;
        return;
      }
      if (selected.id === next.current_hash) {
        setNotice({ text: t.installed, error: false });
        return;
      }
      confirm({ kind: "install", id: selected.id, title: selected.title });
    } catch (error) {
      if (automatic) return errorMessage(error, language);
      setNotice({ text: errorMessage(error, language), error: true });
      document.documentElement.scrollTop = 0;
    } finally {
      setTransfer(null);
      setBusy(false);
    }
  };
  const executeConfirmation = () => {
    if (!confirmation) return;
    const actions = {
      install: "install_intro",
      remove: "remove_intro",
      restore: "restore_backup",
      recover: "recover",
    };
    void act(
      actions[confirmation.kind],
      {
        id: confirmation.id,
        acknowledged,
        ...(confirmation.bundled ? { bundled: true } : {}),
      },
      confirmation.kind === "remove" ? t.deleted : t.success,
    );
    setConfirmation(null);
  };
  const detect = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const games = await command<Game[]>("detect_games");
      if (games.length === 0) setNotice({ text: t.notFound, error: false });
      else setCandidates(games);
    } catch (error) {
      setNotice({ text: errorMessage(error, language), error: true });
    } finally {
      setBusy(false);
    }
  };
  const openLog = async () => {
    try {
      setLog(await command<string>("read_log"));
    } catch (error) {
      setNotice({ text: errorMessage(error, language), error: true });
    }
  };
  const gameError = data.current_error
    ? errorMessage({ code: data.current_error }, language)
    : null;
  const canChange =
    desktop &&
    !!data.settings.game &&
    data.running === false &&
    !data.pending &&
    !data.current_error;
  const displayed = useMemo(
    () => filterIntros(data.intros, query, filter, sort, data.current_hash),
    [data.intros, query, filter, sort, data.current_hash],
  );
  const title = {
    home: t.homeTitle,
    library: t.libraryTitle,
    catalog: t.catalogTitle,
    packs: t.packsTitle,
    backups: t.backupsTitle,
    settings: t.settingsTitle,
    about: t.aboutTitle,
  }[page];
  const subtitle = {
    home: t.homeSubtitle,
    library: t.librarySubtitle,
    catalog: t.catalogSubtitle,
    packs: t.packsSubtitle,
    backups: t.backupsSubtitle,
    settings: t.settingsSubtitle,
    about: t.aboutSubtitle,
  }[page];
  const gameChooser = (
    <div className="game-chooser">
      <label className="sr-only" htmlFor="platform">
        {t.platform}
      </label>
      <select
        id="platform"
        value={platform}
        onChange={(event) => setPlatform(event.target.value as Platform)}
      >
        <option value="steam">{t.steam}</option>
        <option value="ea">{t.ea}</option>
        <option value="manual">{t.manual}</option>
      </select>
      <button
        className="button"
        disabled={!desktop || data.pending}
        onClick={() => void act("choose_game", { platform })}
      >
        <FolderOpen size={16} />
        {t.chooseGame}
      </button>
      <button
        className="button subtle"
        disabled={!desktop || data.pending}
        onClick={() => void detect()}
      >
        <Search size={16} />
        {t.findGame}
      </button>
    </div>
  );
  const [savingFavorite, setSavingFavorite] = useState(false);
  const favorite = async (key: string, enabled: boolean) => {
    if (busy || savingFavorite) return;
    setSavingFavorite(true);
    try {
      const favorites = await command<string[]>("set_favorite", {
        key,
        enabled,
      });
      setData((prev) => ({
        ...prev,
        settings: { ...prev.settings, favorites },
      }));
    } catch (error) {
      setNotice({ text: errorMessage(error, language), error: true });
    } finally {
      setSavingFavorite(false);
    }
  };
  const backupTitle = (backup: Backup) => {
    const match = catalogMatch(backup.sha256);
    if (match) return `${t.season} ${match.season} · ${match.title}`;
    return (
      data.intros.find((intro) => intro.id === backup.sha256)?.title ??
      t.unknown
    );
  };
  function openLink(key: string) {
    void command("open_catalog_link", { key }).catch((error) =>
      setNotice({ text: errorMessage(error, language), error: true }),
    );
  }
  async function downloadUpdate(request: UpdateRequest) {
    if (busy || updating || data.pending) return;
    setNotice(null);
    setUpdating(true);
    try {
      const launched = await command<boolean>("download_update", { request });
      if (!launched) setNotice({ text: t.updateCancelled, error: false });
    } catch (error) {
      setNotice({ text: errorMessage(error, language), error: true });
      // Some bundled videos may already have been copied before an error.
      await reload().catch(() => undefined);
    } finally {
      setUpdating(false);
    }
  }
  const backupRow = (backup: Backup, compact = false) => (
    <article
      className={`backup-row ${compact ? "compact" : ""}`}
      key={backup.id}
    >
      <div className="backup-icon">
        <History size={21} />
      </div>
      <div className="backup-info">
        <h3>{backupTitle(backup)}</h3>
        <span>
          {date(backup.created_at, language)} ·{" "}
          {t[backup.origin === "unknown" ? "unknownOrigin" : backup.origin]} ·{" "}
          {bytes(backup.size, language)}
        </span>
        {!compact && (
          <>
            <code title={t.checksum}>{backup.sha256}</code>
            <p className="path" title={mediaPath(backup.media_dir)}>
              {mediaPath(backup.media_dir)}
            </p>
          </>
        )}
      </div>
      {!compact && (
        <div className="backup-buttons">
          <button
            className="button subtle"
            disabled={!desktop}
            onClick={() =>
              void act("verify_backup", { id: backup.id }, t.verified)
            }
          >
            <ShieldCheck size={16} />
            {t.verify}
          </button>
          <button
            className="button"
            disabled={
              !canChange || backup.media_dir !== data.settings.game?.media_dir
            }
            onClick={() =>
              confirm({
                kind: "restore",
                id: backup.id,
                title: `${backupTitle(backup)} · ${date(backup.created_at, language)}`,
              })
            }
          >
            <History size={16} />
            {t.restore}
          </button>
        </div>
      )}
      {compact && <ChevronRight className="muted" size={18} />}
    </article>
  );

  return (
    <div className="app-shell">
      <div className="workspace" inert={busy || updating}>
        <header className="topbar">
          <div className="brand">
            <Mark />
            APEX <b>LEGACY</b>
          </div>
          <nav aria-label={t.workspace}>
            {navigation.map(({ id, icon: Icon }) => (
              <button
                key={id}
                className={"nav-item nav-" + id}
                aria-label={t[id]}
                title={t[id]}
                aria-current={page === id ? "page" : undefined}
                onClick={() => {
                  setPage(id);
                  document.documentElement.scrollTop = 0;
                }}
              >
                <Icon size={17} />
                <span>{t[id]}</span>
              </button>
            ))}
          </nav>
          <div className="topbar-right">
            <span
              className={`process-status ${data.running === false ? "ready" : ""}`}
            >
              <span />
              {data.running === null
                ? t.processUnknown
                : data.running
                  ? t.running
                  : t.stopped}
            </span>
            <button
              className="icon-button"
              aria-label={t.refresh}
              title={t.refresh}
              disabled={!desktop || busy || loading}
              onClick={() => void act("snapshot", undefined, t.refreshed)}
            >
              <RefreshCw size={17} />
            </button>
          </div>
        </header>
        <main>
          {!desktop && (
            <div className="notice browser-note">
              <Info size={18} />
              <span>{t.desktopOnly}</span>
            </div>
          )}
          {data.pending && (
            <div className="recovery-banner" role="alert">
              <CircleAlert size={24} />
              <div>
                <strong>{t.pendingTitle}</strong>
                <p>{t.pendingText}</p>
              </div>
              <button
                className="button"
                onClick={() => confirm({ kind: "recover" })}
              >
                {t.recover}
              </button>
            </div>
          )}
          {notice && (
            <div
              className={`notice ${notice.error ? "error" : "success"}`}
              role={notice.error ? "alert" : "status"}
            >
              {notice.error ? (
                <CircleAlert size={18} />
              ) : (
                <CheckCircle2 size={18} />
              )}
              <span>{notice.text}</span>
              <button
                className="icon-button"
                aria-label={t.close}
                onClick={() => setNotice(null)}
              >
                <X size={16} />
              </button>
            </div>
          )}
          {page !== "home" && (
            <div className="page-heading">
              <div>
                <h1>{title}</h1>
                <p className="subtitle">{subtitle}</p>
              </div>
              {page === "catalog" && (
                <div className="catalog-imports">
                  <button
                    className="button"
                    disabled={!desktop || data.pending || loading || busy}
                    title={t.catalogFolderHint}
                    onClick={() => void act("import_catalog", { folder: true })}
                  >
                    <FolderOpen size={17} />
                    {t.catalogFolder}
                  </button>
                  <button
                    className="button primary"
                    disabled={!desktop || data.pending || loading || busy}
                    onClick={() => void act("import_catalog")}
                  >
                    <Plus size={18} />
                    {t.catalogImport}
                  </button>
                </div>
              )}
              {page === "library" && (
                <button
                  className="button primary"
                  disabled={!desktop || data.pending}
                  onClick={() => setShowImport(true)}
                >
                  <Plus size={18} />
                  {t.import}
                </button>
              )}
            </div>
          )}
          <Updates
            automatic={data.settings.check_updates && !data.pending}
            pending={data.pending}
            download={downloadUpdate}
            page={page}
            language={language}
            open={() => openLink("releases")}
          />
          {loading ? (
            <div className="loading-state" role="status">
              <LoaderCircle className="spin" />
              <p>{t.loading}</p>
              <div className="skeleton" />
              <div className="skeleton short" />
            </div>
          ) : (
            <>
              {page === "home" && (
                <Overview
                  data={data}
                  path={
                    data.settings.game
                      ? mediaPath(data.settings.game.media_dir)
                      : ""
                  }
                  gameError={gameError}
                  canChange={canChange}
                  go={(page) => {
                    setPage(page);
                    document.documentElement.scrollTop = 0;
                  }}
                  backupTitle={backupTitle}
                  launch={() =>
                    void act(
                      "launch",
                      undefined,
                      data.settings.game?.platform === "ea"
                        ? t.eaHint
                        : t.success,
                    )
                  }
                  install={({ variant, title, season }) =>
                    confirm({
                      kind: "install",
                      id: variant.sha256,
                      title: t.season + " " + season + " · " + title,
                      bundled: data.bundled.includes(variant.sha256),
                    })
                  }
                  restore={(backup) =>
                    confirm({
                      kind: "restore",
                      id: backup.id,
                      title:
                        backupTitle(backup) +
                        " · " +
                        date(backup.created_at, language),
                    })
                  }
                />
              )}
              {page === "packs" && <Packs language={language} />}
              {page === "catalog" && (
                <Catalog
                  data={data}
                  favorite={favorite}
                  savingFavorite={savingFavorite}
                  canInstall={canChange}
                  prepare={prepareSeason}
                  downloadAll={downloadAll}
                  settings={() => {
                    setPage("settings");
                    document.documentElement.scrollTop = 0;
                  }}
                  open={openLink}
                  install={(id, title, bundled) =>
                    confirm({ kind: "install", id, title, bundled })
                  }
                />
              )}
              {page === "library" && (
                <>
                  <div className="library-toolbar">
                    <label className="search-box">
                      <Search size={18} />
                      <input
                        aria-label={t.search}
                        placeholder={t.search}
                        value={query}
                        onChange={(event) => setQuery(event.target.value)}
                      />
                    </label>
                    <select
                      aria-label={t.filterLabel}
                      value={filter}
                      onChange={(event) => setFilter(event.target.value)}
                    >
                      <option value="all">{t.all}</option>
                      <option value="installed">{t.installedOnly}</option>
                      <option value="available">{t.availableOnly}</option>
                    </select>
                    <select
                      aria-label={t.sortLabel}
                      value={sort}
                      onChange={(event) => setSort(event.target.value)}
                    >
                      <option value="recent">{t.sortRecent}</option>
                      <option value="season">{t.sortSeason}</option>
                      <option value="name">{t.sortName}</option>
                    </select>
                  </div>
                  {data.intros.length === 0 ? (
                    <section className="empty-state panel">
                      <div className="empty-art">
                        <Film size={42} />
                        <span>01</span>
                      </div>
                      <h2>{t.emptyTitle}</h2>
                      <p>{t.emptyText}</p>
                      <button
                        className="button primary"
                        disabled={!desktop || data.pending}
                        onClick={() => setShowImport(true)}
                      >
                        <Plus size={17} />
                        {t.importFirst}
                      </button>
                      <small>{t.formatHint}</small>
                    </section>
                  ) : displayed.length ? (
                    <div className="intro-grid">
                      {displayed.map((intro) => (
                        <IntroCard
                          key={intro.id}
                          intro={intro}
                          language={language}
                          installed={intro.id === data.current_hash}
                          canInstall={canChange}
                          onInstall={() =>
                            confirm({
                              kind: "install",
                              id: intro.id,
                              title: intro.title,
                            })
                          }
                          onRemove={() =>
                            confirm({
                              kind: "remove",
                              id: intro.id,
                              title: intro.title,
                            })
                          }
                          onCover={() =>
                            void act("choose_cover", { id: intro.id })
                          }
                        />
                      ))}
                    </div>
                  ) : (
                    <div className="empty-state">
                      <Search size={32} />
                      <h2>{t.noResults}</h2>
                      <button
                        className="button"
                        onClick={() => {
                          setQuery("");
                          setFilter("all");
                        }}
                      >
                        {t.reset}
                      </button>
                    </div>
                  )}
                  <div className="footnote">
                    <Info size={15} />
                    {t.previewInfo}
                  </div>
                </>
              )}
              {page === "backups" && (
                <>
                  {data.backups.length ? (
                    <section className="panel backup-list">
                      {data.backups.map((backup) => backupRow(backup))}
                    </section>
                  ) : (
                    <section className="empty-state panel">
                      <div className="empty-art">
                        <ShieldCheck size={43} />
                        <span>↶</span>
                      </div>
                      <h2>{t.emptyBackupTitle}</h2>
                      <p>{t.emptyBackupText}</p>
                      <button
                        className="button"
                        onClick={() => setPage("library")}
                      >
                        {t.openLibrary}
                        <ArrowRight size={16} />
                      </button>
                    </section>
                  )}
                  <div className="footnote">
                    <LockKeyhole size={15} />
                    {t.safeText}
                  </div>
                </>
              )}
              {page === "settings" && (
                <div className="settings-stack">
                  <section className="panel settings-section">
                    <div className="section-heading">
                      <h2>
                        <HardDrive size={19} />
                        {t.selectedGame}
                      </h2>
                      {data.settings.game && (
                        <span className={gameError ? "badge" : "badge good"}>
                          {gameError ? t.gameInvalid : t.gameFound}
                        </span>
                      )}
                    </div>
                    <p className="path settings-path">
                      {data.settings.game
                        ? mediaPath(data.settings.game.media_dir)
                        : t.gamePathHint}
                    </p>
                    {gameError && (
                      <p className="help-text text-warning" role="alert">
                        {gameError}
                      </p>
                    )}
                    {gameChooser}
                    {data.settings.game?.platform === "ea" && (
                      <p className="help-text">{t.eaHint}</p>
                    )}
                  </section>
                  <section className="panel settings-section">
                    <div className="settings-row">
                      <div>
                        <h3>{t.language}</h3>
                        <p>Русский / English</p>
                      </div>
                      <select
                        aria-label={t.language}
                        value={language}
                        disabled={!desktop}
                        onChange={(event) =>
                          void act("save_preferences", {
                            language: event.target.value,
                            notifications: data.settings.notifications,
                          })
                        }
                      >
                        <option value="ru">Русский</option>
                        <option value="en">English</option>
                      </select>
                    </div>
                    <div className="settings-row">
                      <div>
                        <h3>{t.autoUpdates}</h3>
                        <p>{t.autoUpdatesHint}</p>
                      </div>
                      <input
                        className="toggle"
                        type="checkbox"
                        aria-label={t.autoUpdates}
                        checked={data.settings.check_updates}
                        disabled={!desktop}
                        onChange={(event) =>
                          void act("save_preferences", {
                            language,
                            notifications: data.settings.notifications,
                            checkUpdates: event.target.checked,
                          })
                        }
                      />
                    </div>
                    <div className="settings-row">
                      <div>
                        <h3>{t.notifications}</h3>
                        <p>{t.notificationsHint}</p>
                      </div>
                      <input
                        className="toggle"
                        type="checkbox"
                        aria-label={t.notifications}
                        checked={data.settings.notifications}
                        disabled={!desktop}
                        onChange={(event) =>
                          void act("save_preferences", {
                            language,
                            notifications: event.target.checked,
                          })
                        }
                      />
                    </div>
                  </section>
                  <section className="panel settings-section">
                    {(["library", "backup"] as const).map((kind) => (
                      <div className="settings-row" key={kind}>
                        <div className="min-w-0">
                          <h3>
                            {kind === "library"
                              ? t.libraryLocation
                              : t.backupLocation}
                          </h3>
                          <p className="path">
                            {kind === "library"
                              ? data.settings.library_dir || "—"
                              : data.settings.backup_dir || "—"}
                          </p>
                        </div>
                        <button
                          className="button subtle"
                          disabled={!desktop || data.pending}
                          onClick={() =>
                            void act("choose_storage", {
                              backups: kind === "backup",
                            })
                          }
                        >
                          <FolderOpen size={16} />
                          {t.change}
                        </button>
                      </div>
                    ))}
                    <p className="help-text">{t.storageHint}</p>
                  </section>
                  <section className="panel settings-section">
                    <div className="settings-row">
                      <div>
                        <h3>{t.log}</h3>
                        <p>{t.privacy}</p>
                      </div>
                      <button
                        className="button"
                        disabled={!desktop}
                        onClick={() => void openLog()}
                      >
                        {t.openLog}
                        <ChevronRight size={16} />
                      </button>
                    </div>
                  </section>
                </div>
              )}
              {page === "about" && (
                <div className="about-stack">
                  <section className="panel about-hero">
                    <Mark large />
                    <div>
                      <h2>
                        APEX LEGACY <small>{version}</small>
                      </h2>
                      <p>{t.aboutText}</p>
                    </div>
                  </section>
                  <section className="panel prose">
                    <h3>{t.about}</h3>
                    <p>{t.unofficial}</p>
                    <p>{t.privacy}</p>
                    <h3>{t.preview}</h3>
                    <p>{t.previewInfo}</p>
                    <h3>{t.license}</h3>
                    <p>{t.licenseText}</p>
                  </section>
                  <div className="risk-note">
                    <CircleAlert size={20} />
                    <p>{t.warning}</p>
                  </div>
                </div>
              )}
            </>
          )}
        </main>
      </div>
      {(busy || updating) && (
        <div className="busy-overlay" role="status" aria-live="polite">
          <div>
            <LoaderCircle className="spin" size={28} />
            {updating ? (
              <>
                <strong>{t.updatePreparing}</strong>
                <p>{t.updateDownloadHint}</p>
              </>
            ) : transfer ? (
              <>
                <strong>{t.gettingSeason}</strong>
                <p>
                  {transfer.file} · {transfer.index} / {transfer.total}
                </p>
                {transfer.total > 1 && (
                  <>
                    <progress value={transfer.index - 1} max={transfer.total} />
                    <button
                      className="button"
                      disabled={stopping}
                      onClick={() => {
                        stopQueue.current = true;
                        setStopping(true);
                      }}
                    >
                      {stopping ? t.stopping : t.stopQueue}
                    </button>
                  </>
                )}
              </>
            ) : (
              <p>{t.working}</p>
            )}
          </div>
        </div>
      )}
      {report && (
        <Dialog
          title={t.catalogReport}
          closeLabel={t.close}
          onClose={() => setReport(null)}
        >
          <p className="dialog-text">
            {report.length
              ? `${t.catalogAdded} · ${report.filter((item) => !item.error).length} / ${report.length}`
              : t.catalogFolderEmpty}
          </p>
          <ul className="import-results">
            {report.map((item, index) => (
              <li key={index}>
                <code>{item.file}</code>
                <span
                  className={
                    item.error && item.error.code !== "duplicate"
                      ? "text-warning"
                      : ""
                  }
                >
                  {item.error
                    ? errorMessage(item.error, language)
                    : [t.imported, item.title].filter(Boolean).join(" · ")}
                </span>
              </li>
            ))}
          </ul>
          <div className="dialog-actions">
            <button className="button" onClick={() => setReport(null)}>
              {t.close}
            </button>
          </div>
        </Dialog>
      )}
      {showImport && (
        <Dialog
          title={t.importTitle}
          closeLabel={t.close}
          onClose={() => setShowImport(false)}
        >
          <ImportForm
            language={language}
            onCancel={() => setShowImport(false)}
            onSubmit={(titleValue, seasonValue) => {
              setShowImport(false);
              void act(
                "import_intro",
                { title: titleValue, season: seasonValue },
                t.imported,
              );
            }}
          />
        </Dialog>
      )}
      {confirmation && (
        <Dialog
          title={
            {
              install: t.installTitle,
              remove: t.removeTitle,
              restore: t.restoreTitle,
              recover: t.recoveryTitle,
            }[confirmation.kind]
          }
          closeLabel={t.close}
          onClose={() => setConfirmation(null)}
        >
          {confirmation.title && (
            <div className="confirmation-item">
              <Film size={20} />
              <strong>{confirmation.title}</strong>
              {confirmation.kind === "install" && (
                <code>{confirmation.id?.slice(0, 12)}…</code>
              )}
            </div>
          )}
          <p className="dialog-text">
            {
              {
                install: t.installText,
                remove: t.removeText,
                restore: t.restoreText,
                recover: t.recoveryText,
              }[confirmation.kind]
            }
          </p>
          {confirmation.kind !== "remove" && (
            <>
              <div className="risk-note">
                <CircleAlert size={20} />
                <p>{t.warning}</p>
              </div>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={acknowledged}
                  onChange={(event) => setAcknowledged(event.target.checked)}
                />
                <span>{t.acknowledge}</span>
              </label>
            </>
          )}
          <div className="dialog-actions">
            <button
              className="button subtle"
              onClick={() => setConfirmation(null)}
            >
              {t.cancel}
            </button>
            <button
              className="button primary"
              disabled={confirmation.kind !== "remove" && !acknowledged}
              onClick={executeConfirmation}
            >
              {t.confirm}
            </button>
          </div>
        </Dialog>
      )}
      {candidates && (
        <Dialog
          title={t.selectInstallation}
          closeLabel={t.close}
          onClose={() => setCandidates(null)}
        >
          <div className="candidate-list">
            {candidates.map((game, index) => (
              <button
                className="candidate"
                key={game.media_dir}
                onClick={() => {
                  setCandidates(null);
                  void act("select_detected", { index });
                }}
              >
                <strong>{t[game.platform]}</strong>
                <span className="path">{mediaPath(game.media_dir)}</span>
                <ChevronRight size={18} />
              </button>
            ))}
          </div>
        </Dialog>
      )}
      {log !== null && (
        <Dialog title={t.log} closeLabel={t.close} onClose={() => setLog(null)}>
          <pre className="log-view">{log || t.logEmpty}</pre>
        </Dialog>
      )}
    </div>
  );
}

function ImportForm({
  language,
  onCancel,
  onSubmit,
}: {
  language: Language;
  onCancel: () => void;
  onSubmit: (title: string, season: number | null) => void;
}) {
  const t = dictionaries[language];
  const [title, setTitle] = useState("");
  const [season, setSeason] = useState("");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (title.trim())
      onSubmit(title.trim(), season === "" ? null : Number(season));
  };
  return (
    <form onSubmit={submit}>
      <label className="field-label">
        {t.name}
        <input
          required
          maxLength={100}
          value={title}
          autoFocus
          placeholder={t.namePlaceholder}
          onChange={(event) => setTitle(event.target.value)}
        />
      </label>
      <label className="field-label">
        {t.seasonOptional}
        <input
          type="number"
          min="0"
          max="999"
          step="1"
          value={season}
          onChange={(event) => setSeason(event.target.value)}
        />
      </label>
      <p className="help-text">{t.formatHint}</p>
      <div className="dialog-actions">
        <button type="button" className="button subtle" onClick={onCancel}>
          {t.cancel}
        </button>
        <button
          className="button primary"
          disabled={!title.trim()}
          type="submit"
        >
          <ArrowDownToLine size={17} />
          {t.chooseFile}
        </button>
      </div>
    </form>
  );
}
