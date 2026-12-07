import { useEffect, useState } from "react";
import { api } from "./api";
import { fr } from "./i18n/fr";
import { SetupScreen } from "./screens/SetupScreen";

type Phase = "loading" | "setup" | "ready";

export default function App() {
  const [phase, setPhase] = useState<Phase>("loading");

  useEffect(() => {
    api
      .setupStatus()
      .then((s) => setPhase(s.installed ? "ready" : "setup"))
      .catch(() => setPhase("setup"));
  }, []);

  return (
    <>
      <header className="app-bar">{fr.appName}</header>
      {phase === "setup" && <SetupScreen onInstalled={() => setPhase("ready")} />}
      {phase === "ready" && (
        <main className="screen">
          <h1>{fr.guide.title}</h1>
        </main>
      )}
    </>
  );
}
