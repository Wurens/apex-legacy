import { useEffect, useState } from "react";
import {
  ArrowRight,
  ChevronLeft,
  ChevronRight,
  Play,
  FolderOpen,
  Film,
  History,
  CheckCircle2,
  Star,
  RefreshCw,
} from "lucide-react";
import { Dialog } from "./components";
import { SeasonPlayer } from "./SeasonPlayer";
import { catalogMatch, files } from "./Catalog";
import { Poster } from "./Posters";
import { bytes, date, dictionaries } from "./i18n";
import { command, desktop } from "./api";
import type { Snapshot, Page, Backup } from "./types";

type Movie = (typeof files)[number];

export function Overview({
  data,
  path,
  gameError,
  canChange,
  go,
  launch,
  install,
  restore,
  backupTitle,
}: {
  data: Snapshot;
  path: string;
  gameError: string | null;
  canChange: boolean;
  go: (page: Page) => void;
  launch: () => void;
  install: (movie: Movie) => void;
  restore: (backup: Backup) => void;
  backupTitle: (backup: Backup) => string;
}) {
  const { language, game, favorites } = data.settings;
  const t = dictionaries[language];
  const [preview, setPreview] = useState<Movie | null>(null);
  const [offset, setOffset] = useState(0);
  const [cover, setCover] = useState<{ id: string; url: string }>();
  const matched = catalogMatch(data.current_hash);
  const current = data.intros.find((i) => i.id === data.current_hash);
  useEffect(() => {
    let active = true;
    if (current?.cover && !matched)
      void command<string | null>("cover_data", { id: current.id })
        .then((url) => {
          if (active && url) setCover({ id: current.id, url });
        })
        .catch(() => {});
    return () => {
      active = false;
    };
  }, [current?.id, current?.cover, matched]);
  const local = new Set([
    ...data.bundled,
    ...data.intros.filter((i) => i.available).map((i) => i.id),
  ]);
  const available = files.filter((m) => local.has(m.variant.sha256));
  const picks = (available.length ? available : files)
    .filter((m) => m.variant.sha256 !== data.current_hash)
    .sort(
      (a, b) =>
        Number(favorites.includes(b.variant.sha256)) -
        Number(favorites.includes(a.variant.sha256)),
    );
  const first = Math.min(offset, Math.max(0, picks.length - 4));
  const shown = picks.slice(first, first + 4);
  const sample =
    matched ??
    (!game || gameError || !current
      ? (available.find((m) => m.season === 22) ?? picks[0])
      : undefined);
  const last =
    game &&
    data.backups.find(
      (b) => b.media_dir === game.media_dir && b.sha256 !== data.current_hash,
    );
  const size = matched?.variant.size ?? current?.size;
  const setup = !game || !!gameError;
  const title = !game
    ? t.connect
    : gameError
      ? t.introUnavailable
      : (matched?.title ?? current?.title ?? t.unknown);
  return (
    <div className="overview" data-testid="overview">
      <section className="now">
        {sample ? (
          <button
            className="screen"
            disabled={!desktop}
            aria-label={t.catalogWatch + " · " + sample.title}
            onClick={() => setPreview(sample)}
          >
            <Poster id={sample.variant.sha256} season={sample.season} />
            {!matched && (
              <span className="sample">
                {t.example} · {sample.title}
              </span>
            )}
            <span className="screen-play">
              <Play size={16} fill="currentColor" />
              {t.catalogWatch}
            </span>
          </button>
        ) : (
          <div className="screen custom-cover">
            {cover && cover.id === current?.id ? (
              <img src={cover.url} alt="" />
            ) : (
              <Film size={56} />
            )}
          </div>
        )}
        <div className="now-info">
          <div className="track-label">
            {setup ? t.selectedGame : t.current}
            {matched && (
              <span>
                {t.season} {matched.season}
              </span>
            )}
          </div>
          <h1 className={matched ? "track-title" : ""}>{title}</h1>
          <p className="track-note">
            {gameError ??
              (!game
                ? t.gamePathHint
                : matched
                  ? t.catalogMatch
                  : current
                    ? t.currentHint
                    : t.unknownHint)}
          </p>
          {game && (
            <div className="track-file">
              <button
                className="folder-link"
                title={path}
                onClick={() => go("settings")}
              >
                <FolderOpen size={15} />
                <span>{path}</span>
              </button>
              {data.current_hash && (
                <div>
                  <span>respawn.bik</span>
                  {size && <span>{bytes(size, language)}</span>}
                  <code title={data.current_hash}>
                    SHA-256 · {data.current_hash.slice(0, 10)}…
                  </code>
                </div>
              )}
            </div>
          )}
          <div className="track-controls">
            <button
              className="button primary"
              onClick={() => go(setup ? "settings" : "catalog")}
            >
              {setup ? t.chooseGame : t.packChoose}
              <ArrowRight size={16} />
            </button>
            {setup && (
              <button className="button" onClick={() => go("catalog")}>
                {t.allIntros}
              </button>
            )}
            {game && game.platform !== "manual" && (
              <button className="button" disabled={!canChange} onClick={launch}>
                <Play size={14} />
                {game.platform === "ea" ? t.launchEa : t.launch}
              </button>
            )}
          </div>
        </div>
      </section>
      {shown.length > 0 && (
        <section className="shelf">
          <div className="shelf-header">
            <h2>{available.length ? t.quickPick : t.catalogTitle}</h2>
            <button className="text-button" onClick={() => go("catalog")}>
              {t.allSeasons}
              <ArrowRight size={15} />
            </button>
            {picks.length > 4 && (
              <div>
                <button
                  className="icon-button"
                  aria-label={t.prior}
                  disabled={!first}
                  onClick={() => setOffset(Math.max(0, first - 4))}
                >
                  <ChevronLeft size={17} />
                </button>
                <button
                  className="icon-button"
                  aria-label={t.nextSet}
                  disabled={first + 4 >= picks.length}
                  onClick={() => setOffset(first + 4)}
                >
                  <ChevronRight size={17} />
                </button>
              </div>
            )}
          </div>
          <div className="shelf-grid">
            {shown.map((m) => (
              <button
                key={m.variant.sha256}
                className="shelf-item"
                disabled={!desktop}
                onClick={() => setPreview(m)}
              >
                <div className="still">
                  <Poster id={m.variant.sha256} season={m.season} />
                  <span>
                    <Play size={15} fill="currentColor" />
                  </span>
                </div>
                <div className="still-title">
                  <small>S{String(m.season).padStart(2, "0")}</small>
                  <strong>{m.title}</strong>
                  {favorites.includes(m.variant.sha256) && (
                    <Star size={14} fill="currentColor" />
                  )}
                </div>
              </button>
            ))}
          </div>
        </section>
      )}
      <section className="history-strip">
        <div>
          <History size={19} />
          <div>
            <h3>{t.previous}</h3>
            <p>
              {last
                ? backupTitle(last) + " · " + date(last.created_at, language)
                : t.backupHint}
            </p>
          </div>
          {last ? (
            <button
              className="text-button"
              disabled={!canChange}
              onClick={() => restore(last)}
            >
              <RefreshCw size={13} />
              {t.restore}
            </button>
          ) : (
            <button className="text-button" onClick={() => go("backups")}>
              {t.viewAll}
              <ArrowRight size={14} />
            </button>
          )}
        </div>
        <div>
          <CheckCircle2 size={19} />
          <div>
            <h3>{t.recent}</h3>
            <p>
              {data.activities.length
                ? t.activity[data.activities[0].kind] +
                  " · " +
                  date(data.activities[0].created_at, language)
                : t.noActivity}
            </p>
          </div>
          <button className="text-button" onClick={() => go("backups")}>
            {t.saved} · {data.backups.length}
          </button>
        </div>
      </section>
      {preview && (
        <Dialog
          title={t.season + " " + preview.season + " · " + preview.title}
          closeLabel={t.close}
          onClose={() => setPreview(null)}
        >
          <SeasonPlayer
            slot={preview.variant.sha256}
            video={preview.variant.video}
            title={preview.title}
            language={language}
          />
          <div className="preview-bottom">
            <p>{t.previewOnly}</p>
            {preview.variant.sha256 === data.current_hash ? (
              <span className="badge good">{t.installed}</span>
            ) : local.has(preview.variant.sha256) && game && !gameError ? (
              <button
                className="button primary"
                disabled={!canChange}
                onClick={() => {
                  setPreview(null);
                  install(preview);
                }}
              >
                {t.chooseSeason}
              </button>
            ) : (
              <button
                className="button"
                onClick={() => go(setup ? "settings" : "catalog")}
              >
                {setup ? t.chooseGame : t.allSeasons}
              </button>
            )}
          </div>
        </Dialog>
      )}
    </div>
  );
}
