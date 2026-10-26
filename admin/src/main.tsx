// MorphScreen's admin (roadmap V2, V3): served by msapi on the tailnet only.
// #t=... is a sign-in link opened; #/accounts, #/accounts/ID, #/analytics and #/audit the views.

import { StrictMode, useCallback, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Button, Container, Stack, Text, ThemeProvider, ToastProvider } from "hosanna-ui";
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
        <Container>
          <Stack direction="row" gap={5} align="center" wrap>
            <Text weight="semibold" className="ms-title">
              MorphScreen admin
            </Text>
            <nav>
              <Stack direction="row" gap={4}>
                <a href="#/accounts" aria-current={!hash.startsWith("#/audit") && hash !== "#/analytics" ? "page" : undefined}>
                  Accounts
                </a>
                <a href="#/analytics" aria-current={hash === "#/analytics" ? "page" : undefined}>
                  Analytics
                </a>
                <a href="#/audit" aria-current={hash === "#/audit" ? "page" : undefined}>
                  Audit log
                </a>
              </Stack>
            </nav>
            <span className="ms-spacer" />
            <Text size="sm" tone="muted" className="ms-me">
              {me}
            </Text>
            <Button variant="ghost" size="sm" onClick={signOut}>
              Sign out
            </Button>
          </Stack>
        </Container>
      </header>
      <main className="ms-main">
        <Container>{view}</Container>
      </main>
    </>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ThemeProvider defaultTheme="system" storageKey="ms-admin-theme">
      <ToastProvider>
        <App />
      </ToastProvider>
    </ThemeProvider>
  </StrictMode>,
);
