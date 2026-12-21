import {createRoot} from "react-dom/client";
import {Simulator} from "./features/recording/Simulator";
import "./styles.css";

createRoot(document.getElementById("root")!).render(<Simulator/>);
