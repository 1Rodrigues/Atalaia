# SUAP: o que a API devolve para o professor

A entrada do professor e as turmas de hoje dependem da API do SUAP. Ninguém da equipe tem conta de professor. Por isso, este documento separa duas coisas: o que a documentação oficial garante e o que ainda precisa ser visto numa conta de professor. No fim há dois jeitos de ver: pelo próprio Atalaia ou pelo Swagger do SUAP.

Fonte: `https://suap.ifrn.edu.br/api/openapi.json`, o mesmo arquivo que alimenta `https://suap.ifrn.edu.br/api/docs/`. Lido em 26/11/2026. É OpenAPI 3.1, gerado pelo Django Ninja, "SUAP API 1.0.0".

> A API antiga (`/api/v2/autenticacao/token/`, `/api/v2/minhas-informacoes/meus-dados/`), que aparece em muitos tutoriais, **não existe mais**: responde 404. Os caminhos abaixo são os atuais.

## Endpoints que o Atalaia vai usar

Na ordem em que o painel chama.

| # | Chamada | Para quê |
|---|---|---|
| 1 | `POST /api/token/pair` `{username, password}` → `{username, access, refresh}` | Entrar. `access` vai em `Authorization: Bearer …` nas chamadas seguintes. |
| 2 | `GET /api/rh/eu/` | Nome (`nome_usual`, `nome_social`, `nome`), `tipo_usuario`, `campus`, `identificacao`. |
| 3 | `GET /api/rh/meus-vinculos/` | Se a conta é de servidor: `tipo` e `detalhamento.{cargo, categoria}`. |
| 4 | `GET /api/ensino/meus-diarios/` | Diários **abertos** do professor. |
| 5 | `GET /api/ensino/meus-periodos-letivos/` e `GET /api/ensino/meus-diarios/{ano}/{periodo}/` | Diários de um período letivo. |
| 6 | `GET /api/ensino/diarios/{id}/alunos/` | Alunos do diário (`nome`, `matricula`, `email`), se o item 4 não trouxer `participantes`. |
| — | `POST /api/token/refresh` `{refresh}` | Renovar o token numa avaliação longa. |

Campos de um diário no item 4 (`MeuDiarioSchema`):

```
id, ano_letivo, periodo_letivo, componente_curricular,
professores[]   {nome, nome_usual, matricula, email, foto}
locais_de_aula[] (texto)
horarios[]      {dia, horario}
participantes[] {nome, nome_social, matricula, email, foto}   (pode vir null)
data_inicio, data_fim, aulas[], materiais_de_aula[]
```

Vínculo (`VinculoSchema`): `identificador`, `tipo`, `campus`, `estrangeiro` e `detalhamento`. O `detalhamento` vem de dois jeitos:
- de servidor: `{cargo, categoria}`;
- de aluno: `{curso, modalidade, nivel_ensino, ativo}`.

Conferido no SUAP real: credencial errada no item 1 responde `401 {"detail": "No active account found with the given credentials", "code": "authentication_failed"}`.

## O que já se sabe e o que ainda é aposta

**Certo (pela documentação):**
- Os endpoints existem.
- Aceitam token JWT (`JWTAuth`), token OAuth2 ou a sessão do navegador (cookie `sessionid`).
- Existe um endpoint feito para o professor, `meus-diarios`, e ele traz disciplina, salas, horários e participantes num só lugar.
- O servidor de treinamento `https://treinamento.suapdevs.ifrn.edu.br` tem a mesma API da produção (os mesmos 101 caminhos, conferido em 28/11/2026).

**Confirmado numa resposta real (28/11/2026):** um sistema de chamada feito no CNAT (projeto integrador, repositório público no GitHub) faz o mesmo fluxo do Atalaia (o professor entra com matrícula e senha em `token/pair` e lê `meus-diarios`) e guarda uma resposta real de `meus-diarios`. Um segundo projeto (licença MIT) lê `meus-diarios/{ano}/{periodo}/` com o ano e o semestre da data. Só a estrutura foi usada; nenhum dado de pessoa entrou no Atalaia.

| Dúvida | O que a resposta real mostra |
|---|---|
| 1. O que vai em `username` | A matrícula SIAPE do professor, com 7 dígitos. |
| 2. Login por senha | Funcionou para o professor desse sistema. Contas com verificação em duas etapas ou gov.br continuam sem resposta. |
| 4. `participantes` | Vem preenchido (23 alunos), com `nome`, `nome_social`, `matricula` (14 dígitos), `email` (`@academico.ifrn.edu.br`) e `foto`. Alguns nomes vêm em CAIXA ALTA ou em minúsculas. |
| 5. `horarios` | Uma entrada por aula de 45 minutos, com o dia por extenso: `[{"dia": "Sexta", "horario": "16:30 - 17:15"}, {"dia": "Sexta", "horario": "17:15 - 18:00"}]`. Não usa códigos como `2M12`. |
| 6. `locais_de_aula` | `"Laboratório 05 - DIATINF - Informática (CNAT)"`: sala, setor, descrição e a sigla do campus. |
| Novidade | O `ano_letivo` do diário vem como **73**: é um código interno, não o ano. O período do caminho `meus-diarios/{ano}/{periodo}/` sai da data. |
| Novidade | `componente_curricular` traz código, disciplina, curso, nível e carga: `"TEC.0164 - Seminário de Orientação de Projeto Integrador (Curso 405) - Graduação [30 h/40 Aulas]"`. |
| Paginação | `{"results": [...], "count", "next", "previous"}`; `next` é o endereço completo. |

**Como o Atalaia usa isso** (`crates/suap` e `crates/professor/src/diarios.rs`):
- As aulas seguidas do mesmo dia (ou separadas pelo intervalo de até 20 minutos) viram um bloco: 16:30 às 18:00, 90 minutos.
- "Turmas de hoje" são os diários com aula no dia da semana de hoje, pela hora de início. Entre as que começam juntas, a do laboratório desta mesa (o número de "Laboratório 03" casa com LAB03) vem primeiro.
- Os outros diários vão para "Outra turma", com os dias e horários da semana.
- A sala é a parte antes do primeiro " - " de `locais_de_aula`. A disciplina, a sigla do cartão (POO, BDII) e o nível saem de `componente_curricular`.
- Os alunos saem de `participantes`, com o nome social quando existe. Só quando a lista não vem é que o Atalaia pede `diarios/{id}/alunos/`.
- Períodos consultados: o semestre da data e, em janeiro e fevereiro, também o segundo semestre do ano anterior. `meus-periodos-letivos` só entra se trouxer um ano de verdade.

**Ainda não sabemos:**
1. Se contas com verificação em duas etapas ou que entram pelo gov.br conseguem token por `/api/token/pair`.
2. Os valores de `tipo_usuario`, `tipo` e `categoria` de um professor. O Atalaia considera "servidor" qualquer texto com "servidor".
3. A sigla do campus de Pau dos Ferros em `locais_de_aula` (deve ser `(PF)`; o Atalaia não depende dela).

## Como descobrir

Os dois caminhos respondem as mesmas perguntas. Fazer os dois é melhor: o primeiro é o fluxo de verdade, o segundo não exige confiar no Atalaia.

### 1. Pelo Atalaia (o professor só entra)

A partir desta versão, o painel do professor entra no SUAP de verdade:

- O professor abre o painel e entra com a matrícula e a senha.
- O painel faz as chamadas 1 a 6 e mais `GET /api/rh/servidor-resumido/?matricula=…`, que serve para conferir o formato da matrícula.
- Grava `Documentos/Atalaia/suap-registro-AAAA-MM-DD-HHMMSS.json`. O aviso de "salvo" tem o botão **Abrir**.
- As turmas de hoje e as de "Outra turma" vêm dos diários do professor. A equipe do Atalaia (conta de aluno) continua com as turmas simuladas.

O que o registro guarda:
- **Sem** a senha, **sem** os tokens e **sem** o nome do professor.
- Nomes, e-mails, CPF, fotos, datas e matrículas aparecem só como formato: `‹texto: 3 palavras›`, `‹e-mail›@ifrn.edu.br`, `‹9999999›` (sete dígitos).
- Ficam como vieram os tipos de vínculo, os cargos, as disciplinas, as salas e os horários, que é o que precisamos ver.
- Listas longas (os alunos) param em 3 itens.

O professor pode abrir o arquivo e conferir antes de mandar. O código está em `crates/suap/src/lib.rs`, na função `ocultar`, com testes que garantem que nome, CPF, matrícula e token não vazam.

Outros modos de rodar:
- `ATALAIA_SUAP=simulado` volta à entrada antiga, que aceita qualquer matrícula. Serve para demonstração sem internet.
- Para testar sem o painel, existe `cargo run -p atalaia-suap --bin atalaia-suap -- <matrícula>`. Ele pede a senha sem mostrá-la e grava o mesmo registro na pasta atual.
- **Qualquer um da equipe pode rodar agora com a conta de aluno.** Isso já responde o item 2 para contas comuns e mostra os valores de `tipo_usuario` e `tipo` de aluno.

### 2. Pelo Swagger do SUAP (sem o Atalaia)

O professor usa só o site do próprio SUAP:

1. Entrar normalmente em `https://suap.ifrn.edu.br`.
2. Abrir `https://suap.ifrn.edu.br/api/docs/`.
3. Se já estiver logado no navegador, os `GET` funcionam direto pelo cookie de sessão.
   - Se algum responder 401, usar o token: em **Obtain Token** (`POST /api/token/pair`), clicar em *Try it out*, preencher `username` e `password` e clicar em *Execute*.
   - Copiar o valor de `access`, clicar em **Authorize** no topo e colar em *JWTAuth*.
4. Em cada endpoint abaixo, clicar em *Try it out* e depois em *Execute*:
   - `GET /api/rh/eu/`
   - `GET /api/rh/meus-vinculos/`
   - `GET /api/ensino/meus-diarios/`
   - `GET /api/ensino/meus-periodos-letivos/`
   - `GET /api/ensino/meus-diarios/{ano_letivo}/{periodo_letivo}/`, com o ano e o período atuais, por exemplo 2026 e 2
   - `GET /api/ensino/diarios/{id_diario}/alunos/`, com o `id` de um diário da resposta anterior
5. De cada resposta, mandar o código (200, 403…) e o formato dos campos. **Não mandar nomes, e-mails, CPF nem matrículas de alunos.** Bastam os campos `tipo_usuario`, `tipo`, `categoria`, `cargo`, `locais_de_aula`, `horarios`, a quantidade de `participantes` e quantos dígitos tem a matrícula.
