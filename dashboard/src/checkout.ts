// Dodo Payments' checkout over the dashboard (roadmap G11): a plan paid in an
// overlay on this page, so the customer never leaves it. The SDK is bundled;
// the overlay is a frame from Dodo's checkout host. Paid, it doesn't navigate
// (manualRedirect): the dashboard asks /v1/billing/confirm, which looks the
// payment up with Dodo itself, so nothing rests on what the frame says.

import { DodoPayments, type CheckoutEvent } from "dodopayments-checkout";

/** How a checkout ended: paid, closed before paying, or failed. */
export type Outcome = "paid" | "closed" | "failed";

let mode: "test" | "live" | null = null;
let waiting: ((o: Outcome) => void) | null = null;
let paid = false;

function settle(o: Outcome) {
  const w = waiting;
  waiting = null;
  w?.(o);
}

/** A field the frame sent, wherever in its message it sits. */
function said(e: CheckoutEvent, key: string): string {
  const d = (e.data ?? {}) as Record<string, unknown>;
  const m = (d.message ?? {}) as Record<string, unknown>;
  const v = m[key] ?? d[key];
  return typeof v === "string" ? v : "";
}

function onEvent(e: CheckoutEvent) {
  switch (e.event_type) {
    case "checkout.status": {
      const s = said(e, "status");
      if (s === "succeeded" || s === "active") paid = true;
      if (s === "failed" || s === "cancelled") settle("failed");
      break;
    }
    // Checkout is done and would go to our return URL: paid, unless the URL says otherwise.
    case "checkout.redirect_requested": {
      const to = said(e, "redirect_to") || said(e, "url");
      const status = to ? new URL(to, location.origin).searchParams.get("status") : null;
      DodoPayments.Checkout.close();
      settle(status === "failed" || status === "cancelled" ? "failed" : "paid");
      break;
    }
    case "checkout.closed":
      settle(paid ? "paid" : "closed");
      break;
    case "checkout.error":
    case "checkout.link_expired":
      if (DodoPayments.Checkout.isOpen()) DodoPayments.Checkout.close();
      settle("failed");
      break;
  }
}

/** Opens Dodo's checkout at `url` over the page: how it ended. Throws if it can't open. */
export function checkout(url: string, test: boolean): Promise<Outcome> {
  const want = test ? "test" : "live";
  if (mode !== want) {
    DodoPayments.Initialize({ mode: want, displayType: "overlay", onEvent });
    mode = want;
  }
  paid = false;
  settle("closed");
  return new Promise((resolve, reject) => {
    waiting = resolve;
    try {
      DodoPayments.Checkout.open({ checkoutUrl: url, options: { manualRedirect: true, showTimer: false } });
    } catch (e) {
      waiting = null;
      reject(e);
    }
  });
}
