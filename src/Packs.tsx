import { useEffect, useState } from "react";
import { Gem, History, Pencil, Undo2 } from "lucide-react";
import { command, desktop } from "./api";
import { Dialog } from "./components";
import { date, dictionaries, errorMessage } from "./i18n";
import type { Language } from "./types";
import "./packs.css";

type Entry =
  | { kind: "add"; count: number }
  | { kind: "baseline"; count: number | null }
  | { kind: "shards" };
type Tracker = {
  revision: number;
  baseline: number | null;
  recorded: number;
  total: number | null;
  remaining: number | null;
  history: { created_at: number; action: Entry }[];
};

export function Packs({ language }: { language: Language }) {
  const t = dictionaries[language];
  const [data, setData] = useState<Tracker>();
  const [attempt, setAttempt] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>();
  const [amount, setAmount] = useState("");
  const [base, setBase] = useState("");
  const [dialog, setDialog] = useState<"baseline" | "shards" | null>(null);

  useEffect(() => {
    let active = true;
    command<Tracker>("pack_tracker", { revision: null, action: null })
      .then((result) => {
        if (active) setData(result);
      })
      .catch((reason) => {
        if (active) setError(reason);
      });
    return () => {
      active = false;
    };
  }, [attempt]);

  async function save(action: Entry | { kind: "undo" }) {
    if (!data || busy) return;
    setBusy(true);
    setDialog(null);
    try {
      const next = await command<Tracker>("pack_tracker", {
        revision: data.revision,
        action,
      });
      setData(next);
      if (action.kind === "add") setAmount("");
    } catch (reason) {
      setError(reason);
    } finally {
      setBusy(false);
    }
  }

  if (error)
    return (
      <div className="pack-row" role="alert">
        {errorMessage(error, language)}
        <button
          className="button"
          disabled={!desktop}
          onClick={() => {
            setData(undefined);
            setError(undefined);
            setAttempt((n) => n + 1);
          }}
        >
          {t.refresh}
        </button>
      </div>
    );
  if (!data) return <p role="status">{t.loading}</p>;
  const { baseline, recorded, total, remaining, history } = data;
  const validAmount =
    /^[0-9]{1,3}$/.test(amount) && Number(amount) > 0 && Number(amount) <= 500;
  const validBase = /^[0-9]{1,3}$/.test(base) && Number(base) < 500;
  return (
    <div className="packs-view" aria-busy={busy}>
      <section className="pack-summary panel">
        <div aria-live="polite">
          <h2>{total === null ? t.packsRecorded : t.packsProgress}</h2>
          <div className="pack-number">
            {total ?? recorded}
            {total !== null && <span> / 500</span>}
          </div>
          {total !== null && (
            <progress
              value={Math.min(total, 500)}
              max={500}
              aria-label={t.packsProgress}
            />
          )}
          <p className="subtitle">
            {remaining === null ? (
              t.packsUnknown
            ) : remaining === 0 ? (
              t.packsCheck
            ) : (
              <>
                {t.packsEstimate} <strong>{remaining}</strong>
              </>
            )}
          </p>
        </div>
        <div className="pack-row pack-base">
          {baseline !== null && (
            <span>
              {t.packsBase} <strong>{baseline}</strong> · {t.packsOpened}{" "}
              <strong>{recorded}</strong>
            </span>
          )}
          <button
            className="text-button"
            disabled={busy}
            onClick={() => {
              setBase(baseline?.toString() ?? "");
              setDialog("baseline");
            }}
          >
            <Pencil size={14} />
            {baseline === null ? t.packsSet : t.packsEdit}
          </button>
        </div>
      </section>
      <section className="pack-actions panel">
        <h2>{t.packsLog}</h2>
        <div className="pack-row">
          {[1, 5, 10].map((count) => (
            <button
              key={count}
              disabled={busy}
              className="button"
              onClick={() => void save({ kind: "add", count })}
            >
              +{count}
            </button>
          ))}
        </div>
        <form
          className="pack-row"
          onSubmit={(event) => {
            event.preventDefault();
            if (validAmount) void save({ kind: "add", count: Number(amount) });
          }}
        >
          <input
            type="number"
            min={1}
            max={500}
            step={1}
            required
            aria-label={t.packsAmount}
            placeholder={t.packsAmount}
            value={amount}
            disabled={busy}
            onChange={(event) => setAmount(event.target.value)}
          />
          <button className="button primary" disabled={!validAmount || busy}>
            {t.packsAdd}
          </button>
        </form>
        <p className="subtitle">{t.packsRules}</p>
        <button
          className="button subtle"
          disabled={busy || (baseline === 0 && recorded === 0)}
          onClick={() => setDialog("shards")}
        >
          <Gem size={16} />
          {t.packsShards}
        </button>
      </section>
      <section className="pack-history">
        <div className="pack-row">
          <h2>
            <History size={18} />
            {t.packsHistory}
          </h2>
          {history.length > 0 && (
            <button
              className="text-button"
              disabled={busy}
              onClick={() => void save({ kind: "undo" })}
            >
              <Undo2 size={15} />
              {t.packsUndo}
            </button>
          )}
        </div>
        {history.length === 0 && <p className="subtitle">{t.packsEmpty}</p>}
        <ol>
          {history
            .slice()
            .reverse()
            .map(({ created_at, action }, index) => (
              <li key={history.length - index} className="pack-row">
                <span>
                  {action.kind === "shards"
                    ? t.packsReset
                    : action.kind === "add"
                      ? t.packsOpened
                      : t.packsBase}
                </span>
                <strong>
                  {action.kind === "shards" ? (
                    <Gem size={16} />
                  ) : action.kind === "add" ? (
                    "+" + action.count
                  ) : (
                    (action.count ?? t.packsUnspecified)
                  )}
                </strong>
                <time dateTime={new Date(created_at * 1000).toISOString()}>
                  {date(created_at, language)}
                </time>
              </li>
            ))}
        </ol>
      </section>
      {dialog && (
        <Dialog
          title={dialog === "baseline" ? t.packsBase : t.packsConfirm}
          closeLabel={t.close}
          onClose={() => setDialog(null)}
        >
          {dialog === "baseline" ? (
            <form
              onSubmit={(event) => {
                event.preventDefault();
                if (validBase)
                  void save({ kind: "baseline", count: Number(base) });
              }}
            >
              <p className="dialog-text">{t.packsHint}</p>
              <input
                type="number"
                min={0}
                max={499}
                step={1}
                autoFocus
                required
                aria-label={t.packsBase}
                placeholder="0–499"
                value={base}
                onChange={(event) => setBase(event.target.value)}
              />
              <div className="dialog-actions">
                {baseline !== null && (
                  <button
                    type="button"
                    className="text-button"
                    onClick={() => void save({ kind: "baseline", count: null })}
                  >
                    {t.packsForget}
                  </button>
                )}
                <button
                  type="button"
                  className="button"
                  onClick={() => setDialog(null)}
                >
                  {t.cancel}
                </button>
                <button
                  className="button primary"
                  disabled={!validBase || Number(base) === baseline}
                >
                  {t.packsSave}
                </button>
              </div>
            </form>
          ) : (
            <>
              <p className="dialog-text">{t.packsConfirmText}</p>
              <div className="dialog-actions">
                <button className="button" onClick={() => setDialog(null)}>
                  {t.cancel}
                </button>
                <button
                  className="button primary"
                  onClick={() => void save({ kind: "shards" })}
                >
                  {t.packsRestart}
                </button>
              </div>
            </>
          )}
        </Dialog>
      )}
    </div>
  );
}
