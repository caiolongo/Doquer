// @ts-check
import { containerInspect, subscribe } from "../api.js";
import { bytes, el, setText, toast } from "../dom.js";
import { online, state } from "../store.js";
import { openTerminal } from "./terminal.js";
import { actionButtons, handleActions, updateButtons } from "./container-actions.js";

const MAX_LINES = 5000;
const TAIL = 500;
const SAMPLES = 60;

function spark(label) {
  const value = el("b", { text: "–" });
  const canvas = el("canvas");
  /** @type {number[]} */
  const points = [];
  return {
    node: el("div", { class: "stat" }, el("span", { class: "dim", text: label }), value, canvas),
    push(n, text, max) {
      setText(value, text);
      points.push(n);
      if (points.length > SAMPLES) points.shift();
      const w = (canvas.width = canvas.clientWidth * devicePixelRatio);
      const h = (canvas.height = canvas.clientHeight * devicePixelRatio);
      const top = Math.max(max, ...points) || 1;
      const ctx = canvas.getContext("2d");
      ctx.strokeStyle = getComputedStyle(canvas).color;
      ctx.lineWidth = devicePixelRatio;
      ctx.beginPath();
      points.forEach((p, i) => ctx.lineTo((i / (SAMPLES - 1)) * w, h - 1 - (p / top) * (h - 2)));
      ctx.stroke();
    },
    clear() {
      points.length = 0;
      setText(value, "–");
      canvas.width = canvas.width; // limpa
    },
  };
}

function logsPanel() {
  const box = el("div", { class: "logs", tabIndex: 0 });
  const search = el("input", { type: "search", placeholder: "Buscar nos logs", "aria-label": "Buscar nos logs" });
  const pause = el("button", { type: "button", text: "Pausar" });
  const follow = el("button", { type: "button", text: "Ir para o fim", hidden: true });
  const count = el("span", { class: "dim" });
  let paused = false;
  let atEnd = true;
  /** Enquanto pausado, as linhas esperam aqui (com o mesmo limite da tela). @type {any[]} */
  let held = [];

  const matches = (text) => text.toLowerCase().includes(search.value.toLowerCase());
  const scroll = () => atEnd && (box.scrollTop = box.scrollHeight);

  function append(items) {
    if (items.length > MAX_LINES) items = items.slice(-MAX_LINES);
    const part = document.createDocumentFragment();
    for (const { text, kind } of items) {
      part.append(el("div", { class: kind, text, hidden: !matches(text) }));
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
    timer = window.setTimeout(() => {
      let found = 0;
      for (const line of box.children) found += Number(!(line.hidden = !matches(line.textContent)));
      setText(count, search.value ? `${found} linhas` : "");
      scroll();
    }, 120);
  });

  return {
    bar: el("div", { class: "bar" }, search, count, el("span", { class: "grow" }), follow, pause),
    box,
    lines: ({ lines, dropped }) =>
      add([
        ...(dropped ? [{ text: `[${dropped} linhas omitidas: saída rápida demais]`, kind: "note" }] : []),
        ...lines.map((l) => ({ text: l.text, kind: l.stream })),
      ]),
    note: (text) => add([{ text, kind: "note" }]),
    clear() {
      held = [];
      box.replaceChildren();
    },
  };
}

/** @param {(open: boolean) => void} onToggle */
function inspectPanel(id, onToggle) {
  const pre = el("pre", { class: "logs", tabIndex: 0 });
  const reveal = el("button", { type: "button", text: "Revelar variáveis" });
  const panel = el("section", { hidden: true }, el("div", { class: "bar" }, reveal), pre);
  const button = el("button", { type: "button", text: "Inspecionar" });
  let shown = false;
  let request = 0;

  async function load() {
    const mine = ++request;
    const text = await containerInspect(id, shown).catch((e) => `Erro: ${e}`);
    // Uma resposta atrasada não pode repor na tela o que já foi escondido.
    if (mine === request && !panel.hidden) pre.textContent = text;
  }
  function toggle() {
    panel.hidden = !panel.hidden;
    shown = false;
    pre.textContent = "";
    request++;
    setText(reveal, "Revelar variáveis");
    setText(button, panel.hidden ? "Inspecionar" : "Ver logs");
    onToggle(!panel.hidden);
    if (!panel.hidden) load();
  }
  button.addEventListener("click", toggle);
  reveal.addEventListener("click", () => {
    shown = !shown;
    pre.textContent = "";
    setText(reveal, shown ? "Esconder variáveis" : "Revelar variáveis");
    load();
  });
  return { button, panel, toggle, isOpen: () => !panel.hidden };
}

/** Voltar aos logs encerra o terminal. @param {(open: boolean) => void} onToggle */
function terminalPanel(id, onToggle) {
  const panel = el("div", { class: "term-host", hidden: true });
  const button = el("button", { type: "button", text: "Terminal" });
  /** @type {any} */
  let session = null;
  let request = 0;

  function close() {
    request++;
    session?.close();
    session = null;
    panel.replaceChildren();
  }
  async function toggle() {
    const open = panel.hidden;
    close();
    panel.hidden = !open;
    setText(button, open ? "Fechar terminal" : "Terminal");
    onToggle(open);
    if (!open) return;
    const mine = request;
    const opened = await openTerminal(id, panel, () => {});
    // Fechou enquanto carregava.
    if (mine === request) session = opened;
    else opened.close();
  }
  button.addEventListener("click", () => toggle().catch((e) => toast(String(e))));
  return { button, panel, toggle, close, isOpen: () => !panel.hidden };
}

export function containerDetailView(show, id) {
  const title = el("h1");
  const info = el("span", { class: "dim" });
  const back = el("button", { type: "button", text: "Voltar" });
  const buttons = el("span", {}, ...actionButtons(id));
  const cpu = spark("CPU");
  const mem = spark("Memória");
  const net = el("b", { text: "–" });
  const logs = logsPanel();
  const inspect = inspectPanel(id, (open) => {
    if (open && terminal.isOpen()) terminal.toggle();
    logs.bar.hidden = logs.box.hidden = open;
  });
  const terminal = terminalPanel(id, (open) => {
    if (open && inspect.isOpen()) inspect.toggle();
    logs.bar.hidden = logs.box.hidden = open;
  });
  const node = el("section", {},
    el("div", { class: "bar" }, back, title, info, el("span", { class: "grow" }), terminal.button, inspect.button, buttons),
    el("div", { class: "stats" }, cpu.node, mem.node,
      el("div", { class: "stat" }, el("span", { class: "dim", text: "Rede (recebido / enviado)" }), net)),
    logs.bar, logs.box, inspect.panel, terminal.panel);

  back.addEventListener("click", () => show("containers"));
  handleActions(node, () => closed || show("containers"));

  let closed = false;
  /** @type {null | (() => void)} */
  let stopLogs = null;
  /** @type {null | (() => void)} */
  let stopStats = null;
  let retryLogs = false;
  let wasRunning = false;
  let wasOnline = false;

  function startLogs() {
    stopLogs?.();
    logs.clear();
    stopLogs = subscribe("logs_subscribe", "subId", { id, tail: TAIL }, {
      data: logs.lines,
      ended(error) {
        stopLogs = null;
        logs.note(error ? `[logs interrompidos: ${error}]` : "[fim dos logs]");
        if (!error) retryLogs = true;
        renderSoon();
      },
    });
  }

  function startStats() {
    stopStats?.();
    stopStats = subscribe("stats_subscribe", "subId", { id }, {
      data(s) {
        cpu.push(s.cpuPercent, `${s.cpuPercent.toFixed(1)}%`, 5);
        mem.push(s.memBytes, `${bytes(s.memBytes)} de ${bytes(s.memLimit)}`, 0);
        setText(net, `${bytes(s.netRx)} / ${bytes(s.netTx)}`);
      },
      ended() {
        stopStats = null;
        renderSoon();
      },
    });
  }

  // Num restart rápido o container nunca aparece parado na lista: o stream acaba e o estado
  // continua "running". Espera a lista se atualizar e, se ainda estiver rodando, reassina.
  function renderSoon() {
    if (!closed) setTimeout(render, 1000);
  }

  function render() {
    if (closed) return;
    const c = state.containers.find((x) => x.id === id);
    // Na bandeja ninguém vê logs nem stats: os streams param. O terminal continua.
    const isOnline = online() && state.visible;
    if (!c) {
      // Offline a lista fica como estava; se sumiu com o engine no ar, foi removido.
      if (online()) {
        toast("O container foi removido.", "info");
        show("containers");
      }
      return;
    }
    setText(title, c.name);
    setText(info, `${c.image} · ${c.status}`);
    updateButtons(buttons, c);
    terminal.button.disabled = !terminal.isOpen() && (!online() || c.state !== "running");
    // Quando o engine cai, quem encerra (e avisa na tela) é o forgetStreams.
    if (!state.visible) {
      stopLogs?.();
      stopLogs = null;
    }

    const running = isOnline && c.state === "running";
    // Abriu a tela, o engine voltou ou o container subiu de novo: assina outra vez.
    if (isOnline && (!wasOnline || (running && (!wasRunning || (retryLogs && !stopLogs))))) startLogs();
    if (running) retryLogs = retryLogs && !stopLogs;
    if (running && !stopStats) startStats();
    if (!running) {
      stopStats?.();
      stopStats = null;
      if (wasRunning) {
        cpu.clear();
        mem.clear();
        setText(net, "–");
      }
    }
    wasRunning = running;
    wasOnline = isOnline;
  }

  function close() {
    closed = true;
    terminal.close();
    stopLogs?.();
    stopStats?.();
  }
  return { node, render, close, back: () => show("containers") };
}
