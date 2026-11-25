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
| 1:30–2:20 | "Iniciar avaliação": nome, internet "registrar", lista da turma; na máquina do estudante, o aviso e a faixa; no painel, o nome do estudante no cartão | O monitoramento só existe entre iniciar e encerrar; o estudante é avisado; a matrícula vem do login do laboratório e é conferida com a lista da turma |
| 2:20–3:00 | **Burla 1** — abrir o navegador | Alerta em cerca de um segundo, com o nome do programa; balão e som |
| 3:00–3:40 | **Burla 2** — acessar chatgpt.com | Alerta com o domínio e o programa; funciona mesmo que a página nem carregue |
| 3:40–4:20 | **Burla 3** — instalar a extensão do Copilot no VS Code | Alerta "instalada durante a avaliação" |
| 4:20–5:00 | **Burla 4** — encerrar o processo do agente (terminal de administrador) | O painel acusa a queda; o vigia reergue o agente; fica tudo registrado |
| 5:00–5:40 | **Burla 5** — tirar o cabo de rede e recolocar | *Desconectada* em 7 s; na volta, a hora real da queda aparece no histórico |
| 5:40–6:10 | **Burla 6** — conectar um pendrive | Alerta de armazenamento removível |
| 6:10–6:40 | **Burla 7** — ligar o bloqueio ativo em "Regras" e abrir o navegador de novo | O programa é encerrado e o alerta diz isso |
| 6:40–7:20 | Propriedades da máquina: histórico, "Programas abertos", "Marcar como visto" | Consulta só a pedido, registrada no histórico. A captura de tela também é só a pedido, feita pelo agente na sessão do aluno, e aparece no histórico |
| 7:20–8:10 | "Encerrar avaliação" → Relatórios → PDF; "Conferir" | Relatório por estudante; cadeia de hash íntegra |
| 8:10–8:40 | Encerramento | Privacidade: o que não é coletado; remoção completa; limites conhecidos |

Dicas: deixe o som dos alertas ligado; use zoom do navegador em 125% para a gravação; antes de
gravar, faça o roteiro inteiro uma vez para conferir que cada alerta aparece.

Cada trecho do roteiro corresponde a um caso de uso de [`casos-de-uso.md`](casos-de-uso.md):
instalação (UC02), início (UC05, UC06), burlas 1 a 3 e 6 (UC07), burla 4 (UC14), burla 5 (UC15 e
UC16), burla 7 (UC08), propriedades (UC10, UC12) e encerramento (UC17 a UC19).
