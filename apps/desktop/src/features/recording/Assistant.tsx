import {invoke} from "@tauri-apps/api/core";
import {useEffect,useState} from "react";

type Item={kind:string;text:string;quote:string;owner:string;done?:boolean;hidden?:boolean};
type Reply={question:string;answer:string;quote:string;model:string};
type Result={items:Item[];title:string;tags:string[];answers:Reply[]};
type Saved={items:Item[];chat:Reply[];agenda:string;glossary:string};
const initial:Saved={items:[],chat:[],agenda:"",glossary:""};

export function Assistant({id,pt,transcript,notes,suggest}:{id:string;pt:boolean;transcript:string;notes:string;suggest?:(title:string,tags:string)=>void}){
 const [data,setData]=useState(initial);
 const [loaded,setLoaded]=useState(false);
 const [model,setModel]=useState(localStorage.getItem("ollama")||"");
 const [question,setQuestion]=useState("");
 const [busy,setBusy]=useState(false);
 const [error,setError]=useState("");
 const [proposal,setProposal]=useState<Result>();
 const label=(a:string,b:string)=>pt?a:b;
 useEffect(()=>{
   invoke<string>("extra",{id,key:"assistant"}).then(s=>{
     if(s)setData(JSON.parse(s));
     setLoaded(true);
   }).catch(e=>setError(String(e)));
 },[id]);
 async function save(next:Saved){
   setData(next);
   try{await invoke("extra",{id,key:"assistant",value:JSON.stringify(next)})}
   catch(e){setError(String(e))}
 }
 async function ask(q:string){
   setBusy(true);setError("");
   try{
     localStorage.setItem("ollama",model);
     const screens=JSON.parse(await invoke<string>("extra",{id,key:"screens"})||"[]")
       .map((f:{at:number;text:string})=>[f.at,f.text]);
     const response=await invoke<Result>("assistant",{request:{model,question:q,transcript,notes,screens,language:pt?"Portuguese":"English",agenda:data.agenda,glossary:data.glossary}});
     if(q){
       if(!response.answers.length)throw Error(label("Sem evidência na transcrição","No matching transcript evidence"));
       await save({...data,chat:[...data.chat,...response.answers.map(a=>({...a,model,question:q}))]});
       setQuestion("");
     }else{
       setProposal(response);
       const seen=new Set(data.items.map(x=>x.quote));
       await save({...data,items:[...data.items,...response.items.filter(x=>!seen.has(x.quote))]});
     }
   }catch(e){setError(String(e))}
   finally{setBusy(false)}
 }
 function edit(i:number,patch:Partial<Item>){
   void save({...data,items:data.items.map((x,j)=>i===j?{...x,...patch}:x)});
 }
 async function exportMeeting(){
   const content=[data.agenda,...data.items.filter(x=>!x.hidden).map(x=>
     (x.done?"[x] ":"[ ] ")+x.kind+" · "+x.text+" · "+x.owner+"\n“"+x.quote+"”"),
     notes,transcript,...data.chat.map(x=>[x.question,x.answer,x.quote,x.model].join("\n"))
   ].filter(Boolean).join("\n\n");
   try{await invoke("report",{content})}catch(e){setError(String(e))}
 }
 return <details className="assistant">
   <summary>{label("Assistente e conversa","Assistant and chat")}</summary>
   <p>{label("Usa o Ollama deste computador. Escolha um modelo local instalado.","Uses Ollama on this computer. Choose an installed local model.")}</p>
   <fieldset disabled={!loaded||busy} className="fields">
    <button onClick={exportMeeting}>{label("Exportar relatório HTML","Export HTML report")}</button>
    <label>{label("Modelo","Model")}<input value={model} onChange={e=>setModel(e.target.value)}/></label>
    <label>{label("Pauta","Agenda")}<textarea value={data.agenda} onChange={e=>setData({...data,agenda:e.target.value})} onBlur={()=>save(data)}/></label>
    <label>{label("Glossário","Glossary")}<input value={data.glossary} onChange={e=>setData({...data,glossary:e.target.value})} onBlur={()=>save(data)}/></label>
    <button disabled={!model||!transcript} onClick={()=>ask("")}>{label("Coletar tarefas, decisões e perguntas","Collect tasks, decisions and questions")}</button>
    {proposal&&suggest&&<button onClick={()=>suggest(proposal.title,proposal.tags.join(", "))}>{label("Usar sugestão","Use suggestion")} · {proposal.title} · {proposal.tags.join(", ")}</button>}
    {data.items.map((x,i)=>x.hidden?null:<div key={i}>
      <b>{x.kind}</b>
      <input aria-label={label("Texto","Text")} value={x.text} onChange={e=>setData({...data,items:data.items.map((v,j)=>j===i?{...v,text:e.target.value}:v)})} onBlur={()=>save(data)}/>
      <input placeholder={label("Responsável","Owner")} value={x.owner} onChange={e=>setData({...data,items:data.items.map((v,j)=>j===i?{...v,owner:e.target.value}:v)})} onBlur={()=>save(data)}/>
      <blockquote>{x.quote}</blockquote>
      <button onClick={()=>edit(i,{done:!x.done})}>{x.done?label("Reabrir","Reopen"):label("Resolver","Resolve")}</button>
      <button onClick={()=>edit(i,{hidden:true})}>{label("Descartar","Dismiss")}</button>
    </div>)}
    {data.chat.map((x,i)=><div key={i}><b>{x.question}</b><p>{x.answer}</p><blockquote>{x.quote}</blockquote><small>{x.model}</small></div>)}
    <input placeholder={label("Pergunte sobre esta reunião","Ask about this meeting")} value={question} onChange={e=>setQuestion(e.target.value)}/>
    <button disabled={!model||!question.trim()||!transcript} onClick={()=>ask(question.trim())}>{label("Perguntar","Ask")}</button>
    {!!data.chat.length&&<button onClick={()=>save({...data,chat:[]})}>{label("Limpar conversa","Clear chat")}</button>}
   </fieldset>
   <p role="status">{busy?"…":error}</p>
 </details>
}
