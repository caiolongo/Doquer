// @ts-check
import { imageRemove, imagesPrune, subscribe } from "../api.js";
import { bytes, confirmDialog, date, el, reconcile, setText, shortId, toast } from "../dom.js";
import { iconButton, setLabel } from "../icons.js";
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
  return el("div", { class: "pulling" },
    el("div", { class: "row" }, el("b", { class: "clip", text: reference }), el("span", { class: "dim grow clip" }),
      el("button", { type: "button", class: "btn", text: "Cancelar", "data-cancel": reference })),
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
  el("div", { class: "thing images" },
    el("div", {}, el("b", { class: "clip" }), el("small", { text: shortId(i.id) })),
    el("span", { class: "dim" }), el("span", { class: "dim" }), el("span", { class: "clip" }),
    iconButton("remove", "Remover", { "data-remove": i.id }));

function updateRow(row, i) {
  const [name, size, created, used, button] = row.children;
  const tags = i.tags.join(", ") || "<sem tag>";
  setText(name.firstChild, tags);
  name.firstChild.title = tags;
  setText(size, bytes(i.size));
  setText(created, date(i.created));
  setText(used, i.containers ? `${i.containers} container(s)` : "sem uso");
  setLabel(button, `Remover ${label(i)}`);
  button.disabled = !online() || state.busy.has(i.id);
}

export function imagesView() {
  const input = el("input", { class: "field", placeholder: "nginx:alpine", "aria-label": "Imagem para baixar", spellcheck: false, required: true });
  const pullButton = el("button", { class: "btn primary", text: "Baixar" });
  const form = el("form", { class: "pull" }, input, pullButton);
  const pruneButton = el("button", { type: "button", class: "btn danger", text: "Limpar sem uso" });
  const pullList = el("div", { class: "pulls" });
  const body = el("div", { class: "list scroll" });
  const total = el("div", { class: "dim" });
  const empty = el("div", { class: "empty" }, el("h2", { text: "Nenhuma imagem" }), el("p", { text: "Baixe uma no campo acima." }));
  const node = el("section", { class: "panel full" },
    el("div", { class: "head top" }, el("div", { class: "grow" }, el("h1", { tabIndex: -1, text: "Imagens" }), total), pruneButton),
    form, pullList, body, empty);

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
    setText(total, `${state.images.length} ${state.images.length === 1 ? "imagem" : "imagens"}`);
    body.hidden = !state.images.length;
    empty.hidden = !!state.images.length;
    reconcile(pullList, [...pulls], ([reference]) => reference, pullNode, updatePull);
    reconcile(body, state.images, (i) => i.id, createRow, updateRow);
  }
  return { node, render };
}
