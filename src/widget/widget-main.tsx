import React from "react";
import ReactDOM from "react-dom/client";
import "../styles/tokens.css";
import "../styles/widget.css";
import { WidgetApp } from "./WidgetApp";

const rootEl =
  document.getElementById("widget-root") ?? document.getElementById("root");

if (rootEl) {
  ReactDOM.createRoot(rootEl).render(
    <React.StrictMode>
      <WidgetApp />
    </React.StrictMode>,
  );
}
