import {useState,useEffect} from "react";
import {invoke} from "@tauri-apps/api/core";

type Sample=[number,number,number];
export function Metrics({pt}:{pt:boolean}){
 const [samples,setSamples]=useState<Sample[]>([]);
 const [error,setError]=useState("");
 useEffect(()=>{
   let done=false;
   let timer:ReturnType<typeof setTimeout>;
   async function sample(){
     try{
       const reading=await invoke<Sample>("resources");
       if(!done)setSamples(old=>[...old.slice(-59),reading]);
     }catch(e){setError(String(e))}
     if(!done)timer=setTimeout(sample,2500);
   }
   void sample();
   return ()=>{done=true;clearTimeout(timer)}
 },[]);
 const latest=samples.at(-1);
 if(!latest||error)return <p>{error||"…"}</p>;
 return <div className="filters">
   {[0,1].map(k=>{
      const max=Math.max(1,...samples.map(x=>x[k]));
      return <div key={k}>
        <b>{k===0?"CPU "+(samples.length<2?"…":latest[k].toFixed(1)+"%"):(latest[k]/1048576).toFixed(0)+" MiB"}</b>
        <svg viewBox="0 0 240 54" width="240" height="54" style={{display:"block"}}>
         <polyline points={samples.map((x,i)=>[4*i,52-x[k]*50/max].join(",")).join(" ")} fill="none" stroke="#227a64" strokeWidth="2"/>
        </svg>
      </div>
   })}
   <span>{latest[2]} {pt?"processos":"processes"}</span>
 </div>
}
