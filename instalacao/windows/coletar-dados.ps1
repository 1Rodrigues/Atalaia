<#
Coleta, com autorização do campus, o que precisamos saber dos computadores do laboratório para
adotar o Atalaia: sistema, hardware, rede, contas, segurança e programas instalados. Rode em cada
computador (de preferência como administrador, para ler serviços e políticas):

    powershell -ExecutionPolicy Bypass -File .\coletar-dados.ps1 [-Painel 10.0.0.5] [-Professor]

Grava coleta\<COMPUTADOR>-<data>.json e .txt ao lado do script (no pendrive, por exemplo), mais
o gpresult cru (-gpresult-*.txt). Leva menos de um minuto.
-Painel testa a rede até o computador do professor (porta 8443).
-Professor, no computador do professor e na conta dele, copia também os registros do painel
(%LOCALAPPDATA%\Atalaia\painel: banco das avaliações e capturas; o banco guarda o token do
 pareamento, então trate a coleta como senha do laboratório).

Lê, sem alterar nada:
- sistema e hardware, rede (placas, proxy, firewall, alcance da internet, do SUAP e do painel),
  contas (nome e tipo), segurança e programas instalados (nome e versão), estado do Atalaia;
- com o retratar-windows.ps1 (vai junto no pendrive; a lista completa está no começo dele), o
  retrato do Windows para planejar as defesas: vídeo e OpenGL/Direct3D, monitores e escala,
  políticas (GPO, Gerenciador de Tarefas, CMD, AppLocker, WDAC, UAC, antivírus), Visão de
  Tarefas e áreas de trabalho virtuais, shell e quiosque, congelamento (Deep Freeze, UWF...),
  navegadores e as políticas deles, acesso remoto, inicialização, energia, hora, virtualização
  e ferramentas de desenvolvimento e de IA.

NÃO coleta: arquivos pessoais, histórico de navegação, senhas, conteúdo da tela nem nada das
contas além do nome e do tipo (comum ou administrador). Nomes completos de pessoas só entram
contados e mascarados ("Fu*** de T**"). Sem administrador, o que pede permissão fica vazio e o
resto segue; cada seção falha sozinha, sem parar as outras.
#>
param([string]$Painel = "", [switch]$Professor)
$ErrorActionPreference = "SilentlyContinue"
$ProgressPreference = "SilentlyContinue"

$pasta = Join-Path $PSScriptRoot "coleta"
New-Item -ItemType Directory -Force $pasta | Out-Null
$quando = Get-Date
$base = Join-Path $pasta ("{0}-{1:yyyyMMdd-HHmmss}" -f $env:COMPUTERNAME, $quando)
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
         ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$erros = New-Object System.Collections.ArrayList
function Falhou([string]$secao, $e) { [void]$erros.Add("${secao}: $($e.Exception.Message)") }
$sistema = [ordered]@{ computador = $env:COMPUTERNAME }; $rede = [ordered]@{}; $contas = [ordered]@{}
$seguranca = [ordered]@{}; $programas = [ordered]@{}; $atalaia = [ordered]@{}; $alcance = [ordered]@{}
$video = @(); $telas = @(); $placas = @(); $antivirus = @(); $navegadores = [ordered]@{}; $desenvolvimento = @()

function Versao($caminho) {
    if (Test-Path $caminho) { (Get-Item $caminho).VersionInfo.ProductVersion } else { $null }
}

# ---------------------------------------------------------------- sistema e hardware
try {
    $so = Get-CimInstance Win32_OperatingSystem
    $cs = Get-CimInstance Win32_ComputerSystem
    $cv = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion"
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $discos = Get-CimInstance Win32_LogicalDisk -Filter "DriveType=3" | ForEach-Object {
        [ordered]@{ unidade = $_.DeviceID; total_gb = [math]::Round($_.Size / 1GB, 1); livre_gb = [math]::Round($_.FreeSpace / 1GB, 1) } }
    $video = Get-CimInstance Win32_VideoController | ForEach-Object {
        [ordered]@{ placa = $_.Name; driver = $_.DriverVersion; resolucao = "$($_.CurrentHorizontalResolution)x$($_.CurrentVerticalResolution)" } }
    Add-Type -AssemblyName System.Windows.Forms
    $telas = [System.Windows.Forms.Screen]::AllScreens | ForEach-Object { "$($_.Bounds.Width)x$($_.Bounds.Height)" }
    $dpi = (Get-ItemProperty "HKCU:\Control Panel\Desktop\WindowMetrics" -Name AppliedDPI).AppliedDPI

    $sistema = [ordered]@{
        computador = $env:COMPUTERNAME
        windows = $so.Caption
        versao = $cv.DisplayVersion
        build = "$($so.BuildNumber).$($cv.UBR)"
        arquitetura = $so.OSArchitecture
        idioma = (Get-Culture).Name
        idioma_interface = (Get-UICulture).Name
        fuso = (Get-TimeZone).Id
        hora_local = $quando.ToString("s")
        ligado_desde = $so.LastBootUpTime.ToString("s")
        dominio = if ($cs.PartOfDomain) { $cs.Domain } else { $null }
        grupo_de_trabalho = if (-not $cs.PartOfDomain) { $cs.Workgroup } else { $null }
        fabricante = $cs.Manufacturer
        modelo = $cs.Model
        maquina_virtual = ($cs.Model -match 'Virtual|VMware|KVM|QEMU|VirtualBox') -or ($cs.Manufacturer -match 'QEMU|VMware|innotek|Xen|Microsoft Corporation' -and $cs.Model -match 'Virtual')
        processador = $cpu.Name.Trim()
        nucleos = $cpu.NumberOfCores
        threads = $cpu.NumberOfLogicalProcessors
        memoria_gb = [math]::Round($cs.TotalPhysicalMemory / 1GB, 1)
        discos = @($discos)
        video = @($video)
        telas = @($telas)
        dpi = $dpi
    }
} catch { Falhou "sistema" $_ }

# ---------------------------------------------------------------- rede
try {
    $placas = Get-NetIPConfiguration | Where-Object { $_.NetAdapter.Status -eq "Up" } | ForEach-Object {
        $ip = $_.IPv4Address | Select-Object -First 1
        [ordered]@{
            nome = $_.InterfaceAlias
            descricao = $_.InterfaceDescription
            mac = $_.NetAdapter.MacAddress
            velocidade = $_.NetAdapter.LinkSpeed
            ipv4 = $ip.IPAddress
            prefixo = $ip.PrefixLength
            gateway = ($_.IPv4DefaultGateway | Select-Object -First 1).NextHop
            dns = @($_.DNSServer | Where-Object { $_.AddressFamily -eq 2 } | ForEach-Object { $_.ServerAddresses } | Select-Object -Unique)
            dhcp = ((Get-NetIPInterface -InterfaceIndex $_.InterfaceIndex -AddressFamily IPv4).Dhcp -eq "Enabled")
            perfil = (Get-NetConnectionProfile -InterfaceIndex $_.InterfaceIndex).NetworkCategory.ToString()
        } }
    $proxyUsuario = Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings"
    $winhttp = (netsh winhttp show proxy) -join " "
    $firewall = Get-NetFirewallProfile | ForEach-Object { [ordered]@{ perfil = $_.Name; ligado = [bool]$_.Enabled; entrada_padrao = "$($_.DefaultInboundAction)" } }

    function Testar($host_, $porta) {
        $t = Test-NetConnection -ComputerName $host_ -Port $porta -WarningAction SilentlyContinue
        [ordered]@{ destino = "${host_}:$porta"; alcancavel = [bool]$t.TcpTestSucceeded; ping = [bool]$t.PingSucceeded }
    }
    $alcance = [ordered]@{
        internet_https = (Testar "www.google.com" 443)
        suap = (Testar "suap.ifrn.edu.br" 443)
        dns_chatgpt = [bool](Resolve-DnsName chatgpt.com -QuickTimeout)
    }
    if ($Painel) { $alcance.painel = Testar $Painel 8443 }

    $rede = [ordered]@{
        placas = @($placas)
        proxy_usuario = if ($proxyUsuario.ProxyEnable -eq 1) { $proxyUsuario.ProxyServer } else { $null }
        proxy_automatico = $proxyUsuario.AutoConfigURL
        proxy_winhttp = $winhttp.Trim()
        firewall = @($firewall)
        alcance = $alcance
    }
} catch { Falhou "rede" $_ }

# ---------------------------------------------------------------- contas (só nomes e tipos)
try {
    $usuarioAtual = $cs.UserName
    $admins = @()
    $grupo = Get-LocalGroupMember -SID S-1-5-32-544
    if ($grupo) { $admins = @($grupo | ForEach-Object { $_.Name }) }
    $contas = [ordered]@{
        usuario_logado = $usuarioAtual
        usuario_logado_e_admin = [bool]($admins | Where-Object { $_ -eq $usuarioAtual })
        usuario_parece_matricula = [bool]($usuarioAtual -match '\\\d{8,20}$')
        contas_locais = @(Get-LocalUser | Where-Object { $_.Enabled } | ForEach-Object { $_.Name })
        administradores = $admins
        login_automatico = ((Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon").AutoAdminLogon -eq "1")
        script_rodou_como_admin = $admin
    }
} catch { Falhou "contas" $_ }

# ---------------------------------------------------------------- segurança e restrições
try {
    $antivirus = Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct |
        ForEach-Object { $_.displayName }
    $mp = Get-MpComputerStatus
    $servicos = Get-Service | Where-Object { $_.Name -match 'DFServ|DeepFreeze|FrzState|RebootRestore|Shadow|Reborn|Veyon|iTALC|NetSupport|client32|TeamViewer|AnyDesk|LanSchool|Insight|wuauserv|WinRM|sshd' } |
        ForEach-Object { [ordered]@{ nome = $_.Name; exibicao = $_.DisplayName; estado = "$($_.Status)"; inicio = "$($_.StartType)" } }
    $seguranca = [ordered]@{
        antivirus = @($antivirus)
        defender_ligado = $mp.AntivirusEnabled
        defender_tempo_real = $mp.RealTimeProtectionEnabled
        smartscreen = (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer").SmartScreenEnabled
        applocker = [bool](Get-AppLockerPolicy -Effective -Xml | Select-String "RuleCollection.*EnforcementMode=.Enabled")
        restricao_de_software = (Test-Path "HKLM:\SOFTWARE\Policies\Microsoft\Windows\Safer\CodeIdentifiers")
        politica_de_execucao = "$(Get-ExecutionPolicy)"
        uac = (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System").EnableLUA
        servicos_relevantes = @($servicos)
        congelamento = [bool]($servicos | Where-Object { $_.nome -match 'DFServ|DeepFreeze|FrzState|RebootRestore|Shadow|Reborn' })
    }
} catch { Falhou "seguranca" $_ }

# ---------------------------------------------------------------- programas
try {
    $chaves = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*",
              "HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*",
              "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*"
    $instalados = Get-ItemProperty $chaves | Where-Object { $_.DisplayName -and -not $_.SystemComponent } |
        Sort-Object DisplayName -Unique | ForEach-Object { [ordered]@{ nome = $_.DisplayName; versao = $_.DisplayVersion } }
    $navegadores = [ordered]@{
        chrome = (Versao "$env:ProgramFiles\Google\Chrome\Application\chrome.exe"), (Versao "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe") | Where-Object { $_ } | Select-Object -First 1
        edge = Versao "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
        firefox = Versao "$env:ProgramFiles\Mozilla Firefox\firefox.exe"
        opera = [bool](Get-ChildItem "$env:LOCALAPPDATA\Programs\Opera*" -Directory)
        brave = [bool](Test-Path "$env:ProgramFiles\BraveSoftware")
    }
    $padroes = 'Visual Studio|VS ?Code|IntelliJ|PyCharm|Eclipse|NetBeans|Code::Blocks|Dev-C\+\+|Python|Java|JDK|Node|Git|MySQL|PostgreSQL|XAMPP|Android Studio|Arduino|Packet Tracer|VirtualBox|VMware|Docker|WSL|Cursor|Windsurf|Ollama|LM Studio'
    $desenvolvimento = @($instalados | Where-Object { $_.nome -match $padroes } | ForEach-Object { "$($_.nome) $($_.versao)".Trim() })
    $vscode = @("$env:LOCALAPPDATA\Programs\Microsoft VS Code\Code.exe", "$env:ProgramFiles\Microsoft VS Code\Code.exe") | Where-Object { Test-Path $_ }
    $programas = [ordered]@{
        navegadores = $navegadores
        desenvolvimento = $desenvolvimento
        vscode = @($vscode)
        total_instalados = @($instalados).Count
        instalados = @($instalados)
    }
} catch { Falhou "programas" $_ }

# ---------------------------------------------------------------- Atalaia (se já instalado)
try {
    $agenteExe = Join-Path $env:ProgramFiles "Atalaia\atalaia-agente.exe"
    $atalaia = [ordered]@{ agente_instalado = (Test-Path $agenteExe) }
    if (Test-Path $agenteExe) {
        $atalaia.estado = (& $agenteExe estado 2>&1) -join " "
        $atalaia.servicos = @(Get-Service AtalaiaNucleo, AtalaiaVigia | ForEach-Object { "$($_.Name): $($_.Status)" })
        $log = Join-Path $env:ProgramData "Atalaia\agente\agente.log"
        if ($admin -and (Test-Path $log)) { Copy-Item $log "$base-agente.log" }
    }
    $painelExe = Join-Path $env:ProgramFiles "Atalaia\atalaia.exe"
    $atalaia.painel_instalado = (Test-Path $painelExe)
    if ($Professor) {
        $dados = Join-Path $env:LOCALAPPDATA "Atalaia\painel"
        if (Test-Path $dados) {
            $destino = "$base-painel"
            New-Item -ItemType Directory -Force $destino | Out-Null
            # A chave privada do certificado fica. O banco guarda o token do pareamento: o pendrive
            # com a coleta deve ser tratado como a senha do laboratório.
            Get-ChildItem $dados -Force | Where-Object { $_.Name -ne "painel.key" } |
                Copy-Item -Destination $destino -Recurse -Force
            $atalaia.registros_do_painel = $destino
        } else {
            $atalaia.registros_do_painel = "nenhum (o painel não foi aberto nesta conta)"
        }
    }
} catch { Falhou "atalaia" $_ }

# ---------------------------------------------------------------- retrato do Windows
$windows = $null
$linhasWindows = @()
$retratar = Join-Path $PSScriptRoot "retratar-windows.ps1"
if (Test-Path $retratar) {
    try {
        $windows = @(& $retratar -Base $base -Painel $Painel) | Where-Object { $_ -is [Collections.IDictionary] } | Select-Object -Last 1
        if ($windows) {
            $linhasWindows = @($windows.resumo)
            $windows.Remove("resumo")
        }
    } catch { Falhou "windows" $_ }
} else {
    [void]$erros.Add("windows: retratar-windows.ps1 não está ao lado deste script")
}

# ---------------------------------------------------------------- grava
$tudo = [ordered]@{
    coletado_em = $quando.ToString("s")
    script = "coletar-dados.ps1 v2"
    duracao_s = [math]::Round(((Get-Date) - $quando).TotalSeconds, 1)
    sistema = $sistema
    rede = $rede
    contas = $contas
    seguranca = $seguranca
    programas = $programas
    atalaia = $atalaia
    windows = $windows
    erros = @($erros)
}
$json = $tudo | ConvertTo-Json -Depth 14
[IO.File]::WriteAllText("$base.json", $json, (New-Object Text.UTF8Encoding $false))

$resumo = @(
    "Atalaia - coleta de $($sistema.computador) em $($quando.ToString('dd/MM/yyyy HH:mm'))",
    "Windows: $($sistema.windows) $($sistema.versao) (build $($sistema.build)), $($sistema.idioma)",
    "Hardware: $($sistema.processador), $($sistema.threads) threads, $($sistema.memoria_gb) GB, vídeo: $(($video | ForEach-Object { $_.placa }) -join '; ')",
    "Telas: $($telas -join ', ') (DPI $dpi)",
    "Domínio: $(if ($sistema.dominio) { $sistema.dominio } else { 'não (grupo ' + $sistema.grupo_de_trabalho + ')' })",
    "Rede: " + (($placas | ForEach-Object { "$($_.nome) $($_.ipv4)/$($_.prefixo) gw $($_.gateway) dhcp=$($_.dhcp) perfil=$($_.perfil)" }) -join " | "),
    "Proxy: usuário=$($rede.proxy_usuario) pac=$($rede.proxy_automatico) winhttp=$($rede.proxy_winhttp)",
    "Internet: $($alcance.internet_https.alcancavel)  SUAP: $($alcance.suap.alcancavel)$(if ($Painel) { '  Painel ' + $Painel + ':8443: ' + $alcance.painel.alcancavel })",
    "Usuário logado: $usuarioAtual (admin: $($contas.usuario_logado_e_admin), parece matrícula: $($contas.usuario_parece_matricula))",
    "Antivírus: $($antivirus -join ', ')  Congelamento: $($seguranca.congelamento)  AppLocker: $($seguranca.applocker)",
    "Navegadores: Chrome $($navegadores.chrome) | Edge $($navegadores.edge) | Firefox $($navegadores.firefox)",
    "Desenvolvimento: $($desenvolvimento -join '; ')",
    "Atalaia: agente=$($atalaia.agente_instalado) painel=$($atalaia.painel_instalado)"
) + $linhasWindows + @(
    "Coleta em $($tudo.duracao_s) s$(if ($erros.Count) { '; erros: ' + ($erros -join ' | ') })"
)
[IO.File]::WriteAllLines("$base.txt", $resumo, (New-Object Text.UTF8Encoding $true))
$resumo | ForEach-Object { Write-Host $_ }
Write-Host ""
Write-Host "Gravado em $base.json"
