// @ts-check
import { hostSelect } from "../api.js";
import { el, reconcile, toast } from "../dom.js";
import { state, update } from "../store.js";

/** Só aparece quando há algum engine remoto cadastrado. @param {HTMLElement} root */
export function hostPicker(root) {
  const select = /** @type {HTMLSelectElement} */ (root.querySelector("select"));
  let switching = false;
  select.addEventListener("change", async () => {
    switching = true;
    render();
    try {
      update({ settings: await hostSelect(select.value) });
    } catch (error) {
      toast(String(error));
    }
    switching = false;
    render();
  });
  function render() {
    const names = ["local", ...(state.settings?.hosts.map((h) => h.name) ?? [])];
    root.hidden = names.length < 2;
    reconcile(select, names, (n) => n, (n) => el("option", { value: n, text: n === "local" ? "Esta máquina" : n }), () => {});
    // Com uma ação em andamento, trocar de engine faria o resto dela ser recusado.
    select.disabled = switching || state.busy.size > 0;
    if (!switching) select.value = state.host;
  }
  return { render };
}
