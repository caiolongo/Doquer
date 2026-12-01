// @ts-check
import { el, reconcile, setText } from "../dom.js";
import { state } from "../store.js";
import { shortName, stateClass } from "./container-actions.js";
import { groups, running, title } from "./containers.js";

/** Favoritos e projetos na lateral. O projeto aberto mostra os containers dele. @param {HTMLElement} root */
export function sidebar(root, show) {
  const favTitle = el("h2", { text: "Favoritos" });
  const favs = el("div");
  const projectsTitle = el("h2", { text: "Projetos" });
  const projects = el("div");
  root.append(favTitle, favs, projectsTitle, projects);
  root.addEventListener("click", (e) => {
    const { open, show: name } = /** @type {HTMLElement} */ (e.target).closest("button")?.dataset ?? {};
    if (open) show("detail", open);
    else if (name !== undefined) show("project", name);
  });

  const createContainer = (c) => el("button", { type: "button", "data-open": c.id }, el("i"), el("span", { class: "clip" }));
  function updateContainer(node, c, text, current) {
    node.firstChild.className = `dot ${stateClass(c)}`;
    setText(node.lastChild, text);
    node.title = `${c.name}, ${c.status}`;
    mark(node, current);
  }
  function mark(node, current) {
    if (current) node.setAttribute("aria-current", "true");
    else node.removeAttribute("aria-current");
  }

  /** @param {{project?: string, id?: string}} view tela aberta */
  function render(view) {
    // Favoritos são desta máquina: um container remoto de mesmo nome não é o favorito.
    const names = state.host === "local" ? state.settings?.favorites ?? [] : [];
    const favorites = state.containers.filter((c) => names.includes(c.name)).sort((a, b) => a.name.localeCompare(b.name));
    favTitle.hidden = !favorites.length;
    reconcile(favs, favorites, (c) => c.id, createContainer, (n, c) => updateContainer(n, c, c.name, false));

    const rows = groups().flatMap((g) => [g, ...(g.name === view.project ? g.list : [])]);
    projectsTitle.hidden = !rows.length;
    reconcile(projects, rows, (r) => (r.list ? `p:${r.name}` : r.id),
      (r) => r.list
        ? el("button", { type: "button", "data-show": r.name, title: title(r.name) }, el("span", { class: "clip", text: title(r.name) }), el("small"))
        : createContainer(r),
      (n, r) => {
        if (r.list) {
          setText(n.lastChild, r.list.length ? `${running(r.list)}/${r.list.length}` : "parado");
          mark(n, r.name === view.project && !view.id);
        } else {
          n.classList.add("sub");
          updateContainer(n, r, shortName(r), r.id === view.id);
        }
      });
  }
  return { render };
}
