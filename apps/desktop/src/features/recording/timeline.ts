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
