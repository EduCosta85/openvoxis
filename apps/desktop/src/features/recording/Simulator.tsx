import {useEffect, useState} from "react";
import {sessions, type Session} from "../../ipc/sessions";
import {messages} from "../../locales";

function duration(ms: number) {
  const s = Math.floor(ms / 1000);
  return [Math.floor(s / 3600), Math.floor(s / 60) % 60, s % 60]
    .map(n => String(n).padStart(2, "0")).join(":");
}

export function Simulator() {
  const [lang, setLang] = useState<keyof typeof messages>(
    navigator.language.startsWith("pt") ? "pt-BR" : "en"
  );
  const t = messages[lang];
  const [rows, setRows] = useState<Session[]>([]);
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const [tick, setTick] = useState(0);
  const active = rows.find(row => row.status === "running");
  const past = rows.filter(row => row !== active);

  async function run(action: "start" | "stop" | "list") {
    setBusy(true);
    try {
      setRows(await sessions(action, active?.id));
      setTick(0);
      setError("");
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => { void run("list"); }, []);
  useEffect(() => { document.documentElement.lang = lang; }, [lang]);
  useEffect(() => {
    if (!active) return;
    const start = performance.now();
    const timer = setInterval(() => setTick(performance.now() - start), 200);
    return () => clearInterval(timer);
  }, [active]);

  return <main>
    <header><strong>OpenVoxis</strong>
      <select aria-label={t.language} value={lang}
        onChange={e => setLang(e.target.value === "en" ? "en" : "pt-BR")}>
        <option value="en">English</option><option value="pt-BR">Português</option>
      </select>
    </header>
    <section>
      <small>{active ? t.running : t.demo}</small>
      <h1>{t.title}</h1><p>{t.detail}</p>
      <div role="timer">{duration(active ? active.duration_ms + tick : 0)}</div>
      {error && <p role="alert">{error}</p>}
      <button disabled={busy} onClick={() => run(error ? "list" : active ? "stop" : "start")}>
        {error ? t.retry : active ? t.stop : t.start}
      </button>
    </section>
    <h2>{t.history}</h2>
    {!busy && !past.length && <p>{t.empty}</p>}
    {past.map(row => <article key={row.id}>
      <time>{new Date(row.started_ms).toLocaleString(lang)}</time>
      <span>{row.status === "interrupted" ? "—" : duration(row.duration_ms)}</span>
      <b>{t[row.status]}</b>
    </article>)}
  </main>;
}
