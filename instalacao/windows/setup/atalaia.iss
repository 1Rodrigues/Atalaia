; Atalaia-Setup.exe: um instalador só, passo a passo, para os dois tipos de computador do laboratório.
;
; Um laboratório = um PC da mesa = uma chave.
;   PC da mesa do professor  -> escolhe o laboratório desta mesa; painel (atalaia.exe), firewall
;                               liberado, central na pasta do computador e a chave do laboratório
;                               (atalaia-chave-LAB03.atalaia) gravada ao lado do Setup.
;   Computador de aluno      -> (o padrão) agente, app do aluno e a escolha da sala e da cadeira. As
;                               chaves ao lado do Setup dizem quais salas aparecem; o PC só fala com a
;                               mesa do laboratório dele.
;
; Compilar (Windows, Inno Setup 6):
;   iscc /DVersao=0.4.2 /DPacote=..\..\..\pacote instalacao\windows\setup\atalaia.iss
;   iscc /DVersao=0.4.2 /DDepuracao /DPacote=... atalaia.iss     -> Atalaia-Setup-0.4.2-depuracao.exe
;
; Depuração: registros de tudo (painel, central, instalador, app do aluno, agente e diagnóstico de
; rede a cada 5 minutos) na pasta "Atalaia depuração" da área de trabalho pública.
;
; Instalação silenciosa (técnico com muitos PCs):
;   Atalaia-Setup.exe /VERYSILENT /TIPO=mesa /LAB=LAB03
;   Atalaia-Setup.exe /VERYSILENT /TIPO=aluno /LAB=LAB03 /PC=7 [/CHAVE=D:\atalaia-chave-LAB03.atalaia]

#ifndef Versao
  #define Versao "0.5.0"
#endif
#ifndef Pacote
  #define Pacote "..\..\..\pacote"
#endif
#ifndef Saida
  #define Saida "..\..\..\saida"
#endif

[Setup]
AppId={{6E0B7C1A-3F2D-4B8E-9A51-A7A1A1A1A001}
AppName=Atalaia
AppVersion={#Versao}
AppVerName=Atalaia {#Versao}
AppPublisher=Equipe Atalaia (IFRN)
AppPublisherURL=https://github.com/1Rodrigues/Atalaia
AppSupportURL=https://github.com/1Rodrigues/Atalaia/blob/main/docs/instalacao.md
DefaultDirName={autopf}\Atalaia
DisableWelcomePage=no
DisableDirPage=yes
DisableProgramGroupPage=yes
UsePreviousAppDir=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#Saida}
#ifdef Depuracao
OutputBaseFilename=Atalaia-Setup-{#Versao}-depuracao
SetupLogging=yes
#else
OutputBaseFilename=Atalaia-Setup-{#Versao}
#endif
SetupIconFile=atalaia.ico
UninstallDisplayIcon={app}\atalaia.ico
UninstallDisplayName=Atalaia
WizardStyle=modern
WizardImageFile=assistente-100.bmp,assistente-200.bmp
WizardSmallImageFile=assistente-pequeno-100.bmp,assistente-pequeno-200.bmp
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
ShowLanguageDialog=no
VersionInfoVersion={#Versao}.0
VersionInfoProductName=Atalaia
VersionInfoDescription=Instalador do Atalaia
VersionInfoCompany=Equipe Atalaia (IFRN)
VersionInfoCopyright=Licença MIT

[Languages]
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Messages]
#ifdef Depuracao
ptbr.WelcomeLabel1=Instalar o Atalaia {#Versao} (depuração)
#else
ptbr.WelcomeLabel1=Instalar o Atalaia {#Versao}
#endif
ptbr.WelcomeLabel2=O Atalaia acompanha avaliações práticas nos laboratórios do IFRN.%n%nEste instalador serve para os dois tipos de computador:%n%n•  os computadores dos alunos, que ficam com o agente;%n•  o PC da mesa do professor, que fica com o painel de um laboratório.%n%nEm cada laboratório, instale primeiro o PC da mesa: ele cria a chave de instalação daquele laboratório, que os computadores dos alunos usam.
ptbr.FinishedHeadingLabel=Atalaia instalado

[Files]
; PC da mesa do professor
Source: "{#Pacote}\atalaia.exe"; DestDir: "{app}"; Flags: ignoreversion; Check: EhMesa
; Computador de aluno
Source: "{#Pacote}\atalaia-agente.exe"; DestDir: "{app}"; Flags: ignoreversion; Check: EhAluno
Source: "{#Pacote}\atalaia-aluno.exe"; DestDir: "{app}"; Flags: ignoreversion; Check: EhAluno
Source: "{#Pacote}\atalaia-instalador.exe"; DestDir: "{app}"; Flags: ignoreversion; Check: EhAluno
Source: "{#Pacote}\bloqueado.html"; DestDir: "{app}"; Flags: ignoreversion; Check: EhAluno
; Os dois
Source: "atalaia.ico"; DestDir: "{app}"; Flags: ignoreversion

[Dirs]
; A central da mesa fica na pasta do computador: todo professor que entrar no Windows desta mesa
; usa o mesmo laboratório. Fica depois de desinstalar, para uma reinstalação não invalidar a chave.
Name: "{commonappdata}\Atalaia\painel"; Permissions: users-modify; Flags: uninsneveruninstall; Check: EhMesa
#ifdef Depuracao
; Registros de todas as partes, na área de trabalho de todos os usuários.
Name: "{commondesktop}\Atalaia depuração"; Permissions: users-modify; Flags: uninsneveruninstall
#endif

[Icons]
Name: "{autoprograms}\Atalaia"; Filename: "{app}\atalaia.exe"; IconFilename: "{app}\atalaia.ico"; Check: EhMesa
Name: "{autodesktop}\Atalaia"; Filename: "{app}\atalaia.exe"; IconFilename: "{app}\atalaia.ico"; Check: EhMesa

[Run]
Filename: "{app}\atalaia.exe"; Description: "Abrir o Atalaia agora"; Flags: postinstall nowait skipifsilent runasoriginaluser; Check: EhMesa

[Code]
const
  SERVICO_NUCLEO = 'AtalaiaNucleo';
  SERVICO_VIGIA = 'AtalaiaVigia';

var
  PaginaTipo: TInputOptionWizardPage;
  PaginaLab: TInputOptionWizardPage;
  OutroLab: TNewEdit;
  Tipo: String;              { 'mesa' ou 'aluno' }
  Lab: String;               { laboratório do PC da mesa (prefixo, como LAB03) }
  Atualizacao: Boolean;      { o Setup já rodou neste computador }
  ChaveAluno: String;        { caminho da chave encontrada para o computador de aluno }
  ArquivoChaveMesa: String;  { onde a chave da mesa foi gravada }
  Resultado: String;         { frase da tela final }
  AgenteParado: Boolean;     { o Setup parou um agente que já rodava }
  DesinstalacaoPreparada: Boolean;
  DesinstalacaoIniciada: Boolean;
  Copiou: Boolean;           { chegou ao fim da cópia dos arquivos }

function EhMesa: Boolean;
begin
  Result := Tipo = 'mesa';
end;

function EhAluno: Boolean;
begin
  Result := Tipo = 'aluno';
end;

function Executar(const Programa, Parametros: String; Janela: Integer): Integer;
var
  Codigo: Integer;
begin
  if not Exec(Programa, Parametros, ExpandConstant('{app}'), Janela, ewWaitUntilTerminated, Codigo) then
    Codigo := -1;
  Result := Codigo;
end;

procedure Silencioso(const Programa, Parametros: String);
begin
  Executar(Programa, Parametros, SW_HIDE);
end;

{ Chave ao lado do Setup: o nome padrão ou qualquer *.atalaia (a mais nova não importa aqui: o
  instalador escolhe de novo, com o mesmo critério). }
function ProcurarChave(const Pasta: String): String;
var
  Busca: TFindRec;
begin
  Result := '';
  if FileExists(AddBackslash(Pasta) + 'atalaia-chave.atalaia') then
  begin
    Result := AddBackslash(Pasta) + 'atalaia-chave.atalaia';
    exit;
  end;
  if FindFirst(AddBackslash(Pasta) + '*.atalaia', Busca) then
  begin
    try
      Result := AddBackslash(Pasta) + Busca.Name;
    finally
      FindClose(Busca);
    end;
  end;
end;

{ Laboratórios que já vêm cadastrados (os mesmos de atalaia_core::lab::padrao). }
const
  QTD_LABS = 5;

function PrefixoLab(I: Integer): String;
begin
  case I of
    0: Result := 'LAB01';
    1: Result := 'LAB02';
    2: Result := 'LAB03';
    3: Result := 'LAB04';
    4: Result := 'REDES';
  else
    Result := '';
  end;
end;

function NomeLab(I: Integer): String;
begin
  case I of
    4: Result := 'Laboratório de Redes';
  else
    Result := 'Laboratório ' + Copy(PrefixoLab(I), 4, 2);
  end;
end;

{ Prefixo aceito: 1 a 32 letras, números, - ou _. }
function LabValido(const L: String): Boolean;
var
  I: Integer;
  C: Char;
begin
  Result := (Length(L) >= 1) and (Length(L) <= 32);
  for I := 1 to Length(L) do
  begin
    C := L[I];
    if not (((C >= 'A') and (C <= 'Z')) or ((C >= '0') and (C <= '9')) or (C = '-') or (C = '_')) then
      Result := False;
  end;
end;

function InitializeSetup: Boolean;
var
  Anterior: String;
begin
  Result := True;
  Tipo := Lowercase(ExpandConstant('{param:TIPO|}'));
  Anterior := GetPreviousData('Tipo', '');
  Atualizacao := Anterior <> '';
  if (Tipo <> 'mesa') and (Tipo <> 'aluno') then
    Tipo := Anterior;
  Lab := Uppercase(Trim(ExpandConstant('{param:LAB|}')));
  if Lab = '' then
    Lab := GetPreviousData('Lab', '');
  { Mesa sem janela: o laboratório precisa vir no /LAB (ou de uma instalação anterior). }
  if WizardSilent and (Tipo = 'mesa') and not LabValido(Lab) then
  begin
    Log('PC da mesa sem /LAB=: informe o laboratório desta mesa, como /LAB=LAB03.');
    Result := False;
  end;
end;

procedure InitializeWizard;
var
  Explicacao: TNewStaticText;
  I: Integer;
begin
  PaginaTipo := CreateInputOptionPage(wpWelcome,
    'O que é este computador?',
    'O Atalaia instala uma parte diferente em cada tipo de computador.',
    'Escolha o tipo deste computador:',
    True, False);
  PaginaTipo.Add('Computador de aluno');
  PaginaTipo.Add('PC da mesa do professor do laboratório');
  PaginaTipo.CheckListBox.Height := ScaleY(52);
  Explicacao := TNewStaticText.Create(PaginaTipo);
  Explicacao.Parent := PaginaTipo.Surface;
  Explicacao.Left := 0;
  Explicacao.Top := PaginaTipo.CheckListBox.Top + PaginaTipo.CheckListBox.Height + ScaleY(18);
  Explicacao.Width := PaginaTipo.SurfaceWidth;
  Explicacao.AutoSize := False;
  Explicacao.WordWrap := True;
  Explicacao.Height := ScaleY(140);
  Explicacao.Caption :=
    'Computador de aluno: instala o agente. Você escolhe a sala e a cadeira deste computador. ' +
    'Precisa da chave do laboratório (atalaia-chave-LAB03.atalaia, por exemplo) na mesma pasta deste Setup.' + #13#10#13#10 +
    'PC da mesa do professor: instala o painel de um laboratório e cria a chave dele. ' +
    'Qualquer professor que entrar no Windows deste computador usa o Atalaia com a conta do SUAP.' + #13#10#13#10 +
    'Para atualizar depois, é só rodar um Setup mais novo: ele lembra a escolha.';
  { O padrão é o computador de aluno (são muitos); a mesa é escolhida de propósito. }
  if Tipo = 'mesa' then
    PaginaTipo.SelectedValueIndex := 1
  else
    PaginaTipo.SelectedValueIndex := 0;

  PaginaLab := CreateInputOptionPage(PaginaTipo.ID,
    'Qual é o laboratório desta mesa?',
    'Este PC da mesa só fala com os computadores dos alunos deste laboratório.',
    'Escolha o laboratório:',
    True, False);
  for I := 0 to QTD_LABS - 1 do
    PaginaLab.Add(NomeLab(I) + '  (' + PrefixoLab(I) + ')');
  PaginaLab.Add('Outro laboratório:');
  PaginaLab.CheckListBox.Height := ScaleY(22) * (QTD_LABS + 1) + ScaleY(6);
  OutroLab := TNewEdit.Create(PaginaLab);
  OutroLab.Parent := PaginaLab.Surface;
  OutroLab.Left := ScaleX(24);
  OutroLab.Top := PaginaLab.CheckListBox.Top + PaginaLab.CheckListBox.Height + ScaleY(8);
  OutroLab.Width := ScaleX(160);
  OutroLab.MaxLength := 32;
  OutroLab.CharCase := ecUpperCase;
  PaginaLab.SelectedValueIndex := 2;
  for I := 0 to QTD_LABS - 1 do
    if PrefixoLab(I) = Lab then
      PaginaLab.SelectedValueIndex := I;
  if (Lab <> '') and (PaginaLab.SelectedValueIndex = 2) and (Lab <> 'LAB03') then
  begin
    PaginaLab.SelectedValueIndex := QTD_LABS;
    OutroLab.Text := Lab;
  end;
end;

procedure RegisterPreviousData(Chave: Integer);
begin
  SetPreviousData(Chave, 'Tipo', Tipo);
  if Tipo = 'mesa' then
    SetPreviousData(Chave, 'Lab', Lab);
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  { Numa atualização, a escolha já foi feita. }
  Result := (PageID = PaginaTipo.ID) and Atualizacao and ((Tipo = 'mesa') or (Tipo = 'aluno'));
  { O laboratório é só do PC da mesa; numa atualização da mesa, vale o de antes. }
  if PageID = PaginaLab.ID then
    Result := (Tipo <> 'mesa') or (Atualizacao and LabValido(Lab));
end;

{ Acha a chave do computador de aluno: /CHAVE=, a pasta do Setup ou, com janela, perguntando.
  Devolve False se não houver chave. }
function GarantirChave: Boolean;
var
  Pasta: String;
begin
  Result := True;
  if (ChaveAluno <> '') and FileExists(ChaveAluno) then exit;
  ChaveAluno := ExpandConstant('{param:CHAVE|}');
  if (ChaveAluno = '') or not FileExists(ChaveAluno) then
    ChaveAluno := ProcurarChave(ExpandConstant('{src}'));
  if ChaveAluno <> '' then exit;
  Result := False;
  if WizardSilent then
  begin
    Log('Sem chave de instalação ao lado do Setup.');
    exit;
  end;
  Pasta := ExpandConstant('{src}');
  if MsgBox('Não achei nenhuma chave de laboratório (atalaia-chave-LAB03.atalaia, por exemplo) na pasta do Setup.' + #13#10#13#10 +
            'Cada chave é criada na instalação do PC da mesa daquele laboratório. Copie-a para a mesma pasta deste Setup ' +
            '(o pendrive, por exemplo) e clique em OK, ou clique em Cancelar para procurar o arquivo.',
            mbInformation, MB_OKCANCEL) = IDOK then
    ChaveAluno := ProcurarChave(Pasta)
  else if not GetOpenFileName('Abrir a chave de instalação', ChaveAluno, Pasta,
                              'Chave do Atalaia (*.atalaia)|*.atalaia|Todos os arquivos|*.*', 'atalaia') then
    ChaveAluno := '';
  Result := ChaveAluno <> '';
  if not Result then
    MsgBox('Sem a chave de instalação, o computador de aluno não tem como se ligar ao painel do professor.',
           mbError, MB_OK);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if (PaginaLab <> nil) and (CurPageID = PaginaLab.ID) then
  begin
    if PaginaLab.SelectedValueIndex < QTD_LABS then
      Lab := PrefixoLab(PaginaLab.SelectedValueIndex)
    else
      Lab := Uppercase(Trim(OutroLab.Text));
    if not LabValido(Lab) then
    begin
      MsgBox('Digite o prefixo do laboratório, só com letras, números, - ou _ (ex.: LAB07).', mbError, MB_OK);
      Result := False;
    end;
  end;
  if CurPageID = PaginaTipo.ID then
  begin
    if PaginaTipo.SelectedValueIndex = 1 then Tipo := 'mesa' else Tipo := 'aluno';
    { Antes do resumo, para ele já mostrar a chave (numa atualização o agente já está configurado). }
    if EhAluno and not Atualizacao then
      Result := GarantirChave;
  end;
end;


function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo,
  MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
  if EhMesa then
    Result := 'Este computador: PC da mesa do professor do ' + Lab + NewLine + NewLine +
              Space + 'Painel do Atalaia em ' + ExpandConstant('{app}') + NewLine +
              Space + 'Só os computadores instalados no ' + Lab + ' se ligam a esta mesa' + NewLine +
              Space + 'Firewall do Windows liberado para os agentes (portas 8443 e 48555)' + NewLine +
              Space + 'Atalho na área de trabalho, para todos os usuários' + NewLine +
              Space + 'Chave do laboratório gravada em ' + ExpandConstant('{src}\atalaia-chave-') + Lab + '.atalaia'
  else if Atualizacao and (ProcurarChave(ExpandConstant('{src}')) <> '') then
    Result := 'Este computador: computador de aluno (atualização)' + NewLine + NewLine +
              Space + 'O agente é atualizado e continua no mesmo lugar da planta.' + NewLine +
              Space + 'Passa a usar a chave do pendrive: ' + ProcurarChave(ExpandConstant('{src}'))
  else if Atualizacao then
    Result := 'Este computador: computador de aluno (atualização)' + NewLine + NewLine +
              Space + 'O agente é atualizado e continua no mesmo lugar da planta.'
  else
    Result := 'Este computador: computador de aluno' + NewLine + NewLine +
              Space + 'Agente e app do aluno em ' + ExpandConstant('{app}') + NewLine +
              Space + 'Chaves de laboratório: na pasta ' + ExtractFileDir(ChaveAluno) + NewLine +
              Space + 'Em seguida, você escolhe a sala e a cadeira deste computador.';
#ifdef Depuracao
  Result := Result + NewLine + NewLine + 'Modo de depuração:' + NewLine +
            Space + 'Registros na pasta "Atalaia depuração" da área de trabalho' + NewLine +
            Space + 'Diagnóstico de rede na partida do Windows e a cada 5 minutos';
#endif
end;

{ Atualização de um computador de aluno: o agente para (em manutenção, para o vigia não
  religar nem avisar o painel como ataque) antes de os arquivos serem trocados. }
procedure PararAgente;
var
  Dados: String;
begin
  Dados := ExpandConstant('{commonappdata}\Atalaia\agente');
  if DirExists(Dados) then
    SaveStringToFile(Dados + '\manutencao', 'atualizando', False);
  Silencioso(ExpandConstant('{sys}\sc.exe'), 'stop ' + SERVICO_VIGIA);
  Silencioso(ExpandConstant('{sys}\sc.exe'), 'stop ' + SERVICO_NUCLEO);
  Sleep(2000);
  Silencioso(ExpandConstant('{sys}\taskkill.exe'), '/F /IM atalaia-aluno.exe');
  Silencioso(ExpandConstant('{sys}\taskkill.exe'), '/F /IM atalaia-agente.exe');
  Sleep(500);
end;

procedure ReligarAgente;
begin
  DeleteFile(ExpandConstant('{commonappdata}\Atalaia\agente\manutencao'));
  Silencioso(ExpandConstant('{sys}\sc.exe'), 'start ' + SERVICO_NUCLEO);
  Silencioso(ExpandConstant('{sys}\sc.exe'), 'start ' + SERVICO_VIGIA);
end;

procedure LiberarFirewall;
var
  Exe: String;
begin
  Exe := ExpandConstant('{app}\atalaia.exe');
  { Some com qualquer regra antiga deste programa, inclusive um "bloquear" de quando alguém
    clicou em Cancelar no aviso do Windows. }
  Silencioso(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall delete rule name=all program="' + Exe + '"');
  Silencioso(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall add rule name="Atalaia - painel (agentes)" ' +
    'dir=in action=allow protocol=TCP localport=8443 program="' + Exe + '" profile=any');
  Silencioso(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall add rule name="Atalaia - painel (descoberta)" ' +
    'dir=in action=allow protocol=UDP localport=48555 program="' + Exe + '" profile=any');
end;

procedure PrepararMesa;
var
  Codigo: Integer;
  Nome: String;
begin
  WizardForm.StatusLabel.Caption := 'Criando a chave do ' + Lab + '...';
  Codigo := Executar(ExpandConstant('{app}\atalaia.exe'), '--preparar-mesa --laboratorio ' + Lab +
                     ' --chave-em "' + ExpandConstant('{src}') + '"', SW_HIDE);
  Nome := 'atalaia-chave-' + Lab + '.atalaia';
  ArquivoChaveMesa := '';
  if FileExists(ExpandConstant('{src}\') + Nome) then
    ArquivoChaveMesa := ExpandConstant('{src}\') + Nome
  else if FileExists(ExpandConstant('{commondesktop}\') + Nome) then
    ArquivoChaveMesa := ExpandConstant('{commondesktop}\') + Nome;
  if (Codigo = 0) and (ArquivoChaveMesa <> '') then
    Resultado := 'O painel do ' + Lab + ' está pronto. Qualquer professor que entrar no Windows deste computador abre o Atalaia ' +
                 'pelo atalho da área de trabalho e entra com o SUAP.' + #13#10#13#10 +
                 'A chave do ' + Lab + ' foi gravada em:' + #13#10 + ArquivoChaveMesa + #13#10#13#10 +
                 'Deixe-a junto deste Setup (no pendrive) e rode o Setup em cada computador dos alunos do ' + Lab + '.'
  else
    Resultado := 'O painel foi instalado, mas a chave de instalação não foi criada (código ' + IntToStr(Codigo) + '). ' +
                 'Abra o Atalaia, entre com o SUAP e use Configurações → Conta e SUAP → Chave de instalação.';
end;

procedure InstalarAluno;
var
  Codigo: Integer;
  Parametros, LabAluno, Pc: String;
begin
  LabAluno := ExpandConstant('{param:LAB|}');
  Pc := ExpandConstant('{param:PC|}');
  { Todas as chaves da pasta: o técnico escolhe a sala entre os laboratórios que têm chave. Uma
    chave indicada no /CHAVE= vale sozinha. }
  Parametros := '--direto --procurar-em "' + ExtractFileDir(ChaveAluno) + '"';
  if ExpandConstant('{param:CHAVE|}') <> '' then
    Parametros := Parametros + ' --chave "' + ChaveAluno + '"';
  if (LabAluno <> '') and (Pc <> '') then
    Parametros := Parametros + ' --laboratorio "' + LabAluno + '" --pc ' + Pc;
  WizardForm.StatusLabel.Caption := 'Escolha a sala e a cadeira deste computador (janela do Atalaia)...';
  Codigo := Executar(ExpandConstant('{app}\atalaia-instalador.exe'), Parametros, SW_SHOWNORMAL);
  if Codigo = 0 then
    Resultado := 'Este computador já aparece no painel do professor. Não precisa fazer mais nada nele: ' +
                 'troca de professor ou de turma não pede nova instalação.'
  else
  begin
    Resultado := 'O agente não foi instalado (a janela da planta fechou antes de terminar, código ' + IntToStr(Codigo) + '). ' +
                 'Rode o Setup de novo.';
    { Havia um agente antigo, parado para a troca dos arquivos: ele volta a funcionar. }
    if FileExists(ExpandConstant('{commonappdata}\Atalaia\agente\config.json')) then
      ReligarAgente;
  end;
end;

{ Antes de copiar: confere a chave (também na instalação silenciosa, que não passa pelas páginas)
  e, com um agente rodando (atualização, ou instalado por uma versão antiga sem o Setup), para o
  agente. Aqui, e não em ssInstall, porque logo depois desta função o Setup procura arquivos em
  uso e perguntaria se pode fechar "Atalaia - agente de avaliação" e o vigia. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if EhAluno and not Atualizacao and not GarantirChave then
  begin
    Result := 'Não achei nenhuma chave de laboratório (atalaia-chave-LAB03.atalaia, por exemplo) na pasta do Setup.';
    exit;
  end;
  if EhAluno and FileExists(ExpandConstant('{app}\atalaia-agente.exe')) then
  begin
    PararAgente;
    AgenteParado := True;
  end;
end;

{ Atualização de um computador de aluno. Com uma chave ao lado do Setup (por exemplo, depois de
  "Gerar nova chave" na mesa), o agente passa para a chave dela e guarda o lugar da planta. Sem
  chave, só volta a rodar com os arquivos novos. }
procedure AtualizarAluno;
var
  Codigo: Integer;
begin
  ChaveAluno := ExpandConstant('{param:CHAVE|}');
  if (ChaveAluno = '') or not FileExists(ChaveAluno) then
    ChaveAluno := ProcurarChave(ExpandConstant('{src}'));
  if ChaveAluno <> '' then
  begin
    WizardForm.StatusLabel.Caption := 'Ligando o agente à chave de instalação do pendrive...';
    Codigo := Executar(ExpandConstant('{app}\atalaia-instalador.exe'),
                       '--direto --manter-lugar --procurar-em "' + ExtractFileDir(ChaveAluno) + '"', SW_HIDE);
    if Codigo = 0 then
    begin
      Resultado := 'Agente atualizado para a versão {#Versao} e ligado à chave de instalação do pendrive. ' +
                   'O computador continua no mesmo lugar da planta.';
      exit;
    end;
    Log('Sem chave do laboratório deste PC, ou o agente não aceitou (código ' + IntToStr(Codigo) + '); segue com a configuração anterior.');
  end;
  ReligarAgente;
  Resultado := 'Agente atualizado para a versão {#Versao}. O computador continua no mesmo lugar da planta.';
end;

#ifdef Depuracao
{ Modo de depuração: o arquivo que liga os registros e o diagnóstico de rede agendado (como SYSTEM,
  na partida do Windows e a cada 5 minutos). }
procedure LigarDepuracao;
var
  Exe, Tarefa: String;
begin
  ForceDirectories(ExpandConstant('{commonappdata}\Atalaia'));
  SaveStringToFile(ExpandConstant('{commonappdata}\Atalaia\depuracao'), 'ligado pelo Atalaia-Setup {#Versao}-depuracao', False);
  if EhMesa then
    Exe := ExpandConstant('{app}\atalaia.exe')
  else
    Exe := ExpandConstant('{app}\atalaia-instalador.exe');
  Tarefa := '/TR "\"' + Exe + '\" --diagnostico" /RU SYSTEM /RL HIGHEST /F';
  Silencioso(ExpandConstant('{sys}\schtasks.exe'), '/Create /TN "Atalaia diagnostico" /SC MINUTE /MO 5 ' + Tarefa);
  Silencioso(ExpandConstant('{sys}\schtasks.exe'), '/Create /TN "Atalaia diagnostico na partida" /SC ONSTART /DELAY 0001:00 ' + Tarefa);
  WizardForm.StatusLabel.Caption := 'Primeiro diagnóstico de rede...';
  Silencioso(Exe, '--diagnostico');
end;
#endif

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    Copiou := True;
    if EhMesa then
    begin
      LiberarFirewall;
      PrepararMesa;
    end
    else if Atualizacao and FileExists(ExpandConstant('{commonappdata}\Atalaia\agente\config.json')) then
      AtualizarAluno
    else
      InstalarAluno;
#ifdef Depuracao
    { Depois do firewall e do agente: o primeiro diagnóstico já mostra o computador pronto. }
    LigarDepuracao;
#endif
  end;
end;

{ Cancelado depois de parar o agente: ele volta a funcionar como estava. }
procedure DeinitializeSetup;
begin
  if AgenteParado and not Copiou and FileExists(ExpandConstant('{commonappdata}\Atalaia\agente\config.json')) then
    ReligarAgente;
#ifdef Depuracao
  { O registro do próprio Setup vai junto dos outros. }
  if ExpandConstant('{log}') <> '' then
    FileCopy(ExpandConstant('{log}'), ExpandConstant('{commondesktop}\Atalaia depuração\') +
             GetComputerNameString + ' setup ' + GetDateTimeString('yyyy-mm-dd hh.nn.ss', '-', '.') + '.log', False);
#endif
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID = wpFinished) and (Resultado <> '') then
  begin
    WizardForm.FinishedLabel.Caption := Resultado;
    { O texto é maior que o padrão: a caixa "Abrir o Atalaia agora" desce junto. }
    WizardForm.AdjustLabelHeight(WizardForm.FinishedLabel);
    WizardForm.RunList.Top := WizardForm.FinishedLabel.Top + WizardForm.FinishedLabel.Height + ScaleY(16);
  end;
end;

{ Antes de permitir que o Inno apague executáveis, restaura as políticas. Falha aborta
  mantendo o programa e o diário para o administrador tentar novamente. }
function InitializeUninstall: Boolean;
var
  Codigo: Integer;
  Agente: String;
begin
  Result := True;
  Agente := ExpandConstant('{app}\atalaia-agente.exe');
  if not FileExists(Agente) then exit;
  Result := Exec(Agente, 'preparar-desinstalacao', ExpandConstant('{sys}'), SW_HIDE, ewWaitUntilTerminated, Codigo);
  if Result then Result := Codigo = 0;
  DesinstalacaoPreparada := Result;
  if not Result then
    SuppressibleMsgBox('Não foi possível preparar a remoção e restaurar os navegadores. ' +
      'O Atalaia e os dados de recuperação foram preservados. ' +
      'Execute atalaia-agente.exe preparar-desinstalacao como administrador para consultar o erro e tente novamente.',
      mbError, MB_OK, IDOK);
end;

procedure DeinitializeUninstall;
var
  Codigo: Integer;
begin
  if DesinstalacaoPreparada and not DesinstalacaoIniciada then
    Exec(ExpandConstant('{app}\atalaia-agente.exe'), 'cancelar-desinstalacao',
      ExpandConstant('{sys}'), SW_HIDE, ewWaitUntilTerminated, Codigo);
end;

{ Desinstalação: o agente remove os próprios serviços e dados; a mesa tira as regras do firewall.
  A central da mesa (%ProgramData%\Atalaia\painel) fica: reinstalar não invalida a chave. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Codigo: Integer;
begin
  if CurUninstallStep <> usUninstall then exit;
  DesinstalacaoIniciada := True;
  Exec(ExpandConstant('{sys}\schtasks.exe'), '/Delete /TN "Atalaia diagnostico" /F', ExpandConstant('{sys}'), SW_HIDE, ewWaitUntilTerminated, Codigo);
  Exec(ExpandConstant('{sys}\schtasks.exe'), '/Delete /TN "Atalaia diagnostico na partida" /F', ExpandConstant('{sys}'), SW_HIDE, ewWaitUntilTerminated, Codigo);
  DeleteFile(ExpandConstant('{commonappdata}\Atalaia\depuracao'));
  if FileExists(ExpandConstant('{app}\atalaia-agente.exe')) then
  begin
    if not Exec(ExpandConstant('{app}\atalaia-agente.exe'), 'desinstalar', ExpandConstant('{sys}'), SW_HIDE, ewWaitUntilTerminated, Codigo) then
      RaiseException('Não foi possível executar a remoção do agente.');
    if Codigo <> 0 then
      RaiseException('A remoção do agente não foi concluída. Os dados de recuperação devem ser preservados.');
  end;
  if FileExists(ExpandConstant('{app}\atalaia.exe')) then
    Exec(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall delete rule name=all program="' + ExpandConstant('{app}\atalaia.exe') + '"',
         ExpandConstant('{sys}'), SW_HIDE, ewWaitUntilTerminated, Codigo);
end;
