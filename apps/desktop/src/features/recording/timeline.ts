export type Frame = {description?:string;type?:"screen"|"share_start"|"share_end"|"figure";at:number;path?:string|null;text:string;error?:string};
export type Moment =
  | {kind:"speech"|"note";at:number;line:string}
  | {kind:"screen";at:number;frame:Frame};

export function timestamp(line:string){
  const parts=/^\[(\d+):([0-5]\d)(?::([0-5]\d))?\]/.exec(line);
  if(!parts)return undefined;
  const value=Number(parts[1])*60+Number(parts[2]);
  const at=parts[3]?value*60+Number(parts[3]):value;
  return Number.isSafeInteger(at)?at:undefined;
}

export function timeline(transcript:string,notes:string,frames:Frame[]){
  const moments:Moment[]=[];
  for(const frame of frames){
    if(frame && Number.isFinite(frame.at)&&frame.at>=0&&typeof frame.text==="string")
      moments.push({kind:"screen",at:frame.at,frame});
  }
  for(const line of notes.split("\n")){
    const at=timestamp(line);
    if(at!==undefined)moments.push({kind:"note",at,line});
  }
  let previous=0;
  for(const line of transcript.split("\n")){
    if(!line.trim())continue;
    previous=timestamp(line)??previous;
    moments.push({kind:"speech",at:previous,line});
  }
  return moments.sort((a,b)=>a.at-b.at);
}

export function currentSpeech(moments:Moment[],clock:number){
  for(let i=moments.length-1;i>=0;i--)if(moments[i].kind==="speech"&&moments[i].at<=clock)return i;
  return -1;
}

export function groupTurns(moments:Moment[],limit:number){
  const blocks:{first:number;parts:Moment[];speaker?:string}[]=[];
  for(const [index,m] of moments.entries()){
    const speaker=m.kind==="speech"?/^\[[\d:]+\]\s+([^:]+):/.exec(m.line)?.[1]:undefined;
    const prev=blocks.at(-1);
    if(prev&&speaker&&speaker===prev.speaker&&prev.parts.length<limit&&
       m.at-prev.parts[0]!.at<=90&&m.at-prev.parts.at(-1)!.at<=20){
      prev.parts.push(m);
    }else blocks.push({first:index,parts:[m],speaker});
  }
  return blocks;
}

export function figureCandidate(frame:Frame|undefined){
  if(!frame?.path||frame.description||frame.error)return false;
  const text=frame.text.trim();
  return text.length<60||/\b(chart|graph|diagram|figure|fluxograma|gráfico|diagrama|figura|axis|eixo)\b/iu.test(text)
    || (text.match(/\d+(?:[.,]\d+)?%/g)?.length??0)>=3;
}
