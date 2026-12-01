// @ts-check
import { on, updateCheck, updateEnabled, updateInstall } from "../api.js";
import { confirmDialog, el, setText, toast } from "../dom.js";
import { state } from "../store.js";

/** Ao abrir, só avisa. */
export async function checkAtStart() {
  if (!state.settings?.checkUpdates || !(await updateEnabled())) return;
  const info = await updateCheck().catch(() => null); // sem internet não é erro
  if (info?.version) toast(`Há uma versão nova do Doquer: ${info.version}. Veja em Configurações.`, "info");
}

export function updatesPanel() {
  const text = el("span", { class: "grow dim" });
  const button = el("button", { type: "button", class: "btn", text: "Procurar atualização", disabled: true });
  const node = el("div", { class: "bar" }, text, button);
  updateEnabled().then((enabled) => {
    button.disabled = !enabled;
    if (!enabled) setText(text, "Este build não recebe atualizações.");
  });

  async function check() {
    setText(text, "Procurando…");
    const info = await updateCheck();
    if (!info.version) return setText(text, `Versão ${info.current}: é a mais recente.`);
    setText(text, `Versão ${info.version} disponível (atual: ${info.current}).`);
    const answer = await confirmDialog({
      title: `Instalar a versão ${info.version}?`,
      body: [
        ...(info.notes ? [el("p", { text: info.notes })] : []),
        el("p", { text: "O Doquer será fechado e os containers desta máquina vão parar." }),
      ],
      ok: "Baixar e instalar",
    });
    if (!answer) return;
    const stop = await on("update://progress", (p) => setText(text, `Baixando… ${p}%`));
    try {
      await updateInstall();
    } finally {
      stop();
    }
  }
  button.addEventListener("click", async () => {
    button.disabled = true;
    await check().catch((error) => {
      setText(text, "");
      toast(`Atualização: ${error}`);
    });
    button.disabled = false;
  });
  return node;
}
