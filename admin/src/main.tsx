// MorphScreen's admin (roadmap V2, V3): served by msapi on the tailnet only.
// #t=... is a sign-in link opened; #/accounts, #/accounts/ID, #/analytics and #/audit the views.

import { StrictMode, useCallback, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { Button, ThemeProvider, ToastProvider } from "hosanna-ui";
import { lens } from "../../ui/glass";
import "hosanna-ui/styles.css";
import "./admin.css";
import { api } from "./api";
import { Account, Accounts } from "./accounts";
import { Analytics } from "./analytics";
import { Audit } from "./audit";
import { SignIn, Verify } from "./signin";

function useHash() {
  const [hash, setHash] = useState(location.hash);
  useEffect(() => {
    const on = () => setHash(location.hash);
    addEventListener("hashchange", on);
    return () => removeEventListener("hashchange", on);
  }, []);
  return hash;
}

/** The views, in a glass capsule that floats over the page. */
function Nav({ hash }: { hash: string }) {
  const nav = useRef<HTMLElement>(null);
  useEffect(() => (nav.current ? lens(nav.current) : undefined), []);
  const at = hash === "#/analytics" ? "analytics" : hash === "#/audit" ? "audit" : "accounts";
  return (
    <nav ref={nav} className="msui-glass ms-nav" aria-label="Admin">
      {[
        ["accounts", "Accounts"],
        ["analytics", "Analytics"],
        ["audit", "Audit log"],
      ].map(([id, label]) => (
        <a key={id} href={`#/${id}`} aria-current={at === id ? "page" : undefined} className={at === id ? "msui-glass-pill" : undefined}>
          {label}
        </a>
      ))}
    </nav>
  );
}

function App() {
  const hash = useHash();
  const [me, setMe] = useState<string | null | undefined>(undefined);
  const check = useCallback(() => {
    api<{ email: string }>("GET", "me").then(
      (m) => setMe(m.email),
      () => setMe(null),
    );
  }, []);
  useEffect(check, [check]);
  const token = hash.startsWith("#t=") ? hash.slice(3) : null;
  if (token) return <Verify token={token} onDone={() => ((location.hash = "#/accounts"), check())} />;
  if (me === undefined) return null;
  if (me === null) return <SignIn />;
  const view = hash.match(/^#\/accounts\/(\d+)$/) ? <Account id={Number(hash.split("/")[2])} /> : hash === "#/audit" ? <Audit /> : hash === "#/analytics" ? <Analytics /> : <Accounts />;
  const signOut = () => api("POST", "logout").finally(() => setMe(null));
  return (
    <>
      <header className="ms-bar">
        <span className="ms-title">MorphScreen admin</span>
        <span className="ms-spacer" />
        <span className="msui-small ms-me">{me}</span>
        <Button variant="ghost" size="sm" onClick={signOut}>
          Sign out
        </Button>
      </header>
      <Nav hash={hash} />
      <main className="ms-main">{view}</main>
    </>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ThemeProvider defaultTheme="dark" storageKey={null}>
      <ToastProvider>
        <App />
      </ToastProvider>
    </ThemeProvider>
  </StrictMode>,
);
