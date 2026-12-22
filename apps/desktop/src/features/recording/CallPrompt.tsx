import {useEffect,useState,useRef} from "react";
import {invoke} from "@tauri-apps/api/core";

export function CallPrompt({pt,recording,ready,act}:{pt:boolean;recording:boolean;ready:boolean;act:()=>void}){
 const [enabled,setEnabled]=useState(localStorage.getItem("teams")==="true");
 const [ask,setAsk]=useState(false);
 const [error,setError]=useState("");
 useEffect(()=>{
   setAsk(false);
   if(!enabled)return;
   let previous:boolean|undefined;
   let misses=0;
   let ended=false;
   let timer:ReturnType<typeof setTimeout>;
   async function sample(){
     try{
       const detected=await invoke<boolean>("teams");
       if(ended)return;
       setError("");
       misses=detected?0:misses+1;
       if(previous!==detected && (detected||misses>=2)){
         setAsk(detected?!recording:previous===true&&recording);
         previous=detected;
       }
     }catch(e){if(!ended){setAsk(false);setError(String(e));previous=undefined;misses=0}}
     if(!ended)timer=setTimeout(sample,10000);
   }
   void sample();
   return ()=>{ended=true;clearTimeout(timer)}
 },[enabled,recording]);
 const current=useRef({act,ready,recording,ask});
 current.current={act,ready,recording,ask};
 const checking=useRef(false);
 async function answer(action:string){
   if(checking.current||!current.current.ask)return;
   if(action==="dismiss"){setAsk(false);return}
   if(action==="open"){await invoke("show_library").catch(e=>setError(String(e)));return}
   if(action!=="accept"||!current.current.ready)return;
   checking.current=true;
   const expected=current.current.recording;
   try{
     const detected=await invoke<boolean>("teams");
     const latest=current.current;
     if(latest.ask&&latest.ready&&latest.recording===expected&&detected!==expected)latest.act();
     setAsk(false);
   }catch(e){setError(String(e))}
   finally{checking.current=false}
 }
 useEffect(()=>{
   if(!ask||!enabled||typeof BroadcastChannel==="undefined")return;
   const token=crypto.randomUUID();
   const channel=new BroadcastChannel("ov-call-"+token);
   const args={token,pt,recording,ready};
   let disposed=false;
   channel.onmessage=event=>{if(!disposed)void answer(event.data)};
   const opening=invoke("call_panel",{...args,show:true}).catch(e=>{if(!disposed)setError(String(e))});
   return ()=>{
     disposed=true;
     channel.close();
     void opening.then(()=>invoke("call_panel",{...args,show:false})).catch(()=>{});
   };
 },[ask,enabled,pt,recording,ready]);
 return <div className="call">
   <label><input type="checkbox" checked={enabled} onChange={e=>{
     setEnabled(e.target.checked);setError("");localStorage.setItem("teams",String(e.target.checked));
   }}/>{pt?"Avisos de chamada do Teams (experimental)":"Teams meeting prompts (experimental)"}</label>
   {error&&<p role="alert">{error}</p>}
   {ask&&<aside>
     <p>{recording?pt?"Parar a gravação?":"Stop recording?":pt?"Gravar esta reunião? Selecione as fontes de áudio.":"Record meeting? Select audio sources first."}</p>
     <button disabled={!ready} onClick={()=>answer("accept")}>{pt?"Sim":"Yes"}</button>
     <button onClick={()=>answer("dismiss")}>{pt?"Agora não":"Not now"}</button>
   </aside>}
 </div>
}

export function CallPanel(){
 const [,token,locale,mode,available]=location.hash.split("/");
 const pt=locale==="1";
 const recording=mode==="1";
 const ready=available==="1";
 const channel=useRef<BroadcastChannel|null>(null);
 useEffect(()=>{
   const bus=new BroadcastChannel("ov-call-"+token);
   channel.current=bus;
   return ()=>bus.close();
 },[token]);
 return <section className="call-panel">
   <strong>OpenVoxis</strong>
   <p>{recording?(pt?"A chamada terminou. Parar a gravação?":"Call ended. Stop recording?"):(pt?"Chamada detectada. Gravar esta reunião?":"Call detected. Record this meeting?")}</p>
   <button onClick={()=>channel.current?.postMessage(ready?"accept":"open")}>
     {ready?(pt?"Sim":"Yes"):(pt?"Abrir aplicativo":"Open app")}
   </button>
   <button onClick={()=>channel.current?.postMessage("dismiss")}>{pt?"Agora não":"Not now"}</button>
 </section>;
}
