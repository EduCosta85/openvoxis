import {invoke,convertFileSrc} from "@tauri-apps/api/core";
import {useEffect, useState, useRef} from "react";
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
  const pt = lang === "pt-BR";
  const [mic,setMic] = useState(false);
  const [system,setSystem] = useState(false);
  const [levels,setLevels] = useState<number[]>([]);
  const [rows, setRows] = useState<Session[]>([]);
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const [tick, setTick] = useState(0);
  const active = rows.find(row => row.status === "running");
  const [query,setQuery]=useState("");
  const [stars,setStars]=useState(false);
  const past = rows.filter(row => row !== active && (!stars || row.starred) &&
    [row.title,row.notes,row.tags,row.transcript].join(" ").toLowerCase().includes(query.trim().toLowerCase()));

  async function run(action: "start" | "stop" | "list") {
    setBusy(true);
    try {
      setRows(await sessions(action, active?.id, mic, system));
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
    let canceled = false;
    const poll = setInterval(() => {
      invoke<number[]>("levels").then(v => { if (!canceled) setLevels(v); })
        .catch(e => {
          if (!canceled) {
            clearInterval(poll);
            setError(String(e));
            void sessions("list").then(setRows);
          }
        });
    }, 300);
    return () => { canceled = true; clearInterval(timer); clearInterval(poll); setLevels([]); };
  }, [active]);

  useEffect(() => {
    if (active) void invoke<string[]>("tracks",{id:active.id}).then(files => {
      setMic(files.some(f=>f.endsWith("mic.wav")));
      setSystem(files.some(f=>f.endsWith("system.wav")));
    });
  },[active]);
  const real = mic || system;
  return <main>
    <header><strong>OpenVoxis</strong>
      <select aria-label={t.language} value={lang}
        onChange={e => setLang(e.target.value === "en" ? "en" : "pt-BR")}>
        <option value="en">English</option><option value="pt-BR">Português</option>
      </select>
    </header>
    <section>
      <small>{active ? t.running : real ? "OpenVoxis" : t.demo}</small>
      <h1>{real ? pt ? "Gravação local" : "Local recording" : t.title}</h1>
      <fieldset disabled={busy || !!active}>
        <label><input type="checkbox" checked={mic} onChange={e=>setMic(e.target.checked)}/>{pt?"Microfone":"Microphone"}</label>
        <label><input type="checkbox" checked={system} onChange={e=>setSystem(e.target.checked)}/>{pt?"Áudio do sistema":"System audio"}</label>
      </fieldset>
      <p>{real ? pt ? "As trilhas ficam neste computador até remoção manual." : "Tracks stay on this computer until manually removed." : t.detail}</p>
      {levels.map((v,i)=><meter key={i} aria-label={mic && i===0?"Mic":"System"} value={v} max={100}/>)}
      <div role="timer">{duration(active ? active.duration_ms + tick : 0)}</div>
      {error && <p role="alert">{error}</p>}
      <button disabled={busy} onClick={() => run(error ? "list" : active ? "stop" : "start")}>
        {error ? t.retry : real ? active ? (pt?"Parar gravação":"Stop recording") : (pt?"Gravar":"Record") : active ? t.stop : t.start}
      </button>
    </section>
    <h2>{t.history}</h2>
    <div className="filters">
      <input type="search" placeholder={pt?"Buscar nas reuniões":"Search meetings"} value={query} onChange={e=>setQuery(e.target.value)}/>
      <label><input type="checkbox" checked={stars} onChange={e=>setStars(e.target.checked)}/>{pt?"Favoritas":"Favorites"}</label>
    </div>
    {!busy && !past.length && <p>{t.empty}</p>}
    {past.map(row => <div key={row.id}><article>
      <time>{row.starred && "★ "}{row.title && row.title+" · "}{new Date(row.started_ms).toLocaleString(lang)}</time>
      <span>{row.status === "interrupted" ? "—" : duration(row.duration_ms)}</span>
      <b>{t[row.status]}</b>
    </article><Tracks row={row} pt={pt} update={patch=>setRows(current=>current.map(item=>item.id===row.id?{...item,...patch}:item))}/></div>)}
  </main>;
}

function Tracks({row,pt,update}:{row:Session;pt:boolean;update:(patch:Partial<Session>)=>void}) {
  const {id}=row;
  const players = useRef<HTMLAudioElement[]>([]);
  const [at,setAt]=useState(0);
  const [playing,setPlaying]=useState(false);
  const anchor = useRef(0);
  function pause(){
    for(const player of players.current) player?.pause();
    setPlaying(false);
  }
  async function play(from:number){
    const audio = players.current.filter(Boolean);
    if (!audio.length) return;
    anchor.current = audio.reduce((longest,p,i)=>
      (p.duration || 0) > (audio[longest].duration || 0) ? i : longest,0);
    try {
      await Promise.all(audio.map(async p=>{
        if (Number.isFinite(p.duration) && p.duration<=from) return;
        p.currentTime=from;
        await p.play();
      }));
      setPlaying(true);
    } catch(e) {
      pause();
      setMessage(String(e));
    }
  }
  function follow(source:HTMLAudioElement,index:number){
    if (index!==anchor.current) return;
    setAt(source.currentTime);
    if (!playing || source.paused) return;
    players.current.forEach(p=>{
      if (p && p!==source && !p.paused && Math.abs(p.currentTime-source.currentTime)>0.15)
        p.currentTime=source.currentTime;
    });
  }
  const [paths,setPaths]=useState<string[]>([]);
  const [pending,setPending]=useState(false);
  const [message,setMessage]=useState("");
  const [draft,setDraft]=useState({title:row.title,notes:row.notes,tags:row.tags,starred:row.starred});
  useEffect(()=>{void invoke<string[]>("tracks",{id}).then(setPaths).catch(e=>setMessage(String(e)))},[id]);
  async function submit(transcribe:boolean){
    setPending(true);
    setMessage("");
    try {
      if (transcribe) {
        const transcript=await invoke<string>("transcribe",{id});
        update({transcript});
      } else {
        await invoke("edit",{id,...draft});
        update(draft);
      }
      setMessage(pt?"Salvo":"Saved");
    } catch(e){setMessage(String(e))}
    finally{setPending(false)}
  }
  return <details onToggle={e=>{if(!e.currentTarget.open) pause()}}>
    <summary>{pt?"Detalhes e anotações":"Details and notes"} · {paths.length} {pt?"trilha(s)":"track(s)"}</summary>
    {paths.length>0 && <div className="transport">
      <button type="button" onClick={()=>playing?pause():void play(at)}>
        {playing ? pt?"Pausar":"Pause" : pt?"Ouvir reunião":"Play meeting"}
      </button>
      <button type="button" onClick={()=>setDraft({...draft,notes:draft.notes+(draft.notes?"\n":"")+"["+duration(at*1000)+"] "})}>
        {pt?"Anotar em ":"Note at "}{duration(at*1000)}
      </button>
    </div>}
    {paths.map((path,index)=><label className="track" key={path}>
      {path.endsWith("mic.wav") ? pt?"Microfone":"Microphone" : pt?"Sistema":"System"}
      <audio controls preload="metadata" ref={el=>{if(el)players.current[index]=el}}
        onTimeUpdate={e=>follow(e.currentTarget,index)}
        onPlay={()=>{if(!playing)anchor.current=index}}
        onPause={e=>{if(playing && !e.currentTarget.ended)pause()}}
        onEnded={()=>{if(players.current.every(p=>p.paused)){setPlaying(false);setAt(0)}}}
        src={convertFileSrc(path)}/>
    </label>)}
    <div className="fields">
      <label>{pt?"Título":"Title"}<input value={draft.title} onChange={e=>setDraft({...draft,title:e.target.value})}/></label>
      <label>Tags<input value={draft.tags} onChange={e=>setDraft({...draft,tags:e.target.value})}/></label>
      <label>{pt?"Anotações":"Notes"}<textarea value={draft.notes} onChange={e=>setDraft({...draft,notes:e.target.value})}/></label>
      <label><input type="checkbox" checked={draft.starred} onChange={e=>setDraft({...draft,starred:e.target.checked})}/>{pt?"Favorita":"Favorite"}</label>
    </div>
    <button disabled={pending} onClick={()=>submit(false)}>{pt?"Salvar":"Save"}</button>
    {!!paths.length && <button disabled={pending} onClick={()=>submit(true)}>{pt?"Transcrever localmente":"Transcribe locally"}</button>}
    <p role="status">{pending?"…":message}</p>
    {row.transcript && <>
      <button onClick={()=>navigator.clipboard.writeText(row.transcript).catch(e=>setMessage(String(e)))}>
        {pt?"Copiar transcrição":"Copy transcript"}
      </button>
      {row.transcript.split("\n").map((line,index)=>{
        const match=/^\[(\d+):(\d+)\]/.exec(line);
        if(!match || !paths.length)return <p key={index}>{line}</p>;
        const seconds=Number(match[1])*60+Number(match[2]);
        return <button key={index} className="utterance" onClick={()=>void play(seconds)}>{line}</button>;
      })}
    </>}
  </details>;
}
