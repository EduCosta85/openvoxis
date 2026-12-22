import {useState,type RefObject} from "react";
import {formatNotes,type Format} from "./notes";

function inline(text:string){
  return text.split(/(\*\*[^*]+\*\*|_[^_]+_)/g).map((part,i)=>
    i%2===0?part:part.startsWith("**")?<strong key={i}>{part.slice(2,-2)}</strong>:<em key={i}>{part.slice(1,-1)}</em>);
}

export function NoteTools({field,value,change,pt}:{field:RefObject<HTMLTextAreaElement|null>;value:string;change:(value:string)=>void;pt:boolean}){
  const [preview,show]=useState(false);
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
    {preview&&<div style={{whiteSpace:"pre-wrap",overflowWrap:"anywhere"}}>{value.split("\n").map((line,i)=>{
      const [,stamp,body]=line.match(/^(\[\d+:\d+(?::\d+)?\]\s*)?([\s\S]*)$/)!;
      const task=body!.match(/^- \[([ xX])\] (.*)$/);
      return <div key={i}>{stamp}{task?<label><input type="checkbox" checked={task[1]!==" "} onChange={()=>change(value.split("\n").map((s,j)=>j===i?s.replace(/- \[[ xX]\]/,task[1]===" "?"- [x]":"- [ ]"):s).join("\n"))}/>{inline(task[2]!)}</label>:
        body!.startsWith("## ")?<strong>{inline(body!.slice(3))}</strong>:inline(body!.replace(/^- /,"• "))}<br/></div>;
    })}</div>}
  </div>;
}
