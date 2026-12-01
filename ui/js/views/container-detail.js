// @ts-check
import { subscribe } from "../api.js";
import { bytes, el, setText, toast } from "../dom.js";
import { online, state } from "../store.js";
import { createConsole } from "./console.js";
import { actionButtons, handleActions, setStatus, updateButtons, updatePorts } from "./container-actions.js";
import { projectOf, title } from "./containers.js";
import { crumbs } from "./crumbs.js";
import { splitter } from "./splitter.js";

const SAMPLES = 60;
const NS = "http://www.w3.org/2000/svg";

/** @param {string} label @param {number} floor menor valor do topo da escala */
function spark(label, floor) {
  const value = el("b", { text: "–" });
  const chart = document.createElementNS(NS, "svg");
  chart.setAttribute("viewBox", "0 0 100 100");
  chart.setAttribute("preserveAspectRatio", "none");
  chart.setAttribute("aria-hidden", "true");
  const area = document.createElementNS(NS, "path");
  const line = document.createElementNS(NS, "path");
  area.setAttribute("class", "area");
  chart.append(area, line);
  /** @type {number[]} */
  const points = [];
  function draw() {
    const top = Math.max(floor, ...points) * 1.15 || 1;
    const x = (i) => ((SAMPLES - points.length + i) / (SAMPLES - 1)) * 100;
    const d = points.map((p, i) => `${i ? "L" : "M"}${x(i).toFixed(2)} ${(100 - (p / top) * 100).toFixed(2)}`).join("");
    line.setAttribute("d", d);
    area.setAttribute("d", points.length > 1 ? `${d}L100 100L${x(0).toFixed(2)} 100Z` : "");
  }
  return {
    node: el("div", { class: "stat" }, el("span", { class: "dim", text: label }), value, chart),
    push(n, text) {
      setText(value, text);
      points.push(n);
      if (points.length > SAMPLES) points.shift();
      draw();
    },
    clear() {
      points.length = 0;
      setText(value, "–");
      draw();
    },
  };
}

export function containerDetailView(show, id) {
  const first = state.containers.find((c) => c.id === id);
  const project = first ? projectOf(first) : "";
  const name = el("h1", { class: "clip", tabIndex: -1 });
  const status = el("span");
  const image = el("span", { class: "pill" });
  const ports = el("span", { class: "ports" });
  const acts = el("div", { class: "acts" }, ...actionButtons(id));
  const cpu = spark("CPU", 5);
  const mem = spark("Memória", 0);
  const net = el("b", { text: "–" });
  const panel = el("section", { class: "panel detail" },
    crumbs(["Projetos", () => show("containers", undefined, null)], [title(project), () => show("project", project, null)]),
    el("div", { class: "head" }, el("div", { class: "grow" }, name, el("div", { class: "row tags" }, status, image, ports)), acts),
    el("div", { class: "stats" }, cpu.node, mem.node),
    el("div", { class: "net" }, el("span", { class: "dim", text: "Rede, recebido e enviado" }), net));
  const output = createConsole(() => render());
  const node = el("section", { class: "stack" }, panel, splitter(panel), output.node);

  handleActions(node, () => closed || show("project", project));

  let closed = false;
  /** @type {null | (() => void)} */
  let stopStats = null;
  let wasRunning = false;

  function startStats() {
    stopStats = subscribe("stats_subscribe", "subId", { id }, {
      data(s) {
        cpu.push(s.cpuPercent, `${s.cpuPercent.toFixed(1)}%`);
        mem.push(s.memBytes, `${bytes(s.memBytes)} de ${bytes(s.memLimit)}`);
        setText(net, `${bytes(s.netRx)} / ${bytes(s.netTx)}`);
      },
      ended() {
        stopStats = null;
        setTimeout(render, 1000);
      },
    });
  }

  function render() {
    if (closed) return;
    const c = state.containers.find((x) => x.id === id);
    if (!c) {
      // Offline a lista fica como estava; se sumiu com o engine no ar, foi removido.
      if (online()) {
        toast("O container foi removido.", "info");
        show("project", project);
      }
      return;
    }
    setText(name, c.name);
    name.title = c.name;
    setStatus(status, c);
    setText(image, c.image);
    image.title = c.image;
    updatePorts(ports, c);
    updateButtons(acts, c);
    output.render([c]);

    const running = online() && state.visible && c.state === "running";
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
  }

  function close() {
    closed = true;
    output.close();
    stopStats?.();
  }
  return { node, render, close, back: () => output.shrink() || show("project", project, null), project, id };
}
