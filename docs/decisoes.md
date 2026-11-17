# Registro de decisões

Decisões tomadas durante o desenvolvimento do agente para Windows, na ordem em que apareceram.
Cada uma traz o motivo e o que foi deixado de lado.

| # | Decisão | Motivo | Alternativa descartada |
|---|---|---|---|
| 1 | O agente novo fica em `agente/` (Rust); `atalaia/agente` (Python) permanece só como referência | Rust foi o mais leve nos experimentos; um executável único, sem dependências no laboratório | Evoluir o protótipo Python (60 MB de RAM, depende de PyInstaller) |
| 2 | O painel continua o de `atalaia/painel`, protocolo versão 1 sem alteração | A interface é de outra pessoa da equipe; o agente novo precisa funcionar com o painel de hoje | Protocolo novo com campos tipados |
| 3 | Sem captura de pacotes no Windows; nomes de sites vêm do ETW `DNS-Client` e as conexões do ETW `Kernel-Network` | Captura por soquete bruto custa CPU proporcional ao tráfego (64 % no experimento) e Npcap/WinDivert exigiriam instalar driver (item 11.1 d) | `SIO_RCVALL`, Npcap, WinDivert |
| 4 | Fila em disco como pasta com um arquivo por evento | Vários processos escrevem sem trava (núcleo, vigia); gravação atômica por renomeação; sem SQLite embutido | SQLite (1 MB a mais, um escritor por vez) |
| 5 | TLS com `rustls` e conferência da impressão digital do certificado | Igual ao protótipo; não depende do repositório de certificados do Windows | Schannel |
| 6 | Compilação cruzada a partir do Linux com `cargo-zigbuild` (alvo `x86_64-pc-windows-gnu`); no GitHub Actions, alvo MSVC nativo | A equipe desenvolve em Linux e não tem Windows local | Exigir Windows para compilar |
| 7 | A banca roda no `windows-latest` do GitHub Actions e grava o resultado na branch `banca/resultados` | Não há VM Windows disponível; a branch lateral deixa o resultado acessível por `git fetch` | Artefatos do Actions (exigem autenticação para baixar) |
| 8 | "Cabo puxado" na banca é um repetidor TCP entre agente e painel que para de repassar sem fechar a conexão | No Actions, desligar a placa de rede derruba o próprio executor; o repetidor produz o mesmo silêncio nos dois lados | Desativar o adaptador (só em VM) |
| 9 | Detecção de IA local por sondagem das portas locais (`GET /api/tags`, `/v1/models` em 127.0.0.1) | Nome e porta são fáceis de trocar; o jeito de responder, não | Lista de portas conhecidas (11434, 1234...) |
| 10 | Títulos de janela são comparados **dentro** da sessão do estudante; só o que casa com a lista sai de lá | Privacidade (item 11.1 do edital): o professor não recebe a lista do que o aluno tem aberto | Enviar todos os títulos ao núcleo |
| 11 | Extensão instalada antes da prova é *aviso*; instalada, ativada ou usada durante a prova é *alerta* | O laboratório pode ter o plugin de outra disciplina; o que importa é o uso na avaliação | Alertar por qualquer extensão presente |
| 12 | Conexão a endereço que coincide com serviço bloqueado numa rede de distribuição compartilhada vira *aviso* | O mesmo endereço serve muitos sites; alertar seria acusar sem prova | Ignorar, ou alertar sempre |
| 13 | O agente resolve por conta própria os domínios bloqueados no início da sessão | É o que permite reconhecer acesso com DNS cifrado ou direto pelo IP, sem ler pacotes | Não detectar esses casos |
| 14 | Captura de tela fica fora deste agente | Requisito desejável; exigiria codificar imagem na sessão do aluno e amplia a coleta. O comando do painel recebe "não disponível" | Portar a captura do protótipo |
| 15 | O usuário logado no Windows é enviado como matrícula (`identificacao`) | No laboratório o login é a matrícula; dispensa o aluno de digitar | Janela pedindo a matrícula |
| 16 | O workflow da banca fica num commit separado | O token usado no desenvolvimento não tem o escopo `workflow`; quem tiver, envia esse commit | — |
