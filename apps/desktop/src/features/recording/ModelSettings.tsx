import {invoke} from "@tauri-apps/api/core";
import {useState} from "react";

type Props={pt:boolean;disabled:boolean;model?:string;liveModel?:string;refresh:()=>void};

export function ModelSettings({pt,disabled,model,liveModel,refresh}:Props){
  const [live,setLive]=useState(false);
  const [size,setSize]=useState("base");
  const [job,setJob]=useState("");
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState("");
  const label=(a:string,b:string)=>pt?a:b;
  async function configure(choice:string){
    const key=crypto.randomUUID();
    setJob(["tiny","base","small","medium","runtime"].includes(choice)?key:"");
    setBusy(true);setError("");
    try{
      await invoke("configure_model",{size:choice,live,key});
      refresh();
    }catch(e){setError(String(e))}
    finally{setBusy(false);setJob("")}
  }
  return <details>
    <summary>{label("Modelo de transcrição","Transcription model")}</summary>
    <p style={{overflowWrap:"anywhere"}}>{(live?liveModel:model)||label("Nenhum modelo configurado","No configured model")}</p>
    <fieldset disabled={disabled||busy} className="fields">
      <p>{label("Instala Python 3.13 e faster-whisper em ambiente separado, usando uv e acesso à rede. Para identificação de vozes, use o ambiente externo.","Uses uv and network access to install Python 3.13 and faster-whisper in an isolated environment. Use the external runtime for speaker identification.")}</p>
      <button onClick={()=>configure("runtime")}>{label("Instalar e usar ambiente CPU","Install and use CPU runtime")}</button>
      <button onClick={()=>configure("external")}>{label("Usar Python externo","Use external Python")}</button>
      <label>{label("Escolher modelo para","Choose model for")}
        <select value={live?"live":"final"} onChange={e=>setLive(e.target.value==="live")}>
          <option value="final">{label("Transcrição final","Final transcription")}</option>
          <option value="live">{label("Texto ao vivo","Live transcription")}</option>
        </select>
      </label>
      <button onClick={()=>configure("folder")}>{label("Escolher pasta local do Whisper","Choose local Whisper folder")}</button>
      <button onClick={()=>configure("default")}>{live?label("Usar modelo final","Use final model"):label("Voltar à configuração de ambiente","Use environment setting")}</button>
      <p>{label("O download acessa o Hugging Face e pode consumir vários GB. Não envia áudio. Requer Python com faster-whisper.","The download connects to Hugging Face and may use several GB. No audio is sent. Requires Python with faster-whisper.")}</p>
      <label>{label("Modelo multilíngue","Multilingual model")}
        <select value={size} onChange={e=>setSize(e.target.value)}>
          {["tiny","base","small","medium"].map(name=><option key={name}>{name}</option>)}
        </select>
      </label>
      <button onClick={()=>configure(size)}>{label("Baixar, validar e usar","Download, validate and use")}</button>
    </fieldset>
    {job&&<button type="button" onClick={()=>invoke("cancel_assistant",{key:job}).catch(e=>setError(String(e)))}>{label("Cancelar instalação","Cancel setup")}</button>}
    {busy&&<p role="status">{label("Configurando modelo…","Setting up model…")}</p>}
    {error&&<p role="alert">{error}</p>}
  </details>
}
