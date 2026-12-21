import {invoke} from "@tauri-apps/api/core";
import {useState} from "react";

export type Profiles=Record<string,string>;
export async function voices(args={}):Promise<Profiles>{
 return Object.fromEntries(await invoke<[string,string][]>("voice_bank",args));
}
export function showNames(text:string,profiles:Profiles){
 return text.replace(/\] (voice-[0-9a-f]{32}): /g,(original,id:string)=>profiles[id]?"] "+profiles[id]+": ":original);
}

export function Voices({profiles,refresh,pt}:{profiles:Profiles;refresh:(p:Profiles,merged:boolean)=>void;pt:boolean}){
 const [id,setId]=useState("");
 const [target,setTarget]=useState("");
 const [name,setName]=useState("");
 const [error,setError]=useState("");
 const options=Object.entries(profiles);
 if(!options.length)return null;
 async function commit(merge:boolean){
   try{
     refresh(await voices(merge?{id,target}:{id,name}),merge);
     setId("");setTarget("");setName("");setError("");
   }catch(e){setError(String(e))}
 }
 return <details>
   <summary>{pt?"Banco de vozes":"Voice library"} · {options.length}</summary>
   <div className="filters">
   <select value={id} onChange={e=>{setId(e.target.value);setName(profiles[e.target.value]||"");setTarget("")}}>
    <option value="">{pt?"Locutor":"Speaker"}</option>
    {options.map(([k,n])=><option key={k} value={k}>{n}</option>)}
   </select>
   {id&&<>
    <input type="search" value={name} onChange={e=>setName(e.target.value)}/>
    <button disabled={!name.trim()} onClick={()=>commit(false)}>{pt?"Renomear":"Rename"}</button>
    <select value={target} onChange={e=>setTarget(e.target.value)}>
     <option value="">{pt?"Mesclar com…":"Merge into…"}</option>
     {options.filter(([k])=>k!==id).map(([k,n])=><option key={k} value={k}>{n}</option>)}
    </select>
    {target&&<button className="danger" onClick={()=>commit(true)}>{pt?"Confirmar mesclagem":"Confirm merge"}</button>}
   </>}
   </div>
   {error&&<p role="alert">{error}</p>}
 </details>
}
