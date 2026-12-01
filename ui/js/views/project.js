// @ts-check
import { el, reconcile, setText, toast } from "../dom.js";
import { online, state } from "../store.js";
import { handleProjects, projectButtons, stoppedButtons, updateProjectButtons } from "./compose-actions.js";
import { actionButtons, handleActions, setStatus, stateClass, updateButtons, updatePorts } from "./container-actions.js";
import { createConsole } from "./console.js";
import { containersOf, running, title } from "./containers.js";
import { crumbs } from "./crumbs.js";
import { splitter } from "./splitter.js";

function createItem(c) {
  return el("div", { class: "item" }, el("i"),
    el("div", { class: "who" }, el("button", { type: "button", class: "name clip", "data-open": c.id }), el("small", { class: "clip" })),
    el("div", { class: "state" }, el("span")),
    el("div", { class: "ports" }),
    el("div", { class: "acts" }, ...actionButtons(c.id)));
}

function updateItem(node, c) {
  const [mark, who, status, ports, acts] = node.children;
  mark.className = stateClass(c);
  setText(who.children[0], c.name);
  who.children[0].title = c.name;
  setText(who.children[1], c.image);
  setStatus(status.firstChild, c);
  updatePorts(ports, c);
  updateButtons(acts, c);
}

/** @param {string} name nome do projeto; "" são os containers avulsos */
export function projectView(show, name) {
  const count = el("span");
  const total = el("small");
  const counter = el("div", { class: "count" }, count, total);
  const items = el("div", { class: "items scroll" });
  const stopped = el("div", { class: "empty" }, el("h2", { text: "Projeto parado" }),
    el("p", { text: "Suba o projeto para criar os containers de novo." }), el("div", { class: "row center" }, ...stoppedButtons(name)));
  const acts = el("div", { class: "acts" }, ...projectButtons(name));
  const panel = el("section", { class: "panel" },
    crumbs(["Projetos", () => back()]),
    el("div", { class: "head" }, el("h1", { class: "grow clip", tabIndex: -1, text: title(name), title: title(name) }), counter, acts),
    items, stopped);
  const split = splitter(panel);
  const output = createConsole(() => render());
  const node = el("section", { class: "stack" }, panel, split, output.node);

  handleActions(node);
  handleProjects(node);
  node.addEventListener("click", (e) => {
    const id = e.target.closest("button[data-open]")?.dataset.open;
    if (id) show("detail", id, null);
  });

  let closed = false;
  const back = () => output.shrink() || show("containers", undefined, null);
  function render() {
    if (closed) return;
    const list = containersOf(name);
    const known = state.projects.some((p) => p.name === name && p.canUp);
    // Offline a lista fica como estava; se sumiu com o engine no ar, não há mais o que mostrar.
    if (!list.length && !known && online()) {
      toast(name ? `O projeto ${name} não existe mais.` : "Não há mais containers sem projeto.", "info");
      return show("containers");
    }
    setText(count, String(running(list)));
    setText(total, `de ${list.length} rodando`);
    panel.classList.toggle("full", !list.length);
    counter.hidden = acts.hidden = items.hidden = split.hidden = output.node.hidden = !list.length;
    stopped.hidden = !!list.length;
    if (!list.length) output.shrink();
    updateProjectButtons(panel, name, list.length);
    reconcile(items, list, (c) => c.id, createItem, updateItem);
    output.render(list);
  }
  function close() {
    closed = true;
    output.close();
  }
  return { node, render, close, back, project: name };
}
