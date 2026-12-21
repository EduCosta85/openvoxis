import {useEffect,useState} from "react";
import {invoke} from "@tauri-apps/api/core";

export function CallPrompt({pt,recording,ready,act}:{pt:boolean;recording:boolean;ready:boolean;act:()=>void}){
 const [enabled,setEnabled]=useState(localStorage.getItem("teams")==="true");
 const [ask,setAsk]=useState(false);
 const [error,setError]=useState("");
 useEffect(()=>{
   setAsk(false);
   if(!enabled)return;
   let previous:boolean|undefined;
   let ended=false;
   let timer:ReturnType<typeof setTimeout>;
   async function sample(){
     try{
       const detected=await invoke<boolean>("teams");
       if(ended)return;
       if(previous!==detected){
         setAsk(detected?!recording:previous===true&&recording);
         previous=detected;
       }
       timer=setTimeout(sample,10000);
     }catch(e){if(!ended)setError(String(e))}
   }
   void sample();
   return ()=>{ended=true;clearTimeout(timer)}
 },[enabled,recording]);
 return <div className="call">
   <label><input type="checkbox" checked={enabled} onChange={e=>{
     setEnabled(e.target.checked);setError("");localStorage.setItem("teams",String(e.target.checked));
   }}/>{pt?"Avisos de chamada do Teams (experimental)":"Teams meeting prompts (experimental)"}</label>
   {error&&<p role="alert">{error}</p>}
   {ask&&<aside>
     <p>{recording?pt?"Parar a gravação?":"Stop recording?":pt?"Gravar esta reunião? Selecione as fontes de áudio.":"Record meeting? Select audio sources first."}</p>
     <button disabled={!ready} onClick={async()=>{
       try{
         if(await invoke<boolean>("teams")!==recording)act();
       }catch(e){setError(String(e))}
       setAsk(false)
     }}>{pt?"Sim":"Yes"}</button>
     <button onClick={()=>setAsk(false)}>{pt?"Agora não":"Not now"}</button>
   </aside>}
 </div>
}
