// The site's one script, and nothing on the page needs it to read:
// - where the visit came from (ref, utm_*, or the site that linked here),
//   carried onto the sign-up links so the dashboard records it (N3);
// - the visit, counted by our own API without cookies (N6);
// - the currency and billing period the prices show, kept from the last pick;
// - Microsoft Clarity, loaded only after a yes and once the page is idle (V5);
// - the first screen's video, started once the page has loaded on a screen
//   wider than tall (a phone shows only a strip of it, so it keeps the
//   still), never under reduced motion or Save-Data, paused out of view;
// - copy buttons (data-copy-text).

(() => {
  const APP = "https://app.morphscreen.com";
  const CLARITY = "z48i0099gs";
  const CHOICE = "ms-recording";
  const store = (kind) => {
    try {
      return window[kind];
    } catch {
      return null;
    }
  };
  const session = store("sessionStorage");
  const local = store("localStorage");
  const get = (s, k) => {
    try {
      return s ? s.getItem(k) : null;
    } catch {
      return null;
    }
  };
  const set = (s, k, v) => {
    try {
      if (s) v === null ? s.removeItem(k) : s.setItem(k, v);
    } catch {}
  };

  // Where the visit came from, kept for the visit as the dashboard keeps it.
  let from = null;
  try {
    from = JSON.parse(get(session, "ms-from") || "null");
  } catch {}
  if (!from || typeof from !== "object") {
    from = {};
    for (const [k, v] of new URLSearchParams(location.search)) if (k === "ref" || k.startsWith("utm_")) from[k] = v.slice(0, 200);
    if (!Object.keys(from).length && document.referrer) {
      try {
        const host = new URL(document.referrer).hostname;
        if (host && !/(^|\.)morphscreen\.com$/.test(host)) from.ref = host;
      } catch {}
    }
    set(session, "ms-from", JSON.stringify(from));
  }
  // The sign-up links carry where the visit came from, and the answer about
  // recording when there is one, so the sign-in page doesn't ask again.
  const carry = () => {
    const rec = get(local, "ms-recording");
    for (const a of document.querySelectorAll(`a[href^="${APP}"]`)) {
      const u = new URL(a.href);
      for (const [k, v] of Object.entries(from)) u.searchParams.set(k, v);
      if (rec === "yes" || rec === "no") u.searchParams.set("rec", rec);
      a.href = u.href;
    }
  };
  carry();

  // The visit: the page and its source; the server counts the visitor once a day.
  const visit = JSON.stringify({ path: location.pathname, source: from.utm_source || from.ref || "" });
  if (!(navigator.sendBeacon && navigator.sendBeacon("/v1/visit", new Blob([visit], { type: "application/json" })))) {
    fetch("/v1/visit", { method: "POST", body: visit, headers: { "content-type": "application/json" }, keepalive: true }).catch(() => {});
  }

  // Prices in dollars and by the month for everyone, until a switch is moved;
  // what was picked is kept on this device for the next page.
  for (const name of ["currency", "cycle"]) {
    let kept = null;
    try {
      kept = localStorage.getItem(`ms-${name}`);
    } catch {}
    const radio = kept && document.querySelector(`input[name="${name}"][value="${kept}"]`);
    if (radio) radio.checked = true;
    for (const r of document.querySelectorAll(`input[name="${name}"]`)) {
      r.addEventListener("change", () => {
        try {
          localStorage.setItem(`ms-${name}`, r.value);
        } catch {}
      });
    }
  }

  // Clarity, after a yes. Its consent API (v2) hears the choice before anything loads.
  const step = document.body.dataset.step || "";
  const clarity = (...a) => {
    window.clarity = window.clarity || function () {
      (window.clarity.q = window.clarity.q || []).push(arguments);
    };
    window.clarity(...a);
  };
  let loaded = false;
  const record = () => {
    if (loaded) return;
    loaded = true;
    clarity("consentv2", { ad_Storage: "denied", analytics_Storage: "granted" });
    clarity("set", "step", step);
    const s = document.createElement("script");
    s.async = true;
    s.src = `https://www.clarity.ms/tag/${CLARITY}`;
    document.head.append(s);
  };
  const idle = (f) => ("requestIdleCallback" in window ? requestIdleCallback(f, { timeout: 4000 }) : setTimeout(f, 2000));
  const banner = document.getElementById("consent");
  const ask = () => banner && (banner.hidden = false);
  const answer = (yes) => {
    set(local, CHOICE, yes ? "yes" : "no");
    carry();
    if (banner) banner.hidden = true;
    if (yes) idle(record);
    else if (loaded) {
      clarity("consentv2", { ad_Storage: "denied", analytics_Storage: "denied" });
      clarity("consent", false);
    }
  };
  const choice = get(local, CHOICE);
  if (choice === "yes") idle(record);
  else if (choice !== "no") ask();
  document.getElementById("consent-yes")?.addEventListener("click", () => answer(true));
  document.getElementById("consent-no")?.addEventListener("click", () => answer(false));
  document.getElementById("recording-choices")?.addEventListener("click", ask);

  // The video behind the first screen: its poster is the page's picture until then.
  const video = document.querySelector("video[data-src]");
  const still = matchMedia("(prefers-reduced-motion: reduce), (max-aspect-ratio: 11/10)").matches || navigator.connection?.saveData;
  if (video && !still) {
    const start = () => {
      video.src = video.dataset.src;
      video.play().catch(() => {});
      if ("IntersectionObserver" in window)
        new IntersectionObserver(([e]) => (e.isIntersecting ? video.play().catch(() => {}) : video.pause())).observe(video);
    };
    if (document.readyState === "complete") start();
    else addEventListener("load", start, { once: true });
  }

  for (const b of document.querySelectorAll("[data-copy-text]"))
    b.addEventListener("click", async () => {
      const was = b.textContent;
      try {
        await navigator.clipboard.writeText(b.dataset.copyText);
        b.textContent = "Copied";
      } catch {
        b.textContent = "Select it to copy";
      }
      setTimeout(() => (b.textContent = was), 1600);
    });
})();
