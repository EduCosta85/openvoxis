import {figureCandidate} from "./timeline";
import {invoke,convertFileSrc} from "@tauri-apps/api/core";
import {useState,useEffect,useRef} from "react";

import type {Frame} from "./timeline";
export function Screens({id,at,pt,jump,live,onFrames}:{onFrames?:(frames:Frame[])=>void;live?:boolean;id:string;at:number;pt:boolean;jump?:(time:number)=>void}){
 const [images,setImages]=useState<Frame[]>([]);
 const [busy,setBusy]=useState(false);
 const [clear,setClear]=useState(false);
 const [error,setError]=useState("");
 const [margins,setMargins]=useState([0,0,0,0]);
 const [autoVision,setAutoVision]=useState(false);
 const describing=useRef("");
 const [visionKey,setVisionKey]=useState("");
 function stopVision(){
   const key=describing.current;
   if(key)void invoke("cancel_assistant",{key}).catch(e=>setError(String(e)));
 }
 useEffect(()=>()=>{const key=describing.current;if(key)void invoke("cancel_assistant",{key}).catch(()=>{})},[id]);
 async function describeFrame(expected:string){
   if(describing.current)return;
   const key=crypto.randomUUID();
   describing.current=key;setVisionKey(key);
   try{await invoke("describe_frame",{id,expected,model:vision.trim(),pt,key})}
   finally{describing.current="";setVisionKey("")}
 }
 const [visionState,setVisionState]=useState("");
 const [vision,setVision]=useState(localStorage.getItem("vision-model")||"");
 async function retryOcr(expected:string){
   setBusy(true);setError("");
   try{
     await invoke("retry_ocr",{id,expected});
     await refresh();
   }catch(e){setError(String(e))}
   finally{setBusy(false)}
 }
 async function describe(expected:string){
   setBusy(true);setError("");
   try{
     localStorage.setItem("vision-model",vision);
     await describeFrame(expected);
     await refresh();
   }catch(e){setError(String(e))}
   finally{setBusy(false)}
 }
 const [choices,setChoices]=useState<[string,string][]>([]);
 const [selected,setSelected]=useState("");
 const [heic,setHeic]=useState(false);
 const [similar,setSimilar]=useState(false);
 const [autoRegion,setAutoRegion]=useState(false);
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
   let autoFailed=false;
   setVisionState("");
   setPresenter("");
   let timer:ReturnType<typeof setTimeout>;
   async function sample(){
     setBusy(true);setError("");
     try{
       const region=teamsOnly&&autoRegion;
       const signal=teamsOnly?await invoke<string>("share_signal",{id,target:selected,region}):"";
       const who:string=region&&signal?JSON.parse(signal)[0]:signal;
       if(stopped)return;
       if(teamsOnly&&who!==previous){
         await invoke("share_event",{id,name:who});
         if(stopped)return;
         previous=who;setPresenter(who);
       }
       const expected=(!teamsOnly||who)?await invoke<string|null>("add_screen",{id,at:Math.floor(time.current),target:selected,capture:false,similar,heic,margins,sharedRegion:region?signal:null,sharedPresenter:teamsOnly&&!region?who:null}):null;
       if(stopped)return;
       const frames=await refresh();
       if(!stopped&&!autoFailed&&autoVision&&vision.trim()&&expected&&!describing.current&&figureCandidate(frames.find(f=>f.path===expected))){

         setVisionState(label("Descrevendo figura localmente","Describing figure locally"));
         void describeFrame(expected).then(async()=>{
           if(!stopped){await refresh();setVisionState("")}
         }).catch(e=>{
           if(!stopped){setVisionState(String(e));autoFailed=true}
         });
       }
       if(!stopped)timer=setTimeout(sample,5000);
     }catch(e){
       if(!stopped){setWatch(false);setError(String(e))}
     }finally{setBusy(false)}
   }
   void sample();
   return ()=>{
     stopped=true;clearTimeout(timer);stopVision();
     if(teamsOnly)void invoke("share_event",{id,name:""}).then(refresh).catch(()=>{});
   };
 },[id,watch,selected,live,teamsOnly,autoRegion,similar,heic,margins,autoVision,vision]);
 const mac=/Mac/.test(navigator.platform);
 async function refresh(){
   const raw=await invoke<string>("extra",{id,key:"screens"});
   const frames:Frame[]=raw?JSON.parse(raw):[];
   const valid=frames.filter(f=>f&&typeof f.text==="string"&&Number.isFinite(f.at)&&f.at>=0);
   setImages(valid);
   onFrames?.(valid);
   return valid;
 }
 useEffect(()=>{
   const reload=()=>void refresh().catch(e=>setError(String(e)));
   const changed=(event:Event)=>{
     const info=(event as CustomEvent).detail;
     if(info.reload||info.deletedIds?.includes(id))reload();
   };
   reload();
   window.addEventListener("retention-changed",changed);
   return ()=>window.removeEventListener("retention-changed",changed);
 },[id]);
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
 {watch&&<aside role="status">{teamsOnly?(presenter?label("Apresentador","Presenter")+" · "+presenter:autoRegion?label("Aguardando uma área de apresentação identificável","Waiting for a recognizable presentation area"):label("Aguardando compartilhamento no Teams","Waiting for Teams screen sharing")):label("Captura de janela ativa","Capturing window")} · {choices.find(x=>x[0]===selected)?.[1]}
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
        <details>
          <summary>{label("Recortar bordas da janela (%)","Crop window edges (%)")} · {margins.join(" / ")}</summary>
          <div className="filters">{(pt?["Esquerda","Topo","Direita","Base"]:["Left","Top","Right","Bottom"]).map((name,i)=>
            <label key={i}>{name}<input type="number" min={0} max={90-margins[(i+2)%4]!} value={margins[i]} onChange={e=>setMargins(margins.map((n,j)=>j===i?Math.max(0,Math.min(90-margins[(i+2)%4]!,Math.floor(Number(e.target.value)))):n))}/></label>)}</div>
          <div style={{position:"relative",height:110,maxWidth:280,background:"#8884",border:"1px solid currentColor"}}>
            <div style={{position:"absolute",inset:[1,2,3,0].map(i=>margins[i]+"%").join(" "),border:"2px solid #13876f",background:"#13876f33"}}/>
          </div>
          <button onClick={()=>setMargins([0,0,0,0])}>{label("Restaurar janela inteira","Reset to full window")}</button>
        </details>
        <label><input type="checkbox" checked={autoVision} onChange={e=>setAutoVision(e.target.checked)}/>{label("Descrever possíveis figuras automaticamente no Ollama local","Automatically describe possible figures with local Ollama")}</label>
        {autoVision&&<label>{label("Modelo visual local","Local vision model")}<input value={vision} onChange={e=>setVision(e.target.value)}/></label>}
        <p>{label("Salva a área selecionada da janela com OCR, inclusive mensagens e mudanças de conteúdo, até parar ou encerrar a gravação.","Saves the selected window area with OCR, including messages and content changes, until snapshots or recording stop.")}</p>
        {mac&&<label><input type="checkbox" checked={heic} onChange={e=>setHeic(e.target.checked)}/>{label("Comprimir capturas da janela em HEIC (com perda de detalhes)","Compress window screenshots as HEIC (lossy)")}</label>}
        <label><input type="checkbox" checked={similar} onChange={e=>setSimilar(e.target.checked)}/>{label("Ignorar pequenas mudanças visuais quando o texto reconhecido for igual (pode omitir detalhes)","Skip small visual changes with identical recognized text (may omit details)")}</label>
        <label><input type="checkbox" checked={teamsOnly} onChange={e=>setTeamsOnly(e.target.checked)}/>{label("Somente quando detectar compartilhamento na janela do Teams (experimental)","Only when sharing is detected in the selected Teams window (experimental)")}</label>
        {teamsOnly&&<label><input type="checkbox" checked={autoRegion} onChange={e=>setAutoRegion(e.target.checked)}/>{label("Recortar automaticamente a apresentação recebida. Sem uma área identificável, a captura fica pausada. As margens manuais continuam valendo.","Automatically crop the incoming presentation. Snapshots pause when the area is unknown. Manual margins still apply.")}</label>}
        <button disabled={!selected||(autoVision&&!vision.trim())} onClick={()=>{setClear(false);setWatch(true)}}>{label("Capturar a cada 5 segundos","Capture every 5 seconds")}</button>
      </>}
    </>}
    {mac&&<button onClick={()=>action("capture")}>{pt?"Selecionar região":"Select region"}</button>}
    <button onClick={()=>action("choose")}>{pt?"Anexar PNG":"Attach PNG"}</button>
    {images.some(f=>f.path)&&<button className="danger" onClick={()=>clear?void action("delete"):setClear(true)}>
     {clear?pt?"Confirmar e manter o texto":"Confirm and keep text":pt?"Apagar imagens":"Remove images"}
    </button>}
   </fieldset>
   {visionKey&&<button onClick={stopVision}>{label("Cancelar descrição","Cancel description")}</button>}
   <p role="status">{busy?label("Processando imagem e texto…","Processing image and text…"):watch?visionState:""}</p>
   {!watch&&images.some(f=>f.path)&&<label>{label("Modelo visual local do Ollama","Local Ollama vision model")}
     <input value={vision} onChange={e=>setVision(e.target.value)}/></label>}
   {images.map((frame,i)=><div key={i}>
     <ScreenCard id={id} frame={frame} pt={pt} jump={jump}/>
     {frame.path&&frame.error&&!frame.text&&<button disabled={busy||watch} onClick={()=>retryOcr(frame.path!)}>
       {label("Tentar ler o texto novamente","Retry text recognition")}</button>}
     {frame.path&&<button disabled={busy||watch||!!visionKey||!vision.trim()} onClick={()=>describe(frame.path!)}>
       {label("Descrever esta imagem localmente","Describe this image locally")}</button>}
   </div>)}
 </details></>
}

export function ScreenCard({id,frame,pt,jump}:{id:string;frame:Frame;pt:boolean;jump?:(time:number)=>void}){
 return <div>
     <button disabled={!jump} onClick={()=>jump?.(frame.at)}>{Math.floor(frame.at/60)}:{String(Math.floor(frame.at%60)).padStart(2,"0")}</button>
     {frame.type==="share_start"?<b>{pt?"Início do compartilhamento":"Screen sharing started"}</b>:
       frame.type==="share_end"?<b>{pt?"Fim do compartilhamento":"Screen sharing ended"}</b>:
       frame.type==="figure"?<b>{pt?"Descrição de figura":"Figure description"}</b>:
       frame.path?<Preview key={frame.path} id={id} path={frame.path} pt={pt}/>:<p>{pt?"Imagem indisponível":"Image unavailable"}</p>}
     {frame.description&&<p><b>{pt?"Descrição gerada":"Generated description"}</b> · {frame.description}</p>}
     {!!frame.error&&<p>{frame.error}</p>}
     {frame.text.length>320?<details><summary>{frame.text.slice(0,160)}…</summary><pre>{frame.text}</pre></details>:<pre>{frame.text}</pre>}
 </div>
}


function Preview({id,path,pt}:{id:string;path:string;pt:boolean}){
 const host=useRef<HTMLDetailsElement>(null);
 const [source,setSource]=useState<string>();
 const [failed,setFailed]=useState(false);
 const compressed=path.endsWith(".heic");
 useEffect(()=>{
   if(!compressed||!host.current)return;
   let disposed=false;
   let url:string|undefined;
   const observer=new IntersectionObserver(([entry])=>{
     if(!entry.isIntersecting||disposed)return;
     observer.disconnect();
     invoke<ArrayBuffer>("frame_preview",{id,expected:path}).then(data=>{
       if(disposed)return;
       url=URL.createObjectURL(new Blob([data],{type:"image/png"}));
       setSource(url);
     }).catch(()=>{if(!disposed)setFailed(true)});
   });
   observer.observe(host.current);
   return ()=>{disposed=true;observer.disconnect();if(url)URL.revokeObjectURL(url)};
 },[id,path,compressed]);
 const src=compressed?source:convertFileSrc(path);
 if(failed)return <p>{pt?"Imagem indisponível":"Image unavailable"}</p>;
 return <details ref={host}><summary>{src?<img loading="lazy" width="144" alt="" src={src}/>:"HEIC…"}</summary>
   {src&&<img loading="lazy" width="100%" alt={pt?"Captura":"Screenshot"} src={src}/>}</details>;
}
