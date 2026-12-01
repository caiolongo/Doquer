// @ts-check
import { el } from "../dom.js";
import { svg } from "../icons.js";

/** @param {...[string, () => void]} steps */
export function crumbs(...steps) {
  return el("div", { class: "crumbs" }, ...steps.flatMap(([text, go], i) => {
    const button = el("button", { type: "button" }, ...(i ? [] : [svg("back")]), el("span", { class: "clip", text }));
    button.addEventListener("click", go);
    return i ? [el("span", { text: "/" }), button] : [button];
  }));
}
