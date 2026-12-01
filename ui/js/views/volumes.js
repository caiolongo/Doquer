// @ts-check
import { volumeRemove } from "../api.js";
import { confirmDialog, el, reconcile, setText, shortId, toast } from "../dom.js";
import { online, state, whileBusy } from "../store.js";

const CLEAN = "volumes-clean";
// Só anônimos: um volume com nome pode guardar dados que alguém ainda quer.
const unused = () => state.volumes.filter((v) => v.anonymous && !v.usedBy.length);
const label = (v) => (v.anonymous ? `anônimo ${shortId(v.name)}` : v.name);
const loss = () => el("p", { text: "Os dados serão apagados e não há como recuperar." });

async function remove(v) {
  const { host } = state;
  const answer = await confirmDialog({
    title: "Apagar volume?",
    body: [el("p", {}, el("b", { text: v.name })), loss()],
    ok: "Apagar",
  });
  if (!answer) return;
  try {
    await whileBusy(`v:${v.name}`, () => volumeRemove(host, v.name));
  } catch (error) {
    toast(`Apagar ${label(v)}: ${error}`);
  }
}

/** Apaga exatamente os volumes mostrados, um a um, em vez do prune do engine: o que surgir
 *  depois da confirmação não é atingido. */
async function clean() {
  const { host } = state;
  const list = unused();
  const answer = await confirmDialog({
    title: `Apagar ${list.length} volume(s) anônimo(s) sem uso?`,
    body: [el("ul", {}, ...list.map((v) => el("li", { text: v.name }))), loss()],
    ok: `Apagar ${list.length}`,
  });
  if (!answer) return;
  await whileBusy(CLEAN, async () => {
    for (const v of list) {
      try {
        await volumeRemove(host, v.name);
      } catch (error) {
        toast(`Apagar ${label(v)}: ${error}`);
      }
    }
  });
}

const createRow = (v) =>
  el("tr", {}, el("td", { title: v.name, text: label(v) }), el("td", { class: "dim", text: v.driver }), el("td"), el("td"),
    el("td", { class: "actions" }, el("button", { type: "button", class: "danger", text: "Apagar", "data-remove": v.name })));

function updateRow(tr, v) {
  const [, , project, used, actions] = tr.cells;
  setText(project, v.composeProject ?? "");
  setText(used, v.usedBy.join(", ") || "sem uso");
  const button = actions.firstChild;
  button.disabled = !online() || v.usedBy.length > 0 || state.busy.has(`v:${v.name}`) || state.busy.has(CLEAN);
  button.title = v.usedBy.length ? "Em uso: remova os containers antes" : "";
}

export function volumesView() {
  const cleanButton = el("button", { type: "button", class: "danger" });
  const body = el("tbody");
  const head = ["Nome", "Driver", "Projeto", "Usado por", ""].map((text) => el("th", { text }));
  const table = el("table", {}, el("thead", {}, el("tr", {}, ...head)), body);
  const empty = el("p", { class: "empty", text: "Nenhum volume." });
  const node = el("section", {},
    el("div", { class: "bar" }, el("h1", { text: "Volumes" }), el("span", { class: "grow" }), cleanButton), table, empty);
  cleanButton.addEventListener("click", clean);
  node.addEventListener("click", (e) => {
    const name = e.target.closest("button[data-remove]")?.dataset.remove;
    const volume = name && state.volumes.find((v) => v.name === name);
    if (volume) remove(volume);
  });
  function render() {
    const count = unused().length;
    cleanButton.disabled = !online() || !count || state.busy.has(CLEAN);
    setText(cleanButton, count ? `Apagar anônimos sem uso (${count})` : "Apagar anônimos sem uso");
    table.hidden = !state.volumes.length;
    empty.hidden = !!state.volumes.length;
    reconcile(body, state.volumes, (v) => v.name, createRow, updateRow);
  }
  return { node, render };
}
