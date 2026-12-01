// @ts-check
const { invoke } = /** @type {any} */ (window).__TAURI__.core;
const { listen } = /** @type {any} */ (window).__TAURI__.event;

export const attach = () => invoke("attach");
export const engineReconnect = () => invoke("engine_reconnect");
export const containerAction = {
  start: (id) => invoke("container_start", { id }),
  stop: (id) => invoke("container_stop", { id }),
  restart: (id) => invoke("container_restart", { id }),
  remove: (id, force) => invoke("container_remove", { id, force }),
};
// O host é o que a tela mostrava quando o usuário decidiu; se mudou, o Rust recusa.
export const imageRemove = (host, id, force) => invoke("image_remove", { host, id, force });
export const imagesPrune = (host) => invoke("images_prune", { host });

export const containerInspect = (id, reveal) => invoke("container_inspect", { id, reveal });
export const volumeRemove = (host, name) => invoke("volume_remove", { host, name });
export const networkRemove = (id) => invoke("network_remove", { id });
export const compose = (host, name, action) => invoke("compose", { host, name, action });

export const projectForget = (host, name) => invoke("project_forget", { host, name });
export const engineSetup = () => invoke("engine_setup");
export const engineStart = () => invoke("engine_start");
export const settingsGet = () => invoke("settings_get");
export const setPreferences = (preferences) => invoke("set_preferences", preferences);
export const hostSelect = (name) => invoke("host_select", { name });
export const hostAdd = (name, url) => invoke("host_add", { name, url });
export const hostRemove = (name) => invoke("host_remove", { name });
/** @param {"drag" | "minimize" | "maximize" | "close"} action */
export const windowAction = (action) => invoke("window_action", { action });
export const updateEnabled = () => invoke("update_enabled");
export const updateCheck = () => invoke("update_check");
export const updateInstall = () => invoke("update_install");
export const setFavorite = (name, favorite) => invoke("set_favorite", { name, favorite });
export const registryLogin = (host, username, password) => invoke("registry_login", { host, username, password });
export const registryLogout = (host) => invoke("registry_logout", { host });
export const autostart = () => invoke("autostart_get");
export const autostartSet = (on) => invoke("autostart_set", { on });
export const terminalInput = (subId, data) => invoke("terminal_input", { subId, data });
export const terminalResize = (subId, cols, rows) => invoke("terminal_resize", { subId, cols, rows });
export const terminalAck = (subId, bytes) => invoke("terminal_ack", { subId, bytes });

export const on = (event, fn) => listen(event, (e) => fn(e.payload));

// O id nasce aqui, e não na resposta do Rust, para nenhum evento chegar antes dele.
let lastId = 0;
/** @type {Map<number, Record<string, (payload: any) => void>>} */
const streams = new Map();

/**
 * @param {string} command
 * @param {string} idName nome do parâmetro do id no comando
 * @param {object} args
 * @param {{data: (p: any) => void, started?: (id: number, done: Promise<void>) => void, ended?: (error: string|null) => void}} handlers
 * @returns {() => void} cancela o stream
 */
export function subscribe(command, idName, args, { data, ended, started: onId }) {
  const id = ++lastId;
  streams.set(id, { data, ended: (p) => ended?.(p.error) });
  const started = invoke(command, { ...args, [idName]: id }).catch((error) => {
    const stream = streams.get(id);
    streams.delete(id);
    stream?.ended({ error: String(error) });
  });
  onId?.(id, started);
  return () => {
    // Só cancela depois de assinar; na ordem inversa, o stream ficaria vivo.
    if (streams.delete(id)) started.then(() => invoke("stream_unsubscribe", { subId: id }));
  };
}

/** Esquece todos os streams: o engine caiu e o Rust já os cancelou. */
export function forgetStreams(reason) {
  const all = [...streams.values()];
  streams.clear();
  for (const s of all) s.ended({ error: reason });
}

export async function listenStreams() {
  await Promise.all([
    on("logs://line", (p) => streams.get(p.subId)?.data(p)),
    on("terminal://data", (p) => streams.get(p.subId)?.data(p)),
    on("stats://sample", (p) => streams.get(p.subId)?.data(p)),
    on("pull://progress", (p) => streams.get(p.pullId)?.data(p)),
    on("stream://ended", (p) => {
      const stream = streams.get(p.subId);
      streams.delete(p.subId);
      stream?.ended(p);
    }),
  ]);
}
