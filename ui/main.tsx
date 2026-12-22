import React from "react";
import ReactDOM from "react-dom/client";
import "./index.css";
import App from "./App";
import TapdFloatingWidget from "./pages/TapdFloatingWidget";

const params = new URLSearchParams(window.location.search);
const isTapdWidget = params.get("widget") === "tapd";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    {isTapdWidget ? <TapdFloatingWidget /> : <App />}
  </React.StrictMode>,
);
