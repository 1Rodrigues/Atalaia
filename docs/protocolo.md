# Protocolo entre o agente e o painel

O agente novo (`agente/`, Rust) fala a **versão 1** do protocolo, a mesma do painel atual
(`atalaia/painel`). Nada mudou no formato das mensagens: o painel não precisou de ajuste. Este
documento registra o que o agente novo envia de diferente **dentro** do formato existente, para
quem cuida da interface.

A descrição geral (aperto de mão, desafio com HMAC, certificado conferido pela impressão digital)
está em [`arquitetura.md`](arquitetura.md).

## O que é igual

- WebSocket sobre TLS em `wss://painel:8443/agente`; descoberta por UDP na porta 48555.
- `desafio` → `ola` (assinado) → `bemvindo`; depois `sinal` a cada 2 s, `eventos` em lotes de até
  100, confirmados por `recebido`.
- `maquina_id` = primeiros 32 caracteres de `SHA-256(instalação|nome do computador)`.
- Evento: `{id, sessao_id, ts, tipo, gravidade, descricao, detalhes}`.

## O que o agente novo faz de diferente

| Assunto | Comportamento |
|---|---|
| `ola.versao` | `"0.2.0"` |
| `ola.so` | Ex.: `"Windows 11 Pro 24H2 (compilação 26100)"` |
| `sinal.resumo` | `{usuario, em_sessao, auxiliar, fila, agente}`. `fila` = eventos ainda não confirmados. Não há mais `farejador` |
| Sinal de vida | Além do `sinal`, o agente manda um *ping* de WebSocket a cada 2 s; sem nenhuma resposta do painel por 6 s ele dá a conexão como morta e reconecta |
| `identificacao` | Enviada sozinha no início da sessão, com `matricula` = usuário logado no Windows e `nome` vazio. Campo `retomada` (ver "Participação única" abaixo): `true` quando o agente reconecta com o mesmo aluno, no mesmo login e na mesma ligação do computador; `false` num pedido novo. Sem o campo (agente anterior), a máquina que já tinha a prova continua com ela |
| Comando `processos` | Responde `{ok, processos: [{pid, nome, usuario}]}` só com os programas do usuário |
| Comando `captura` | Responde `{ok: false, erro: "captura de tela não é feita por este agente"}` |
| Vigia no lugar do núcleo | Se o núcleo cair durante a avaliação, o vigia conecta com o **mesmo** `maquina_id` até ele voltar. O `resumo` traz `vigia_no_lugar_do_nucleo: true` |
| Política | O agente usa as listas enviadas pelo painel e soma complementos de fábrica (motores de plugins, extensões de navegador, proxies, DNS cifrado, VPN). O que estiver em `dominios_liberados` vence os complementos. Com `internet: "permitidos"`, `dominios_liberados` vira a lista de sites permitidos (*allowed hosts*): todo o resto é suspeito |

## Tipos de evento

`gravidade` continua sendo `info`, `aviso` ou `alerta`. A interface não depende do `tipo`; a lista
serve para filtros e relatórios.

| Tipo | Gravidade | Quando | `detalhes` |
|---|---|---|---|
| `processo_bloqueado` | alerta | Programa da lista do professor foi aberto | `programa, categoria, padrao, pid, caminho, nome_original` |
| `plugin_ia_ativo` | alerta | Plugin de IA em uso numa IDE | `plugin, editor, sinal` (`processo`, `ativacao`, `rede` ou `login`) |
| `extensao_ia` | aviso / alerta | Extensão de IA instalada (aviso se já estava; alerta se apareceu na prova) | `extensao, nome, onde, caminho, estado` |
| `extensao_removida` | info | Extensão de IA removida | `extensao, onde` |
| `site_bloqueado` | alerta / aviso | Acesso a domínio bloqueado (o navegador só por consulta de nome: aviso, e só quando o agente não fecha abas) | `dominio, categoria, programa, pid, via` (`dns`, `ip` ou `ip-compartilhado`; no Ubuntu, `dns` ou `tls`) |
| `site_consultado` | info | O navegador procurou um domínio bloqueado; a aba é conferida e, achada, vira `aba_fechada` | `dominio, categoria, programa, pid, via` |
| `internet` | conforme a regra `internet` | Acesso a site fora das listas | `dominio` ou `ip, porta`; `programa, pid` |
| `site_nao_permitido` | alerta / aviso | Modo `permitidos`: site fora da lista (aviso quando é buscador ou portal acessado pelo navegador) | `dominio, programa, pid, portal` |
| `dns_cifrado` | aviso | Programa usando DNS cifrado | `dominio` ou `ip`; `programa` |
| `janela_ia` | alerta | Janela com palavra da lista no título | `palavra, programa, titulo, foco` |
| `ia_local` | alerta | Servidor de modelos respondendo numa porta local, ou modelo `.gguf` carregado | `porta, programa, servidor` ou `modelo` |
| `programa_portatil` | alerta | Navegador/editor fora do lugar de instalação, ou programa rodando do pendrive | `programa, caminho, origem` |
| `processo_encerrado` | info | Bloqueio ativo encerrou um programa (`encerrar_processos`) | `programa, pid` |
| `armazenamento` | alerta / aviso | Pendrive, disco USB, CD ou unidade de rede | `unidade, classe, rotulo` |
| `armazenamento_removido`, `usb`, `usb_removido` | info / aviso | Dispositivos | `dispositivo` |
| `interface_rede` | alerta / aviso | Rede nova (celular, Bluetooth, VPN, Wi-Fi) ou troca de rede | `classe, nome, descricao` |
| `rede_caiu`, `rede_voltou`, `interface_rede_caiu` | alerta / info | Estado das placas | — |
| `troca_usuario`, `sessao_remota`, `usuario_saiu`, `usuario_voltou` | alerta / aviso / info | Sessões do Windows (no Ubuntu, do logind) | `usuario, sessao` |
| `sessao_wayland` | aviso | Ubuntu: a sessão gráfica é Wayland, sem título das janelas nem captura de tela | `usuario, sessao` |
| `politica_navegador`, `politica_navegador_falhou` | info / aviso | Política dos navegadores aplicada no início da avaliação (ou mudada pelo professor), ou falha ao gravar | `navegadores, bloqueados, permitidos` ou `erro` |
| `maquina_virtual` | aviso | O sistema roda dentro de uma VM | `hipervisor` |
| `relogio_alterado` | alerta | Salto no relógio do sistema | `segundos` |
| `maquina_suspensa` | alerta | Computador dormiu ou hibernou | `segundos` |
| `agente_retomado` | alerta | Agente voltou depois de ficar fora | `segundos, motivo` (`reinicio`, `energia`, `parada`, `encerrado`) |
| `agente_caiu`, `agente_suspenso`, `vigia_caiu` | alerta | Um dos dois serviços parou ou congelou | `segundos` |
| `agente_parando`, `agente_interrompido` | alerta | Parada ordenada (administrador, desligamento, desinstalação) | — |
| `auxiliar_ausente`, `auxiliar_falso` | alerta | Auxiliar da sessão encerrado, suspenso ou imitado | `usuario, sessao` |
| `painel_inacessivel`, `painel_reencontrado`, `painel_falso` | aviso / info | Contato com o painel | `segundos`, `endereco` |
| `detector_indisponivel` | aviso | Um detector não pôde ligar (ex.: ETW recusado) | `detector, erro` |
| `monitoramento_iniciado`, `monitoramento_encerrado` | info | Início e fim nesta máquina | `usuario, agente` |

## Eventos gerados pelo próprio painel

Além dos eventos dos agentes, o painel grava os seus na mesma cadeia. Os de sessão usam
`maquina_id = "painel"`; os outros ficam na máquina a que se referem.

| Tipo | Gravidade | Quando |
|---|---|---|
| `sessao_iniciada`, `sessao_encerrada` | info | Início e fim da avaliação (o fim diz se foi automático, pelo prazo máximo) |
| `politica_alterada` | info | O professor mudou as regras durante a avaliação |
| `desconectada` | alerta | 7 s sem sinal ou conexão caída. A descrição traz a `despedida` do agente, quando houve |
| `reconectou` | info | A máquina voltou; traz os segundos fora do ar |
| `conexao_substituida` | aviso | Uma nova conexão com o mesmo `maquina_id` derrubou a anterior (código 4409) |
| `ip_mudou` | aviso | A máquina voltou de outro endereço durante a avaliação |
| `identificacao` | info | O estudante se identificou, ou o professor associou a máquina a alguém (uma vez por participação) |
| `matricula_desconhecida` | aviso | Matrícula fora da lista da turma |
| `matricula_em_uso` | alerta | A matrícula já está em outra máquina ainda ativa nesta avaliação: a identificação foi recusada. A descrição traz as duas máquinas; `detalhes`: `matricula, em_uso_em, maquina_em_uso, recusada_em` |
| `troca_de_computador` | aviso | Com a autorização do professor, a prova passou de outra máquina para esta; `detalhes`: `matricula, de, maquina_anterior, para` |
| `volta_pedida` | alerta | A prova da matrícula já tinha começado (aqui, antes de reiniciar ou sair da conta, ou em outra máquina) e o aluno pede para continuar nesta. `detalhes`: `matricula, pedido, maquina_anterior, de, para, motivo` |
| `volta_autorizada` | info | O professor autorizou o pedido; `detalhes`: `matricula, pedido` |
| `volta_recusada` | aviso | O professor recusou o pedido (ou cancelou a autorização); `detalhes`: `matricula, pedido` |
| `participacao_retomada` | info | A prova voltou, com autorização, à mesma máquina em que estava |
| `identificacao_apos_entrega` | alerta | A matrícula já entregou a avaliação e tentou entrar de novo; a identificação foi recusada. `detalhes`: `matricula, entregue_em, maquina_entrega, recusada_em` |
| `participacao_indisponivel` | aviso | Não deu para ler ou gravar a participação no banco: a identificação foi recusada (erro no registro nunca dá acesso) |
| `captura_tela` | info | Captura pedida pelo professor, inclusive as que falharam |
| `processos_consultados` | info | O professor pediu a lista de programas abertos |
| `excesso_eventos` | aviso | A máquina passou de 50 eventos/s; no máximo um por minuto |

## Limites que o painel impõe

Estão em [`arquitetura.md`](arquitetura.md#protocolo-agente--painel): conexões pendentes, prazo
do `ola`, tamanho de mensagem, taxa de eventos e de identificações, tamanho de `detalhes` e prazo
de entrega depois do fim. O agente honesto não chega perto de nenhum deles: o canal manda lotes
de até 100 eventos e a identificação só sai quando o usuário logado muda.

Os mesmos limites valem para a central em Rust (`crates/central`), testados contra um agente
falso em `crates/central/tests/brechas.rs`.

## Sugestões para a interface (sem urgência)

- Mostrar `resumo.fila` no cartão da máquina: fila grande = eventos retidos sem rede.
- Tratar `captura` indisponível escondendo o botão quando `versao` começa com `0.2`.
- Se quiser expor os complementos de fábrica ao professor, o agente já aceita as chaves atuais da
  política; chaves novas precisariam passar por `normalizar_politica`, que hoje descarta o que não
  conhece.

## Extensões da integração (v1 + recursos)

Combinado em 24/11/2026 para ligar a interface Slint ao agente. **O aperto de mão continua na
versão 1**: tudo abaixo é acréscimo. Um lado que não conhece um campo ou comando o ignora (ou
responde `comando desconhecido`), então o painel Python e os testes atuais continuam valendo
enquanto a central em Rust não fica pronta.

Quem muda este contrato avisa o outro antes, no grupo, e muda este arquivo no mesmo commit.

### `ola` ganha dois campos

```json
{"t": "ola", ...,
 "local": {"laboratorio": "LAB3", "pc": 12},
 "recursos": ["mensagem", "bloquear_tela", "captura", "encerrar", "abas", "fechar_aba", "janela", "pausa"]}
```

- `local`: lugar escolhido na instalação (`null` se não foi informado). A central usa para pôr a
  máquina na planta; o professor ainda pode mover.
- `recursos`: o que este agente sabe fazer. A interface esconde o botão do que não estiver aqui.

### Painel → agente

| Mensagem | Campos | O que o agente faz |
|---|---|---|
| `sessao` (já existe) | `estado`: `iniciada` ou `encerrada` (como hoje); `sessao.pausada: bool`; `sessao.limite` atualizado | **A pausa não muda o `estado`**: o agente atual trata qualquer `estado` diferente de `iniciada` como fim da sessão. A central reenvia `iniciada` com `pausada: true`; o agente congela o cronômetro e cobre a tela do aluno com "Avaliação pausada" (como `bloquear_tela`), mas os detectores continuam ligados. `pausada: false` libera a tela. "Mais tempo" e a retomada reenviam `iniciada` com o novo `limite` |
| `aluno` | `matricula, nome, aceito: true`; ou `recusado, motivo` (e `aguardando, matricula_pedida`) | Resposta da central à `identificacao` (ou à matrícula informada no app): o nome que o app do aluno mostra em "Você é Fulano?". `nome` vazio = matrícula fora da turma. Ver "Participação única" abaixo |
| `entrega` | `matricula, estado, entregue_em, maquina` | Resposta a uma entrega repetida: a que ficou registrada |
| `comando` `mensagem` | `texto, de` | Mostra a mensagem no app do aluno. Responde `{ok}` quando foi exibida |
| `comando` `bloquear_tela` | `bloquear: bool, texto` | Cobre a tela do aluno (ou libera). `{ok}` |
| `comando` `chamado_atendido` | — | Tira o "Chamando" do app do aluno. `{ok}` |
| `comando` `captura` | `largura_max` (padrão 1600) | Responde `{ok, formato: "jpeg", largura, altura, imagem: <base64>}`. Só durante a sessão |
| `comando` `encerrar` | `pid` | Encerra o programa do usuário. `{ok}` ou `{ok: false, erro}`. Gera `processo_encerrado` com `motivo: "professor"` |
| `comando` `abas` | — | `{ok, navegadores: [{programa, pid, abas: [{titulo, ativa, dominio}]}]}`. `dominio` só vem na aba ativa (barra de endereço); nas outras é `null` |
| `comando` `fechar_aba` | `pid, titulo` | Fecha a aba por UI Automation. `{ok}` ou `{ok: false, erro}` |

#### Participação única

Cada matrícula tem **uma participação** por avaliação (`participacoes`, chave sessão +
matrícula), num de três estados: `em_andamento` (a prova está numa máquina),
`aguardando_autorizacao` (o aluno pediu para continuar e o professor ainda não decidiu) e
`entregue` (final). A primeira identificação aceita abre a participação na máquina; duas
máquinas pedindo a mesma matrícula ao mesmo tempo dão uma participação só (a outra é recusada).
Encerrada a avaliação, ninguém entra; uma avaliação nova começa sem participações.

Resposta aceita:

```json
{"t": "aluno", "matricula": "20231234", "nome": "Ana Lima", "pedir_nome": false, "aceito": true}
```

**Continua sozinha** a prova da máquina em que ela está quando:

- a identificação se repete na mesma conexão (o aluno digitou de novo, o login reenviou);
- o agente reconecta (rede caiu, painel reiniciou, núcleo reiniciou) e manda `retomada: true`:
  o agente guarda em `aluno.json` quem está identificado, com o login do Windows e a hora em que
  o computador ligou, e só diz que é retomada no mesmo login e na mesma ligação;
- o agente é de uma versão anterior e não manda `retomada`.

**Espera o professor** toda nova identificação (`retomada: false`) de uma matrícula que já
começou: na mesma máquina depois de reiniciar ou sair da conta, ou em outra máquina quando a da
prova está fora do ar há mais de 2 min ou com outra identificação. A participação vai para
`aguardando_autorizacao`, a central grava o pedido (`autorizacoes`), avisa o professor
(`volta_pedida`, com o aluno, a máquina anterior, a que pede e o motivo) e responde:

```json
{"t": "aluno", "matricula": "", "nome": "", "recusado": true, "aguardando": true,
 "matricula_pedida": "20231234", "motivo": "Sua avaliação começou no LAB03-PC01."}
```

Na mesma máquina, o motivo é "Sua avaliação já tinha começado neste computador e foi
interrompida.". O app mostra "Aguardando o professor autorizar sua volta" com o motivo. O mesmo
pedido repetido (o agente reconectou) recebe a mesma espera, sem outro alerta; um pedido de
outra máquina toma o lugar do anterior, e quem esperava recebe "Esta matrícula passou a ser
usada no LAB03-PC03. Chame o professor.". Se a máquina da prova volta só da queda da linha
(`retomada: true`), ela continua e o pedido em aberto cai do mesmo jeito.

A autorização vale para aquela avaliação, aquela participação e a máquina que pediu, **uma vez**:
cai quando é usada, recusada, substituída por outro pedido, quando o aluno entrega ou quando a
avaliação termina. Fica no banco, então o painel fechado e aberto no meio não a perde.

- **Autorizar** (detalhes do aluno no painel, `Central::autorizar_volta`): com a máquina que
  pediu conectada, ela recebe na hora a resposta aceita; fora do ar, recebe na próxima
  identificação. Em outra máquina, a prova passa para ela (`troca_de_computador`); a anterior
  perde o aluno: o que ela mandar depois não vale pela participação, e se ela voltar recebe a
  recusa "Sua avaliação continua no LAB03-PC02.". Na mesma máquina, fica
  `participacao_retomada`.
- **Recusar** (`Central::recusar_volta`): a máquina que pediu fica sem o aluno e recebe a recusa
  "O professor não autorizou. Chame o professor."; fica o aviso `volta_recusada`. O aluno pode
  pedir de novo.

**Recusada sem pedido:** com a máquina da prova ativa (conectada, ou desconectada há menos de
2 min), outra máquina recebe

```json
{"t": "aluno", "matricula": "", "nome": "", "recusado": true,
 "motivo": "Esta matrícula já está em uso no LAB03-PC01. Chame o professor."}
```

e o professor recebe o alerta `matricula_em_uso`. Passados os 2 min sem a máquina da prova
voltar, a mesma identificação vira pedido de autorização (nunca troca sozinha).

**Entregue é final.** A primeira entrega da participação, feita na máquina em que a prova está,
grava `entregue_em` e o id do evento. Duplo clique, reenvio com o mesmo id ou com outro, de
outra conexão ou de outra máquina: nenhuma segunda entrega, contagem ou linha de relatório, e a
máquina que repete recebe a entrega registrada:

```json
{"t": "entrega", "matricula": "20231234", "estado": "entregue", "entregue_em": 1764000000.0, "maquina": "LAB03-PC01"}
```

Nova identificação da matrícula que entregou, de qualquer máquina, é recusada com "Você já
entregou esta avaliação." e alerta `identificacao_apos_entrega`. Reabrir uma participação
entregue não existe.

O professor, ao associar a máquina a alguém (`Central::identificar`), segue as mesmas regras e
não autoriza nada sem querer: a matrícula que já começou em outra máquina dá erro, com o motivo.
Erro ao ler ou gravar a participação no banco nunca dá acesso: a identificação é recusada com
"Não foi possível conferir sua matrícula agora. Chame o professor." e fica o aviso
`participacao_indisponivel`.

Presença e entregas de uma avaliação contam participações, não máquinas: quem trocou de
computador conta uma vez.

`matricula` vai vazia nas recusas e na espera de propósito: o app anterior, que não conhece
`recusado` nem `aguardando`, trata a resposta como conta genérica do laboratório e pede a
matrícula. A máquina é nomeada pelo lugar na planta ("LAB03-PC01") ou, sem ele, pelo apelido
ou nome do computador.

As identificações de uma máquina (login e matrícula informada) seguem o limite de uma a cada
5 s.

### Agente → painel

| O quê | Formato | Observação |
|---|---|---|
| Janela em foco | `sinal.resumo.janela = {programa, titulo}` | A cada sinal (2 s), só durante a sessão. Não vira evento, para não encher o registro |
| Chamado | evento `chamado`, `info` | Aluno apertou "Chamar professor" |
| Chamado cancelado | evento `chamado_cancelado`, `info` | |
| Entrega | evento `entrega`, `info` | Aluno confirmou "Terminei" |
| Aba fechada | evento `aba_fechada`, `alerta` | `dominio, programa, pid, motivo` (`politica` ou `professor`). Com `pagina_bloqueio`, o agente abre `bloqueado.html` no lugar |
| Ciente | evento `aviso_aceito`, `info` | O aluno leu o aviso de monitoramento |

### Política: chaves novas

| Chave | Tipo | Padrão | Uso |
|---|---|---|---|
| `fechar_abas` | bool | `true` | Site bloqueado ou fora da lista: registrar **e** fechar a aba |
| `pagina_bloqueio` | bool | `true` | Depois de fechar, abrir a página "Este site é bloqueado pelo Atalaia" |
| `detectar_usb`, `detectar_vm`, `detectar_extensoes` | bool | `true` | Os interruptores de "Detecções" das configurações |
| `politica_navegador` | bool | `true` | Gravar a lista de sites como política gerenciada dos navegadores durante a avaliação ("Bloquear sites no próprio navegador") |

O painel Python descarta chaves que não conhece (`normalizar_politica`); a central em Rust as
repassa.

### Canal entre o núcleo e o app do aluno

O app do aluno (`atalaia-aluno.exe`, Slint) passa a ser o auxiliar: o núcleo o abre na sessão do
estudante e confere o executável, como hoje. A conversa é JSON por linha no mesmo canal nomeado.

No Ubuntu, o mesmo contrato corre num socket Unix (`/run/atalaia/sessao.sock`, uma linha JSON por
mensagem nos dois sentidos). O núcleo confere o executável do outro lado pelo kernel
(`SO_PEERCRED`) e o app confere que do outro lado está o root. O app não fecha abas no Ubuntu
(`fechar_aba` responde com o motivo): quem barra o site é a política do navegador. Os recursos
anunciados no `ola` são `mensagem, bloquear_tela, captura, abas, janela`.

| Direção | `t` | Campos |
|---|---|---|
| núcleo → aluno | `sessao` | `estado, disciplina, turma, professor, inicio, limite` |
| núcleo → aluno | `aluno` | `matricula, nome`; recusada: `recusado: true, motivo`; à espera do professor: também `aguardando: true` |
| núcleo → aluno | `mensagem`, `bloquear_tela`, `chamado_atendido` | iguais aos comandos acima |
| núcleo → aluno | `site_bloqueado` | `dominio` (a pílula fica âmbar) |
| aluno → núcleo | `ciente`, `chamar`, `cancelar_chamado`, `terminei` | — |
| aluno → núcleo | `nao_sou_eu` | — (vira evento `aviso` para o professor conferir) |

Captura, lista de abas, fechar aba, janela em foco e a comparação de títulos (o que o auxiliar
Win32 faz hoje) precisam rodar na sessão do aluno. Esse código fica na biblioteca
`agente/sessao` (crate `atalaia-sessao`), que também cuida do canal nomeado. O app do aluno só
mostra a tela e usa esta API:

```rust
pub fn conectar() -> Result<Sessao, String>;   // abre o canal e liga as tarefas de fundo
impl Sessao {
    pub fn proxima(&self) -> Option<ParaTela>; // sem bloquear; o app chama a cada quadro/tique
    pub fn enviar(&self, acao: DoAluno);
}
pub enum ParaTela {
    Sessao { estado: String, disciplina: String, turma: String, professor: String, inicio: f64, limite: Option<f64> },
    Aluno { matricula: String, nome: String },
    AlunoRecusado { motivo: String },                 // em uso, já entregou, prova em outra máquina, não autorizado
    AlunoAguardando { motivo: String },               // à espera da autorização do professor
    Mensagem { texto: String, de: String },
    BloquearTela { bloquear: bool, texto: String },   // também usado na pausa
    ChamadoAtendido,
    SiteBloqueado { dominio: String },
    Encerrar,                                         // o núcleo mandou o app fechar
}
pub enum DoAluno { Ciente, Chamar, CancelarChamado, Terminei, NaoSouEu }
```

No canal, `sessao.estado` pode ser `iniciada`, `pausada` ou `encerrada` (o agente traduz o campo
`pausada` da central). Os textos vêm da sessão que a central manda: `disciplina` = `sessao.nome`
(título da avaliação), `turma` = `sessao.turma` (`"SIGLA · Disciplina"`; a pílula mostra a parte
antes do `·`) e `professor` = `sessao.professor`; `inicio` como na central e `limite` =
`sessao.fim_previsto`.

**Sessão para o agente** (combinado em 24/11, proposta do Rodrigues): além de `id, nome, inicio,
limite, politica, pausada`, vão `turma`, `professor` e `fim_previsto`. `limite` continua sendo o
prazo máximo de segurança (duração + 30 min, empurrado pelas pausas): é ele que encerra a sessão
no agente se a central sumir. `fim_previsto` = início + duração (com o tempo acrescentado) +
pausas já encerradas: é o fim que o aluno vê. O formato de cada linha está em `agente/sessao/src/mensagens.rs`, usado
pelo núcleo e pelo app; `DoAluno::evento` diz o evento que cada ação do aluno vira.

Os comandos `captura`, `abas`, `fechar_aba` e o envio da janela em foco ficam por conta da
biblioteca, em segundo plano: o app não precisa saber deles. Fora do Windows, `conectar()` aceita
a variável `ATALAIA_SESSAO_SIMULADA=1` e devolve uma sessão que solta uma sequência de exemplo, para
a tela ser desenvolvida no Linux.

### Nome fora da lista e retomada do app

O aluno envia `{"t":"informar_nome","nome":"Ana Lima"}` pelo canal local; o agente registra
`nome_informado` e a central associa o nome à matrícula já identificada. Nome da lista ou
informado pelo professor tem precedência. `participantes.nome_origem` distingue `lista`,
`professor`, `windows` e `aluno`; as duas últimas origens são mostradas como não conferidas.

Na mesma avaliação, após `ciente`, o núcleo guarda a confirmação junto ao retrato da tela.
Quando o app reconecta, recebe identidade, bloqueio, sessão e então `{"t":"monitorado"}`.
Trocar de matrícula, negar a identidade ou encerrar limpa essa confirmação.

A resposta ao estado local pode incluir `regras_de_site`, com `bloqueados`, `complementos`,
`liberados`, `sistema` e `somente_permitidos`; `null` desliga a verificação local de abas.
A sessão devolve `abas_fechadas` no estado seguinte para registrar os fechamentos automáticos.
Os comandos de captura, listagem e fechamento pedidos pelo professor continuam disponíveis.
