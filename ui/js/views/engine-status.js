// @ts-check
import { engineReconnect, engineSetup, engineStart } from "../api.js";
import { confirmDialog, el, setText, toast } from "../dom.js";
import { state } from "../store.js";

/** @param {HTMLElement} badge */
export function engineStatus(badge) {
  const label = /** @type {HTMLElement} */ (badge.querySelector("small"));
  const text = el("p");
  const retry = el("button", { type: "button", class: "btn", text: "Reconectar" });
  retry.addEventListener("click", () => engineReconnect());
  const start = el("button", { type: "button", class: "btn primary", text: "Iniciar engine" });
  let starting = false;
  start.addEventListener("click", async () => {
    starting = true;
    render();
    await engineStart().catch((error) => toast(String(error)));
    starting = false;
    render();
  });
  const setup = el("button", { type: "button", class: "btn primary", text: "Configurar engine" });
  setup.addEventListener("click", async () => {
    const answer = await confirmDialog({
      title: "Configurar o engine?",
      body: [
        el("p", { text: "Uma janela vai abrir e, como administrador da distro Ubuntu do WSL:" }),
        el("ul", {},
          el("li", { text: "instalar o Docker Engine do repositório oficial, se não houver;" }),
          el("li", { text: "configurá-lo para aceitar só conexões com o certificado do Doquer;" }),
          el("li", { text: "pôr o seu usuário da distro no grupo docker, que equivale a root nela;" }),
          el("li", { text: "reiniciar o engine, parando containers que estejam rodando." })),
      ],
      ok: "Configurar",
    });
    if (!answer) return;
    starting = true;
    render();
    await engineSetup().catch((error) => toast(String(error)));
    starting = false;
    render();
  });
  const banner = el("div", { class: "alert", hidden: true }, el("h2", { text: "Configure o engine" }), text, retry, setup, start);
  let timer = 0;
  let needsSetup = false; // continua valendo entre as tentativas

  function message() {
    const s = state.status;
    if (starting) return "Aguardando…";
    if (s.needsSetup) return "O Docker ainda não foi configurado para o Doquer nesta máquina.";
    if (s.kind === "connecting") return "Conectando ao engine…";
    const left = Math.max(0, Math.ceil((state.retryAt - Date.now()) / 1000));
    return `Engine offline, tentando de novo em ${left} s. ${s.error}`;
  }

  function render() {
    const s = state.status;
    const isOnline = s.kind === "online";
    badge.className = s.kind;
    badge.title = isOnline ? s.host : "";
    setText(label, isOnline ? (state.host === "local" ? `Engine ${s.version}` : `${state.host} · ${s.version}`) : s.kind === "offline" ? "Offline" : "Conectando…");
    banner.hidden = isOnline;
    retry.hidden = s.kind !== "offline";
    if (s.kind === "offline") needsSetup = !!s.needsSetup;
    else if (isOnline) needsSetup = false;
    setup.hidden = !needsSetup || isOnline || state.host !== "local";
    setup.disabled = starting;
    start.hidden = isOnline || needsSetup || state.host !== "local";
    start.disabled = starting;
    setText(start, starting ? "Iniciando…" : "Iniciar engine");
    if (!isOnline) setText(text, (text.title = message()));
    // O relógio só anda enquanto há uma contagem na tela.
    if (s.kind === "offline") timer ||= window.setInterval(() => setText(text, message()), 1000);
    else {
      clearInterval(timer);
      timer = 0;
    }
  }
  render();
  return { banner, render, needsSetup: () => needsSetup && state.status.kind !== "online" && state.host === "local" };
}
