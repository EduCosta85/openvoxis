export type Item={
  kind:string;text:string;quote:string;owner:string;
  confirmed?:boolean;done?:boolean;hidden?:boolean;edited?:boolean;
  provisional?:boolean;superseded?:boolean;
};

function norm(value:string){
  return value.normalize("NFKC").toLowerCase().replace(/\s+/gu," ").trim();
}

export function reconcile(old:Item[],incoming:Item[],transcript:string,final:boolean){
  const result=old.map(item=>({...item}));
  const key=(item:Item)=>item.kind+"|"+norm(item.quote);
  const byQuote=new Map(result.map((item,i)=>[key(item),i]));
  const protectedItem=(x:Item)=>x.hidden||x.confirmed||x.done||x.edited;
  for(const next of incoming){
    if(!next.quote.trim()||!transcript.includes(next.quote))continue;
    const index=byQuote.get(key(next));
    if(index!==undefined){
      const original=result[index];
      if(final&&!protectedItem(original)&&original.provisional){
        result[index]={...next,provisional:false};
      }
      continue;
    }
    if(final){
      const previous=result.find(x=>x.provisional&&x.kind===next.kind&&
        norm(x.text)===norm(next.text)&&!transcript.includes(x.quote));
      if(previous){
        if(protectedItem(previous))continue;
        previous.superseded=true;
      }
    }
    byQuote.set(key(next),result.length);
    result.push({...next,provisional:!final});
  }
  return result;
}
