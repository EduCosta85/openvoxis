import {invoke,convertFileSrc} from "@tauri-apps/api/core";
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
 const [target,setTarget]=useState("");
 const [name,setName]=useState("");
 const [error,setError]=useState("");
 const audio=useRef<HTMLAudioElement|null>(null);
 const token=useRef(0);
 const [listening,setListening]=useState("");
 function stop(){
   token.current++;
   audio.current?.pause();
   audio.current=null;
   setListening("");
 }
 useEffect(()=>()=>{token.current++;audio.current?.pause()},[]);
 async function listen(key:string){
   stop();
   if(listening===key)return;
   const request=token.current;
   setError("");setListening(key);
   try{
     const sample=await invoke<[string,number,number]|null>("voice_example",{id:key});
     if(request!==token.current)return;
     if(!sample)throw Error(pt?"Amostra indisponível. É preciso ter a trilha original e uma transcrição com vozes atualizada.":"No sample. Requires the original track and an updated speaker transcript.");
     const [path,start,length]=sample;
     const end=(start+length)/1000;
     const player=new Audio(convertFileSrc(path)+"#t="+start/1000+","+end);
     audio.current=player;
     player.ontimeupdate=()=>{if(token.current===request&&player.currentTime>=end)stop()};
     player.onended=player.onpause=()=>{if(token.current===request)stop()};
     await player.play();
   }catch(e){if(request===token.current){setError(String(e));stop()}}
 }
 function preview(key:string){
   return <button onClick={()=>listen(key)}>{listening===key?(pt?"Parar":"Stop"):(pt?"Ouvir":"Listen")} · {profiles[key]}</button>
 }
 const options=Object.entries(profiles);
 if(!options.length)return null;
 async function commit(merge:boolean){
   stop();
   try{
     refresh(await voices(merge?{id,target}:{id,name}),merge);
     setId("");setTarget("");setName("");setError("");
   }catch(e){setError(String(e))}
 }
 return <details onToggle={e=>{if(!e.currentTarget.open)stop()}}>
   <summary>{pt?"Banco de vozes":"Voice library"} · {options.length}</summary>
   <div className="filters">
   <select value={id} onChange={e=>{stop();setId(e.target.value);setName(profiles[e.target.value]||"");setTarget("")}}>
    <option value="">{pt?"Locutor":"Speaker"}</option>
    {options.map(([k,n])=><option key={k} value={k}>{n}</option>)}
   </select>
   {id&&<>
    {preview(id)}
    <input type="search" value={name} onChange={e=>setName(e.target.value)}/>
    <button disabled={!name.trim()} onClick={()=>commit(false)}>{pt?"Renomear":"Rename"}</button>
    <select value={target} onChange={e=>{stop();setTarget(e.target.value)}}>
     <option value="">{pt?"Mesclar com…":"Merge into…"}</option>
     {options.filter(([k])=>k!==id).map(([k,n])=><option key={k} value={k}>{n}</option>)}
    </select>
    {target&&preview(target)}
    {target&&<button className="danger" onClick={()=>commit(true)}>{pt?"Confirmar mesclagem":"Confirm merge"}</button>}
   </>}
   </div>
   {error&&<p role="alert">{error}</p>}
 </details>
}
