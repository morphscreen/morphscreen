// Where pictures may load from. An answer's image URLs are the model's:
// loading one tells its host who is reading, and a URL can carry what the
// page holds out to anyone. So only the API's media origin (the photos it
// found, map tiles) and the app's own hosts load; any other image shows its
// description in a tile.

import { keepIds } from "./text";

export interface MediaOptions {
  /** The API's media origin, like "https://api.example.com": photos it found and map tiles load from there. */
  media?: string;
  /** The app's own image hosts ("cdn.example.com"), which load too. */
  imageHosts?: string[];
}

const hostOf = (u: string) => {
  try {
    return new URL(u).host;
  } catch {
    return u.replace(/^[a-z]+:\/\//i, "").replace(/\/.*$/, "");
  }
};

/** Whether `src` may load: a data: image, or https (http on this machine) from an allowed host. */
export function allowedImage(src: string, o: MediaOptions): boolean {
  if (/^data:image\//i.test(src)) return true;
  let u: URL;
  try {
    u = new URL(src);
  } catch {
    return false;
  }
  const local = u.hostname === "localhost" || u.hostname === "127.0.0.1" || u.hostname === "[::1]";
  if (u.protocol !== "https:" && !(u.protocol === "http:" && local)) return false;
  const hosts = [...(o.media ? [hostOf(o.media)] : []), ...(o.imageHosts ?? []).map(hostOf)];
  return hosts.includes(u.host);
}

/** The tile an image becomes when it can't or mustn't load. */
export function imageTile(alt: string): HTMLElement {
  const tile = document.createElement("span");
  tile.className = "img-missing";
  tile.setAttribute("role", "img");
  tile.setAttribute("aria-label", alt || "Image");
  tile.innerHTML = keepIds(alt || "Image");
  return tile;
}

/**
 * Before `root` joins the page: images from elsewhere become tiles (an
 * avatar's become its initials, as when one fails), and a video keeps its
 * player but loses a poster from elsewhere.
 */
export function guardImages(root: ParentNode, o: MediaOptions) {
  for (const img of Array.from(root.querySelectorAll("img"))) {
    const src = img.getAttribute("src") ?? "";
    if (allowedImage(src, o)) continue;
    img.removeAttribute("src");
    // Its credit goes with it.
    if (img.parentElement?.tagName === "FIGURE") img.parentElement.querySelector(".credit")?.remove();
    const pic = img.closest(".pic");
    const avatar = img.parentElement?.classList.contains("avatar") ? img.parentElement : null;
    if (avatar) {
      const name = avatar.querySelector("strong")?.textContent ?? "";
      const s = document.createElement("span");
      s.textContent = name.split(/\s+/).filter(Boolean).map((w) => w[0]).join("").slice(0, 2).toUpperCase();
      img.replaceWith(s);
    } else (pic ?? img).replaceWith(imageTile(img.alt));
  }
  for (const v of Array.from(root.querySelectorAll("video[poster]"))) {
    if (!allowedImage(v.getAttribute("poster") ?? "", o)) v.removeAttribute("poster");
  }
}
