// Signing in: an address, the link mailed to it, then the authenticator's
// code. The first time, a QR code to set the authenticator up with.

import { useEffect, useState } from "react";
import { Button, Card, CardBody, Field, Heading, Input, Stack, Text } from "hosanna-ui";
import { api, ApiError } from "./api";

/** The QR code's rows of 1 (dark) and 0, drawn with a quiet zone of four. */
function Qr({ rows }: { rows: string[] }) {
  const n = rows.length + 8;
  const d = rows.flatMap((r, y) => [...r].map((c, x) => (c === "1" ? `M${x + 4} ${y + 4}h1v1h-1z` : ""))).join("");
  return (
    <svg viewBox={`0 0 ${n} ${n}`} width={220} height={220} role="img" aria-label="QR code for the authenticator" shapeRendering="crispEdges">
      <rect width={n} height={n} fill="#fff" />
      <path d={d} fill="#000" />
    </svg>
  );
}

type SetUp = { email: string; second_factor: "set_up" | "code"; secret?: string; uri?: string; qr?: string[] };

function Shell({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="ms-signin">
      <Card>
        <CardBody>
          <Stack gap={5}>
            <Heading level={1} size="lg">
              {title}
            </Heading>
            {children}
          </Stack>
        </CardBody>
      </Card>
    </div>
  );
}

/** The address: a link goes to it when it's an admin's. */
export function SignIn() {
  const [email, setEmail] = useState("");
  const [sent, setSent] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const send = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError("");
    try {
      await api("POST", "login", { email });
      setSent(true);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : "The server can't be reached.");
    } finally {
      setBusy(false);
    }
  };
  if (sent) {
    return (
      <Shell title="Check your mail">
        <Text tone="muted">If {email} is an admin's address, a sign-in link is on its way. It works once, for 15 minutes.</Text>
      </Shell>
    );
  }
  return (
    <Shell title="MorphScreen admin">
      <form onSubmit={send}>
        <Stack gap={4}>
          <Field label="Your address" error={error || undefined}>
            <Input type="email" autoComplete="email" required value={email} onChange={(e) => setEmail(e.target.value)} />
          </Field>
          <Button type="submit" loading={busy}>
            Send the sign-in link
          </Button>
        </Stack>
      </form>
    </Shell>
  );
}

/** The link opened (#t=...): then the code, or setting the authenticator up. */
export function Verify({ token, onDone }: { token: string; onDone: () => void }) {
  const [state, setState] = useState<SetUp | null>(null);
  const [failed, setFailed] = useState("");
  const [code, setCode] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    // The token leaves the address bar at once: it works only once anyway.
    history.replaceState(null, "", location.pathname);
    api<SetUp>("POST", "verify", { token }).then(setState, (err) => setFailed(err instanceof ApiError ? err.message : "The server can't be reached."));
  }, [token]);
  const check = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError("");
    try {
      await api("POST", "totp", { code });
      onDone();
    } catch (err) {
      setError(err instanceof ApiError ? err.message : "The server can't be reached.");
    } finally {
      setBusy(false);
    }
  };
  if (failed) {
    return (
      <Shell title="That link didn't work">
        <Text tone="muted">{failed}</Text>
        <Button variant="secondary" onClick={() => location.assign("/")}>
          Ask for a new one
        </Button>
      </Shell>
    );
  }
  if (!state) return <Shell title="Signing in">{null}</Shell>;
  return (
    <Shell title={state.second_factor === "set_up" ? "Set up your authenticator" : "Your code"}>
      {state.second_factor === "set_up" && state.qr && (
        <Stack gap={3}>
          <Text tone="muted">Scan this with your authenticator app, then type the six digits it shows. It's asked for at every sign-in.</Text>
          <Qr rows={state.qr} />
          <Text size="sm" tone="muted">
            Or type this key in: <code>{state.secret}</code>
          </Text>
        </Stack>
      )}
      <form onSubmit={check}>
        <Stack gap={4}>
          <Field label="Six-digit code" error={error || undefined}>
            <Input inputMode="numeric" autoComplete="one-time-code" maxLength={7} required value={code} onChange={(e) => setCode(e.target.value)} />
          </Field>
          <Button type="submit" loading={busy}>
            Sign in
          </Button>
        </Stack>
      </form>
    </Shell>
  );
}
