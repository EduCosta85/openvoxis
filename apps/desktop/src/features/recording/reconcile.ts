export type Item={
  kind:string;text:string;quote:string;owner:string;
  confirmed?:boolean;done?:boolean;hidden?:boolean;edited?:boolean;
  turn?:string;provisional?:boolean;superseded?:boolean;
};

function norm(value:string){
  return value.normalize("NFKC").toLowerCase().replace(/\s+/gu," ").trim();
}

export function reconcile(old:Item[],incoming:Item[],transcript:string,final:boolean,turns?:{id:string;line:string}[]){
  const result=old.map(item=>({...item}));
  const key=(item:Item)=>item.kind+"|"+norm(item.quote);
  const byQuote=new Map(result.map((item,i)=>[key(item),i]));
  const protectedItem=(x:Item)=>x.hidden||x.confirmed||x.done||x.edited;
  for(const candidate of incoming){
    const matches=turns?.filter(t=>t.line.includes(candidate.quote));
    const next=matches?.length===1?{...candidate,turn:matches[0].id}:candidate;
    if(!next.quote.trim()||!transcript.includes(next.quote))continue;
    const index=byQuote.get(key(next));
    if(index!==undefined){
      const original=result[index];
      if(final&&!protectedItem(original)&&original.provisional){
        result[index]={...next,provisional:false};
      }
      continue;
    }
    if(next.turn&&!final){
      const before=result.find(x=>x.provisional&&x.turn===next.turn&&x.kind===next.kind&&!transcript.includes(x.quote));
      if(before){
        if(protectedItem(before))continue;
        byQuote.delete(key(before));
        Object.assign(before,next);
        byQuote.set(key(before),result.indexOf(before));
        continue;
      }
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
  // Retire machine drafts whose supporting speech was removed. Edits,
  // dismissals, confirmations and resolutions always remain user-owned.
  if(final||turns){
    for(const item of result){
      if(!item.provisional||protectedItem(item))continue;
      if(!transcript.includes(item.quote))item.superseded=true;
      else if(item.superseded&&!final)item.superseded=false;
    }
  }
  return result;
}
