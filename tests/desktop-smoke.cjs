// Exercise the compiled UI with a synthetic in-memory native bridge. No device access.
const {JSDOM}=require("jsdom"),fs=require("fs"),assert=require("node:assert/strict");
const {window:w}=new JSDOM('<div id="root"></div>',{url:"http://localhost",runScripts:"outside-only",pretendToBeVisual:true});
const errors=[];
w.addEventListener("error",e=>errors.push(e.error));
w.BroadcastChannel=BroadcastChannel;
w.TextEncoder=TextEncoder;
w.TextDecoder=TextDecoder;
w.HTMLMediaElement.prototype.pause=()=>{};
let openedMedia,row,plan,extras={},edited,reported,copied;
const teamsMode=process.argv.includes("--teams");
let detected=false, nextSample, holdCheck=false, releaseCheck;
const timeout=w.setTimeout.bind(w);
w.setTimeout=(fn,ms,...args)=>{
 if(teamsMode&&ms===10000){nextSample=fn;return timeout(()=>{},60000)}
 return timeout(fn,ms,...args);
};
const motor=process.argv.includes("--motor");
const queued=process.argv.includes("--queue");
let cancel,activeKey;
Object.defineProperty(w.navigator,"language",{value:"en-US"});
const broken=process.argv.includes("--broken");
const doc=w.document;
const speaker="voice-"+"a".repeat(32);
let clipIndex=-1,released=0;
w.URL.createObjectURL=()=>"blob:preview";
w.URL.revokeObjectURL=()=>released++;
w.HTMLMediaElement.prototype.play=async()=>{};
const calls=[];
let liveRows=[],clock=0,delayed=false;
const intervals=new Map();
const schedule=w.setInterval.bind(w);
w.setInterval=(fn,ms,...args)=>{
 if(ms===300||ms===1500||ms===5000){intervals.set(ms,fn);return schedule(()=>{},60000)}
 return schedule(fn,ms,...args);
};
const monotonic=w.performance.now.bind(w.performance);
w.performance.now=()=>monotonic()+clock;
let speakerName="Sam",added=false;
const region=JSON.stringify(["Sam",[1280,800,120,80,980,620]]);
let batchAction;
let snapshot=null,accessChecks=0,confirmed=null;
let counter=0;
w.navigator.clipboard={writeText:async v=>{copied=v}};
w.__TAURI_INTERNALS__={convertFileSrc:path=>"file://"+path,transformCallback:()=>++counter,invoke:async(cmd,a={})=>{
 switch(cmd){
  case "due_audio":
    if(queued||row?.status!=="completed")return [];
    await wait(350);
    return [{id:row.id,tracks:2,images:1,bytes:10485760,expiry:"1000",files:{}}];
  case "review_expired":
    batchAction=a;
    throw "Synthetic changed media";
  case "retention":
    if(a.confirm){confirmed=a;throw "Audio is protected or the deadline changed"}
    return {expiry:1000,due:true,eligible:true,deleted:false,invalid:false};
  case "resources":return [0,0,0,null,{}, {},null];
  case "capture_access":return {microphone:"allowed",screen:true,accessibility:++accessChecks>1};
  case "retry_ocr":{
    const [item]=JSON.parse(extras.screens);
    assert.equal(a.expected,item.path);
    extras.screens=JSON.stringify([{...item,text:"Recovered slide",error:null}]);
    return;
  }
  case "available_windows":return [["12/3","Teams"]];
  case "share_signal":return a.region?region:"Sam";
  case "add_screen":snapshot=a;return null;
  case "voice_example":return 3;
  case "voice_clip":clipIndex=a.index;return new w.ArrayBuffer(64);
  case "voice_bank":
    if(a.id){assert.equal(a.id,speaker);speakerName=a.name}
    return [[speaker,speakerName]];
  case "queue_state":return (motor&&row?.status==="interrupted")||(queued&&row?.status==="completed")?[[row.id,0]]:[];
  case "describe_frame":
    activeKey=a.key;assert.ok(activeKey);
    return new Promise((_,reject)=>{cancel=reject});
  case "configure_model":
    assert.equal(a.size,"base");assert.ok(a.key);
    activeKey=a.key;
    return new Promise((_,reject)=>{cancel=reject});
  case "import_files":
    activeKey=a.key;
    a.updates.onmessage({index:2,total:3,file:"test.mp4"});
    return new Promise(resolve=>{cancel=()=>resolve(["previous.wav: invalid track"])});
  case "transcribe":
    assert.ok(a.key);
    activeKey=a.key;
    a.updates.onmessage({stage:"decode",track:"mic",position:20,total:60});
    return new Promise((_,reject)=>{cancel=reject});
  case "cancel_assistant":
    assert.equal(a.key,activeKey);
    cancel("Cancelled");return;
  case "diagnostics":return {platform:"macos",queue:0,ffmpeg:true,preferenceError:broken?"bad preference":null};
  case "teams":
    if(holdCheck)return new Promise(resolve=>{releaseCheck=resolve});
    return detected;
  case "levels":
    if(motor){row={...row,status:"interrupted",duration_ms:1200};throw "Synthetic capture failure"}
    return [];
  case "sessions":
    if(a.action==="start"){
     if(broken){
       assert.ok(a.mic&&a.system);
       assert.equal(a.options.manualTranscription,true);
       assert.equal(a.live,false);
       assert.equal(a.options.plan.model,"");
     }
     plan=a.options.plan;
     row={id:"dd83e3ab-1360-4040-b3c8-19ce3afe398e",title:"Synthetic",status:"running",tags:"",notes:"",transcript:"",duration_ms:0,started_ms:Date.now()};
     extras.assistant=JSON.stringify({...plan,reviewModel:plan.automatic&&plan.model||undefined,background:!!plan.model,covered:[],items:[],chat:[]});
    }
    if(a.action==="stop")row={...row,status:"completed",duration_ms:62000,transcript:"[00:00] "+speaker+": Hello\n[00:03] "+speaker+": Welcome\n[00:08] Lee: Thanks"};
    return row?[row]:[];
  case "add_source":
    assert.equal(a.id,row.id);assert.equal(a.system,true);added=true;return;
  case "tracks":return row.status==="running"?["mic.wav"]:queued?[]:["mic.wav","system.wav"];
  case "extra":if(a.value!==undefined)extras[a.key]=a.value;return extras[a.key]||"";
  case "live_text":return [liveRows,"",delayed];
  case "open_media":openedMedia=a;return true;
  case "assistant":
    if(a.request.question==="Which topic?"){
      assert.equal(a.request.transcript,"");
      assert.equal(a.request.agenda,"First\nSecond");
      return {answers:[{answer:"First",quote:"First",source:"Agenda"}]};
    }
    if(a.request.metadata){
      assert.equal(a.request.endpoint,"http://127.0.0.1:5001");
      if(a.request.listModels){assert.equal(a.request.transcript,"");return ["demo"]}
      return {title:"Fixture title",tags:["One","Two"]};
    }
    if(a.request.lookup){
      assert.equal(a.request.lookup,"sections");
      assert.deepEqual(Array.from(a.request.topics),["First","Second"]);
      assert.equal(a.request.transcript,undefined);
      a.updates.onmessage({stage:"lookup",position:1,total:2});
      await wait(40);
      assert.match(doc.body.textContent,/Looking up topics · 1\/2/);
      return {sources:[["Policy","Synthetic excerpt"]],failed:[]};
    }
    if(!a.request.transcript)return [];
    if(!calls.length){
      assert.equal(a.request.cards[0].body,"Milestone dates");
      assert.equal(a.request.cards[1].collectionOnly,true);
      assert.equal(a.request.collectDocuments,true);
      assert.equal(a.request.sources.length,0);
    }
    calls.push(a.request.transcript);
    if(calls.length===2)throw "Synthetic unavailable";
    return {items:[],title:"Demo",tags:[],answers:[]};
  case "report":reported=a;return true;
  case "edit":edited=a;return true;
  default:return [];
 }
}};
const path="apps/desktop/dist/assets/";
const source=fs.readFileSync(path+fs.readdirSync(path).find(n=>n.endsWith(".js")),"utf8");
const wait=(ms=100)=>new Promise(res=>setTimeout(res,ms));
const find=(tag,text)=>[...doc.querySelectorAll(tag)].find(el=>el.textContent.trim().startsWith(text));
async function waitFor(tag,text){
 const end=Date.now()+8000;
 while(Date.now()<end){
   const el=find(tag,text);
   if(el)return el;
   await wait(40);
 }
 throw new Error("Timed out waiting for "+text);
}
const click=async el=>{assert.ok(el);el.click();await wait()};
const input=async(el,v)=>{Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el),"value").set.call(el,v);el.dispatchEvent(new w.Event("input",{bubbles:true}));await wait()};
async function run(){
 if(broken)w.localStorage.setItem("zone","Unknown/Synthetic");
 w.eval(source);await wait(400);
 if(teamsMode){
   await click(find("label","Microphone").querySelector("input"));
   await click(find("label","Teams meeting prompts").querySelector("input"));
   const sample=async value=>{detected=value;await nextSample();await wait()};
   await sample(true);
   assert.ok(find("button","Yes"));assert.equal(row,undefined);
   await click(find("button","Not now"));
   await sample(true);assert.equal(find("button","Yes"),undefined);
   await sample(false);await sample(false);await sample(true);
   detected=false;
   await click(find("button","Yes"));assert.equal(row,undefined);
   await sample(true);
   holdCheck=true;
   await click(find("button","Yes"));
   await click(find("button","Not now"));
   releaseCheck(true);await wait();holdCheck=false;
   assert.equal(row,undefined);
   await sample(false);await sample(false);await sample(true);
   await click(find("button","Yes"));assert.equal(row.status,"running");
   await sample(false);assert.equal(find("button","Yes"),undefined);
   await sample(false);assert.ok(find("button","Yes"));
   await sample(true);assert.equal(find("button","Yes"),undefined);
   await click(find("button","Stop recording"));
   await sample(true);assert.equal(find("button","Yes"),undefined);
   assert.equal(row.status,"completed");
   return;
 }
 if(motor){
   await click(find("label","Microphone").querySelector("input"));
   await click(await waitFor("button","Record"));
   await waitFor("button","Stop recording");
   intervals.get(300)();await wait();
   assert.match(doc.body.textContent,/Synthetic capture failure/);
   assert.equal(find("button","Stop recording"),undefined);
   await click(await waitFor("button","Retry pending"));
   await click(await waitFor("button","Cancel transcription"));
   assert.ok(find("button","Resume queue"));
   return;
 }
 if(broken){
   assert.match(doc.body.textContent,/bad preference/);
   assert.match(doc.body.textContent,/Invalid saved time zone/);
   assert.equal(w.localStorage.getItem("zone"),"Unknown/Synthetic");
   await click(find("button","Keep system time zone"));
   assert.equal(w.localStorage.getItem("zone"),null);
   await click(find("button","Select both tracks"));
   assert.equal(find("label","Record without automatic").querySelector("input").checked,true);
   assert.equal(find("label","Live text"),undefined);
   await click([...doc.querySelectorAll("button")].find(b=>b.textContent==="Record"));
   assert.equal(row.status,"running");
   return;
 }
 if(!queued){
   await click(find("summary","Local diagnostics"));
   await input(find("label","Default glossary").querySelector("textarea")," Vox \nvox\nOpenVoxis");
   await click(find("button","Save default glossary"));
   assert.equal(w.localStorage.getItem("default-glossary"),"Vox\nOpenVoxis");
   await click(find("summary","Transcription model"));
   await click(find("button","Download, validate and use"));
   await click(find("button","Cancel setup"));
   assert.equal(find("button","Cancel setup"),undefined);
   assert.equal(find("button","Download, validate and use").disabled,false);
   await click(find("summary","Import Recorder settings"));
   const file=doc.querySelector('input[aria-label="Recorder config.json"]');
   const settings=JSON.stringify({no_speech_threshold:0.43,whisper_language:"pt",llm_api_key:"synthetic-private",keep_audio:false});
   Object.defineProperty(file,"files",{value:[{size:settings.length,text:async()=>settings}]});
   file.dispatchEvent(new w.Event("change",{bubbles:true}));await wait();
   assert.equal(w.localStorage.getItem("no-speech"),null);
   assert.ok(!doc.body.textContent.includes("synthetic-private"));
   await click(find("button","Apply settings"));
   assert.equal(w.localStorage.getItem("no-speech"),"43");
   assert.equal(w.localStorage.getItem("speech-language"),"pt");
   assert.equal(w.localStorage.getItem("keep_audio"),null);
   assert.ok(!JSON.stringify(w.localStorage).includes("synthetic-private"));

   assert.match(doc.body.textContent,/Accessibility for Teams sharing detection · No access/);
   const language=doc.querySelector('option[value="pt-BR"]').parentElement;
   language.value="pt-BR";language.dispatchEvent(new w.Event("change",{bubbles:true}));await wait();
   assert.match(doc.body.textContent,/Acessibilidade para detectar compartilhamento no Teams · Sem acesso/);
   await click(find("button","Verificar permissões novamente"));
   assert.match(doc.body.textContent,/Acessibilidade para detectar compartilhamento no Teams · Permitido/);
   language.value="en";language.dispatchEvent(new w.Event("change",{bubbles:true}));await wait();
   assert.match(doc.body.textContent,/Accessibility for Teams sharing detection · Allowed/);
   await click(find("summary","Local diagnostics"));
   await click(find("summary","Voice library"));
   const bank=find("summary","Voice library").parentNode.querySelector("select");
   bank.value=speaker;bank.dispatchEvent(new w.Event("change",{bubbles:true}));await wait();
   await click(find("button","Listen · Sam · 1"));
   assert.equal(clipIndex,0);
   await click(find("button","Listen · Sam · 3"));
   assert.equal(clipIndex,2);
   await click(find("button","Stop · Sam · 3"));
   assert.equal(released,2);
   await click(find("summary","Voice library"));
   await click(find("button","Import files"));
   assert.match(doc.body.textContent,/Importing 2 . 3 · test.mp4/);
   await click(find("button","Cancel import"));
   assert.match(doc.body.textContent,/previous.wav: invalid track/);
   assert.equal(find("button","Cancel import"),undefined);
   await click(find("button","OK"));
   extras.screens=JSON.stringify([{path:"screen-1.png",at:6.5,error:"OCR failed",text:""}]);
 }
 await click(find("label","Microphone").querySelector("input"));
 await click(find("summary","Prepare meeting"));
 if(!queued)assert.equal(find("label","Glossary").querySelector("textarea").value,"Vox\nOpenVoxis");
 await input(find("label","Agenda,").querySelector("textarea"),"First\nSecond");
 await click(find("summary","Meeting cards"));
 await input(find("label","Card title").querySelector("input"),"Planning");
 await input(find("label","Card content").querySelector("textarea"),"Milestone dates");
 await click(find("button","Add meeting card"));
 if(!queued)await input(find("label","Local model").querySelector("input"),"local-test");
 const retention=find("label","Review audio after transcription").querySelector("select");
 assert.equal(retention.value,"30");
 await click(find("summary","Custom deadline"));
 const days=find("label","Days (1 to 3650)").querySelector("input");
 await input(days,"3651");
 assert.ok(find("button","Apply deadline").disabled);
 await input(days,"47");
 await click(find("button","Apply deadline"));
 assert.equal(retention.value,"47");
 retention.value="0";
 retention.dispatchEvent(new w.Event("change",{bubbles:true}));
 await input(find("label","Planned minutes").querySelector("input"),"5");
 await click([...doc.querySelectorAll("button")].find(b=>b.textContent==="Record"));
 await click(find("button","Add system audio"));
 assert.equal(added,true);
 assert.equal(find("button","Add system audio"),undefined);
 assert.equal(plan.retentionDays,0);assert.equal(plan.minutes,5);assert.equal(plan.agenda,"First\nSecond");
 assert.match(doc.body.textContent,/2 topics remaining/);
 const closing=find("summary","Before you finish").parentElement;
 assert.ok(closing.open);
 await click(closing.querySelector("input"));
 assert.doesNotMatch(closing.textContent,/First/);
 assert.match(closing.textContent,/Second/);
 await click(find("summary","Assistant and chat"));
 assert.deepEqual(JSON.parse(extras.assistant).covered,["First"]);
 if(!queued){
   await input(doc.querySelector('input[placeholder="Ask about this meeting"]'),"Which topic?");
   await click(find("button","Ask"));
   assert.equal(JSON.parse(extras.assistant).chat[0].source,"Agenda");
   await click(find("button","Clear chat"));
   assert.deepEqual(JSON.parse(extras.assistant).chat,[]);
   const panel=find("summary","Prepare context from the agenda").parentElement;
   await click(panel.querySelector("summary"));
   const connector=panel.querySelector("select");
   connector.value="sections";connector.dispatchEvent(new w.Event("change",{bubbles:true}));await wait();
   for(const box of panel.querySelectorAll('input[type="checkbox"]'))await click(box);
   await click(find("button","Look up checked topics"));
   await click(find("button","Make available only for collection"));
   await click(find("button","Save for collection only in this meeting"));
   assert.equal(JSON.parse(extras.assistant).cards[1].collectionOnly,true);
   await click(find("button","Dismiss meeting card"));
   assert.equal(JSON.parse(extras.assistant).cards[0].dismissed,true);
   await click(find("button","Restore meeting card"));
   await click(find("button","Dismiss card"));
   assert.equal(find("button","Dismiss card"),undefined);
   assert.ok(find("button","Remove from collection"));
   await click(find("label","Use excerpts").querySelector("input"));
   const pulse=async seconds=>{clock+=seconds*1000;intervals.get(5000)();await wait()};
   const poll=async()=>{intervals.get(1500)();await wait()};
   liveRows=[["a","[00:00] A: First item"]];delayed=true;
   await poll();await pulse(0);await pulse(95);
   assert.equal(calls.length,0);
   await pulse(90);
   assert.deepEqual(calls,[liveRows[0][1]]);
   delayed=false;
   liveRows=[...liveRows,["b","[00:35] B: Second item"]];
   await poll();await pulse(0);await pulse(35);
   assert.equal(calls[1],liveRows[1][1]);
   assert.match(doc.body.textContent,/Collection paused/);
   await click(find("label","Collect new speech").querySelector("input"));
   await pulse(40);
   assert.equal(calls[2],liveRows[1][1]);
   await click(find("label","Collect new speech").querySelector("input"));
   await click(find("summary","Screens and recognized text"));
   await click(find("button","Retry text recognition"));
   assert.ok(doc.body.textContent.includes("Recovered slide"));
   assert.equal(find("button","Retry text recognition"),undefined);
   await input(find("label","Local Ollama vision model").querySelector("input"),"fixture");
   await click(find("button","Describe this image locally"));
   await click(find("button","Cancel description"));
   assert.equal(find("button","Cancel description"),undefined);
   assert.ok(doc.body.textContent.includes("Recovered slide"));
   await click(find("button","List visible windows"));
   const select=doc.querySelector('select[aria-label="Window"]');
   select.value="12/3";select.dispatchEvent(new w.Event("change",{bubbles:true}));await wait();
   await click(find("label","Only when sharing").querySelector("input"));
   await click(find("button","Capture every"));
   assert.equal(snapshot.sharedRegion,null);
   assert.equal(snapshot.sharedPresenter,"Sam");
   await click(find("button","Stop snapshots"));
   await click(find("label","Automatically crop").querySelector("input"));
   await click(find("button","Capture every"));
   assert.equal(snapshot.sharedRegion,region);
   assert.equal(snapshot.sharedPresenter,null);
   assert.equal(snapshot.target,"12/3");
   await click(find("button","Stop snapshots"));
 }
 await click(find("button","Stop recording"));
 if(queued){
   assert.equal(doc.querySelector("progress").value,20);
   await click(find("button","Cancel transcription"));
   assert.equal(w.localStorage.getItem("pause-transcription"),"true");
   assert.ok(find("button","Resume queue"));
   assert.equal(doc.querySelector("progress"),null);
   return;
 }
 await click(await waitFor("summary","Expired media"));
 await click(find("button","Decide later"));
 assert.equal(batchAction,undefined);
 await click(find("button","Expired media"));
 await click(find("summary","Expired media"));
 assert.match(doc.body.textContent,/10.0 MiB/);
 await click(find("button","Delete listed audio and screens"));
 assert.equal(batchAction,undefined);
 await click(find("button","Confirm permanent batch deletion"));
 assert.equal(batchAction.action,"delete");
 assert.equal(batchAction.expected[0].id,row.id);
 assert.match(doc.body.textContent,/Synthetic changed media/);
 await wait(450);
 await click(find("button","Keep all forever"));
 await click(find("button","Confirm retention change"));
 assert.equal(batchAction.action,"keep");
 await wait(450);
 await click(await waitFor("button","Delete expired audio"));
 assert.equal(confirmed,null);
 await click(find("button","Confirm permanent deletion"));
 assert.equal(confirmed.id,row.id);
 assert.equal(confirmed.expectedExpiry,1000);
 assert.match(doc.body.textContent,/deadline changed/);
 await click(find("button","Refresh"));
 await click(find("summary","Details and notes"));
 const speakerFilter=find("option","All speakers").parentElement;
 assert.deepEqual([...speakerFilter.options].map(o=>o.textContent),["All speakers","Lee · 1","Sam · 1"]);
 speakerFilter.value="Lee";
 speakerFilter.dispatchEvent(new w.Event("change",{bubbles:true}));await wait();
 assert.ok(find("button","Clear (1)"));
 await click(find("button","Clear (1)"));
 assert.equal(speakerFilter.value,"");
 const beforeFilter=find("label","Notes").querySelector("textarea");
 await input(beforeFilter,"Unsaved review");
 const search=doc.querySelector('input[placeholder="Search meetings"]');
 await input(search,"nonexistent meeting");
 assert.ok(!beforeFilter.isConnected);
 await input(search,"");
 await click(await waitFor("summary","Details and notes"));
 assert.equal(find("label","Notes").querySelector("textarea").value,"Unsaved review");
 const tracks=[...doc.querySelectorAll(".track audio")];
 assert.equal(tracks.length,2);
 for(const [index,track] of tracks.entries()){
   let paused=true;
   Object.defineProperties(track,{duration:{value:index?62:5},paused:{get:()=>paused}});
   track.play=async()=>{paused=false;track.dispatchEvent(new w.Event("play"))};
   track.pause=()=>{paused=true};
 }
 await click(find("button","Open audio"));
 assert.equal(openedMedia.id,row.id);
 assert.ok(["system","mic"].includes(openedMedia.track));
 await click(find("button","Open meeting folder"));
 assert.equal(openedMedia.track,null);
 await click(find("summary","Suggest title and tags"));
 await input(find("label","Local endpoint").querySelector("input"),"http://127.0.0.1:5001");
 await click(find("button","List models"));
 await input(find("label","Title model").querySelector("input"),"demo");
 await click(find("button","Generate suggestion"));
 await click(find("button","Apply to draft"));
 const tags=find("label","Tags").querySelector("input");
 assert.equal(tags.value,"One, Two");
 await click(doc.querySelector('[aria-label="Remove tag One"]'));
 await click(find("button","Refresh library"));
 assert.equal(tags.value,"Two");
 assert.ok(tags.isConnected);
 const noteArea=find("label","Notes").querySelector("textarea");
 await input(noteArea,"[00:05] **Review**\nUntimed");
 await click(find("summary","Note list"));
 await click(find("button","Edit note"));
 assert.equal(noteArea.selectionStart,0);
 assert.equal(noteArea.selectionEnd,18);
 await click(find("button","Copy note"));
 assert.equal(copied,"[00:05] **Review**");
 await click(find("button","Remove note"));
 assert.equal(noteArea.value,"Untimed");
 await click(find("button","Undo note removal"));
 assert.equal(noteArea.value,"[00:05] **Review**\nUntimed");
 await input(tags,"Two, two, Three");
 await click([...doc.querySelectorAll("button")].find(b=>b.textContent==="Save"));
 assert.equal(edited.tags,"Two, Three");
 assert.equal(edited.title,"Fixture title");
 await click(find("button","Play meeting"));
 assert.ok(tracks.every(t=>!t.paused));
 tracks[1].currentTime=3;
 tracks[1].dispatchEvent(new w.Event("timeupdate"));await wait();
 assert.equal(tracks[0].currentTime,3);
 assert.match(doc.querySelector('[aria-current="time"]').textContent,/Welcome/);
 await click([...doc.querySelectorAll(".utterance")].find(el=>el.textContent.includes("Thanks")));
 assert.equal(tracks[0].paused,true);assert.equal(tracks[1].paused,false);
 assert.equal(tracks[1].currentTime,8);
 await click(find("button","Pause"));
 assert.ok(tracks.every(t=>t.paused));
 await click(find("button","Name speaker"));
 await input(find("label","Name across all meetings").querySelector("input"),"Renamed");
 await click(find("button","Save name"));
 assert.equal(speakerName,"Renamed");
 await click(find("button","Copy block"));assert.match(copied,/Renamed: Hello/);assert.match(copied,/Hello\n.*Welcome/);
 await click(find("summary","Assistant and chat"));
 assert.match(doc.body.textContent,/Milestone dates/);
 await click(find("label","Open report").querySelector("input"));
 await click(find("button","Export HTML"));
 assert.equal(reported.open,true);assert.match(reported.content,/\[x\] First/);
}
run().then(()=>{assert.deepEqual(errors,[]);console.log("UI OK",teamsMode?"Teams prompts":motor?"motor failure":broken?"recovery":queued?"queue cancellation":"agenda, timer, capture, turns, export");process.exit(0)}).catch(e=>{console.error(String(e.stack).slice(0,350),errors,doc.body.textContent.slice(-750));process.exit(1)});
