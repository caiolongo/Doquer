// @ts-check
import { containerAction } from "../api.js";
import { confirmDialog, el, toast } from "../dom.js";
import { online, state, whileBusy } from "../store.js";

const LABELS = { start: "Iniciar", stop: "Parar", restart: "Reiniciar", remove: "Remover" };

export const isActive = (c) => ["running", "paused", "restarting"].includes(c.state);

export function actionButtons(id) {
  return Object.entries(LABELS).map(([action, text]) =>
    el("button", { type: "button", text, "data-action": action, "data-id": id, class: action === "remove" ? "danger" : "" }),
  );
}

export function updateButtons(root, c) {
  const off = !online() || state.busy.has(c.id);
  for (const b of root.querySelectorAll("button[data-action]")) {
    const a = b.dataset.action;
    b.hidden = (a === "start" && isActive(c)) || ((a === "stop" || a === "restart") && !isActive(c));
    b.disabled = off;
  }
}

/** Um único listener na raiz da view atende todos os botões. */
export function handleActions(root, onRemoved = () => {}) {
  root.addEventListener("click", async (event) => {
    const button = event.target.closest("button[data-action]");
    if (!button) return;
    const { action, id } = button.dataset;
    const c = state.containers.find((x) => x.id === id);
    if (!c) return;
    let force = false;
    if (action === "remove") {
      const active = isActive(c);
      const answer = await confirmDialog({
        title: "Remover container?",
        body: [
          el("p", { text: `${c.name} (${c.image})` }),
          el("p", { text: "O que foi gravado dentro do container se perde. Os volumes são mantidos." }),
        ],
        ok: "Remover",
        force: active ? "Forçar: o container está ativo e será encerrado sem aviso" : undefined,
      });
      if (!answer) return;
      force = answer.force;
    }
    try {
      await whileBusy(id, () => containerAction[action](id, force));
      if (action === "remove") onRemoved();
    } catch (error) {
      toast(`${LABELS[action]} ${c.name}: ${error}`);
    }
  });
}
