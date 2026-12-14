import React from "react";
import ReactDOM from "react-dom/client";
import { HashRouter } from "react-router";
import { ThemeProvider } from "flowbite-react";
import { ThemeInit } from "../.flowbite-react/init";
import App from "./App";
import { flowbiteApplyTheme, flowbiteTheme } from "./theme/flowbiteTheme";
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import "./index.css";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ThemeInit />
    <ThemeProvider theme={flowbiteTheme} applyTheme={flowbiteApplyTheme}>
      <HashRouter>
        <App />
      </HashRouter>
    </ThemeProvider>
  </React.StrictMode>,
);
