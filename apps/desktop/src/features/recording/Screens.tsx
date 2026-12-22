import {invoke,convertFileSrc} from "@tauri-apps/api/core";
import {useState,useEffect,useRef} from "react";

import type {Frame} from "./timeline";
export function Screens({id,at,pt,jump,live,onFrames}:{onFrames?:(frames:Frame[])=>void;live?:boolean;id:string;at:number;pt:boolean;jump?:(time:number)=>void}){
 const [images,setImages]=useState<Frame[]>([]);
 const [busy,setBusy]=useState(false);
 const [clear,setClear]=useState(false);
 const [error,setError]=useState("");
 const [vision,setVision]=useState(localStorage.getItem("vision-model")||"");
 async function describe(expected:string){
   setBusy(true);setError("");
   try{
     localStorage.setItem("vision-model",vision);
     await invoke("describe_frame",{id,expected,model:vision.trim(),pt});
     await refresh();
   }catch(e){setError(String(e))}
   finally{setBusy(false)}
 }
 const [choices,setChoices]=useState<[string,string][]>([]);
 const [selected,setSelected]=useState("");
 const [similar,setSimilar]=useState(false);
 const [teamsOnly,setTeamsOnly]=useState(false);
 const [presenter,setPresenter]=useState("");
 const [watch,setWatch]=useState(false);
 const time=useRef(at);
 time.current=at;
 const label=(a:string,b:string)=>pt?a:b;
 async function list(){
   setBusy(true);setError("");setChoices([]);setSelected("");
   try{setChoices(await invoke<[string,string][]>("available_windows",{id}))}
   catch(e){setError(String(e))}
   finally{setBusy(false)}
 }
 useEffect(()=>{
   if(!live||!watch||!selected)return;
   let stopped=false;
   let previous="";
   setPresenter("");
   let timer:ReturnType<typeof setTimeout>;
   async function sample(){
     setBusy(true);setError("");
     try{
       const who=teamsOnly?await invoke<string>("share_signal",{id,target:selected}):"";
       if(stopped)return;
       if(teamsOnly&&who!==previous){
         await invoke("share_event",{id,name:who});
         if(stopped)return;
         previous=who;setPresenter(who);
       }
       if(!teamsOnly||who)await invoke("add_screen",{id,at:Math.floor(time.current),target:selected,capture:false,similar});
       await refresh();
       if(!stopped)timer=setTimeout(sample,5000);
     }catch(e){
       if(!stopped){setWatch(false);setError(String(e))}
     }finally{setBusy(false)}
   }
   void sample();
   return ()=>{
     stopped=true;clearTimeout(timer);
     if(teamsOnly)void invoke("share_event",{id,name:""}).then(refresh).catch(()=>{});
   };
 },[id,watch,selected,live,teamsOnly,similar]);
 const mac=/Mac/.test(navigator.platform);
 async function refresh(){
   const raw=await invoke<string>("extra",{id,key:"screens"});
   const frames:Frame[]=raw?JSON.parse(raw):[];
   const valid=frames.filter(f=>f&&typeof f.text==="string"&&Number.isFinite(f.at)&&f.at>=0);
   setImages(valid);
   onFrames?.(valid);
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
 return <>
 {watch&&<aside role="status">{teamsOnly?(presenter?label("Apresentador","Presenter")+" · "+presenter:label("Aguardando compartilhamento no Teams","Waiting for Teams screen sharing")):label("Captura de janela ativa","Capturing window")} · {choices.find(x=>x[0]===selected)?.[1]}
   <button onClick={()=>setWatch(false)}>{label("Parar capturas","Stop snapshots")}</button>
 </aside>}
 {error&&<p role="alert">{error}</p>}
 <details>
   <summary>{pt?"Telas e texto reconhecido":"Screens and recognized text"} · {images.length}</summary>
   <fieldset disabled={busy||watch}>
    {live&&<>
      <button onClick={list}>{label("Listar janelas visíveis","List visible windows")}</button>
      {choices.length>0&&<>
        <select aria-label={label("Janela","Window")} value={selected} onChange={e=>setSelected(e.target.value)}>
          <option value="">{label("Selecione uma janela","Choose a window")}</option>
          {choices.map(([key,title])=><option key={key} value={key}>{title}</option>)}
        </select>
        <p>{label("Salva a janela inteira com OCR, inclusive mensagens e mudanças de conteúdo, até parar ou encerrar a gravação.","Saves the whole window with OCR, including messages and content changes, until snapshots or recording stop.")}</p>
        <label><input type="checkbox" checked={similar} onChange={e=>setSimilar(e.target.checked)}/>{label("Ignorar pequenas mudanças visuais quando o texto reconhecido for igual (pode omitir detalhes)","Skip small visual changes with identical recognized text (may omit details)")}</label>
        <label><input type="checkbox" checked={teamsOnly} onChange={e=>setTeamsOnly(e.target.checked)}/>{label("Somente quando detectar compartilhamento na janela do Teams (experimental)","Only when sharing is detected in the selected Teams window (experimental)")}</label>
        <button disabled={!selected} onClick={()=>{setClear(false);setWatch(true)}}>{label("Capturar a cada 5 segundos","Capture every 5 seconds")}</button>
      </>}
    </>}
    {mac&&<button onClick={()=>action("capture")}>{pt?"Selecionar região":"Select region"}</button>}
    <button onClick={()=>action("choose")}>{pt?"Anexar PNG":"Attach PNG"}</button>
    {images.some(f=>f.path)&&<button className="danger" onClick={()=>clear?void action("delete"):setClear(true)}>
     {clear?pt?"Confirmar e manter o texto":"Confirm and keep text":pt?"Apagar imagens":"Remove images"}
    </button>}
   </fieldset>
   <p role="status">{busy?"…":""}</p>
   {images.some(f=>f.path)&&<label>{label("Modelo visual local do Ollama","Local Ollama vision model")}
     <input value={vision} onChange={e=>setVision(e.target.value)}/></label>}
   {images.map((frame,i)=><div key={i}>
     <ScreenCard frame={frame} pt={pt} jump={jump}/>
     {frame.path&&<button disabled={busy||watch||!vision.trim()} onClick={()=>describe(frame.path!)}>
       {label("Descrever esta imagem localmente","Describe this image locally")}</button>}
   </div>)}
 </details></>
}

export function ScreenCard({frame,pt,jump}:{frame:Frame;pt:boolean;jump?:(time:number)=>void}){
 return <div>
     <button disabled={!jump} onClick={()=>jump?.(frame.at)}>{Math.floor(frame.at/60)}:{String(Math.floor(frame.at%60)).padStart(2,"0")}</button>
     {frame.type==="share_start"?<b>{pt?"Início do compartilhamento":"Screen sharing started"}</b>:
       frame.type==="share_end"?<b>{pt?"Fim do compartilhamento":"Screen sharing ended"}</b>:
       frame.type==="figure"?<b>{pt?"Descrição de figura":"Figure description"}</b>:
       frame.path?<details><summary><img loading="lazy" width="144" alt="" src={convertFileSrc(frame.path)}/></summary>
       <img loading="lazy" width="100%" alt={pt?"Captura":"Screenshot"} src={convertFileSrc(frame.path)}/></details>:<p>{pt?"Imagem indisponível":"Image unavailable"}</p>}
     {frame.description&&<p><b>{pt?"Descrição gerada":"Generated description"}</b> · {frame.description}</p>}
     {!!frame.error&&<p>{frame.error}</p>}
     {frame.text.length>320?<details><summary>{frame.text.slice(0,160)}…</summary><pre>{frame.text}</pre></details>:<pre>{frame.text}</pre>}
 </div>
}
