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
