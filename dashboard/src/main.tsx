// MorphScreen's dashboard (roadmap H3) at app.morphscreen.com. /signin to
// get in, /verify#t=... a magic link opened, /welcome a new account from
// GitHub, / the dashboard itself.

import { StrictMode, useCallback, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Alert, Button, ErrorState, ThemeProvider, ToastProvider } from "hosanna-ui";
import "hosanna-ui/styles.css";
import "./dashboard.css";
import { api, ApiError, said, type Account } from "./api";
import { liftCurtain } from "./curtain";
import { Home } from "./home";
import { recording } from "./recording";
import { SignIn, Verify, Welcome } from "./signin";

function go(path: string) {
  history.replaceState(null, "", path);
  dispatchEvent(new PopStateEvent("popstate"));
}

function usePath() {
  const [path, setPath] = useState(location.pathname);
  useEffect(() => {
    // Clarity records the sign-in page only: leaving it once Clarity loaded
    // starts the page again without it, so the dashboard is never recorded.
    const on = () => (recording() && location.pathname !== "/signin" ? location.reload() : setPath(location.pathname));
    addEventListener("popstate", on);
    return () => removeEventListener("popstate", on);
  }, []);
  return path;
}

/** Whether the browser thinks it's online. */
function useOnline() {
  const [online, setOnline] = useState(navigator.onLine);
  useEffect(() => {
    const on = () => setOnline(navigator.onLine);
    addEventListener("online", on);
    addEventListener("offline", on);
    return () => (removeEventListener("online", on), removeEventListener("offline", on));
  }, []);
  return online;
}

function App() {
  const path = usePath();
  const online = useOnline();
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
  // The first screen is whichever of these draws first; until then the curtain stays.
  const drawn = !!token || path === "/signin" || !!error || account !== undefined;
  useEffect(() => {
    if (drawn) liftCurtain();
  }, [drawn]);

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
        <span className="ms-brand">MorphScreen</span>
        <span className="ms-spacer" />
        <a className="ms-bar__docs" href="https://morphscreen.com/docs" target="_blank" rel="noopener">
          Docs
        </a>
        <span className="msui-small ms-me">{account.email}</span>
        <Button variant="ghost" size="sm" onClick={signOut}>
          Sign out
        </Button>
      </header>
      <main className="ms-main">
        {!online && (
          <Alert tone="warning" title="You're offline" className="ms-offline">
            What's on screen stays as it was. Changes wait until you're back.
          </Alert>
        )}
        <Home account={account} reload={load} signOut={signOut} />
      </main>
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
