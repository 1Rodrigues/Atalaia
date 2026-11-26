# Relatório — lista de sites permitidos (*allowed hosts*)

Branch: `feature/sites-permitidos` (a partir da `develop`, em 18/11/2026).

## O que já existia

O agente já tinha uma lista `dominios_liberados` e a regra `internet` com três modos
(`alertar`, `avisar`, `ignorar`). No modo `alertar`, um site fora das listas já virava alerta,
mas isso **não era uma lista de permitidos de verdade**, por dois motivos:

1. Uma lista fixa de "ruído do sistema" liberava sempre `google.com`, `bing.com`,
   `microsoft.com`, `msn.com`, `live.com`, `office.com`, `googleusercontent.com` e outros.
   O estudante podia pesquisar no Google ou no Bing sem gerar nenhuma ocorrência.
2. Quando o nome do site vinha do cache de DNS (a consulta tinha sido feita por outro processo),
   a conexão só era conferida contra as listas de bloqueio.

## O que foi feito

### Agente (Rust, `agente/src/politica.rs` e `agente/src/win/monitor.rs`)

- Novo modo `internet: "permitidos"`. Só passam os domínios que o professor pôs na lista
  (cada entrada cobre os subdomínios: `ifrn.edu.br` libera `suap.ifrn.edu.br`).
  Liberar `docs.python.org` **não** libera `www.python.org` nem `pypi.python.org`.
- A lista de ruído foi dividida em duas:
  - **Infraestrutura** (ignorada em todos os modos): certificados, Windows Update, teste de
    conectividade, telemetria e serviços de fundo dos navegadores, com nomes precisos
    (`clients2.google.com`, `smartscreen.microsoft.com`, `edge.microsoft.com`,
    `services.mozilla.com`...).
  - **Buscadores e portais** (`google.com`, `bing.com`, `microsoft.com`, `msn.com`, `live.com`,
    `office.com`, `googleusercontent.com`...): continuam ignorados nos modos antigos (o
    comportamento deles não mudou). No modo `permitidos`, quando o acesso vem de um navegador,
    geram ocorrência.
- O novo evento é `site_nao_permitido`:
  - **alerta** para qualquer site fora da lista acessado por um programa do estudante;
  - **aviso** para buscador ou portal acessado pelo navegador. Não é alerta porque a página
    inicial e a sugestão da barra de endereços consultam esses nomes sozinhas, mesmo quando o
    estudante só digita um site permitido. Se o professor quiser liberar a pesquisa, basta
    incluir `google.com` na lista.
- Processos do Windows (`de_sistema`) continuam ignorados. Portais acessados por programas do
  usuário que não são navegadores (OneDrive, busca do menu Iniciar, widgets) também.
- A conexão com um nome conhecido pelo cache de DNS também passa pela lista. Uma conexão por IP
  sem nome, nas portas web, vira alerta (como já acontecia no modo `alertar`).
- As listas de bloqueio continuam valendo: `chatgpt.com` e `gemini.google.com` geram o alerta de
  IA (`site_bloqueado` ou `plugin_ia_ativo`), não o de "fora da lista". As demais ações também
  continuam: dedução de plugin pela IDE, DNS cifrado, encerramento de programas bloqueados.

### Painel (`atalaia/painel/web/app.js`, `atalaia/comum/listas.py`)

- Em "Iniciar avaliação", a regra de internet ganhou a opção **"Somente sites permitidos —
  qualquer site fora da lista é suspeito"** e um campo **"Sites permitidos"** (um domínio por
  linha), já preenchido com a política atual.
- Na janela de regras, "Sites liberados" passou a se chamar **"Sites permitidos"**. Editar essa
  lista durante a prova vale na hora para todas as máquinas.
- `normalizar_politica` aceita `"permitidos"`. O protótipo em Python trata esse modo como
  `alertar`, o que basta para ele continuar funcionando; o agente de verdade é o Rust.

### Documentação

- `docs/protocolo.md`: o modo novo e o evento `site_nao_permitido`.

## Testes

| Conjunto | Resultado |
|---|---|
| `cargo test --release` (agente) | 22 de 22, incluindo 2 testes novos: `lista_de_sites_permitidos` e `portais_so_contam_no_modo_permitidos` |
| `cargo zigbuild --release --target x86_64-pc-windows-gnu` | compila sem avisos (o monitor só existe no Windows) |
| `pytest tests/test_agente_rust.py` (agente Rust e painel de verdade) | 6 de 6 |
| `pytest tests` (tudo) | 48 de 49. Os novos `test_politica_aceita_lista_de_sites_permitidos` e `test_lista_de_sites_permitidos_chega_ao_agente_e_muda_na_hora` passam |
| `node --check app.js` | ok |

A única falha é `test_programa_que_se_passa_pelo_auxiliar_e_recusado`. Ela **já falhava na
`develop`** antes desta mudança (confirmado com o código guardado no `git stash`) e é de outra
área: o auxiliar do protótipo em Python.

### O que não foi possível testar aqui

A detecção por DNS e pelas conexões usa ETW, que só existe no Windows de verdade. O Wine não tem
ETW, e não há VM Windows nesta máquina. A lógica de decisão está coberta por testes de unidade.
A ligação com os eventos do Windows foi conferida por compilação. Antes da triagem, vale um
ensaio num PC do laboratório:

1. Iniciar uma avaliação em "Somente sites permitidos" com `docs.python.org`.
2. Abrir `docs.python.org`: não deve aparecer ocorrência, no máximo um aviso de buscador por
   causa da página inicial.
3. Abrir `stackoverflow.com`: deve aparecer o alerta "Site fora da lista de permitidos".
4. Abrir `chatgpt.com`: deve aparecer o alerta de serviço de IA.
5. Pesquisar no Google: deve aparecer o aviso de buscador.
6. Incluir `stackoverflow.com` na lista com a prova em andamento e recarregar o site: não deve
   haver nova ocorrência.

## Limites conhecidos

- **Ainda não há bloqueio de rede.** O agente avisa, mas não impede o acesso, como já acontecia
  com os sites bloqueados. Impedir exigiria regras no Firewall do Windows por domínio, que é uma
  mudança maior.
- A página inicial do navegador (Google ou MSN/Bing) pode gerar um aviso de portal logo que o
  navegador abre. Quem decide é o professor: liberar o buscador ou tolerar o aviso.
- Sites servidos por CDN genérica (`azureedge.net`, `windows.net`) continuam na infraestrutura
  e não são conferidos.
