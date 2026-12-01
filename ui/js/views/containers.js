// @ts-check
// A entrada de Containers: escolher o projeto. O nome "" reúne os containers sem projeto.
import { el, reconcile, setText } from "../dom.js";
import { online, state } from "../store.js";
import { handleProjects, projectButtons, stoppedButtons, updateProjectButtons } from "./compose-actions.js";
import { hostPort, publishedPorts, shortName, stateClass, tone, word } from "./container-actions.js";

const RANK = { dead: 0, restarting: 1, paused: 2, running: 3 };
const SHOWN = 4;

export const title = (name) => name || "Sem projeto";
export const running = (list) => list.filter((c) => c.state === "running").length;
export const projectOf = (c) => c.composeProject ?? "";
export const containersOf = (name) =>
  state.containers.filter((c) => projectOf(c) === name).sort((a, b) => a.name.localeCompare(b.name));

/** Com containers primeiro, depois os parados que dá para subir; os avulsos no fim. */
export function groups() {
  const byName = Map.groupBy(state.containers, projectOf);
  for (const p of state.projects) if (p.canUp && !byName.has(p.name)) byName.set(p.name, []);
  const rank = ([name, list]) => (name ? (list.length ? 0 : 1) : 2);
  return [...byName]
    .sort((a, b) => rank(a) - rank(b) || a[0].localeCompare(b[0]))
    .map(([name, list]) => ({ name, list: list.sort((a, b) => a.name.localeCompare(b.name)) }));
}

function createLine(c) {
  return el("button", { type: "button", "data-open": c.id }, el("i"), el("span", { class: "clip" }), el("span"));
}

function updateLine(node, c) {
  const [mark, name, note] = node.children;
  const [port] = publishedPorts(c);
  mark.className = stateClass(c);
  setText(name, shortName(c));
  setText(note, c.state === "running" && port ? `porta ${hostPort(port)}` : word(c));
  note.className = c.state === "running" ? "" : tone(c);
  node.title = `${c.name}, ${c.status}`;
}

function createCard({ name }) {
  return el("article", { class: "project", "data-project": name },
    el("div", { class: "top" },
      el("div", { class: "grow" },
        el("button", { type: "button", class: "name clip", text: title(name), title: title(name), "data-show": name }),
        el("div", { class: "count" }, el("span"), el("small"))),
      el("div", { class: "acts" }, ...projectButtons(name))),
    el("div", { class: "mini" }),
    el("p", { class: "more" }),
    el("div", { class: "stopped" }, el("p", { text: "Projeto parado, sem containers." }), el("div", { class: "row" }, ...stoppedButtons(name))));
}

function updateCard(node, { name, list }) {
  const count = node.querySelector(".count");
  const acts = node.querySelector(".acts");
  const more = node.querySelector(".more");
  const stopped = node.querySelector(".stopped");
  node.classList.toggle("off", !list.length);
  count.hidden = acts.hidden = !list.length;
  setText(count.children[0], String(running(list)));
  setText(count.children[1], `de ${list.length} rodando`);
  stopped.hidden = !!list.length;
  // Quem precisa de atenção vem primeiro: o cartão só mostra alguns.
  const ranked = [...list].sort((a, b) => (RANK[a.state] ?? 4) - (RANK[b.state] ?? 4));
  const shown = ranked.length > SHOWN ? ranked.slice(0, SHOWN - 1) : ranked;
  reconcile(node.querySelector(".mini"), shown, (c) => c.id, createLine, updateLine);
  more.hidden = shown.length === list.length;
  setText(more, `e mais ${list.length - shown.length}`);
  updateProjectButtons(node, name, list.length);
}

export function containersView(show) {
  const filter = el("input", { type: "search", class: "field", placeholder: "Filtrar projetos", "aria-label": "Filtrar projetos ou containers", spellcheck: false });
  const grid = el("div", { class: "projects scroll" });
  const none = el("p", { class: "none", text: "Nenhum projeto ou container com esse nome." });
  const empty = el("div", { class: "empty" });
  const emptyTitle = el("h2");
  const emptyText = el("p");
  empty.append(emptyTitle, emptyText);
  const node = el("section", { class: "home" },
    el("div", { class: "home-top" }, el("h1", { class: "grow", tabIndex: -1, text: "Projetos" }), filter), none, grid, empty);

  handleProjects(node);
  filter.addEventListener("input", render);
  node.addEventListener("click", (e) => {
    const button = e.target.closest("button");
    const card = button?.closest(".project");
    const c = button?.dataset.open && state.containers.find((x) => x.id === button.dataset.open);
    if (c) show("detail", c.id, card);
    else if (button?.dataset.show !== undefined) show("project", button.dataset.show, card);
  });

  function render() {
    const all = groups();
    const text = filter.value.trim().toLowerCase();
    const found = all.filter(({ name, list }) => [title(name), ...list.map((c) => c.name)].some((t) => t.toLowerCase().includes(text)));
    filter.hidden = !all.length;
    none.hidden = !all.length || !!found.length;
    empty.hidden = !!all.length;
    grid.hidden = !all.length;
    setText(emptyTitle, online() ? "Nenhum container ainda" : "Esperando o engine");
    setText(emptyText, online() ? "Rode docker compose up no WSL e o projeto aparece aqui." : "Os projetos aparecem quando ele estiver no ar.");
    reconcile(grid, found, ({ name }) => `p:${name}`, createCard, updateCard);
  }
  return { node, render };
}
