// @ts-check
import { autostart, autostartSet, registryLogin, registryLogout, setPreferences } from "../api.js";
import { confirmDialog, el, reconcile, setText, toast } from "../dom.js";
import { state, update } from "../store.js";

async function save(action) {
  try {
    update({ settings: await action() });
  } catch (error) {
    toast(String(error));
    update();
  }
}

export function settingsView() {
  const error = el("p", { class: "banner offline" });
  const theme = el("select", { "aria-label": "Tema" },
    ...[["system", "Seguir o sistema"], ["light", "Claro"], ["dark", "Escuro"]].map(([value, text]) => el("option", { value, text })));
  const tray = el("input", { type: "checkbox" });
  const startup = el("input", { type: "checkbox", disabled: true });
  const check = (input, title, help) =>
    el("label", { class: "option" }, input, el("span", {}, title, el("small", { class: "dim", text: help })));

  const host = el("input", { placeholder: "ghcr.io", "aria-label": "Registry", required: true, spellcheck: false });
  const user = el("input", { placeholder: "Usuário", "aria-label": "Usuário", required: true, spellcheck: false, autocomplete: "off" });
  const password = el("input", { type: "password", placeholder: "Senha ou token", "aria-label": "Senha ou token", required: true, autocomplete: "off" });
  const form = el("form", { class: "bar" }, host, user, password, el("button", { text: "Salvar" }));
  const registries = el("div");
  const path = el("code", { class: "dim" });

  const node = el("section", { class: "settings" },
    el("div", { class: "bar" }, el("h1", { text: "Configurações" })),
    error,
    el("label", { class: "option" }, el("span", { text: "Tema" }), theme),
    check(tray, "Fechar a janela deixa o Doquer na bandeja", "Desligado, fechar a janela encerra o app e para os containers."),
    check(startup, "Iniciar junto com o Windows", "Abre na bandeja e liga o engine no login."),
    el("h2", { text: "Registries privados" }),
    el("p", { class: "dim", text: "A senha fica no Gerenciador de Credenciais do Windows e só é usada ao baixar imagens desse registry. Ela é conferida no primeiro download. Docker Hub: docker.io" }),
    registries, form,
    el("p", { class: "dim" }, "Arquivo: ", path));

  const preferences = () => save(() => setPreferences(theme.value, tray.checked));
  theme.addEventListener("change", preferences);
  tray.addEventListener("change", preferences);
  startup.addEventListener("change", async () => {
    try {
      startup.checked = await autostartSet(startup.checked);
    } catch (e) {
      toast(String(e));
      startup.checked = await autostart();
    }
  });
  autostart().then((on) => {
    startup.checked = on;
    startup.disabled = false;
  });
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const secret = password.value;
    password.value = ""; // não fica na tela nem se der erro
    await save(async () => {
      const settings = await registryLogin(host.value.trim(), user.value.trim(), secret);
      host.value = user.value = "";
      return settings;
    });
  });
  registries.addEventListener("click", async (e) => {
    const name = e.target.closest("button[data-logout]")?.dataset.logout;
    if (!name) return;
    const answer = await confirmDialog({
      title: "Sair do registry?",
      body: [el("p", { text: `${name}: a senha será apagada do Gerenciador de Credenciais.` })],
      ok: "Sair",
    });
    if (answer) save(() => registryLogout(name));
  });

  function render() {
    const s = state.settings;
    if (!s) return;
    error.hidden = !s.error;
    if (s.error) setText(error, `O arquivo de configuração tem um erro e não será alterado. Corrija e reabra o app. ${s.error}`);
    theme.value = s.theme;
    tray.checked = s.closeToTray;
    setText(path, s.path);
    reconcile(registries, s.registries, (r) => r.host,
      (r) => el("div", { class: "bar" }, el("b", { text: r.host }), el("span", { class: "dim grow" }),
        el("button", { type: "button", class: "danger", text: "Sair", "data-logout": r.host })),
      (row, r) => setText(row.children[1], r.username));
  }
  return { node, render };
}
