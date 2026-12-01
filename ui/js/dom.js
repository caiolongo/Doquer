// @ts-check
// Dados do Docker só entram no DOM por aqui, sempre como texto.

/**
 * @param {string} tag
 * @param {Record<string, any>} [props]
 * @param {...(Node|string)} children
 * @returns {any}
 */
export function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "text") node.textContent = v;
    else if (k === "class") node.className = v;
    else if (k.startsWith("data-") || k.startsWith("aria-")) node.setAttribute(k, v);
    else /** @type {any} */ (node)[k] = v;
  }
  node.append(...children);
  return node;
}

/** Só toca no DOM quando o texto mudou. */
export function setText(node, text) {
  if (node.textContent !== text) node.textContent = text;
}

/**
 * Sincroniza os filhos de `parent` com `items`, por chave, sem recriar o que já existe.
 * @template T
 * @param {HTMLElement} parent
 * @param {T[]} items
 * @param {(item: T) => string} key
 * @param {(item: T) => HTMLElement} create
 * @param {(node: any, item: T) => void} update
 */
export function reconcile(parent, items, key, create, update) {
  const old = new Map([...parent.children].map((n) => [/** @type {HTMLElement} */ (n).dataset.key, n]));
  let next = parent.firstElementChild;
  for (const item of items) {
    const k = key(item);
    let node = /** @type {any} */ (old.get(k));
    old.delete(k);
    if (!node) {
      node = create(item);
      node.dataset.key = k;
    }
    update(node, item);
    if (node === next) next = next.nextElementSibling;
    else parent.insertBefore(node, next);
  }
  for (const node of old.values()) node.remove();
}

export function bytes(n) {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1000 && i < units.length - 1) {
    n /= 1000;
    i++;
  }
  return `${i ? n.toFixed(n < 10 ? 1 : 0) : n} ${units[i]}`;
}

const dateFormat = new Intl.DateTimeFormat("pt-BR", { dateStyle: "short", timeStyle: "short" });
export const date = (seconds) => dateFormat.format(new Date(seconds * 1000));

export const shortId = (id) => id.replace("sha256:", "").slice(0, 12);

export function toast(message, kind = "error") {
  const close = el("button", { type: "button", class: "btn", text: "Fechar" });
  const node = el("div", { class: `toast ${kind}` }, el("span", { text: String(message) }), close);
  close.addEventListener("click", () => node.remove());
  document.getElementById("toasts")?.append(node);
  setTimeout(() => node.remove(), 10_000);
}

/**
 * @param {{title: string, body: (Node|string)[], ok: string, force?: string, safe?: boolean}} options `safe`: nada se perde, então o botão não é vermelho
 * @returns {Promise<{force: boolean} | null>} null quando o usuário desistiu
 */
export function confirmDialog({ title, body, ok, force, safe }) {
  const dialog = /** @type {HTMLDialogElement} */ (document.getElementById("confirm"));
  const find = (selector) => /** @type {any} */ (dialog.querySelector(selector));
  find("#confirm-title").textContent = title;
  find("#confirm-body").replaceChildren(...body);
  find("button[value=ok]").textContent = ok;
  find("button[value=ok]").className = safe ? "btn primary" : "btn kill";
  find("#confirm-force").hidden = !force;
  find("#confirm-force span").textContent = force ?? "";
  const check = find("#confirm-force input");
  check.checked = false;
  dialog.returnValue = "cancel"; // Esc mantém o valor anterior
  dialog.showModal();
  return new Promise((resolve) =>
    dialog.addEventListener(
      "close",
      () => resolve(dialog.returnValue === "ok" ? { force: check.checked } : null),
      { once: true },
    ),
  );
}
