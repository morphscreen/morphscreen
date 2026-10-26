// MorphScreen's dashboard (roadmap H3) at app.morphscreen.com. /signin to
// get in, /verify#t=... a magic link opened, /welcome a new account from
// GitHub, / the dashboard itself.

import { StrictMode, useCallback, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Button, Container, ErrorState, Stack, Text, ThemeProvider, ToastProvider } from "hosanna-ui";
import "hosanna-ui/styles.css";
import "./dashboard.css";
import { api, ApiError, said, type Account } from "./api";
import { Home } from "./home";
import { SignIn, Verify, Welcome } from "./signin";

function go(path: string) {
  history.replaceState(null, "", path);
  dispatchEvent(new PopStateEvent("popstate"));
}

function usePath() {
  const [path, setPath] = useState(location.pathname);
  useEffect(() => {
    const on = () => setPath(location.pathname);
    addEventListener("popstate", on);
    return () => removeEventListener("popstate", on);
  }, []);
  return path;
}

function App() {
  const path = usePath();
  const [account, setAccount] = useState<Account | null | undefined>(undefined);
  const [error, setError] = useState("");
  const load = useCallback(() => {
    api<Account>("GET", "account").then(
      (a) => (setAccount(a), setError("")),
      (e) => (e instanceof ApiError && e.status === 401 ? setAccount(null) : setError(said(e))),
    );
  }, []);
  const token = path === "/verify" && location.hash.startsWith("#t=") ? location.hash.slice(3) : null;
  useEffect(() => {
    if (!token && path !== "/signin") load();
  }, [path, token, load]);
  const home = useCallback(() => (go("/"), load()), [load]);
  useEffect(() => {
    if (account === null && path !== "/signin" && !token) go("/signin");
  }, [account, path, token]);

  if (token) return <Verify token={token} onDone={home} />;
  if (path === "/signin") return <SignIn />;
  if (error) return <ErrorState title="The dashboard didn't load" description={error} onRetry={load} />;
  if (account === undefined) return null;
  if (account === null) return <SignIn />;
  if (path === "/welcome") return <Welcome onDone={home} />;
  const signOut = () => api("POST", "signout").finally(() => (setAccount(null), go("/signin")));
  return (
    <>
      <header className="ms-bar">
        <Container>
          <Stack direction="row" gap={4} align="center">
            <Text weight="semibold" className="ms-brand">
              MorphScreen
            </Text>
            <span className="ms-spacer" />
            <Text size="sm" tone="muted" className="ms-me">
              {account.email}
            </Text>
            <Button variant="ghost" size="sm" onClick={signOut}>
              Sign out
            </Button>
          </Stack>
        </Container>
      </header>
      <main className="ms-main">
        <Container>
          <Home account={account} reload={load} signOut={signOut} />
        </Container>
      </main>
    </>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ThemeProvider defaultTheme="system" storageKey="ms-dashboard-theme">
      <ToastProvider>
        <App />
      </ToastProvider>
    </ThemeProvider>
  </StrictMode>,
);
