export type Format="bold"|"italic"|"bullet"|"task"|"heading";

export function formatNotes(value:string,start:number,end:number,format:Format){
  if(format==="bold"||format==="italic"){
    const marker=format==="bold"?"**":"_";
    const selected=value.slice(start,end);
    const undo=value.slice(0,start).endsWith(marker)&&value.slice(end).startsWith(marker);
    const left=undo?value.slice(0,start-marker.length):value.slice(0,start)+marker;
    const right=undo?value.slice(end+marker.length):marker+value.slice(end);
    return {value:left+selected+right,start:left.length,end:left.length+selected.length};
  }
  const prefix={bullet:"- ",task:"- [ ] ",heading:"## "}[format];
  const left=value.slice(0,start).lastIndexOf("\n")+1;
  const boundary=value.indexOf("\n",end>start?end-1:end);
  const right=boundary<0?value.length:boundary;
  const lines=value.slice(left,right).split("\n");
  const split=lines.map(line=>line.match(/^(\[\d+:\d+(?::\d+)?\]\s*)?([\s\S]*)$/)!);
  const undo=split.every(([, ,body])=>body!.startsWith(prefix));
  const block=split.map(([,stamp,body])=>(stamp||"")+(undo?body!.slice(prefix.length):prefix+body!.replace(/^(?:- \[ \] |- |## )/,""))).join("\n");
  return {value:value.slice(0,left)+block+value.slice(right),start:start===end?left+block.length:left,end:left+block.length};
}
