// @ts-check
import { attach, forgetStreams, listenStreams, on } from "./api.js";
import { state, update, watch } from "./store.js";
import { engineStatus } from "./views/engine-status.js";
import { containersView } from "./views/containers.js";
import { containerDetailView } from "./views/container-detail.js";
import { imagesView } from "./views/images.js";
import { networksView } from "./views/networks.js";
import { volumesView } from "./views/volumes.js";

// Cada view é criada ao abrir: { node, render(), close?() }.
const views = { containers: containersView, images: imagesView, volumes: volumesView, networks: networksView, detail: containerDetailView };
const app = /** @type {HTMLElement} */ (document.getElementById("app"));
const tabs = /** @type {NodeListOf<HTMLElement>} */ (document.querySelectorAll("nav [data-view]"));
const status = engineStatus(/** @type {HTMLElement} */ (document.getElementById("engine")));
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

watch(() => {
  status.render();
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
    on("engine://status", (v) => receive("status", v)),
    on("containers://changed", (v) => receive("containers", v)),
    ...["images", "volumes", "networks", "projects"].map((k) => on(`${k}://changed`, (v) => receive(k, v))),
  ]);
  show("containers");
  const snapshot = await attach();
  for (const [key, value] of Object.entries(snapshot)) {
    if (!fresh.has(key)) receive(key, value);
  }
}

start();
