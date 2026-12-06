import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { APP_VERSION, isTauri } from "./lib/api";
import { Lang } from "./lib/i18n";

type Candidate = { version: string; tag: string; size: number };
type Phase = "idle" | "checking" | "current" | "available" | "downloading" | "ready" | "installing" | "error";
type Progress = { received: number; total: number };

export default function UpdatePanel({ lang, showSettings }: { lang: Lang; showSettings: boolean }) {
  const ru = lang === "ru";
  const text = (russian: string, english: string) => ru ? russian : english;
  const [previews, setPreviews] = useState(() => localStorage.getItem("garlic-desk-update-channel") === "preview");
  const [phase, setPhase] = useState<Phase>("idle");
  const [update, setUpdate] = useState<Candidate | null>(null);
  const [detail, setDetail] = useState("");
  const [progress, setProgress] = useState(0);
  const [open, setOpen] = useState(false);
  const request = useRef(0);
  const check = useCallback(async (pre: boolean, manual: boolean) => {
    if (!isTauri) return;
    const current = ++request.current;
    setDetail("");
    setPhase("checking");
    try {
      const available = await invoke<Candidate | null>("desk_check_updates", { previews: pre });
      if (current !== request.current) return;
      setUpdate(available);
      setPhase(available ? "available" : "current");
      if (available) setOpen(true);
    } catch (error) {
      if (current !== request.current) return;
      setPhase(manual ? "error" : "idle");
      setDetail(String(error));
    }
  }, []);

  useEffect(() => {
    const initial = localStorage.getItem("garlic-desk-update-channel") === "preview";
    void check(initial, false);
    if (!isTauri) return;
    const remove = listen<Progress>("desk-update-progress", ({ payload }) => {
      if (payload.total > 0) setProgress(Math.floor(100 * payload.received / payload.total));
    });
    return () => { void remove.then(stop => stop()); };
  }, [check]);

  async function download() {
    setPhase("downloading");
    setDetail("");
    setProgress(0);
    try {
      await invoke("desk_download_update");
      setPhase("ready");
    } catch (error) {
      setDetail(String(error));
      setPhase("error");
    }
  }

  async function install() {
    setPhase("installing");
    try {
      await invoke("desk_install_update");
    } catch (error) {
      setDetail(String(error));
      setPhase("ready");
    }
  }

  const title = text("Обновления", "Updates");
  const busy = phase === "checking" || phase === "downloading" || phase === "installing";
  return <>
    {showSettings && <section className="card update-settings">
      <h2 className="card-title">{title}</h2>
      <p className="card-sub">{text("Установленная версия", "Installed version")} {APP_VERSION}</p>
      <label className="field" htmlFor="desk-update-channel">{text("Канал обновлений", "Update channel")}
        <select id="desk-update-channel" disabled={busy || phase === "ready"} value={previews ? "preview" : "stable"}
          onChange={event => {
            const channel = event.target.value;
            const preview = channel === "preview";
            localStorage.setItem("garlic-desk-update-channel", channel);
            setPreviews(preview);
            void check(preview, true);
          }}>
          <option value="stable">{text("Релизы", "Stable releases")}</option>
          <option value="preview">{text("Пререлизы", "Pre-releases")}</option>
        </select>
      </label>
      <div className="card-actions">
        <button type="button" className="btn btn-ghost" disabled={!isTauri || busy || phase === "ready"}
          onClick={() => void check(previews, true)}>{phase === "checking" ? text("Проверяем…", "Checking…") : text("Проверить обновления", "Check for updates")}</button>
        {update && (phase === "available" || phase === "ready" || phase === "error") &&
          <button type="button" className="btn btn-primary" onClick={() => setOpen(true)}>{text("Обновление", "Update")} {update.version}</button>}
      </div>
      {phase === "current" && <p className="hint" role="status">{text("У вас актуальная версия", "You’re up to date")}</p>}
      {detail && <p className="alert error" role="alert">{detail}</p>}
    </section>}
    {open && update && <div className="desk-update-overlay" role="presentation">
      <section className="card desk-update-dialog" role="dialog" aria-modal="true" aria-labelledby="desk-update-title">
        <h2 className="card-title" id="desk-update-title">{text("Обновление Garlic Desk", "Garlic Desk update")} {update.version}</h2>
        {phase === "downloading" ? <div className="desk-update-progress" role="status">
          <span>{text("Загрузка", "Downloading")}</span>
          <progress value={progress} max={100} aria-label={text("Ход загрузки", "Download progress")} />
          <span>{progress}%</span>
        </div> : <p className="card-sub">{phase === "ready" ? text("Файл загружен, подпись проверена.", "Downloaded and signature verified.") :
          `${text("Размер", "Size")} ${(update.size / 1048576).toFixed(1)} ${text("МБ", "MB")}`}</p>}
        {detail && <p className="alert error" role="alert">{detail}</p>}
        <div className="card-actions">
          <button type="button" className="btn btn-ghost" disabled={busy} onClick={() => setOpen(false)}>{text("Позже", "Later")}</button>
          {phase === "ready" || phase === "installing" ? <button type="button" className="btn btn-primary"
            disabled={busy} onClick={() => void install()}>{text("Установить", "Install")}</button> :
            <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void download()}>{text("Скачать", "Download")}</button>}
        </div>
      </section>
    </div>}
  </>;
}
