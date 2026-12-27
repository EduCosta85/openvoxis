// Loaded exclusively by the disposable webview test build.
const id="91d993ce-571b-4383-813a-c408112e1737";
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const extra=(key,value)=>window.__TAURI_INTERNALS__.invoke("extra",{id,key,value});
const report=value=>extra("probe",JSON.stringify(value));

async function until(test, message){
  for(let i=0;i<120;i++){
    if(await test())return;
    await sleep(100);
  }
  throw Error(message);
}

async function run(){
  const sessions=await window.__TAURI_INTERNALS__.invoke("sessions",{action:"list"});
  if(!sessions.some(s=>s.id===id))return;
  await extra("stage","driver ready");
  await until(()=>document.body.innerText.includes("OV synthetic QA"),"Fixture missing");
  await extra("stage","loaded");
  const rows=document.querySelectorAll("article + details");
  if(rows.length!==1)throw Error("Unexpected session count");
  const panel=rows[0];
  await until(async()=>await extra("waiting")==="yes","Review did not reach the fixture");
  const stop=()=>[...document.querySelectorAll("button")].find(b=>["Stop review","Interromper revisão"].includes(b.textContent));
  if(!stop()||stop().disabled)throw Error("No active review to cancel");
  await extra("stage","cancelling");
  stop().click();
  await until(()=>!stop(),"Review still running after cancellation");
  await extra("stage","opening media");
  panel.querySelector("summary").click();
  const audio=()=>[...panel.querySelectorAll(".track audio")];
  await until(()=>audio().length===2&&audio().every(p=>Number.isFinite(p.duration)),"Audio metadata unavailable");
  const [short,long]=audio();
  short.muted=long.muted=true;
  await extra("stage","metadata ready");
  const play=()=>panel.querySelector(".transport button").click();
  const position=()=>audio().map(p=>p.currentTime);
  play();
  await until(()=>audio().every(p=>!p.paused&&p.currentTime>0.4),"Playback did not start");
  await until(()=>Math.abs(short.currentTime-long.currentTime)<0.2,"Playback not synchronized");
  play();
  await until(()=>audio().every(p=>p.paused),"Pause failed");
  const paused=position();
  await sleep(400);
  if(position().some((n,i)=>Math.abs(n-paused[i])>0.1))throw Error("Position moved while paused");
  const jump=[...panel.querySelectorAll(".utterance")].find(b=>b.textContent.includes("Running"));
  jump.click();
  await until(()=>short.paused&&!long.paused&&long.currentTime>8.25,"Jump beyond shorter track failed");
  await until(()=>jump.getAttribute("aria-current")==="time","Speech highlight did not follow playback");
  play();
  await report({paused,afterJump:position()});
}
run().catch(error=>report({error:String(error),tracks:[...document.querySelectorAll("audio")].map(p=>({
  duration:p.duration,position:p.currentTime,paused:p.paused,error:p.error?.code,ready:p.readyState
}))}));
