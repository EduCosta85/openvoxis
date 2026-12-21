import {invoke} from "@tauri-apps/api/core";
import {useEffect,useState} from "react";

type Policy={expiry:number;due:boolean;eligible:boolean;deleted:boolean};
export function Retention({id,pt,onDeleted}:{id:string;pt:boolean;onDeleted:()=>void}){
 const [policy,setPolicy]=useState<Policy>();
 const [error,setError]=useState("");
 function check(days?:number,confirm=false){
   invoke<Policy>("retention",{id,days,confirm}).then(p=>{
     setPolicy(p);if(p.deleted)onDeleted();
   }).catch(e=>setError(String(e)));
 }
 useEffect(()=>{
   check();
   const timer=setInterval(()=>check(),3600000);
   return ()=>clearInterval(timer);
 },[id]);
 if(error)return <p role="alert">{error}</p>;
 if(!policy)return null;
 return <div className="filters">
   <span>{pt?"Revisar áudio":"Review audio"} · {policy.expiry<0?pt?"Sem prazo":"No deadline":new Date(policy.expiry).toLocaleDateString()}</span>
   <select value="" onChange={e=>check(Number(e.target.value))}>
     <option value="" disabled>{pt?"Alterar prazo":"Set deadline"}</option>
     <option value="-1">{pt?"Nunca apagar":"Keep forever"}</option>
     {[0,7,30,90,365].map(n=><option key={n} value={n}>{n} {pt?"dias":"days"}</option>)}
   </select>
   {!policy.eligible&&<p>{pt?"Áudio protegido até concluir todas as trilhas.":"Audio protected until all tracks have text."}</p>}
   {policy.due&&policy.eligible&&<button className="danger" onClick={()=>check(undefined,true)}>{pt?"Confirmar exclusão do áudio vencido":"Confirm removal of expired audio"}</button>}
 </div>
}
