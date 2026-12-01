// @ts-check
import { networkRemove } from "../api.js";
import { confirmDialog, el, reconcile, setText, toast } from "../dom.js";
import { online, state, whileBusy } from "../store.js";

async function remove(n) {
  const answer = await confirmDialog({
    title: "Remover rede?",
    body: [el("p", { text: n.name })],
    ok: "Remover",
  });
  if (!answer) return;
  try {
    await whileBusy(n.id, () => networkRemove(n.id));
  } catch (error) {
    toast(`Remover ${n.name}: ${error}`);
  }
}

const createRow = (n) =>
  el("tr", {}, el("td", { text: n.name }), el("td", { class: "dim", text: n.driver + (n.internal ? ", interna" : "") }), el("td"),
    el("td", { class: "actions" },
      ...(n.builtin ? [] : [el("button", { type: "button", class: "danger", text: "Remover", "data-remove": n.id })])));

function updateRow(tr, n) {
  const [, , containers, actions] = tr.cells;
  setText(containers, n.containers.join(", ") || (n.builtin ? "padrão do Docker" : "sem uso"));
  if (actions.firstChild) actions.firstChild.disabled = !online() || state.busy.has(n.id);
}

export function networksView() {
  const body = el("tbody");
  const head = ["Nome", "Driver", "Containers", ""].map((text) => el("th", { text }));
  const node = el("section", {}, el("div", { class: "bar" }, el("h1", { text: "Redes" })),
    el("table", {}, el("thead", {}, el("tr", {}, ...head)), body));
  node.addEventListener("click", (e) => {
    const id = e.target.closest("button[data-remove]")?.dataset.remove;
    const network = id && state.networks.find((n) => n.id === id);
    if (network) remove(network);
  });
  const render = () => reconcile(body, state.networks, (n) => n.id, createRow, updateRow);
  return { node, render };
}
