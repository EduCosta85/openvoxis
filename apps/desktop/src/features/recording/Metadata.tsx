import {Channel,invoke} from "@tauri-apps/api/core";
import {useEffect,useRef,useState} from "react";

type Proposal={title:string;tags:string[]};
type Props={id:string;pt:boolean;transcript:string;apply:(value:Proposal)=>void};

export function Metadata({id,pt,transcript,apply}:Props){
  const label=(a:string,b:string)=>pt?a:b;
  const [provider,setProvider]=useState(localStorage.getItem("title-provider")||"ollama");
  const modelFor=(service:string)=>localStorage.getItem("title-model-"+service)||
    (localStorage.getItem("title-provider")===service?localStorage.getItem("title-model")||"":"");
  const endpointFor=(service:string)=>localStorage.getItem("title-endpoint-"+service)??
    (service==="ollama"?"":"http://127.0.0.1:"+(service==="unsloth"?"8888":localStorage.getItem("title-port")||"1234")+"/v1");
  const [model,setModel]=useState(()=>modelFor(provider));
  const [endpoint,setEndpoint]=useState(()=>endpointFor(provider));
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
        job:key,metadata:true,listModels,provider,model,endpoint:endpoint.trim()||undefined,pt,
        transcript:listModels?"":transcript
      }});
      if(job.current!==key)return;
      localStorage.setItem("title-provider",provider);
      localStorage.setItem("title-endpoint-"+provider,endpoint.trim());
      if(Array.isArray(result)){
        setModels(result);
        if(!result.length)setError(label("Nenhum modelo local disponível","No local models available"));
      }
      else{
        setPreview(result);
        localStorage.setItem("title-model-"+provider,model);
      }
    }catch(e){if(job.current===key)setError(String(e))}
    finally{if(job.current===key){setBusy(false);job.current=""}}
  }
  return <details>
    <summary>{label("Sugerir título e tags","Suggest title and tags")}</summary>
    <fieldset disabled={busy} className="fields">
      <select aria-label={label("Serviço","Service")} value={provider} onChange={e=>{setProvider(e.target.value);setModels([]);setError("");setEndpoint(endpointFor(e.target.value));setModel(modelFor(e.target.value));setPreview(undefined)}}>
        <option value="ollama">Ollama</option>
        <option value="compatible">OpenAI-compatible</option>
        <option value="unsloth">Unsloth</option>
      </select>
      <label>{label("Endereço local","Local endpoint")}<input type="url" placeholder="http://127.0.0.1:11434" value={endpoint} onChange={e=>{setEndpoint(e.target.value);setModels([]);setPreview(undefined);setError("")}}/></label>
      {provider==="ollama"?<small>{label("Em branco usa o Ollama do assistente.","Leave blank to use assistant Ollama.")}</small>:
        <small>{label("Para autenticar, configure no ambiente","For authentication set")} OPENVOXIS_METADATA_ENDPOINT + OPENVOXIS_METADATA_KEY</small>}
        <p>{label("Ao gerar, trechos da transcrição vão para o servidor local escolhido. Use apenas um servidor confiável, que pode registrar ou encaminhar os dados.","Generating sends transcript excerpts to this local server. Only use a trusted service. It may log or forward data.")}</p>
      <button onClick={()=>request(true)}>{label("Listar modelos","List models")}</button>
      <label>{label("Modelo para títulos","Title model")}<input list={"meta-"+id} value={model} onChange={e=>{setModel(e.target.value);setPreview(undefined)}}/></label>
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
