export function glossaryTerms(raw:string){
  const terms=new Map<string,string>();
  for(const line of raw.split(/\r?\n/)){
    const term=line.trim(),key=term.toLowerCase();
    if(term&&!terms.has(key))terms.set(key,term);
  }
  return [...terms.values()].join("\n");
}

export function speakerIndex(rows:readonly {id:string,transcript:string}[]){
  const index=new Map<string,Set<string>>();
  for(const row of rows){
    for(const match of row.transcript.matchAll(/^\[\d+(?::\d{2}){1,2}\][ \t]*([^:\r\n]{1,120}):[ \t]/gm)){
      const key=match[1].trim();
      if(!key||/^(mic|microphone|system|sistema|microfone)$/i.test(key))continue;
      const sessions=index.get(key)??new Set<string>();
      sessions.add(row.id);
      index.set(key,sessions);
    }
  }
  return index;
}

export function namedSpeakers(index:Map<string,Set<string>>,profiles:Record<string,string>){
  const result=new Map<string,string>();
  for(const id of index.keys()){
    const profile=/^voice-[a-f0-9]{32}$/i.test(id);
    const name=profile?(Object.hasOwn(profiles,id)?profiles[id].trim():""):id;
    if(!name||/^(?:Voice [0-9a-f]{6}|(?:speaker|locutor)[ _-]?\d+)$/i.test(name))continue;
    result.set(id,name);
  }
  const counts=new Map<string,number>();
  for(const label of result.values())counts.set(label,(counts.get(label)??0)+1);
  for(const [id,label] of result){
    if((counts.get(label)??0)>1&&id!==label)result.set(id,label+" · "+id.slice(6,12));
  }
  return result;
}

export function meetingLabel(row:{id:string;title:string;started_ms:number},locale:string,zone:string){
  const date=new Date(row.started_ms);
  const when=Number.isFinite(date.getTime())&&row.started_ms>0?
    date.toLocaleString(locale,{timeZone:zone||undefined}):row.id;
  return [row.title.trim(),when].filter(Boolean).join(" · ");
}
