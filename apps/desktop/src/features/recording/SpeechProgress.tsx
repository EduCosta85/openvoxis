import {Channel,invoke} from "@tauri-apps/api/core";
import {useRef,useState} from "react";
import {speechOptions} from "../../ipc/sessions";

type Update={stage:"models"|"language"|"decode"|"voices"|"merge";track:string;position:number;total:number};

export function useSpeechProgress(pt:boolean,stopQueue?:()=>void){
 const active=useRef("");
 const [step,setStep]=useState<Update>();
 const [error,setError]=useState("");
 async function transcribe(id:string, language?:string){
   if(active.current)throw Error("Transcription in progress");
   const key=crypto.randomUUID();
   active.current=key;
   setStep({stage:"models",track:"",position:0,total:0});
   setError("");
   const updates=new Channel<Update>();
   updates.onmessage=value=>{if(active.current===key)setStep(value)};
   try{return await invoke<string>("transcribe",{id,key,updates,options:{...speechOptions(),language}})}
   finally{active.current="";setStep(undefined)}
 }
 const labels=pt?
   {models:"Carregando modelos",language:"Detectando idioma",decode:"Transcrevendo",voices:"Transcrevendo e identificando vozes",merge:"Combinando trilhas"}:
   {models:"Loading models",language:"Detecting language",decode:"Transcribing",voices:"Transcribing and identifying speakers",merge:"Merging tracks"};
 const status=step&&<aside>
   <span role="status">{labels[step.stage]} {step.track}</span>
   {step.total>0?<><progress max={step.total} value={Math.min(step.position,step.total)}/> {step.position} / {step.total} s</>:<progress/>}
   <button onClick={()=>{
     stopQueue?.();
     void invoke("cancel_assistant",{key:active.current}).catch(e=>setError(String(e)));
   }}>{pt?"Interromper transcrição":"Cancel transcription"}</button>
   {error&&<p role="alert">{error}</p>}
 </aside>;
 return {transcribe,status};
}
