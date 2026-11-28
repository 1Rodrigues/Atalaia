# SUAP: entrada do professor, turmas e alunos

O painel do professor depende do SUAP para três coisas: saber quem entrou, saber quais turmas ele tem hoje e saber quem são os alunos de cada turma. Este documento junta o que a API oficial garante, o que foi conferido no SUAP real, como o Atalaia usa cada campo e como testar.

Ninguém da equipe tem conta de professor. Por isso há três fontes, nesta ordem de confiança:

1. **SUAP real com conta de aluno da equipe** (28/11/2026): login, tokens, OAuth, vínculos, períodos, alunos de um diário, horários de Pau dos Ferros.
2. **Resposta real de `meus-diarios` de um professor**, guardada num repositório público de outro campus (CNAT), e o código de projetos que fazem o mesmo fluxo.
3. **OpenAPI oficial**: `https://suap.ifrn.edu.br/api/openapi.json` (o mesmo de `/api/docs/`), OpenAPI 3.1 gerado pelo Django Ninja, "SUAP API 1.0.0".

> A API antiga (`/api/v2/autenticacao/token/`, `/api/v2/minhas-informacoes/meus-dados/`), que aparece em muitos tutoriais, **não existe mais**: responde 404.

## Revisão de endpoints

Na ordem em que o painel chama. Todos terminam em `/` (sem a barra, o SUAP responde 301).

| # | Chamada | Para quê | Conferido |
|---|---|---|---|
| 1a | `POST /api/token/pair` `{username, password}` → `{username, access, refresh}` | Entrar com matrícula e senha. | SUAP real: 200; credencial errada → `401 {"detail": "No active account found with the given credentials", "code": "authentication_failed"}`. Access e refresh valem **24 h**. |
| 1b | `GET /o/authorize/` → `POST /o/token/` (OAuth2, PKCE) | Entrar pelo navegador. | SUAP real, de ponta a ponta (ver "Entrada pelo navegador"). Token de **10 h**. |
| 2 | `GET /api/rh/eu/` | Nome (`nome_usual`, `nome_social`, `nome`), `identificacao` (matrícula), `tipo_usuario`, `campus`. | SUAP real. Sem ele o token não serve: 401 aqui encerra a entrada. |
| 3 | `GET /api/rh/meus-vinculos/` | Se a conta é de servidor. | SUAP real: lista paginada; aluno vem com `tipo` em minúsculas (`"aluno"`). |
| 4 | `GET /api/ensino/meus-diarios/` | Diários **abertos** do professor. | Exclusivo de professor: para aluno dá **404**. Formato pela resposta real do CNAT. |
| 5 | `GET /api/ensino/meus-periodos-letivos/` e `GET /api/ensino/meus-diarios/{ano}/{periodo}/` | Diários do período letivo atual. | `meus-periodos-letivos` traz o ano de verdade (`2026`, `2`). |
| 6 | `GET /api/ensino/diarios/{id}/alunos/` | Alunos do diário, se o item 4 não trouxer `participantes`. | SUAP real: 200 com `{id, nome, matricula, email}`, paginado. Funciona até com conta de aluno, então com a do professor também. |
| — | `POST /o/revoke_token/` | Encerrar o token OAuth ao sair. | SUAP real: depois dele, o token dá 401. |

Campos de um diário no item 4 (`MeuDiarioSchema`):

```
id, ano_letivo, periodo_letivo, componente_curricular,
professores[]   {nome, nome_usual, matricula, email, foto}
locais_de_aula[] (texto)
horarios[]      {dia, horario}
participantes[] {nome, nome_social, matricula, email, foto}   (pode vir null)
data_inicio, data_fim, aulas[], materiais_de_aula[]
```

### O que cada campo traz de verdade

| Campo | Formato real | De onde |
|---|---|---|
| `username` do professor | Matrícula SIAPE, 7 dígitos. | Resposta real de professor (CNAT) e código que entra como professor. |
| `tipo_usuario` | `"Servidor (Docente)"`, `"Servidor (Técnico-Administrativo)"`, `"Aluno"`, `"Aluno (Técnico Integrado)"`, `"Prestador"`. | SUAP real (aluno) e testes da suíte SUAP/AVA do IFRN. |
| Vínculo de professor | `categoria: "docente"`, `cargo: "Professor do Ensino Básico, Técnico e Tecnológico"`. | Suíte SUAP/AVA do IFRN. |
| `horarios` | Uma entrada por aula de 45 min, dia por extenso: `{"dia": "Segunda", "horario": "13:00 - 13:45"}`. Nada de códigos como `2M12`. | SUAP real (Pau dos Ferros) e resposta do CNAT. |
| Intervalos | Em Pau dos Ferros: aulas às 13:00, 13:45, (intervalo) 14:50, 15:35, (intervalo) 16:30, 17:15. | SUAP real. |
| `locais_de_aula` | CNAT: `"Laboratório 05 - DIATINF - Informática (CNAT)"`. **Pau dos Ferros: vazio** (`[]`; `local` e `laboratorio` vêm `null`). | SUAP real e resposta do CNAT. |
| `ano_letivo` do diário | **73**: um código interno, não o ano. | Resposta do CNAT. |
| `componente_curricular` | `"TEC.0164 - Seminário de Orientação de Projeto Integrador (Curso 405) - Graduação [30 h/40 Aulas]"`. | Resposta do CNAT. |
| `participantes` | Preenchido (23 alunos); nomes às vezes em CAIXA ALTA ou minúsculas; matrícula de 14 dígitos. | Resposta do CNAT. |
| Paginação | `{"results": [...], "count", "next", "previous"}`; `next` é o endereço completo. | SUAP real. |

### Como o Atalaia usa isso

Código em `crates/suap/src/lib.rs` (cliente), `crates/suap/src/oauth.rs` (navegador) e `crates/professor/src/diarios.rs` (diário → turma).

- **Turmas de hoje**: diários com aula no dia da semana de hoje, pela hora de início. Entre as que começam juntas, a do laboratório desta mesa vem primeiro.
- **Blocos**: aulas seguidas do mesmo dia (ou separadas por até 20 minutos) viram um bloco. Uma tarde de quatro aulas em Pau dos Ferros vira 13:00 às 16:20.
- **Outra turma**: os demais diários, com os dias e horários da semana ("Segunda 07:00 às 08:30").
- **Sala**: a parte antes do primeiro " - " de `locais_de_aula`. Sem sala no SUAP (o normal em Pau dos Ferros), vale o laboratório desta mesa.
- **Disciplina, sigla e nível** saem de `componente_curricular` (POO, BDII, Graduação).
- **Alunos** saem de `participantes`, com o nome social quando existe e os nomes normalizados. Se a lista não vier, o Atalaia pede `diarios/{id}/alunos/` (até 20 diários).
- **Período letivo** pela data (o semestre do calendário; em janeiro e fevereiro, também o 2º do ano anterior). `meus-periodos-letivos` só completa, e só com um ano de verdade.
- **Listas paginadas** seguem o `next` (até 10 páginas).
- **Instabilidade**: um GET sem resposta ou com 5xx é repetido uma vez, depois de 0,6 s. 4xx não se repete.
- **Quem pode entrar**: conta com `tipo_usuario` ou vínculo de servidor. Na versão normal, qualquer outra conta é recusada. Só na versão de demonstração (`--features demonstracao`) a conta de aluno da equipe entra, com turmas simuladas.

## Entrada pelo navegador (OAuth2)

É o botão principal da tela de entrada. A senha não passa pelo Atalaia: o professor entra no próprio site do SUAP, inclusive com verificação em duas etapas ou gov.br, se a conta usar.

1. O Atalaia abre uma porta livre em `127.0.0.1` e o navegador em `/o/authorize/`, com `state` e desafio PKCE (S256).
2. O professor entra no SUAP e clica em **Autorizar** (só na primeira vez; depois o SUAP volta direto).
3. O SUAP volta para `http://127.0.0.1:<porta>/suap/retorno?code=…&state=…`. O Atalaia confere o `state` e mostra no navegador "Pode fechar esta aba".
4. O Atalaia troca o código por um token em `/o/token/` com o `code_verifier`, sem segredo.
5. As chamadas 2 a 6 usam esse token. Ao sair, `/o/revoke_token/` o encerra.

Conferido no SUAP real em 28/11/2026:

- **Aplicativo "Atalaia"** cadastrado no SUAP (id 1887): cliente público, "authorization code", retornos em `127.0.0.1:53682`, `53683` e `53684`. O `client_id` está em `crates/suap/src/oauth.rs` (não é segredo num cliente público). `ATALAIA_SUAP_CLIENT_ID` troca o aplicativo; `ATALAIA_SUAP_CLIENT_SECRET` só é usado se um dia ele for confidencial.
- **Qualquer porta** em `127.0.0.1` é aceita (RFC 8252). **`localhost` é recusado** (`Mismatching redirect URI`).
- **Escopo** `identificacao email`. O token acessa os mesmos endpoints que o JWT, inclusive `/api/ensino/…`. O escopo `ensino`, que aparece em alguns projetos, não existe (`invalid_scope`).
- O token vale **10 h** (36000 s) e tem refresh. O código é de uso único (a segunda troca dá `invalid_grant`).
- O PKCE não é exigido pelo SUAP, mas o Atalaia sempre manda.
- O cadastro de aplicativos fica em `/admin/api/aplicacaooauth2/` (ou `/o/applications/register/`) e aceita contas comuns. O SUAP não mostra o `client_secret` depois de salvar.

Na tela, enquanto espera: "Confirme no navegador…", com **Cancelar**. A espera desiste sozinha em 5 minutos. "Negar" no SUAP e o tempo esgotado têm mensagens próprias. A entrada com matrícula e senha continua logo abaixo, para quando o navegador não for uma opção.

## Revisão de arquitetura

```
painel (crates/professor)
  ├─ Entrar com o SUAP ──► atalaia_suap::entrar_pelo_navegador ─► oauth::preparar / esperar / trocar
  ├─ matrícula e senha ─► atalaia_suap::coletar ─────────────────► POST /api/token/pair
  │                              └──────── ler_tudo(token) ◄────────┘
  │                                   /api/rh/eu/ → meus-vinculos → meus-diarios (+ período) → alunos
  └─ resposta_suap ─► diarios::turmas ─► turmas de hoje + "Outra turma"
```

- **Uma linha de execução só para o SUAP**: a janela nunca espera a rede. A resposta chega por um canal e é tratada no tique de 1 s.
- **Dois jeitos de entrar, um jeito de ler**: senha e navegador só mudam como o token é obtido; `ler_tudo` é o mesmo. Um token guardado também serve (`coletar_com_token`), o que permite testar sem senha.
- **Segredos**: senha e tokens são `Segredo` (o `Debug` mostra `‹segredo›`). O registro em `Documentos/Atalaia` não leva senha, tokens, nomes nem matrículas (`ocultar`, com testes).
- **Falhas separadas**: credenciais, sem conexão, resposta inesperada, acesso negado, tempo esgotado e cancelado. Cada uma tem a sua mensagem na tela.
- **Sem dependência do formato exato**: campos ausentes viram vazio, listas com ou sem paginação são lidas do mesmo jeito, e o painel sempre tem "Outra turma" e "Entrar sem o SUAP".
- **Pontos de atenção**:
  - O login do SUAP pode mudar. A equipe do SUAP tem um projeto público, ainda "em desenvolvimento", para separar o login num Keycloak (`gitlab.ifrn.edu.br/cosinf/suap-auth`). Se isso acontecer, `/api/token/pair` pode deixar de funcionar; a entrada pelo navegador é a que tem mais chance de continuar.
  - O aplicativo OAuth está numa conta de aluno da equipe. Para uso contínuo no campus, convém recadastrá-lo numa conta de servidor ou do NADIC e trocar o `client_id`.

## Revisão de logística

- **Internet**: o PC da mesa precisa alcançar `suap.ifrn.edu.br` (HTTPS). Os PCs dos alunos, não.
- **Navegador**: o padrão do Windows abre sozinho. A volta é para o próprio PC (`127.0.0.1`), então o firewall não interfere.
- **Primeira vez**: o SUAP pede para autorizar o "Atalaia"; nas seguintes, volta direto. Se o navegador já estiver logado no SUAP, a entrada leva poucos segundos.
- **Computador compartilhado**: ao sair do Atalaia, o token é encerrado no SUAP. A sessão do SUAP no navegador continua aberta: o professor deve sair do SUAP no navegador também (vale para qualquer sistema).
- **Sem aula hoje** (reposição, triagem fora do horário): as turmas estão em "Outra turma".
- **SUAP fora do ar**: "Entrar sem o SUAP" e a turma criada à mão (lista colada ou alunos que se identificam ao entrar).
- **Tempo de resposta**: cada chamada levou de 40 a 500 ms no SUAP real; a entrada completa, cerca de 1 s depois do login.

## Como testar

### Testes automáticos

```sh
cargo test -p atalaia-suap -p atalaia
```

- `crates/suap/src/lib.rs`: leitura dos diários no formato real (dados inventados), horários, blocos, componente, sigla, nomes, períodos.
- `crates/suap/src/oauth.rs`: endereço com PKCE e `state`, "Negar", `state` errado, cancelar, tempo esgotado.
- `crates/suap/tests/suap_falso.rs`: um SUAP falso local. Professor entra por senha (com paginação e diário sem alunos) e pelo navegador (PKCE conferido de verdade, sem `/api/token/pair`). O registro não vaza nada.
- `crates/professor/src/diarios.rs`: diário → turma (hoje, outras, sala da mesa).

### No SUAP real, pelo terminal

```sh
cargo run -p atalaia-suap -- --navegador          # como o painel: abre o navegador
cargo run -p atalaia-suap -- 20251094000000       # matrícula e senha (a senha não aparece)
ATALAIA_SUAP_TOKEN=… cargo run -p atalaia-suap -- --token   # com um token já obtido
```

Cada um mostra o que veio e grava `suap-registro-…json` na pasta atual, sem dados pessoais.

### No painel

- `cargo run -p atalaia` e **Entrar com o SUAP**.
- `ATALAIA_SUAP=simulado`: entrada de demonstração, sem internet.
- `ATALAIA_SUAP_URL=…`: outro endereço (o servidor de treinamento `https://treinamento.suapdevs.ifrn.edu.br` tem a mesma API).
- Telas: `ATALAIA_CENA=entrar`, `entrar-navegador`, `entrar-negado`, `entrar-erro`.

### Com uma conta de professor

O professor só entra pelo painel. O Atalaia grava `Documentos/Atalaia/suap-registro-AAAA-MM-DD-HHMMSS.json` (o aviso de "salvo" tem o botão **Abrir**), sem senha, tokens, nomes nem matrículas. Ficam os tipos de vínculo, os cargos, as disciplinas, as salas e os horários. Listas longas param em 3 itens. É isso que fecha o que ainda está em aberto:

1. Se `participantes` vem sempre preenchido em `meus-diarios` (no CNAT veio).
2. Se `meus-diarios` traz os diários do semestre inteiro ou só os "abertos".

Sem o Atalaia, o mesmo dá para ver pelo Swagger do SUAP (`https://suap.ifrn.edu.br/api/docs/`, com o navegador já logado): `GET /api/rh/eu/`, `/api/rh/meus-vinculos/`, `/api/ensino/meus-diarios/` e `/api/ensino/diarios/{id}/alunos/`. Mandar só os códigos (200, 403…) e o formato dos campos, nunca nomes ou matrículas de alunos.

## Projetos consultados

Priorizando os recentes (2026) e os que usam o lado do professor:

| Projeto | O que serviu |
|---|---|
| Sistema de chamada do CNAT (projeto integrador, sem licença) | Resposta real de `meus-diarios` de professor; login de professor por `token/pair`. Só a estrutura foi usada. |
| `suap-ava-suite/djangoapp-painel_ava` (suíte SUAP/AVA do IFRN, novembro/2026) | Valores de `tipo_usuario` e de vínculo de servidor; `meus-vinculos` paginado. |
| `django-by-kelsoncm/django-auth-suap` (novembro/2026) | Escopos OAuth válidos; endpoints de `/api/rh/` e `/api/ensino/`. |
| Intercurso IFRN (NADIC) | OAuth com `identificacao email` lendo `/api/ensino/…`; retorno em `localhost` aceito no cadastro. |
| Outros projetos com OAuth do SUAP (Expotec, Entrelinhas, licenciaturazn, acolhe, IFKey, plusuap) | Cadastro do aplicativo, PKCE aceito, escopos usados (e o `ensino` inválido). |
| Projeto com licença MIT que sincroniza disciplinas do professor | `meus-diarios/{ano}/{periodo}/` com o período pela data. |
| `cosinf/suap-auth` (GitLab do IFRN) | Plano de separar o login do SUAP num Keycloak. |
