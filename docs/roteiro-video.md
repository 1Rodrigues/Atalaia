# Roteiro do vídeo de demonstração (até 10 minutos)

O edital (item 7.1 c) pede o painel do professor e a detecção de **no mínimo 3 tentativas de
burla**. Este roteiro mostra 7, em cerca de 8 minutos, com folga.

**Preparação**: dois computadores (ou um computador e uma máquina virtual) na mesma rede, em
equipamento próprio ou laboratório autorizado (item 11.2). Painel instalado em um, agente no outro.
Grave a tela do professor; se possível, mostre a do estudante em um canto ou alterne.

| Tempo | O que mostrar | O que dizer |
|---|---|---|
| 0:00–0:40 | Título; a sala vazia no painel | O problema: uso de IA em avaliações práticas. A proposta: agente em cada máquina, painel no professor, tudo na rede local |
| 0:40–1:30 | "Instalar agentes" → código; rodar `instalar-agente` na máquina do estudante; ela aparece na sala | Instalação em um comando; pareamento por código; o agente acha o painel sozinho |
| 1:30–2:20 | "Iniciar avaliação": nome, internet "registrar", lista da turma; na máquina do estudante, o aviso e a matrícula | O monitoramento só existe entre iniciar e encerrar; o estudante é avisado e se identifica |
| 2:20–3:00 | **Burla 1** — abrir o navegador | Alerta em cerca de um segundo, com o nome do programa; balão e som |
| 3:00–3:40 | **Burla 2** — acessar chatgpt.com | Alerta com o domínio e o programa; funciona mesmo que a página nem carregue |
| 3:40–4:20 | **Burla 3** — instalar a extensão do Copilot no VS Code | Alerta "instalada durante a avaliação" |
| 4:20–5:00 | **Burla 4** — encerrar o processo do agente (terminal de administrador) | O painel acusa a queda; o vigia reergue o agente; fica tudo registrado |
| 5:00–5:40 | **Burla 5** — tirar o cabo de rede e recolocar | *Desconectada* em 7 s; na volta, a hora real da queda aparece no histórico |
| 5:40–6:10 | **Burla 6** — conectar um pendrive | Alerta de armazenamento removível |
| 6:10–6:40 | **Burla 7** — ligar o bloqueio ativo em "Regras" e abrir o navegador de novo | O programa é encerrado e o alerta diz isso |
| 6:40–7:20 | Propriedades da máquina: histórico, "Capturar tela", "Programas abertos" | Captura só a pedido, registrada no histórico |
| 7:20–8:10 | "Encerrar avaliação" → Relatórios → PDF; "Conferir" | Relatório por estudante; cadeia de hash íntegra |
| 8:10–8:40 | Encerramento | Privacidade: o que não é coletado; remoção completa; limites conhecidos |

Dicas: deixe o som dos alertas ligado; use zoom do navegador em 125% para a gravação; antes de
gravar, faça o roteiro inteiro uma vez para conferir que cada alerta aparece.
