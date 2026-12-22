import { useEffect, useState } from "react";
import { api, errText, onModelsChanged, UpgradeOffer } from "../api";
import { Icon } from "../icons";
import { t, tr } from "../i18n";
import { shortReason } from "./ModelTable";

const APPS: Record<UpgradeOffer["app"], string> = { "claude-code": "Claude Code", "claude-desktop": "Claude Desktop" };

/** Keep our own sentence, shorten a raw JSON error after it. */
function reason(msg: string) {
  const i = msg.search(/HTTP \d+: /);
  return i < 0 ? msg : msg.slice(0, i) + shortReason(msg.slice(i));
}

/** "Opus 5.6 is available" for apps set up here. Nothing changes until the user clicks Switch. */
export function UpgradeBar({ app, notify, onSwitched }: { app?: UpgradeOffer["app"]; notify: (m: string) => void; onSwitched: () => void }) {
  const [offers, setOffers] = useState<UpgradeOffer[]>([]);
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");

  const load = () => { api.upgradeOffers().then(setOffers).catch(() => setOffers([])); };
  useEffect(() => { load(); return onModelsChanged(load); }, []);

  async function apply(o: UpgradeOffer) {
    setBusy(o.app); setError("");
    try {
      const r = await api.upgradeApply(o.app, o.to);
      load();
      notify(r.message);
      onSwitched();
    } catch (e) {
      setError(reason(tr(errText(e))));
      load(); // the gateway may have said the model does not exist
    } finally {
      setBusy("");
    }
  }

  async function skip(o: UpgradeOffer) {
    setError("");
    try { await api.upgradeSkip(o.app, o.provider_id, o.to); load(); } catch (e) { setError(errText(e)); }
  }

  const shown = offers.filter((o) => !app || o.app === app);
  return (
    <>
      {shown.map((o) => (
        <div className="card alert upgrade" key={o.app} role="status">
          <Icon name="spark" />
          <div>
            <b>{t("{model} is available", { model: o.to_label })}</b>
            <p>{t("{app} is using {model}", { app: APPS[o.app], model: o.from_label })} · {o.to} · {o.provider_name}</p>
          </div>
          <div className="upgrade-acts">
            <button className="btn small ghost" disabled={!!busy} onClick={() => skip(o)}>{t("Skip this version")}</button>
            <button className="btn small primary" disabled={!!busy} title={t("Sends one small request first and switches only if the model works. You can undo it on the Restore page.")} onClick={() => apply(o)}>
              {busy === o.app ? t("Testing…") : t("Switch")}
            </button>
          </div>
        </div>
      ))}
      {error && <div className="card banner err upgrade">{error}</div>}
    </>
  );
}
