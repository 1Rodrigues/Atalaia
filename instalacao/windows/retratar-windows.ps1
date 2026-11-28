<#
Retrato da configuração do Windows de um computador do laboratório, para planejar as defesas do
Atalaia contra fugas do monitoramento. Só lê (registro, WMI/CIM e comandos de consulta do
próprio Windows); não altera nada. É chamado pelo coletar-dados.ps1, que grava o resultado na
seção "windows" do coleta\<COMPUTADOR>-<data>.json e um resumo no .txt. Sozinho também funciona:

    powershell -ExecutionPolicy Bypass -File .\retratar-windows.ps1

e grava coleta\<COMPUTADOR>-<data>-windows.json.

Lê:
- sistema: edição, build, idiomas, domínio/grupo de trabalho, Azure AD (dsregcmd), último boot;
- hardware: processador, memória, placa de vídeo, driver, OpenGL (entradas ICD do registro e um
  contexto OpenGL de teste numa janela invisível de 1x1), Direct3D 11 (nível de recursos),
  Vulkan, monitores com resolução, frequência e escala (DPI);
- contas: nomes de contas e grupos locais, quem é administrador, sessões abertas, quantidade de
  perfis (móveis, obrigatórios, temporários), login automático (se há senha gravada, nunca a
  senha). Nomes completos das pessoas só aparecem contados e mascarados ("Fu*** de T**");
- políticas: GPOs aplicadas (gpresult /r gravado à parte), Gerenciador de Tarefas, registro,
  CMD e PowerShell bloqueados, teclas do Windows, AppLocker, WDAC, restrição de software, UAC,
  antivírus (quantidade de exclusões, não quais), SmartScreen, Copilot, depuradores em IFEO;
- multitarefa: botão da Visão de Tarefas, áreas de trabalho virtuais (quantas), Alt+Tab, Snap,
  proteção de tela com bloqueio, animações e efeitos visuais;
- shell: substituto do Explorer, quiosque (acesso atribuído), Shell Launcher, Keyboard Filter;
- congelamento: Deep Freeze, Reboot Restore, Shadow Defender, UWF, EWF, SteadyState e similares
  (serviços, drivers, programas e filtros de arquivo);
- navegadores: instalados e versões, políticas (modo anônimo, extensões, DNS sobre HTTPS, proxy,
  ferramentas de desenvolvedor), navegador padrão e QUANTIDADE de extensões por perfil;
- rede: placas (Wi-Fi e Bluetooth inclusive), sub-rede e broadcast, proxy (WinHTTP e WinINet),
  firewall, categoria da rede, DNS sobre HTTPS do Windows, quantidade de linhas do hosts, USB;
- acesso remoto e gerência: Veyon, NetSupport, iTALC, Epoptes, TeamViewer, AnyDesk, VNC, SCCM,
  Intune e similares; Área de Trabalho Remota e Assistência Remota;
- inicialização: tarefas agendadas no logon ou no boot (nomes), itens de inicialização (nomes),
  serviços que não são da Microsoft (nomes);
- energia e hora: plano de energia, tempos de tela e suspensão, inicialização rápida, fonte de
  hora (w32tm), fuso horário;
- virtualização: Hyper-V, WSL (nomes das distribuições), Sandbox, VBS, programas de VM;
- desenvolvimento: VS Code, Python, Node, Java, IDEs, versões e extensões de IA (por nome).
- Atalaia: serviços e processos do agente e do app, com memória e CPU.

NÃO lê: arquivos pessoais, histórico de navegação, favoritos, senhas, cookies, conteúdo da tela
nem nomes completos sem máscara. Sem administrador, o que pede permissão fica vazio e o resto
segue; cada seção falha sozinha, sem parar as outras.
#>
param([string]$Base = "", [string]$Painel = "")
$ErrorActionPreference = "SilentlyContinue"
$ProgressPreference = "SilentlyContinue"

$inicio = Get-Date
$limite = $inicio.AddSeconds(40)
$avulso = -not $Base
if ($avulso) {
    $pasta = Join-Path $PSScriptRoot "coleta"
    New-Item -ItemType Directory -Force $pasta | Out-Null
    $Base = Join-Path $pasta ("{0}-{1:yyyyMMdd-HHmmss}" -f $env:COMPUTERNAME, $inicio)
}
$erros = New-Object System.Collections.ArrayList
$tempos = [ordered]@{}
$identidade = [Security.Principal.WindowsIdentity]::GetCurrent()
$admin = (New-Object Security.Principal.WindowsPrincipal $identidade).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$HKLM = "HKEY_LOCAL_MACHINE"

# ---------------------------------------------------------------- utilitários
function Secao([string]$nome, [scriptblock]$bloco) {
    $t = Get-Date
    $r = $null
    try { $r = & $bloco } catch { [void]$erros.Add("${nome}: $($_.Exception.Message)") }
    $tempos[$nome] = [math]::Round(((Get-Date) - $t).TotalSeconds, 1)
    $r
}
function Chave([string]$caminho) { Get-Item -LiteralPath "Registry::$caminho" -ErrorAction SilentlyContinue }
function Texto($v) {
    if ($v -is [byte[]]) { "binário, $($v.Length) bytes" }
    elseif ($v -is [string[]]) { $v -join "; " }
    else { $v }
}
function Valor([string]$caminho, [string]$nome) {
    $k = Chave $caminho
    if ($k) { $k.GetValue($nome) } else { $null }
}
# Todos os valores de uma chave (configuração, nunca dados pessoais), ou $null se ela não existe.
function Valores([string]$caminho) {
    $k = Chave $caminho
    if (-not $k) { return $null }
    $d = [ordered]@{}
    foreach ($n in $k.GetValueNames()) {
        $rotulo = if ($n) { $n } else { "(padrão)" }
        $d[$rotulo] = Texto $k.GetValue($n)
    }
    $d
}
# Chave com as subchaves, até a profundidade dada; subchaves aparecem entre colchetes.
function Arvore([string]$caminho, [int]$prof = 2) {
    $k = Chave $caminho
    if (-not $k) { return $null }
    $d = Valores $caminho
    if ($prof -gt 0) { foreach ($s in $k.GetSubKeyNames()) { $d["[$s]"] = Arvore "$caminho\$s" ($prof - 1) } }
    $d
}
function Subchaves([string]$caminho) {
    $k = Chave $caminho
    if ($k) { @($k.GetSubKeyNames()) } else { @() }
}
function Versao([string]$exe) {
    if ($exe -and (Test-Path -LiteralPath $exe)) {
        $i = (Get-Item -LiteralPath $exe).VersionInfo
        if ($i.ProductVersion) { $i.ProductVersion.Trim() } else { "$($i.FileVersion)".Trim() }
    } else { $null }
}
function NomeDaConta([string]$sid) {
    try { (New-Object Security.Principal.SecurityIdentifier $sid).Translate([Security.Principal.NTAccount]).Value } catch { $sid }
}
# "Fulano de Tal" -> "Fu*** de T**": mostra que há um nome de pessoa sem revelá-lo.
function Mascarar([string]$nome) {
    $partes = @($nome.Trim() -split '\s+' | Where-Object { $_ })
    $saida = for ($i = 0; $i -lt $partes.Count; $i++) {
        $p = $partes[$i]
        if ($i -eq 0) { $p.Substring(0, [math]::Min(2, $p.Length)) + "***" }
        elseif ($p.Length -le 2 -or $p -match '^(da|de|do|das|dos)$') { $p }
        else { $p.Substring(0, 1) + "**" }
    }
    $saida -join " "
}
function Primeiro { foreach ($v in $args) { if ($null -ne $v) { return $v } }; return $null }
function PareceNomeDePessoa([string]$nome) { $nome -match '^\s*[\p{L}''.-]{2,}(\s+[\p{L}''.-]+)+\s*$' }
function Saida([string]$exe, [string[]]$argumentos) {
    $s = & $exe @argumentos 2>$null
    @($s | ForEach-Object { "$_".TrimEnd() } | Where-Object { $_ })
}

# Comandos demorados (gpresult, teste de vídeo) rodam em paralelo com o resto e são colhidos no fim.
$fundo = [ordered]@{}
function Iniciar([string]$nome, [string]$exe, [string]$argumentos, [switch]$SemSaida) {
    $arquivo = Join-Path $env:TEMP ("atalaia-coleta-" + [guid]::NewGuid().ToString("N") + ".txt")
    try {
        if ($SemSaida) {
            $p = Start-Process $exe -ArgumentList $argumentos -WindowStyle Hidden -PassThru -ErrorAction Stop
        } else {
            $p = Start-Process $exe -ArgumentList $argumentos -NoNewWindow -PassThru -ErrorAction Stop `
                -RedirectStandardOutput $arquivo -RedirectStandardError "$arquivo.err"
        }
        $fundo[$nome] = [pscustomobject]@{ processo = $p; arquivo = $arquivo }
    } catch { [void]$erros.Add("${nome}: $($_.Exception.Message)") }
    $arquivo
}
function Colher([string]$nome, $codificacao) {
    $t = $fundo[$nome]
    if (-not $t) { return $null }
    $resta = [int][math]::Max(3000, ($limite - (Get-Date)).TotalMilliseconds)
    if (-not $t.processo.WaitForExit($resta)) {
        try { $t.processo.Kill() } catch {}
        [void]$erros.Add("${nome}: não terminou a tempo")
    }
    $texto = $null
    if (Test-Path $t.arquivo) {
        $texto = if ($codificacao) { [IO.File]::ReadAllText($t.arquivo, $codificacao) } else { [IO.File]::ReadAllText($t.arquivo) }
    }
    Remove-Item $t.arquivo, "$($t.arquivo).err" -Force -ErrorAction SilentlyContinue
    $texto
}

# ---------------------------------------------------------------- teste de vídeo (outro processo)
# Cria uma janela invisível de 1x1, pede um contexto OpenGL e um dispositivo Direct3D 11 e lê a
# escala de cada monitor. Roda em outro powershell: um driver de vídeo com defeito derruba só ele.
$sondaCs = @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class SondaAtalaia {
    [StructLayout(LayoutKind.Sequential)] public struct PFD {
        public ushort nSize, nVersion; public uint dwFlags;
        public byte iPixelType, cColorBits, cRedBits, cRedShift, cGreenBits, cGreenShift, cBlueBits, cBlueShift,
            cAlphaBits, cAlphaShift, cAccumBits, cAccumRedBits, cAccumGreenBits, cAccumBlueBits, cAccumAlphaBits,
            cDepthBits, cStencilBits, cAuxBuffers, iLayerType, bReserved;
        public uint dwLayerMask, dwVisibleMask, dwDamageMask; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct MONITORINFOEX {
        public int cbSize; public RECT rcMonitor; public RECT rcWork; public uint dwFlags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string szDevice; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct DEVMODE {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
        public short dmSpecVersion, dmDriverVersion, dmSize, dmDriverExtra; public int dmFields;
        public int dmPositionX, dmPositionY, dmDisplayOrientation, dmDisplayFixedOutput;
        public short dmColor, dmDuplex, dmYResolution, dmTTOption, dmCollate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
        public short dmLogPixels; public int dmBitsPerPel, dmPelsWidth, dmPelsHeight, dmDisplayFlags, dmDisplayFrequency,
            dmICMMethod, dmICMIntent, dmMediaType, dmDitherType, dmReserved1, dmReserved2, dmPanningWidth, dmPanningHeight; }
    public delegate bool MonitorEnum(IntPtr h, IntPtr dc, ref RECT r, IntPtr d);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateWindowExW(uint ex, string cls, string nome, uint estilo, int x, int y, int w, int h, IntPtr pai, IntPtr menu, IntPtr inst, IntPtr p);
    [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonitorEnum cb, IntPtr d);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfoW(IntPtr h, ref MONITORINFOEX mi);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string dev, int modo, ref DEVMODE dm);
    [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr h, int tipo, out uint x, out uint y);
    [DllImport("shcore.dll")] static extern int SetProcessDpiAwareness(int v);
    [DllImport("gdi32.dll")] static extern int ChoosePixelFormat(IntPtr dc, ref PFD p);
    [DllImport("gdi32.dll")] static extern bool SetPixelFormat(IntPtr dc, int f, ref PFD p);
    [DllImport("opengl32.dll")] static extern IntPtr wglCreateContext(IntPtr dc);
    [DllImport("opengl32.dll")] static extern bool wglMakeCurrent(IntPtr dc, IntPtr ctx);
    [DllImport("opengl32.dll")] static extern bool wglDeleteContext(IntPtr ctx);
    [DllImport("opengl32.dll")] static extern IntPtr glGetString(uint nome);
    [DllImport("d3d11.dll")] static extern int D3D11CreateDevice(IntPtr adaptador, int tipo, IntPtr sw, uint flags, int[] niveis, uint n, uint sdk, out IntPtr disp, out int nivel, out IntPtr ctx);

    public static void Escala() { try { SetProcessDpiAwareness(2); } catch { } }
    static string S(IntPtr p) { return p == IntPtr.Zero ? "" : Marshal.PtrToStringAnsi(p); }
    public static string OpenGL() {
        IntPtr w = CreateWindowExW(0, "STATIC", "", 0x80000000, 0, 0, 1, 1, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
        if (w == IntPtr.Zero) return "erro: janela";
        IntPtr dc = GetDC(w), ctx = IntPtr.Zero;
        try {
            PFD p = new PFD(); p.nSize = (ushort)Marshal.SizeOf(typeof(PFD)); p.nVersion = 1;
            p.dwFlags = 0x4 | 0x20 | 0x1; p.cColorBits = 32; p.cDepthBits = 24; p.cStencilBits = 8;
            int f = ChoosePixelFormat(dc, ref p);
            if (f == 0 || !SetPixelFormat(dc, f, ref p)) return "erro: formato de pixel";
            ctx = wglCreateContext(dc);
            if (ctx == IntPtr.Zero || !wglMakeCurrent(dc, ctx)) return "erro: contexto";
            return S(glGetString(0x1F00)) + "|" + S(glGetString(0x1F01)) + "|" + S(glGetString(0x1F02));
        } finally {
            wglMakeCurrent(IntPtr.Zero, IntPtr.Zero);
            if (ctx != IntPtr.Zero) wglDeleteContext(ctx);
            ReleaseDC(w, dc); DestroyWindow(w);
        }
    }
    public static string D3D11(int tipo) {
        int[] niveis = { 0xc100, 0xc000, 0xb100, 0xb000, 0xa100, 0xa000, 0x9300, 0x9200, 0x9100 };
        IntPtr d, c; int nivel;
        int hr = D3D11CreateDevice(IntPtr.Zero, tipo, IntPtr.Zero, 0, niveis, (uint)niveis.Length, 7, out d, out nivel, out c);
        if (hr == unchecked((int)0x80070057))
            hr = D3D11CreateDevice(IntPtr.Zero, tipo, IntPtr.Zero, 0, null, 0, 7, out d, out nivel, out c);
        if (d != IntPtr.Zero) Marshal.Release(d);
        if (c != IntPtr.Zero) Marshal.Release(c);
        if (hr < 0) return "erro 0x" + hr.ToString("X8");
        return ((nivel >> 12) & 0xF) + "_" + ((nivel >> 8) & 0xF);
    }
    public static string[] Monitores() {
        List<string> lista = new List<string>();
        MonitorEnum cb = delegate(IntPtr h, IntPtr dc, ref RECT r, IntPtr d) {
            MONITORINFOEX mi = new MONITORINFOEX(); mi.cbSize = Marshal.SizeOf(typeof(MONITORINFOEX));
            GetMonitorInfoW(h, ref mi);
            uint dx = 0, dy = 0;
            try { GetDpiForMonitor(h, 0, out dx, out dy); } catch { }
            DEVMODE dm = new DEVMODE(); dm.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
            EnumDisplaySettingsW(mi.szDevice, -1, ref dm);
            lista.Add(String.Format("{0} {1}x{2} {3}Hz {4}dpi ({5}%){6}", mi.szDevice, dm.dmPelsWidth, dm.dmPelsHeight,
                dm.dmDisplayFrequency, dx, dx * 100 / 96, (mi.dwFlags & 1) != 0 ? " principal" : ""));
            return true;
        };
        EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, cb, IntPtr.Zero);
        GC.KeepAlive(cb);
        return lista.ToArray();
    }
}
'@
$sondaArquivo = Join-Path $env:TEMP ("atalaia-coleta-video-" + [guid]::NewGuid().ToString("N") + ".json")
$sondaPs = "`$saida = '$sondaArquivo'`n`$cs = @'`n$sondaCs`n'@`n" + @'
$r = [ordered]@{ sessao = [Diagnostics.Process]::GetCurrentProcess().SessionId }
try {
    Add-Type -TypeDefinition $cs -ErrorAction Stop
    [SondaAtalaia]::Escala()
    try { $r.opengl = [SondaAtalaia]::OpenGL() } catch { $r.opengl = "erro: $($_.Exception.Message)" }
    try { $r.d3d11_hardware = [SondaAtalaia]::D3D11(1) } catch { $r.d3d11_hardware = "erro: $($_.Exception.Message)" }
    try { $r.d3d11_warp = [SondaAtalaia]::D3D11(5) } catch { $r.d3d11_warp = "erro: $($_.Exception.Message)" }
    try { $r.monitores = @([SondaAtalaia]::Monitores()) } catch { $r.monitores = @("erro: $($_.Exception.Message)") }
} catch { $r.erro = $_.Exception.Message }
[IO.File]::WriteAllText($saida, ($r | ConvertTo-Json -Depth 4), (New-Object Text.UTF8Encoding $false))
'@
$sondaB64 = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($sondaPs))
$psExe = Join-Path $PSHOME "powershell.exe"
[void](Iniciar "video" $psExe "-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand $sondaB64" -SemSaida)

# ---------------------------------------------------------------- dados comuns às seções
$so = $null; $cs = $null; $cv = $null
$usuarios = @(); $alvo = $null; $servicos = @(); $drivers = @(); $instalados = @(); $processos = @()
$recursos = @{}; $membrosAdmin = @(); $perfisDeUsuario = @()

function Membros([string]$sid) {
    try {
        @(Get-LocalGroupMember -SID $sid -ErrorAction Stop | ForEach-Object {
            [pscustomobject]@{ nome = "$($_.Name)"; sid = "$($_.SID)"; origem = "$($_.PrincipalSource)" } })
    } catch {
        # Get-LocalGroupMember falha com contas órfãs do domínio; a interface WinNT lê do mesmo jeito.
        $nomeGrupo = (NomeDaConta $sid).Split("\")[-1]
        $g = [ADSI]"WinNT://./$nomeGrupo,group"
        @($g.Invoke("Members") | ForEach-Object {
            $caminho = $_.GetType().InvokeMember("ADsPath", "GetProperty", $null, $_, $null)
            $bytes = $_.GetType().InvokeMember("objectSid", "GetProperty", $null, $_, $null)
            $partes = ($caminho -replace '^WinNT://', '') -split '/'
            $s = try { (New-Object Security.Principal.SecurityIdentifier ([byte[]]$bytes), 0).Value } catch { "" }
            [pscustomobject]@{ nome = ($partes[-2..-1] -join "\"); sid = $s; origem = "" } })
    }
}

[void](Secao "dados_comuns" {
    $script:so = Get-CimInstance Win32_OperatingSystem
    $script:cs = Get-CimInstance Win32_ComputerSystem
    $script:cv = Valores "$HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion"
    $script:membrosAdmin = Membros "S-1-5-32-544"
    $adminSids = @($membrosAdmin | ForEach-Object { $_.sid })

    # Sessões com área de trabalho: donos dos explorer.exe.
    $interativos = @{}
    Get-CimInstance Win32_Process -Filter "Name='explorer.exe'" | ForEach-Object {
        $o = Invoke-CimMethod -InputObject $_ -MethodName GetOwnerSid
        if ($o.Sid) { $interativos[$o.Sid] = $_.SessionId }
    }
    $atual = $identidade.User.Value
    $script:usuarios = @(Get-ChildItem "Registry::HKEY_USERS" | Where-Object { $_.PSChildName -match '^S-1-(5-21|12-1)-[\d-]+$' } |
        ForEach-Object {
            $sid = $_.PSChildName
            [pscustomobject]@{
                sid = $sid
                nome = NomeDaConta $sid
                raiz = "HKEY_USERS\$sid"
                interativo = $interativos.ContainsKey($sid)
                sessao = $interativos[$sid]
                atual = ($sid -eq $atual)
                admin = ($adminSids -contains $sid)
                legivel = [bool](Chave "HKEY_USERS\$sid\Software")
            } })
    # A conta avaliada é a do aluno: a sessão aberta que não é de administrador, se houver.
    $script:alvo = $usuarios | Where-Object { $_.interativo -and -not $_.admin -and $_.legivel } | Select-Object -First 1
    if (-not $alvo) { $script:alvo = $usuarios | Where-Object { $_.interativo -and $_.legivel } | Select-Object -First 1 }
    if (-not $alvo) { $script:alvo = $usuarios | Where-Object { $_.atual } | Select-Object -First 1 }

    $script:servicos = @(Get-CimInstance Win32_Service)
    $script:drivers = @(Get-CimInstance Win32_SystemDriver)
    $script:processos = @(Get-Process | ForEach-Object { $_.ProcessName } | Sort-Object -Unique)
    Get-CimInstance Win32_OptionalFeature -Filter "InstallState=1" | ForEach-Object { $script:recursos[$_.Name] = $true }

    $chaves = @("$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", "$HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall") +
        @($usuarios | ForEach-Object { "$($_.raiz)\Software\Microsoft\Windows\CurrentVersion\Uninstall" })
    $lista = foreach ($c in $chaves) {
        $k = Chave $c
        if (-not $k) { continue }
        foreach ($s in $k.GetSubKeyNames()) {
            $sk = $k.OpenSubKey($s)
            if (-not $sk) { continue }
            $n = $sk.GetValue("DisplayName")
            if ($n -and -not $sk.GetValue("SystemComponent")) { [pscustomobject]@{ nome = "$n".Trim(); versao = "$($sk.GetValue('DisplayVersion'))".Trim() } }
            $sk.Close()
        }
    }
    $script:instalados = @($lista | Sort-Object nome -Unique)
    $script:perfisDeUsuario = @(Get-ChildItem "$env:SystemDrive\Users" -Directory -Force |
        Where-Object { $_.Name -notin @("Public", "Default", "Default User", "All Users", "defaultuser0") -and -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) })
})

# gpresult em paralelo (o da máquina pede administrador). Na conta do aluno, quando é outra.
$oem = try { [Text.Encoding]::GetEncoding([int](Valor "$HKLM\SYSTEM\CurrentControlSet\Control\Nls\CodePage" "OEMCP")) } catch { [Text.Encoding]::Default }
if ($admin) { [void](Iniciar "gpresult_computador" "gpresult.exe" "/r /scope computer") }
[void](Iniciar "gpresult_usuario" "gpresult.exe" "/r /scope user")
if ($admin -and $alvo -and -not $alvo.atual) { [void](Iniciar "gpresult_aluno" "gpresult.exe" "/r /scope user /user `"$($alvo.nome)`"") }

function DoUsuario($u, [string]$rel) { if ($u) { "$($u.raiz)\$rel" } }

# ---------------------------------------------------------------- sistema
$sistema = Secao "sistema" {
    $dr = Saida "dsregcmd.exe" @("/status")
    function Campo([string]$n) {
        $l = $dr | Where-Object { $_ -match "^\s*$n\s*:" } | Select-Object -First 1
        if ($l) { ($l -replace "^\s*$n\s*:\s*", "").Trim() }
    }
    $boot = $so.LastBootUpTime
    [ordered]@{
        windows = $so.Caption
        powershell = $PSVersionTable.PSVersion.ToString()
        edicao = $cv.EditionID
        versao = if ($cv.DisplayVersion) { $cv.DisplayVersion } else { $cv.ReleaseId }
        build = "$($cv.CurrentBuild).$($cv.UBR)"
        instalado_em = if ($so.InstallDate) { $so.InstallDate.ToString("yyyy-MM-dd") } else { $null }
        arquitetura = $so.OSArchitecture
        idioma_do_sistema = (Get-WinSystemLocale).Name
        idiomas_instalados = @($so.MUILanguages)
        idioma_da_interface = (Get-UICulture).Name
        formato_regional = (Get-Culture).Name
        teclados = @((Get-WinUserLanguageList) | ForEach-Object { $_.InputMethodTips } | Select-Object -Unique)
        dominio = if ($cs.PartOfDomain) { $cs.Domain } else { $null }
        grupo_de_trabalho = if (-not $cs.PartOfDomain) { $cs.Workgroup } else { $null }
        papel_no_dominio = $cs.DomainRole
        azure_ad = [ordered]@{
            ingressado = Campo "AzureAdJoined"
            dominio_ad = Campo "DomainJoined"
            enterprise = Campo "EnterpriseJoined"
            conta_de_trabalho = Campo "WorkplaceJoined"
            locatario = Campo "TenantName"
        }
        ligado_desde = if ($boot) { $boot.ToString("s") } else { $null }
        ligado_ha_horas = if ($boot) { [math]::Round(((Get-Date) - $boot).TotalHours, 1) } else { $null }
        firmware = switch ([int](Valor "$HKLM\SYSTEM\CurrentControlSet\Control" "PEFirmwareType")) { 1 { "BIOS" } 2 { "UEFI" } default { $null } }
        secure_boot = if ($admin) { try { Confirm-SecureBootUEFI -ErrorAction Stop } catch { $null } } else { "só como administrador" }
        bios = "$((Get-CimInstance Win32_BIOS).SMBIOSBIOSVersion)"
        fabricante = $cs.Manufacturer
        modelo = $cs.Model
        hipervisor_presente = $cs.HypervisorPresent
    }
}

# ---------------------------------------------------------------- hardware e vídeo
$hardware = Secao "hardware" {
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $pentes = @(Get-CimInstance Win32_PhysicalMemory)
    $classe = "$HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}"
    $drvVideo = @(Subchaves $classe | Where-Object { $_ -match '^\d{4}$' } | ForEach-Object {
        $v = Valores "$classe\$_"
        if ($v -and $v.DriverDesc) {
            [ordered]@{
                placa = $v.DriverDesc
                fornecedor = $v.ProviderName
                versao = $v.DriverVersion
                data = $v.DriverDate
                dispositivo = $v.MatchingDeviceId
                opengl_icd = $v.OpenGLDriverName
                opengl_icd_32bits = $v.OpenGLDriverNameWow
                direct3d_umd = $v.UserModeDriverName
                vulkan = $v.VulkanDriverName
            }
        } })
    $icdAntigos = @("$HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\OpenGLDrivers", "$HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows NT\CurrentVersion\OpenGLDrivers") |
        ForEach-Object { $c = $_; Subchaves $c | ForEach-Object { "$_ ($(Valor "$c\$_" 'Dll'))" } }
    $vulkanIcd = @(@("$HKLM\SOFTWARE\Khronos\Vulkan\Drivers", "$HKLM\SOFTWARE\WOW6432Node\Khronos\Vulkan\Drivers") | ForEach-Object {
        $k = Chave $_; if ($k) { $k.GetValueNames() } })
    [ordered]@{
        processador = "$($cpu.Name)".Trim()
        nucleos = $cpu.NumberOfCores
        threads = $cpu.NumberOfLogicalProcessors
        mhz = $cpu.MaxClockSpeed
        memoria_gb = [math]::Round($cs.TotalPhysicalMemory / 1GB, 1)
        pentes = $pentes.Count
        memoria_mhz = ($pentes | Select-Object -First 1).Speed
        video = @(Get-CimInstance Win32_VideoController | ForEach-Object {
            [ordered]@{
                placa = $_.Name
                driver = $_.DriverVersion
                data_driver = if ($_.DriverDate) { $_.DriverDate.ToString("yyyy-MM-dd") } else { $null }
                memoria_mb = if ($_.AdapterRAM) { [math]::Round($_.AdapterRAM / 1MB) } else { $null }
                dispositivo = ("$($_.PNPDeviceID)" -split '&SUBSYS')[0]
                estado = $_.Status
                resolucao = "$($_.CurrentHorizontalResolution)x$($_.CurrentVerticalResolution)"
                frequencia = $_.CurrentRefreshRate
                dlls = $_.InstalledDisplayDrivers
            } })
        drivers_de_video = $drvVideo
        opengl_icd_antigos = @($icdAntigos)
        vulkan_runtime = (Test-Path "$env:windir\System32\vulkan-1.dll")
        vulkan_icd = $vulkanIcd
        # preenchidos no fim pelo teste de vídeo
        opengl = $null
        direct3d11 = $null
        monitores = $null
    }
}

# ---------------------------------------------------------------- contas
$contas = Secao "contas" {
    $locais = @(Get-CimInstance Win32_UserAccount -Filter "LocalAccount=True")
    $grupos = @(Get-CimInstance Win32_Group -Filter "LocalAccount=True" | ForEach-Object { $_.Name })
    $nomesAdmin = @($membrosAdmin | ForEach-Object { $_.nome })
    # Grupos amplos entre os administradores tornam todo mundo administrador.
    $amplos = @($membrosAdmin | Where-Object { $_.sid -match '^(S-1-1-0|S-1-5-4|S-1-5-11|S-1-5-32-545)$' -or $_.sid -match '-513$' } | ForEach-Object { $_.nome })
    $padraoAdmin = @($membrosAdmin | Where-Object { $_.sid -match '-(500|512|519)$' } | ForEach-Object { $_.nome })
    $outrosAdmin = @($nomesAdmin | Where-Object { $_ -notin $padraoAdmin })
    $pareceAluno = '\\(\d{8,20}|.*(aluno|estud|lab|turma|user|usu[aá]rio|convidad|guest|visitante|pc\d).*)$'
    $alunosAdmin = @($outrosAdmin | Where-Object { $_ -match $pareceAluno }) +
        @($usuarios | Where-Object { $_.interativo -and $_.admin -and -not $_.atual } | ForEach-Object { $_.nome }) | Select-Object -Unique

    # Nomes completos: contas locais, perfis de rede em cache e a tela de logon.
    $completos = New-Object System.Collections.ArrayList
    $fontes = [ordered]@{}
    $comNome = @($locais | Where-Object { "$($_.FullName)".Trim() } | ForEach-Object { "$($_.FullName)".Trim() })
    $fontes.contas_locais = "$($comNome.Count) de $($locais.Count)"
    $comNome | ForEach-Object { [void]$completos.Add($_) }
    $rede = @(Get-CimInstance Win32_NetworkLoginProfile | Where-Object { $_.Name -notmatch '^NT AUTHORITY|^AUTORIDADE NT' })
    $redeNome = @($rede | Where-Object { "$($_.FullName)".Trim() } | ForEach-Object { "$($_.FullName)".Trim() })
    $fontes.perfis_de_rede = "$($redeNome.Count) de $($rede.Count)"
    $redeNome | ForEach-Object { [void]$completos.Add($_) }
    $logonUi = "$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\LogonUI"
    $telaLogon = @(@(Valor $logonUi "LastLoggedOnDisplayName") + @(Subchaves "$logonUi\SessionData" | ForEach-Object { Valor "$logonUi\SessionData\$_" "LoggedOnDisplayName" }) |
        Where-Object { "$_".Trim() })
    $fontes.tela_de_logon = $telaLogon.Count
    $telaLogon | ForEach-Object { [void]$completos.Add("$_".Trim()) }
    $unicos = @($completos | Select-Object -Unique)
    $pessoas = @($unicos | Where-Object { PareceNomeDePessoa $_ })

    $winlogon = "$HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon"
    $wl = Chave $winlogon
    $perfis = @(Get-CimInstance Win32_UserProfile | Where-Object { -not $_.Special })
    $limiteUso = (Get-Date).AddDays(-30)
    [ordered]@{
        contas_locais = @($locais | ForEach-Object { [ordered]@{ nome = $_.Name; ativa = -not $_.Disabled; admin = ($nomesAdmin -contains "$($env:COMPUTERNAME)\$($_.Name)") } })
        grupos_locais = $grupos
        administradores = $nomesAdmin
        administradores_alem_do_padrao = $outrosAdmin
        grupos_amplos_no_admin = $amplos
        todos_sao_admin = ($amplos.Count -gt 0)
        parecem_alunos_admin = @($alunosAdmin | Where-Object { $_ })
        area_de_trabalho_remota = @(Membros "S-1-5-32-555" | ForEach-Object { $_.nome })
        usuarios_avancados = @(Membros "S-1-5-32-547" | ForEach-Object { $_.nome })
        contas_carregadas = @($usuarios | ForEach-Object { [ordered]@{ nome = $_.nome; sessao_com_area_de_trabalho = $_.interativo; sessao = $_.sessao; admin = $_.admin; esta_coleta = $_.atual } })
        conta_avaliada = if ($alvo) { $alvo.nome } else { $null }
        sessoes = @(Saida "quser.exe" @())
        nomes_completos = [ordered]@{
            encontrados = $unicos.Count
            parecem_nome_de_pessoa = $pessoas.Count
            amostra_mascarada = @($pessoas | Select-Object -First 3 | ForEach-Object { Mascarar $_ })
            fontes = $fontes
        }
        perfis = [ordered]@{
            total = $perfis.Count
            usados_ultimos_30_dias = @($perfis | Where-Object { $_.LastUseTime -and $_.LastUseTime -gt $limiteUso }).Count
            moveis = @($perfis | Where-Object { $_.RoamingConfigured }).Count
            obrigatorios = @($perfis | Where-Object { ($_.Status -band 4) -or "$($_.LocalPath)" -match '\.man$' }).Count
            temporarios = @($perfis | Where-Object { $_.Status -band 1 }).Count
            pastas_em_users = $perfisDeUsuario.Count
        }
        login_automatico = [ordered]@{
            ligado = ("$(Valor $winlogon 'AutoAdminLogon')" -eq "1")
            conta = Valor $winlogon "DefaultUserName"
            dominio = Valor $winlogon "DefaultDomainName"
            senha_gravada_no_registro = [bool]($wl -and ($wl.GetValueNames() -contains "DefaultPassword"))
            forcado = Valor $winlogon "ForceAutoLogon"
        }
        ultimo_login = Valor $logonUi "LastLoggedOnSAMUser"
        oculta_ultimo_usuario = Valor "$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System" "DontDisplayLastUserName"
        troca_rapida_oculta = Valor "$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System" "HideFastUserSwitching"
    }
}

# ---------------------------------------------------------------- políticas
function NivelUac($s) {
    if ("$($s.EnableLUA)" -eq "0") { return "desligado" }
    switch ("$($s.ConsentPromptBehaviorAdmin)/$($s.PromptOnSecureDesktop)") {
        "2/1" { "sempre notificar" }
        "5/1" { "padrão" }
        "5/0" { "padrão sem escurecer a tela" }
        "0/0" { "nunca notificar" }
        "0/1" { "nunca notificar" }
        default { "personalizado" }
    }
}
$politicas = Secao "politicas" {
    $sysM = Valores "$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System"
    $gpoMaquina = @(Subchaves "$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Group Policy\State\Machine\GPO-List" | ForEach-Object {
        Valor "$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Group Policy\State\Machine\GPO-List\$_" "DisplayName" })
    $gpoAluno = if ($alvo) { @(Subchaves "$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Group Policy\State\$($alvo.sid)\GPO-List" | ForEach-Object {
        Valor "$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Group Policy\State\$($alvo.sid)\GPO-List\$_" "DisplayName" }) } else { @() }

    # Restrições por conta carregada: o valor da conta vale; sem ele, o da máquina.
    $porConta = [ordered]@{}
    foreach ($u in $usuarios) {
        $r = [ordered]@{}
        $fontesPol = [ordered]@{
            "Policies\System" = "Software\Microsoft\Windows\CurrentVersion\Policies\System"
            "Policies\Explorer" = "Software\Microsoft\Windows\CurrentVersion\Policies\Explorer"
            "Policies\Microsoft\Windows\System" = "Software\Policies\Microsoft\Windows\System"
            "Policies\Microsoft\Windows\Explorer" = "Software\Policies\Microsoft\Windows\Explorer"
            "Policies\Microsoft\Windows\WindowsCopilot" = "Software\Policies\Microsoft\Windows\WindowsCopilot"
        }
        foreach ($n in $fontesPol.Keys) { $r[$n] = Valores "$($u.raiz)\$($fontesPol[$n])" }
        $r.DisallowRun = Valores "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer\DisallowRun"
        $r.RestrictRun = Valores "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer\RestrictRun"
        $porConta[$u.nome] = $r
    }
    function Efetivo([string]$rel, [string]$nome) {
        $vu = if ($alvo) { Valor "$($alvo.raiz)\$rel" $nome } else { $null }
        $vm = Valor "$HKLM\$rel" $nome
        if ($null -ne $vu) { "$vu (conta)" } elseif ($null -ne $vm) { "$vm (máquina)" } else { $null }
    }
    $sysRel = "Software\Microsoft\Windows\CurrentVersion\Policies\System"
    $expRel = "Software\Microsoft\Windows\CurrentVersion\Policies\Explorer"
    $winSysRel = "Software\Policies\Microsoft\Windows\System"

    $applocker = $null
    try {
        $xml = [xml](Get-AppLockerPolicy -Effective -Xml -ErrorAction Stop)
        $applocker = @($xml.AppLockerPolicy.RuleCollection | Where-Object { $_ -and $_.Type } | ForEach-Object {
            "$($_.Type): $($_.EnforcementMode), $(@($_.ChildNodes | Where-Object { $_.NodeType -eq 'Element' -and $_.LocalName -ne 'RuleCollectionExtensions' }).Count) regras" })
    } catch { $applocker = "erro: $($_.Exception.Message)" }
    $dg = Get-CimInstance -Namespace root\Microsoft\Windows\DeviceGuard -ClassName Win32_DeviceGuard
    $estadoCi = @{ 0 = "desligado"; 1 = "auditoria"; 2 = "aplicado" }
    $safer = "$HKLM\SOFTWARE\Policies\Microsoft\Windows\Safer\CodeIdentifiers"
    $srp = $null
    if ($null -ne (Valor $safer "DefaultLevel")) {
        $regras = [ordered]@{}
        foreach ($nivel in Subchaves $safer) { foreach ($tipo in Subchaves "$safer\$nivel") { $regras["$nivel\$tipo"] = @(Subchaves "$safer\$nivel\$tipo").Count } }
        $srp = [ordered]@{ nivel_padrao = Valor $safer "DefaultLevel"; escopo = Valor $safer "PolicyScope"; transparente = Valor $safer "TransparentEnabled"; regras = $regras }
    }
    $mp = Get-MpComputerStatus
    $pref = Get-MpPreference
    function Contar($lista) {
        if ("$lista" -match '^N/A') { "só como administrador" } else { @($lista | Where-Object { $_ }).Count }
    }
    $ifeo = "$HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options"
    $depuradores = @(Subchaves $ifeo | ForEach-Object { $d = Valor "$ifeo\$_" "Debugger"; if ($d) { "$_ -> $(Split-Path -Leaf ("$d" -replace '"', '' -split '\s+')[0])" } })
    [ordered]@{
        gpos_da_maquina = @($gpoMaquina | Where-Object { $_ })
        gpos_da_conta_avaliada = @($gpoAluno | Where-Object { $_ })
        gpresult = $null
        gerenciador_de_tarefas_desligado = Efetivo $sysRel "DisableTaskMgr"
        registro_desligado = Efetivo $sysRel "DisableRegistryTools"
        cmd_desligado = Efetivo $winSysRel "DisableCMD"
        executar_desligado = Efetivo $expRel "NoRun"
        teclas_windows_desligadas = Efetivo $expRel "NoWinKeys"
        painel_de_controle_desligado = Efetivo $expRel "NoControlPanel"
        bloqueio_da_estacao_desligado = Efetivo $sysRel "DisableLockWorkstation"
        sair_desligado = Efetivo $expRel "NoLogoff"
        programas_proibidos = if ($alvo) { Valores "$($alvo.raiz)\$expRel\DisallowRun" } else { $null }
        programas_permitidos = if ($alvo) { Valores "$($alvo.raiz)\$expRel\RestrictRun" } else { $null }
        copilot_desligado = Efetivo "Software\Policies\Microsoft\Windows\WindowsCopilot" "TurnOffWindowsCopilot"
        historico_da_area_de_transferencia = Efetivo $winSysRel "AllowClipboardHistory"
        area_de_transferencia_entre_aparelhos = Efetivo $winSysRel "AllowCrossDeviceClipboard"
        loja = Valores "$HKLM\SOFTWARE\Policies\Microsoft\WindowsStore"
        powershell = [ordered]@{
            politicas_de_execucao = @(Get-ExecutionPolicy -List | ForEach-Object { "$($_.Scope): $($_.ExecutionPolicy)" })
            modo_de_linguagem = "$($ExecutionContext.SessionState.LanguageMode)"
            pslockdown = [Environment]::GetEnvironmentVariable("__PSLockdownPolicy", "Machine")
            politica_gpo = Valores "$HKLM\SOFTWARE\Policies\Microsoft\Windows\PowerShell"
            v2_habilitado = [bool]($recursos["MicrosoftWindowsPowerShellV2"])
        }
        applocker = $applocker
        applocker_servico = "$(($servicos | Where-Object { $_.Name -eq 'AppIDSvc' }).State)"
        wdac = [ordered]@{
            codigo_do_kernel = $estadoCi[[int]$dg.CodeIntegrityPolicyEnforcementStatus]
            codigo_de_usuario = $estadoCi[[int]$dg.UsermodeCodeIntegrityPolicyEnforcementStatus]
            vbs = $dg.VirtualizationBasedSecurityStatus
            servicos_configurados = @($dg.SecurityServicesConfigured)
            servicos_rodando = @($dg.SecurityServicesRunning)
            politicas_ativas = @(Get-ChildItem "$env:windir\System32\CodeIntegrity\CiPolicies\Active" -Filter *.cip).Count
            sipolicy = (Test-Path "$env:windir\System32\CodeIntegrity\SiPolicy.p7b")
        }
        restricao_de_software = $srp
        uac = [ordered]@{
            nivel = NivelUac $sysM
            EnableLUA = $sysM.EnableLUA
            ConsentPromptBehaviorAdmin = $sysM.ConsentPromptBehaviorAdmin
            ConsentPromptBehaviorUser = $sysM.ConsentPromptBehaviorUser
            PromptOnSecureDesktop = $sysM.PromptOnSecureDesktop
        }
        antivirus = @(Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct | ForEach-Object {
            [ordered]@{ nome = $_.displayName; estado = ('{0:X6}' -f $_.productState) } })
        defender = [ordered]@{
            ligado = $mp.AntivirusEnabled
            tempo_real = $mp.RealTimeProtectionEnabled
            protecao_contra_adulteracao = $mp.IsTamperProtected
            modo = $mp.AMRunningMode
            assinaturas = if ($mp.AntivirusSignatureLastUpdated) { $mp.AntivirusSignatureLastUpdated.ToString("yyyy-MM-dd") } else { $null }
            exclusoes_de_pasta = Contar $pref.ExclusionPath
            exclusoes_de_processo = Contar $pref.ExclusionProcess
            exclusoes_de_extensao = Contar $pref.ExclusionExtension
        }
        smartscreen = [ordered]@{
            explorer = Valor "$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer" "SmartScreenEnabled"
            politica = Valor "$HKLM\SOFTWARE\Policies\Microsoft\Windows\System" "EnableSmartScreen"
            nivel = Valor "$HKLM\SOFTWARE\Policies\Microsoft\Windows\System" "ShellSmartScreenLevel"
            edge = Valor "$HKLM\SOFTWARE\Policies\Microsoft\Edge" "SmartScreenEnabled"
        }
        depuradores_ifeo = $depuradores
        maquina = [ordered]@{
            "Policies\System" = $sysM
            "Policies\Explorer" = Valores "$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer"
            "Policies\Microsoft\Windows\System" = Valores "$HKLM\SOFTWARE\Policies\Microsoft\Windows\System"
            "Policies\Microsoft\Windows\Explorer" = Valores "$HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer"
        }
        por_conta = $porConta
    }
}

# ---------------------------------------------------------------- multitarefa: Visão de Tarefas, áreas virtuais, Snap
$multitarefa = Secao "multitarefa" {
    $teclado = @(Get-CimInstance -Namespace root\standardcimv2\embedded -ClassName WEKF_PredefinedKey | Where-Object { $_.Enabled } | ForEach-Object { $_.Id })
    $porConta = [ordered]@{}
    foreach ($u in $usuarios) {
        $adv = Valores "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"
        $desk = Valores "$($u.raiz)\Control Panel\Desktop"
        $mascara = Valor "$($u.raiz)\Control Panel\Desktop" "UserPreferencesMask"
        $ids = Valor "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops" "VirtualDesktopIDs"
        if (-not $ids) {
            # Builds antigas do Windows 10 guardam por sessão.
            $si = "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo"
            foreach ($s in Subchaves $si) { $x = Valor "$si\$s\VirtualDesktops" "VirtualDesktopIDs"; if ($x) { $ids = $x } }
        }
        $esconde = Primeiro (Valor "$($u.raiz)\Software\Policies\Microsoft\Windows\Explorer" "HideTaskViewButton") (Valor "$HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer" "HideTaskViewButton")
        $semWin = Primeiro (Valor "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Policies\Explorer" "NoWinKeys") (Valor "$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer" "NoWinKeys")
        $desligadas = "$(Valor "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced" 'DisabledHotkeys')"
        $mostrarBotao = Valor "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced" "ShowTaskViewButton"
        $winTabBloq = ("$semWin" -eq "1") -or ($teclado -contains "Win+Tab")
        $winCtrlDBloq = ("$semWin" -eq "1") -or ($desligadas -match 'D') -or ($teclado -match 'Ctrl\+Win\+D|Win\+Ctrl\+D')
        $porConta[$u.nome] = [ordered]@{
            botao_visao_de_tarefas = if ("$esconde" -eq "1") { "oculto por política" } elseif ("$mostrarBotao" -eq "0") { "oculto" } else { "visível" }
            ShowTaskViewButton = $mostrarBotao
            HideTaskViewButton_politica = $esconde
            NoWinKeys = $semWin
            DisabledHotkeys = if ($desligadas) { $desligadas } else { $null }
            win_tab_provavel = -not $winTabBloq
            win_ctrl_d_provavel = -not $winCtrlDBloq
            areas_de_trabalho_virtuais = if ($ids -is [byte[]]) { [math]::Max(1, [int]($ids.Length / 16)) } else { 1 }
            VirtualDesktopTaskbarFilter = $adv.VirtualDesktopTaskbarFilter
            VirtualDesktopAltTabFilter = $adv.VirtualDesktopAltTabFilter
            MultiTaskingAltTabFilter = $adv.MultiTaskingAltTabFilter
            snap = [ordered]@{
                WindowArrangementActive = $desk.WindowArrangementActive
                SnapAssist = $adv.SnapAssist
                EnableSnapAssistFlyout = $adv.EnableSnapAssistFlyout
                EnableSnapBar = $adv.EnableSnapBar
                SnapFill = $adv.SnapFill
                JointResize = $adv.JointResize
            }
            protecao_de_tela = [ordered]@{
                ligada = $desk.ScreenSaveActive
                pede_senha = $desk.ScreenSaverIsSecure
                segundos = $desk.ScreenSaveTimeOut
                politica = Valores "$($u.raiz)\Software\Policies\Microsoft\Windows\Control Panel\Desktop"
            }
            escala = [ordered]@{ LogPixels = $desk.LogPixels; Win8DpiScaling = $desk.Win8DpiScaling; AppliedDPI = Valor "$($u.raiz)\Control Panel\Desktop\WindowMetrics" "AppliedDPI" }
            area_virtual_atual = [bool](Valor "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops" "CurrentVirtualDesktop")
            # Animações e efeitos visuais: pesam no desenho do painel e do app em máquinas fracas.
            aparencia = [ordered]@{
                UserPreferencesMask = if ($mascara -is [byte[]]) { ($mascara | ForEach-Object { $_.ToString("X2") }) -join "" } else { $null }
                DragFullWindows = $desk.DragFullWindows
                MinAnimate = Valor "$($u.raiz)\Control Panel\Desktop\WindowMetrics" "MinAnimate"
                VisualFXSetting = Valor "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Explorer\VisualEffects" "VisualFXSetting"
                TaskbarAnimations = $adv.TaskbarAnimations
                EnableTransparency = Valor "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize" "EnableTransparency"
            }
            explorer_advanced = $adv
        }
    }
    [ordered]@{
        conta_avaliada = if ($alvo) { $alvo.nome } else { $null }
        teclas_bloqueadas_keyboard_filter = $teclado
        por_conta = $porConta
    }
}

# ---------------------------------------------------------------- shell, quiosque
$shell = Secao "shell" {
    $wl = "$HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon"
    $acessoAtribuido = $null
    try { $acessoAtribuido = @(Get-AssignedAccess -ErrorAction Stop | ForEach-Object { "$($_.UserName): $($_.AppName)" }) } catch {}
    $porConta = [ordered]@{}
    foreach ($u in $usuarios) {
        $porConta[$u.nome] = [ordered]@{
            shell_winlogon = Valor "$($u.raiz)\Software\Microsoft\Windows NT\CurrentVersion\Winlogon" "Shell"
            shell_politica = Valor "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Policies\System" "Shell"
        }
    }
    [ordered]@{
        shell_da_maquina = Valor $wl "Shell"
        userinit = Valor $wl "Userinit"
        shell_trocado = ("$(Valor $wl 'Shell')" -notmatch '^\s*explorer(\.exe)?\s*$')
        por_conta = $porConta
        acesso_atribuido = $acessoAtribuido
        acesso_atribuido_registro = Arvore "$HKLM\SOFTWARE\Microsoft\Windows\AssignedAccessConfiguration" 1
        acesso_atribuido_csp = (Test-Path "Registry::$HKLM\SOFTWARE\Microsoft\Windows\AssignedAccessCsp")
        shell_launcher_recurso = [bool]$recursos["Client-EmbeddedShellLauncher"]
        shell_launcher = @(Get-CimInstance -Namespace root\standardcimv2\embedded -ClassName WESL_UserSetting | ForEach-Object { "$(NomeDaConta $_.Sid): $($_.Shell)" })
        shell_launcher_registro = Arvore "$HKLM\SOFTWARE\Microsoft\Windows Embedded\Shell Launcher" 1
        keyboard_filter_recurso = [bool]$recursos["Client-KeyboardFilter"]
        explorer_rodando_na_conta_avaliada = [bool]($alvo -and $alvo.interativo)
    }
}

# ---------------------------------------------------------------- congelamento e restauração
$congeladores = [ordered]@{
    "Deep Freeze" = 'Deep ?Freeze|DeepFrz|DFServ|FrzState|Faronics'
    "Reboot Restore Rx / RollBack Rx" = 'Reboot ?Restore|RollBack ?Rx|Horizon ?DataSys'
    "Shadow Defender" = 'Shadow ?Defender|\\diskpt\.sys'
    "Toolwiz Time Freeze" = 'Time ?Freeze|Toolwiz'
    "Returnil" = 'Returnil'
    "Drive Vaccine / Eaz-Fix" = 'Drive ?Vaccine|Eaz-?Fix'
    "Reborn" = 'Reborn'
    "Windows SteadyState" = 'SteadyState'
    "Comodo Time Machine" = 'Comodo Time Machine'
    "Clean Slate / Centurion" = 'Clean ?Slate|Centurion'
    "Smart Shield" = 'Smart ?Shield'
    "Unified Write Filter (UWF)" = '\buwf|uwfmgr|uwfservicing'
    "Enhanced Write Filter (EWF)" = '\bewf\b|ewfmgr'
}
function Procurar([string]$padrao) {
    [ordered]@{
        servicos = @($servicos | Where-Object { "$($_.Name) $($_.DisplayName) $($_.PathName)" -match $padrao } | ForEach-Object { "$($_.Name) ($($_.State), $($_.StartMode))" })
        drivers = @($drivers | Where-Object { "$($_.Name) $($_.DisplayName) $($_.PathName)" -match $padrao } | ForEach-Object { "$($_.Name) ($($_.State), $($_.StartMode))" })
        programas = @($instalados | Where-Object { $_.nome -match $padrao } | ForEach-Object { "$($_.nome) $($_.versao)".Trim() })
        processos = @($processos | Where-Object { $_ -match $padrao })
    }
}
$congelamento = Secao "congelamento" {
    $achados = [ordered]@{}
    foreach ($n in $congeladores.Keys) {
        $r = Procurar $congeladores[$n]
        if ($r.servicos.Count + $r.drivers.Count + $r.programas.Count + $r.processos.Count) { $achados[$n] = $r }
    }
    $df = @("$env:windir\SysWOW64\DFC.exe", "$env:windir\System32\DFC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
    $dfEstado = $null
    if ($df) {
        $p = Start-Process $df -ArgumentList "get /ISFROZEN" -WindowStyle Hidden -PassThru
        if ($p -and $p.WaitForExit(5000)) { $dfEstado = switch ($p.ExitCode) { 1 { "congelado" } 0 { "descongelado" } default { "código $($p.ExitCode)" } } }
    }
    $uwf = Get-CimInstance -Namespace root\standardcimv2\embedded -ClassName UWF_Filter
    $uwfVol = @(Get-CimInstance -Namespace root\standardcimv2\embedded -ClassName UWF_Volume | Where-Object { $_.CurrentSession } | ForEach-Object { "$($_.DriveLetter) protegido=$($_.Protected)" })
    $filtros = if ($admin) { @(Saida "fltmc.exe" @("filters") | Select-Object -Skip 2 | ForEach-Object { ($_ -split '\s+')[0] } | Where-Object { $_ -and $_ -notmatch '^-+$' }) } else { "só como administrador" }
    [ordered]@{
        encontrados = @($achados.Keys)
        detalhes = $achados
        deep_freeze_estado = $dfEstado
        uwf_recurso = [bool]$recursos["Client-UnifiedWriteFilter"]
        uwf_ligado = if ($uwf) { $uwf.CurrentEnabled } else { $null }
        uwf_ligado_no_proximo_boot = if ($uwf) { $uwf.NextEnabled } else { $null }
        uwf_volumes = $uwfVol
        uwfmgr = (Test-Path "$env:windir\System32\uwfmgr.exe")
        ewfmgr = (Test-Path "$env:windir\System32\ewfmgr.exe")
        filtros_de_arquivo = $filtros
    }
}

# ---------------------------------------------------------------- navegadores
$politicasNav = [ordered]@{
    edge = "Software\Policies\Microsoft\Edge"
    chrome = "Software\Policies\Google\Chrome"
    firefox = "Software\Policies\Mozilla\Firefox"
    brave = "Software\Policies\BraveSoftware\Brave"
    opera = "Software\Policies\Opera Software\Opera"
}
function ResumoPolitica([string]$nav, [string]$raiz) {
    $c = "$raiz\$($politicasNav[$nav])"
    $v = Valores $c
    if ($null -eq $v) { return $null }
    function Lista([string]$s) { $x = Valores "$c\$s"; if ($x) { $x.Count } else { $null } }
    if ($nav -eq "firefox") {
        [ordered]@{
            navegacao_privada_desligada = $v.DisablePrivateBrowsing
            ferramentas_de_dev_desligadas = $v.DisableDeveloperTools
            extensoes = Arvore "$c\Extensions" 1
            configuracoes_de_extensoes = if (Chave "$c\ExtensionSettings") { "sim" } else { $null }
            dns_sobre_https = Valores "$c\DNSOverHTTPS"
            proxy = Valores "$c\Proxy"
            sites_bloqueados = Lista "WebsiteFilter\Block"
            todos_os_valores = Arvore $c 1
        }
    } else {
        [ordered]@{
            modo_anonimo = if ($nav -eq "edge") { $v.InPrivateModeAvailability } else { $v.IncognitoModeAvailability }
            convidado = $v.BrowserGuestModeEnabled
            adicionar_pessoa = $v.BrowserAddPersonEnabled
            ferramentas_de_dev = $v.DeveloperToolsAvailability
            extensoes_bloqueadas = Lista "ExtensionInstallBlocklist"
            extensoes_permitidas = Lista "ExtensionInstallAllowlist"
            extensoes_forcadas = Lista "ExtensionInstallForcelist"
            configuracoes_de_extensoes = if ($v.ExtensionSettings) { "sim" } else { $null }
            dns_sobre_https = $v.DnsOverHttpsMode
            dns_proprio = $v.BuiltInDnsClientEnabled
            proxy = (@($v.ProxyMode, $v.ProxyServer, $v.ProxyPacUrl, $v.ProxySettings) | Where-Object { $_ }) -join " "
            urls_bloqueadas = Lista "URLBlocklist"
            urls_permitidas = Lista "URLAllowlist"
            barra_lateral = $v.HubsSidebarEnabled
            todos_os_valores = Arvore $c 1
        }
    }
}
function ContarChromium([string]$dados) {
    if (-not (Test-Path -LiteralPath $dados)) { return $null }
    $r = [ordered]@{}
    Get-ChildItem -LiteralPath $dados -Directory | Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName "Preferences") } | ForEach-Object {
        $r[$_.Name] = @(Get-ChildItem -LiteralPath (Join-Path $_.FullName "Extensions") -Directory | Where-Object { $_.Name -ne "Temp" }).Count }
    $r
}
$navegadores = Secao "navegadores" {
    $registrados = foreach ($raiz in @("$HKLM\SOFTWARE\Clients\StartMenuInternet", "$HKLM\SOFTWARE\WOW6432Node\Clients\StartMenuInternet") +
                   @($usuarios | ForEach-Object { "$($_.raiz)\Software\Clients\StartMenuInternet" })) {
        foreach ($s in Subchaves $raiz) {
            $cmd = "$(Valor "$raiz\$s\shell\open\command" '')"
            $exe = if ($cmd -match '^\s*"([^"]+)"') { $matches[1] } elseif ($cmd -match '^\s*(\S+\.exe)') { $matches[1] } else { $null }
            [pscustomobject]@{ nome = "$(Valor "$raiz\$s" '')"; chave = $s; versao = Versao $exe; exe = $exe }
        }
    }
    $conhecidos = @(
        @("Edge", "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"), @("Edge", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe"),
        @("Chrome", "$env:ProgramFiles\Google\Chrome\Application\chrome.exe"), @("Chrome", "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe"),
        @("Firefox", "$env:ProgramFiles\Mozilla Firefox\firefox.exe"), @("Firefox", "${env:ProgramFiles(x86)}\Mozilla Firefox\firefox.exe"),
        @("Brave", "$env:ProgramFiles\BraveSoftware\Brave-Browser\Application\brave.exe"),
        @("Opera", "$env:ProgramFiles\Opera\opera.exe"), @("Vivaldi", "$env:ProgramFiles\Vivaldi\Application\vivaldi.exe"),
        @("Chromium", "$env:ProgramFiles\Chromium\Application\chrome.exe"), @("LibreWolf", "$env:ProgramFiles\LibreWolf\librewolf.exe"),
        @("Waterfox", "$env:ProgramFiles\Waterfox\waterfox.exe"))
    $porPerfil = @(
        @("Chrome", "AppData\Local\Google\Chrome\Application\chrome.exe"), @("Brave", "AppData\Local\BraveSoftware\Brave-Browser\Application\brave.exe"),
        @("Opera", "AppData\Local\Programs\Opera\opera.exe"), @("Opera GX", "AppData\Local\Programs\Opera GX\opera.exe"),
        @("Vivaldi", "AppData\Local\Vivaldi\Application\vivaldi.exe"), @("Yandex", "AppData\Local\Yandex\YandexBrowser\Application\browser.exe"),
        @("Firefox", "AppData\Local\Mozilla Firefox\firefox.exe"), @("Chromium", "AppData\Local\Chromium\Application\chrome.exe"),
        @("Arc", "AppData\Local\Microsoft\WindowsApps\Arc.exe"), @("Comet", "AppData\Local\Perplexity\Comet\Application\comet.exe"))
    $instaladosNav = @(foreach ($k in $conhecidos) { $v = Versao $k[1]; if ($v) { [ordered]@{ navegador = $k[0]; versao = $v; onde = "máquina" } } }) +
        @(foreach ($p in $perfisDeUsuario) { foreach ($k in $porPerfil) { $v = Versao (Join-Path $p.FullName $k[1]); if ($v) { [ordered]@{ navegador = $k[0]; versao = $v; onde = "perfil $($p.Name)" } } } })
    $politicas = [ordered]@{}
    foreach ($nav in $politicasNav.Keys) {
        $m = ResumoPolitica $nav $HKLM
        $u = if ($alvo) { ResumoPolitica $nav $alvo.raiz } else { $null }
        if ($m -or $u) { $politicas[$nav] = [ordered]@{ maquina = $m; conta_avaliada = $u } }
    }
    $ffPol = @("$env:ProgramFiles\Mozilla Firefox\distribution\policies.json", "${env:ProgramFiles(x86)}\Mozilla Firefox\distribution\policies.json") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($ffPol) {
        $j = Get-Content $ffPol -Raw | ConvertFrom-Json
        $politicas["firefox_policies_json"] = @($j.policies.PSObject.Properties | ForEach-Object { $_.Name })
    }
    $padrao = [ordered]@{}
    foreach ($u in $usuarios) {
        $padrao[$u.nome] = "$(Valor "$($u.raiz)\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice" 'ProgId')"
    }
    $extensoes = [ordered]@{}
    foreach ($p in $perfisDeUsuario) {
        $local = Join-Path $p.FullName "AppData\Local"
        $roaming = Join-Path $p.FullName "AppData\Roaming"
        $e = [ordered]@{}
        $e.edge = ContarChromium "$local\Microsoft\Edge\User Data"
        $e.chrome = ContarChromium "$local\Google\Chrome\User Data"
        $e.brave = ContarChromium "$local\BraveSoftware\Brave-Browser\User Data"
        $e.vivaldi = ContarChromium "$local\Vivaldi\User Data"
        if (Test-Path "$roaming\Opera Software\Opera Stable") { $e.opera = @(Get-ChildItem "$roaming\Opera Software\Opera Stable\Extensions" -Directory).Count }
        $ff = "$roaming\Mozilla\Firefox\Profiles"
        if (Test-Path $ff) {
            $fx = [ordered]@{}
            Get-ChildItem $ff -Directory | ForEach-Object { $fx[$_.Name] = @(Get-ChildItem (Join-Path $_.FullName "extensions") -Filter *.xpi).Count }
            $e.firefox = $fx
        }
        $vazios = @($e.Keys | Where-Object { $null -eq $e[$_] })
        foreach ($k in $vazios) { $e.Remove($k) }
        if ($e.Count) { $extensoes[$p.Name] = $e }
    }
    [ordered]@{
        registrados = @($registrados | ForEach-Object { [ordered]@{ nome = $_.nome; versao = $_.versao } } | Sort-Object { $_.nome } -Unique)
        instalados = $instaladosNav
        padrao_por_conta = $padrao
        politica_de_associacoes = Valor "$HKLM\SOFTWARE\Policies\Microsoft\Windows\System" "DefaultAssociationsConfiguration"
        politicas = $politicas
        extensoes_por_perfil = if ($admin -or $perfisDeUsuario.Count -le 1) { $extensoes } else { "só como administrador (pastas de outras contas)" }
    }
}

# ---------------------------------------------------------------- rede
# Contas de rede em [uint64]: no PowerShell 5.1 0xFFFFFFFF é -1 (Int32).
$todosOsBits = [uint64]4294967295
function IpParaNumero([string]$ip) { $b = ([Net.IPAddress]::Parse($ip)).GetAddressBytes(); [uint64]$b[0] * 16777216 + [uint64]$b[1] * 65536 + [uint64]$b[2] * 256 + [uint64]$b[3] }
function NumeroParaIp([uint64]$n) { "{0}.{1}.{2}.{3}" -f ([math]::Floor($n / 16777216) % 256), ([math]::Floor($n / 65536) % 256), ([math]::Floor($n / 256) % 256), ($n % 256) }
$rede = Secao "rede" {
    $adaptadores = @(Get-NetAdapter -IncludeHidden:$false | ForEach-Object {
        [ordered]@{
            nome = $_.Name
            descricao = $_.InterfaceDescription
            estado = "$($_.Status)"
            meio = "$($_.PhysicalMediaType)"
            wifi = ("$($_.PhysicalMediaType)" -match '802\.11' -or $_.InterfaceDescription -match 'Wi-?Fi|Wireless|WLAN|802\.11')
            fisica = [bool]$_.HardwareInterface
            velocidade = $_.LinkSpeed
            driver = $_.DriverVersion
        } })
    $subredes = @(Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.IPAddress -notmatch '^(127\.|169\.254\.)' } | ForEach-Object {
        $ip = IpParaNumero $_.IPAddress
        $pre = [int]$_.PrefixLength
        $mascara = if ($pre -eq 0) { [uint64]0 } else { ($todosOsBits -shl (32 - $pre)) -band $todosOsBits }
        $redeN = $ip -band $mascara
        $bc = $redeN -bor ($todosOsBits -bxor $mascara)
        $mesma = $null
        if ($Painel -and $Painel -match '^\d+\.\d+\.\d+\.\d+$') { $mesma = (((IpParaNumero $Painel) -band $mascara) -eq $redeN) }
        [ordered]@{
            interface = $_.InterfaceAlias
            ip = $_.IPAddress
            rede = "$(NumeroParaIp $redeN)/$pre"
            broadcast = NumeroParaIp $bc
            computadores_possiveis = [math]::Max(0, [math]::Pow(2, 32 - $pre) - 2)
            painel_na_mesma_rede = $mesma
            origem = "$($_.PrefixOrigin)"
        } })
    $wininet = [ordered]@{}
    foreach ($u in $usuarios) {
        $is = "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Internet Settings"
        $con = Valor "$is\Connections" "DefaultConnectionSettings"
        $wininet[$u.nome] = [ordered]@{
            ligado = Valor $is "ProxyEnable"
            servidor = Valor $is "ProxyServer"
            excecoes = Valor $is "ProxyOverride"
            pac = Valor $is "AutoConfigURL"
            detectar_automaticamente = if ($con -is [byte[]] -and $con.Length -gt 8) { [bool]($con[8] -band 8) } else { $null }
        }
    }
    $fw = @(Get-NetFirewallProfile | ForEach-Object {
        [ordered]@{ perfil = $_.Name; ligado = "$($_.Enabled)"; entrada = "$($_.DefaultInboundAction)"; saida = "$($_.DefaultOutboundAction)"; regras_locais = "$($_.AllowLocalFirewallRules)"; avisa = "$($_.NotifyOnListen)" } })
    $hosts = @(Get-Content "$env:windir\System32\drivers\etc\hosts" | Where-Object { $_ -match '^\s*[^#\s]' })
    $usbstor = Valor "$HKLM\SYSTEM\CurrentControlSet\Services\USBSTOR" "Start"
    [ordered]@{
        adaptadores = $adaptadores
        sub_redes = $subredes
        dns = @(Get-DnsClientServerAddress -AddressFamily IPv4 | Where-Object { $_.ServerAddresses } | ForEach-Object { "$($_.InterfaceAlias): $($_.ServerAddresses -join ', ')" })
        dhcp = @(Get-NetIPInterface -AddressFamily IPv4 | Where-Object { $_.ConnectionState -eq "Connected" } | ForEach-Object { "$($_.InterfaceAlias): $($_.Dhcp)" })
        perfis_de_rede = @(Get-NetConnectionProfile | ForEach-Object { "$($_.InterfaceAlias): $($_.NetworkCategory) ($($_.IPv4Connectivity))" })
        proxy_winhttp = (Saida "netsh.exe" @("winhttp", "show", "proxy") | Where-Object { $_ -notmatch '^\s*$' }) -join " "
        proxy_por_usuario_politica = Valor "$HKLM\SOFTWARE\Policies\Microsoft\Windows\CurrentVersion\Internet Settings" "ProxySettingsPerUser"
        proxy_wininet = $wininet
        firewall = $fw
        firewall_por_gpo = [bool](Chave "$HKLM\SOFTWARE\Policies\Microsoft\WindowsFirewall")
        regras_do_atalaia = @(Get-NetFirewallRule -Group "Atalaia" | ForEach-Object { "$($_.DisplayName): $($_.Enabled) $($_.Action)" })
        dns_sobre_https_windows = [ordered]@{
            EnableAutoDoh = Valor "$HKLM\SYSTEM\CurrentControlSet\Services\Dnscache\Parameters" "EnableAutoDoh"
            politica = Valor "$HKLM\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient" "DoHPolicy"
        }
        linhas_no_hosts = $hosts.Count
        wifi = [ordered]@{
            placas = @($adaptadores | Where-Object { $_.wifi } | ForEach-Object { "$($_.nome): $($_.estado)" })
            servico = "$(($servicos | Where-Object { $_.Name -eq 'WlanSvc' }).State)"
        }
        bluetooth = [ordered]@{
            dispositivos = @(Get-CimInstance Win32_PnPEntity -Filter "PNPClass='Bluetooth'" | ForEach-Object { "$($_.Name) ($($_.Status))" })
            servico = "$(($servicos | Where-Object { $_.Name -eq 'bthserv' }).State)"
        }
        usb = [ordered]@{
            armazenamento_usb = switch ($usbstor) { 3 { "liberado" } 4 { "desligado (USBSTOR)" } $null { "sem driver" } default { "Start=$usbstor" } }
            somente_leitura = Valor "$HKLM\SYSTEM\CurrentControlSet\Control\StorageDevicePolicies" "WriteProtect"
            politica_maquina = Arvore "$HKLM\SOFTWARE\Policies\Microsoft\Windows\RemovableStorageDevices" 2
            politica_conta_avaliada = if ($alvo) { Arvore "$($alvo.raiz)\Software\Policies\Microsoft\Windows\RemovableStorageDevices" 2 } else { $null }
            restricao_de_instalacao = Arvore "$HKLM\SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions" 1
        }
    }
}

# ---------------------------------------------------------------- acesso remoto e gerência
$ferramentas = [ordered]@{
    "Veyon" = 'veyon'
    "iTALC" = 'italc'
    "NetSupport" = 'NetSupport|\\client32\.exe|PCICTLUI'
    "LanSchool" = 'LanSchool'
    "Faronics Insight" = 'Faronics Insight|Insight Student'
    "Epoptes" = 'epoptes'
    "TeamViewer" = 'TeamViewer'
    "AnyDesk" = 'AnyDesk'
    "RustDesk" = 'RustDesk'
    "VNC" = 'UltraVNC|uvnc_service|TightVNC|tvnserver|RealVNC|vncserver|winvnc|TigerVNC'
    "Chrome Remote Desktop" = 'chromoting|Chrome Remote Desktop'
    "Splashtop" = 'Splashtop'
    "Radmin" = 'Radmin|rserver3'
    "ScreenConnect" = 'ScreenConnect|ConnectWise Control'
    "Ammyy / UltraViewer" = 'Ammyy|UltraViewer'
    "DameWare" = 'DameWare|dwrcs'
    "MeshCentral" = 'MeshAgent|Mesh Agent'
    "Parsec" = 'Parsec'
    "SCCM (ConfigMgr)" = 'CcmExec|Configuration Manager Client|SMS Agent Host'
    "Intune" = 'IntuneManagementExtension|Microsoft Intune'
    "GLPI / FusionInventory / OCS" = 'GLPI|Fusion ?Inventory|OCS ?Inventory'
    "Zabbix" = 'Zabbix'
    "Wazuh / OSSEC" = 'Wazuh|OSSEC'
    "RMM (Ninja, Kaseya, Datto, Atera)" = 'NinjaRMM|Kaseya|Datto RMM|Atera'
}
$acessoRemoto = Secao "acesso_remoto" {
    $achados = [ordered]@{}
    foreach ($n in $ferramentas.Keys) {
        $r = Procurar $ferramentas[$n]
        $r.Remove("drivers")
        if ($r.servicos.Count + $r.programas.Count + $r.processos.Count) { $achados[$n] = $r }
    }
    $ts = "$HKLM\SYSTEM\CurrentControlSet\Control\Terminal Server"
    $tsPol = "$HKLM\SOFTWARE\Policies\Microsoft\Windows NT\Terminal Services"
    $rdpPol = Valor $tsPol "fDenyTSConnections"
    $negado = if ($null -ne $rdpPol) { $rdpPol } else { Valor $ts "fDenyTSConnections" }
    $inscricoes = @(Subchaves "$HKLM\SOFTWARE\Microsoft\Enrollments" | ForEach-Object { Valor "$HKLM\SOFTWARE\Microsoft\Enrollments\$_" "ProviderID" } | Where-Object { $_ } | Select-Object -Unique)
    [ordered]@{
        encontrados = @($achados.Keys)
        detalhes = $achados
        area_de_trabalho_remota = [ordered]@{
            ligada = ("$negado" -eq "0")
            por_politica = $rdpPol
            porta = Valor "$ts\WinStations\RDP-Tcp" "PortNumber"
            exige_nla = Valor "$ts\WinStations\RDP-Tcp" "UserAuthentication"
        }
        assistencia_remota = [ordered]@{
            pedir_ajuda = Valor "$HKLM\SYSTEM\CurrentControlSet\Control\Remote Assistance" "fAllowToGetHelp"
            pedir_ajuda_politica = Valor $tsPol "fAllowToGetHelp"
            oferecer_sem_pedido = Valor $tsPol "fAllowUnsolicited"
        }
        winrm = "$(($servicos | Where-Object { $_.Name -eq 'WinRM' }).State)"
        ssh = "$(($servicos | Where-Object { $_.Name -eq 'sshd' }).State)"
        inscricoes_mdm = $inscricoes
        sccm_pasta = (Test-Path "$env:windir\CCM")
    }
}

# ---------------------------------------------------------------- inicialização e serviços
$inicializacao = Secao "inicializacao" {
    $tarefas = @(Get-ScheduledTask | Where-Object { $_.State -ne "Disabled" -and ($_.Triggers | Where-Object { $_.CimClass.CimClassName -match 'LogonTrigger|BootTrigger' }) })
    $empresa = @{}
    $naoMicrosoft = @($servicos | ForEach-Object {
        $p = "$($_.PathName)"
        $exe = if ($p -match '^\s*"([^"]+)"') { $matches[1] } elseif ($p -match '^\s*(.+?\.exe)') { $matches[1] } else { $p }
        $exe = [Environment]::ExpandEnvironmentVariables($exe)
        if (-not $empresa.ContainsKey($exe)) { $empresa[$exe] = if (Test-Path -LiteralPath $exe) { "$((Get-Item -LiteralPath $exe).VersionInfo.CompanyName)".Trim() } else { "" } }
        if ($empresa[$exe] -notmatch 'Microsoft') { "$($_.Name) - $($_.DisplayName) [$($_.State), $($_.StartMode)] $($empresa[$exe])".Trim() }
    } | Sort-Object)
    [ordered]@{
        tarefas_no_logon_ou_boot = @($tarefas | Where-Object { $_.TaskPath -notmatch '^\\Microsoft\\' } | ForEach-Object { "$($_.TaskPath)$($_.TaskName)" })
        tarefas_da_microsoft_no_logon_ou_boot = @($tarefas | Where-Object { $_.TaskPath -match '^\\Microsoft\\' }).Count
        itens_de_inicializacao = @(Get-CimInstance Win32_StartupCommand | ForEach-Object { "$($_.Name) ($($_.Location), $($_.User))" } | Sort-Object -Unique)
        servicos_nao_microsoft = $naoMicrosoft
    }
}

# ---------------------------------------------------------------- energia e hora
function Tempo([string]$sub, [string]$config) {
    $hex = @(Saida "powercfg.exe" @("/q", "SCHEME_CURRENT", $sub, $config) | ForEach-Object { [regex]::Matches($_, '0x[0-9a-fA-F]{8}') | ForEach-Object { $_.Value } })
    if ($hex.Count -ge 2) { [ordered]@{ tomada_s = [Convert]::ToInt32($hex[-2], 16); bateria_s = [Convert]::ToInt32($hex[-1], 16) } }
}
$energiaHora = Secao "energia_e_hora" {
    $pw = "$HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Power"
    $w32 = "$HKLM\SYSTEM\CurrentControlSet\Services\W32Time\Parameters"
    $tz = Get-TimeZone
    [ordered]@{
        plano = (Saida "powercfg.exe" @("/getactivescheme")) -join " "
        desligar_tela = Tempo "SUB_VIDEO" "VIDEOIDLE"
        suspender = Tempo "SUB_SLEEP" "STANDBYIDLE"
        hibernar = Tempo "SUB_SLEEP" "HIBERNATEIDLE"
        inicializacao_rapida = Valor $pw "HiberbootEnabled"
        hibernacao_ligada = Valor $pw "HibernateEnabled"
        bloqueio_por_inatividade_s = Valor "$HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System" "InactivityTimeoutSecs"
        fonte_de_hora = (Saida "w32tm.exe" @("/query", "/source")) -join " "
        estado_da_hora = if ($admin) { @(Saida "w32tm.exe" @("/query", "/status")) } else { "só como administrador" }
        tipo_de_sincronismo = Valor $w32 "Type"
        servidor_ntp = Valor $w32 "NtpServer"
        politica_ntp = Valores "$HKLM\SOFTWARE\Policies\Microsoft\W32Time\Parameters"
        servico_de_hora = "$(($servicos | Where-Object { $_.Name -eq 'W32Time' }).State)"
        fuso = $tz.Id
        fuso_utc = "$($tz.BaseUtcOffset)"
        hora_local = (Get-Date).ToString("s")
        hora_utc = (Get-Date).ToUniversalTime().ToString("s")
    }
}

# ---------------------------------------------------------------- virtualização
$virtualizacao = Secao "virtualizacao" {
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $wsl = [ordered]@{}
    foreach ($u in $usuarios) {
        $lx = "$($u.raiz)\Software\Microsoft\Windows\CurrentVersion\Lxss"
        $d = @(Subchaves $lx | ForEach-Object { Valor "$lx\$_" "DistributionName" } | Where-Object { $_ })
        if ($d.Count) { $wsl[$u.nome] = $d }
    }
    [ordered]@{
        virtualizacao_no_firmware = $cpu.VirtualizationFirmwareEnabled
        slat = $cpu.SecondLevelAddressTranslationExtensions
        hipervisor_rodando = $cs.HypervisorPresent
        hyper_v = [bool]($recursos["Microsoft-Hyper-V-All"] -or $recursos["Microsoft-Hyper-V"])
        plataforma_de_vm = [bool]$recursos["VirtualMachinePlatform"]
        plataforma_do_hipervisor = [bool]$recursos["HypervisorPlatform"]
        wsl = [bool]$recursos["Microsoft-Windows-Subsystem-Linux"]
        sandbox = [bool]$recursos["Containers-DisposableClientVM"]
        conteineres = [bool]$recursos["Containers"]
        distribuicoes_wsl = $wsl
        programas_de_vm = @($instalados | Where-Object { $_.nome -match 'VirtualBox|VMware|QEMU|Docker|Podman|Multipass|Vagrant|Hyper-V|Windows Subsystem for Linux|Parallels' } | ForEach-Object { "$($_.nome) $($_.versao)".Trim() })
    }
}

# ---------------------------------------------------------------- desenvolvimento e IA
$padraoIa = 'copilot|codeium|tabnine|continue\.continue|sourcegraph|cody|supermaven|gemini|claude|anthropic|openai|chatgpt|gpt|blackbox|amazon-?q|codewhisperer|cline|roo-?cline|kilocode|windsurf|bito|qodo|codium|tabby|ollama|deepseek|cursor|\bai\b|-ai\b|\.ai\b|intellicode'
$desenvolvimento = Secao "desenvolvimento" {
    $comandos = [ordered]@{}
    foreach ($c in @("python", "python3", "py", "pip", "node", "npm", "java", "javac", "git", "code", "cursor", "windsurf", "gcc", "g++", "clang", "dotnet", "go", "rustc", "php", "ruby", "ollama", "docker", "wsl", "conda", "jupyter")) {
        $g = Get-Command $c -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($g) {
            $v = Versao $g.Source
            $comandos[$c] = if ($g.Source -match '\\WindowsApps\\') { "atalho da Microsoft Store ($($g.Source))" } else { "$v $($g.Source)".Trim() }
        }
    }
    $padroes = 'Visual Studio|VS ?Code|IntelliJ|PyCharm|WebStorm|CLion|Rider|GoLand|PhpStorm|DataGrip|Fleet|Eclipse|NetBeans|Code::Blocks|Dev-C\+\+|Embarcadero|Python|Anaconda|Miniconda|Thonny|Spyder|Jupyter|RStudio|Java|JDK|JRE|Node\.?js|Git\b|GitHub Desktop|MySQL|PostgreSQL|MongoDB|XAMPP|WampServer|Android Studio|Flutter|Arduino|Packet Tracer|GNS3|Wireshark|Sublime|Notepad\+\+|Atom|Cursor|Windsurf|Zed|Trae|Ollama|LM Studio|GPT4All|Jan\b|Claude|ChatGPT|Copilot|Gemini|Perplexity'
    $editores = [ordered]@{}
    foreach ($p in $perfisDeUsuario) {
        $e = [ordered]@{}
        foreach ($ed in @(@("vscode", ".vscode\extensions"), @("cursor", ".cursor\extensions"), @("windsurf", ".windsurf\extensions"), @("trae", ".trae\extensions"))) {
            $dir = Join-Path $p.FullName $ed[1]
            if (Test-Path -LiteralPath $dir) {
                $nomes = @(Get-ChildItem -LiteralPath $dir -Directory | ForEach-Object { $_.Name -replace '-\d+(\.\d+)+.*$', '' } | Sort-Object -Unique)
                $e[$ed[0]] = [ordered]@{ extensoes = $nomes.Count; de_ia = @($nomes | Where-Object { $_ -match $padraoIa }) }
            }
        }
        $jb = Join-Path $p.FullName "AppData\Roaming\JetBrains"
        if (Test-Path -LiteralPath $jb) {
            $plug = @(Get-ChildItem -LiteralPath $jb -Directory | ForEach-Object { Get-ChildItem -LiteralPath (Join-Path $_.FullName "plugins") -Directory } | ForEach-Object { $_.Name } | Sort-Object -Unique)
            $e.jetbrains = [ordered]@{ plugins = $plug.Count; de_ia = @($plug | Where-Object { $_ -match $padraoIa }) }
        }
        $progs = Join-Path $p.FullName "AppData\Local\Programs"
        if (Test-Path -LiteralPath $progs) {
            $pp = @(Get-ChildItem -LiteralPath $progs -Directory | ForEach-Object { $_.Name } | Where-Object { $_ -match $padroes -or $_ -match $padraoIa })
            if ($pp.Count) { $e.programas_na_conta = $pp }
        }
        if ($e.Count) { $editores[$p.Name] = $e }
    }
    $appx = @(Get-AppxPackage | Where-Object { $_.Name -match 'Copilot|ChatGPT|OpenAI|Claude|Anthropic|Gemini|Perplexity|Python|WindowsTerminal|Ubuntu|Debian|Kali' } | ForEach-Object { "$($_.Name) $($_.Version)" })
    [ordered]@{
        comandos = $comandos
        instalados = @($instalados | Where-Object { $_.nome -match $padroes } | ForEach-Object { "$($_.nome) $($_.versao)".Trim() })
        ia_instalados = @($instalados | Where-Object { $_.nome -match 'Ollama|LM Studio|GPT4All|\bJan\b|Claude|ChatGPT|Copilot|Gemini|Perplexity|Cursor|Windsurf|Codeium|Tabnine' } | ForEach-Object { "$($_.nome) $($_.versao)".Trim() })
        apps_da_loja_conta_atual = $appx
        editores_por_perfil = if ($admin -or $perfisDeUsuario.Count -le 1) { $editores } else { "só como administrador (pastas de outras contas)" }
    }
}

# ---------------------------------------------------------------- Atalaia em execução (memória e CPU)
$atalaia = Secao "atalaia" {
    [ordered]@{
        servicos = @($servicos | Where-Object { $_.Name -like "atalaia*" } | ForEach-Object { "$($_.Name): $($_.State), $($_.StartMode), $($_.StartName)" })
        processos = @(Get-Process | Where-Object { $_.ProcessName -like "atalaia*" } | ForEach-Object {
            [ordered]@{ nome = $_.ProcessName; id = $_.Id; sessao = $_.SessionId; memoria_mb = [math]::Round($_.WorkingSet64 / 1MB, 1); privada_mb = [math]::Round($_.PrivateMemorySize64 / 1MB, 1); cpu_s = if ($_.CPU) { [math]::Round($_.CPU, 1) } else { $null } } })
    }
}

# ---------------------------------------------------------------- colhe o que rodou em paralelo
[void](Secao "video" {
    $null = Colher "video"
    if (Test-Path $sondaArquivo) {
        $v = Get-Content $sondaArquivo -Raw -Encoding UTF8 | ConvertFrom-Json
        Remove-Item $sondaArquivo -Force
        if ($v.erro) { $hardware.opengl = "erro: $($v.erro)" }
        elseif ("$($v.opengl)" -match '^erro') { $hardware.opengl = $v.opengl }
        elseif ($v.opengl) {
            $g = "$($v.opengl)" -split '\|'
            $hardware.opengl = [ordered]@{ fabricante = $g[0]; renderizador = $g[1]; versao = $g[2]; so_software = ($g[1] -match 'GDI Generic') }
        }
        $hardware.direct3d11 = [ordered]@{ hardware = $v.d3d11_hardware; warp = $v.d3d11_warp }
        $hardware.monitores = @($v.monitores)
        $hardware.sessao_do_teste_de_video = $v.sessao
        if ($v.sessao -eq 0) { $hardware.observacao_video = "teste de vídeo na sessão 0 (SSH ou serviço): OpenGL e monitores não são os da tela; rode na sessão do aluno" }
    } else { $hardware.opengl = "teste de vídeo não terminou" }
    $nomes = @(Get-CimInstance -Namespace root\wmi -ClassName WmiMonitorID | ForEach-Object {
        (-join ($_.ManufacturerName | Where-Object { $_ } | ForEach-Object { [char]$_ })) + " " + (-join ($_.UserFriendlyName | Where-Object { $_ } | ForEach-Object { [char]$_ })) })
    $hardware.modelos_de_monitor = $nomes
})
$gpresult = Secao "gpresult" {
    $r = [ordered]@{}
    foreach ($n in @("gpresult_computador", "gpresult_usuario", "gpresult_aluno")) {
        if (-not $fundo[$n]) { continue }
        $texto = Colher $n $oem
        if ($texto) {
            $arq = "$Base-$($n -replace '_', '-').txt"
            [IO.File]::WriteAllText($arq, $texto, (New-Object Text.UTF8Encoding $true))
            $r[$n] = Split-Path -Leaf $arq
        }
    }
    if (-not $admin) { $r.observacao = "o da máquina pede administrador" }
    $r
}
if ($politicas) { $politicas.gpresult = $gpresult }

# ---------------------------------------------------------------- destaques (planilha e .txt)
$destaques = Secao "destaques" {
    $mt = if ($multitarefa -and $alvo) { $multitarefa.por_conta[$alvo.nome] } else { $null }
    $gl = $hardware.opengl
    $glTexto = if ($gl -is [Collections.IDictionary]) {
        if ($gl.so_software) { "só software (GDI Generic $($gl.versao))" } else { "$($gl.renderizador), $($gl.versao)" }
    } else { "$gl" }
    if ($hardware.sessao_do_teste_de_video -eq 0) { $glTexto = "$glTexto (sessão 0, sem área de trabalho)" }
    $icd = @($hardware.drivers_de_video | Where-Object { $_.opengl_icd } | ForEach-Object { $_.opengl_icd })
    function Modo($v, [string]$nav) {
        if ($null -eq $v) { "liberado" }
        elseif ($nav -eq "firefox") { if ("$v" -eq "1") { "desligado" } else { "liberado" } }
        else { switch ("$v") { "0" { "liberado" } "1" { "desligado" } "2" { "obrigatório" } default { "$v" } } }
    }
    $privado = @(foreach ($nav in @("edge", "chrome", "firefox", "brave")) {
        $tem = @($navegadores.instalados | Where-Object { $_.navegador -eq $nav }).Count -gt 0 -or $navegadores.politicas[$nav]
        if (-not $tem) { continue }
        $p = $navegadores.politicas[$nav]
        $v = $null
        if ($p) {
            $campo = if ($nav -eq "firefox") { "navegacao_privada_desligada" } else { "modo_anonimo" }
            $v = if ($p.conta_avaliada -and $null -ne $p.conta_avaliada[$campo]) { $p.conta_avaliada[$campo] } elseif ($p.maquina) { $p.maquina[$campo] } else { $null }
        }
        "${nav}: $(Modo $v $nav)"
    })
    function Minutos($s) { if ($null -eq $s) { "?" } elseif ($s -eq 0) { "nunca" } else { "em $([int]($s / 60)) min" } }
    $nc = $contas.nomes_completos
    $ap = $politicas.applocker
    [ordered]@{
        conta_avaliada = if ($alvo) { $alvo.nome } else { $null }
        gpu = (@($hardware.video | ForEach-Object { "$($_.placa) (driver $($_.driver))" }) -join " / ")
        opengl = $glTexto
        opengl_icd = if ($icd.Count) { $icd -join " / " } else { "nenhum" }
        direct3d11 = if ($hardware.direct3d11) { "$($hardware.direct3d11.hardware)" } else { $null }
        monitores = (@($hardware.monitores) -join " / ")
        visao_de_tarefas = if ($mt) { "botão $($mt.botao_visao_de_tarefas); Win+Tab $(if ($mt.win_tab_provavel) { 'liberado' } else { 'bloqueado' }); Win+Ctrl+D $(if ($mt.win_ctrl_d_provavel) { 'liberado' } else { 'bloqueado' })" } else { $null }
        areas_de_trabalho = if ($mt) { $mt.areas_de_trabalho_virtuais } else { $null }
        teclas_windows = if ($mt -and "$($mt.NoWinKeys)" -eq "1") { "desligadas (NoWinKeys)" } else { "liberadas" }
        gerenciador_de_tarefas = if ("$($politicas.gerenciador_de_tarefas_desligado)" -match '^1') { "desligado ($($politicas.gerenciador_de_tarefas_desligado))" } else { "liberado" }
        cmd = if ($politicas.cmd_desligado) { "DisableCMD=$($politicas.cmd_desligado)" } else { "liberado" }
        congelamento = if ($congelamento.encontrados.Count) { ($congelamento.encontrados -join " / ") + $(if ($congelamento.deep_freeze_estado) { " ($($congelamento.deep_freeze_estado))" }) } else { "nenhum" }
        navegadores = (@($navegadores.instalados | ForEach-Object { "$($_.navegador) $($_.versao)" } | Select-Object -Unique) -join " / ")
        modo_anonimo = $privado -join " / "
        navegador_padrao = if ($alvo) { $navegadores.padrao_por_conta[$alvo.nome] } else { $null }
        nomes_completos = if ($nc) { "$($nc.parecem_nome_de_pessoa) de $($nc.encontrados)$(if ($nc.amostra_mascarada.Count) { ' (ex.: ' + ($nc.amostra_mascarada -join ', ') + ')' })" } else { $null }
        alunos_admin = if ($contas.todos_sao_admin) { "TODOS (" + ($contas.grupos_amplos_no_admin -join ", ") + ")" } elseif ($contas.parecem_alunos_admin.Count) { $contas.parecem_alunos_admin -join " / " } else { "nenhum" }
        administradores = ($contas.administradores -join " / ")
        applocker = if ($ap -is [array] -and $ap.Count) { $ap -join " / " } elseif ($ap) { "$ap" } else { "não configurado" }
        wdac = if ($politicas.wdac) { "kernel $($politicas.wdac.codigo_do_kernel), usuário $($politicas.wdac.codigo_de_usuario)" } else { $null }
        restricao_de_software = if ($politicas.restricao_de_software) { "nível padrão $($politicas.restricao_de_software.nivel_padrao)" } else { "não configurada" }
        uac = $politicas.uac.nivel
        modo_powershell = $politicas.powershell.modo_de_linguagem
        acesso_remoto = if ($acessoRemoto.encontrados.Count) { $acessoRemoto.encontrados -join " / " } else { "nenhum" }
        rdp = $acessoRemoto.area_de_trabalho_remota.ligada
        shell = if ($shell.shell_trocado -or $shell.acesso_atribuido -or $shell.shell_launcher) { "trocado/quiosque: $($shell.shell_da_maquina)" } else { "explorer" }
        virtualizacao = if ($virtualizacao) { "Hyper-V $($virtualizacao.hyper_v), WSL $($virtualizacao.wsl), Sandbox $($virtualizacao.sandbox), VT $($virtualizacao.virtualizacao_no_firmware)" } else { $null }
        ia = (@($desenvolvimento.ia_instalados) + @($desenvolvimento.editores_por_perfil.Values | ForEach-Object { $_.Values } | ForEach-Object { $_.de_ia } | Where-Object { $_ }) | Select-Object -Unique) -join " / "
        usb = $rede.usb.armazenamento_usb
        wifi = (@($rede.wifi.placas) -join " / ")
        energia = if ($energiaHora.suspender) { "suspende $(Minutos $energiaHora.suspender.tomada_s), tela $(Minutos $energiaHora.desligar_tela.tomada_s), inicialização rápida $($energiaHora.inicializacao_rapida)" } else { $null }
        hora = "$($energiaHora.fonte_de_hora) ($($energiaHora.fuso)); serviço $($energiaHora.servico_de_hora)"
        login_automatico = if ($contas.login_automatico.ligado) { "sim, conta $($contas.login_automatico.conta)$(if ($contas.login_automatico.senha_gravada_no_registro) { ', senha gravada no registro' })" } else { "não" }
    }
}

$retrato = [ordered]@{
    versao = "retratar-windows.ps1 v1"
    como_administrador = $admin
    destaques = $destaques
    sistema = $sistema
    hardware = $hardware
    contas = $contas
    politicas = $politicas
    multitarefa = $multitarefa
    shell = $shell
    congelamento = $congelamento
    navegadores = $navegadores
    rede = $rede
    acesso_remoto = $acessoRemoto
    inicializacao = $inicializacao
    energia_e_hora = $energiaHora
    virtualizacao = $virtualizacao
    desenvolvimento = $desenvolvimento
    atalaia = $atalaia
    erros = @($erros)
    tempos_s = $tempos
    duracao_s = [math]::Round(((Get-Date) - $inicio).TotalSeconds, 1)
}

$d = $destaques
$linhas = @(
    "--- Windows (conta avaliada: $($d.conta_avaliada))",
    "Vídeo: $($d.gpu) | OpenGL: $($d.opengl) | ICD: $($d.opengl_icd) | Direct3D 11: $($d.direct3d11)",
    "Monitores: $($d.monitores)",
    "Visão de Tarefas: $($d.visao_de_tarefas); áreas de trabalho: $($d.areas_de_trabalho); teclas Windows: $($d.teclas_windows)",
    "Gerenciador de Tarefas: $($d.gerenciador_de_tarefas) | CMD: $($d.cmd) | PowerShell: $($d.modo_powershell) | UAC: $($d.uac)",
    "AppLocker: $($d.applocker) | WDAC: $($d.wdac) | SRP: $($d.restricao_de_software)",
    "Congelamento: $($d.congelamento) | Shell: $($d.shell)",
    "Navegadores: $($d.navegadores) | padrão: $($d.navegador_padrao) | modo anônimo: $($d.modo_anonimo)",
    "Contas: administradores $($d.administradores) | alunos admin: $($d.alunos_admin) | nomes completos: $($d.nomes_completos) | login automático: $($d.login_automatico)",
    "Acesso remoto: $($d.acesso_remoto) | RDP ligado: $($d.rdp)",
    "Virtualização: $($d.virtualizacao) | IA: $($d.ia)",
    "USB: $($d.usb) | Wi-Fi: $($d.wifi) | Energia: $($d.energia) | Hora: $($d.hora)",
    "Retrato em $($retrato.duracao_s) s$(if ($erros.Count) { ', ' + $erros.Count + ' seções com erro' })"
)

if ($avulso) {
    [IO.File]::WriteAllText("$Base-windows.json", ($retrato | ConvertTo-Json -Depth 12), (New-Object Text.UTF8Encoding $false))
    $linhas | ForEach-Object { Write-Host $_ }
    Write-Host ""
    Write-Host "Gravado em $Base-windows.json"
} else {
    $retrato.resumo = $linhas
    $retrato
}
