import {invoke,convertFileSrc} from "@tauri-apps/api/core";
import {useState,useEffect} from "react";

type Frame={at:number;path?:string;text:string;error?:string};
export function Screens({id,at,pt,jump}:{id:string;at:number;pt:boolean;jump?:(time:number)=>void}){
 const [images,setImages]=useState<Frame[]>([]);
 const [busy,setBusy]=useState(false);
 const [clear,setClear]=useState(false);
 const [error,setError]=useState("");
 const mac=/Mac/.test(navigator.platform);
 async function refresh(){
   const raw=await invoke<string>("extra",{id,key:"screens"});
   setImages(raw?JSON.parse(raw):[]);
 }
 useEffect(()=>{void refresh().catch(e=>setError(String(e)))},[id]);
 async function action(mode:"capture"|"choose"|"delete"){
   setBusy(true);setError("");
   try{
     if(mode==="delete")await invoke("remove_content",{id,scope:"screens"});
     else await invoke("add_screen",{id,at:Math.floor(at),capture:mode==="capture"});
     await refresh();setClear(false);
   }catch(e){setError(String(e))}
   finally{setBusy(false)}
 }
 return <details>
   <summary>{pt?"Telas e texto reconhecido":"Screens and recognized text"} · {images.length}</summary>
   <fieldset disabled={busy}>
    {mac&&<button onClick={()=>action("capture")}>{pt?"Selecionar região":"Select region"}</button>}
    <button onClick={()=>action("choose")}>{pt?"Anexar PNG":"Attach PNG"}</button>
    {images.some(f=>f.path)&&<button className="danger" onClick={()=>clear?void action("delete"):setClear(true)}>
     {clear?pt?"Confirmar e manter o texto":"Confirm and keep text":pt?"Apagar imagens":"Remove images"}
    </button>}
   </fieldset>
   <p role="status">{busy?"…":error}</p>
   {images.map((frame,i)=><div key={i}>
     <button disabled={!jump} onClick={()=>jump?.(frame.at)}>{Math.floor(frame.at/60)}:{String(frame.at%60).padStart(2,"0")}</button>
     {frame.path?<details><summary><img loading="lazy" width="144" alt="" src={convertFileSrc(frame.path)}/></summary>
       <img loading="lazy" width="100%" alt={pt?"Captura":"Screenshot"} src={convertFileSrc(frame.path)}/></details>:<p>{pt?"Imagem removida":"Image removed"}</p>}
     {!!frame.error&&<p>{frame.error}</p>}
     {frame.text.length>320?<details><summary>{frame.text.slice(0,160)}…</summary><pre>{frame.text}</pre></details>:<pre>{frame.text}</pre>}
   </div>)}
 </details>
}
