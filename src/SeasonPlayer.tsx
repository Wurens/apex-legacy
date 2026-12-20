import { useEffect, useRef, useState } from "react";
import { Film, LoaderCircle } from "lucide-react";
import { dictionaries } from "./i18n";
import type { Language } from "./types";
import { previewStore } from "./preview-store";

export function SeasonPlayer({
  slot,
  video,
  title,
  language,
}: {
  slot: string;
  video?: string;
  title: string;
  language: Language;
}) {
  const t = dictionaries[language];
  const input = useRef<HTMLInputElement>(null);
  const [loading, setLoading] = useState(true);
  const [local, setLocal] = useState<Blob | null>(null);
  const [source, setSource] = useState("");
  const [ready, setReady] = useState(false);
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let active = true;
    previewStore(slot)
      .then((blob) => {
        if (active && blob) {
          setLocal(blob);
          setSaved(true);
        }
      })
      .catch(() => {
        if (active) setError(t.storageError);
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [slot, t]);
  useEffect(() => {
    if (!local) return;
    const url = URL.createObjectURL(local);
    setSource(url);
    return () => URL.revokeObjectURL(url);
  }, [local]);
  function select(blob: Blob | null) {
    setError("");
    setReady(false);
    setSaved(false);
    setSource("");
    setLocal(blob);
  }
  async function persist() {
    if (!local || busy) return;
    setBusy(true);
    try {
      await previewStore(slot, saved ? null : local);
      if (saved) select(null);
      else {
        setSaved(true);
        setError("");
      }
    } catch {
      setError(t.storageError);
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      <div className="season-screen">
        {loading || (local && !source) ? (
          <div className="player-state" role="status">
            <LoaderCircle className="spin" />
            {t.loading}
          </div>
        ) : local ? (
          <video
            key={source}
            src={source}
            controls
            playsInline
            autoPlay
            muted
            aria-label={title}
            onLoadedData={() => setReady(true)}
            onError={() => {
              setReady(false);
              setError(t.localVideoError);
            }}
          />
        ) : (
          <iframe
            title={title}
            src={
              "https://www.youtube-nocookie.com/embed/" +
              (video ?? "Cz6viv1f9VA") +
              "?playsinline=1&rel=0"
            }
            referrerPolicy="strict-origin-when-cross-origin"
            sandbox="allow-scripts allow-same-origin allow-presentation"
            allow="fullscreen; encrypted-media; picture-in-picture"
            allowFullScreen
          />
        )}
      </div>
      {error && (
        <p className="text-warning" role="alert">
          {error}
        </p>
      )}
      <div className="preview-options">
        <span>
          {local
            ? saved
              ? t.offlinePreview
              : t.personalPreview
            : video
              ? t.onlinePreview
              : t.earlyPreview}
        </span>
        {local && (
          <button
            className="button"
            disabled={busy}
            onClick={() => select(null)}
          >
            {t.onlinePreview}
          </button>
        )}
        {local && (ready || saved) && (
          <button
            className="button"
            disabled={busy}
            onClick={() => void persist()}
          >
            {saved ? t.removePreview : t.savePreview}
          </button>
        )}
        <input
          hidden
          ref={input}
          type="file"
          accept="video/mp4,.mp4"
          onChange={(event) => {
            const file = event.currentTarget.files?.[0];
            event.currentTarget.value = "";
            if (!file) return;
            if (
              !/\.mp4$/i.test(file.name) ||
              !file.size ||
              file.size > 256 * 1024 * 1024
            ) {
              setError(t.invalidPreview);
              return;
            }
            select(file.slice(0, file.size, "video/mp4"));
          }}
        />
        <button
          className="button"
          disabled={loading || busy}
          onClick={() => input.current?.click()}
        >
          <Film size={14} />
          {t.localPreview}
        </button>
      </div>
    </>
  );
}
