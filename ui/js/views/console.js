// @ts-check
// Logs, terminal e inspeção de um container ou de um projeto inteiro.
import { containerInspect, subscribe } from "../api.js";
import { el, reconcile, setText, toast } from "../dom.js";
import { iconButton, setLabel, svg } from "../icons.js";
import { online, state } from "../store.js";
import { shortName } from "./container-actions.js";
import { openTerminal } from "./terminal.js";

const MAX_LINES = 5000;
const TAIL = 500;
/** Cada container acompanhado é uma conexão aberta com o engine. */
const MAX_SOURCES = 20;
const TINTS = 5;

function logsPanel() {
  const box = el("div", { class: "lines", tabIndex: 0, role: "log", "aria-live": "off", "aria-label": "Logs" });
  const search = el("input", { type: "search", class: "field", placeholder: "Buscar nos logs", "aria-label": "Buscar nos logs", spellcheck: false });
  const pause = el("button", { type: "button", class: "btn", text: "Pausar" });
  const follow = el("button", { type: "button", class: "btn follow", text: "Ir para o fim", hidden: true });
  const count = el("span", { class: "found" });
  let paused = false;
  let atEnd = true;
  /** Só as linhas deste container aparecem; vazio mostra todos. */
  let only = "";
  /** Enquanto pausado, as linhas esperam aqui (com o mesmo limite da tela). @type {any[]} */
  let held = [];

  const text = (line) => line.lastChild.textContent;
  const matches = (source, t) => (!only || !source || source === only) && t.toLowerCase().includes(search.value.toLowerCase());
  const scroll = () => atEnd && (box.scrollTop = box.scrollHeight);

  function append(items) {
    if (items.length > MAX_LINES) items = items.slice(-MAX_LINES);
    const part = document.createDocumentFragment();
    for (const { text, kind, source = "", who = "", tint = 0 } of items) {
      part.append(el("div", { class: `log ${kind}`, hidden: !matches(source, text), "data-source": source },
        el("span", { class: `by t${tint}`, text: who }), el("span", { text })));
    }
    const extra = box.childElementCount + items.length - MAX_LINES;
    if (extra > 0) {
      const range = document.createRange();
      range.setStart(box, 0);
      range.setEnd(box, extra);
      range.deleteContents();
    }
    box.append(part);
    scroll();
  }

  function add(items) {
    if (!paused) return append(items);
    held.push(...items);
    if (held.length > MAX_LINES) held = held.slice(-MAX_LINES);
    setText(pause, `Continuar (${held.length})`);
  }

  function refilter() {
    let found = 0;
    for (const line of box.children) found += Number(!(line.hidden = !matches(line.dataset.source, text(line))));
    setText(count, search.value ? `${found} ${found === 1 ? "linha" : "linhas"}` : "");
    scroll();
  }

  pause.addEventListener("click", () => {
    paused = !paused;
    setText(pause, paused ? "Continuar" : "Pausar");
    if (!paused) append(held.splice(0));
  });
  follow.addEventListener("click", () => {
    atEnd = true;
    scroll();
  });
  // A caixa encolhe quando o aviso de offline aparece; sem isto o fim dos logs some de vista.
  new ResizeObserver(scroll).observe(box);
  box.addEventListener("scroll", () => {
    atEnd = box.scrollHeight - box.scrollTop - box.clientHeight < 24;
    follow.hidden = atEnd;
  });
  let timer = 0;
  search.addEventListener("input", () => {
    clearTimeout(timer);
    timer = window.setTimeout(refilter, 120);
  });

  return {
    tools: [count, search, pause],
    node: el("div", { class: "out" }, box, follow),
    add,
    show(id) {
      if (only === id) return;
      only = id;
      refilter();
    },
    many: (on) => box.classList.toggle("many", on),
    /** Tira as linhas de um container: ele vai ser assinado de novo e as repetiria. */
    clear(source) {
      held = held.filter((l) => l.source !== source);
      if (paused) setText(pause, `Continuar (${held.length})`);
      for (const line of [...box.children]) if (line.dataset.source === source) line.remove();
    },
  };
}

function inspectPanel() {
  const pre = el("pre", { class: "lines", tabIndex: 0, "aria-label": "Inspeção" });
  const reveal = el("button", { type: "button", class: "btn", text: "Revelar variáveis" });
  let id = "";
  let shown = false;
  let request = 0;

  async function load() {
    const mine = ++request;
    pre.textContent = "";
    setText(reveal, shown ? "Esconder variáveis" : "Revelar variáveis");
    const text = await containerInspect(id, shown).catch((e) => `Erro: ${e}`);
    // Uma resposta atrasada não pode repor na tela o que já foi escondido.
    if (mine === request) pre.textContent = text;
  }
  reveal.addEventListener("click", () => {
    shown = !shown;
    load();
  });
  return {
    tools: [reveal],
    node: el("div", { class: "out" }, pre),
    open(next) {
      id = next;
      shown = false;
      load();
    },
    close() {
      id = "";
      request++;
      shown = false;
      pre.textContent = "";
    },
  };
}

/** Sair da aba ou trocar de container encerra o terminal. */
function terminalPanel() {
  const node = el("div", { class: "out term-host" });
  /** @type {any} */
  let session = null;
  let request = 0;
  function close() {
    request++;
    session?.close();
    session = null;
    node.replaceChildren();
  }
  async function open(id) {
    close();
    const mine = request;
    const opened = await openTerminal(id, node, () => {});
    // Fechou enquanto carregava.
    if (mine === request) session = opened;
    else opened.close();
  }
  return { tools: [], node, close, open: (id) => open(id).catch((e) => toast(String(e))) };
}

const TABS = { logs: "Logs", terminal: "Terminal", inspect: "Inspecionar" };

/** @param {() => void} refresh redesenha a view dona do console */
export function createConsole(refresh) {
  const logs = logsPanel();
  const panels = { logs, terminal: terminalPanel(), inspect: inspectPanel() };
  const tabs = Object.entries(TABS).map(([id, text]) => el("button", { type: "button", role: "tab", text, "data-tab": id }));
  const pick = el("select", { class: "field", "aria-label": "Container do console" });
  const zoom = iconButton("expand", "Ampliar console");
  const bar = el("div", { class: "bar" }, el("div", { class: "ear", role: "tablist" }, ...tabs), el("span", { class: "grow" }), pick,
    ...Object.values(panels).flatMap((p) => p.tools), zoom);
  const node = el("section", { class: "console", "aria-label": "Console" }, bar, ...Object.values(panels).map((p) => p.node));

  let tab = "logs";
  /** Escolhido no seletor; vazio são todos. */
  let chosen = "";
  /** Container a que o terminal ou a inspeção está ligado. */
  let bound = "";
  let max = false;
  let closed = false;
  let warned = false;
  /** @type {any[]} */
  let list = [];
  /** @type {Map<string, {stop: null | (() => void), retry: boolean, wasRunning: boolean, wasOnline: boolean, tint: number}>} */
  const sources = new Map();
  let nextTint = 0;

  // Num restart rápido o container nunca aparece parado na lista: o stream acaba e o estado
  // continua "running". Espera a lista se atualizar e, se ainda estiver rodando, reassina.
  const soon = () => !closed && setTimeout(() => closed || refresh(), 1000);

  function start(c, entry, tail) {
    entry.stop?.();
    logs.clear(c.id);
    const mark = { source: c.id, who: shortName(c), tint: entry.tint };
    entry.stop = subscribe("logs_subscribe", "subId", { id: c.id, tail }, {
      data: ({ lines, dropped }) => logs.add([
        ...(dropped ? [{ ...mark, text: `[${dropped} linhas omitidas: saída rápida demais]`, kind: "note" }] : []),
        ...lines.map((l) => ({ ...mark, text: l.text, kind: l.stream })),
      ]),
      ended(error) {
        entry.stop = null;
        logs.add([{ ...mark, text: error ? `[logs interrompidos: ${error}]` : "[fim dos logs]", kind: "note" }]);
        if (!error) entry.retry = true;
        soon();
      },
    });
  }

  function followLogs() {
    // Na bandeja ninguém vê os logs: os streams param. O terminal continua.
    const isOnline = online() && state.visible;
    const followed = list.slice(0, MAX_SOURCES);
    const tail = Math.max(25, Math.floor(TAIL / Math.max(1, followed.length)));
    for (const [id, entry] of sources) {
      if (followed.some((c) => c.id === id)) continue;
      entry.stop?.();
      sources.delete(id);
      // Offline a lista não muda; quem saiu dela foi removido ou recriado.
      logs.clear(id);
    }
    for (const c of followed) {
      let entry = sources.get(c.id);
      if (!entry) sources.set(c.id, (entry = { stop: null, retry: false, wasRunning: false, wasOnline: false, tint: nextTint++ % TINTS }));
      // Quando o engine cai, quem encerra (e avisa na tela) é o forgetStreams.
      if (!state.visible) {
        entry.stop?.();
        entry.stop = null;
      }
      const running = isOnline && c.state === "running";
      // Abriu a tela, o engine voltou ou o container subiu de novo: assina outra vez.
      if (isOnline && (!entry.wasOnline || (running && (!entry.wasRunning || (entry.retry && !entry.stop))))) start(c, entry, tail);
      if (running) entry.retry = entry.retry && !entry.stop;
      entry.wasRunning = running;
      entry.wasOnline = isOnline;
    }
    if (list.length > MAX_SOURCES && !warned) {
      warned = true;
      logs.add([{ text: `[mostrando os logs dos primeiros ${MAX_SOURCES} de ${list.length} containers; abra um container para ver os dele]`, kind: "note" }]);
    }
  }

  const canRun = (c) => online() && c.state === "running";

  function setTab(next) {
    if (next === tab) return;
    panels.terminal.close();
    panels.inspect.close();
    bound = "";
    tab = next;
    render(list);
  }

  bar.addEventListener("click", (e) => {
    const next = e.target.closest("button[data-tab]")?.dataset.tab;
    if (next) setTab(next);
  });
  pick.addEventListener("change", () => {
    chosen = pick.value;
    render(list);
  });
  const setMax = (on) => {
    max = on;
    node.closest(".stack")?.classList.toggle("max", on);
    zoom.replaceChildren(svg(on ? "shrink" : "expand"));
    setLabel(zoom, on ? "Reduzir console (Esc)" : "Ampliar console");
  };
  zoom.addEventListener("click", () => setMax(!max));

  function render(next) {
    if (closed) return;
    list = next;
    followLogs();
    if (!list.some((c) => c.id === chosen)) chosen = "";
    // Os logs juntam todos; terminal e inspeção são sempre de um container só.
    // Um terminal já aberto fica no container dele, mesmo que ele pare ou o engine caia.
    const usable = (c) => tab !== "terminal" || canRun(c) || c.id === bound;
    const target = tab === "logs" ? null
      : list.find((c) => c.id === chosen && usable(c)) ?? list.find((c) => c.id === bound) ?? list.find(canRun) ?? list.find(usable) ?? null;

    if (tab === "terminal" && !target) {
      panels.terminal.close();
      tab = "logs";
      bound = "";
    }
    for (const t of tabs) {
      t.setAttribute("aria-selected", String(t.dataset.tab === tab));
      t.disabled = (t.dataset.tab === "terminal" && tab !== "terminal" && !list.some(canRun)) || (t.dataset.tab === "inspect" && tab !== "inspect" && !online());
    }
    for (const [id, p] of Object.entries(panels)) {
      p.node.hidden = id !== tab;
      for (const n of p.tools) n.hidden = id !== tab;
    }
    const options = [...(tab === "logs" ? [{ id: "", name: "Todos os containers" }] : []), ...list];
    reconcile(pick, options, (c) => `o:${c.id}`, (c) => el("option", { value: c.id }), (n, c) => {
      setText(n, c.name);
      n.disabled = !!c.id && !usable(c);
    });
    pick.hidden = list.length < 2;
    pick.value = tab === "logs" ? chosen : target?.id ?? "";
    logs.many(list.length > 1);
    logs.show(chosen);
    if (target && tab !== "logs" && target.id !== bound) {
      bound = target.id;
      panels[tab].open(target.id);
    }
  }

  return {
    node,
    render,
    /** Desfaz a ampliação. Devolve se havia o que desfazer. */
    shrink() {
      const was = max;
      if (max) setMax(false);
      return was;
    },
    close() {
      closed = true;
      panels.terminal.close();
      panels.inspect.close();
      for (const entry of sources.values()) entry.stop?.();
    },
  };
}
