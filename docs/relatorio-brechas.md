# Relatório: brechas do painel, correções e teste da interface

Branch: `feature/brechas-painel`, a partir de `feature/sites-permitidos` (b0f18e3), em 21/11/2026.

A revisão olhou o painel (`atalaia/painel`) e a ponte do agente Python com o auxiliar de tela
(`atalaia/agente/ponte.py`) partindo de uma premissa: **o agente pode estar adulterado**. O
estudante tem a máquina na mão e consegue extrair o token. Então nada do que chega de um agente
é confiável: números podem vir como NaN, textos como listas e ids como caminhos de arquivo.

Resultado: 24 itens, dos quais 21 foram corrigidos e 3 ficaram como sugestão. Cada correção
tem teste de regressão. Antes da correção o teste falha, e depois passa.

| Arquivo de teste | O que cobre |
|---|---|
| `tests/test_brechas.py` | Um ou mais testes por item, contra o painel real (TLS, pareamento, banco) |
| `tests/test_fuzz_agente.py` | Fuzz com hypothesis das mensagens do agente e do `ola` |
| `tests/test_interface.py` | A tela num Chromium sem janela (Playwright). Pula se o navegador não estiver instalado |

Suíte: **133 testes passando e 1 pulado** (o PDF com 50 mil eventos, que roda com
`ATALAIA_TESTES_LENTOS=1`). Antes desta branch, 48 passavam e 1 falhava
(`test_programa_que_se_passa_pelo_auxiliar_e_recusado`), e essa falha era a brecha 7.

## Prioridades

| Prioridade | Itens | Critério |
|---|---|---|
| P0 · antes de usar em prova | 1, 2, 3, 12, 13, 14 | Derrubam o painel, impedem iniciar a sessão ou adulteram o registro de uma sessão encerrada |
| P1 · logo em seguida | 4, 5, 6, 8, 9, 15, 16, 17, 18, 19 | Dados errados na tela ou no relatório, falsas quedas, erro 500, injeção no CSV |
| P2 · endurecimento | 7, 10, 11, 20, 21, 22, 23, 24 | Ataques que exigem o token, que só valem em desenvolvimento, ou garantias do relatório |

## Brechas e correções

| # | Brecha | Impacto | Correção | Situação |
|---|---|---|---|---|
| 1 | NaN e Infinity vindos do agente (`ts`, `detalhes`, `resumo`, `usuario`) | O `JSON.parse` da tela falha (`Unexpected token 'N'`). O SQLite grava NaN como NULL, o hash deixa de bater e **a sessão inteira passa a aparecer como "Violada"** | `validacao.ler_json` troca NaN por uma marca inválida, que descarta só o campo afetado (o id é confirmado para não prender a fila do agente). `allow_nan=False` na difusão, na API e no banco | Corrigida |
| 2 | `id`, `tipo`, `gravidade` ou `detalhes` com o tipo errado | `sqlite3.ProgrammingError` não tratado derruba a conexão do agente | `validar_evento` num lugar só, mais `sqlite3.Error` no `except` | Corrigida |
| 3 | `ola` ou mensagem que não é objeto JSON | `AttributeError` em `tratar_agente` | O `ola` inválido fecha a linha com 4400, e as outras mensagens inválidas são ignoradas | Corrigida |
| 4 | Corpo inválido na API da interface | Erro 500, e `duracao_min` em texto devolvia a mensagem crua do Python. `normalizar_politica` lia um texto letra por letra | `_corpo()` responde 400, `duracao_min` tem mensagem própria e cada campo da política tem o tipo conferido | Corrigida |
| 5 | Captura com base64 inválido ou sem imagem | Erro 500 e arquivo gravado sem checar o conteúdo | `b64decode(validate=True)`, exige JPEG (`FF D8 FF`), teto de 8 MB e a falha fica registrada | Corrigida |
| 6 | CSV com fórmula e `?maquina=` cru no cabeçalho | Um título de janela `=HYPERLINK(...)` vira fórmula no Excel | Apóstrofo nas células que começam com `= + - @ \t \r`. O nome do arquivo usa só `[A-Za-z0-9-]` | Corrigida |
| 7 | Auxiliar falso aceito fora do executável | Bastava "atalaia" na linha de comando (até no caminho do venv). Quando não dava para conferir, a conexão também era aceita | Exige o mesmo interpretador e a invocação exata. Na dúvida recusa e avisa, e a troca de conexão vira evento | Corrigida |
| 8 | Máquina "fantasma" ao remover | O encerramento da linha gravava alerta "desconectada" e devolvia a máquina à tela | A linha é desligada antes de fechar (4410). Se o agente continuar ligado, a máquina volta como nova, e a tela avisa isso | Corrigida |
| 9 | Ronda frágil | Uma exceção matava a detecção de quedas e o encerramento automático | `try/except` em cada volta, e a tarefa é religada se morrer | Corrigida |
| 10 | Cache de janelas sem limite | Cada `sessao_id` inventado ocupava memória para sempre | Só guarda sessões encerradas que existem. Ids fora de `[0-9a-f]{32}` nem consultam o banco | Corrigida |
| 11 | Integridade de sessão inexistente | Respondia "íntegro, 0 eventos" | 404 | Corrigida |
| 12 | `detalhes` maior que 4000 caracteres | O JSON era cortado no meio **depois** de serializar. A sessão não abria mais (tela, relatórios e até o reinício do painel), e o gatilho do banco impedia consertar | Limite aplicado antes de serializar (`{"truncado": true, ...}`) e leitura tolerante para as linhas antigas | Corrigida |
| 13 | `resumo` que não é dicionário | `iniciar_sessao` falhava **depois** de criar a sessão: erro 500, agentes não avisados e "já existe uma sessão" na nova tentativa. Uma máquina bastava para travar a prova | `validar_resumo`, e a identificação roda num `try` por máquina | Corrigida |
| 14 | Eventos injetados em sessão encerrada | Quem fez a prova de ontem conhece o id dela e podia escrever nela hoje, com a cadeia "íntegra" | Só aceita entrega de máquina que participou, até 30 min após o fim (`PRAZO_ENTREGA_POS_FIM`), com a marca "entregue após o fim". `TOLERANCIA_FIM` passa a ser usada | Corrigida |
| 15 | Tela e contadores congelados após 5000 eventos | `estado()` mostrava os eventos 4601 a 5000, e a recontagem saía errada | `eventos_recentes()` com `ORDER BY seq DESC` e `contagem()` agregada no banco | Corrigida |
| 16 | Relatório travando o laço | PDF ou CSV grande parava os sinais, e a ronda marcava **todas** as máquinas como desconectadas | `asyncio.to_thread` com conexão SQLite só de leitura, e uma transação por lote de eventos | Corrigida |
| 17 | Avalanche de eventos e identificações | Banco crescendo sem limite e tela inundada | 50 eventos/s com rajada de 500 e 1 identificação a cada 5 s. O excedente **não é confirmado**, então o agente honesto reenvia depois e não perde nada. Um único aviso por minuto | Corrigida |
| 18 | `maquina_id` sem formato | `../` virava caminho de arquivo da captura e `/` quebrava as rotas | `^[A-Za-z0-9_-]{8,64}$` no `ola`, e o arquivo da captura recebe nome uuid | Corrigida |
| 19 | Conexões não autenticadas sem limite | Esgotavam a memória e os sockets do professor (12 MB por mensagem, 10 s de espera) | No máximo 64 pendentes no total e 8 por IP, 5 s para o `ola` e mensagem de até 4 MB | Corrigida |
| 20 | Uma máquina se passando por outra | Derrubava a vítima em silêncio e mandava eventos em nome dela | *Mínimo:* AVISO `conexao_substituida` e `ip_mudou`. *Ideal:* pareamento por máquina (TOFU) | Mínimo feito; TOFU fica como sugestão |
| 21 | Lacre só vale guardado fora do banco | Quem tem o `atalaia.db` refaz a cadeia inteira | `hash_final` e `total_eventos` gravados no encerramento, mostrados ao professor ("Copiar lacre") e conferidos na tela e no PDF, cujo texto foi ajustado. *Opcional:* HMAC com chave fora do banco | Feito; HMAC fica como sugestão |
| 22 | Resposta de comando sem conferir a origem | Qualquer agente podia resolver o comando de outro | `pendentes` guarda a máquina. A lista de processos é validada e agrupada (o agente Rust manda um item por processo) | Corrigida |
| 23 | Interface local sem autenticação | Qualquer usuário do PC do professor controla o painel | Segredo de uso único na URL trocado por cookie `HttpOnly; SameSite=Strict` | Sugestão (opcional) |
| 24 | Testes que faltavam | — | Regressões, fuzz com hypothesis e PDF de 10 mil eventos (50 mil quando os testes lentos estão ligados) com sinais simultâneos | Feito |

Durante o teste da interface apareceu mais um defeito, também corrigido: a coluna "Máquinas" da
lista de relatórios contava o próprio painel como máquina da sala.

![Sessão de antes da correção: um único evento com hora NaN deixa o registro "Violado"; a "Prova 2" é a sessão que ficou pela metade por causa de um resumo em lista](imagens/brechas-nan-violado.png)

*Dados gravados pelo código antigo, abertos no painel corrigido. A "Prova de teste da interface"
recebeu um evento com hora NaN e aparece como violada. A "Prova 2" é a sessão criada pela metade
quando um agente mandou o `resumo` em forma de lista (brecha 13).*

## Teste da interface

Como foi feito: painel com dados temporários e `ferramentas/simulador.py` com 8 máquinas.
O percurso foi feito num Chromium sem janela, antes e depois das correções:

- iniciar no modo "Somente sites permitidos";
- abrir uma máquina, capturar a tela e ver os programas abertos;
- relatórios e "Conferir";
- encerrar;
- teclado (Tab, Enter, Esc);
- larguras de 1280, 1024 e 768 px.

Depois, a parte reproduzível virou `tests/test_interface.py`.

| Situação | Antes | Depois |
|---|---|---|
| Agente manda evento com hora NaN | Aba aberta: `Unexpected token 'N'` e o evento some. Ao recarregar, a hora aparece como 21:00:00 e a sessão como "Violada" | O evento é descartado, a tela segue normal e o registro fica íntegro |
| Agente manda `resumo` em lista e o professor clica em Iniciar | Erro 500. A segunda tentativa responde "já existe uma sessão em andamento", com uma sessão fantasma | A sessão inicia e os agentes são avisados |
| Esc depois de "Programas abertos" | Não fecha: o foco se perdeu no redesenho | Fecha a janela de cima |
| Clique duplo em Capturar ou Programas | Dois pedidos. A janela redesenhada recriava o botão já habilitado | O botão fica em "Aguarde..." até a resposta, mesmo com redesenho |
| Erro ao encerrar, renomear, remover ou abrir relatórios | Engolido (`.catch(() => {})`) | Aparece no rodapé da janela |
| Enter num diálogo | Não fazia nada | Aciona o botão padrão (Iniciar, OK, Encerrar) |
| Encerrar | Abria direto os relatórios | Mostra o lacre para guardar e avisa se ainda há máquina com alerta não visto |
| Relógio da sessão | Relógio do navegador | Relógio do painel (`estado.agora`) |
| Console do navegador | — | Sem erros no percurso completo |

![Encerramento com o lacre do registro](imagens/interface-lacre.png)

## Sugestões de UI/UX (não implementadas)

1. **Barra de ferramentas compacta abaixo de ~900 px.** Em 768 px, "Encerrar avaliação" e
   "Instalar agentes" quebram em duas linhas, o nome da avaliação some (fica só o relógio) e a
   barra de status corta "Monitorando: ...". Uma saída é usar só ícones com dica (`title`) e
   mostrar o nome da avaliação numa segunda linha.
   ![Painel em 768 px](imagens/interface-768px.png)
2. **Progresso da captura.** Hoje há o "Aguarde..." e o cursor de espera. Uma barra com o tempo
   restante (até 15 s) e um "Cancelar" ajudariam em rede lenta.
3. **Foco preso no diálogo.** O Tab sai da janela modal e vai para a sala atrás dela. Prender o
   foco dentro da janela (primeiro e último elemento) e marcar o fundo com `inert`.
4. **Busca na sala.** Um campo "Buscar por nome, matrícula ou máquina" acima da grade, útil com
   40 máquinas.
5. **Ações bloqueadas sem contato.** Quando a tela perde o WebSocket ("Sem contato com o
   painel"), os botões continuam ativos e as ações falham. Seria melhor desabilitá-los e mostrar
   uma faixa no topo.
6. **Contraste.** O cinza das descrições nos cartões (`small`) e das dicas fica perto do limite
   de 4,5:1 sobre o bege do XP. Vale medir e escurecer um tom.
7. **Encerramento com pendências listadas.** Além da contagem, listar *quais* máquinas ainda têm
   alerta não visto, com um link para abrir cada uma.
8. **Atalhos de teclado.** Setas para navegar entre os cartões, `V` para "marcar como visto" na
   máquina aberta e `F` para alternar os filtros.
9. **Máquina removida que reconecta.** Hoje ela volta como "máquina nova". Uma lista de "máquinas
   bloqueadas" até o professor liberar daria mais controle (brecha 8).
10. **Pareamento por máquina (TOFU), HMAC do lacre e login local.** São as partes opcionais das
    brechas 20, 21 e 23. As três mudam o protocolo ou a instalação, por isso ficaram fora desta
    branch.

## Como rodar

```sh
python -m pytest -q                         # suíte completa (pula a interface sem Playwright)
pip install playwright hypothesis && python -m playwright install chromium
ATALAIA_TESTES_LENTOS=1 python -m pytest -q tests/test_brechas.py -k pdf_grande
```
