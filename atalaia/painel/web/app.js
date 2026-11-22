/* Atalaia — interface do painel do professor (visual de programa do Windows XP).
 *
 * Analogia: este arquivo é o "quadro de avisos" da torre. Ele não decide nada:
 * recebe do servidor (por WebSocket) o retrato da sala e cada novidade, e apenas
 * desenha. Todo texto vindo das máquinas entra na página como TEXTO (nunca como
 * HTML), para que um nome de programa malicioso não consiga injetar código aqui.
 */
"use strict";

// --- Estado em memória (espelho do que o servidor mandou) ---------------------
const estado = { sessao: null, maquinas: new Map(), eventos: [], politica: null, pareamento: null, versao: "" };
let diferencaRelogio = 0;                       // relógio do painel − relógio deste navegador (s)
const agora = () => Date.now() / 1000 + diferencaRelogio;
const tela = { filtroSala: "todas", filtroFeed: "alerta", maquinaAberta: null, som: lerPreferencia("som", "1") === "1", processos: {},
  emAndamento: new Set() };     // "máquina:ação" pedidas e ainda sem resposta (sobrevivem ao redesenho da janela)
const PESO = { info: 0, aviso: 1, alerta: 2 };
const ROTULO = { normal: "Normal", alerta: "Em alerta", desconectada: "Desconectada" };
const ICONE = { alerta: "ic-erro", aviso: "ic-aviso", info: "ic-info" };
const CATEGORIAS_PROCESSO = { ia: "Assistentes de IA", navegador: "Navegadores", mensagem: "Mensagens",
  vm: "Máquinas virtuais", remoto: "Acesso remoto", outros: "Outros programas" };
const CATEGORIAS_DOMINIO = { ia: "Serviços de IA", mensagem: "Mensagens", outros: "Outros sites" };

const $ = (id) => document.getElementById(id);
let contadorId = 0;

/** Cria um elemento: h("div", {class: "x", onclick: fn}, "texto", outroElemento). */
function h(tag, atributos, ...filhos) {
  const el = document.createElement(tag);
  for (const [chave, valor] of Object.entries(atributos || {})) {
    if (valor === false || valor == null) continue;
    if (chave.startsWith("on")) el.addEventListener(chave.slice(2), valor);
    else if (chave === "class") el.className = valor;
    else if (chave === "value") el.value = valor;
    else if (chave === "checked") el.checked = !!valor;
    else el.setAttribute(chave, valor === true ? "" : valor);
  }
  for (const filho of filhos.flat()) {
    if (filho == null || filho === false) continue;
    el.append(filho.nodeType ? filho : document.createTextNode(String(filho)));   // texto puro
  }
  return el;
}

// Desenho do computador (fixo, sem dados de fora): a cor da tela vem do CSS conforme a situação.
const moldePc = document.createElement("template");
moldePc.innerHTML = `<svg class="pc" viewBox="0 0 48 48" aria-hidden="true">
  <rect x="5" y="6" width="38" height="27" rx="2" fill="#ece9d8" stroke="#3b3b3b"/>
  <rect class="tela" x="9" y="10" width="30" height="19"/>
  <path d="M9 10h30v6c-9 0-17 3-30 9z" fill="#fff" opacity=".22"/>
  <rect x="20" y="33" width="8" height="5" fill="#c9c5b2" stroke="#3b3b3b"/>
  <rect x="12" y="38" width="24" height="5" rx="1" fill="#ece9d8" stroke="#3b3b3b"/>
  <rect x="31" y="40" width="3" height="1.4" fill="#2a9d4a"/></svg>`;
const iconePc = () => moldePc.content.firstChild.cloneNode(true);
const icone = (classe) => h("i", { class: `ic ${classe}` });

function lerPreferencia(chave, padrao) {
  try { return localStorage.getItem("atalaia-" + chave) ?? padrao; } catch { return padrao; }
}
function gravarPreferencia(chave, valor) {
  try { localStorage.setItem("atalaia-" + chave, valor); } catch { /* sem armazenamento: segue */ }
}

const hora = (ts) => new Date(ts * 1000).toLocaleTimeString("pt-BR");
const dataHora = (ts) => new Date(ts * 1000).toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" });
const nomeMaquina = (m) => (m ? (m.apelido || m.hostname) : "Painel");
const ordemNatural = new Intl.Collator("pt-BR", { numeric: true, sensitivity: "base" });
const ordenadas = () => [...estado.maquinas.values()].sort((a, b) => ordemNatural.compare(nomeMaquina(a), nomeMaquina(b)));

function duracao(segundos) {
  const s = Math.max(0, Math.floor(segundos));
  const p = (n) => String(n).padStart(2, "0");
  return `${p(Math.floor(s / 3600))}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}`;
}

async function api(metodo, caminho, corpo) {
  const resposta = await fetch(caminho, {
    method: metodo,
    headers: { "X-Atalaia": "1", ...(corpo ? { "Content-Type": "application/json" } : {}) },
    body: corpo ? JSON.stringify(corpo) : undefined,
  });
  const dados = await resposta.json().catch(() => ({}));
  if (!resposta.ok) throw new Error(dados.erro || `erro ${resposta.status}`);
  return dados;
}

/** Executa a ação com o botão travado ("Aguarde..."): evita o duplo clique e mostra que algo acontece. */
async function ocupado(botao, tarefa) {
  if (botao.disabled) return;
  const rotulo = botao.textContent;
  botao.disabled = true;
  botao.textContent = "Aguarde...";
  document.body.classList.add("esperando");
  try { return await tarefa(); } finally {
    document.body.classList.remove("esperando");
    if (botao.isConnected) { botao.disabled = false; botao.textContent = rotulo; }
  }
}
const emAlertaAgora = () => [...estado.maquinas.values()].filter((m) => m.situacao === "alerta").length;

// --- Ligação ao vivo com o servidor ---------------------------------------------
let conectado = false;
function conectar() {
  const ws = new WebSocket(`ws://${location.host}/ws`);
  ws.onopen = () => { conectado = true; desenharStatus(); };
  ws.onmessage = (mensagem) => receber(JSON.parse(mensagem.data));
  ws.onclose = () => { conectado = false; desenharStatus(); setTimeout(conectar, 1500); };
}

function receber(m) {
  if (m.t === "estado") {
    Object.assign(estado, { sessao: m.estado.sessao, eventos: m.estado.eventos, politica: m.estado.politica,
      pareamento: m.estado.pareamento, versao: m.estado.versao });
    if (typeof m.estado.agora === "number") diferencaRelogio = m.estado.agora - Date.now() / 1000;
    estado.maquinas = new Map(m.estado.maquinas.map((x) => [x.id, x]));
    desenharTudo();
  } else if (m.t === "maquina" || m.t === "vistos") {
    estado.maquinas.set(m.maquina.id, m.maquina);
    if (m.t === "vistos") estado.eventos.forEach((e) => { if (e.maquina_id === m.maquina.id && !e.visto) e.visto = Date.now() / 1000; });
    desenharBarra(); desenharSala(); desenharStatus();
    if (m.t === "vistos") desenharFeed();
    if (tela.maquinaAberta === m.maquina.id) desenharJanelaMaquina();
  } else if (m.t === "evento") {
    estado.eventos.push(m.evento);
    if (estado.eventos.length > 3000) estado.eventos.splice(0, 500);
    if (m.maquina) estado.maquinas.set(m.maquina.id, m.maquina);
    const alerta = m.evento.gravidade === "alerta";
    desenharBarra(); desenharSala(alerta ? m.evento.maquina_id : null); desenharStatus(); acrescentarAoFeed(m.evento);
    if (tela.maquinaAberta === m.evento.maquina_id) desenharJanelaMaquina();
    if (alerta) { tocarAlerta(); mostrarBalao(m.evento); }
  }
}

// --- Som -----------------------------------------------------------------------------
let audio = null;
function tocarAlerta() {
  if (!tela.som) return;
  try {
    audio = audio || new (window.AudioContext || window.webkitAudioContext)();
    for (const [inicio, tom] of [[0, 880], [0.16, 660]]) {      // dois bipes curtos
      const osc = audio.createOscillator(), ganho = audio.createGain();
      osc.frequency.value = tom; osc.type = "square";
      ganho.gain.setValueAtTime(0.0001, audio.currentTime + inicio);
      ganho.gain.exponentialRampToValueAtTime(0.08, audio.currentTime + inicio + 0.02);
      ganho.gain.exponentialRampToValueAtTime(0.0001, audio.currentTime + inicio + 0.14);
      osc.connect(ganho).connect(audio.destination);
      osc.start(audio.currentTime + inicio); osc.stop(audio.currentTime + inicio + 0.15);
    }
  } catch { /* navegador sem áudio: só o visual */ }
}

// --- Balão de notificação -----------------------------------------------------------
let relogioBalao = null;
function mostrarBalao(e) {
  const maquina = estado.maquinas.get(e.maquina_id);
  if (!maquina || tela.maquinaAberta === e.maquina_id) return;
  const balao = $("balao");
  balao.replaceChildren(
    h("div", { class: "titulo" }, icone("ic-erro"), `${nomeMaquina(maquina)}${nomeAluno(maquina)}`,
      h("span", { class: "fechar", onclick: (ev) => { ev.stopPropagation(); balao.hidden = true; } }, "×")),
    h("div", {}, e.descricao));
  balao.onclick = () => { balao.hidden = true; abrirMaquina(e.maquina_id); };
  balao.hidden = false;
  clearTimeout(relogioBalao);
  relogioBalao = setTimeout(() => { balao.hidden = true; }, 7000);
}

// --- Desenho -----------------------------------------------------------------------------
function desenharTudo() { desenharBarra(); desenharSala(); desenharFeed(); desenharStatus(); desenharJanelaMaquina(); }

function desenharBarra() {
  const s = estado.sessao;
  const botao = $("btn-sessao");
  botao.replaceChildren(icone(s ? "ic-parar" : "ic-iniciar"), h("span", {}, s ? "Encerrar avaliação" : "Iniciar avaliação"));
  $("sessao-info").replaceChildren(...(s
    ? [h("span", { class: "gravando", title: "Monitorando" }), h("b", {}, s.nome), h("span", { class: "relogio", id: "relogio" }, duracao(agora() - s.inicio))]
    : [h("span", {}, "Nenhuma avaliação em andamento")]));
  const emAlerta = [...estado.maquinas.values()].filter((m) => m.situacao === "alerta").length;
  document.title = (emAlerta ? `(${emAlerta}) ` : "") + "Atalaia — Painel do Professor";
}

function desenharStatus() {
  const maquinas = [...estado.maquinas.values()];
  const conta = (s) => maquinas.filter((m) => m.situacao === s).length;
  const emAlerta = conta("alerta");
  const campo = (classe, ...filhos) => h("p", { class: "status-bar-field " + classe }, ...filhos);
  $("barra-status").replaceChildren(
    campo("largo", !conectado ? "Sem contato com o painel. Tentando reconectar..."
      : estado.sessao ? `Monitorando: ${estado.sessao.nome}${estado.sessao.turma ? " — " + estado.sessao.turma : ""}`
        : "Pronto. Os agentes não coletam nada fora de uma avaliação."),
    campo("", h("span", { class: "bolinha" }), `${conta("normal")} normais`),
    campo(emAlerta ? "destaque" : "", h("span", { class: "bolinha alerta" }), `${emAlerta} em alerta`),
    campo("", h("span", { class: "bolinha fora" }), `${conta("desconectada")} desconectadas`),
    campo("", `Atalaia ${estado.versao} · rede local`));
  // Rótulos das abas com a contagem, como no Explorer.
  const [todas, alerta, fora] = $("filtro-sala").children;
  todas.textContent = `Todas as máquinas (${maquinas.length})`;
  alerta.textContent = `Em alerta (${emAlerta})`;
  fora.textContent = `Desconectadas (${conta("desconectada")})`;
}

function desenharSala(tremer) {
  const maquinas = ordenadas();
  $("sala-vazia").hidden = maquinas.length > 0;
  const visiveis = maquinas.filter((m) => tela.filtroSala === "todas" || m.situacao === tela.filtroSala);
  $("grade").replaceChildren(...visiveis.map((m) => {
    const p = m.participante || {};
    const quem = p.nome || p.usuario_so || p.matricula;
    let ultimo = m.ultimo_evento ? m.ultimo_evento.descricao : (estado.sessao ? "Sem ocorrências" : "Pronta");
    if (m.situacao === "alerta" && m.ultimo_alerta) ultimo = m.ultimo_alerta.descricao;   // o motivo do alerta fica à vista
    if (m.situacao === "desconectada") ultimo = m.caiu_em ? `Sem contato desde ${hora(m.caiu_em)}` : "Ainda não conectou";
    const abrir = () => abrirMaquina(m.id);
    return h("div", { class: `maquina ${m.situacao}${tremer === m.id ? " tremer" : ""}${tela.maquinaAberta === m.id ? " aberta" : ""}`,
      role: "button", tabindex: 0, title: `${nomeMaquina(m)} — ${ROTULO[m.situacao]}\n${ultimo}`,
      onclick: abrir, onkeydown: (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); abrir(); } } },
      iconePc(),
      h("b", {}, nomeMaquina(m) + (m.alertas_pendentes ? ` (${m.alertas_pendentes})` : "")),
      h("span", {}, quem ? (p.nome && p.matricula ? `${p.nome}` : quem) : "não identificado"),
      h("small", {}, ultimo));
  }));
}

const nomeAluno = (m) => (m && m.participante && (m.participante.nome || m.participante.matricula)
  ? ` — ${m.participante.nome || m.participante.matricula}` : "");
const passaFiltro = (e) => PESO[e.gravidade] >= PESO[tela.filtroFeed];

function linhaEvento(e, comMaquina) {
  const maquina = estado.maquinas.get(e.maquina_id);
  const descricao = h("td", {}, e.descricao);
  if (e.detalhes && e.detalhes.captura) {
    const url = `/api/capturas/${encodeURIComponent(e.detalhes.captura)}`;
    descricao.append(h("img", { class: "captura", src: url, alt: "Captura de tela", loading: "lazy",
      onclick: (ev) => { ev.stopPropagation(); janelaImagem(url, nomeMaquina(maquina), e.ts); } }));
  }
  const clicavel = comMaquina && maquina;
  return h("tr", { class: `${e.gravidade}${e.visto ? " visto" : ""}${clicavel ? " clicavel" : ""}`,
    onclick: clicavel ? () => abrirMaquina(e.maquina_id) : null },
    h("td", {}, icone(ICONE[e.gravidade])), h("td", { class: "hora" }, hora(e.ts)),
    comMaquina ? h("td", { class: "maq", title: nomeMaquina(maquina) + nomeAluno(maquina) }, nomeMaquina(maquina)) : null,
    descricao);
}

function desenharFeed() {
  const linhas = estado.eventos.filter(passaFiltro).slice(-300).reverse().map((e) => linhaEvento(e, true));
  $("feed").replaceChildren(...linhas);
  $("feed-vazio").hidden = linhas.length > 0;
}

function acrescentarAoFeed(e) {
  if (!passaFiltro(e)) return;
  const linha = linhaEvento(e, true);
  linha.classList.add("entrando");
  $("feed").prepend(linha);
  $("feed-vazio").hidden = true;
  while ($("feed").children.length > 300) $("feed").lastChild.remove();
}

// --- Janelas (caixas de diálogo no estilo XP) ---------------------------------------------
function abrirJanela({ titulo, conteudo, botoes, larga, classe, aoFechar }) {
  const erro = h("span", { class: "erro", role: "alert" });
  const origem = document.activeElement;        // o foco volta para quem abriu a janela
  const fechar = () => {
    if (!fundo.isConnected) return;
    fundo.remove();
    if (aoFechar) aoFechar();
    if (origem && origem.isConnected && !document.querySelector(".fundo-janela")) origem.focus();
  };
  const janela = h("div", { class: `window${larga ? " larga" : ""}${classe ? " " + classe : ""}`, role: "dialog", "aria-modal": "true" },
    h("div", { class: "title-bar" },
      h("div", { class: "title-bar-text" }, titulo),
      h("div", { class: "title-bar-controls" }, h("button", { "aria-label": "Close", onclick: fechar }))),
    h("div", { class: "window-body" }, conteudo),
    h("div", { class: "rodape-janela" }, erro, ...(botoes ? botoes(fechar) : [h("button", { onclick: fechar }, "Fechar")])));
  const fundo = h("div", { class: "fundo-janela" }, janela);
  fundo.fechar = fechar;
  fundo.addEventListener("keydown", (e) => {
    // Enter confirma (botão padrão), menos dentro de caixas de texto longas e de outros botões.
    if (e.key !== "Enter" || e.target.tagName === "TEXTAREA" || e.target.tagName === "BUTTON") return;
    const padrao = janela.querySelector(".rodape-janela button[data-padrao]");
    if (padrao && !padrao.disabled) { e.preventDefault(); padrao.click(); }
  });
  $("camada-janelas").append(fundo);
  const primeiro = janela.querySelector(".window-body input, .window-body textarea, .window-body select") || janela.querySelector(".rodape-janela button");
  if (primeiro) {
    primeiro.focus();
    if (primeiro.tagName === "TEXTAREA") { primeiro.setSelectionRange(0, 0); primeiro.scrollTop = 0; }
  }
  return { erro, fechar, corpo: janela.querySelector(".window-body") };
}

// Esc fecha a janela de cima mesmo quando o foco se perdeu (ex.: depois de redesenhar o conteúdo).
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  const janelas = document.querySelectorAll("#camada-janelas .fundo-janela");
  if (janelas.length) { e.preventDefault(); janelas[janelas.length - 1].fechar(); }
});

function campo(rotulo, entrada, dica) {
  const id = entrada.id || (entrada.id = `c${++contadorId}`);
  return h("div", { class: "campo" }, h("label", { for: id }, rotulo), entrada, dica ? h("small", {}, dica) : null);
}
function marcar(id, marcado, titulo, dica) {
  return h("div", { class: "marcar" }, h("div", {}, h("input", { type: "checkbox", id, checked: marcado }), h("label", { for: id }, titulo)),
    dica ? h("small", {}, dica) : null);
}
function grupo(titulo, ...filhos) { return h("fieldset", {}, h("legend", {}, titulo), ...filhos); }

function janelaAviso(titulo, texto, tipo) {
  abrirJanela({ titulo, conteudo: h("div", { class: "cabecalho-dialogo" }, icone(tipo || "ic-aviso"), h("p", {}, texto)),
    botoes: (fechar) => [h("button", { onclick: fechar }, "OK")] });
}

function janelaImagem(url, maquina, ts) {
  abrirJanela({ titulo: `Captura de tela — ${maquina} — ${hora(ts)}`, larga: true,
    conteudo: h("img", { class: "imagem-cheia", src: url, alt: "Captura de tela" }) });
}

// Janela "Propriedades" de uma máquina
let janelaMaquina = null;
function abrirMaquina(id) {
  if (janelaMaquina) janelaMaquina.fechar();
  tela.maquinaAberta = id;
  const m = estado.maquinas.get(id);
  if (!m) return;
  janelaMaquina = abrirJanela({ titulo: `Propriedades de ${nomeMaquina(m)}`, larga: true, classe: "janela-maquina",
    conteudo: [], aoFechar: () => { tela.maquinaAberta = null; janelaMaquina = null; desenharSala(); } });
  desenharJanelaMaquina();
  desenharSala();
}

function desenharJanelaMaquina() {
  if (!janelaMaquina) return;
  const m = estado.maquinas.get(tela.maquinaAberta);
  if (!m) { janelaMaquina.fechar(); return; }
  const p = m.participante || {}, emSessao = !!estado.sessao, resumo = m.resumo || {};
  const eventos = estado.eventos.filter((e) => e.maquina_id === m.id).slice().reverse();
  const programas = tela.processos[m.id];
  const rolagem = janelaMaquina.corpo.querySelector(".lista")?.scrollTop || 0;
  const item = (rotulo, valor) => [h("dt", {}, rotulo + ":"), h("dd", {}, valor || "—")];
  janelaMaquina.corpo.replaceChildren(...[
    h("div", { class: "dupla" },
      grupo("Estudante", h("dl", { class: "propriedades" },
        item("Nome", p.nome), item("Matrícula", p.matricula), item("Usuário", p.usuario_so || resumo.usuario))),
      grupo("Computador", h("dl", { class: "propriedades" },
        item("Situação", `${ROTULO[m.situacao]} — ${m.alertas} alerta(s), ${m.avisos} aviso(s)`),
        item("Sistema", `${m.so} · agente ${m.versao}`), item("Endereço", `${m.hostname} · ${m.ip || "sem conexão"}`)))),
    h("div", { class: "botoes" },
      botaoAcao(m, "visto", "Marcar como visto", !m.alertas_pendentes),
      botaoAcao(m, "captura", "Capturar tela", !emSessao || !m.conectada),
      botaoAcao(m, "processos", "Programas abertos", !emSessao || !m.conectada),
      h("button", { disabled: !emSessao, onclick: () => janelaIdentificar(m) }, "Identificar estudante..."),
      h("button", { onclick: () => janelaApelido(m) }, "Renomear..."),
      emSessao ? h("button", { onclick: () => { location.href = `/api/sessoes/${estado.sessao.id}/relatorio.pdf?maquina=${m.id}`; } }, "Relatório (PDF)") : null,
      !m.conectada ? h("button", { onclick: () => esquecer(m) }, "Remover da sala") : null),
    programas ? grupo("Programas abertos agora", h("div", { class: "programas" },
      programas.length ? programas.map((x) => h("span", {}, x.n > 1 ? `${x.nome} ×${x.n}` : x.nome)) : "Nenhum programa de usuário.")) : null,
    h("div", { class: "lista" },
      h("table", {}, h("thead", {}, h("tr", {}, h("th", { class: "c-ic" }), h("th", { class: "c-hora" }, "Hora"), h("th", {}, "Ocorrência"))),
        h("tbody", {}, eventos.map((e) => linhaEvento(e, false)))),
      eventos.length ? null : h("p", { class: "lista-vazia" }, emSessao ? "Nenhuma ocorrência nesta máquina." : "O histórico aparece durante uma avaliação.")),
  ].filter(Boolean));          // replaceChildren escreveria "null" na tela
  janelaMaquina.corpo.querySelector(".lista").scrollTop = rolagem;
}

function botaoAcao(m, qual, rotulo, desabilitado) {
  const andando = tela.emAndamento.has(`${m.id}:${qual}`);
  return h("button", { disabled: desabilitado || andando, "aria-busy": andando ? "true" : null,
    onclick: () => acao(m, qual) }, andando ? "Aguarde..." : rotulo);
}

async function acao(m, qual) {
  const chave = `${m.id}:${qual}`;
  if (tela.emAndamento.has(chave)) return;          // pedido igual ainda em curso
  tela.emAndamento.add(chave);
  document.body.classList.add("esperando");
  desenharJanelaMaquina();
  try {
    const r = await api("POST", `/api/maquinas/${m.id}/${qual}`);
    if (qual === "processos" && r.ok) tela.processos[m.id] = r.processos;
    if (r.ok === false) janelaAviso("Atalaia", r.erro || "Não foi possível concluir.");
  } catch (erro) { janelaAviso("Atalaia", erro.message); } finally {
    tela.emAndamento.delete(chave);
    if (!tela.emAndamento.size) document.body.classList.remove("esperando");
    desenharJanelaMaquina();
  }
}

function esquecer(m) {
  const caixa = abrirJanela({ titulo: "Remover da sala",
    conteudo: h("div", { class: "cabecalho-dialogo" }, icone("ic-aviso"),
      h("div", {}, h("p", {}, `Remover "${nomeMaquina(m)}" da sala? Os eventos já registrados são mantidos.`),
        h("p", { class: "sub" }, "Se o agente continuar instalado e ligado nessa máquina, ela volta a aparecer como máquina nova quando reconectar. Para tirá-la de vez, desinstale o agente."))),
    botoes: (fechar) => [
      h("button", { onclick: (e) => ocupado(e.currentTarget, async () => {
        try { await api("DELETE", `/api/maquinas/${m.id}`); fechar(); if (janelaMaquina) janelaMaquina.fechar(); }
        catch (erro) { caixa.erro.textContent = erro.message; }
      }) }, "Sim"),
      h("button", { onclick: fechar }, "Não")] });
}

function janelaNovaSessao() {
  const p = estado.politica;
  const nome = h("input", { type: "text", placeholder: "ex.: Prova prática de POO — 2ª unidade", maxlength: 120 });
  const turma = h("input", { type: "text", placeholder: "ex.: ADS 3º período", maxlength: 80 });
  const professor = h("input", { type: "text", value: lerPreferencia("professor", ""), maxlength: 80 });
  const duracaoMin = h("input", { type: "number", value: 120, min: 5, max: 690 });
  const internet = h("select", {},
    h("option", { value: "alertar" }, "Proibida — qualquer acesso é alerta"),
    h("option", { value: "permitidos" }, "Somente sites permitidos — qualquer site fora da lista é suspeito"),
    h("option", { value: "avisar" }, "Registrar — acesso comum vira aviso, IA vira alerta"),
    h("option", { value: "ignorar" }, "Liberada — só as listas de bloqueio geram alerta"));
  internet.value = p.internet;
  const permitidos = h("textarea", { rows: 3, spellcheck: "false", placeholder: "ifrn.edu.br\ndocs.python.org",
    value: p.dominios_liberados.join("\n") });
  const lista = h("textarea", { placeholder: "20231094040001;Maria da Silva\n20231094040002;João Souza", rows: 4 });
  const arquivo = h("input", { type: "file", accept: ".csv,.txt", onchange: async () => {
    if (arquivo.files[0]) lista.value = await arquivo.files[0].text(); } });
  const { erro } = abrirJanela({
    titulo: "Iniciar avaliação",
    conteudo: [
      h("p", { class: "sub" }, "O monitoramento começa agora e termina quando você encerrar. Avise a turma antes de iniciar."),
      grupo("Avaliação", campo("Nome da avaliação:", nome),
        h("div", { class: "tripla" }, campo("Turma:", turma), campo("Professor(a):", professor), campo("Duração prevista (min):", duracaoMin)),
        h("small", {}, "Os agentes param sozinhos 30 minutos depois da duração prevista, mesmo sem o painel.")),
      grupo("Regras desta avaliação", campo("Internet durante a prova:", internet),
        campo("Sites permitidos (um domínio por linha):", permitidos,
          "Cada domínio cobre os subdomínios. No modo \"Somente sites permitidos\", qualquer outro site gera ocorrência — inclusive buscadores como Google e Bing."),
        marcar("ch-encerrar", p.encerrar_processos, "Bloqueio ativo", "Encerra automaticamente os programas da lista de bloqueio, além de registrar."),
        marcar("ch-captura", p.permitir_captura, "Permitir captura de tela", "Somente quando você pedir, uma máquina por vez, e fica registrada."),
        marcar("ch-matricula", p.pedir_matricula, "Pedir matrícula ao estudante", "Uma janela na máquina do estudante avisa do monitoramento e pede a identificação.")),
      grupo("Lista da turma (opcional)", campo("Cole ou importe o CSV do diário do SUAP (matrícula;nome):", lista,
        "Serve para preencher o nome pela matrícula e avisar se a matrícula não for da turma. Fica só neste computador."), arquivo),
    ],
    botoes: (fechar) => [
      h("button", { onclick: () => { fechar(); janelaRegras(); } }, "Listas de bloqueio..."),
      h("button", { "data-padrao": true, onclick: (ev) => ocupado(ev.currentTarget, async () => {
        try {
          gravarPreferencia("professor", professor.value);
          await api("POST", "/api/sessao/iniciar", { nome: nome.value, turma: turma.value, professor: professor.value,
            duracao_min: Number(duracaoMin.value) || 120, lista: lista.value,
            politica: { ...p, internet: internet.value,
              dominios_liberados: permitidos.value.split("\n").map((l) => l.trim()).filter(Boolean),
              encerrar_processos: $("ch-encerrar").checked,
              permitir_captura: $("ch-captura").checked, pedir_matricula: $("ch-matricula").checked } });
          tela.processos = {};
          fechar();
        } catch (e) { erro.textContent = e.message; }
      }) }, "Iniciar"),
      h("button", { onclick: fechar }, "Cancelar"),
    ],
  });
}

function janelaEncerrar() {
  const s = estado.sessao;
  const caixa = abrirJanela({
    titulo: "Encerrar avaliação",
    conteudo: h("div", { class: "cabecalho-dialogo" }, icone("ic-aviso"), h("div", {},
      h("p", {}, h("b", {}, `Encerrar "${s.nome}"?`)),
      h("p", {}, `Os agentes param de monitorar imediatamente. Duração até agora: ${duracao(agora() - s.inicio)}.`),
      emAlertaAgora() ? h("p", { class: "aviso-encerrar" }, `Ainda há ${emAlertaAgora()} máquina(s) com alerta não visto.`) : null)),
    botoes: (fechar) => [
      h("button", { "data-padrao": true, onclick: (ev) => ocupado(ev.currentTarget, async () => {
        try {
          const { sessao } = await api("POST", "/api/sessao/encerrar");
          fechar();
          janelaLacre(sessao);
        } catch (e) { caixa.erro.textContent = e.message; }
      }) }, "Encerrar"),
      h("button", { onclick: fechar }, "Cancelar")],
  });
}

/** Mostra o lacre do encerramento: o professor guarda este código fora deste computador. */
function janelaLacre(sessao) {
  const codigo = sessao && sessao.hash_final;
  abrirJanela({ titulo: "Avaliação encerrada",
    conteudo: h("div", { class: "cabecalho-dialogo" }, icone("ic-info"), h("div", {},
      h("p", {}, h("b", {}, `"${sessao ? sessao.nome : ""}" foi encerrada.`)),
      codigo ? [h("p", {}, `Lacre do registro (${sessao.total_eventos} eventos). Anote, imprima ou envie para você mesmo: é com ele que se prova depois que o registro não foi refeito.`),
        h("div", { class: "codigo" }, codigo)] : null)),
    botoes: (fechar) => {
      const copiar = h("button", { onclick: async () => {
        try { await navigator.clipboard.writeText(codigo); copiar.textContent = "Copiado"; } catch { copiar.textContent = "Selecione e copie"; }
      } }, "Copiar lacre");
      return [codigo ? copiar : null, h("button", { "data-padrao": true, onclick: () => { fechar(); janelaRelatorios(); } }, "Ver relatórios")].filter(Boolean);
    } });
}

function janelaRegras() {
  const p = estado.sessao ? estado.sessao.politica : estado.politica;
  const areas = {};
  const area = (chaveArea, valor) => (areas[chaveArea] = h("textarea", { rows: 6, spellcheck: "false", value: valor }));
  const linhas = (texto) => texto.split("\n").map((l) => l.trim()).filter(Boolean);
  const { erro } = abrirJanela({
    larga: true, titulo: "Regras — listas de bloqueio",
    conteudo: [
      h("p", { class: "sub" }, estado.sessao ? "As alterações valem imediatamente para a avaliação em andamento."
        : "Uma entrada por linha. Em programas, * é curinga e cmd: procura na linha de comando. Em sites, o domínio cobre os subdomínios."),
      grupo("Programas não autorizados", h("div", { class: "tripla" }, Object.entries(CATEGORIAS_PROCESSO).map(([c, rotulo]) =>
        campo(rotulo + ":", area("proc-" + c, (p.processos[c] || []).join("\n")))))),
      grupo("Sites", h("div", { class: "tripla" },
        ...Object.entries(CATEGORIAS_DOMINIO).map(([c, rotulo]) => campo(rotulo + " (bloqueados):", area("dom-" + c, (p.dominios[c] || []).join("\n")))))),
      grupo("Outras regras", h("div", { class: "tripla" },
        campo("Sites permitidos:", area("liberados", p.dominios_liberados.join("\n")), "Nunca geram ocorrência. No modo \"Somente sites permitidos\", são os únicos aceitos."),
        campo("Extensões de IA em editores:", area("extensoes", Object.entries(p.extensoes).map(([k, v]) => `${k} = ${v}`).join("\n")), "prefixo do identificador = nome"),
        campo("Palavras no título da janela:", area("palavras", p.palavras_janela.join("\n")), "Conferidas na própria máquina; só o título que bater é enviado."))),
    ],
    botoes: (fechar) => [
      h("button", { "data-padrao": true, onclick: (ev) => ocupado(ev.currentTarget, async () => {
        const nova = { ...p, processos: {}, dominios: {} };
        for (const c of Object.keys(CATEGORIAS_PROCESSO)) nova.processos[c] = linhas(areas["proc-" + c].value);
        for (const c of Object.keys(CATEGORIAS_DOMINIO)) nova.dominios[c] = linhas(areas["dom-" + c].value);
        nova.dominios_liberados = linhas(areas.liberados.value);
        nova.palavras_janela = linhas(areas.palavras.value);
        nova.extensoes = Object.fromEntries(linhas(areas.extensoes.value).map((l) => {
          const [k, ...resto] = l.split("="); return [k.trim(), resto.join("=").trim() || k.trim()]; }));
        try { await api("PUT", "/api/politica", nova); fechar(); } catch (e) { erro.textContent = e.message; }
      }) }, "OK"),
      h("button", { onclick: fechar }, "Cancelar")],
  });
}

function janelaParear() {
  const par = estado.pareamento;
  const ip = par.enderecos[0] || "IP-DO-PROFESSOR";
  abrirJanela({
    larga: true, titulo: "Instalar agentes nos computadores do laboratório",
    conteudo: [
      h("p", { class: "sub" }, "O código abaixo é a chave desta sala: prova ao agente quem é o painel verdadeiro, e ao painel que o agente é desta sala. Guarde-o como uma senha."),
      grupo("Código de pareamento", h("div", { class: "codigo" }, par.codigo)),
      grupo("Passo a passo", h("ol", { class: "passos" },
        h("li", {}, "Windows (PowerShell como administrador):", h("div", { class: "codigo" }, `.\\instalar-agente.ps1 -Codigo "${par.codigo.slice(0, 14)}..."`)),
        h("li", {}, "Linux (como root):", h("div", { class: "codigo" }, `sudo ./instalar-agente.sh --codigo "${par.codigo.slice(0, 14)}..."`)),
        h("li", {}, `O agente acha o painel sozinho na rede local. Se a rede bloquear broadcast, informe o IP deste computador (-Painel ${ip} ou --painel ${ip}).`),
        h("li", {}, `Este computador precisa aceitar conexões na porta ${par.porta}/TCP (agentes) e 48555/UDP (descoberta). O instalador do painel cria as regras de firewall.`))),
      h("p", {}, `Endereços deste computador: ${par.enderecos.join(", ") || "nenhuma rede ativa"}`),
    ],
    botoes: (fechar) => {
      const copiar = h("button", { onclick: async () => {
        try { await navigator.clipboard.writeText(par.codigo); copiar.textContent = "Copiado"; } catch { copiar.textContent = "Selecione e copie"; }
      } }, "Copiar código");
      return [copiar, h("button", { onclick: fechar }, "Fechar")];
    },
  });
}

async function janelaRelatorios() {
  const corpo = h("tbody", {}, h("tr", {}, h("td", { colspan: 6 }, "Carregando...")));
  const caixa = abrirJanela({
    larga: true, titulo: "Relatórios das avaliações",
    conteudo: [
      h("p", { class: "sub" }, "PDF para arquivar, CSV para planilha. \"Conferir\" refaz a cadeia de hash do registro e aponta qualquer alteração."),
      h("div", { class: "lista", style: "max-height:56vh" }, h("table", { class: "tabela-simples" },
        h("thead", {}, h("tr", {}, ["Avaliação", "Data", "Máquinas", "Alertas", "Baixar", "Registro"].map((t) => h("th", {}, t)))), corpo))],
  });
  let sessoes;
  try { ({ sessoes } = await api("GET", "/api/sessoes")); } catch (e) {
    corpo.replaceChildren(h("tr", {}, h("td", { colspan: 6 }, "Não foi possível carregar as avaliações.")));
    caixa.erro.textContent = e.message;
    return;
  }
  corpo.replaceChildren(...(sessoes.length ? sessoes.map((s) => {
    const celula = h("td", {}, h("button", { title: s.hash_final ? "Lacre: " + s.hash_final : null,
      onclick: (ev) => ocupado(ev.currentTarget, async () => {
        try {
          const r = await api("GET", `/api/sessoes/${s.id}/integridade`);
          const lacreRuim = r.lacre_confere === false;
          celula.replaceChildren(h("span", { class: r.integro && !lacreRuim ? "integro" : "violado",
            title: `Hash final: ${r.hash_final}${r.lacre ? "\nLacre do encerramento: " + r.lacre : ""}` },
            !r.integro ? `Violado no evento ${r.falha_em}`
              : lacreRuim ? "Lacre não confere"
                : `Íntegro (${r.total} eventos${r.apos_lacre ? `, ${r.apos_lacre} após o fim` : ""})`));
        } catch (e) { caixa.erro.textContent = e.message; }
      }) }, "Conferir"));
    return h("tr", {},
      h("td", {}, h("b", {}, s.nome), s.fim ? "" : " (em andamento)", h("br"), [s.turma, s.professor].filter(Boolean).join(" · ")),
      h("td", {}, dataHora(s.inicio)), h("td", {}, s.maquinas), h("td", {}, s.alertas),
      h("td", {}, h("a", { href: `/api/sessoes/${s.id}/relatorio.pdf` }, "PDF"), h("a", { href: `/api/sessoes/${s.id}/relatorio.csv` }, "CSV")),
      celula);
  }) : [h("tr", {}, h("td", { colspan: 6 }, "Nenhuma avaliação registrada ainda."))]));
}

function janelaIdentificar(m) {
  const p = m.participante || {};
  const matricula = h("input", { type: "text", value: p.matricula || "", maxlength: 30 });
  const nome = h("input", { type: "text", value: p.nome || "", maxlength: 120 });
  const { erro } = abrirJanela({
    titulo: `Identificar estudante — ${nomeMaquina(m)}`,
    conteudo: grupo("Estudante", campo("Matrícula:", matricula), campo("Nome:", nome, "Em branco, o nome é buscado na lista da turma.")),
    botoes: (fechar) => [
      h("button", { "data-padrao": true, onclick: (ev) => ocupado(ev.currentTarget, async () => {
        try { await api("POST", `/api/maquinas/${m.id}/identificar`, { matricula: matricula.value, nome: nome.value }); fechar(); }
        catch (e) { erro.textContent = e.message; }
      }) }, "OK"),
      h("button", { onclick: fechar }, "Cancelar")],
  });
}

function janelaApelido(m) {
  const apelido = h("input", { type: "text", value: m.apelido || "", placeholder: m.hostname, maxlength: 40 });
  const caixa = abrirJanela({
    titulo: "Renomear máquina",
    conteudo: grupo(`Nome do computador: ${m.hostname}`, campo("Nome exibido no painel:", apelido, "ex.: Bancada 3 · PC 12")),
    botoes: (fechar) => [
      h("button", { "data-padrao": true, onclick: (ev) => ocupado(ev.currentTarget, async () => {
        try { await api("POST", `/api/maquinas/${m.id}/apelido`, { apelido: apelido.value }); fechar(); }
        catch (e) { caixa.erro.textContent = e.message; }
      }) }, "OK"),
      h("button", { onclick: fechar }, "Cancelar")],
  });
}

function janelaSobre() {
  abrirJanela({ titulo: "Sobre o Atalaia",
    conteudo: h("div", { class: "cabecalho-dialogo" }, icone("ic-info"), h("div", {},
      h("p", {}, h("b", {}, `Atalaia ${estado.versao}`)),
      h("p", {}, "Monitoramento de laboratórios de informática durante avaliações práticas."),
      h("p", {}, "I Desafio NADIC — IFRN, Campus Pau dos Ferros."),
      h("p", {}, "Os dados ficam neste computador e na rede local do laboratório."))),
    botoes: (fechar) => [h("button", { onclick: fechar }, "OK")] });
}

// --- Ligações dos controles fixos ---------------------------------------------------------------
function ligarAbas(id, propriedade, redesenhar) {
  $(id).addEventListener("click", (evento) => {
    const aba = evento.target.closest("button[data-filtro]");
    if (!aba) return;
    tela[propriedade] = aba.dataset.filtro;
    for (const b of $(id).children) b.setAttribute("aria-selected", b === aba ? "true" : "false");
    redesenhar();
  });
}
ligarAbas("filtro-sala", "filtroSala", () => desenharSala());
ligarAbas("filtro-feed", "filtroFeed", desenharFeed);
$("btn-sessao").onclick = () => (estado.sessao ? janelaEncerrar() : janelaNovaSessao());
$("btn-regras").onclick = janelaRegras;
$("btn-relatorios").onclick = janelaRelatorios;
$("btn-parear").onclick = $("btn-parear-2").onclick = janelaParear;
$("btn-sobre").onclick = janelaSobre;
const rotuloSom = () => { $("btn-som").lastElementChild.textContent = "Som: " + (tela.som ? "ligado" : "desligado"); };
$("btn-som").onclick = () => { tela.som = !tela.som; gravarPreferencia("som", tela.som ? "1" : "0"); rotuloSom(); if (tela.som) tocarAlerta(); };
rotuloSom();
setInterval(() => {                                      // relógio da sessão
  const relogio = $("relogio");
  if (relogio && estado.sessao) relogio.textContent = duracao(agora() - estado.sessao.inicio);
}, 1000);

conectar();
