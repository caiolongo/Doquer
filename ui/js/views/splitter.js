// @ts-check
import { el } from "../dom.js";

const MIN_PANEL = 110;
const MIN_CONSOLE = 150;

/** Divide a altura entre o painel e o console, com o mouse ou as setas. @param {HTMLElement} panel */
export function splitter(panel) {
  const node = el("div", { class: "split", role: "separator", tabIndex: 0, "aria-orientation": "horizontal", "aria-label": "Altura do console", title: "Arraste para redimensionar. Clique duplo volta ao padrão." });
  const set = (height) => {
    const room = /** @type {HTMLElement} */ (node.parentElement).clientHeight - MIN_CONSOLE;
    panel.style.flex = `0 1 ${Math.max(MIN_PANEL, Math.min(room, height))}px`;
    // Se a janela encolher depois, o console não some.
    panel.style.maxHeight = `calc(100% - ${MIN_CONSOLE}px)`;
  };
  node.addEventListener("pointerdown", (e) => {
    const offset = e.clientY - panel.offsetHeight;
    node.setPointerCapture(e.pointerId);
    node.onpointermove = (m) => set(m.clientY - offset);
  });
  node.onpointerup = node.onpointercancel = () => (node.onpointermove = null);
  node.addEventListener("dblclick", () => (panel.style.flex = panel.style.maxHeight = ""));
  node.addEventListener("keydown", (e) => {
    const step = { ArrowUp: -24, ArrowDown: 24 }[e.key];
    if (!step) return;
    e.preventDefault();
    set(panel.offsetHeight + step);
  });
  return node;
}
