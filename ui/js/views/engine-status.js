// @ts-check
import { engineReconnect, engineStart } from "../api.js";
import { el, setText, toast } from "../dom.js";
import { state } from "../store.js";

/** @param {HTMLElement} badge */
export function engineStatus(badge) {
  const text = el("p");
  const retry = el("button", { type: "button", text: "Reconectar" });
  retry.addEventListener("click", () => engineReconnect());
  const start = el("button", { type: "button", text: "Iniciar engine" });
  let starting = false;
  start.addEventListener("click", async () => {
    starting = true;
    render();
    await engineStart().catch((error) => toast(String(error)));
    starting = false;
    render();
  });
  const banner = el("div", { class: "banner", hidden: true }, text, start, retry);
  let timer = 0;

  function message() {
    const s = state.status;
    if (s.kind === "connecting") return "Conectando ao engine…";
    const left = Math.max(0, Math.ceil((state.retryAt - Date.now()) / 1000));
    return `Engine offline, tentando de novo em ${left} s. ${s.error}`;
  }

  function render() {
    const s = state.status;
    const isOnline = s.kind === "online";
    badge.className = s.kind;
    badge.title = isOnline ? s.host : "";
    setText(badge, isOnline ? (state.host === "local" ? `Engine ${s.version}` : `${state.host} · ${s.version}`) : s.kind === "offline" ? "Offline" : "Conectando…");
    banner.hidden = isOnline;
    banner.classList.toggle("offline", s.kind === "offline");
    retry.hidden = s.kind !== "offline";
    start.hidden = isOnline || state.host !== "local";
    start.disabled = starting;
    setText(start, starting ? "Iniciando…" : "Iniciar engine");
    if (!isOnline) setText(text, message());
    // O relógio só anda enquanto há uma contagem na tela.
    if (s.kind === "offline") timer ||= window.setInterval(() => setText(text, message()), 1000);
    else {
      clearInterval(timer);
      timer = 0;
    }
  }
  render();
  return { banner, render };
}
