// What every page shares: the addresses, number formats and the pricing
// block, which the home page and /pricing both show.

export const ORIGIN = "https://morphscreen.com";
export const APP = "https://app.morphscreen.com";
export const API = "https://api.morphscreen.com";
export const DEMO = "https://calendly.com/nandubhai222/30min";
export const STATUS = "https://status.morphscreen.com";
export const MAIL = "support@morphscreen.com";

export const esc = (s) => String(s).replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");

/** 25000 as "25,000". */
export const count = (n) => n.toLocaleString("en-US");
/** Rupees in Indian grouping: 383990 as "₹3,83,990"; 0.2 as "₹0.20". */
export const inr = (n) => `₹${Number.isInteger(n) ? n.toLocaleString("en-IN") : n.toFixed(2)}`;
/** Dollars: 4790 as "$4,790"; 0.002 as "$0.002". */
export const usd = (n) => `$${Number.isInteger(n) ? n.toLocaleString("en-US") : String(n)}`;

const NAMES = { free: "Free", build: "Build", scale: "Scale" };

/** A price in both currencies; the page shows the one the switch picks. */
const both = (rupees, dollars) => `<span class="cur-inr">${rupees}</span><span class="cur-usd">${dollars}</span>`;

/** The three plans, with the currency switch above them. */
export function pricing(plans, { heading = "h2", id = "pricing" } = {}) {
  const [free] = plans;
  const card = (p) => {
    const paid = p.usd_month > 0;
    const lines = paid
      ? [
          `${count(p.monthly)} calls a month, every one able to run on our model`,
          `Past that, ${both(inr(p.inr_extra), usd(p.extra))} a call, up to ${count(p.monthly)} more, billed with the month`,
          `${p.per_minute} requests a minute, ${p.streams} answers at once`,
          `${both(`${inr(p.inr_year)} a year`, `${usd(p.usd_year)} a year`)} if paid yearly, 20% off`,
        ]
      : [
          `${count(p.included)} calls on our model, so no model key is needed to try it`,
          `Up to ${count(p.monthly)} calls a month and ${count(p.daily)} a day on your own OpenRouter key`,
          `${p.per_minute} requests a minute, ${p.streams} answers at once`,
          `Stops at its limits until the day or month starts again`,
        ];
    return `<article class="plan${p.name === "build" ? " plan--lead" : ""}" aria-labelledby="plan-${p.name}">
  <h3 id="plan-${p.name}" class="plan__name">${NAMES[p.name]}</h3>
  <p class="plan__price"><span class="plan__figure">${both(inr(p.inr_month), usd(p.usd_month))}</span><span class="plan__per">${paid ? "a month" : "always"}</span></p>
  <ul class="plan__lines">${lines.map((l) => `<li>${l}</li>`).join("")}</ul>
  <a class="btn${paid ? "" : " btn--primary"}" href="${APP}/signin">${paid ? `Start on ${NAMES[p.name]}` : "Get a free key"}</a>
</article>`;
  };
  return `<section class="section pricing" id="${id}" aria-labelledby="${id}-title">
  <div class="section__head">
    <${heading} id="${id}-title" class="title">Pricing</${heading}>
    <fieldset class="currency">
      <legend class="sr-only">Show prices in</legend>
      <input type="radio" name="currency" id="cur-inr" value="inr" checked><label for="cur-inr">Rupees</label>
      <input type="radio" name="currency" id="cur-usd" value="usd"><label for="cur-usd">Dollars</label>
    </fieldset>
  </div>
  <div class="plans">${plans.map(card).join("\n")}</div>
  <p class="small fine">Every plan counts a call as one request to the chat or AG-UI endpoint, its checking and any repair included. Drawing an answer you already have again is free, up to ten times your plan's calls (${count(free.renders)} on the free plan). Payments go through Razorpay, and checkout charges in rupees for now; taxes are added at checkout where they apply. Cancel any time: the plan runs to the end of what you paid for (<a href="/refunds">cancellation and refunds</a>).</p>
</section>`;
}
