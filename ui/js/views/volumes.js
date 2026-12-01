// @ts-check
import { volumeRemove } from "../api.js";
import { confirmDialog, el, reconcile, setText, shortId, toast } from "../dom.js";
import { iconButton, setLabel } from "../icons.js";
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
  el("div", { class: "thing" },
    el("div", {}, el("b", { class: "clip", title: v.name, text: label(v) }), el("small", { text: v.driver })),
    el("span", { class: "dim clip" }), el("span", { class: "clip" }), iconButton("remove", "Apagar", { "data-remove": v.name }));

function updateRow(row, v) {
  const [, project, used, button] = row.children;
  setText(project, v.composeProject ?? "Sem projeto");
  setText(used, v.usedBy.join(", ") || "sem uso");
  used.title = used.textContent;
  button.disabled = !online() || v.usedBy.length > 0 || state.busy.has(`v:${v.name}`) || state.busy.has(CLEAN);
  setLabel(button, v.usedBy.length ? `${label(v)} está em uso: remova os containers antes` : `Apagar ${label(v)}`);
}

export function volumesView() {
  const cleanButton = el("button", { type: "button", class: "btn danger" });
  const body = el("div", { class: "list scroll" });
  const total = el("div", { class: "dim" });
  const empty = el("div", { class: "empty" }, el("h2", { text: "Nenhum volume" }), el("p", { text: "Os volumes dos seus containers aparecem aqui." }));
  const node = el("section", { class: "panel full" },
    el("div", { class: "head top" }, el("div", { class: "grow" }, el("h1", { tabIndex: -1, text: "Volumes" }), total), cleanButton), body, empty);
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
    setText(total, `${state.volumes.length} ${state.volumes.length === 1 ? "volume" : "volumes"}`);
    body.hidden = !state.volumes.length;
    empty.hidden = !!state.volumes.length;
    reconcile(body, state.volumes, (v) => v.name, createRow, updateRow);
  }
  return { node, render };
}
