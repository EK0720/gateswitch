import { useState } from "react";
import { api, errText, Provider } from "../api";
import { shortReason, statusText } from "./ModelTable";
import { t } from "../i18n";

/** Type a model ID the gateway accepts but does not list. The name is tried first; it stays in the list after a fetch. */
export function AddModel({ provider, notify, onAdded, onClose }: { provider: Provider; notify: (m: string) => void; onAdded: (p: Provider, model: string) => void; onClose: () => void }) {
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const id = text.trim();

  async function add(force: boolean) {
    if (!id || busy) return;
    setBusy(true); setError("");
    try {
      const p = await api.addModel(provider.id, id, force);
      const r = p.probes?.[id];
      notify(r ? `${id}: ${statusText(r)}` : t("{model} added", { model: id }));
      onAdded(p, id);
    } catch (e) {
      setError(shortReason(errText(e)));
      setBusy(false);
    }
  }

  return (
    <div className="add-model">
      <input className="input" autoFocus spellCheck={false} autoComplete="off" placeholder="cc/claude-opus-5-6" aria-label={t("Model ID")}
        value={text} disabled={busy} onChange={(e) => { setText(e.target.value); setError(""); }}
        onKeyDown={(e) => { if (e.key === "Enter") add(false); if (e.key === "Escape") onClose(); }} />
      <button className="btn small primary" disabled={!id || busy} title={t("Sends one small request to check the name")} onClick={() => add(false)}>{busy ? t("Testing…") : t("Test and add")}</button>
      <button className="btn small" disabled={busy} onClick={onClose}>{t("Cancel")}</button>
      {error && (
        <span className="err">{error} <button className="link" onClick={() => add(true)}>{t("Add anyway")}</button></span>
      )}
    </div>
  );
}

/** Model row on the setup pages: pick from the list, or add one by hand. */
export function ModelField({ id, label, placeholder, provider, model, notify, onModel, onProvider }: {
  id: string; label: string; placeholder: string; provider: Provider | undefined; model: string;
  notify: (m: string) => void; onModel: (m: string) => void; onProvider: (p: Provider) => void;
}) {
  const [adding, setAdding] = useState(false);
  const models = provider?.models ?? [];
  const probe = provider?.probes?.[model];
  return (
    <div className="field">
      <label htmlFor={id}>{label}{!models.length ? <small>{t("Models not fetched, type one")}</small> : probe && probe.status !== "quota" ? <small>{statusText(probe)}</small> : null}</label>
      {!provider || !models.length ? (
        <input id={id} className="input" placeholder={placeholder} value={model} onChange={(e) => onModel(e.target.value.trim())} />
      ) : adding ? (
        <AddModel key={provider.id} provider={provider} notify={notify} onClose={() => setAdding(false)}
          onAdded={(p, m) => { onProvider(p); onModel(m); setAdding(false); }} />
      ) : (
        <div className="add-model">
          <select id={id} className="select" value={model} onChange={(e) => onModel(e.target.value)}>
            {!models.includes(model) && model && <option value={model}>{model}</option>}
            {models.map((m) => <option key={m}>{m}</option>)}
          </select>
          <button className="btn small" title={t("Add a model the gateway does not list")} onClick={() => setAdding(true)}>{t("Type a name")}</button>
        </div>
      )}
    </div>
  );
}
