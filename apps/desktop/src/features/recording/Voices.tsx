import {invoke} from "@tauri-apps/api/core";
import {useState,useRef,useEffect} from "react";

export type Profiles=Record<string,string>;
export async function voices(args={}):Promise<Profiles>{
 return Object.fromEntries(await invoke<[string,string][]>("voice_bank",args));
}
export function showNames(text:string,profiles:Profiles){
 return text.replace(/\] (voice-[0-9a-f]{32}): /g,(original,id:string)=>profiles[id]?"] "+profiles[id]+": ":original);
}

export function Voices({profiles,refresh,pt}:{profiles:Profiles;refresh:(p:Profiles,merged:boolean)=>void;pt:boolean}){
 const [id,setId]=useState("");
 const [group,setGroup]=useState<string[]>([]);
 const [counts,setCounts]=useState<Record<string,number>>({});
 const [saving,setSaving]=useState(false);
 const [name,setName]=useState("");
 const [error,setError]=useState("");
 const audio=useRef<HTMLAudioElement|null>(null);
 const url=useRef("");
 const token=useRef(0);
 const [listening,setListening]=useState("");
 function stop(){
   token.current++;
   audio.current?.pause();
   audio.current=null;
   if(url.current)URL.revokeObjectURL(url.current);
   url.current="";
   setListening("");
 }
 useEffect(()=>()=>{token.current++;audio.current?.pause();if(url.current)URL.revokeObjectURL(url.current)},[]);
 useEffect(()=>{
   if(!id)return;
   let current=true;
   void invoke<number>("voice_example",{id}).then(count=>{
     if(current)setCounts(old=>({...old,[id]:count}));
   }).catch(e=>{if(current)setError(String(e))});
   return ()=>{current=false};
 },[id]);
 async function listen(key:string,index:number){
   const selected=key+"-"+index;
   stop();
   if(listening===selected)return;
   const request=token.current;
   setError("");setListening(selected);
   try{
     const count=await invoke<number>("voice_example",{id:key});
     if(request!==token.current)return;
     setCounts(old=>({...old,[key]:count}));
     if(index>=count)throw Error(pt?"Amostra indisponível. É preciso ter a trilha original e uma transcrição com vozes atualizada.":"No sample. Requires the original track and an updated speaker transcript.");
     const bytes=await invoke<ArrayBuffer>("voice_clip",{id:key,index});
     if(request!==token.current)return;
     url.current=URL.createObjectURL(new Blob([bytes],{type:"audio/wav"}));
     const player=new Audio(url.current);
     audio.current=player;
     player.onerror=()=>{if(token.current===request){setError(pt?"Falha na reprodução":"Playback failed");stop()}};
     player.onended=player.onpause=()=>{if(token.current===request)stop()};
     await player.play();
   }catch(e){if(request===token.current){setError(String(e));stop()}}
 }
 function preview(key:string){
   return Array.from({length:counts[key]||1},(_,i)=>
     <button key={key+"-"+i} onClick={()=>listen(key,i)}>
       {listening===key+"-"+i?(pt?"Parar":"Stop"):(pt?"Ouvir":"Listen")} · {profiles[key]} · {i+1}
     </button>);
 }
 const options=Object.entries(profiles);
 if(!options.length)return null;
 async function commit(merge:boolean){
   stop();
   try{
     setSaving(true);
     refresh(await voices(merge?{id,group,name}:{id,name}),merge);
     setId("");setGroup([]);setCounts({});setName("");setError("");
   }catch(e){setError(String(e))}finally{setSaving(false)}
 }
 return <details onToggle={e=>{if(!e.currentTarget.open)stop()}}>
   <summary>{pt?"Banco de vozes":"Voice library"} · {options.length}</summary>
   <fieldset disabled={saving} className="filters">
   <select value={id} onChange={e=>{stop();setError("");setId(e.target.value);setName(profiles[e.target.value]||"");setGroup([])}}>
    <option value="">{pt?"Locutor":"Speaker"}</option>
    {options.map(([k,n])=><option key={k} value={k}>{n}</option>)}
   </select>
   {id&&<>
    {preview(id)}
    <input type="search" value={name} onChange={e=>setName(e.target.value)}/>
    <button disabled={!name.trim()} onClick={()=>commit(false)}>{pt?"Renomear":"Rename"}</button>
    <details onToggle={e=>{if(!e.currentTarget.open)stop()}}>
      <summary>{pt?"Agrupar outras vozes neste perfil":"Merge other voices into this profile"}</summary>
      {options.filter(([key])=>key!==id).map(([key,label])=><div key={key}>
        <label><input type="checkbox" checked={group.includes(key)} onChange={e=>{stop();setGroup(e.target.checked?[...group,key]:group.filter(k=>k!==key))}}/>{label}</label>
        {group.includes(key)&&preview(key)}
      </div>)}
      {!!group.length&&<>
        <p>{group.map(k=>profiles[k]).join(", ")} → {name} · {pt?"Altera o histórico e não pode ser desfeito.":"Changes meeting history and cannot be undone."}</p>
        <button className="danger" disabled={!name.trim()} onClick={()=>commit(true)}>{pt?"Confirmar agrupamento":"Confirm merge"}</button>
      </>}
    </details>
   </>}
   </fieldset>
   {error&&<p role="alert">{error}</p>}
 </details>
}
