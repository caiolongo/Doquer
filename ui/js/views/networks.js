// @ts-check
import { networkRemove } from "../api.js";
import { confirmDialog, el, reconcile, setText, toast } from "../dom.js";
import { iconButton } from "../icons.js";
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
  el("div", { class: "thing" },
    el("div", {}, el("b", { class: "clip", title: n.name, text: n.name }), el("small", { text: n.driver + (n.internal ? ", interna" : "") })),
    el("span", { class: "dim clip", text: n.builtin ? "padrão do Docker" : "" }), el("span", { class: "clip" }),
    n.builtin ? el("span") : iconButton("remove", `Remover ${n.name}`, { "data-remove": n.id }));

function updateRow(row, n) {
  const [, , containers, button] = row.children;
  setText(containers, n.containers.join(", ") || (n.builtin ? "" : "sem uso"));
  containers.title = containers.textContent;
  if (!n.builtin) button.disabled = !online() || state.busy.has(n.id);
}

export function networksView() {
  const body = el("div", { class: "list scroll" });
  const total = el("div", { class: "dim" });
  const node = el("section", { class: "panel full" },
    el("div", { class: "head top" }, el("div", { class: "grow" }, el("h1", { tabIndex: -1, text: "Redes" }), total)), body);
  node.addEventListener("click", (e) => {
    const id = e.target.closest("button[data-remove]")?.dataset.remove;
    const network = id && state.networks.find((n) => n.id === id);
    if (network) remove(network);
  });
  function render() {
    setText(total, `${state.networks.length} ${state.networks.length === 1 ? "rede" : "redes"}`);
    reconcile(body, state.networks, (n) => n.id, createRow, updateRow);
  }
  return { node, render };
}
