// MorphScreen's side: the web SDK, as an app uses it. Each piece goes to the
// answer as it arrives; the core reads only the new text.
import { createAnswer, loadCore } from "@morphscreen/web";
import { streams } from "./frame.js";

const el = document.getElementById("answer");
const core = await loadCore(el.dataset.core);
let answer = null;
let fed = 0;
streams("ours", (text, done) => {
  if (text === null) {
    answer?.destroy();
    el.textContent = "";
    answer = createAnswer(el, { core });
    fed = 0;
    return;
  }
  answer.push(text.slice(fed));
  fed = text.length;
  if (done) answer.end();
});
