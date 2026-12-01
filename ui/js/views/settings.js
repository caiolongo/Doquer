// @ts-check
import { autostart, autostartSet, hostAdd, hostRemove, registryLogin, registryLogout, setPreferences } from "../api.js";
import { confirmDialog, el, reconcile, setText, toast } from "../dom.js";
import { state, update } from "../store.js";
import { updatesPanel } from "./updates.js";

async function save(action) {
  try {
    update({ settings: await action() });
  } catch (error) {
    toast(String(error));
    update();
  }
}

export function settingsView() {
  const error = el("p", { class: "error" });
  const tray = el("input", { type: "checkbox" });
  const updates = el("input", { type: "checkbox" });
  const startup = el("input", { type: "checkbox", disabled: true });
  const check = (input, title, help) =>
    el("label", { class: "opt" }, el("span", { class: "grow" }, title, el("small", { text: help })), input);

  const host = el("input", { class: "field", placeholder: "ghcr.io", "aria-label": "Registry", required: true, spellcheck: false });
  const user = el("input", { class: "field", placeholder: "Usuário", "aria-label": "Usuário", required: true, spellcheck: false, autocomplete: "off" });
  const password = el("input", { class: "field", type: "password", placeholder: "Senha ou token", "aria-label": "Senha ou token", required: true, autocomplete: "off" });
  const form = el("form", { class: "bar" }, host, user, password, el("button", { class: "btn", text: "Salvar" }));
  const registries = el("div");
  const hostName = el("input", { class: "field", placeholder: "servidor", "aria-label": "Nome do engine", required: true, spellcheck: false });
  const hostUrl = el("input", { class: "field", placeholder: "ssh://usuario@servidor", "aria-label": "Endereço", required: true, spellcheck: false });
  const hostForm = el("form", { class: "bar" }, hostName, hostUrl, el("button", { class: "btn", text: "Adicionar" }));
  const hosts = el("div");
  const path = el("code", { class: "dim" });

  const node = el("section", { class: "panel full" },
    el("div", { class: "head top" }, el("h1", { class: "grow", tabIndex: -1, text: "Configurações" })),
    el("div", { class: "list scroll" }, el("div", { class: "set" }, error,
    check(tray, "Fechar a janela deixa o Doquer na bandeja", "Desligado, fechar a janela encerra o app e para os containers."),
    check(startup, "Iniciar junto com o Windows", "Abre na bandeja e liga o engine no login."),
    check(updates, "Procurar versão nova ao abrir", "Só avisa. Instalar depende de você."),
    updatesPanel(),
    el("h2", { text: "Engines remotos" }),
    el("p", { class: "dim", text: "Por SSH, com a chave e os servidores conhecidos do OpenSSH do Windows. Antes, conecte uma vez pelo terminal para aceitar o servidor. Quem controla o Docker de um servidor controla o servidor." }),
    hosts, hostForm,
    el("h2", { text: "Registries privados" }),
    el("p", { class: "dim", text: "A senha fica no Gerenciador de Credenciais do Windows e só é usada ao baixar imagens desse registry. Ela é conferida no primeiro download. Docker Hub: docker.io" }),
    registries, form,
    el("p", { class: "dim" }, "Arquivo: ", path))));

  // O app só tem o modo escuro; o tema guardado segue como está, para o config.toml continuar válido.
  const preferences = () => save(() =>
      setPreferences({ theme: state.settings.theme, closeToTray: tray.checked, checkUpdates: updates.checked }));
  tray.addEventListener("change", preferences);
  updates.addEventListener("change", preferences);
  hostForm.addEventListener("submit", (e) => {
    e.preventDefault();
    save(async () => {
      const settings = await hostAdd(hostName.value.trim(), hostUrl.value.trim());
      hostName.value = hostUrl.value = "";
      return settings;
    });
  });
  hosts.addEventListener("click", async (e) => {
    const name = e.target.closest("button[data-host]")?.dataset.host;
    if (!name) return;
    const answer = await confirmDialog({
      title: "Remover engine da lista?",
      body: [el("p", { text: `${name}: nada é alterado no servidor.` })],
      ok: "Remover",
    });
    if (answer) save(() => hostRemove(name));
  });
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
    tray.checked = s.closeToTray;
    updates.checked = s.checkUpdates;
    reconcile(hosts, s.hosts, (h) => h.name,
      (h) => el("div", { class: "bar" }, el("b", { class: "clip", text: h.name }), el("span", { class: "dim clip" }),
        el("button", { type: "button", class: "btn danger", text: "Remover", "data-host": h.name })),
      (row, h) => setText(row.children[1], h.url));
    setText(path, s.path);
    reconcile(registries, s.registries, (r) => r.host,
      (r) => el("div", { class: "bar" }, el("b", { class: "clip", text: r.host }), el("span", { class: "dim clip" }),
        el("button", { type: "button", class: "btn danger", text: "Sair", "data-logout": r.host })),
      (row, r) => setText(row.children[1], r.username));
  }
  return { node, render };
}
