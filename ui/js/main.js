// @ts-check
import { attach, forgetStreams, listenStreams, on, settingsGet, windowAction } from "./api.js";
import { toast } from "./dom.js";
import { iconButton, svg } from "./icons.js";
import { state, update, watch } from "./store.js";
import { hostPicker } from "./views/host-picker.js";
import { checkAtStart } from "./views/updates.js";
import { engineStatus } from "./views/engine-status.js";
import { containersView } from "./views/containers.js";
import { containerDetailView } from "./views/container-detail.js";
import { imagesView } from "./views/images.js";
import { networksView } from "./views/networks.js";
import { projectView } from "./views/project.js";
import { settingsView } from "./views/settings.js";
import { sidebar } from "./views/sidebar.js";
import { volumesView } from "./views/volumes.js";

// Cada view é criada ao abrir: { node, render(), close?(), back?() }.
const views = { containers: containersView, project: projectView, images: imagesView, volumes: volumesView, networks: networksView, settings: settingsView, detail: containerDetailView };
const app = /** @type {HTMLElement} */ (document.getElementById("app"));
const tabs = /** @type {NodeListOf<HTMLElement>} */ (document.querySelectorAll("nav [data-view]"));
const status = engineStatus(/** @type {HTMLElement} */ (document.getElementById("engine")));
const host = hostPicker(/** @type {HTMLElement} */ (document.getElementById("engine")));
const side = sidebar(/** @type {HTMLElement} */ (document.getElementById("lists")), show);
for (const t of tabs) t.prepend(svg(/** @type {any} */ (t.dataset.view)));
const content = document.createElement("div");
content.className = "content";
app.append(status.banner, content);

/** @type {any} */
let current;
let opened = 0;

function swap(name, arg) {
  opened++;
  current?.close?.();
  const view = views[name](show, arg);
  current = view;
  content.replaceChildren(view.node);
  app.classList.toggle("settings-open", name === "settings");
  const tab = name === "detail" || name === "project" ? "containers" : name;
  for (const t of tabs) {
    if (t.dataset.view === tab) t.setAttribute("aria-current", "page");
    else t.removeAttribute("aria-current");
  }
  view.render();
  // O render pode ter trocado de tela: um container que já não existe, por exemplo.
  if (current !== view) return;
  renderFrame();
  /** @type {HTMLElement|null} */ (content.querySelector("h1"))?.focus({ preventScroll: true });
}

const named = (node) => (node.style.viewTransitionName = "panel");

/**
 * Troca de tela. Com `from`, anima: um cartão cresce até virar o painel; `null` só faz a
 * passagem, e na volta o painel encolhe para o cartão do projeto.
 * @param {string} name
 * @param {any} [arg]
 * @param {HTMLElement|null} [from]
 */
function show(name, arg, from) {
  if (from === undefined || matchMedia("(prefers-reduced-motion: reduce)").matches) return swap(name, arg);
  const left = current?.project;
  if (from) named(from);
  const mine = ++opened;
  document.startViewTransition(() => {
    // Outra troca aconteceu antes desta começar: vale a mais nova.
    if (mine !== opened) return;
    swap(name, arg);
    const card = [...content.querySelectorAll(".project")].find((n) => /** @type {HTMLElement} */ (n).dataset.project === left);
    if (!card) return;
    card.scrollIntoView({ block: "nearest" });
    named(card);
  }).finished.finally(() => {
    for (const n of content.querySelectorAll(".project")) /** @type {HTMLElement} */ (n).style.viewTransitionName = "";
  });
}

function renderFrame() {
  side.render({ project: current?.project, id: current?.id });
  app.classList.toggle("setup", status.needsSetup() && !app.classList.contains("settings-open"));
}

// Barra de título própria: os botões e a faixa do topo, que move a janela.
const caps = /** @type {HTMLElement} */ (document.querySelector("#caps > div"));
for (const [action, text] of /** @type {const} */ ([["minimize", "Minimizar"], ["maximize", "Maximizar ou restaurar"], ["close", "Fechar"]])) {
  const button = iconButton(action, text, { tabIndex: -1 });
  button.classList.remove("icon");
  button.addEventListener("click", () => windowAction(action));
  caps.append(button);
}
document.addEventListener("mousedown", (e) => {
  const target = /** @type {HTMLElement} */ (e.target);
  if (e.button || e.clientY > 60 || target.closest("button, input, select, label, dialog, .scroll, .out, .toast, .split, .item")) return;
  e.preventDefault();
  windowAction(e.detail === 2 ? "maximize" : "drag");
});

for (const t of tabs) t.addEventListener("click", () => show(t.dataset.view));

// Ctrl+1 a Ctrl+5 trocam de tela; Ctrl+F busca nos logs ou filtra projetos; Esc volta um nível.
// Com o foco no terminal, todas as teclas são dele.
document.addEventListener("keydown", (e) => {
  const target = /** @type {HTMLElement} */ (e.target);
  if (target.closest?.(".term-host") || document.querySelector("dialog[open]")) return;
  const ctrl = e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey;
  const tab = ctrl && /^[1-9]$/.test(e.key) ? tabs[Number(e.key) - 1] : null;
  const search = /** @type {HTMLElement|null} */ ([...document.querySelectorAll('main input[type="search"]')].find((n) => /** @type {HTMLElement} */ (n).offsetParent) ?? null);
  if (tab) tab.click();
  else if (ctrl && e.key === "f" && search) search.focus();
  // Esc numa busca preenchida só a limpa.
  else if (e.key === "Escape" && current?.back && !(target instanceof HTMLInputElement && target.value)) current.back();
  else return;
  e.preventDefault();
});

watch(() => {
  status.render();
  host.render();
  current?.render();
  renderFrame();
});

// Escuta antes de pedir o estado. O que chegar por evento no meio do caminho é mais novo
// que a resposta do attach, então não é sobrescrito por ela.
const fresh = new Set();
const receive = (key, value) => {
  fresh.add(key);
  if (key === "status") {
    update({ status: value, retryAt: Date.now() + (value.retryInMs ?? 0) });
    if (value.kind !== "online") forgetStreams("A conexão com o engine caiu.");
  } else {
    update({ [key]: value });
  }
};

async function start() {
  await Promise.all([
    listenStreams(),
    on("window://visible", (visible) => update({ visible })),
    on("app://error", (message) => toast(message)),
    // Vem antes das listas do novo engine. O detalhe aberto era de um container do anterior.
    on("host://changed", (name) => {
      fresh.add("host");
      if (current?.back) show("containers");
      forgetStreams("O engine foi trocado.");
      update({ host: name });
    }),
    on("engine://status", (v) => receive("status", v)),
    on("containers://changed", (v) => receive("containers", v)),
    ...["images", "volumes", "networks", "projects"].map((k) => on(`${k}://changed`, (v) => receive(k, v))),
  ]);
  update({ settings: await settingsGet() });
  show("containers");
  const snapshot = await attach();
  for (const [key, value] of Object.entries(snapshot)) {
    if (!fresh.has(key)) receive(key, value);
  }
}

start().then(checkAtStart);
