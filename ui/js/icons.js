// @ts-check
import { el } from "./dom.js";

// Grade de 18; "*" na frente: forma cheia.
const SHAPES = {
  containers: ["M2.5 6 9 2.5 15.5 6v6.5L9 16l-6.5-3.5z", "M2.5 6 9 9.5 15.5 6", "M9 9.5V16"],
  images: ["M9 2.5 16 6 9 9.5 2 6z", "M2 9.2l7 3.5 7-3.5", "M2 12.4l7 3.5 7-3.5"],
  volumes: ["M3 4.5c0-3 12-3 12 0s-12 3-12 0z", "M3 4.5v9c0 3 12 3 12 0v-9", "M3 9c0 3 12 3 12 0"],
  networks: ["M6.5 2.5h5v4h-5z", "M2 11.5h5v4H2z", "M11 11.5h5v4h-5z", "M9 6.5V9M4.5 11.5V9h9v2.5"],
  settings: ["M2.5 5.5h7M13.5 5.5h2M2.5 12.5h2M8.5 12.5h7", "M9.5 5.5a2 2 0 1 0 4 0 2 2 0 1 0-4 0", "M4.5 12.5a2 2 0 1 0 4 0 2 2 0 1 0-4 0"],
  up: ["M9 15V3", "M4 8l5-5 5 5"],
  down: ["M9 3v12", "M4 10l5 5 5-5"],
  restart: ["M14.8 9.5A5.9 5.9 0 1 1 13 4.7L15 6.5", "M15 2.5v4h-4"],
  start: ["*M5 3.2c0-.8.8-1.2 1.4-.8l8.2 5.8c.6.4.6 1.2 0 1.6l-8.2 5.8c-.6.4-1.4 0-1.4-.8z"],
  stop: ["*M5.5 3.8h7a1.7 1.7 0 0 1 1.7 1.7v7a1.7 1.7 0 0 1-1.7 1.7h-7a1.7 1.7 0 0 1-1.7-1.7v-7a1.7 1.7 0 0 1 1.7-1.7z"],
  back: ["M15 9H3", "M8 4 3 9l5 5"],
  expand: ["M10.5 3H15v4.5M15 3l-5 5", "M7.5 15H3v-4.5M3 15l5-5"],
  shrink: ["M15 7.5h-4.5V3M10.5 7.5 15 3", "M3 10.5h4.5V15M7.5 10.5 3 15"],
  star: ["M9 2.3l2 4.4 4.8.5-3.6 3.2 1 4.7L9 12.7l-4.2 2.4 1-4.7L2.2 7.2 7 6.7z"],
  remove: ["M3 5h12M7 5V3h4v2", "M4.5 5l.7 10h7.6l.7-10", "M7.5 8v4.5M10.5 8v4.5"],
  minimize: ["M4 9h10"],
  maximize: ["M4.5 4.5h9v9h-9z"],
  close: ["M4.5 4.5l9 9M13.5 4.5l-9 9"],
};

const NS = "http://www.w3.org/2000/svg";

/** @param {keyof typeof SHAPES} name */
export function svg(name) {
  const node = document.createElementNS(NS, "svg");
  node.setAttribute("viewBox", "0 0 18 18");
  node.setAttribute("class", "i");
  node.setAttribute("aria-hidden", "true");
  for (const d of SHAPES[name]) {
    const path = document.createElementNS(NS, "path");
    path.setAttribute("d", d.replace("*", ""));
    if (d.startsWith("*")) path.setAttribute("class", "fill");
    node.append(path);
  }
  return node;
}

/** Botão só com ícone: o nome vai para quem usa leitor de tela e para a dica. */
export function iconButton(name, label, props = {}) {
  return el("button", { type: "button", class: `icon ${name}`, "aria-label": label, title: label, ...props }, svg(name));
}

export function setLabel(button, label) {
  if (button.title === label) return;
  button.title = label;
  button.setAttribute("aria-label", label);
}
