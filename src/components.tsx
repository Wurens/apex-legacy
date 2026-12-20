import covers from "virtual:season-covers";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Check, Film, ImagePlus, Trash2, X } from "lucide-react";
import { command } from "./api";
import { bytes, dictionaries } from "./i18n";
import type { Intro, Language } from "./types";

export function Mark({ large = false }: { large?: boolean }) {
  return (
    <svg
      className={large ? "mark large" : "mark"}
      viewBox="0 0 48 48"
      fill="none"
      aria-hidden="true"
    >
      <path
        d="M9 10h10v28H9zM24 10h15v9H24zM24 24h15v14H24z"
        fill="currentColor"
      />
      <path d="M24 24l15 14H24V24Z" fill="#101114" />
    </svg>
  );
}
export function Dialog({
  title,
  children,
  onClose,
  closeLabel,
}: {
  title: string;
  children: ReactNode;
  onClose: () => void;
  closeLabel: string;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      className="dialog"
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <div className="dialog-heading">
        <h2>{title}</h2>
        <button
          className="icon-button"
          onClick={onClose}
          aria-label={closeLabel}
        >
          <X size={20} />
        </button>
      </div>
      {children}
    </dialog>
  );
}
export function IntroCard({
  intro,
  language,
  installed,
  canInstall,
  onInstall,
  onRemove,
  onCover,
}: {
  intro: Intro;
  language: Language;
  installed: boolean;
  canInstall: boolean;
  onInstall: () => void;
  onRemove: () => void;
  onCover: () => void;
}) {
  const t = dictionaries[language];
  const [cover, setCover] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    if (intro.cover)
      command<string | null>("cover_data", { id: intro.id })
        .then((value) => {
          if (alive) setCover(value);
        })
        .catch(() => {
          if (alive) setCover(null);
        });
    else setCover(null);
    return () => {
      alive = false;
    };
  }, [intro.id, intro.cover]);
  const artwork = cover ?? covers[intro.id];
  return (
    <article className={`intro-card ${installed ? "is-installed" : ""}`}>
      <div className={`cover-art variant-${(intro.season ?? 0) % 3}`}>
        {artwork ? (
          <img
            src={artwork}
            alt={`${t.preview}: ${intro.title}`}
            loading="lazy"
          />
        ) : (
          <>
            <div className="cover-grid" />
            <span className="cover-number">
              {String(intro.season ?? "AL").padStart(2, "0")}
            </span>
            <div className="cover-slash" />
            <Film className="cover-film" size={22} />
          </>
        )}
        {installed && (
          <span className="badge installed-badge">
            <Check size={12} />
            {t.installed}
          </span>
        )}
        <button
          className="cover-edit icon-button"
          onClick={onCover}
          aria-label={`${t.addCover}: ${intro.title}`}
          title={t.addCover}
        >
          <ImagePlus size={17} />
        </button>
      </div>
      <div className="card-content">
        <span className="eyebrow">
          {intro.season === null
            ? t.custom
            : `${t.season} ${String(intro.season).padStart(2, "0")}`}
        </span>
        <h3>{intro.title}</h3>
        <div className="card-meta">
          <span className={intro.available ? "file-status" : "text-warning"}>
            {intro.available ? t.available : t.unavailable}
          </span>
          <span>{bytes(intro.size, language)}</span>
        </div>
        <div className="card-actions">
          <button
            className={installed ? "button subtle" : "button"}
            disabled={installed || !canInstall || !intro.available}
            onClick={onInstall}
          >
            {installed ? <Check size={15} /> : <Film size={15} />}{" "}
            {installed ? t.installed : t.install}
          </button>
          <button
            className="icon-button"
            aria-label={`${t.remove}: ${intro.title}`}
            onClick={onRemove}
          >
            <Trash2 size={17} />
          </button>
        </div>
      </div>
    </article>
  );
}
