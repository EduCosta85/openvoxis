import {invoke} from "@tauri-apps/api/core";
import {useEffect,useState} from "react";

type Policy={pendingDays?:number|null;invalid:boolean;expiry:number;due:boolean;eligible:boolean;deleted:boolean};
export function Retention({id,pt,onDeleted}:{id:string;pt:boolean;onDeleted:()=>void}){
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
     policy.invalid?(pt?"Prazo inválido. Escolha um novo prazo.":"Invalid deadline. Set a new deadline."):policy.expiry<0?pt?"Sem prazo":"No deadline":new Date(policy.expiry).toLocaleDateString()}</span>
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

export function DueAudio({rows,pt}:{rows:{id:string;title:string;started_ms:number}[];pt:boolean}){
 const [due,setDue]=useState<string[]>([]);
 const [error,setError]=useState("");
 useEffect(()=>{
   let generation=0;
   const refresh=()=>{
     const current=++generation;
     invoke<string[]>("due_audio").then(ids=>{
       if(current===generation){setDue(ids);setError("")}
     }).catch(e=>{if(current===generation)setError(String(e))});
   };
   refresh();
   const timer=setInterval(refresh,3600000);
   window.addEventListener("retention-changed",refresh);
   return ()=>{generation++;clearInterval(timer);window.removeEventListener("retention-changed",refresh)};
 },[rows]);
 if(error)return <p role="alert">{error}</p>;
 if(!due.length)return null;
 return <details>
   <summary>{pt?"Áudios com prazo vencido":"Expired audio"} · {due.length}</summary>
   <p>{pt?"Escolha manter, adiar ou apagar as trilhas. A transcrição permanece.":"Keep audio, extend the deadline or delete tracks. The transcript stays."}</p>
   {due.map(id=>{
     const row=rows.find(item=>item.id===id);
     return row&&<article key={id}>
       <strong>{row.title||new Date(row.started_ms).toLocaleString()}</strong>
       <Retention id={id} pt={pt} onDeleted={()=>setDue(old=>old.filter(key=>key!==id))}/>
     </article>;
   })}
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
