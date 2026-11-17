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
