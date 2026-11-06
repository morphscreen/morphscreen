// Getting in: GitHub, or a magic link by mail (both make the account the
// first time), opening that link, and the first key, shown once.

import { useEffect, useState } from "react";
import { Alert, Button, Checkbox, Field, Input, Separator, Stack, Text } from "hosanna-ui";
import { api, ApiError, said, type NewKey } from "./api";
import { CONSENT, device, from, useTurnstile } from "./human";
import { useRecording } from "./recording";

/** Why GitHub sent the browser back here (github.rs), in words. */
const BACK: Record<string, string> = {
  github_cancelled: "You cancelled at GitHub, so nothing was made.",
  github_failed: "Signing in with GitHub didn't finish. Try again from this page.",
  github_expired: "That sign-in took more than 10 minutes, or was already used. Try again.",
  github_email_unverified: "Your GitHub account has no verified primary address. Verify one at GitHub, or sign in with an email link below.",
  github_other_account: "The account at that address is linked to another GitHub account. Sign in with that one, or with an email link.",
  email_not_allowed: "Throwaway addresses can't have an account. Use an address you keep.",
  too_many_sign_ups: "Too many sign-ins from this network today. Try again tomorrow, or write to support@morphscreen.com.",
  github_closed: "Signing in with GitHub isn't available just now. Use an email link instead.",
  account_suspended: "This account is suspended. Write to support@morphscreen.com to talk about it.",
  accounts_unavailable: "Accounts can't be reached just now. Try again in a minute.",
};

/** Whether sign-in links can be mailed now (GET /v1/signup/status). */
type MailState = { email: "open" | "paused" | "closed"; until?: string };

/** When paused links come back, in the reader's own time: "tomorrow at 5:30 am". */
function back(until: string): string {
  const at = new Date(until);
  const time = at.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  const day = new Date(at);
  day.setHours(0, 0, 0, 0);
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const days = Math.round((day.getTime() - today.getTime()) / 86_400_000);
  if (days <= 0) return `today at ${time}`;
  if (days === 1) return `tomorrow at ${time}`;
  return `on ${at.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" })} at ${time}`;
}

export function Shell({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <main className="ms-narrow">
      <span className="ms-brand">MorphScreen</span>
      <div className="msui-panel ms-narrow__panel">
        <Stack gap={5}>
          <h1 className="msui-title3">{title}</h1>
          {children}
        </Stack>
      </div>
    </main>
  );
}

/** Asking before Clarity records this page (V5), as morphscreen.com asks. */
function Recording() {
  const { ask, answer } = useRecording();
  if (!ask) return null;
  return (
    <div className="ms-consent" role="region" aria-label="Recording this visit">
      <Text size="sm">
        Can Microsoft Clarity record how you use this page? It sees clicks and scrolling, never what you type, and sets cookies. The dashboard is never recorded. <a href="https://morphscreen.com/privacy">Privacy notice</a>
      </Text>
      <div className="ms-consent__actions">
        <Button variant="secondary" size="sm" onClick={() => answer(false)}>
          No
        </Button>
        <Button size="sm" onClick={() => answer(true)}>
          Yes, record
        </Button>
      </div>
    </div>
  );
}

export function SignIn() {
  const turnstile = useTurnstile();
  const [agreed, setAgreed] = useState(false);
  const [email, setEmail] = useState("");
  const [busy, setBusy] = useState<"" | "github" | "mail">("");
  const [error, setError] = useState(() => BACK[new URLSearchParams(location.search).get("error") ?? ""] ?? "");
  const [sent, setSent] = useState("");
  const [mailState, setMailState] = useState<MailState>({ email: "open" });
  const lookUp = () =>
    api<MailState>("GET", "signup/status").then(setMailState, () => {
      // Not knowing isn't a reason to hide the form: the request says so if it must.
    });
  useEffect(() => {
    from();
    device();
    lookUp();
  }, []);
  // The buttons stay pressable: a press before the box is ticked or the
  // check has passed says which is missing, where a greyed-out button
  // said nothing (2026-11-06: 10 sign-in pages opened, 1 link asked for).
  const [missing, setMissing] = useState<"" | "agree" | "check">("");
  const ready = () => {
    const gap = !agreed ? "agree" : turnstile.token === "" ? "check" : "";
    setMissing(gap);
    return gap === "" && busy === "";
  };
  const body = async () => ({ consent: CONSENT, turnstile: turnstile.token, device: await device(), from: from() });

  const github = async () => {
    if (!ready()) return;
    setBusy("github");
    setError("");
    try {
      const { url } = await api<{ url: string }>("POST", "signin/github", await body());
      location.assign(url);
    } catch (e) {
      setError(said(e));
      turnstile.reset();
      setBusy("");
    }
  };
  const mail = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!ready()) return;
    setBusy("mail");
    setError("");
    try {
      await api("POST", "signup", { email, ...(await body()) });
      setSent(email);
    } catch (err) {
      if (err instanceof ApiError && err.reason === "email_paused") lookUp();
      else setError(said(err));
      turnstile.reset();
    } finally {
      setBusy("");
    }
  };

  return (
    <>
      <SignInPanel {...{ turnstile, agreed, setAgreed, email, setEmail, busy, error, sent, setSent, missing, github, mail, mailState }} />
      <Recording />
    </>
  );
}

function SignInPanel({ turnstile, agreed, setAgreed, email, setEmail, busy, error, sent, setSent, missing, github, mail, mailState }: {
  turnstile: ReturnType<typeof useTurnstile>;
  agreed: boolean;
  setAgreed: (v: boolean) => void;
  email: string;
  setEmail: (v: string) => void;
  busy: "" | "github" | "mail";
  error: string;
  sent: string;
  setSent: (v: string) => void;
  missing: "" | "agree" | "check";
  github: () => void;
  mail: (e: React.FormEvent) => void;
  mailState: MailState;
}) {
  if (sent) {
    return (
      <Shell title="Check your mail">
        <Text tone="muted" data-clarity-mask="true">
          A link is on its way to {sent}. It works once, for 15 minutes. Open it in this browser or any other.
        </Text>
        <Button variant="secondary" onClick={() => (setSent(""), turnstile.reset())}>
          Use another address
        </Button>
      </Shell>
    );
  }
  return (
    <Shell title="Sign in to MorphScreen">
      <Text tone="muted">New here? The same steps make your account, with 3,000 free calls a month.</Text>
      {error && <Alert tone="danger">{error}</Alert>}
      <Checkbox
        checked={agreed}
        invalid={missing === "agree" && !agreed}
        onChange={(e) => setAgreed(e.currentTarget.checked)}
        label={
          <>
            I agree to the <a href="https://morphscreen.com/terms">terms</a> and the <a href="https://morphscreen.com/privacy">privacy notice</a>
          </>
        }
        description={
          missing === "agree" && !agreed
            ? "Tick this to go on. The page checks your device and that you're a person, to stop fraud."
            : "The page checks your device and that you're a person, to stop fraud."
        }
      />
      <div ref={turnstile.ref} className="ms-turnstile" />
      {missing === "check" && turnstile.token === "" && !turnstile.failed && <Alert tone="neutral">One moment: the check that you're a person is still running above.</Alert>}
      {turnstile.failed && <Alert tone="warning">The check that you're a person didn't load. Reload the page, or turn off a blocker for challenges.cloudflare.com.</Alert>}
      <Button onClick={github} disabled={busy !== ""} loading={busy === "github"} fullWidth>
        Continue with GitHub
      </Button>
      <Separator label="or" />
      {mailState.email === "open" ? (
        <form onSubmit={mail} data-clarity-mask="true">
          <Stack gap={4}>
            <Field label="Your email">
              <Input type="email" autoComplete="email" required value={email} onChange={(e) => setEmail(e.target.value)} />
            </Field>
            <Button type="submit" variant="secondary" disabled={busy !== ""} loading={busy === "mail"} fullWidth>
              Email me a link
            </Button>
          </Stack>
        </form>
      ) : (
        <Alert tone="neutral" title="Email sign-in is currently unavailable">
          {mailState.until ? `It will be back ${back(mailState.until)}. ` : ""}Until then, you can continue with GitHub, or write to support@morphscreen.com.
        </Alert>
      )}
    </Shell>
  );
}

/** A key, shown this once, with a way to copy it. */
export function KeyOnce({ k }: { k: NewKey }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(k.key);
      setCopied(true);
    } catch {
      const r = document.createRange();
      r.selectNodeContents(document.getElementById(`key-${k.prefix}`)!);
      getSelection()?.removeAllRanges();
      getSelection()?.addRange(r);
    }
  };
  return (
    <Stack gap={3}>
      <pre className="ms-key" id={`key-${k.prefix}`}>
        {k.key}
      </pre>
      <Stack direction="row" gap={3} align="center" wrap>
        <Button variant="secondary" size="sm" onClick={copy}>
          {copied ? "Copied" : "Copy the key"}
        </Button>
        <Text size="sm" tone="muted">
          This is the only time it's shown: we keep only its hash. Put it in your server's environment as MORPHSCREEN_KEY.
        </Text>
      </Stack>
    </Stack>
  );
}

/** A magic link opened (/verify#t=...): signed in, and the first key for a new account. */
export function Verify({ token, onDone }: { token: string; onDone: () => void }) {
  const [state, setState] = useState<{ new: boolean; key?: string; project?: string } | null>(null);
  const [failed, setFailed] = useState("");
  useEffect(() => {
    // The token leaves the address bar at once: it works only once anyway.
    history.replaceState(null, "", "/verify");
    api<{ new: boolean; key?: string; project?: string }>("POST", "signup/verify", { token }).then(
      (v) => (v.new ? setState(v) : onDone()),
      (e) => setFailed(said(e)),
    );
  }, [token, onDone]);
  if (failed) {
    return (
      <Shell title="That link didn't work">
        <Text tone="muted">{failed}</Text>
        <Button variant="secondary" onClick={() => location.assign("/signin")}>
          Ask for a new one
        </Button>
      </Shell>
    );
  }
  if (!state?.key) return <Shell title="Signing in">{null}</Shell>;
  return (
    <Shell title="Your account is ready">
      <Text>Here's your API key, for the project called {state.project}.</Text>
      <KeyOnce k={{ key: state.key, prefix: state.key.slice(0, 12), project: state.project ?? "app" }} />
      <Button onClick={onDone}>Go to the dashboard</Button>
    </Shell>
  );
}

/** A new account from GitHub (/welcome): its first key, made here and shown once. */
export function Welcome({ onDone }: { onDone: () => void }) {
  const [key, setKey] = useState<NewKey | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const make = async () => {
    setBusy(true);
    try {
      setKey(await api<NewKey>("POST", "account/keys", { project: "app" }));
    } catch (e) {
      setError(said(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Shell title="Your account is ready">
      {error && <Alert tone="danger">{error}</Alert>}
      {key ? (
        <>
          <KeyOnce k={key} />
          <Button onClick={onDone}>Go to the dashboard</Button>
        </>
      ) : (
        <>
          <Text tone="muted">Make your first API key. It's shown once, so have somewhere to put it.</Text>
          <Button onClick={make} loading={busy}>
            Make my first key
          </Button>
          <Button variant="ghost" onClick={onDone}>
            Later
          </Button>
        </>
      )}
    </Shell>
  );
}
