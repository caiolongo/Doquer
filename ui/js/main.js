// @ts-check
import { attach, forgetStreams, listenStreams, on, settingsGet } from "./api.js";
import { toast } from "./dom.js";
import { state, update, watch } from "./store.js";
import { hostPicker } from "./views/host-picker.js";
import { checkAtStart } from "./views/updates.js";
import { engineStatus } from "./views/engine-status.js";
import { containersView } from "./views/containers.js";
import { containerDetailView } from "./views/container-detail.js";
import { imagesView } from "./views/images.js";
import { networksView } from "./views/networks.js";
import { settingsView } from "./views/settings.js";
import { volumesView } from "./views/volumes.js";

// Cada view é criada ao abrir: { node, render(), close?() }.
const views = { containers: containersView, images: imagesView, volumes: volumesView, networks: networksView, settings: settingsView, detail: containerDetailView };
const app = /** @type {HTMLElement} */ (document.getElementById("app"));
const tabs = /** @type {NodeListOf<HTMLElement>} */ (document.querySelectorAll("nav [data-view]"));
const status = engineStatus(/** @type {HTMLElement} */ (document.getElementById("engine")));
const host = hostPicker(/** @type {HTMLElement} */ (document.getElementById("host")));
const content = document.createElement("div");
content.className = "content";
app.append(status.banner, content);

/** @type {any} */
let current;

function show(name, arg) {
  current?.close?.();
  current = views[name](show, arg);
  content.replaceChildren(current.node);
  const tab = name === "detail" ? "containers" : name;
  for (const t of tabs) {
    if (t.dataset.view === tab) t.setAttribute("aria-current", "page");
    else t.removeAttribute("aria-current");
  }
  current.render();
}

for (const t of tabs) t.addEventListener("click", () => show(t.dataset.view));

// Ctrl+1 a Ctrl+5 trocam de tela; Ctrl+F busca nos logs; Esc volta do detalhe.
// Com o foco no terminal, todas as teclas são dele.
document.addEventListener("keydown", (e) => {
  const target = /** @type {HTMLElement} */ (e.target);
  if (target.closest?.(".term-host") || document.querySelector("dialog[open]")) return;
  const ctrl = e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey;
  const tab = ctrl && /^[1-9]$/.test(e.key) ? tabs[Number(e.key) - 1] : null;
  const search = /** @type {HTMLElement|null} */ (document.querySelector('main input[type="search"]'));
  if (tab) tab.click();
  else if (ctrl && e.key === "f" && search?.offsetParent) search.focus();
  else if (e.key === "Escape" && current?.back) current.back();
  else return;
  e.preventDefault();
});

watch(() => {
  document.documentElement.dataset.theme = state.settings?.theme ?? "system";
  status.render();
  host.render();
  content.classList.toggle("stale", state.status.kind !== "online");
  current?.render();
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
      if (current?.back) current.back();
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
