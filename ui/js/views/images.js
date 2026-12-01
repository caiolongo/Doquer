// @ts-check
import { imageRemove, imagesPrune, subscribe } from "../api.js";
import { bytes, confirmDialog, date, el, reconcile, setText, shortId, toast } from "../dom.js";
import { online, state, update, whileBusy } from "../store.js";

const PRUNE = "prune";

// Os pulls vivem fora da view: trocar de tela não interrompe um download.
/** @type {Map<string, {layers: Map<string, any>, status: string, cancel: () => void}>} */
const pulls = new Map();

function startPull(reference) {
  if (pulls.has(reference)) return toast(`${reference} já está sendo baixada.`);
  const { host } = state;
  const pull = { layers: new Map(), status: "Iniciando…", cancel: () => {} };
  pulls.set(reference, pull);
  const finish = () => {
    pulls.delete(reference);
    update();
  };
  const unsubscribe = subscribe("image_pull", "pullId", { host, reference }, {
    data(p) {
      // Só camadas com tamanho entram na barra; o resto é mensagem geral.
      if (p.layer && p.total) pull.layers.set(p.layer, p);
      else if (p.layer && /complete|exists/i.test(p.status)) {
        const layer = pull.layers.get(p.layer);
        if (layer) layer.current = layer.total;
      }
      pull.status = p.layer ? `${p.status} ${p.layer}` : p.status;
      update();
    },
    ended(error) {
      finish();
      if (error) toast(`Baixar ${reference}: ${error}`);
      else toast(`${reference} baixada.`, "info");
    },
  });
  pull.cancel = () => {
    unsubscribe();
    finish();
  };
  update();
}

const label = (i) => i.tags.join(", ") || `<sem tag> ${shortId(i.id)}`;
const dangling = () => state.images.filter((i) => !i.tags.length && !i.containers);

async function remove(image) {
  const { host } = state;
  const answer = await confirmDialog({
    title: "Remover imagem?",
    body: [
      el("p", { text: `${label(image)}, ${bytes(image.size)}` }),
      ...(image.containers ? [el("p", { text: `Em uso por ${image.containers} container(s).` })] : []),
    ],
    ok: "Remover",
    force: image.containers || image.tags.length > 1
      ? "Forçar: remove todas as tags, mesmo com container parado usando a imagem"
      : undefined,
  });
  if (!answer) return;
  try {
    await whileBusy(image.id, () => imageRemove(host, image.id, answer.force));
  } catch (error) {
    toast(`Remover ${label(image)}: ${error}`);
  }
}

async function prune() {
  const { host } = state;
  const list = dangling();
  const answer = await confirmDialog({
    title: "Remover imagens sem tag e sem uso?",
    body: [el("ul", {}, ...list.map((i) => el("li", { text: `${shortId(i.id)}, ${bytes(i.size)}` })))],
    ok: `Remover ${list.length}`,
  });
  if (!answer) return;
  try {
    const freed = await whileBusy(PRUNE, () => imagesPrune(host));
    toast(`${bytes(freed)} liberados.`, "info");
  } catch (error) {
    toast(`Limpar imagens: ${error}`);
  }
}

function pullNode([reference]) {
  return el("div", { class: "pull" },
    el("div", { class: "bar" }, el("b", { text: reference }), el("span", { class: "dim grow" }),
      el("button", { type: "button", text: "Cancelar", "data-cancel": reference })),
    el("progress", { max: 1 }));
}

function updatePull(node, [, pull]) {
  setText(node.querySelector(".dim"), pull.status);
  let current = 0;
  let total = 0;
  for (const l of pull.layers.values()) {
    current += Math.min(l.current ?? 0, l.total);
    total += l.total;
  }
  const bar = node.querySelector("progress");
  if (total) bar.value = current / total;
  else bar.removeAttribute("value"); // indeterminado
}

const createRow = (i) =>
  el("tr", {}, el("td"), el("td", { class: "dim", text: shortId(i.id) }), el("td"), el("td"), el("td", { class: "dim" }),
    el("td", { class: "actions" }, el("button", { type: "button", class: "danger", text: "Remover", "data-remove": i.id })));

function updateRow(tr, i) {
  const [tags, , size, created, used, actions] = tr.cells;
  setText(tags, i.tags.join(", ") || "<sem tag>");
  setText(size, bytes(i.size));
  setText(created, date(i.created));
  setText(used, i.containers ? `${i.containers} container(s)` : "sem uso");
  actions.firstChild.disabled = !online() || state.busy.has(i.id);
}

export function imagesView() {
  const input = el("input", { placeholder: "nginx:alpine", "aria-label": "Imagem para baixar", spellcheck: false, required: true });
  const pullButton = el("button", { text: "Baixar" });
  const form = el("form", { class: "bar" }, input, pullButton);
  const pruneButton = el("button", { type: "button", class: "danger", text: "Limpar sem uso" });
  const pullList = el("div", { class: "pulls" });
  const body = el("tbody");
  const head = ["Tags", "ID", "Tamanho", "Criada", "Uso", ""].map((text) => el("th", { text }));
  const table = el("table", {}, el("thead", {}, el("tr", {}, ...head)), body);
  const empty = el("p", { class: "empty", text: "Nenhuma imagem." });
  const node = el("section", {},
    el("div", { class: "bar" }, el("h1", { text: "Imagens" }), el("span", { class: "grow" }), form, pruneButton),
    pullList, table, empty);

  form.addEventListener("submit", (e) => {
    e.preventDefault();
    startPull(input.value.trim());
    input.value = "";
  });
  pruneButton.addEventListener("click", prune);
  node.addEventListener("click", (e) => {
    const { remove: id, cancel } = e.target.closest("button")?.dataset ?? {};
    const image = id && state.images.find((i) => i.id === id);
    if (image) remove(image);
    if (cancel) pulls.get(cancel)?.cancel();
  });

  function render() {
    input.disabled = pullButton.disabled = !online();
    const count = dangling().length;
    pruneButton.disabled = !online() || !count || state.busy.has(PRUNE);
    setText(pruneButton, count ? `Limpar sem uso (${count})` : "Limpar sem uso");
    table.hidden = !state.images.length;
    empty.hidden = !!state.images.length;
    reconcile(pullList, [...pulls], ([reference]) => reference, pullNode, updatePull);
    reconcile(body, state.images, (i) => i.id, createRow, updateRow);
  }
  return { node, render };
}
