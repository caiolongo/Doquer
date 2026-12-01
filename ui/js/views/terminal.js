// @ts-check
import { subscribe, terminalAck, terminalInput, terminalResize } from "../api.js";
import { el } from "../dom.js";

/** @type {Promise<any> | undefined} */
let library;

/** O xterm só é carregado quando alguém abre um terminal. */
function load() {
  library ??= (async () => {
    const css = el("link", { rel: "stylesheet", href: "vendor/xterm/xterm.css" });
    document.head.append(css);
    const [{ Terminal }, { FitAddon }] = await Promise.all([
      import("../../vendor/xterm/xterm.mjs"),
      import("../../vendor/xterm/addon-fit.mjs"),
    ]);
    allowXtermStyles();
    return { Terminal, FitAddon };
  })();
  return library;
}

/**
 * O xterm cria <style> e usa setAttribute("style"), que a CSP bloqueia. Em vez de liberar
 * 'unsafe-inline', os dois passam pelo CSSOM, que a CSP permite. Vale só para o que está
 * sendo criado pelo xterm: o resto da UI não usa nenhum dos dois.
 */
function allowXtermStyles() {
  const createElement = document.createElement;
  document.createElement = /** @type {any} */ (
    function (tag, options) {
      const isStyle = String(tag).toLowerCase() === "style";
      // Nem um <style> vazio passa pela CSP; um <template> ocupa o lugar dele.
      const node = createElement.call(document, isStyle ? "template" : tag, options);
      if (isStyle) {
        const sheet = new CSSStyleSheet();
        document.adoptedStyleSheets.push(sheet);
        Object.defineProperty(node, "textContent", {
          get: () => "",
          set: (text) => sheet.replaceSync(text),
        });
        node.remove = () => {
          document.adoptedStyleSheets = document.adoptedStyleSheets.filter((s) => s !== sheet);
          Element.prototype.remove.call(node);
        };
      }
      return node;
    }
  );
  const setAttribute = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (name, value) {
    if (name === "style" && this instanceof HTMLElement) this.style.cssText = value;
    else setAttribute.call(this, name, value);
  };
}

const THEME = { background: "#1d1c1b", foreground: "#e9e7e2", cursor: "#a5bbff", selectionBackground: "#3d4d85" };

/** @param {string} id container */
export async function openTerminal(id, host, onEnd) {
  const { Terminal, FitAddon } = await load();
  // O xterm mede a letra ao abrir: com a fonte ainda por carregar, as colunas sairiam erradas.
  // Mas o terminal não pode depender dela para abrir.
  await Promise.race([document.fonts.load('13px "Cascadia Code"').catch(() => {}), new Promise((r) => setTimeout(r, 1000))]);
  const term = new Terminal({
    fontFamily: '"Cascadia Code", Consolas, monospace',
    fontSize: 13,
    theme: THEME,
    minimumContrastRatio: 4.5,
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
  term.open(host);
  fit.fit();

  let ended = false;
  let pending = "";
  let sending = false;
  /** @type {Promise<void>} */
  let opened = Promise.resolve();
  /** @type {number} */
  let subId = 0;
  const unsubscribe = subscribe("terminal_open", "subId", { id, cols: term.cols, rows: term.rows }, {
    started(n, done) {
      subId = n;
      opened = done;
    },
    // Só confirma depois de desenhar: é o que segura um programa que despeja saída.
    data: (p) => term.write(p.text, () => terminalAck(p.subId, p.size)),
    ended(error) {
      ended = true;
      term.write(`\r\n[${error ? `terminal encerrado: ${clean(error)}` : "terminal encerrado"}]\r\n`);
      onEnd();
    },
  });

  // Um envio por vez, e só depois que o terminal abriu: chamadas simultâneas poderiam chegar
  // fora de ordem, e antes da abertura se perderiam. O que for digitado no meio vai junto.
  async function flush() {
    sending = true;
    await opened;
    while (pending && !ended) {
      let end = Math.min(pending.length, 100_000);
      // Nunca parte um par substituto; uma metade solta espera a outra.
      const last = pending.charCodeAt(end - 1);
      if (last >= 0xd800 && last <= 0xdbff) end--;
      if (!end) break;
      const text = pending.slice(0, end);
      pending = pending.slice(end);
      await terminalInput(subId, text.toWellFormed()).catch((e) => term.write(`\r\n[${clean(String(e))}]\r\n`));
    }
    sending = false;
  }
  term.onData((data) => {
    if (ended) return;
    pending += data;
    if (!sending) flush();
  });
  term.onResize(({ cols, rows }) => {
    if (!ended) terminalResize(subId, cols, rows).catch(() => {});
  });
  const observer = new ResizeObserver(() => host.clientHeight > 0 && fit.fit());
  observer.observe(host);
  term.focus();

  return {
    focus: () => term.focus(),
    close() {
      observer.disconnect();
      unsubscribe();
      term.dispose();
    },
  };
}

/** Mensagem de erro sem caracteres que o terminal interpretaria. */
const clean = (text) => text.replace(/[\u0000-\u001f\u007f-\u009f]/g, " ");
