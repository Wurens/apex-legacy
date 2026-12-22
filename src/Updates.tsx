import { useCallback, useEffect, useRef, useState } from "react";
import {
  ArrowUpCircle,
  Download,
  ExternalLink,
  RefreshCw,
  X,
} from "lucide-react";
import { command, desktop } from "./api";
import { bytes, dictionaries, errorMessage } from "./i18n";
import type { Language, Page } from "./types";

export type UpdateRequest = {
  version: string;
  preview: boolean;
  sha256: string;
};
type Release = {
  version: string;
  preview: boolean;
  newer: boolean;
  installer: { size: number; sha256: string } | null;
};
type Check =
  | { state: "idle" | "checking" }
  | { state: "failed"; error: unknown }
  | { state: "done"; release: Release | null };

export function Updates({
  automatic,
  language,
  page,
  open,
  pending,
  download,
}: {
  automatic: boolean;
  language: Language;
  page: Page;
  open: () => void;
  pending: boolean;
  download: (request: UpdateRequest) => void;
}) {
  const t = dictionaries[language];
  const [result, setResult] = useState<Check>({ state: "idle" });
  const [dismissed, setDismissed] = useState(false);
  const started = useRef(false);
  const check = useCallback(async () => {
    started.current = true;
    setResult({ state: "checking" });
    try {
      const release = await command<Release | null>("check_updates");
      setResult({ state: "done", release });
    } catch (error) {
      setResult({ state: "failed", error });
    }
  }, []);

  useEffect(() => {
    if (desktop && automatic && !started.current) void check();
  }, [automatic, check]);

  const release = result.state === "done" ? result.release : null;
  const summary = release
    ? [
        release.newer ? t.updateAvailable : t.noUpdate,
        release.version,
        release.preview ? `(${t.releasePreview})` : "",
      ]
        .join(" ")
        .trim()
    : t.updatesEmpty;
  const link = (
    <button className="button subtle" disabled={!desktop} onClick={open}>
      <ExternalLink size={15} />
      {t.viewReleases}
    </button>
  );
  const asset = release?.newer ? release.installer : null;
  const downloadButton = release && asset && (
    <button
      className="button primary"
      disabled={!desktop || pending}
      title={pending ? t.pendingTitle : t.updateDownloadHint}
      onClick={() =>
        download({
          version: release.version,
          preview: release.preview,
          sha256: asset.sha256,
        })
      }
    >
      <Download size={15} />
      {t.downloadUpdate} · {bytes(asset.size, language)}
    </button>
  );
  if (page === "home" && automatic && release?.newer && !dismissed) {
    return (
      <div className="notice" role="status">
        <ArrowUpCircle size={18} />
        <span>{summary}</span>
        {downloadButton || link}
        <button
          className="icon-button"
          aria-label={t.close}
          onClick={() => setDismissed(true)}
        >
          <X size={16} />
        </button>
      </div>
    );
  }
  if (page !== "about") return null;
  const checking = result.state === "checking";
  return (
    <section className="panel settings-section update-panel">
      <div className="settings-row">
        <div>
          <h3>{t.updates}</h3>
          <p
            role="status"
            className={result.state === "failed" ? "text-warning" : undefined}
          >
            {result.state === "failed"
              ? errorMessage(result.error, language)
              : checking
                ? t.checkingUpdates
                : result.state === "idle"
                  ? t.updatesIdle
                  : summary}
          </p>
        </div>
        <div className="update-actions">
          {!asset && link}
          <button
            className="button"
            disabled={!desktop || checking}
            onClick={() => void check()}
          >
            <RefreshCw size={15} className={checking ? "spin" : undefined} />
            {t.checkUpdates}
          </button>
        </div>
      </div>
      {asset && (
        <div className="settings-row">
          <div>
            <h3>{t.updateInstaller}</h3>
            <p>{t.updateDownloadHint}</p>
          </div>
          <div className="update-actions">
            {link}
            {downloadButton}
          </div>
        </div>
      )}
    </section>
  );
}
