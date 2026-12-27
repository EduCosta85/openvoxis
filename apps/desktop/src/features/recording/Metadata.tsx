import {Channel,invoke} from "@tauri-apps/api/core";
import {useEffect,useRef,useState} from "react";

type Proposal={title:string;tags:string[]};
type Props={id:string;pt:boolean;transcript:string;apply:(value:Proposal)=>void};

export function Metadata({id,pt,transcript,apply}:Props){
  const label=(a:string,b:string)=>pt?a:b;
  const [provider,setProvider]=useState(localStorage.getItem("title-provider")||"ollama");
  const [model,setModel]=useState(localStorage.getItem("title-model")||"");
  const [port,setPort]=useState(localStorage.getItem("title-port")||"1234");
  const [models,setModels]=useState<string[]>([]);
  const [preview,setPreview]=useState<Proposal>();
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState("");
  const job=useRef("");
  function cancel(){
    if(job.current)void invoke("cancel_assistant",{key:job.current}).catch(()=>{});
    job.current="";
    setBusy(false);
  }
  useEffect(()=>{
    setPreview(undefined);
    return cancel;
  },[id,transcript]);
  async function request(listModels:boolean){
    const key=crypto.randomUUID();
    job.current=key;
    setBusy(true);setError("");
    try{
      const result=await invoke<Proposal|string[]>("assistant",{updates:new Channel(),request:{
        job:key,metadata:true,listModels,provider,model,port:Number(port),pt,
        transcript:listModels?"":transcript
      }});
      if(job.current!==key)return;
      if(Array.isArray(result))setModels(result);
      else{
        setPreview(result);
        localStorage.setItem("title-provider",provider);
        localStorage.setItem("title-model",model);
        localStorage.setItem("title-port",port);
      }
    }catch(e){if(job.current===key)setError(String(e))}
    finally{if(job.current===key){setBusy(false);job.current=""}}
  }
  return <details>
    <summary>{label("Sugerir título e tags","Suggest title and tags")}</summary>
    <fieldset disabled={busy} className="fields">
      <select aria-label={label("Serviço","Service")} value={provider} onChange={e=>{setProvider(e.target.value);setModels([]);setModel("");setPreview(undefined)}}>
        <option value="ollama">Ollama</option>
        <option value="compatible">OpenAI-compatible · Unsloth</option>
      </select>
      {provider==="compatible"&&<>
        <label>127.0.0.1 <input type="number" value={port} min="1" max="65535" onChange={e=>{setPort(e.target.value);setModels([])}}/></label>
        <p>{label("Ao gerar, trechos da transcrição vão para o servidor local escolhido. Use apenas um servidor confiável, que pode registrar ou encaminhar os dados.","Generating sends transcript excerpts to this local server. Only use a trusted service. It may log or forward data.")}</p>
      </>}
      <button onClick={()=>request(true)}>{label("Listar modelos","List models")}</button>
      <label>{label("Modelo para títulos","Title model")}<input list={"meta-"+id} value={model} onChange={e=>setModel(e.target.value)}/></label>
      <datalist id={"meta-"+id}>{models.map(name=><option key={name} value={name}/>)}</datalist>
      <button disabled={!model.trim()} onClick={()=>request(false)}>{label("Gerar sugestão","Generate suggestion")}</button>
      {preview&&<>
        <p>{preview.title} · {preview.tags.join(", ")}</p>
        <button onClick={()=>{apply(preview);setPreview(undefined)}}>{label("Aplicar ao rascunho","Apply to draft")}</button>
        <button onClick={()=>setPreview(undefined)}>{label("Descartar","Discard")}</button>
      </>}
    </fieldset>
    {busy&&<button onClick={cancel}>{label("Cancelar","Cancel")}</button>}
    {error&&<p role="alert">{error}</p>}
  </details>;
}
