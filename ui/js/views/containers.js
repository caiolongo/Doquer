// @ts-check
import { el, reconcile, setText } from "../dom.js";
import { state } from "../store.js";
import { handleProjects, projectButtons, updateProjectButtons } from "./compose-actions.js";
import { actionButtons, handleActions, updateButtons } from "./container-actions.js";

/** Projetos do compose primeiro, em ordem; avulsos no fim. */
function rows(containers) {
  const groups = Map.groupBy(containers, (c) => c.composeProject ?? "");
  // Projeto derrubado continua na tela enquanto der para subir de novo.
  for (const p of state.projects) if (p.canUp && !groups.has(p.name)) groups.set(p.name, []);
  const names = [...groups.keys()].sort((a, b) => Number(!a) - Number(!b) || a.localeCompare(b));
  return names.flatMap((project) => {
    const list = groups.get(project) ?? [];
    list.sort((a, b) => a.name.localeCompare(b.name));
    const title = project || (names.length > 1 ? "Sem projeto" : "");
    return title ? [{ group: project, title, total: list.length }, ...list] : list;
  });
}

const isGroup = (r) => r.group !== undefined;

function create(r) {
  if (isGroup(r)) return el("tr", { class: "group" }, el("td", { colSpan: 5 }), el("td", { class: "actions" }, ...projectButtons(r.group)));
  return el("tr", {},
    el("td", {}, el("button", { type: "button", class: "link", "data-open": r.id })),
    el("td"), el("td"), el("td", { class: "dim" }), el("td", { class: "ports" }),
    el("td", { class: "actions" }, ...actionButtons(r.id)));
}

function updateRow(tr, r) {
  if (isGroup(r)) {
    setText(tr.cells[0], r.total ? `${r.title} (${r.total})` : `${r.title} (parado)`);
    return updateProjectButtons(tr.cells[1], r.group, r.total);
  }
  const [name, image, st, status, ports, actions] = tr.cells;
  setText(name.firstChild, r.name);
  setText(image, r.image);
  setText(st, r.state);
  st.className = "state";
  if (/^[a-z]+$/.test(r.state)) st.classList.add(r.state);
  setText(status, r.status);
  setText(ports, r.ports.join("\n"));
  updateButtons(actions, r);
}

export function containersView(show) {
  const body = el("tbody");
  const head = ["Nome", "Imagem", "Estado", "Status", "Portas", ""].map((text) => el("th", { text }));
  const table = el("table", {}, el("thead", {}, el("tr", {}, ...head)), body);
  const empty = el("p", { class: "empty", text: "Nenhum container." });
  const node = el("section", {}, el("div", { class: "bar" }, el("h1", { text: "Containers" })), table, empty);
  handleActions(node);
  handleProjects(node);
  node.addEventListener("click", (e) => {
    const open = e.target.closest("button[data-open]");
    if (open) show("detail", open.dataset.open);
  });
  function render() {
    const list = rows(state.containers);
    table.hidden = !list.length;
    empty.hidden = !!list.length;
    reconcile(body, list, (r) => (isGroup(r) ? `g:${r.group}` : r.id), create, updateRow);
  }
  return { node, render };
}
