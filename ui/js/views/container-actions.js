// @ts-check
import { containerAction, setFavorite } from "../api.js";
import { confirmDialog, el, setText, toast } from "../dom.js";
import { iconButton, setLabel } from "../icons.js";
import { online, state, update, whileBusy } from "../store.js";

const LABELS = { start: "Iniciar", stop: "Parar", restart: "Reiniciar", remove: "Remover" };
const WORDS = { running: "rodando", paused: "pausado", restarting: "reiniciando", exited: "parado", created: "criado", removing: "removendo", dead: "com problema" };
const TONES = { running: "ok", paused: "warn", restarting: "warn", dead: "bad" };

export const isActive = (c) => ["running", "paused", "restarting"].includes(c.state);
export const word = (c) => WORDS[c.state] ?? c.state;
export const tone = (c) => TONES[c.state] ?? "";
/** O estado vira classe de CSS, então só entra se for um dos conhecidos. */
export const stateClass = (c) => (Object.hasOwn(WORDS, c.state) ? c.state : "");

/** "loja-api-1" dentro do projeto "loja" vira "api". */
export function shortName(c) {
  const prefix = `${c.composeProject}-`;
  return (c.composeProject && c.name.startsWith(prefix) && c.name.slice(prefix.length).replace(/-1$/, "")) || c.name;
}

/** Portas publicadas, sem a repetição do IPv6. */
export function publishedPorts(c) {
  const all = c.ports.filter((p) => p.includes("->")).map((p) => p.replace(/\/tcp$/, ""));
  const v4 = all.filter((p) => !p.startsWith("["));
  const tail = (p) => p.slice(p.indexOf("->"));
  const host = (p) => p.slice(0, p.indexOf("->")).split(":").at(-1);
  return [...v4, ...all.filter((p) => p.startsWith("[") && !v4.some((x) => tail(x) === tail(p) && host(x) === host(p)))];
}

export const hostPort = (port) => port.slice(0, port.indexOf("->")).split(":").at(-1);

/** Até duas portas, para a linha não crescer; a dica do contador mostra todas. */
export function updatePorts(root, c) {
  const ports = publishedPorts(c);
  const key = ports.join("\n");
  if (root.dataset.ports === key) return;
  root.dataset.ports = key;
  root.replaceChildren(
    ...ports.slice(0, 2).map((p) => el("button", { type: "button", class: "pill port", text: p, title: "Copiar endereço", "data-port": p })),
    ...(ports.length > 2 ? [el("span", { class: "pill", text: `+${ports.length - 2}`, title: key })] : []));
}

function copyPort(port) {
  const address = port.slice(0, port.indexOf("->")).replace(/^(0\.0\.0\.0|\[::\])/, "localhost");
  navigator.clipboard.writeText(address).then(
    () => toast(`${address} copiado.`, "info"),
    () => toast("Não foi possível copiar o endereço."));
}

export function setStatus(pill, c) {
  setText(pill, c.status || word(c));
  pill.className = `pill ${tone(c)}`;
  pill.title = c.status;
}

export function actionButtons(id) {
  return [
    iconButton("star", "Mostrar na bandeja", { "data-star": id }),
    ...Object.entries(LABELS).map(([action, text]) => iconButton(action, text, { "data-action": action, "data-id": id })),
  ];
}

export function updateButtons(root, c) {
  const off = !online() || state.busy.has(c.id);
  const star = root.querySelector("button[data-star]");
  const favorite = !!state.settings?.favorites.includes(c.name);
  star.hidden = state.host !== "local";
  star.classList.toggle("on", favorite);
  star.setAttribute("aria-pressed", String(favorite));
  setLabel(star, `${favorite ? "Tirar dos favoritos da bandeja" : "Mostrar na bandeja"}: ${c.name}`);
  for (const b of root.querySelectorAll("button[data-action]")) {
    const a = b.dataset.action;
    b.hidden = (a === "start" && isActive(c)) || (a === "stop" && !isActive(c));
    b.disabled = off || (a === "restart" && !isActive(c));
    setLabel(b, `${LABELS[a]} ${c.name}`);
  }
}

/** Um único listener na raiz da view atende todos os botões. */
export function handleActions(root, onRemoved = () => {}) {
  root.addEventListener("click", async (event) => {
    const button = event.target.closest("button");
    const { action, id, star, port } = button?.dataset ?? {};
    if (port) return copyPort(port);
    const c = (action || star) && state.containers.find((x) => x.id === (star ?? id));
    if (!c) return;
    if (star) {
      setFavorite(c.name, !state.settings.favorites.includes(c.name))
        .then((settings) => update({ settings }))
        .catch((error) => toast(String(error)));
      return;
    }
    let force = false;
    if (action === "remove") {
      const active = isActive(c);
      const answer = await confirmDialog({
        title: "Remover container?",
        body: [
          el("p", { text: `${c.name} (${c.image})` }),
          el("p", { text: "O que foi gravado dentro do container se perde. Os volumes são mantidos." }),
        ],
        ok: "Remover",
        force: active ? "Forçar: o container está ativo e será encerrado sem aviso" : undefined,
      });
      if (!answer) return;
      force = answer.force;
    }
    try {
      await whileBusy(id, () => containerAction[action](id, force));
      if (action === "remove") onRemoved();
    } catch (error) {
      toast(`${LABELS[action]} ${c.name}: ${error}`);
    }
  });
}
