import React, { useEffect, useState } from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import RemoteWindow from "./RemoteWindow";
import FileTransfer from "./FileTransfer";
import "./styles/app.css";

function readView() { return new URLSearchParams(window.location.search).get("view"); }

function Root() {
  const [view, setView] = useState(readView);
  useEffect(() => {
    const refresh = () => setView(readView());
    window.addEventListener("popstate", refresh);
    return () => window.removeEventListener("popstate", refresh);
  }, []);
  if (view === "remote") return <RemoteWindow />;
  if (view === "files") return <FileTransfer />;
  return <App />;
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <Root />
  </React.StrictMode>,
);
