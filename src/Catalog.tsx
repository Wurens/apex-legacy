import { useState } from "react";
import {
  Check,
  ExternalLink,
  Info,
  Play,
  Search,
  FolderOpen,
  Download,
  Star,
  Shuffle,
} from "lucide-react";
import { Poster } from "./Posters";
import { Dialog } from "./components";
import { SeasonPlayer } from "./SeasonPlayer";
import seasons from "../crates/core/src/seasons.json";
import { desktop } from "./api";
import { bytes, dictionaries } from "./i18n";
import type { Snapshot } from "./types";

export type Variant = (typeof seasons)[number]["variants"][number];
export type DownloadItem = { season: number; variant: Variant };
type Entry = { season: number; title: string; variant: Variant | null };
const cardKey = (entry: Entry) =>
  entry.variant?.sha256 ?? "season-" + entry.season;

const entries = [...seasons]
  .reverse()
  .flatMap<Entry>(({ season, name, variants }) =>
    variants.length
      ? variants.map((variant) => ({
          season,
          title:
            name + (variant.file.endsWith("pb.bik") ? " · Panic Button" : ""),
          variant,
        }))
      : [{ season, title: name, variant: null }],
  );
export const files = entries.filter(
  (row): row is Entry & DownloadItem => !!row.variant,
);
export const catalogMatch = (hash: string | null) =>
  hash ? files.find((row) => row.variant?.sha256 === hash) : undefined;

export function Catalog({
  data,
  favorite,
  savingFavorite,
  canInstall,
  open,
  install,
  prepare,
  downloadAll,
  settings,
}: {
  data: Snapshot;
  favorite: (key: string, enabled: boolean) => void;
  savingFavorite: boolean;
  canInstall: boolean;
  open: (key: string) => void;
  install: (id: string, title: string, bundled?: boolean) => void;
  prepare: (
    season: number,
    expected: string | null,
    automatic: boolean,
  ) => Promise<string | undefined>;
  downloadAll: (items: DownloadItem[]) => void;
  settings: () => void;
}) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState("all");
  const [onlyFavorites, setOnlyFavorites] = useState(false);
  const [preview, setPreview] = useState<Entry | null>(null);
  const [choice, setChoice] = useState<Entry | null>(null);
  const [failure, setFailure] = useState("");
  const language = data.settings.language;
  const t = dictionaries[language];
  const reason = data.pending
    ? t.pendingTitle
    : data.running === true
      ? t.running
      : data.running === null
        ? t.processUnknown
        : !data.settings.game
          ? t.gameMissing
          : data.current_error
            ? t.gameInvalid
            : null;
  const personal = (entry: Entry) =>
    data.intros.filter(
      (intro) =>
        intro.available &&
        intro.season === entry.season &&
        !catalogMatch(intro.id),
    );
  const nameOf = (entry: Entry) =>
    entry.season === 0 ? t.preseason : entry.title;
  async function choose(entry: Entry) {
    setPreview(null);
    setChoice(null);
    setFailure("");
    const id = entry.variant?.sha256;
    if (canInstall && id && bundled.has(id)) install(id, nameOf(entry), true);
    else if (canInstall && id && local.has(id)) install(id, nameOf(entry));
    else if (canInstall && id) {
      const error = await prepare(entry.season, id, true);
      if (error) {
        setFailure(error);
        setChoice(entry);
      }
    } else setChoice(entry);
  }
  function chooseButton(entry: Entry) {
    const installed =
      entry.variant?.sha256 === data.current_hash ||
      (!entry.variant &&
        personal(entry).some((intro) => intro.id === data.current_hash));
    return (
      <button
        className="button primary"
        disabled={
          !desktop || installed || data.pending || data.running !== false
        }
        title={installed ? t.installed : (reason ?? t.chooseSeason)}
        onClick={() => void choose(entry)}
      >
        {installed ? (
          <>
            <Check size={14} />
            {t.installed}
          </>
        ) : (
          t.chooseSeason
        )}
      </button>
    );
  }
  const local = new Set(
    data.intros.filter((intro) => intro.available).map((intro) => intro.id),
  );
  const bundled = new Set(data.bundled);
  const offline = new Set([...local, ...bundled]);
  const missing = files.filter((e) => !offline.has(e.variant.sha256));
  const count = files.length - missing.length;
  const needle = query.trim().toLowerCase();
  const inPack = (entry: Entry) =>
    !!entry.variant && bundled.has(entry.variant.sha256);
  const favorites = new Set(data.settings.favorites);
  const isFavorite = (entry: Entry) => favorites.has(cardKey(entry));
  const favoriteCount = entries.filter(isFavorite).length;
  const visible = entries
    .filter((entry) => !onlyFavorites || isFavorite(entry))
    .filter(({ season, title, variant }) => {
      if (filter === "pack" && (!variant || !bundled.has(variant.sha256)))
        return false;
      if (filter === "local" && (!variant || !local.has(variant.sha256)))
        return false;
      if (filter === "early" && variant) return false;
      if (filter === "files" && !variant) return false;
      if (/^s?\d+$/i.test(needle))
        return Number(needle.replace(/^s/, "")) === season;
      return [
        title,
        season === 0 ? t.preseason : "",
        variant?.file,
        variant?.sha256,
      ]
        .join(" ")
        .toLowerCase()
        .includes(needle);
    })
    .sort((a, b) => Number(inPack(b)) - Number(inPack(a)));
  const candidates = visible.filter(
    (entry): entry is Entry & DownloadItem =>
      !!entry.variant &&
      offline.has(entry.variant.sha256) &&
      entry.variant.sha256 !== data.current_hash,
  );
  const shuffle = () => {
    if (!canInstall || !candidates.length) return;
    const pick = candidates[Math.floor(Math.random() * candidates.length)];
    install(
      pick.variant.sha256,
      `${t.season} ${pick.season} · ${nameOf(pick)}`,
      inPack(pick),
    );
  };
  return (
    <>
      <div className="library-toolbar catalog-toolbar">
        <label className="search-box">
          <Search size={18} />
          <input
            aria-label={t.catalogSearch}
            placeholder={t.catalogSearch}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
        </label>
        <select
          aria-label={t.filterLabel}
          value={filter}
          onChange={(event) => setFilter(event.target.value)}
        >
          <option value="all">{t.catalogAll}</option>
          {bundled.size > 0 && (
            <option value="pack">
              {t.inPack} · {bundled.size}
            </option>
          )}
          <option value="files">{t.catalogFiles}</option>
          <option value="local">{t.catalogLocal}</option>
          <option value="early">{t.catalogEarly}</option>
        </select>
        <button
          className="button"
          disabled={!desktop}
          title={t.catalogSourceHint}
          onClick={() => open("collection")}
        >
          {t.catalogSource}
          <ExternalLink size={15} />
        </button>
      </div>
      <div className="catalog-summary">
        <span>
          <Info size={15} />
          {bundled.size ? t.packHelp : t.catalogHelp}
        </span>
        <div className="catalog-cache">
          <strong>
            {bundled.size ? t.offlineCount : t.catalogCount} · {count} /{" "}
            {files.length}
          </strong>
          {missing.length > 0 && (
            <button
              className="button"
              disabled={!desktop || data.pending}
              onClick={() => downloadAll(missing)}
            >
              <Download size={15} />
              {bundled.size ? t.downloadMissing : t.downloadAll} ·{" "}
              {bytes(
                missing.reduce((sum, item) => sum + item.variant.size, 0),
                language,
              )}
            </button>
          )}
        </div>
      </div>
      <div className="catalog-picks">
        <button
          className="button favorites-filter"
          aria-pressed={onlyFavorites}
          onClick={() => setOnlyFavorites(!onlyFavorites)}
        >
          <Star size={15} fill={onlyFavorites ? "currentColor" : "none"} />
          {t.favorites} · {favoriteCount}
        </button>
        <button
          className="button"
          disabled={!canInstall || !candidates.length}
          onClick={shuffle}
          aria-describedby="shuffle-hint"
        >
          <Shuffle size={16} />
          {t.shuffle} · {candidates.length}
        </button>
        <span id="shuffle-hint">
          {reason ?? (candidates.length ? t.shuffleHint : t.shuffleEmpty)}
        </span>
      </div>
      {visible.length ? (
        <div className="intro-grid">
          {visible.map((entry) => {
            const { season, variant } = entry;
            const hash = variant?.sha256;
            const owned = hash && local.has(hash);
            const installed = hash && hash === data.current_hash;
            const name = nameOf(entry);
            const starred = isFavorite(entry);
            const action = starred ? t.unfavorite : t.favorite;
            return (
              <article
                className={
                  installed
                    ? "intro-card season-card is-installed"
                    : "intro-card season-card"
                }
                key={hash ?? season}
                aria-label={name}
              >
                <div className="season-art">
                  <Poster id={hash} season={season} />
                  <button
                    className="art-preview"
                    disabled={!desktop}
                    aria-label={
                      (hash ? t.catalogWatch : t.catalogCompilation) +
                      " · " +
                      name
                    }
                    onClick={() => setPreview(entry)}
                  >
                    <Play size={22} fill="currentColor" />
                  </button>
                  <span className="number-tab">
                    S{String(season).padStart(2, "0")}
                  </span>
                  <button
                    className="season-star"
                    title={action}
                    aria-label={`${action} · ${name}`}
                    aria-pressed={starred}
                    disabled={!desktop || savingFavorite}
                    onClick={() => favorite(cardKey(entry), !starred)}
                  >
                    <Star size={17} fill={starred ? "currentColor" : "none"} />
                  </button>
                  {(owned || installed || inPack(entry)) && (
                    <small>
                      <Check size={13} />
                      {installed
                        ? t.installed
                        : inPack(entry)
                          ? t.inPack
                          : t.catalogLocal}
                    </small>
                  )}
                </div>
                <div className="season-body">
                  <h2>{name}</h2>
                  {variant ? (
                    <details>
                      <summary>
                        {variant.file} · {bytes(variant.size, language)}
                      </summary>
                      <code>SHA-256 · {variant.sha256}</code>
                      {!owned && !inPack(entry) && canInstall && (
                        <button
                          className="button"
                          onClick={() => {
                            setFailure("");
                            setChoice(entry);
                          }}
                        >
                          {t.pickSeason}
                        </button>
                      )}
                    </details>
                  ) : (
                    <p>{t.catalogNoFile}</p>
                  )}
                  <div className="season-actions">
                    <button
                      className="button"
                      disabled={!desktop}
                      onClick={() => setPreview(entry)}
                    >
                      <Play size={14} />
                      {hash ? t.catalogWatch : t.catalogCompilation}
                    </button>
                    {chooseButton(entry)}
                  </div>
                </div>
              </article>
            );
          })}
        </div>
      ) : (
        <div className="empty-state">
          <Search size={32} />
          <h2>
            {onlyFavorites && !favoriteCount ? t.favoritesEmpty : t.noResults}
          </h2>
          <button
            className="button"
            onClick={() => {
              setFilter("all");
              setOnlyFavorites(false);
              setQuery("");
            }}
          >
            {t.reset}
          </button>
        </div>
      )}
      {preview && (
        <Dialog
          title={`${t.season} ${preview.season} · ${nameOf(preview)}`}
          closeLabel={t.close}
          onClose={() => setPreview(null)}
        >
          <SeasonPlayer
            slot={cardKey(preview)}
            video={preview.variant?.video}
            title={nameOf(preview)}
            language={language}
          />
          <div className="preview-bottom">
            <p>{reason ?? t.previewOnly}</p>
            {chooseButton(preview)}
          </div>
        </Dialog>
      )}
      {choice && (
        <Dialog
          title={nameOf(choice)}
          closeLabel={t.close}
          onClose={() => setChoice(null)}
        >
          {!canInstall ? (
            <>
              <p className="dialog-text">{reason}</p>
              <button className="button primary" onClick={settings}>
                {t.settings}
              </button>
            </>
          ) : (
            <>
              {failure && (
                <p className="dialog-text text-warning" role="alert">
                  {failure}
                </p>
              )}
              <p className="dialog-text">
                {choice.variant ? t.pickSeasonHint : t.pickEarlyHint}
              </p>
              {choice.variant && (
                <div className="file-reference">
                  <strong>{choice.variant.file}</strong>
                  <code>{choice.variant.sha256}</code>
                </div>
              )}
              {personal(choice).length > 0 && (
                <>
                  <p className="dialog-text">{t.personalHint}</p>
                  <div className="candidate-list">
                    {personal(choice).map((intro) => (
                      <button
                        key={intro.id}
                        className="candidate"
                        disabled={intro.id === data.current_hash}
                        onClick={() => {
                          setChoice(null);
                          install(intro.id, intro.title);
                        }}
                      >
                        <strong>{intro.title}</strong>
                        <span>
                          {bytes(intro.size, language)} ·{" "}
                          {intro.id.slice(0, 16)}…
                        </span>
                      </button>
                    ))}
                  </div>
                </>
              )}
              <div className="dialog-actions">
                <button
                  className="button subtle"
                  onClick={() => setChoice(null)}
                >
                  {t.cancel}
                </button>
                <button
                  className="button primary"
                  onClick={() => {
                    setChoice(null);
                    void prepare(
                      choice.season,
                      choice.variant?.sha256 ?? null,
                      false,
                    );
                  }}
                >
                  <FolderOpen size={16} />
                  {t.pickSeason}
                </button>
                {failure && (
                  <button
                    className="button primary"
                    onClick={() => void choose(choice)}
                  >
                    {t.retryDownload}
                  </button>
                )}
              </div>
            </>
          )}
        </Dialog>
      )}
    </>
  );
}
