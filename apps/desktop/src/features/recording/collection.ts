export type Batch={text:string;previous:string;since:number;changed:number;due:boolean};

export function collect(state:Batch|undefined,text:string,now:number,backlogged=false):Batch{
  const next={
    text,previous:state?.previous??"",
    since:state?.since??now,
    changed:state?.text===text?state.changed:now,
    due:false
  };
  if(!text.trim()||text===next.previous)return {...next,since:now};
  const lines=text.trim().split("\n");
  const speaker=(line:string)=>/^\[\d+:\d+\] ([^:]+):/.exec(line)?.[1];
  const last=speaker(lines.at(-1)||"");
  const before=speaker(lines.at(-2)||"");
  const elapsed=now-next.since;
  const pause=now-next.changed>=10000;
  if(backlogged&&elapsed<180000)return next;
  next.due=elapsed>=90000||elapsed>=30000&&(pause||!!last&&!!before&&last!==before);
  return next;
}

export type LiveTurn={id:string;line:string};
export function pendingSpeech(previous:Map<string,string>,turns:LiveTurn[]){
  const current=new Map(turns.map(t=>[t.id,t.line]));
  const text=turns.filter(t=>previous.get(t.id)!==t.line).map(t=>t.line).join("\n");
  return {current,text};
}
