// @ts-check
import { compose, projectForget } from "../api.js";
import { confirmDialog, el, toast } from "../dom.js";
import { iconButton, setLabel } from "../icons.js";
import { online, state, whileBusy } from "../store.js";

const LABELS = { up: "Subir", restart: "Reiniciar", down: "Derrubar", forget: "Esquecer" };
const find = (name) => state.projects.find((p) => p.name === name);

export function projectButtons(name) {
  const actions = /** @type {const} */ (["up", "restart", "down"]);
  return actions.map((action) => iconButton(action, LABELS[action], { "data-compose": action, "data-project": name }));
}

/** O que dá para fazer com um projeto sem containers. */
export function stoppedButtons(name) {
  return ["up", "forget"].map((action) =>
    el("button", { type: "button", class: action === "up" ? "btn primary" : "btn", text: LABELS[action], "aria-label": `${LABELS[action]} ${name}`, "data-compose": action, "data-project": name }));
}

export function updateProjectButtons(root, name, total) {
  const project = find(name);
  const busy = state.busy.has(`p:${name}`);
  for (const b of root.querySelectorAll("button[data-compose]")) {
    const isUp = b.dataset.compose === "up";
    const isForget = b.dataset.compose === "forget";
    b.hidden = !project || (isForget ? total > 0 : !isUp && !total);
    b.disabled = !online() || busy || (isUp && !project?.canUp);
    if (isUp && project && !project.canUp) setLabel(b, "Subir: arquivo compose desconhecido ou não confiável");
    else setLabel(b, `${LABELS[b.dataset.compose]} ${name}`);
  }
}

const bodies = {
  up: (p) => [
    el("p", { text: "O arquivo abaixo define o que será executado, inclusive acesso aos seus arquivos:" }),
    el("ul", {}, ...p.files.map((f) => el("li", { text: f }))),
  ],
  forget: (p) => [
    el("p", { text: `${p.name} sai da lista. Nada é apagado do disco.` }),
  ],
  down: (p) => [
    el("p", { text: p.name }),
    el("p", { text: "Remove os containers e as redes do projeto. Os volumes são mantidos." }),
    ...(p.canUp ? [] : [el("p", { text: "O Doquer não conhece o arquivo compose e não poderá subir o projeto de novo." })]),
  ],
};

export function handleProjects(root) {
  root.addEventListener("click", async (event) => {
    const button = event.target.closest("button[data-compose]");
    const project = button && find(button.dataset.project);
    if (!project) return;
    const { host } = state;
    const action = button.dataset.compose;
    if (bodies[action]) {
      const answer = await confirmDialog({
        title: `${LABELS[action]} projeto?`,
        body: bodies[action](project),
        ok: LABELS[action],
        safe: action !== "down",
      });
      if (!answer) return;
    }
    try {
      await whileBusy(`p:${project.name}`, () =>
        action === "forget" ? projectForget(host, project.name) : compose(host, project.name, action));
    } catch (error) {
      toast(`${LABELS[action]} ${project.name}: ${error}`);
    }
  });
}
