import {glossaryTerms,speakerIndex,namedSpeakers,meetingLabel} from "./library";
import {ContextCards,type ContextCard} from "./ContextCards";
import {LegacySettings} from "./LegacySettings";
import {turnLimit} from "./legacy";
import {useSpeechProgress} from "./SpeechProgress";
import {groupTurns} from "./timeline";
import {NoteTools} from "./NoteTools";
import {Metadata} from "./Metadata";
import {SpeechSettings} from "./SpeechSettings";
import {ModelSettings} from "./ModelSettings";
import {Metrics,StageTimes} from "./Metrics";
import {CallPrompt} from "./CallPrompt";
import {timeline,currentSpeech,type Frame} from "./timeline";
import {Screens,ScreenCard} from "./Screens";
import {CustomDays,Retention,DueAudio} from "./Retention";
import {Voices,voices,showNames,type Profiles} from "./Voices";
import {Assistant} from "./Assistant";
import {Channel,invoke,convertFileSrc} from "@tauri-apps/api/core";
import {useEffect, useState, useRef, useMemo} from "react";
import {sessions, type Session} from "../../ipc/sessions";
import {messages} from "../../locales";

function duration(ms: number) {
  const s = Math.floor(ms / 1000);
  return [Math.floor(s / 3600), Math.floor(s / 60) % 60, s % 60]
    .map(n => String(n).padStart(2, "0")).join(":");
}

type Draft=Pick<Session,'title'|'notes'|'tags'|'starred'>;

export function Simulator() {
  const [lang, setLang] = useState<keyof typeof messages>(
    navigator.language.startsWith("pt") ? "pt-BR" : "en"
  );
  const t = messages[lang];
  const pt = lang === "pt-BR";
  const [automaticDefault,setAutomaticDefault]=useState(localStorage.getItem("assistant-default")!=="false");
  const [defaultTerms,setDefaultTerms]=useState(()=>localStorage.getItem("default-glossary")||"");
  const [terms,setTerms]=useState(defaultTerms);
  const [plan,setPlan]=useState({agenda:"",glossary:defaultTerms,cards:[] as ContextCard[],minutes:0,retentionDays:30,automatic:automaticDefault});
  const [assistantModel,setAssistantModel]=useState(localStorage.getItem("ollama")||"");
  useEffect(()=>{
    const sync=()=>setAssistantModel(localStorage.getItem("ollama")||"");
    window.addEventListener("assistant-model",sync);
    return ()=>window.removeEventListener("assistant-model",sync);
  },[]);
  const [backlogged,setBacklogged]=useState(false);
  const [manual,setManual]=useState(()=>localStorage.getItem("manual-transcription")==="true");
  const [live,setLive]=useState(true);
  const [settingsVersion,setSettingsVersion]=useState(0);
  const savedLanguage=()=>["pt","en"].includes(localStorage.getItem("speech-language")||"")?localStorage.getItem("speech-language")!:"";
  const [language,setLanguage]=useState(savedLanguage);
  const [liveTurns,setLiveTurns]=useState<[string,string][]>([]);
  const [warning,setWarning]=useState("");
  const defaultAcoustic=()=>/Mac/.test(navigator.platform)&&localStorage.getItem("default-acoustic")==="true"&&!localStorage.getItem("microphone");
  const [acoustic,setAcoustic]=useState(defaultAcoustic);
  const [mic,setMic] = useState(()=>localStorage.getItem("default-mic")==="true");
  const [input,setInput]=useState(localStorage.getItem("microphone")||"");
  const [devices,setDevices]=useState<[string,string][]>([]);
  function refreshInputs(){void invoke<[string,string][]>("inputs").then(setDevices).catch(e=>setWarning(String(e)))}
  useEffect(()=>{
    if(!mic)return;
    refreshInputs();
    window.addEventListener("focus",refreshInputs);
    return ()=>window.removeEventListener("focus",refreshInputs);
  },[mic]);

  const [system,setSystem] = useState(()=>localStorage.getItem("default-system")==="true");
  type Meter=[number,boolean,string|null,boolean];
  const [levels,setLevels] = useState<Meter[]>([]);
  const [metrics,setMetrics]=useState(false);
  const [savedZone,setZone]=useState(localStorage.getItem("zone")||"");
  const zones=useMemo(()=>Intl.supportedValuesOf("timeZone"),[]);
  const invalidZone=useMemo(()=>{
    if(!savedZone)return false;
    try{new Intl.DateTimeFormat(undefined,{timeZone:savedZone});return false}
    catch{return true}
  },[savedZone]);
  const zone=invalidZone?"":savedZone;
  const [checks,setChecks]=useState<{preferenceError?:string;platform:string;queue:number;model?:string;liveModel?:string;liveError?:string;worker?:string;ffmpeg:boolean;voices:boolean|null}>();
  const [diagnosticError,setDiagnosticError]=useState("");
  const blocked=useRef(true);
  async function check(){
    try{
      const result=await invoke<NonNullable<typeof checks>>("diagnostics");
      blocked.current=!!result.preferenceError;
      setDiagnosticError("");setChecks(result);
    }catch(e){blocked.current=true;setDiagnosticError(String(e));}
  }
  const recovery=!!diagnosticError||!!checks?.preferenceError;
  const drafts=useRef(new Map<string,Draft>());
  const [rows, setRows] = useState<Session[]>([]);
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  const [tick, setTick] = useState(0);
  const active = rows.find(row => row.status === "running");
  const [switching,setSwitching]=useState(false);
  async function addSource(output:boolean){
    if(!active||switching)return;
    setSwitching(true);
    try{
      await invoke("add_source",{id:active.id,system:output,input:""});
      if(output)setSystem(true);
      else{setInput("");setAcoustic(false);setMic(true)}
    }catch(e){setWarning(String(e))}
    finally{setSwitching(false)}
  }
  async function chooseInput(next:string){
    setSwitching(true);
    try{
      if(active)await invoke("switch_input",{id:active.id,input:next});
      setInput(next);
      localStorage.setItem("microphone",next);
      setWarning("");
    }catch(e){setWarning(String(e))}
    finally{setSwitching(false)}
  }
  const [profiles,setProfiles]=useState<Profiles>({});
  useEffect(()=>{
    let current=true;
    void voices().then(value=>{if(current)setProfiles(value)}).catch(e=>{if(current)setWarning(String(e))});
    return ()=>{current=false};
  },[rows]);
  const [query,setQuery]=useState("");
  const [stars,setStars]=useState(false);
  const [liveNote,setLiveNote]=useState("");
  const [liveNotes,setLiveNotes]=useState("");
  const [speaker,setSpeaker]=useState("");
  const [notesOnly,setNotesOnly]=useState(false);
  const [tag,setTag]=useState("");
  const [job,setJob]=useState("");
  const [failures,setFailures]=useState<string[]>([]);
  const processing=useRef(false);
  const [queued,setQueued]=useState<[string,number][]>([]);
  const [paused,setPaused]=useState(localStorage.getItem("pause-transcription")==="true");
  const pauseQueue=useRef(paused);
  const capturing=useRef(false);
  const refreshQueue=async()=>{
    const entries=await invoke<[string,number][]>("queue_state");
    setQueued(entries);
    return entries;
  };
  function toggleQueue(){
    const value=!paused;
    pauseQueue.current=value;
    setPaused(value);
    localStorage.setItem("pause-transcription",String(value));
    if(!value&&!active&&!review)void processQueue();
  }
  useEffect(()=>{
    void refreshQueue().catch(e=>setError(String(e)));
  },[rows]);
  const [review,setReview]=useState("");
  const tried=useRef(new Set<string>());
  useEffect(()=>{
    if(blocked.current||active||busy||job||review||!rows.length)return;
    let stale=false;
    invoke<string[]>("reviews").then(ids=>{
      if(stale)return;
      const next=ids.find(id=>!tried.current.has(id)&&rows.some(r=>r.id===id&&r.transcript.trim()));
      if(next){tried.current.add(next);setReview(next)}
    }).catch(e=>{if(!stale)setFailures(old=>[...old,String(e)])});
    return ()=>{stale=true};
  },[active,busy,job,review,rows,recovery]);
  const reviewing=rows.find(row=>row.id===review);
  function finishReview(problem?:string){
    if(problem)setFailures(old=>[...old,review.slice(0,8)+" · "+problem]);
    setReview("");
    window.dispatchEvent(new CustomEvent("retention-changed",{detail:{}}));
  }
  const library=useMemo(()=>rows.filter(row=>row!==active),[rows,active]);
  const people=useMemo(()=>speakerIndex(library),[library]);
  const names=useMemo(()=>namedSpeakers(people,profiles),[people,profiles]);
  const tags=new Map<string,number>();
  for(const row of library)for(const key of new Set(tagList(row.tags).map(t=>t.toLowerCase())))tags.set(key,(tags.get(key)||0)+1);
  const missingTag=!!tag&&!tags.has(tag),missingSpeaker=!!speaker&&!names.has(speaker);
  useEffect(()=>{
    if(missingTag)setTag("");
    if(missingSpeaker)setSpeaker("");
  },[missingTag,missingSpeaker]);
  const filterCount=[tag,speaker,stars,notesOnly,query.trim()].filter(Boolean).length;
  const past = rows.filter(row => row !== active && (!speaker||people.get(speaker)?.has(row.id)) && (!notesOnly||row.notes.trim()) && (!tag||tagList(row.tags).some(t=>t.toLowerCase()===tag)) && (!stars || row.starred) &&
    [row.id,row.title,row.notes,row.tags,showNames(row.transcript,profiles)].join(" ").toLowerCase().includes(query.trim().toLowerCase()));

  const speech=useSpeechProgress(pt,()=>{
    pauseQueue.current=true;setPaused(true);localStorage.setItem("pause-transcription","true");
  });
  async function processQueue(){
    if(blocked.current||processing.current||pauseQueue.current||capturing.current)return;
    processing.current=true;
    try{
      const ids=(await refreshQueue()).filter(([,tries])=>tries<3).map(([id])=>id);
      for(const [i,id] of ids.entries()){
        if(pauseQueue.current||capturing.current)break;
        setJob((pt?"Transcrevendo ":"Transcribing ")+(i+1)+"/"+ids.length);
        try{
          const transcript=await speech.transcribe(id);
          setRows(prev=>prev.map(row=>row.id===id?{...row,transcript}:row));
        }catch(e){
          if(String(e)==="Cancelled")break;
          setFailures(prev=>[...prev,id.slice(0,8)+" · "+String(e)]);
          if(String(e).includes("OPENVOXIS_"))break;
        }
      }
    }catch(e){setFailures(prev=>[...prev,String(e)])}
    finally{
      processing.current=false;setJob("");
      void refreshQueue().catch(e=>setError(String(e)));
    }
  }

  const [compact,setCompact]=useState(true);
  const [importScreens,setImportScreens]=useState(false);
  type ImportStep={index:number;total:number;file:string};
  const [importStep,setImportStep]=useState<ImportStep>();
  const importKey=useRef("");
  const [stoppingImport,setStoppingImport]=useState(false);
  async function cancelImport(){
    setStoppingImport(true);
    try{await invoke("cancel_assistant",{key:importKey.current})}
    catch(e){setStoppingImport(false);setError(String(e))}
  }
  async function importFiles(){
    setBusy(true);
    try{
      const key=crypto.randomUUID();
      importKey.current=key;
      const updates=new Channel<ImportStep>();
      updates.onmessage=value=>{if(importKey.current===key)setImportStep(value)};
      const failed=await invoke<string[]>("import_files",{zone,compact,screens:importScreens,key,updates});
      setImportScreens(false);
      setFailures(failed);
      await run("list");
    }catch(e){setFailures([String(e)])}
    finally{importKey.current="";setImportStep(undefined);setStoppingImport(false);setBusy(false)}
  }

  async function syncAfterFailure(reason:unknown){
    try{
      const data=await sessions("list");
      capturing.current=data.some(row=>row.status==="running");
      setRows(data);
      setFailures(previous=>[...previous,String(reason)]);
    }catch(refreshError){
      setError(String(reason)+" · "+String(refreshError));
    }
  }

  async function run(action: "start" | "stop" | "list") {
    setBusy(true);
    try {
      const data=await sessions(action, active?.id, mic, system, live&&!recovery, language, devices.some(([id])=>id===input)?input:"",acoustic,manual||recovery,action==="start"&&real?{...plan,model:plan.automatic&&live&&!manual&&!recovery?assistantModel.trim():""}:undefined);
      if(action==="start"&&real)setPlan({agenda:"",glossary:defaultTerms,cards:[] as ContextCard[],minutes:0,retentionDays:30,automatic:automaticDefault});
      capturing.current=data.some(r=>r.status==="running");
      setRows(data);
      if(!data.some(r=>r.status==="running"))void processQueue();
      setTick(0);
      setError("");
    } catch (e) {
      if(action==="list")setError(String(e));
      else await syncAfterFailure(e);
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => { void check().then(()=>run("list")); }, []);
  useEffect(() => { document.documentElement.lang = lang; }, [lang]);
  useEffect(() => {
    if (!active) return;
    setWarning("");setBacklogged(false);setLiveTurns([]);setLiveNotes(active.notes);setLiveNote("");
    const notePoll=setInterval(()=>invoke<string>("active_notes",{id:active.id}).then(value=>{
      if(!canceled)setLiveNotes(value);
    }).catch(()=>{}),3000);
    const livePoll=setInterval(()=>invoke<[[string,string][],string,boolean]>("live_text").then(([result,warning,delayed])=>{
      if(canceled)return;
      setLiveTurns(result);setBacklogged(!!delayed);
      if(warning)setWarning(pt?"Vozes ao vivo indisponíveis. Exibindo os canais de áudio.":"Live speaker identification unavailable. Showing audio channels.");
    }).catch(e=>setWarning(String(e))),1500);
    const start = performance.now();
    const timer = setInterval(() => setTick(performance.now() - start), 200);
    let canceled = false;
    const poll = setInterval(() => {
      invoke<Meter[]>("levels").then(v => { if (!canceled) setLevels(v); })
        .catch(e => {
          if (!canceled) {
            clearInterval(poll);
            canceled=true;
            void syncAfterFailure(e);
          }
        });
    }, 300);
    return () => { canceled = true; clearInterval(notePoll);clearInterval(livePoll); clearInterval(timer); clearInterval(poll); setLevels([]); };
  }, [active]);

  useEffect(() => {
    let stale=false;
    if (active) void invoke<string[]>("tracks",{id:active.id}).then(files => {
      if(stale)return;
      setMic(files.some(f=>f.endsWith("mic.wav")));
      setSystem(files.some(f=>f.endsWith("system.wav")));
    });
    return ()=>{stale=true};
  },[active]);
  const displayTurns=useMemo(()=>liveTurns.map(([id,line])=>({id,line:showNames(line,profiles)})),[liveTurns,profiles]);
  const real = mic || system;
  return <main>
    <header><strong>OpenVoxis</strong>
      <select aria-label={t.language} value={lang}
        onChange={e => setLang(e.target.value === "en" ? "en" : "pt-BR")}>
        <option value="en">English</option><option value="pt-BR">Português</option>
      </select>
    </header>
    {invalidZone&&<aside role="alert">
      <p>{pt?"Fuso salvo inválido. Usando o fuso do sistema.":"Invalid saved time zone. Using system time."} {Intl.DateTimeFormat().resolvedOptions().timeZone}</p>
      <button onClick={()=>{localStorage.removeItem("zone");setZone("")}}>{pt?"Manter fuso do sistema":"Keep system time zone"}</button>
    </aside>}
    {recovery&&<aside role="alert">
      <strong>{pt?"Configuração de transcrição inválida":"Invalid transcription settings"}</strong>
      <pre>{diagnosticError||checks?.preferenceError}</pre>
      <p>{pt?"Novas gravações ficam sem transcrição automática. A fila e a limpeza por prazo estão suspensas. Escolha outro modelo no diagnóstico ou tente novamente.":"New recordings use manual transcription. The queue and expiry cleanup are paused. Select a model in diagnostics or retry."}</p>
      <p>{Intl.DateTimeFormat().resolvedOptions().timeZone}</p>
      <button onClick={()=>void check().then(()=>processQueue())}>{t.retry}</button>
      <button disabled={!!active||busy} onClick={()=>{setMic(true);setSystem(true)}}>{pt?"Selecionar as duas trilhas":"Select both tracks"}</button>
    </aside>}
    <details onToggle={e=>{setMetrics(e.currentTarget.open);if(e.currentTarget.open)check()}}>
      <summary>{pt?"Diagnóstico local":"Local diagnostics"}</summary>
      <label>{pt?"Glossário padrão (um termo por linha)":"Default glossary (one term per line)"}
        <textarea maxLength={2000} value={terms} onChange={e=>setTerms(e.target.value)}/>
      </label>
      <small>{pt?"Salvo neste dispositivo para novas reuniões. Edite o glossário da próxima reunião separadamente.":"Stored on this device for new meetings. You can edit the next meeting’s glossary separately."}</small>
      <button disabled={terms===defaultTerms||busy} onClick={()=>{
        const value=glossaryTerms(terms);
        try{
          if(value)localStorage.setItem("default-glossary",value);
          else localStorage.removeItem("default-glossary");
          setPlan(old=>old.glossary===defaultTerms?{...old,glossary:value}:old);
          setDefaultTerms(value);
          setTerms(value);
        }catch(e){setWarning(String(e))}
      }}>{pt?"Salvar glossário padrão":"Save default glossary"}</button>
      <label><input type="checkbox" checked={automaticDefault} onChange={e=>{
        const enabled=e.target.checked;
        localStorage.setItem("assistant-default",String(enabled));setAutomaticDefault(enabled);
        setPlan(prev=>({...prev,automatic:enabled}));
      }}/>{pt?"Ativar coleta local por padrão quando houver um modelo escolhido":"Enable local collection by default when a model is selected"}</label>
      <LegacySettings pt={pt} zones={zones} disabled={!!active||!!job||busy||!!review} apply={()=>{
        setSettingsVersion(n=>n+1);setZone(localStorage.getItem("zone")||"");
        setLanguage(savedLanguage());setAcoustic(defaultAcoustic());
        if(localStorage.getItem("default-mic")!==null)setMic(localStorage.getItem("default-mic")==="true");
        if(localStorage.getItem("default-system")!==null)setSystem(localStorage.getItem("default-system")==="true");
        window.dispatchEvent(new Event("speech-preferences"));
      }}/>
      <SpeechSettings key={settingsVersion} pt={pt} disabled={!!active||!!job}/>
      <button disabled={busy||!!active||!!job} onClick={()=>{
        localStorage.setItem("default-mic",String(mic));localStorage.setItem("default-system",String(system));
        localStorage.setItem("default-acoustic",String(acoustic));
      }}>{pt?"Usar fontes atuais como padrão":"Use current sources as defaults"}</button>
      <ModelSettings disabled={!!active||!!job} model={checks?.model} liveModel={checks?.liveModel||checks?.liveError} refresh={check} pt={pt}/>
      {metrics&&checks?.platform==="macos"&&<CaptureAccess pt={pt}/>}
      {metrics&&checks?.platform==="windows"&&<p>{pt?"Confira o acesso ao microfone para aplicativos da área de trabalho nas configurações de privacidade do Windows.":"Check desktop app microphone access in Windows privacy settings."}</p>}
      {metrics&&<Metrics pt={pt}/>}
      <label>{pt?"Fuso de exibição e importação":"Display and import time zone"} <select value={zone} onChange={e=>{setZone(e.target.value);localStorage.setItem("zone",e.target.value)}}>
       <option value="">{pt?"Sistema":"System"}</option><option value="UTC">UTC</option>
       {zones.map(z=><option key={z} value={z}>{z}</option>)}
      </select></label>
      {checks&&<p>{checks.platform} · FFmpeg {checks.ffmpeg?"✓":"×"} · Whisper {checks.worker||"✓"} · ECAPA + ResNet {checks.voices===null?"—":checks.voices?"✓":"×"} · {pt?"Fila":"Queue"} {checks.queue}</p>}
    </details>
    <CallPrompt pt={pt} ready={!busy&&real} recording={!!active} act={()=>void run(active?"stop":"start")}/>
    <section>
      <small>{active ? t.running : real ? "OpenVoxis" : t.demo}</small>
      <h1>{real ? pt ? "Gravação local" : "Local recording" : t.title}</h1>
      <fieldset disabled={busy || !!active}>
        <label><input type="checkbox" checked={mic} onChange={e=>setMic(e.target.checked)}/>{pt?"Microfone":"Microphone"}</label>
        <label><input type="checkbox" checked={system} onChange={e=>setSystem(e.target.checked)}/>{pt?"Áudio do sistema":"System audio"}</label>
        {system&&<small>{pt?"A gravação pode incluir sons de outros aplicativos e saídas de áudio.":"Recording can include sounds from other apps and audio outputs."}</small>}
        {real&&!active&&<details>
          <summary>{pt?"Preparar reunião":"Prepare meeting"}</summary>
          <label>{pt?"Pauta, um assunto por linha":"Agenda, one topic per line"}<textarea maxLength={12000} value={plan.agenda} onChange={e=>setPlan({...plan,agenda:e.target.value})}/></label>
          <label>{pt?"Glossário":"Glossary"}<textarea maxLength={2000} value={plan.glossary} onChange={e=>setPlan({...plan,glossary:e.target.value})}/></label>
          <ContextCards pt={pt} cards={plan.cards} change={cards=>setPlan({...plan,cards})}/>
          <label>{pt?"Duração prevista em minutos":"Planned minutes"}<input type="number" min={1} max={1440} value={plan.minutes||""} onChange={e=>setPlan({...plan,minutes:Math.max(0,Math.min(1440,Math.floor(Number(e.target.value))))})}/></label>
          <label>{pt?"Revisar áudio após a transcrição":"Review audio after transcription"}
            <select value={plan.retentionDays} onChange={e=>setPlan({...plan,retentionDays:Number(e.target.value)})}>
              <option value="-1">{pt?"Nunca apagar":"Keep forever"}</option>
              <option value="0">{pt?"Assim que o texto for salvo":"As soon as the transcript is saved"}</option>
              {Array.from(new Set([7,30,90,180,365,plan.retentionDays])).filter(n=>n>0).sort((a,b)=>a-b).map(n=><option key={n} value={n}>{n} {pt?"dias":"days"}</option>)}
            </select>
          </label>
          <CustomDays pt={pt} apply={retentionDays=>setPlan({...plan,retentionDays})}/>
          <small>{pt?"Somente nesta gravação. Apagar exige sua confirmação.":"This recording only. Deletion requires confirmation."}</small>
          {!manual&&!recovery&&live&&<label><input type="checkbox" checked={plan.automatic} onChange={e=>setPlan({...plan,automatic:e.target.checked})}/>{pt?"Coletar com Ollama e revisar em segundo plano":"Collect with Ollama and review in background"}</label>}
          {!manual&&!recovery&&live&&plan.automatic&&<label>{pt?"Modelo local":"Local model"}<input value={assistantModel} onChange={e=>{setAssistantModel(e.target.value);localStorage.setItem("ollama",e.target.value.trim())}}/></label>}
        </details>}
        {real&&live&&!manual&&!recovery&&plan.automatic&&<small>{assistantModel.trim()&&!assistantModel.toLowerCase().includes("cloud")?
          (pt?"Coleta local e revisão final · ":"Local collection and final review · ")+assistantModel:
          (pt?"Coleta inativa. Escolha um modelo local ao preparar a reunião.":"Collection inactive. Choose a local model in meeting preparation.")}</small>}
        {real&&<label><input type="checkbox" disabled={recovery} checked={manual||recovery} onChange={e=>{setManual(e.target.checked);localStorage.setItem("manual-transcription",String(e.target.checked))}}/>{pt?"Gravar sem transcrição automática":"Record without automatic transcription"}</label>}
        {real&&!manual&&!recovery&&<><label><input type="checkbox" checked={live} onChange={e=>setLive(e.target.checked)}/>{pt?"Texto ao vivo":"Live text"}</label>
        <select aria-label={pt?"Idioma da fala":"Speech language"} value={language} onChange={e=>{setLanguage(e.target.value);localStorage.setItem("speech-language",e.target.value)}}>
          <option value="">{pt?"Automático":"Auto"}</option><option value="pt">Português</option><option value="en">English</option>
        </select></>}
      </fieldset>
        {mic&&/Mac/.test(navigator.platform)&&<label>
          <input type="checkbox" disabled={busy||!!active||!!input} checked={acoustic} onChange={e=>setAcoustic(e.target.checked)}/>
          {pt?"Redução de eco do macOS · exige microfone padrão e pode reduzir o volume dos outros aplicativos":"macOS voice processing · requires default input and may lower other apps’ volume"}
        </label>}
        {mic&&<select aria-label={pt?"Microfone":"Microphone"} disabled={busy||switching||acoustic} value={input} onFocus={refreshInputs} onChange={e=>void chooseInput(e.target.value)}>
          <option value="">{pt?"Padrão do sistema":"System default"}</option>
          {devices.map(([id,name])=><option key={id} value={id}>{name}</option>)}
          {input&&!devices.some(([id])=>id===input)&&<option value={input}>{active?(pt?"Ausente · confira o medidor":"Missing · check meter"):(pt?"Ausente · usando padrão":"Missing · using default")}</option>}
        </select>}
      <p>{real ? pt ? "As trilhas ficam neste computador. Revise o prazo após a transcrição." : "Tracks stay on this computer. Review the deadline after transcription." : t.detail}</p>
      {active&&real&&(!mic||!system)&&<button disabled={switching||busy} onClick={()=>void addSource(!system)}>
        {mic?(pt?"Adicionar áudio do sistema":"Add system audio"):(pt?"Adicionar microfone padrão":"Add default microphone")}
      </button>}
      {active&&levels.map(([v,muted,problem,output],i)=><div className="meter" key={i}>
         <span>{!output?"Mic":pt?"Sistema":"System"}</span><meter value={v} max={100}/>
         <button onClick={()=>invoke("mute",{id:active.id,index:i,value:!muted}).catch(e=>setWarning(String(e)))}>{muted?pt?"Reativar":"Unmute":pt?"Silenciar":"Mute"}</button>
         {problem&&<p role="alert">{pt?"Reconectando":"Reconnecting"} · {problem}</p>}
      </div>)}
      <div role="timer">{duration(active ? active.duration_ms + tick : 0)}</div>
      {error && <p role="alert">{error}</p>}
      <button disabled={busy} onClick={() => run(active ? "stop" : error ? "list" : "start")}>
        {error&&!active ? t.retry : real ? active ? (pt?"Parar gravação":"Stop recording") : (pt?"Gravar":"Record") : active ? t.stop : t.start}
      </button>
    </section>
    {active&&real&&<div key={active.id}>
      <button onClick={()=>invoke<string>("mark").then(setWarning).catch(e=>setWarning(String(e)))}>★ {pt?"Marcar":"Mark"} · {/Mac/.test(navigator.platform)?"⌃⌥⌘M":"Ctrl+Alt+Shift+M"}</button>
      <form className="filters" onSubmit={e=>{
        e.preventDefault();
        const note=liveNote;
        if(note.trim())void invoke<string>("active_notes",{id:active.id,note}).then(saved=>{
          setLiveNotes(saved);setLiveNote(current=>current===note?"":current);
        }).catch(err=>setWarning(String(err)));
      }}>
        <input value={liveNote} maxLength={2000} onChange={e=>setLiveNote(e.target.value)} placeholder={pt?"Anotação neste instante":"Note at this moment"}/>
        <button disabled={!liveNote.trim()}>{pt?"Salvar nota":"Save note"}</button>
      </form>
      {liveNotes&&<details><summary>{pt?"Notas e marcas":"Notes and marks"}</summary><pre>{liveNotes}</pre></details>}
      {warning&&<aside>{warning}</aside>}
      {!!displayTurns.length&&<div className="live">{displayTurns.map(turn=><div key={turn.id}>{turn.line}</div>)}</div>}
      <Screens live id={active.id} pt={pt} at={(active.duration_ms+tick)/1000}/>
      <Assistant backlogged={backlogged} elapsed={(active.duration_ms+tick)/1000} key={active.id} id={active.id} pt={pt} transcript={displayTurns.map(turn=>turn.line).join("\n")} turns={displayTurns} notes={liveNotes}/>
    </div>}
    <Voices profiles={profiles} pt={pt} refresh={(p,merged)=>{
      setProfiles(p);
      if(merged){setSpeaker("");void sessions("list").then(setRows);}
    }}/>
    <div className="library-head"><h2>{t.history}</h2>
      <label><input type="checkbox" checked={importScreens} disabled={busy||!!active||!!job} onChange={e=>setImportScreens(e.target.checked)}/>{pt?"Incluir telas e OCR do Recorder":"Include Recorder screenshots and OCR"}</label>
      <label><input type="checkbox" checked={compact} disabled={busy||!!active||!!job} onChange={e=>setCompact(e.target.checked)}/>{pt?"Importar mídia em M4A (AAC com perdas). Desmarque para WAV.":"Import media as M4A (lossy AAC). Uncheck for WAV."}</label>
      <button disabled={busy||!!active||!!job} onClick={importFiles}>{pt?"Importar arquivos":"Import files"}</button>
    </div>
    {importStep&&<section>
      <p role="status">{pt?"Importando":"Importing"} {importStep.index} / {importStep.total} · {importStep.file}</p>
      <progress aria-label={pt?"Arquivos processados":"Files processed"} value={importStep.index-1} max={importStep.total}/>
      <button disabled={stoppingImport} onClick={()=>void cancelImport()}>{stoppingImport?(pt?"Cancelando…":"Cancelling…"):(pt?"Cancelar importação":"Cancel import")}</button>
      <small>{pt?"As reuniões já importadas serão mantidas.":"Already imported meetings will be kept."}</small>
    </section>}
    {checks&&!recovery&&!active&&!busy&&!review&&!job&&<DueAudio zone={zone} rows={rows} pt={pt}/>}
    {(!!queued.length||paused||!!job)&&<section>
      <h3>{pt?"Fila de transcrição":"Transcription queue"} · {queued.length}</h3>
      <button disabled={!!review} onClick={toggleQueue}>{paused?(pt?"Retomar fila":"Resume queue"):job?(pt?"Pausar após esta reunião":"Pause after this meeting"):(pt?"Pausar fila":"Pause queue")}</button>
      {!recovery&&!paused&&!job&&<button disabled={!!active||!!review||busy||!queued.some(([,n])=>n<3)} onClick={()=>void processQueue()}>{pt?"Tentar pendentes":"Retry pending"}</button>}
      {queued.map(([id,n])=>{
        const entry=rows.find(r=>r.id===id);
        return <p key={id}>{entry?.title||id.slice(0,8)} · {pt?"Tentativas":"Attempts"} {n}{n>=3&&(pt?" · Use Transcrever localmente nos detalhes":" · Use Transcribe locally in details")}</p>
      })}
    </section>}
    <p role="status">{job}</p>{speech.status}
    {reviewing&&<aside>
      <p role="status">{pt?"Revisando transcrição final":"Reviewing final transcript"} · {reviewing.title||review.slice(0,8)}</p>
      <Assistant key={review} id={review} pt={pt} transcript={reviewing.transcript} notes={reviewing.notes} finish={finishReview}/>
    </aside>}
    {!!failures.length&&<aside role="alert">{failures.map((f,i)=><p key={i}>{f}</p>)}<button onClick={()=>setFailures([])}>OK</button></aside>}
    <div className="filters">
      <button disabled={busy||!!active||!!job} onClick={()=>void sessions("list").then(setRows).catch(e=>setError(String(e)))}>{pt?"Atualizar biblioteca":"Refresh library"}</button>
      <button onClick={()=>invoke("open_media",{id:null,track:null}).catch(e=>setError(String(e)))}>{pt?"Abrir pasta da biblioteca":"Open library folder"}</button>
      <input type="search" placeholder={pt?"Buscar nas reuniões":"Search meetings"} value={query} onChange={e=>setQuery(e.target.value)}/>
      <label><input type="checkbox" checked={stars} onChange={e=>setStars(e.target.checked)}/>{pt?"Favoritas":"Favorites"} ({library.filter(r=>r.starred).length})</label>
      <label><input type="checkbox" checked={notesOnly} onChange={e=>setNotesOnly(e.target.checked)}/>{pt?"Com notas":"Has notes"} ({library.filter(r=>r.notes.trim()).length})</label>
      <select value={tag} onChange={e=>setTag(e.target.value)}><option value="">{pt?"Todas as tags":"All tags"}</option>{Array.from(tags.keys()).sort().map(v=><option key={v} value={v}>{v} ({tags.get(v)})</option>)}</select>
      {!!names.size&&<select value={speaker} onChange={e=>setSpeaker(e.target.value)}>
        <option value="">{pt?"Todos os locutores":"All speakers"}</option>
        {Array.from(names).sort((a,b)=>a[1].localeCompare(b[1],lang)).map(([id,name])=><option key={id} value={id}>{name} · {people.get(id)?.size}</option>)}
      </select>}
      <span>{past.length} / {rows.length-(active?1:0)}</span>
      <button onClick={()=>{setSpeaker("");setQuery("");setStars(false);setNotesOnly(false);setTag("")}}>{pt?"Limpar":"Clear"} ({filterCount})</button>
    </div>
    {!busy && !past.length && <p>{t.empty}</p>}
    {past.map(row => <div key={row.id}><article>
      <time>{row.starred && "★ "}{meetingLabel(row,lang,zone)}</time>
      <span>{row.status === "interrupted" && !row.duration_ms ? "—" : duration(row.duration_ms)}</span>
      <b>{t[row.status]}</b>
    </article><Tracks zone={zone} drafts={drafts.current} raw={row.transcript} profiles={profiles} refresh={setProfiles} reviewing={review===row.id} row={{...row,transcript:showNames(row.transcript,profiles)}} pt={pt} locked={!!job||review===row.id||!!active} remove={()=>{drafts.current.delete(row.id);setRows(prev=>prev.filter(r=>r.id!==row.id))}} update={patch=>setRows(current=>current.map(item=>item.id===row.id?{...item,...patch}:item))}/></div>)}
  </main>;
}

function tagList(value:string){
  const unique=new Map<string,string>();
  for(const tag of value.split(",").map(t=>t.trim()))if(tag&&!unique.has(tag.toLowerCase()))unique.set(tag.toLowerCase(),tag);
  return Array.from(unique.values());
}

function Tracks({zone,drafts,raw,profiles,refresh,row,pt,update,locked,remove,reviewing}:{zone:string;drafts:Map<string,Draft>;raw:string;profiles:Profiles;refresh:(v:Profiles)=>void;reviewing:boolean;locked:boolean;remove:()=>void;row:Session;pt:boolean;update:(patch:Partial<Session>)=>void}) {
  const {id}=row;
  const players = useRef<HTMLAudioElement[]>([]);
  const [at,setAt]=useState(0);
  const [playing,setPlaying]=useState(false);
  const anchor = useRef(0);
  const linked=useRef(false);
  const playback=useRef(0);
  function pause(){
    ++playback.current;
    linked.current=false;
    for(const player of players.current) player?.pause();
    setPlaying(false);
  }
  async function play(from:number){
    if(!Number.isFinite(from)||from<0)return;
    const audio=players.current.filter(Boolean);
    if(!audio.length)return;
    const ready=audio.filter(p=>!Number.isFinite(p.duration)||p.duration>from);
    if(!ready.length){
      pause();setAt(0);
      setMessage(pt?"O áudio termina antes deste ponto.":"Audio ends before this point.");
      return;
    }
    const generation=++playback.current;
    linked.current=true;
    setMessage("");
    for(const p of audio)if(!ready.includes(p))p.pause();
    const longest=ready.reduce((a,b)=>(b.duration||0)>(a.duration||0)?b:a);
    anchor.current=players.current.indexOf(longest);
    setAt(from);
    setPlaying(true);
    try {
      await Promise.all(ready.map(p=>{
        p.currentTime=from;
        return p.play();
      }));
    } catch(e) {
      if(generation===playback.current){pause();setMessage(String(e))}
    }
  }
  function ended(){
    const remaining=players.current.findIndex(p=>p&&!p.paused&&!p.ended);
    if(remaining>=0){anchor.current=remaining;return}
    linked.current=false;setPlaying(false);setAt(0);
  }
  function follow(source:HTMLAudioElement,index:number){
    if (index!==anchor.current) return;
    setAt(source.currentTime);
    if (!linked.current || source.paused) return;
    players.current.forEach(p=>{
      if (p && p!==source && !p.paused && Math.abs(p.currentTime-source.currentTime)>0.15)
        p.currentTime=source.currentTime;
    });
  }
  const [paths,setPaths]=useState<string[]>([]);
  const [pending,setPending]=useState(false);
  const [message,setMessage]=useState("");
  const [draft,setDraft]=useState<Draft>(()=>drafts.get(row.id)??{title:row.title,notes:row.notes,tags:row.tags,starred:row.starred});
  const dirty=draft.title!==row.title||draft.notes!==row.notes||draft.tags!==row.tags||draft.starred!==row.starred;
  useEffect(()=>{
    if(dirty)drafts.set(row.id,draft);
    else drafts.delete(row.id);
  },[dirty,draft,drafts,row.id]);
  useEffect(()=>{
    function reload(){void invoke<string[]>("tracks",{id}).then(setPaths).catch(e=>setMessage(String(e)))}
    const changed=(event:Event)=>{
      const info=(event as CustomEvent).detail;
      if(info.reload||info.deletedIds?.includes(id))reload();
    };
    reload();
    window.addEventListener("retention-changed",changed);
    return ()=>window.removeEventListener("retention-changed",changed);
  },[id]);
  const [opened,setOpened]=useState(false);
  const [frames,setFrames]=useState<Frame[]>([]);
  const moments=useMemo(()=>opened?timeline(raw,draft.notes,frames):[],[opened,raw,draft.notes,frames]);
  const [rename,setRename]=useState<{first:number;key:string;name:string}>();
  async function renameSpeaker(){
    if(!rename||!rename.name.trim())return;
    setPending(true);
    try{
      refresh(await voices({id:rename.key,name:rename.name}));
      setRename(undefined);
      setMessage(pt?"Nome atualizado em todas as reuniões":"Name updated across meetings");
    }catch(e){setMessage(String(e))}
    finally{setPending(false)}
  }
  const [limit,setLimit]=useState(turnLimit);
  useEffect(()=>{
    const reload=()=>setLimit(turnLimit());
    window.addEventListener("speech-preferences",reload);
    return ()=>window.removeEventListener("speech-preferences",reload);
  },[]);
  const blocks=useMemo(()=>groupTurns(moments,limit),[moments,limit]);
  const current=currentSpeech(moments,at);
  const [followSpeech,setFollowSpeech]=useState(false);
  const timelinePanel=useRef<HTMLElement>(null);
  useEffect(()=>{
    if(!playing||!followSpeech||current<0)return;
    const line=timelinePanel.current?.querySelector('[aria-current="time"]');
    line?.scrollIntoView?.({block:"nearest"});
  },[playing,followSpeech,current]);
  const [find,setFind]=useState("");
  const noteField=useRef<HTMLTextAreaElement>(null);
  function annotate(seconds:number){
    setDraft(prev=>({...prev,notes:prev.notes+(prev.notes?"\n":"")+"["+duration(seconds*1000)+"] "}));
    requestAnimationFrame(()=>{const field=noteField.current;if(field){field.focus();field.setSelectionRange(field.value.length,field.value.length)}});
  }
  function copy(value:string){
    navigator.clipboard.writeText(value).then(()=>setMessage(pt?"Copiado":"Copied")).catch(e=>setMessage(String(e)));
  }
  const [scope,setScope]=useState("");
  async function erase(){
    pause();
    setPending(true);
    try{
      await invoke("remove_content",{id,scope});
      if(scope==="session")remove();
      else {
        players.current=[];
        setPaths(await invoke<string[]>("tracks",{id}));
        update({});
        window.dispatchEvent(new CustomEvent("retention-changed",{detail:{id,deleted:false}}));
      }
      setScope("");
    } catch(e){setMessage(String(e))}
    finally{setPending(false)}
  }
  const [retryLanguage,setRetryLanguage]=useState("saved");
  const speech=useSpeechProgress(pt);
  async function submit(transcribe:boolean){
    setPending(true);
    setMessage("");
    try {
      if (transcribe) {
        const transcript=await speech.transcribe(id,retryLanguage==="saved"?undefined:retryLanguage);
        update({transcript});
      } else {
        const saved={...draft,tags:tagList(draft.tags).join(", ")};
        await invoke("edit",{id,...saved});
        if(drafts.get(id)===draft)drafts.delete(id);
        setDraft(current=>current===draft?saved:current);
        update(saved);
      }
      setMessage(pt?"Salvo":"Saved");
    } catch(e){setMessage(String(e))}
    finally{setPending(false)}
  }
  return <details onToggle={e=>{setOpened(e.currentTarget.open);if(!e.currentTarget.open) pause()}}>
    <summary>{pt?"Detalhes e anotações":"Details and notes"} · {paths.length} {pt?"trilha(s)":"track(s)"}{dirty&&(pt?" · Alterações não salvas":" · Unsaved changes")}</summary>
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
      <button onClick={()=>invoke("open_media",{id,track:path.endsWith("mic.wav")?"mic":"system"}).catch(e=>setMessage(String(e)))}>{pt?"Abrir áudio":"Open audio"}</button>
      <button onClick={()=>invoke("reveal",{id,track:path.endsWith("mic.wav")?"mic":"system"}).catch(e=>setMessage(String(e)))}>{pt?"Mostrar arquivo":"Reveal file"}</button>
      <audio controls preload="metadata" ref={el=>{if(el)players.current[index]=el}}
        onTimeUpdate={e=>follow(e.currentTarget,index)}
        onPlay={()=>{if(!linked.current)anchor.current=index}}
        onPause={e=>{if(linked.current&&index===anchor.current&&e.currentTarget.paused&&!e.currentTarget.ended)pause()}}
        onEnded={ended}
        src={convertFileSrc(path)}/>
    </label>)}
    {!!paths.length&&!pending&&!locked&&<Retention zone={zone} key={id+"-"+row.transcript.length} id={id} pt={pt} onDeleted={()=>{pause();players.current=[];setPaths([])}}/>}
    {opened&&row.transcript&&<Metadata id={id} pt={pt} transcript={row.transcript} apply={value=>setDraft(prev=>({...prev,title:value.title,tags:value.tags.join(", ")||prev.tags}))}/>}
    {opened&&row.transcript&&!pending&&!locked&&<StageTimes id={id} pt={pt}/>}
    {opened&&<Screens onFrames={setFrames} id={id} pt={pt} at={at} jump={paths.length?t=>void play(t):undefined}/>}
    {opened&&!reviewing&&<Assistant jump={paths.length?t=>void play(t):undefined} key={id} id={id} pt={pt} transcript={row.transcript} notes={draft.notes}
      suggest={(title,tags)=>setDraft({...draft,title:title||draft.title,tags:tags||draft.tags})}/>}
    <div className="fields">
      <label>{pt?"Título":"Title"}<input value={draft.title} onChange={e=>setDraft({...draft,title:e.target.value})}/></label>
      <button onClick={()=>invoke("open_media",{id,track:null}).catch(e=>setMessage(String(e)))}>{pt?"Abrir pasta da reunião":"Open meeting folder"}</button>
      <label>Tags<input value={draft.tags} onChange={e=>setDraft({...draft,tags:e.target.value})}/></label>
      {tagList(draft.tags).map(tag=><button key={tag} aria-label={(pt?"Remover tag ":"Remove tag ")+tag} onClick={()=>setDraft({...draft,tags:tagList(draft.tags).filter(t=>t!==tag).join(", ")})}>{tag} ×</button>)}
      <label>{pt?"Anotações":"Notes"}<textarea ref={noteField} value={draft.notes} onChange={e=>setDraft({...draft,notes:e.target.value})}/></label>
      <NoteTools copy={copy} jump={paths.length?t=>void play(t):undefined} field={noteField} value={draft.notes} pt={pt} change={notes=>setDraft({...draft,notes})}/>
      <label><input type="checkbox" checked={draft.starred} onChange={e=>setDraft({...draft,starred:e.target.checked})}/>{pt?"Favorita":"Favorite"}</label>
    </div>
    {!!draft.notes&&<button onClick={()=>copy(draft.notes)}>{pt?"Copiar notas":"Copy notes"}</button>}
    <button disabled={pending} onClick={()=>submit(false)}>{pt?"Salvar":"Save"}</button>
    {!!paths.length&&<label>{pt?"Idioma desta tentativa":"Language for this attempt"}
      <select disabled={pending||locked} value={retryLanguage} onChange={e=>setRetryLanguage(e.target.value)}>
        <option value="saved">{pt?"Usar configuração da reunião":"Use meeting setting"}</option>
        <option value="">{pt?"Detectar por trilha":"Detect per track"}</option>
        <option value="pt">Português</option><option value="en">English</option>
      </select>
    </label>}
    {!!paths.length && <button disabled={pending||locked} onClick={()=>submit(true)}>{pt?"Transcrever localmente":"Transcribe locally"}</button>}
    <div className="filters">
      <select disabled={pending||locked} value={scope} onChange={e=>setScope(e.target.value)}>
        <option value="">{pt?"Excluir…":"Delete…"}</option>
        {paths.map(path=>path.endsWith("mic.wav")?<option key="mic" value="mic">{pt?"Só microfone":"Microphone only"}</option>:<option key="system" value="system">{pt?"Só sistema":"System only"}</option>)}
        {!!paths.length&&<option value="audio">{pt?"Todo o áudio":"All audio"}</option>}
        <option value="session">{pt?"Reunião inteira":"Entire meeting"}</option>
      </select>
      {scope&&<p>{pt?"Os perfis do banco global de vozes serão mantidos.":"Global voice profiles will be kept."} {scope==="session"?
        (pt?"A reunião, as telas, as notas e o texto serão excluídos.":"The meeting, screens, notes and transcript will be deleted."):
        (pt?"Telas, notas e transcrição serão mantidas.":"Screens, notes and transcript will be kept.")}</p>}
      {scope&&<button className="danger" disabled={pending||locked} onClick={erase}>{pt?"Confirmar exclusão permanente":"Confirm permanent deletion"}</button>}
    </div>
    {speech.status||<p role="status">{pending?"…":message}</p>}
    {row.transcript && <>
      <button onClick={()=>navigator.clipboard.writeText(row.transcript).catch(e=>setMessage(String(e)))}>
        {pt?"Copiar transcrição":"Copy transcript"}
      </button>
    </>}
    {!!moments.length&&<section ref={timelinePanel}>
      <h3>{pt?"Linha do tempo":"Timeline"}</h3>
      {!!paths.length&&<label><input type="checkbox" checked={followSpeech} onChange={e=>setFollowSpeech(e.target.checked)}/>{pt?"Acompanhar a fala durante a reprodução":"Scroll to current speech during playback"}</label>}
      <input type="search" placeholder={pt?"Buscar nas falas, notas e telas":"Find speech, notes and screens"} value={find} onChange={e=>setFind(e.target.value)}/>
      <label>{pt?"Falas por bloco":"Utterances per block"} <select value={limit} onChange={e=>{setLimit(Number(e.target.value));localStorage.setItem("turn-limit",e.target.value)}}>
        {[...new Set([1,3,6,10,15,limit])].sort((a,b)=>a-b).map(n=><option key={n}>{n}</option>)}
      </select></label>
      {blocks.map(({first,parts,speaker})=>{
        const lines=parts.map(m=>m.kind==="screen"?m.frame.text+" "+(m.frame.description||""):m.kind==="speech"?showNames(m.line,profiles):m.line);
        if(!lines.some(line=>line.toLowerCase().includes(find.trim().toLowerCase())))return null;
        return <div key={first} className={parts.length>1?"turn":undefined} data-current={current>=first&&current<first+parts.length}>
          {speaker&&profiles[speaker]&&/^voice-[0-9a-f]{32}$/.test(speaker)&&(
            rename?.first===first&&rename.key===speaker?<form className="filters" onSubmit={e=>{e.preventDefault();void renameSpeaker()}}>
              <label>{pt?"Nome em todas as reuniões":"Name across all meetings"} <input maxLength={80} value={rename.name} onChange={e=>setRename({...rename,name:e.target.value})}/></label>
              <button disabled={locked||pending||!rename.name.trim()}>{pt?"Salvar nome":"Save name"}</button>
              <button type="button" onClick={()=>setRename(undefined)}>{pt?"Cancelar":"Cancel"}</button>
            </form>:<button disabled={locked||pending} onClick={()=>setRename({first,key:speaker,name:profiles[speaker]})}>{pt?"Nomear locutor":"Name speaker"} · {profiles[speaker]}</button>
          )}
          {parts.length>1&&<header><strong>{speaker&&profiles[speaker]||speaker}</strong> · {parts.length} <button onClick={()=>copy(lines.join("\n"))}>{pt?"Copiar bloco":"Copy block"}</button></header>}
          {parts.map((m,i)=>m.kind==="screen"?
            <ScreenCard id={row.id} key={i} frame={m.frame} pt={pt} jump={paths.length?t=>void play(t):undefined}/>:
            <div key={i} className="moment"><button className={"utterance "+m.kind} aria-current={current===first+i?"time":undefined}
              disabled={!paths.length} onClick={()=>void play(m.at)}>{m.kind==="note"?"★ ":""}{lines[i]}</button>
              <button onClick={()=>copy(lines[i])}>{pt?"Copiar":"Copy"}</button>
              {m.kind==="speech"&&<button onClick={()=>annotate(m.at)}>{pt?"Anotar":"Add note"}</button>}
            </div>)}
        </div>
      })}
    </section>}
  </details>;
}

type Access = {microphone:"allowed"|"denied"|"restricted"|"unknown";screen:boolean;accessibility:boolean};
function CaptureAccess({pt}:{pt:boolean}){
  const [access,setAccess]=useState<Access|null>(null);
  const [checking,setChecking]=useState(false);
  const label=(a:string,b:string)=>pt?a:b;
  const allowed=label("Permitido","Allowed");
  const unavailable=label("Sem acesso","No access");
  const mic={allowed,denied:unavailable,restricted:label("Restrito","Restricted"),unknown:label("Ainda não solicitado","Not requested yet")};
  async function refresh(){
    setChecking(true);
    try{setAccess(await invoke<Access>("capture_access"))}
    catch{setAccess(null)}
    finally{setChecking(false)}
  }
  useEffect(()=>{void refresh()},[]);
  return <section>
    <b>{label("Permissões do OpenVoxis","OpenVoxis permissions")}</b>
    <div role="status">{checking?label("Verificando…","Checking…"):access?<ul>
      <li>{label("Microfone","Microphone")} · {mic[access.microphone]}</li>
      <li>{label("Captura de tela","Screen recording")} · {access.screen?allowed:unavailable}</li>
      <li>{label("Acessibilidade para detectar compartilhamento no Teams","Accessibility for Teams sharing detection")} · {access.accessibility?allowed:unavailable}</li>
    </ul>:label("Verificação indisponível","Check unavailable")}</div>
    {access&&(!access.screen||!access.accessibility||access.microphone!=="allowed")&&<p>{label("Revise as permissões necessárias em Ajustes do Sistema → Privacidade e Segurança. Se solicitado, reinicie o OpenVoxis após terminar a gravação.","Review required permissions in System Settings → Privacy & Security. If prompted, restart OpenVoxis after stopping your recording.")}</p>}
    <button disabled={checking} onClick={()=>void refresh()}>{label("Verificar permissões novamente","Recheck permissions")}</button>
  </section>
}
