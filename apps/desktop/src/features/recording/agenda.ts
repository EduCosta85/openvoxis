export function agendaCards(agenda:string){
  return [...new Set(agenda.split(/\r?\n/).map(line=>line.trim()).filter(Boolean))];
}

export function remainingMinutes(minutes:number|undefined,seconds:number|undefined){
  if(!minutes||minutes<1||seconds===undefined||!Number.isFinite(seconds))return undefined;
  return Math.max(0,Math.ceil(minutes-seconds/60));
}
