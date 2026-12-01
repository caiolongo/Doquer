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
export const imageRemove = (id, force) => invoke("image_remove", { id, force });
export const imagesPrune = () => invoke("images_prune");

export const containerInspect = (id, reveal) => invoke("container_inspect", { id, reveal });
export const volumeRemove = (name) => invoke("volume_remove", { name });
export const networkRemove = (id) => invoke("network_remove", { id });
export const compose = (name, action) => invoke("compose", { name, action });

export const on = (event, fn) => listen(event, (e) => fn(e.payload));

// O id nasce aqui, e não na resposta do Rust, para nenhum evento chegar antes dele.
let lastId = 0;
/** @type {Map<number, Record<string, (payload: any) => void>>} */
const streams = new Map();

/**
 * @param {string} command
 * @param {string} idName nome do parâmetro do id no comando
 * @param {object} args
 * @param {{data: (p: any) => void, ended?: (error: string|null) => void}} handlers
 * @returns {() => void} cancela o stream
 */
export function subscribe(command, idName, args, { data, ended }) {
  const id = ++lastId;
  streams.set(id, { data, ended: (p) => ended?.(p.error) });
  const started = invoke(command, { ...args, [idName]: id }).catch((error) => {
    const stream = streams.get(id);
    streams.delete(id);
    stream?.ended({ error: String(error) });
  });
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
    on("stats://sample", (p) => streams.get(p.subId)?.data(p)),
    on("pull://progress", (p) => streams.get(p.pullId)?.data(p)),
    on("stream://ended", (p) => {
      const stream = streams.get(p.subId);
      streams.delete(p.subId);
      stream?.ended(p);
    }),
  ]);
}
