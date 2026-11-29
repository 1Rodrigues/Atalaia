# Aviso aos estudantes — avaliação monitorada

*(Texto para o professor ler ou projetar antes de iniciar a avaliação — item 11.3 do edital.)*

Durante esta avaliação, os computadores deste laboratório estão sendo monitorados pelo
**Atalaia**, uma ferramenta do NADIC/IFRN.

**O professor é avisado se, durante a prova:**

- for aberto um programa não autorizado (navegador, aplicativo de mensagem, assistente de IA,
  acesso remoto, máquina virtual);
- houver acesso à internet ou a serviços de inteligência artificial;
- for instalada ou usada uma extensão de IA no editor de código;
- for conectado um pendrive, celular ou outro dispositivo;
- outro usuário entrar na máquina ou ela for acessada remotamente;
- o monitoramento for encerrado, pausado ou a máquina for desconectada ou desligada.

**O professor vê, enquanto a avaliação durar,** o programa e o título da janela que você está
usando.

**Quando ele pedir, e cada pedido fica registrado,** o professor pode ver:

- a lista dos programas abertos na sua máquina;
- os títulos das abas abertas no navegador e o site da aba que está na frente (só o nome do site,
  não o endereço completo nem o conteúdo da página);
- uma captura da sua tela.

**O Atalaia também pode agir na sua máquina durante a prova:** fechar um programa proibido, fechar
a aba de um site proibido (abrindo no lugar uma página que explica o bloqueio), cobrir a tela com
um aviso quando o professor pausa a avaliação ou bloqueia as telas, e mostrar mensagens do
professor.

**Não são coletados:** senhas, teclas digitadas, área de transferência, conteúdo de páginas,
de mensagens ou de arquivos, áudio ou imagem de câmera.

**O monitoramento começa quando o professor inicia a avaliação e termina quando ele a encerra.**
Fora desse período, nada é observado. Os registros ficam apenas no computador do professor,
na rede do laboratório.

Ao iniciar, o app do aluno explica o monitoramento e pede que você confirme com **"Estou
ciente"** (a confirmação fica registrada). A sua **matrícula** é o usuário com que você entrou no
computador: o app mostra o seu nome e, se não for você, use "Não sou eu". Pelo app você também
pode **chamar o professor** e avisar que **terminou**. Enquanto a avaliação estiver em andamento,
a tela mostra que o monitoramento está ligado.

Você pode pedir ao professor o relatório do que foi registrado na sua máquina.

## Texto da tela "Estou ciente"

*(Mostrado pelo app do aluno no início da avaliação e, sem o app, pela janela do próprio agente.
Quem mudar este texto muda também `TEXTO_DO_AVISO` em `agente/src/win/auxiliar.rs` e a tela do
app do aluno.)*

> **Este computador está sendo monitorado durante a avaliação.**
>
> Enquanto a avaliação durar, o professor vê:
>
> - os programas abertos e as extensões de IA nos editores e navegadores;
> - os sites acessados (só o nome do site, não o conteúdo das páginas);
> - o programa e o título da janela que você está usando;
> - os títulos das abas do navegador e a sua tela, só quando ele pedir;
> - dispositivos conectados (pendrive, celular, outra rede);
> - tentativas de encerrar o monitoramento.
>
> Programas e sites proibidos podem ser fechados automaticamente.
>
> Não são coletados: teclas digitadas, senhas, área de transferência, conteúdo de páginas,
> mensagens ou arquivos. Os registros ficam apenas no computador do professor, na rede do
> laboratório. O monitoramento termina quando o professor encerra a avaliação.
>
> **[ Estou ciente ]**

Durante a avaliação, com a política dos navegadores ligada (o padrão), o Chrome, o Edge e o Firefox
mostram "gerenciado pela sua organização" e recusam os sites proibidos. É o Atalaia; no fim da
avaliação a política é retirada.
