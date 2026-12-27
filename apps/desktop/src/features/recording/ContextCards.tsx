import {useState} from "react";

export type ContextCard = {
  title:string;
  body:string;
  collectionOnly:boolean;
  dismissed?:boolean;
};

export function ContextCards({cards,pt,change}:{
  cards:ContextCard[];pt:boolean;change:(next:ContextCard[])=>void
}){
  const [title,setTitle]=useState("");
  const [body,setBody]=useState("");
  const [collectionOnly,setCollectionOnly]=useState(false);
  const label=(br:string,en:string)=>pt?br:en;
  function add(){
    change([...cards,{title:title.trim(),body:body.trim(),collectionOnly}]);
    setTitle("");setBody("");setCollectionOnly(false);
  }
  return <details>
    <summary>{label("Cartões da reunião","Meeting cards")} · {cards.filter(c=>!c.dismissed).length}</summary>
    <p>{label("Cartões salvos ficam nesta reunião e podem orientar a coleta e a revisão local. Dispensar retira o cartão do contexto futuro. Respostas anteriores ficam no histórico.",
      "Saved cards stay with this meeting and can guide local collection and review. Dismiss to exclude a card from future context. Existing answers remain in history.")}</p>
    {cards.map((card,i)=><article key={i}>
      <strong>{card.title}</strong> · {card.collectionOnly?label("Só coleta","Collection only"):label("Coleta e conversa","Collection and chat")}
      {card.dismissed?<small> · {label("Dispensado","Dismissed")}</small>:<p>{card.body}</p>}
      <button type="button" onClick={()=>change(cards.map((c,index)=>index===i?{...c,dismissed:!c.dismissed}:c))}>
        {card.dismissed?label("Restaurar cartão","Restore meeting card"):label("Dispensar cartão salvo","Dismiss meeting card")}
      </button>
      {card.dismissed&&<button type="button" onClick={()=>change(cards.filter((_,index)=>index!==i))}>
        {label("Remover da reunião","Remove from meeting")}
      </button>}
    </article>)}
    <label>{label("Título do cartão","Card title")}<input maxLength={200} value={title} onChange={e=>setTitle(e.target.value)}/></label>
    <label>{label("Conteúdo do cartão","Card content")}<textarea maxLength={2400} value={body} onChange={e=>setBody(e.target.value)}/></label>
    <label><input type="checkbox" checked={collectionOnly} onChange={e=>setCollectionOnly(e.target.checked)}/>
      {label("Usar só na coleta e revisão","Use only in collection and review")}</label>
    <button type="button" disabled={!title.trim()||!body.trim()||cards.length>=12||cards.some(c=>c.body===body.trim())}
      onClick={add}>{label("Adicionar cartão","Add meeting card")} · {cards.length}/12</button>
  </details>;
}
