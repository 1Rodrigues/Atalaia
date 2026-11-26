# Atalaia — Protótipo de interface (mock)

**Escopo: apenas mock.** Nenhuma funcionalidade real: sem rede, sem SUAP real, sem captura de tela real,
sem encerrar processos, sem escrever arquivos. Toda ação muda apenas o estado em memória (`atalaia_core::Sala`)
e mostra um toast. Dados são simulados (`atalaia_core::suap`) e eventos ao vivo vêm de `Sala::passo()`.

## Stack
- Rust + **Slint 1.19** (UI nativa, renderizador femtovg; sem webview, sem JS/TS).
- `crates/core` — modelos, SUAP simulado, simulador (`Sala::passo()` a cada 1 s), métricas. Sem UI.
- `ui/` — arquivos `.slint` compartilhados: `theme.slint` (tokens claro/escuro), `icons.slint` (Solar Bold, `Icons.shield`,
  `Icons.by-name("globe")`), `components.slint` (Button, IconButton, Badge, Chip, StatusDot, Switch, Segmented,
  TextField, Avatar, Panel, Material, Modal, Toaster, TitleBar). `ui/janela.rs`: arrastar/minimizar/maximizar/fechar
  e cor do avatar.
- `crates/professor` — app do professor (binário `atalaia`).
- `crates/aluno` — app do aluno (binário `atalaia-aluno`).
- Toda a interface em português do Brasil. Slint (licença royalty-free) deve ser creditado no README.

## Decisões
- Tema segue o sistema (claro/escuro, escuro desenhado primeiro). Destaque verde IFRN. Barra de título própria.
- Laboratório: 7 fileiras; cada fileira tem 3 assentos à esquerda, corredor, 3 à direita (42 PCs). Mesa do professor no topo.
- Card do assento: foto/avatar, nome, status e, no máximo, o título da janela em primeiro plano. Sem miniaturas da tela: a captura é só sob demanda, nos detalhes (edital, 3.3 b e 11).
- Severidades: info / alerta / crítico. Status: livre, normal, alerta, crítico, desconectada, desligada, terminou.
- Sessão: professor inicia, alunos entram depois (atrasados sinalizados). Pausar, encerrar, +10 min.
- Eventos automáticos + painel de demonstração oculto (`Ctrl+Shift+D`).
- Detalhes do aluno em modal centralizado.

## Professor
0. Entrar com o SUAP (simulado): parado → aguardando o navegador → boas-vindas; estado de erro.
1. Boas-vindas: "Bom dia, Prof. …", turmas de hoje do SUAP (simulado) em cards → escolher abre o painel.
   "Avaliações anteriores" e "Sair"; sem turmas, um estado vazio com "Sincronizar".
2. Painel: menus na barra de título (Avaliação, Alunos, Ajuda) · barra lateral (turma, sessão com cronômetro,
   presença, máquinas e a atividade ao vivo) · grade com busca.
3. Modais: detalhes do aluno (linha do tempo, processos + "Encerrar", captura simulada, marcar como visto),
   sites permitidos, programas bloqueados, transmitir tela (tela cheia+bloqueio ou janela; todos ou selecionados),
   mensagem, bloquear telas, relatório (prévia por aluno/máquina; "exportar" só mostra toast), demonstração,
   checagem antes de iniciar, resumo ao encerrar, avaliações anteriores.
   Chamados do aluno (cartão "Chamando", aviso com "Atender") e entregas ("Terminou").
4. Toasts empilhados no canto inferior direito (estilo Sonner), pausam no hover.

## Aluno
1. Matrícula (validação enquanto digita) → "Você é Ana Lima?" com avatar.
2. Consentimento: o que é monitorado e só durante a avaliação → "Estou ciente".
3. Pílula sempre no topo, no canto: "Monitorado · POO · 00:42:13"; expande no hover; não fecha.
4. Na pílula: "Chamar professor" e "Terminei" (confirma no cartão e leva a "Você terminou").
5. Estados (via painel de demonstração do aluno): site bloqueado (pílula âmbar + aviso), mensagem do professor,
   chamado atendido, tela bloqueada, transmissão (tela cheia ou janela), avaliação encerrada.

## Movimento e design (emilkowalski/skills, foco em apple-design)
- Springs nativos do Slint: `easing: spring(0)` (padrão, sem bounce) e `spring(0.15–0.25)` só em interações com
  momento (pílula expandindo, knob do switch). Durações em `Theme.t-*`.
- `ease-out-quart` para entrar/sair, < 300 ms; modais/toasts até 400 ms. Nunca `ease-in`.
- Entradas animando a partir do `init`; saídas pelo mesmo caminho (elemento fica na árvore até a animação acabar). Modais centralizados (scale 0.96 + opacity);
  popovers a partir do gatilho.
- Mudança de status: crossfade de cor; alerta novo = **um** anel de pulso. Nada em loop.
- Sem animação em atalhos de teclado, busca e seleção.
- Materiais translúcidos com `backdrop-blur` (barra lateral, toolbar, pílula), sem divisórias de 1px.
  Painéis com respiro e sombras suaves, sem bordas sólidas.
- Segoe UI Variable; tracking negativo em títulos; `tabular-nums` em números.
- `transform-scale: 0.97` no `pressed` (pointer-down) em tudo pressionável.
- Fora do escopo do mock: preferências de acessibilidade do sistema (reduzir movimento/transparência).
