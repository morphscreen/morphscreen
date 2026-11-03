// The curtain (curtain.html, in index.html from the first frame) plays its
// intro while the app loads, and goes once both are done: never part way
// through the intro, never before the first screen is drawn, and never later
// than 12 s after the page began, whatever the app does. Then it fades and
// is removed.

const LATEST = 12_000;
let lifting = false;

function lift() {
  const el = document.getElementById("ms-curtain");
  if (!el || lifting) return;
  lifting = true;
  el.classList.add("msc-gone");
  setTimeout(() => el.remove(), 500);
}

/** The first screen is drawn: lift the curtain once its intro has played. */
export function liftCurtain() {
  const el = document.getElementById("ms-curtain");
  if (!el) return;
  // The intro's animations; the breathing after it loops for as long as the curtain stays.
  const intro = el.getAnimations({ subtree: true }).filter((a) => a.effect?.getTiming().iterations !== Infinity);
  void Promise.all(intro.map((a) => a.finished.catch(() => undefined))).then(lift);
}

setTimeout(lift, Math.max(0, LATEST - performance.now()));
