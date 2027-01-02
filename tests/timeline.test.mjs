import test from "node:test";
import assert from "node:assert/strict";
import {timestamp,timeline,currentSpeech} from "../apps/desktop/src/features/recording/timeline.ts";
test("timestamps support long meetings and reject invalid seconds",()=>{
  assert.equal(timestamp("[65:05]"),3905);
  assert.equal(timestamp("[01:05:05]"),3905);
  assert.equal(timestamp("[03:60]"),undefined);
});
test("screens and notes share playback time without replacing speech",()=>{
  const rows=timeline("[00:02] first\n[00:07] second","untimed\n[00:00:07] task",[
    {at:7,text:"saved OCR",path:null},{at:-1,text:"invalid"},{at:3,text:"diagram"}]);
  assert.deepEqual(rows.map(x=>x.kind),["speech","screen","screen","note","speech"]);
  assert.equal(currentSpeech(rows,1),-1);
  assert.equal(currentSpeech(rows,5),0);
  assert.equal(currentSpeech(rows,7),4);
});

import {collect} from "../apps/desktop/src/features/recording/collection.ts";
test("live collection waits for a pause or a speaker change and bounds delay",()=>{
  const line="[00:02] mic: hi";
  const first=collect(undefined,line,0);
  assert.equal(collect(first,line,29000).due,false);
  assert.equal(collect(first,line,30000).due,true);
  assert.equal(collect(first,line+"\n[00:30] system: hi",30000).due,true);
  assert.equal(collect(first,line+" there",30000).due,false);
  assert.equal(collect(first,line+" there",90000).due,true);
  assert.equal(collect({...first,previous:line},line,90000).due,false);
});

import {reconcile} from "../apps/desktop/src/features/recording/reconcile.ts";
test("final review preserves human choices and rejects unsupported items",()=>{
  const original={kind:"task",text:"Book",owner:"me",quote:"Book today",provisional:true};
  const revised={...original,owner:"team"};
  for(const flag of ["confirmed","hidden","edited","done"]){
    const saved={...original,[flag]:true};
    assert.deepEqual(reconcile([saved],[revised],"Book today",true),[saved]);
  }
  const updated=reconcile([original],[revised,revised],"Book today",true);
  assert.equal(updated.length,1);
  assert.equal(updated[0].owner,"team");
  assert.deepEqual(reconcile([],[original],"unrelated",true),[]);
});
test("changed evidence archives the draft and keeps the replacement",()=>{
  const old={kind:"task",text:"Book",owner:"me",quote:"Book now",provisional:true};
  const next={...old,quote:"Book tomorrow"};
  const result=reconcile([old],[next],next.quote,true);
  assert.equal(result[0].superseded,true);
  assert.equal(result[1].provisional,false);
});

import {formatNotes} from "../apps/desktop/src/features/recording/notes.ts";
test("formatting keeps timestamps and restores inline selections",()=>{
  const notes="[00:14] review\nnext";
  const bold=formatNotes(notes,8,14,"bold");
  assert.equal(bold.value,"[00:14] **review**\nnext");
  assert.equal(formatNotes(bold.value,bold.start,bold.end,"bold").value,notes);
  const task=formatNotes(notes,0,notes.length,"task");
  assert.equal(task.value,"[00:14] - [ ] review\n- [ ] next");
  assert.equal(formatNotes(task.value,task.start,task.end,"task").value,notes);
});

import {groupTurns} from "../apps/desktop/src/features/recording/timeline.ts";
test("turns respect intervening notes, pauses, changes of speaker and size",()=>{
 const rows=timeline("[00:00] A: one\n[00:02] A: two\n[00:05] A: three\n[00:07] A: four\n[00:40] A: five\n[00:41] B: six","[00:04] note",[]);
 const turns=groupTurns(rows,3);
 assert.deepEqual(turns.map(t=>t.first),[0,2,3,5,6]);
 assert.deepEqual(turns.flatMap(t=>t.parts),rows);
 assert.equal(groupTurns(rows,1).length,rows.length);
});

import {agendaCards,remainingMinutes} from "../apps/desktop/src/features/recording/agenda.ts";
test("agenda skips blanks and duplicates and uses the recording clock",()=>{
 assert.deepEqual(agendaCards(" Budget\r\n\nBudget\nDates "),["Budget","Dates"]);
 assert.equal(remainingMinutes(30,1499),6);
 assert.equal(remainingMinutes(30,1500),5);
 assert.equal(remainingMinutes(30,1801),0);
 assert.equal(remainingMinutes(0,100),undefined);
});

import {figureCandidate} from "../apps/desktop/src/features/recording/timeline.ts";
test("vision selection ignores OCR errors and already described images",()=>{
 const frame={at:4,path:"screen.png",text:"meeting minutes ".repeat(12)};
 assert.equal(figureCandidate(frame),false);
 assert.equal(figureCandidate({...frame,text:"Gráfico "+frame.text}),true);
 assert.equal(figureCandidate({...frame,text:"",error:"failed"}),false);
 assert.equal(figureCandidate({...frame,text:"",description:"diagram"}),false);
 assert.equal(figureCandidate({...frame,text:""}),true);
});

test("live revisions follow one source identity without overwriting edits",()=>{
 const a={kind:"task",text:"Send",owner:"",quote:"send today"};
 const b={...a,quote:"send tomorrow"};
 const old=reconcile([],[a],a.quote,false,[{id:"mic-1",line:a.quote}]);
 const turns=[{id:"mic-1",line:b.quote}];
 assert.deepEqual(reconcile(old,[b],b.quote,false,turns).map(x=>x.quote),[b.quote]);
 assert.deepEqual(reconcile([{...old[0],edited:true}],[b],b.quote,false,turns).map(x=>x.quote),[a.quote]);
});

import {legacyPreferences} from "../apps/desktop/src/features/recording/legacy.ts";
test("import only compatible local settings and ignore private or destructive fields",()=>{
 const preview=legacyPreferences(JSON.stringify({
   group_speaker_max_turns:15,time_zone:"America/Sao_Paulo",whisper_language:"auto",
   min_speech_duration:0.8,diarization_threshold:0.45,condition_on_previous_text:false,
   record_mic:true,record_system:false,echo_cancellation:true,skip_mic_copy:true,
   llm_api_key:"secret",llm_endpoint:"private",recordings_path:"private",keep_audio:false,
   read_shared_screen:true
 }),["America/Sao_Paulo"],true);
 assert.deepEqual(preview.entries,{"turn-limit":"15",zone:"America/Sao_Paulo","speech-language":"",
   "min-speech-ms":"800","voice-minimum":"45","previous-text":"false",
   "default-mic":"true","default-system":"false","default-acoustic":"true","mic-copy":"true"});
 assert.equal(preview.rejected,5);
});
test("invalid preferences never coerce strings to enabled flags",()=>{
 for(const value of ["null","[]","{"])assert.throws(()=>legacyPreferences(value,[],false));
 const data={record_mic:"false",whisper_language:"xx",min_speech_duration:-1,
  time_zone:"bad",no_speech_threshold:2,group_speaker_max_turns:1.5,echo_cancellation:true};
 assert.deepEqual(legacyPreferences(JSON.stringify(data),[],false).entries,{});
});

import {pendingSpeech} from "../apps/desktop/src/features/recording/collection.ts";
test("live queue defers collection for at most three minutes",()=>{
 const text="[00:01] A: review";
 const first=collect(undefined,text,0,true);
 assert.equal(collect(first,text,90000,true).due,false);
 assert.equal(collect(first,text,179999,true).due,false);
 assert.equal(collect(first,text,180000,true).due,true);
 assert.equal(collect(first,text,65000,false).due,true);
});
test("collect only changed turns and keep previous snapshot intact on failure",()=>{
 const turns=[{id:"a",line:"one"},{id:"b",line:"two"}];
 const previous=pendingSpeech(new Map(),turns).current;
 const updated=[{id:"a",line:"corrected"},turns[1],{id:"c",line:"new"}];
 const delta=pendingSpeech(previous,updated);
 assert.equal(delta.text,"corrected\nnew");
 assert.equal(pendingSpeech(previous,updated).text,delta.text);
 assert.equal(pendingSpeech(delta.current,updated).text,"");
});
test("removed evidence retires only unprotected drafts",()=>{
 const draft={kind:"task",text:"Send",owner:"",quote:"send today",provisional:true,turn:"a"};
 assert.equal(reconcile([draft],[],"unrelated",false,[])[0].superseded,true);
 for(const flag of ["hidden","done","edited","confirmed"]){
   const protectedItem={...draft,[flag]:true};
   assert.deepEqual(reconcile([protectedItem],[],"unrelated",true),[protectedItem]);
 }
});
test("revisions cannot recreate dismissed, resolved or confirmed decisions",()=>{
 const first={kind:"decision",text:"Use A",owner:"",quote:"Use A",turn:"a",provisional:true};
 const next={kind:"decision",text:"Use B",owner:"",quote:"Use B"};
 for(const flag of ["hidden","done","confirmed","edited"]){
   const saved={...first,[flag]:true};
   const turns=[{id:"a",line:"Use B"}];
   assert.deepEqual(reconcile([saved],[next],"Use B",false,turns),[saved]);
 }
});

import {noteEntries,withoutNote} from "../apps/desktop/src/features/recording/notes.ts";
test("note actions preserve duplicate timestamps, blank lines and emoji offsets",()=>{
  const text="📌 intro\n\n[00:01] A\n[00:01] A";
  const rows=noteEntries(text);
  assert.equal(rows.length,3);
  for(const row of rows)assert.equal(text.slice(row.start,row.end),row.text);
  assert.equal(withoutNote(text,rows[2].start,rows[2].end),"📌 intro\n\n[00:01] A");
  assert.equal(withoutNote(text,0,rows[0].end),"\n[00:01] A\n[00:01] A");
  assert.equal(withoutNote("solo",0,4),"");
});

import {speakerIndex,glossaryTerms} from "../apps/desktop/src/features/recording/library.ts";
test("count meetings per speaker, including imported names",()=>{
  const index=speakerIndex([{id:"a",transcript:"[00:01] Lee: hi\n[00:02] Lee: [00:03] Ana: quote\n[00:05] system: audio"},
    {id:"b",transcript:"[01:00:09] Lee: hello\n[60:10] voice-123: yes"}]);
  assert.deepEqual([...index.keys()],["Lee","voice-123"]);
  assert.deepEqual([...index.get("Lee")],["a","b"]);
});
test("default glossary preserves first spelling",()=>{
  assert.equal(glossaryTerms(" Áudio \r\náudio\n\n Open Vox "),"Áudio\nOpen Vox");
});

import {namedSpeakers,meetingLabel} from "../apps/desktop/src/features/recording/library.ts";
test("named speaker filter excludes anonymous profiles without conflating equal names",()=>{
  const a="voice-"+"a".repeat(32),b="voice-"+"b".repeat(32);
  const index=speakerIndex([{id:"x",transcript:[a,b,"Speaker 1","Lee"].map(name=>"[00:01] "+name+": hello").join("\n")}]);
  assert.deepEqual([...namedSpeakers(index,{[a]:"Voice aaaaaa"})],[["Lee","Lee"]]);
  const names=namedSpeakers(index,{[a]:"Lee",[b]:"Lee"});
  assert.deepEqual([...names.keys()],[a,b,"Lee"]);
  assert.equal(new Set(names.values()).size,3);
});
test("review and history distinguish repeated titles in the selected zone and fall back to ID",()=>{
  const row={id:"meeting-2",title:" Sync ",started_ms:Date.UTC(2025,0,1,1)};
  assert.match(meetingLabel(row,"pt-BR","America/Sao_Paulo"),/^Sync · 31\/12\/2024/);
  assert.match(meetingLabel(row,"pt-BR","UTC"),/^Sync · 01\/01\/2025/);
  assert.equal(meetingLabel({...row,started_ms:NaN},"en",""),"Sync · meeting-2");
  assert.equal(meetingLabel({...row,title:"",started_ms:0},"en",""),"meeting-2");
});
