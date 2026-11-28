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

## O que é certo e o que ainda é aposta

**Certo (pela documentação):**
- Os endpoints existem.
- Aceitam token JWT (`JWTAuth`), token OAuth2 ou a sessão do navegador (cookie `sessionid`).
- Existe um endpoint feito para o professor, `meus-diarios`, e ele traz disciplina, salas, horários e participantes num só lugar. A ideia central do Atalaia (o professor entra com a conta do SUAP e recebe as turmas com os alunos) tem base na API oficial.

**Ainda não sabemos (só uma conta de professor mostra):**

1. **O que vai em `username`.** O schema diz só "Usuário". Para aluno é a matrícula de 14 dígitos. Para servidor, deve ser a matrícula SIAPE, de 7 dígitos, mas isso não foi visto.
2. **Se o login por senha funciona para todo servidor.** Contas com verificação em duas etapas, ou que entram pelo gov.br, podem não conseguir token por `/api/token/pair`.
3. **Os valores de `tipo_usuario`, `tipo` e `categoria`.** São texto livre no schema, sem lista de valores. O Atalaia hoje considera "servidor" qualquer texto com "servidor".
4. **Se `participantes` vem preenchido** em `meus-diarios`. O campo pode ser `null`. Nesse caso é preciso o item 6, e não sabemos se o professor tem permissão nele.
5. **O formato de `horarios`.** O SUAP costuma escrever horários como códigos, por exemplo `2M12` (segunda, manhã, aulas 1 e 2). O schema diz só `{dia, horario}` em texto. É isso que define quais são "as turmas de hoje".
6. **O formato de `locais_de_aula`.** Por exemplo, "Laboratório 03" ou "LAB-03 (PF)". É assim que o painel liga o diário ao laboratório cadastrado no Atalaia.
7. **`meus-periodos-letivos`.** A descrição diz "do aluno" e pode vir vazio para o professor. Nesse caso, o período atual sai da data de hoje.

A ordem de risco é 2, 4, 5, 6, 1, 3 e 7: os dois primeiros podem quebrar a ideia, os outros só pedem ajuste no código.

## Como descobrir

Os dois caminhos respondem as mesmas perguntas. Fazer os dois é melhor: o primeiro é o fluxo de verdade, o segundo não exige confiar no Atalaia.

### 1. Pelo Atalaia (o professor só entra)

A partir desta versão, o painel do professor entra no SUAP de verdade:

- O professor abre o painel e entra com a matrícula e a senha.
- O painel faz as chamadas 1 a 6 e mais `GET /api/rh/servidor-resumido/?matricula=…`, que serve para conferir o formato da matrícula.
- Grava `Documentos/Atalaia/suap-registro-AAAA-MM-DD-HHMMSS.json`. O aviso de "salvo" tem o botão **Abrir**.
- As turmas de hoje vêm dos diários do professor (`/api/edu/diarios/`): os do dia da semana na tela inicial, os outros em "Outra turma". Sem diário, a tela diz "Nenhuma turma encontrada no SUAP hoje" e oferece "Criar turma".
- Conta que não é de servidor (aluno, por exemplo) é recusada na entrada.

O que o registro guarda:
- **Sem** a senha, **sem** os tokens e **sem** o nome do professor.
- Nomes, e-mails, CPF, fotos, datas e matrículas aparecem só como formato: `‹texto: 3 palavras›`, `‹e-mail›@ifrn.edu.br`, `‹9999999›` (sete dígitos).
- Ficam como vieram os tipos de vínculo, os cargos, as disciplinas, as salas e os horários, que é o que precisamos ver.
- Listas longas (os alunos) param em 3 itens.

O professor pode abrir o arquivo e conferir antes de mandar. O código está em `crates/suap/src/lib.rs`, na função `ocultar`, com testes que garantem que nome, CPF, matrícula e token não vazam.

Outros modos de rodar:
- Na versão de demonstração (`--features demonstracao`), `ATALAIA_SUAP=simulado` volta à entrada antiga, que aceita qualquer matrícula. Serve para demonstrar sem internet.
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
