// Only explicitly supported, bounded preferences may cross the import boundary.
export function legacyPreferences(text:string,zones:string[],mac:boolean){
 const data:unknown=JSON.parse(text);
 if(!data||typeof data!=="object"||Array.isArray(data))throw Error("Invalid configuration");
 const entries:Record<string,string>={};
 let rejected=0;
 for(const [key,value] of Object.entries(data)){
   const numeric=typeof value==="number"&&Number.isFinite(value);
   const flag=typeof value==="boolean";
   if(key==="whisper_language"&&typeof value==="string"&&["auto","en","pt"].includes(value))
     entries["speech-language"]=value==="auto"?"":value;
   else if(key==="time_zone"&&typeof value==="string"&&(value==="system"||value==="UTC"||zones.includes(value)))
     entries.zone=value==="system"?"":value;
   else if(key==="group_speaker_max_turns"&&numeric&&Number.isInteger(value)&&value>=1&&value<=50)
     entries["turn-limit"]=String(value);
   else if(key==="no_speech_threshold"&&numeric&&value>=0&&value<=1)
     entries["no-speech"]=String(Math.round(value*100));
   else if(key==="diarization_threshold"&&numeric&&value>=0.4&&value<=0.95)
     entries["voice-minimum"]=String(Math.round(value*100));
   else if(key==="min_speech_duration"&&numeric&&value>=0&&value<=3)
     entries["min-speech-ms"]=String(Math.round(value*1000));
   else if(key==="condition_on_previous_text"&&flag)entries["previous-text"]=String(value);
   else if(key==="skip_mic_copy"&&flag)entries["mic-copy"]=String(value);
   else if(key==="record_mic"&&flag)entries["default-mic"]=String(value);
   else if(key==="record_system"&&flag)entries["default-system"]=String(value);
   else if(key==="echo_cancellation"&&flag&&mac)entries["default-acoustic"]=String(value);
   else rejected++;
 }
 return {entries,rejected};
}

export function turnLimit(){
 const value=Number(localStorage.getItem("turn-limit"));
 return Number.isInteger(value)&&value>=1&&value<=50?value:6;
}
