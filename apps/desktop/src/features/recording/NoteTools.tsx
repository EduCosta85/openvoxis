import {useState,type RefObject} from "react";
import {timestamp} from "./timeline";
import {formatNotes,noteEntries,withoutNote,type Format} from "./notes";

function inline(text:string){
  return text.split(/(\*\*[^*]+\*\*|_[^_]+_)/g).map((part,i)=>
    i%2===0?part:part.startsWith("**")?<strong key={i}>{part.slice(2,-2)}</strong>:<em key={i}>{part.slice(1,-1)}</em>);
}

export function NoteTools({field,value,change,pt,jump,copy}:{jump?:(at:number)=>void;copy:(text:string)=>void;field:RefObject<HTMLTextAreaElement|null>;value:string;change:(value:string)=>void;pt:boolean}){
  const [preview,show]=useState(false);
  const entries=noteEntries(value);
  const [undo,setUndo]=useState<{before:string;after:string}>();
  function apply(style:Format){
    const el=field.current;
    if(!el)return;
    const result=formatNotes(value,el.selectionStart,el.selectionEnd,style);
    change(result.value);
    requestAnimationFrame(()=>{el.focus();el.setSelectionRange(result.start,result.end)});
  }
  const labels:Record<Format,string>=pt?
    {bold:"Negrito",italic:"Itálico",heading:"Título da seção",bullet:"Lista",task:"Tarefa"}:
    {bold:"Bold",italic:"Italic",heading:"Heading",bullet:"List",task:"Task"};
  return <div>
    <div className="filters" role="group" aria-label={pt?"Formatar notas":"Format notes"}>
      {(Object.keys(labels) as Format[]).map(k=><button key={k} type="button" onClick={()=>apply(k)}>{labels[k]}</button>)}
      <button type="button" aria-expanded={preview} onClick={()=>show(!preview)}>{pt?"Prévia":"Preview"}</button>
    </div>
    {!!entries.length&&<details>
      <summary>{pt?"Lista de notas":"Note list"} · {entries.length}</summary>
      {entries.map(({text,start,end})=>{
        const at=timestamp(text);
        return <div className="moment" key={start}>
          <span style={{whiteSpace:"pre-wrap",overflowWrap:"anywhere"}}>{inline(text)}</span>
          {at!==undefined&&jump&&<button type="button" onClick={()=>jump(at)}>{pt?"Ouvir trecho":"Play from note"}</button>}
          <button type="button" onClick={()=>{field.current?.focus();field.current?.setSelectionRange(start,end)}}>{pt?"Editar nota":"Edit note"}</button>
          <button type="button" onClick={()=>copy(text)}>{pt?"Copiar nota":"Copy note"}</button>
          <button type="button" onClick={()=>{
            const after=withoutNote(value,start,end);
            setUndo({before:value,after});change(after);
          }}>{pt?"Remover nota":"Remove note"}</button>
        </div>;
      })}
    </details>}
    {undo&&undo.after===value&&<button type="button" onClick={()=>{change(undo.before);setUndo(undefined)}}>{pt?"Desfazer remoção da nota":"Undo note removal"}</button>}
    {preview&&<div style={{whiteSpace:"pre-wrap",overflowWrap:"anywhere"}}>{value.split("\n").map((line,i)=>{
      const [,stamp,body]=line.match(/^(\[\d+:\d+(?::\d+)?\]\s*)?([\s\S]*)$/)!;
      const task=body!.match(/^- \[([ xX])\] (.*)$/);
      return <div key={i}>{stamp}{task?<label><input type="checkbox" checked={task[1]!==" "} onChange={()=>change(value.split("\n").map((s,j)=>j===i?s.replace(/- \[[ xX]\]/,task[1]===" "?"- [x]":"- [ ]"):s).join("\n"))}/>{inline(task[2]!)}</label>:
        body!.startsWith("## ")?<strong>{inline(body!.slice(3))}</strong>:inline(body!.replace(/^- /,"• "))}<br/></div>;
    })}</div>}
  </div>;
}
