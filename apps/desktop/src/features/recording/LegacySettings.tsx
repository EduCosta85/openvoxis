import {useState} from "react";
import {legacyPreferences} from "./legacy";

export function LegacySettings({pt,disabled,zones,apply}:{pt:boolean;disabled:boolean;zones:string[];apply:()=>void}){
 const [draft,setDraft]=useState<ReturnType<typeof legacyPreferences>>();
 const [message,setMessage]=useState("");
 const l=(a:string,b:string)=>pt?a:b;
 const names:Record<string,string>={
   "speech-language":l("Idioma da fala","Speech language"),zone:l("Fuso horário","Time zone"),
   "turn-limit":l("Falas por bloco","Utterances per block"),"mic-copy":l("Ignorar cópia do microfone","Skip microphone copy"),
   "no-speech":l("Limiar de ausência de fala (%)","No-speech threshold (%)"),
   "voice-minimum":l("Similaridade mínima (%)","Minimum similarity (%)"),
   "min-speech-ms":l("Duração mínima da fala (ms)","Minimum speech duration (ms)"),
   "previous-text":l("Usar contexto anterior","Use previous text"),
   "default-mic":l("Microfone","Microphone"),"default-system":l("Áudio do sistema","System audio"),
   "default-acoustic":l("Redução de eco do macOS","macOS voice processing")
 };
 async function load(file:File){
   setDraft(undefined);setMessage("");
   try{
     if(file.size>262144)throw Error();
     const preview=legacyPreferences(await file.text(),zones,/Mac/.test(navigator.platform));
     if(!Object.keys(preview.entries).length)throw Error();
     setDraft(preview);
   }catch{setMessage(l("Arquivo inválido, maior que 256 KiB ou sem ajustes compatíveis. Nada foi alterado.","Invalid file, larger than 256 KiB or no supported settings. Nothing changed."))}
 }
 function save(){
   if(!draft||disabled)return;
   const saved=new Map<string,string|null>();
   try{
     for(const [key,value] of Object.entries(draft.entries)){
       saved.set(key,localStorage.getItem(key));
       localStorage.setItem(key,value);
     }
   }catch{
     for(const [key,value] of saved)value===null?localStorage.removeItem(key):localStorage.setItem(key,value);
     setMessage(l("Falha ao salvar ajustes.","Could not save settings."));return;
   }
   setDraft(undefined);apply();setMessage(l("Ajustes aplicados.","Settings applied."));
 }
 return <details>
   <summary>{l("Importar ajustes do Recorder","Import Recorder settings")}</summary>
   <fieldset disabled={disabled}>
     <p>{l("Escolha config.json. Chaves, servidores, modelos, permissões, pastas e regras de exclusão não serão importados.","Choose config.json. Keys, servers, models, permissions, folders and deletion rules are excluded.")}</p>
     <input aria-label="Recorder config.json" type="file" accept=".json,application/json" onChange={e=>{
       const file=e.target.files?.[0];e.target.value="";if(file)void load(file);
     }}/>
     {draft&&<>
       <ul>{Object.entries(draft.entries).map(([k,v])=><li key={k}>{names[k]} · {v==="true"?l("Sim","Yes"):v==="false"?l("Não","No"):v||(k==="zone"?l("Sistema","System"):l("Automático","Auto"))}</li>)}</ul>
       <p>{l("Campos ignorados","Skipped fields")} · {draft.rejected}</p>
       <button onClick={save}>{l("Aplicar ajustes","Apply settings")}</button>
       <button onClick={()=>setDraft(undefined)}>{l("Cancelar","Cancel")}</button>
     </>}
     <p role="status">{message}</p>
   </fieldset>
 </details>
}
