import "@fontsource/schibsted-grotesk/400.css";
import "@fontsource/schibsted-grotesk/500.css";
import "@fontsource/schibsted-grotesk/600.css";
import "@fontsource/schibsted-grotesk/700.css";
import "@fontsource/young-serif/400.css";
import "./styles/tokens.css";
import "./styles/app.css";

import { getCurrentWindow } from "@tauri-apps/api/window";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { PhoneApp } from "./phone/PhoneApp";
import { TrayMenu } from "./screens/tray/TrayMenu";

// The phone and both desktop windows load this page.
const phone = /Android/.test(navigator.userAgent);
const Root = phone ? PhoneApp : getCurrentWindow().label === "tray" ? TrayMenu : App;

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary>
      <Root />
    </ErrorBoundary>
  </StrictMode>,
);
