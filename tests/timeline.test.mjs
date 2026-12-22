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
