import {meetingLabel} from "./library";
import {invoke} from "@tauri-apps/api/core";
import {useEffect,useState} from "react";

type Policy={pendingDays?:number|null;invalid:boolean;expiry:number;due:boolean;eligible:boolean;deleted:boolean};
export function Retention({zone,id,pt,onDeleted}:{zone:string;id:string;pt:boolean;onDeleted:()=>void}){
 const [policy,setPolicy]=useState<Policy>();
 const [confirming,setConfirming]=useState(false);
 const [error,setError]=useState("");
 function check(days?:number,confirm=false){
   invoke<Policy>("retention",{id,days,confirm,expectedExpiry:confirm?policy?.expiry:null}).then(p=>{
     setPolicy(p);setConfirming(false);setError("");
     if(p.deleted)onDeleted();
     if(days!==undefined||p.deleted)window.dispatchEvent(new CustomEvent("retention-changed",{detail:{id,deleted:p.deleted}}));
   }).catch(e=>setError(String(e)));
 }
 useEffect(()=>{
   check();
   const timer=setInterval(()=>check(),3600000);
   const changed=(evt:Event)=>{
     const info=(evt as CustomEvent).detail;
     if(info.deletedIds?.includes(id)){onDeleted();return}
     if(info.id===id){if(info.deleted)onDeleted();else check()}
     if(!info.id)check();
   };
   window.addEventListener("retention-changed",changed);
   return ()=>{clearInterval(timer);window.removeEventListener("retention-changed",changed)};
 },[id]);
 if(error)return <p role="alert">{error} <button onClick={()=>check()}>{pt?"Verificar novamente":"Refresh"}</button></p>;
 if(!policy)return null;
 return <div className="filters">
   <span>{pt?"Revisar áudio":"Review audio"} · {policy.pendingDays!=null&&policy.pendingDays>=0?
     (pt?"Após transcrição completa, revisar em ":"After full transcription, review in ")+policy.pendingDays+(pt?" dias":" days"):
     policy.invalid?(pt?"Prazo inválido. Escolha um novo prazo.":"Invalid deadline. Set a new deadline."):policy.expiry<0?pt?"Sem prazo":"No deadline":new Date(policy.expiry).toLocaleDateString(pt?"pt-BR":"en",{timeZone:zone||undefined})}</span>
   <select value="" onChange={e=>check(Number(e.target.value))}>
     <option value="" disabled>{pt?"Alterar prazo":"Set deadline"}</option>
     <option value="-1">{pt?"Nunca apagar":"Keep forever"}</option>
     {[0,7,30,90,180,365].map(n=><option key={n} value={n}>{n} {pt?"dias":"days"}</option>)}
   </select>
   <CustomDays pt={pt} apply={days=>check(days)}/>
   {!policy.eligible&&<p>{pt?"Áudio protegido. Verifique as trilhas e revisões pendentes.":"Audio protected. Check track coverage and pending reviews."}</p>}
   {policy.due&&policy.eligible&&<button className="danger" onClick={()=>confirming?check(undefined,true):setConfirming(true)}>{confirming?(pt?"Confirmar exclusão permanente":"Confirm permanent deletion"):(pt?"Excluir áudio vencido":"Delete expired audio")}</button>}
   {confirming&&<button onClick={()=>setConfirming(false)}>{pt?"Cancelar":"Cancel"}</button>}
 </div>
}

type ExpiredMedia={id:string;expiry:string;files:Record<string,string>;tracks:number;images:number;bytes:number};
type ReviewAction="keep"|"extend"|"delete";

export function DueAudio({zone,rows,pt}:{zone:string;rows:{id:string;title:string;started_ms:number}[];pt:boolean}){
 const [due,setDue]=useState<ExpiredMedia[]>([]);
 const [error,setError]=useState("");
 const [failure,setFailure]=useState("");
 const [action,setAction]=useState<ReviewAction>();
 const [busy,setBusy]=useState(false);
 const [later,setLater]=useState(false);
 const [retry,setRetry]=useState(0);
 const label=(a:string,b:string)=>pt?a:b;
 useEffect(()=>{
   let generation=0;
   const refresh=()=>{
     const current=++generation;
     invoke<ExpiredMedia[]>("due_audio").then(items=>{
       if(current===generation){setDue(items);setAction(undefined);setError("")}
     }).catch(e=>{if(current===generation){setError(String(e));setAction(undefined)}});
   };
   refresh();
   const timer=setInterval(()=>{setLater(false);refresh()},3600000);
   window.addEventListener("retention-changed",refresh);
   return ()=>{generation++;clearInterval(timer);window.removeEventListener("retention-changed",refresh)};
 },[rows,retry]);
 async function apply(){
   if(busy||!action)return;
   setBusy(true);setFailure("");
   try{
     await invoke("review_expired",{expected:due,action});
     setDue([]);
     const deletedIds=action==="delete"?due.map(item=>item.id):[];
     window.dispatchEvent(new CustomEvent("retention-changed",{detail:{deletedIds}}));
   }catch(e){
     setFailure(String(e));
     window.dispatchEvent(new CustomEvent("retention-changed",{detail:{reload:true}}));
   }finally{setAction(undefined);setBusy(false)}
 }
 if(error)return <p role="alert">{error} <button onClick={()=>setRetry(n=>n+1)}>{label("Tentar novamente","Retry")}</button></p>;
 if(!due.length)return failure?<p role="alert">{failure}</p>:null;
 const titles=new Map(rows.map(row=>[row.id,meetingLabel(row,pt?"pt-BR":"en",zone)]));
 const totals=due.reduce((sum,item)=>({tracks:sum.tracks+item.tracks,images:sum.images+item.images,bytes:sum.bytes+item.bytes}),{tracks:0,images:0,bytes:0});
 const summary=label("Mídia com prazo vencido","Expired media")+" · "+due.length+" · "+(totals.bytes/1048576).toFixed(1)+" MiB";
 if(later)return <button onClick={()=>setLater(false)}>{summary}</button>;
 const choices={keep:label("Guardar todas para sempre","Keep all forever"),extend:label("Adiar todas por 30 dias","Extend all by 30 days"),delete:label("Excluir áudios e telas da lista","Delete listed audio and screens")};
 return <details>
   <summary>{summary}</summary>
   <p>{totals.tracks} {label("trilha(s)","track(s)")} · {totals.images} {label("imagem(ns)","image(s)")}</p>
   <p>{label("O texto, as notas e as descrições das telas permanecem.","Transcripts, notes and screen descriptions will be kept.")}</p>
   {failure&&<p role="alert">{failure}</p>}
   <fieldset disabled={busy}>
    {due.map(item=><article key={item.id}>
      <strong>{titles.get(item.id)||item.id}</strong>
      <span>{item.tracks} {label("trilha(s)","track(s)")} · {item.images} {label("imagem(ns)","image(s)")} · {(item.bytes/1048576).toFixed(1)} MiB</span>
      {!action&&<Retention zone={zone} id={item.id} pt={pt} onDeleted={()=>setDue(old=>old.filter(entry=>entry.id!==item.id))}/>}
    </article>)}
    {action?<div role="alert">
      <p>{choices[action]} · {due.length} {label("reunião(ões)","meeting(s)")}</p>
      <button className={action==="delete"?"danger":""} onClick={()=>void apply()}>
        {action==="delete"?label("Confirmar exclusão permanente da lista","Confirm permanent batch deletion"):label("Confirmar novo prazo","Confirm retention change")}
      </button>
      <button onClick={()=>setAction(undefined)}>{label("Cancelar","Cancel")}</button>
    </div>:<div className="filters">
      {(["keep","extend","delete"] as const).map(choice=><button key={choice} className={choice==="delete"?"danger":""} onClick={()=>setAction(choice)}>{choices[choice]}</button>)}
      <button onClick={()=>setLater(true)}>{label("Decidir depois","Decide later")}</button>
    </div>}
   </fieldset>
 </details>;
}

export function CustomDays({pt,apply}:{pt:boolean;apply:(days:number)=>void}){
 const [raw,setRaw]=useState("");
 const valid=/^[1-9][0-9]{0,3}$/.test(raw)&&Number(raw)<=3650;
 return <details>
   <summary>{pt?"Outro prazo":"Custom deadline"}</summary>
   <label>{pt?"Dias (1 a 3650)":"Days (1 to 3650)"}
     <input type="number" min="1" max="3650" step="1" value={raw} onChange={e=>setRaw(e.target.value)}/>
   </label>
   <button type="button" disabled={!valid} onClick={e=>{
     if(!valid)return;
     apply(Number(raw));setRaw("");
     e.currentTarget.closest("details")?.removeAttribute("open");
   }}>{pt?"Aplicar prazo":"Apply deadline"}</button>
 </details>;
}
