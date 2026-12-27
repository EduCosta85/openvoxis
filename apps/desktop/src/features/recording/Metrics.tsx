import {useState,useEffect} from "react";
import {invoke} from "@tauri-apps/api/core";

type Sample=[number,number,number,number|null,Record<string,[number,number]>,Record<string,[number|null,number,number|null]>,number|null];
export function Metrics({pt}:{pt:boolean}){
 const [samples,setSamples]=useState<Sample[]>([]);
 const [error,setError]=useState("");
 useEffect(()=>{
   let done=false;
   let timer:ReturnType<typeof setTimeout>;
   async function sample(){
     try{
       const reading=await invoke<Sample>("resources");
       if(!done){setError("");setSamples(old=>[...old.slice(-59),reading])}
     }catch(e){setError(String(e))}
     if(!done)timer=setTimeout(sample,2500);
   }
   void sample();
   return ()=>{done=true;clearTimeout(timer)}
 },[]);
 const latest=samples.at(-1);
 const roles:Record<string,string>=pt?{setup:"Instalação",import:"Importação",desktop:"Aplicativo",live:"Ao vivo",final:"Transcrição final",assistant:"Assistente",other:"Outros"}:{setup:"Setup",import:"Import",desktop:"Desktop",live:"Live",final:"Final transcription",assistant:"Assistant",other:"Other"};
 const seconds=(n:number|null)=>n===null?"—":n.toFixed(2)+" s";
 if(!latest||error)return <p>{error||"…"}</p>;
 return <div className="filters">
   {([0,1] as const).map(k=>{
      const max=Math.max(1,...samples.map(x=>x[k]));
      return <div key={k}>
        <b>{k===0?"CPU "+(samples.length<2?"…":latest[k].toFixed(1)+"%"):(latest[k]/1048576).toFixed(0)+" MiB"}</b>
        <svg viewBox="0 0 240 54" width="240" height="54" style={{display:"block"}}>
         <polyline points={samples.map((x,i)=>[4*i,52-x[k]*50/max].join(",")).join(" ")} fill="none" stroke="#227a64" strokeWidth="2"/>
        </svg>
      </div>
   })}
   <div>
     <b>{pt?"GPU do sistema":"System GPU"} · {latest[3]===null?(pt?"Indisponível":"Unavailable"):latest[3]+"%"}</b>
     <svg viewBox="0 0 240 54" width="240" height="54" style={{display:"block"}}>
       {samples.map((x,i)=>x[3]!==null&&<rect key={i} x={i*4} width={3} height={x[3]/2+1} y={52-x[3]/2} fill="#227a64"/>)}
     </svg>
   </div>
   <div><b>{pt?"Fila":"Queue"} · {latest[6]??"—"}</b>
     <svg viewBox="0 0 240 54" width="240" height="54" style={{display:"block"}}>
       {samples.map((x,i)=>x[6]!==null&&<rect key={i} x={i*4} width={3} height={x[6]*50/Math.max(1,...samples.map(s=>s[6]??0))+1} y={52-x[6]*50/Math.max(1,...samples.map(s=>s[6]??0))} fill="#227a64"/>)}
     </svg>
   </div>
   <div>{Object.entries(latest[4]||{}).map(([key,[cpu,mem]])=><p key={key}>{roles[key]} · CPU {samples.length<2?"…":cpu.toFixed(1)+"%"} · {(mem/1048576).toFixed(0)} MiB</p>)}</div>
   <div>{Object.entries(latest[5]||{}).map(([key,[lag,decode,voice]])=><p key={key}>{key} · {pt?"Atraso":"Lag"} {seconds(lag)} · {pt?"Transcrição":"Decode"} {seconds(decode)} · {pt?"Vozes":"Voices"} {seconds(voice)}</p>)}</div>
   <span>{latest[2]} {pt?"processos":"processes"}</span>
 </div>
}

export function StageTimes({id,pt}:{id:string;pt:boolean}){
 const [partial,setPartial]=useState(false);
 const [times,setTimes]=useState<Record<string,number>>({});
 useEffect(()=>{
   let stale=false;
   invoke<string>("extra",{id,key:"all_tracks"}).then(v=>{
     if(!stale)setPartial(v==="no");
   }).catch(()=>{if(!stale)setPartial(false)});
   invoke<string>("extra",{id,key:"durations"}).then(raw=>{
     if(!stale&&raw)setTimes(JSON.parse(raw));
   }).catch(()=>{if(!stale)setTimes({})});
   return ()=>{stale=true};
 },[id]);
 const labels:Record<string,string>=pt?
   {models:"Carregar modelos",language:"Idioma",decode:"Transcrição",voices:"Vozes"}:
   {models:"Load models",language:"Language",decode:"Transcription",voices:"Voices"};
 const stages=Object.entries(times).filter(([name,n])=>labels[name]&&Number.isFinite(n)&&n>=0);
 const warning=partial?<p role="status">{pt?"Não foi possível confirmar fala em todos os canais. O áudio fica protegido contra limpeza por prazo.":"Speech could not be confirmed on every channel. Audio is protected from expiry."}</p>:null;
 if(!stages.length)return warning;
 const max=Math.max(0.001,...stages.map(([,n])=>n));
 return <>{warning}<details>
   <summary>{pt?"Tempo por etapa":"Stage timings"}</summary>
   {stages.map(([name,n])=><p key={name}>{labels[name]} <meter aria-label={labels[name]} min={0} max={max} value={n}/> {n.toFixed(2)} s</p>)}
 </details></>
}
