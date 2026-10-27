// Razorpay's checkout over the dashboard (roadmap G11): a subscription paid in
// a window on this page, so the customer never leaves it. Razorpay's script
// loads only when someone pays; its answer goes to /v1/billing/confirm, which
// checks it. A failed payment stays in Razorpay's window, which offers a retry.

export interface Answer {
  razorpay_payment_id: string;
  razorpay_subscription_id: string;
  razorpay_signature: string;
}

interface Options {
  key: string;
  subscription_id: string;
  name: string;
  description: string;
  prefill?: { email?: string };
  theme?: { color: string };
  handler: (a: Answer) => void;
  modal?: { ondismiss?: () => void };
}

declare global {
  interface Window {
    Razorpay?: new (o: Options) => { open(): void };
  }
}

const SCRIPT = "https://checkout.razorpay.com/v1/checkout.js";

let loading: Promise<void> | null = null;

function load(): Promise<void> {
  if (window.Razorpay) return Promise.resolve();
  loading ??= new Promise<void>((resolve, reject) => {
    const s = document.createElement("script");
    s.src = SCRIPT;
    s.onload = () => (window.Razorpay ? resolve() : reject(new Error("no checkout")));
    s.onerror = () => ((loading = null), s.remove(), reject(new Error("checkout didn't load")));
    document.head.append(s);
  });
  return loading;
}

/** Pays a subscription in Razorpay's window: its signed answer, or null when it was closed first. Throws if the window can't open. */
export async function checkout(o: { key: string; subscription: string; plan: string; email: string }): Promise<Answer | null> {
  await load();
  return new Promise((resolve) => {
    new window.Razorpay!({
      key: o.key,
      subscription_id: o.subscription,
      name: "MorphScreen",
      description: `The ${o.plan} plan`,
      prefill: { email: o.email },
      theme: { color: "#161619" },
      handler: resolve,
      modal: { ondismiss: () => resolve(null) },
    }).open();
  });
}
