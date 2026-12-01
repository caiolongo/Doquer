// @ts-check
/** @typedef {{host: string, status: any, retryAt: number, containers: any[], images: any[], volumes: any[], networks: any[], projects: any[], settings: any, visible: boolean, busy: Set<string>}} State */

/** @type {State} */
export const state = {
  host: "local",
  status: { kind: "connecting" },
  retryAt: 0,
  containers: [],
  images: [],
  volumes: [],
  networks: [],
  projects: [],
  settings: null,
  visible: true, // falso com a janela na bandeja
  busy: new Set(),
};

const subscribers = new Set();

/** @param {() => void} fn */
export function watch(fn) {
  subscribers.add(fn);
}

/** @param {Partial<State>} [change] */
export function update(change = {}) {
  Object.assign(state, change);
  for (const fn of subscribers) fn();
}

export const online = () => state.status.kind === "online";

/** Roda uma ação com o item marcado como ocupado (botões desabilitados). */
export async function whileBusy(id, action) {
  if (state.busy.has(id)) return;
  state.busy.add(id);
  update();
  try {
    return await action();
  } finally {
    state.busy.delete(id);
    update();
  }
}
