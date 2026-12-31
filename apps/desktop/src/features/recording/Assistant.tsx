import {ContextCards,type ContextCard} from "./ContextCards";
import {agendaCards,remainingMinutes} from "./agenda";
import {timestamp} from "./timeline";
import {collect,pendingSpeech,type Batch} from "./collection";
import {Channel,invoke} from "@tauri-apps/api/core";
import {useEffect,useState,useRef} from "react";

import {reconcile,type Item} from "./reconcile";
type Reply={source?:string;question:string;answer:string;quote:string;model:string};
type Result={consulted?:string[];failed?:string[];counts?:Record<string,number>;items:Item[];title:string;tags:string[];answers:Reply[]};
type Saved={cards?:ContextCard[];minutes?:number;covered?:string[];background?:boolean;proposal?:Result;reviewModel?:string;items:Item[];chat:Reply[];agenda:string;glossary:string};
const initial:Saved={items:[],chat:[],agenda:"",glossary:""};

export function Assistant({id,pt,transcript,notes,suggest,finish,jump,elapsed,turns,backlogged}:{backlogged?:boolean;turns?:{id:string;line:string}[];elapsed?:number;jump?:(at:number)=>void;finish?:(problem?:string)=>void;id:string;pt:boolean;transcript:string;notes:string;suggest?:(title:string,tags:string)=>void}){
 const [data,setData]=useState(initial);
 const [loaded,setLoaded]=useState(false);
 const [model,setModel]=useState(localStorage.getItem("ollama")||"");
 const [git,setGit]=useState(false);
 const [categories,setCategories]=useState<string[]>([]);
 const [mcp,setMcp]=useState(false);
 const [status,setStatus]=useState("");
 const active=useRef(0);
 const job=useRef("");
 function cancel(){
   const key=job.current;
   job.current="";
   if(key)void invoke("cancel_assistant",{key}).catch(e=>setError(String(e)));
 }
 const [history,setHistory]=useState(false);
 const [models,setModels]=useState<string[]>([]);
 const [available,setAvailable]=useState<Record<string,boolean>>({});
 const contextPanel=useRef<HTMLDetailsElement>(null);
 const queryInput=useRef<HTMLInputElement>(null);
 const [selection,setSelection]=useState<string[]>([]);
 const [sections,setSections]=useState<[string,string][]>([]);
 const [topic,setTopic]=useState("");
 const [source,setSource]=useState("git");
 const [hits,setHits]=useState<[string,string][]>([]);
 const [context,setContext]=useState(false);
 const [docs,setDocs]=useState<[string,string][]>([]);
 const [auto,setAuto]=useState(false);
 const processed=useRef(new Map<string,string>());
 const latest=useRef({transcript,turns});
 latest.current={transcript,turns};
 const attempted=useRef(false);
 const batch=useRef<Batch|undefined>(undefined);
 const [question,setQuestion]=useState("");
 const [busy,setBusy]=useState(false);
 const [error,setError]=useState("");
 const [proposal,setProposal]=useState<Result>();
 const label=(a:string,b:string)=>pt?a:b;
 useEffect(()=>{
   const session=++active.current;
   attempted.current=false;batch.current=undefined;processed.current=new Map();
   setSelection([]);setSections([]);setLoaded(false);setData(initial);setDocs([]);setContext(false);setHits([]);setSource("git");setTopic("");setMcp(false);setCategories([]);setGit(false);setHistory(false);
   setStatus("");setQuestion("");setProposal(undefined);setAuto(false);setBusy(false);
   invoke<string>("extra",{id,key:"assistant"}).then(s=>{
     if(session!==active.current)return;
     if(s){
       const saved:Saved=JSON.parse(s);
       setData(saved);setProposal(saved.proposal);
       if(saved.reviewModel){
         setModel(saved.reviewModel);
         setAuto(!suggest&&!finish);
       }
     }
     setLoaded(true);
   }).catch(e=>{if(active.current===session){setError(String(e));finish?.(String(e))}});
   return ()=>{active.current++;cancel()};
 },[id]);
 async function save(next:Saved,strict=false){
   setData(next);
   try{await invoke("extra",{id,key:"assistant",value:JSON.stringify(next)})}
   catch(e){if(finish||strict)throw e;setError(String(e))}
 }
 function progress(key:string){
   const updates=new Channel<{stage:string;position:number;total:number}>();
   updates.onmessage=({stage,position,total})=>{
     if(job.current!==key)return;
     const names:Record<string,string>={
       lookup:label("Consultando tópicos","Looking up topics"),
       sources:label("Consultando fontes","Searching sources"),
       answer:label("Verificando evidências","Checking evidence"),
       review:label("Revisando falas","Reviewing speech")
     };
     if(names[stage])setStatus([names[stage],total?position+"/"+total:"",stage==="lookup"?"":model].filter(Boolean).join(" · "));
   };
   return updates;
 }
 async function lookup(topics?:string[]){
   const query=topics?.[0]??topic.trim();
   if(job.current||!query)return;
   const session=active.current;
   const key=crypto.randomUUID();
   job.current=key;
   setBusy(true);setError("");setStatus("");setHits([]);
   try{
     const result=await invoke<{sources:[string,string][];failed:string[]}>("assistant",{updates:progress(key),request:{
       job:key,lookup:source,git:source==="git",question:query.slice(0,500),topics
     }});
     if(job.current!==key)return;
     setHits(result.sources);setStatus(label("Trechos encontrados","Excerpts found")+" · "+result.sources.length);
     if(result.failed.length)setError(result.failed.join(", ")+label(" indisponível"," unavailable"));
     else if(!result.sources.length)setError(label("Nenhum trecho encontrado","No matching excerpts"));
   }catch(e){if(job.current===key)setError(String(e))}
   finally{if(job.current===key)job.current="";if(session===active.current&&!job.current){setBusy(false);setStatus("")}}
 }
 async function ask(q:string,delta?:ReturnType<typeof pendingSpeech>){
   if(job.current)return;
   const session=active.current;
   const key=crypto.randomUUID();
   job.current=key;
   setBusy(true);setError("");setStatus("");
   try{
     localStorage.setItem("ollama",model);
     window.dispatchEvent(new Event("assistant-model"));
     if(q){setGit(false);setMcp(false);setCategories([])}
     const screens=JSON.parse(await invoke<string>("extra",{id,key:"screens"})||"[]")
       .map((f:{at:number;text:string;description?:string})=>[f.at,f.text,f.description||""]);
     const sources=q&&history?await invoke<[string,string][]>("references",{id,question:q}):[];
     if(job.current!==key){if(active.current===session)finish?.();return;}
     const temporary=q?[...sources,...docs]:context?[...sections,...docs]:[];
     const unique=temporary.filter(([,body])=>!data.cards?.some(card=>card.body===body));
     const response=await invoke<Result>("assistant",{updates:progress(key),request:{job:key,model,git:!!q&&git,mcp:!!q&&mcp,categories:q?categories:[],collectDocuments:!q&&context,sources:unique,cards:(data.cards||[]).filter(c=>!c.dismissed&&(!q||!c.collectionOnly)),recent:q?data.chat.slice(-4):[],question:q,transcript:delta?.text??transcript,notes,screens,items:q?data.items.filter(item=>!item.hidden&&!item.superseded):[],language:pt?"Portuguese":"English",agenda:data.agenda,glossary:data.glossary}});
     if(active.current!==session)return;
     if(job.current!==key){finish?.();return;}
     if(q){
       setStatus([...(response.consulted||[]),...Object.entries(response.counts||{}).map(([k,n])=>k+" · "+n),
         ...(response.failed||[]).map(k=>k+label(" indisponível"," unavailable"))].join(" / "));
       if(!response.answers.length)throw Error(label("Sem evidência nas fontes","No matching evidence"));
       await save({...data,chat:[...data.chat,...response.answers.map(a=>({...a,model,question:q}))]});
       setQuestion("");
     }else{
       setStatus((response.consulted||[]).join(" / "));
       setProposal(response);
       const final=!!(suggest||finish);
       const items=reconcile(data.items,response.items,latest.current.transcript,final,latest.current.turns);
       await save({...data,proposal:{...response,items:[]},background:final?false:data.background,reviewModel:final?undefined:data.reviewModel,items},true);
     }
     if(delta&&active.current===session){
       processed.current=delta.current;
       batch.current=undefined;
     }
     finish?.();
   }catch(e){
     if(active.current===session){
       if(!q)setStatus("");
       if(delta){
         setAuto(false);batch.current=undefined;
         await save({...data,background:false,reviewModel:undefined});
       }
       const message=job.current===key?String(e):label("Interrompido","Stopped");
       setError(delta?label("Coleta pausada. Confira o modelo e reative para tentar novamente. ","Collection paused. Check the model and re-enable to retry. ")+message:message);finish?.(message)
     }
   }
   finally{
     if(job.current===key)job.current="";
     if(active.current===session)setBusy(false)
   }
 }
 useEffect(()=>{
   if(!loaded||busy||attempted.current)return;
   if(finish&&(!data.background||!data.reviewModel||!transcript.trim())){attempted.current=true;finish();return}
   if(!finish&&(!suggest||data.background||!transcript.trim()||!data.reviewModel))return;
   attempted.current=true;
   void ask("");
 },[loaded,busy,transcript,data.reviewModel,suggest,finish]);
 const pulse=useRef(()=>{});
 pulse.current=()=>{
   if(!auto||!loaded||!model)return;
   const now=performance.now();
   const delta=pendingSpeech(processed.current,turns??[]);
   const next=collect(batch.current,delta.text,now,backlogged);
   batch.current=next;
   if(busy||job.current)return;
   if(!delta.text){
     if(turns&&turns.length&&transcript.trim()){
       const items=reconcile(data.items,[],transcript,false,turns);
       if(items.some((x,i)=>x.superseded!==data.items[i].superseded))void save({...data,items});
     }
     return;
   }
   if(!next.due)return;
   void ask("",delta);
 };
 useEffect(()=>{
   batch.current=undefined;
   if(!auto)return;
   pulse.current();
   const timer=setInterval(()=>pulse.current(),5000);
   return ()=>clearInterval(timer);
 },[auto]);
 function evidence(quote:string){
   if(!jump||!quote)return null;
   const line=transcript.split("\n").find(text=>text.includes(quote));
   const seconds=line&&timestamp(line);
   if(typeof seconds!=="number")return null;
   return <button onClick={()=>jump(seconds)}>{label("Ouvir evidência","Play evidence")} · {Math.floor(seconds/60)}:{String(seconds%60).padStart(2,"0")}</button>
 }
 function edit(i:number,patch:Partial<Item>){
   void save({...data,items:data.items.map((x,j)=>i===j?{...x,...patch}:x)});
 }
 const [onlyOpen,setOnlyOpen]=useState(false);
 const [openReport,setOpenReport]=useState(false);
 const cards=agendaCards(data.agenda);
 const chosen=cards.filter(c=>selection.includes(c));
 const left=cards.filter(card=>!data.covered?.includes(card));
 const pending=data.items.filter(x=>!x.hidden&&!x.superseded&&!x.done);
 const remaining=remainingMinutes(data.minutes,elapsed);
 const ending=remaining!==undefined&&remaining<=5&&(left.length+pending.length)>0;
 async function exportMeeting(){
   const content=[cards.map(c=>(left.includes(c)?"[ ] ":"[x] ")+c).join("\n"),...data.items.filter(x=>!x.hidden&&!x.superseded).map(x=>
     (x.done?"[x] ":"[ ] ")+x.kind+" · "+x.text+" · "+x.owner+"\n“"+x.quote+"”"),
     notes,transcript,...data.chat.map(x=>[x.question,x.answer,x.quote,x.source||"Meeting",x.model].join("\n"))
   ].filter(Boolean).join("\n\n");
   try{await invoke("report",{content,open:openReport})}catch(e){setError(String(e))}
 }
 if(finish)return <><small role="status">{status}</small><button disabled={!busy} onClick={cancel}>{label("Interromper revisão","Stop review")}</button></>;
 return <>
 {ending&&<aside role="status">{remaining===0?label("Tempo previsto encerrado","Planned time reached"):remaining+label(" min restantes"," min left")} · {left.length} {label("assuntos restantes","topics remaining")} · {pending.length} {label("itens em aberto","open items")}</aside>}
 {elapsed!==undefined&&!!(left.length+pending.length)&&<details key={ending?"ending":"live"} open={ending}>
   <summary>{label("Pendências antes de encerrar","Before you finish")}</summary>
   {left.length>0&&<p>{label("Quais assuntos ainda precisamos abordar?","Which topics still need discussion?")}</p>}
   {left.map(topic=><label key={topic}><input type="checkbox" checked={false} disabled={busy}
     onChange={()=>void save({...data,covered:[...(data.covered||[]),topic]})}/>{topic}</label>)}
   {pending.length>0&&<><p>{label("O que falta resolver e quem vai acompanhar?","What remains unresolved and who will follow up?")}</p>
     <ul>{pending.map((item,index)=><li key={index}>{item.text}{item.owner&&" · "+item.owner}</li>)}</ul></>}
 </details>}
 <details className="assistant">
   <summary>{label("Assistente e conversa","Assistant and chat")}</summary>
   <p>{label("Usa o Ollama deste computador. Escolha um modelo local instalado.","Uses Ollama on this computer. Choose an installed local model.")}</p>
   <fieldset disabled={!loaded||busy} className="fields">
    <label><input type="checkbox" checked={openReport} onChange={e=>setOpenReport(e.target.checked)}/>{label("Abrir relatório após salvar","Open report after saving")}</label>
    <button onClick={exportMeeting}>{label("Exportar relatório HTML","Export HTML report")}</button>
    <button onClick={()=>invoke<string[]>("assistant",{updates:new Channel(),request:{listModels:true}}).then(setModels).catch(e=>setError(String(e)))}>{label("Listar modelos do Ollama","List Ollama models")}</button>
    <datalist id={"models-"+id}>{models.map(m=><option key={m} value={m}/>)}</datalist>
    <label>{label("Modelo","Model")}<input list={"models-"+id} value={model} disabled={auto} onChange={e=>setModel(e.target.value)}/></label>
    <label>{label("Pauta","Agenda")}<textarea value={data.agenda} onChange={e=>setData({...data,agenda:e.target.value})} onBlur={()=>save(data)}/></label>
    {cards.length>0&&<details open={ending||undefined}>
      <summary>{label("Assuntos tratados","Covered topics")} · {cards.length-left.length}/{cards.length}</summary>
      {cards.map(card=><label key={card}><input type="checkbox" checked={!left.includes(card)} onChange={e=>void save({...data,covered:cards.filter(c=>c===card?e.target.checked:!left.includes(c))})}/>{card}</label>)}
    </details>}
    <ContextCards key={id} pt={pt} cards={data.cards||[]} change={cards=>void save({...data,cards})}/>
    <details ref={contextPanel} onToggle={e=>{if(e.currentTarget.open)void invoke<Record<string,boolean>>("configured_sources").then(setAvailable).catch(e=>setError(String(e)))}}>
      <summary>{label("Preparar contexto pela pauta","Prepare context from the agenda")}</summary>
      <p>{label("Envie apenas a consulta digitada ou os tópicos marcados à fonte escolhida. Revise os trechos antes de adicioná-los.","Send only the typed query or checked topics to the selected source. Review excerpts before adding them.")}</p>
      {cards.map(line=><div key={line}><label><input type="checkbox" checked={chosen.includes(line)}
        disabled={line.length>500||(!chosen.includes(line)&&chosen.length>=8)}
        onChange={e=>{setSelection(e.target.checked?[...chosen,line]:chosen.filter(c=>c!==line));setHits([])}}/>{line}
        {line.length>500&&label(" (reduza para 500 caracteres)"," (shorten to 500 characters)")}</label>
        <button type="button" onClick={()=>{setTopic(line.slice(0,500));setHits([]);queryInput.current?.focus()}}>{label("Editar consulta","Edit lookup")}</button></div>)}
      <label>{label("Consulta","Lookup text")}<input ref={queryInput} maxLength={500} value={topic} onChange={e=>{setTopic(e.target.value);setHits([])}}/></label>
      <label>{label("Fonte","Source")}<select value={source} onChange={e=>{setSource(e.target.value);setHits([])}}>
        <option value="git">Git</option><option value="mcp">MCP HTTP</option>
        <option value="sections">{label("Seções da base de conhecimento local","Local knowledge sections")}</option>
        {["cards","documents","events"].map(k=><option key={k} value={k}>MCP stdio · {k}</option>)}
      </select></label>
      {available[source]===false&&<small>{label("Fonte não configurada. Confira","Source not configured. Check")} {source==="sections"?"OPENVOXIS_SECTIONS_PORT":source==="mcp"?"OPENVOXIS_MCP_PORT":"OPENVOXIS_MCP_STDIO"}</small>}
      <button type="button" disabled={!topic.trim()||available[source]===false} onClick={()=>lookup()}>{label("Consultar uma vez","Look up once")}</button>
      {!!cards.length&&<button type="button" disabled={!chosen.length||available[source]===false} onClick={()=>lookup(chosen)}>
        {label("Consultar tópicos marcados","Look up checked topics")} · {chosen.length}/8</button>}
      {hits.map(([name,body],i)=><details key={i}><summary>{name}</summary><p>{body}</p>
        <button type="button" disabled={[...sections,...docs].some(d=>d[1]===body)||docs.length+sections.length>=64} onClick={()=>{
          if(source==="sections")setSections([...sections,[name,body]]);
          else setDocs([...docs,[name,body]]);
          setContext(false);
        }}>{source==="sections"?label("Disponibilizar somente para coleta","Make available only for collection"):label("Adicionar ao chat e disponibilizar para coleta","Add to chat and make available for collection")}</button>
        <button type="button" disabled={(data.cards?.length||0)>=12||data.cards?.some(c=>c.body===body)} onClick={()=>{
          void save({...data,cards:[...(data.cards||[]),{title:name.slice(0,200),body:body.slice(0,2400),collectionOnly:source==="sections"}]});
        }}>{source==="sections"?label("Salvar nesta reunião só para coleta","Save for collection only in this meeting"):label("Salvar nesta reunião para coleta e conversa","Save for collection and chat in this meeting")}</button>
        <button onClick={()=>setHits(hits.filter((_,j)=>j!==i))}>{label("Dispensar cartão","Dismiss card")}</button>
      </details>)}
    </details>
    <label>{label("Glossário","Glossary")}<input value={data.glossary} onChange={e=>setData({...data,glossary:e.target.value})} onBlur={()=>save(data)}/></label>
    {!suggest&&<label><input type="checkbox" checked={auto} disabled={!model} onChange={e=>{
      const enabled=e.target.checked;
      setAuto(enabled);
      void save({...data,background:enabled,reviewModel:enabled?model:undefined});
    }}/>{label("Coletar novas falas a cada 30–90 segundos (até 3 min com atraso) e revisar após transcrever","Collect new speech every 30–90 seconds (up to 3 min with backlog) and review after transcription")}</label>}
    {suggest&&data.reviewModel&&<button onClick={()=>save({...data,background:false,reviewModel:undefined})}>{label("Desativar revisão pendente","Disable pending review")}</button>}
    {auto&&backlogged&&<p role="status">{label("Aguardando a transcrição ao vivo. A coleta pode esperar até 3 minutos.","Waiting for live transcription. Collection may wait up to 3 minutes.")}</p>}
    <button disabled={!model||!transcript} onClick={()=>ask("")}>{label("Coletar tarefas, decisões e perguntas","Collect tasks, decisions and questions")}</button>
    {proposal&&suggest&&<button onClick={()=>suggest(proposal.title,proposal.tags.join(", "))}>{label("Usar sugestão","Use suggestion")} · {proposal.title} · {proposal.tags.join(", ")}</button>}
    {proposal&&suggest&&<button onClick={()=>{setProposal(undefined);void save({...data,proposal:undefined})}}>{label("Dispensar sugestão","Dismiss suggestion")}</button>}
    <label><input type="checkbox" checked={onlyOpen} onChange={e=>setOnlyOpen(e.target.checked)}/>{label("Apenas pendências","Only open items")} · {pending.length}</label>
    {data.items.map((x,i)=>x.hidden||x.superseded||(onlyOpen&&x.done)?null:<div key={i}>
      <b>{x.kind}</b>
      <input aria-label={label("Texto","Text")} value={x.text} onChange={e=>setData({...data,items:data.items.map((v,j)=>j===i?{...v,edited:true,text:e.target.value}:v)})} onBlur={()=>save(data)}/>
      <input placeholder={label("Responsável","Owner")} value={x.owner} onChange={e=>setData({...data,items:data.items.map((v,j)=>j===i?{...v,edited:true,owner:e.target.value}:v)})} onBlur={()=>save(data)}/>
      <blockquote>{x.quote}</blockquote>
      {x.turn&&turns?.some(t=>t.id===x.turn&&!t.line.includes(x.quote))&&<small>{label("Fala revisada. Confira a evidência.","Speech revised. Check the evidence.")}</small>}
      {evidence(x.quote)}
      <button aria-pressed={!!x.confirmed} onClick={()=>edit(i,{confirmed:!x.confirmed})}>{x.confirmed?label("Confirmado ✓","Confirmed ✓"):label("Confirmar","Confirm")}</button>
      <button onClick={()=>setQuestion(label("Qual é o contexto de ","What is the context of ")+x.text+"?")}>{label("Preparar pergunta","Prepare question")}</button>
      <button onClick={()=>{
        setTopic(x.text.slice(0,500));setHits([]);setSelection([]);
        if(contextPanel.current)contextPanel.current.open=true;
        queryInput.current?.focus();
      }}>{label("Preparar busca de contexto","Prepare context lookup")}</button>
      {suggest&&!transcript.includes(x.quote)&&<small>{label("Confira a citação. Ela mudou na transcrição final.","Check this quote against the final transcript.")}</small>}
      <button onClick={()=>edit(i,{done:!x.done})}>{x.done?label("Reabrir","Reopen"):label("Resolver","Resolve")}</button>
      <button onClick={()=>edit(i,{hidden:true})}>{label("Descartar","Dismiss")}</button>
    </div>)}
    {data.items.some(x=>x.hidden||x.superseded)&&<details>
      <summary>{label("Descartados e substituídos","Dismissed and superseded")}</summary>
      {data.items.map((x,i)=>x.hidden||x.superseded?<div key={i}>
        <p>{x.text}</p><blockquote>{x.quote}</blockquote>
        <button onClick={()=>edit(i,{hidden:false,superseded:false,edited:true})}>{label("Restaurar","Restore")}</button>
      </div>:null)}
    </details>}
    {data.chat.map((x,i)=><div key={i}><b>{x.question}</b><p>{x.answer}</p><blockquote>{x.quote}</blockquote>{x.source==="Meeting"&&evidence(x.quote)}<small>{x.model} · {x.source}</small></div>)}
    <label><input type="checkbox" checked={history} onChange={e=>setHistory(e.target.checked)}/>{label("Consultar outras reuniões locais","Search other local meetings")}</label>
    <button onClick={()=>invoke<[string,string][]>("documents").then(files=>{setContext(false);setDocs(files)}).catch(e=>setError(String(e)))}>{label("Selecionar documentos locais","Select local documents")}</button>
    {sections.map(([name],i)=><button key={i} onClick={()=>{setContext(false);setSections(sections.filter((_,j)=>j!==i))}}>{label("Remover da coleta","Remove from collection")} · {name}</button>)}
    {!!(docs.length+sections.length)&&<label><input type="checkbox" checked={context} onChange={e=>setContext(e.target.checked)}/>{label("Usar trechos destes documentos na coleta local, inclusive automática, enquanto esta reunião estiver aberta","Use excerpts from these documents during local collection, including automatic collection, while this meeting is open")}</label>}
    {!!docs.length&&<button onClick={()=>{setContext(false);setDocs([])}}>{label("Remover","Remove")} · {docs.map(d=>d[0]).join(", ")}</button>}
    <label><input type="checkbox" checked={git} onChange={e=>setGit(e.target.checked)}/>{label("Escolher repositório Git para esta pergunta","Choose Git repository for this question")}</label>
    <label><input type="checkbox" checked={mcp} onChange={e=>setMcp(e.target.checked)}/>{label("Enviar esta pergunta ao servidor MCP local","Send this question to the local MCP server")}</label>
    <details>
      <summary>{label("Enviar esta pergunta via MCP local (stdio)","Send this question using local MCP (stdio)")}</summary>
      {Object.entries({cards:label("Cartões","Cards"),documents:label("Documentos","Documents"),events:label("Eventos","Events")}).map(([key,title])=>
        <label key={key}><input type="checkbox" checked={categories.includes(key)} onChange={e=>setCategories(e.target.checked?[...categories,key]:categories.filter(k=>k!==key))}/>{title}</label>)}
    </details>
    <small role="status">{status}</small>
    {!transcript.trim()&&<small>{label("Sem falas disponíveis. As respostas precisam citar a pauta, as notas ou outra fonte selecionada.","No speech available. Answers must cite the agenda, notes or another selected source.")}</small>}
    <input placeholder={label("Pergunte sobre esta reunião","Ask about this meeting")} value={question} onChange={e=>setQuestion(e.target.value)}/>
    <button disabled={!model.trim()||!question.trim()} onClick={()=>ask(question.trim())}>{label("Perguntar","Ask")}</button>
    {!!data.chat.length&&<button onClick={()=>save({...data,chat:[]})}>{label("Limpar conversa","Clear chat")}</button>}
   </fieldset>
   {busy&&<button onClick={cancel}>{label("Interromper assistente","Stop assistant")}</button>}
   <p role="status">{busy?"…":error}</p>
 </details></>
}
