import {CallPanel} from "./features/recording/CallPrompt";
import {createRoot} from "react-dom/client";
import {Simulator} from "./features/recording/Simulator";
import "./styles.css";

createRoot(document.getElementById("root")!).render(location.hash.startsWith("#call/")?<CallPanel/>:<Simulator/>);
