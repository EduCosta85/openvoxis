import {invoke} from "@tauri-apps/api/core";

export type Session = {
  id: string;
  title: string;
  notes: string;
  tags: string;
  starred: boolean;
  transcript: string;
  status: "running" | "completed" | "interrupted";
  duration_ms: number;
  started_ms: number;
};

export function sessions(action: "list" | "start" | "stop", id?: string, mic = false, system = false, live = false, language = "", input = "", acoustic=false, manualTranscription=false,plan?:{agenda:string;glossary:string;minutes:number;model:string}) {
  return invoke<Session[]>("sessions", {action, id, mic, system, live, language, input,options:{...speechOptions(),acoustic,manualTranscription,plan}});
}

export function speechOptions(){
  const percent=Number(localStorage.getItem("voice-minimum")||55);
  const gap=Number(localStorage.getItem("vad-ms")||2000);
  return {
    micCopy:localStorage.getItem("mic-copy")==="true",
    screenCase:localStorage.getItem("screen-case")==="true",
    liveVoices:localStorage.getItem("live-voices")==="true",
    echo:localStorage.getItem("filter-echo")!=="false",
    minimum:Number.isInteger(percent)&&percent>=40&&percent<=95?percent:55,
    silence:Number.isInteger(gap)&&gap>=200&&gap<=3000?gap:2000
  };
}
