import {useState} from "react";
import {speechOptions} from "../../ipc/sessions";

export function SpeechSettings({pt,disabled}:{pt:boolean;disabled:boolean}){
  const [options,setOptions]=useState(speechOptions);
  const label=(a:string,b:string)=>pt?a:b;
  function save(key:string,value:string){
    localStorage.setItem(key,value);
    setOptions(speechOptions());
  }
  return <details>
    <summary>{label("Vozes, silêncio e eco","Voices, silence and echo")}</summary>
    <fieldset className="fields" disabled={disabled}>
      <label>{label("Duração mínima da fala","Minimum speech duration")} · {options.minSpeech} ms
        <input type="range" min="0" max="3000" step="1" value={options.minSpeech} onChange={e=>save("min-speech-ms",e.target.value)}/>
      </label>
      <label>{label("Limiar de ausência de fala","No-speech threshold")} · {options.noSpeech}%
        <input type="range" min="0" max="100" value={options.noSpeech} onChange={e=>save("no-speech",e.target.value)}/>
      </label>
      <label><input type="checkbox" checked={options.previousText} onChange={e=>save("previous-text",String(e.target.checked))}/>{label("Usar o texto anterior como contexto no Whisper","Use previous text as Whisper context")}</label>
      <label>{label("Pausa mínima para separar a fala","Minimum silence to split speech")} · {options.silence} ms
        <input type="range" min="200" max="3000" step="100" value={options.silence} onChange={e=>save("vad-ms",e.target.value)}/>
      </label>
      <label><input type="checkbox" checked={options.liveVoices} onChange={e=>save("live-voices",String(e.target.checked))}/>{label("Identificar vozes ao vivo com os modelos locais opcionais","Identify speakers live using optional local models")}</label>
      <label>{label("Similaridade mínima nos dois modelos de voz","Minimum similarity in both speaker models")} · {(options.minimum/100).toFixed(2)}
        <input type="range" min="40" max="95" value={options.minimum} onChange={e=>save("voice-minimum",e.target.value)}/>
      </label>
      <p>{label("Valores menores podem unir pessoas diferentes. Valores maiores podem criar perfis repetidos.","Lower values may merge different people. Higher values may create duplicate profiles.")}</p>
      <label><input type="checkbox" checked={options.micCopy} onChange={e=>save("mic-copy",String(e.target.checked))}/>{label("Poupar transcrição ao vivo quando o microfone só repetir o áudio do sistema","Skip live microphone decoding when it only repeats system audio")}</label>
      <label><input type="checkbox" checked={options.echo} onChange={e=>save("filter-echo",String(e.target.checked))}/>{label("Remover frases duplicadas simultâneas do microfone","Remove simultaneous duplicate microphone phrases")}</label>
      <label><input type="checkbox" checked={options.screenCase} onChange={e=>save("screen-case",String(e.target.checked))}/>{label("Ajustar maiúsculas e minúsculas na transcrição final usando o glossário e o texto das telas recentes","Match final transcript capitalization to the glossary and recent screen text")}</label>
      <button onClick={()=>{for(const k of ["min-speech-ms","no-speech","previous-text","mic-copy","screen-case","live-voices","filter-echo","voice-minimum","vad-ms"])localStorage.removeItem(k);setOptions(speechOptions())}}>{label("Restaurar padrões","Restore defaults")}</button>
    </fieldset>
  </details>
}
