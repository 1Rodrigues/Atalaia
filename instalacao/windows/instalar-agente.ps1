<#
Instala o agente do Atalaia neste computador do laboratório (Windows 10/11). Rode num PowerShell
de administrador, na pasta do pacote (atalaia-agente.exe e atalaia-aluno.exe lado a lado):

    powershell -ExecutionPolicy Bypass -File .\instalar-agente.ps1 -Pc 12
    powershell -ExecutionPolicy Bypass -File .\instalar-agente.ps1 -Pc 12 -Laboratorio LAB03 -Painel 10.0.0.5

O código de pareamento vem de -Codigo "ATL1-..." ou do atalaia-pareamento.txt nesta pasta (ou em
-Arquivo). -Painel é o IP do computador do professor: sem ele, o agente procura o painel na rede
(não funciona em redes que bloqueiam broadcast).

O que é criado (o desinstalar-agente.ps1 remove tudo):
    C:\Program Files\Atalaia\         atalaia-agente.exe, atalaia-aluno.exe, bloqueado.html
    C:\ProgramData\Atalaia\agente\    dados (só SYSTEM e Administradores leem)
    Serviços "AtalaiaNucleo" e "AtalaiaVigia" (conta SYSTEM, início automático)
Nenhuma regra de firewall, driver, DNS ou proxy é alterado nas máquinas dos estudantes.
#>
param(
    [Parameter(Mandatory = $true)][int]$Pc,
    [string]$Laboratorio = "",
    [string]$Codigo = "",
    [string]$Arquivo = "",
    [string]$Painel = ""
)
$ErrorActionPreference = "Stop"
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
         ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw "Abra o PowerShell como administrador." }

$agente = Join-Path $PSScriptRoot "atalaia-agente.exe"
if (-not (Test-Path $agente)) { throw "atalaia-agente.exe não está nesta pasta." }
if (-not (Test-Path (Join-Path $PSScriptRoot "atalaia-aluno.exe"))) {
    Write-Warning "atalaia-aluno.exe não está nesta pasta: o aviso ao aluno será a caixa simples do agente."
}
Get-ChildItem $PSScriptRoot -Filter *.exe | Unblock-File -ErrorAction SilentlyContinue

if (-not $Codigo) {
    if (-not $Arquivo) { $Arquivo = Join-Path $PSScriptRoot "atalaia-pareamento.txt" }
    if (-not (Test-Path $Arquivo)) { throw "Informe -Codigo ATL1-... ou deixe o atalaia-pareamento.txt nesta pasta." }
    $Codigo = (Get-Content $Arquivo -Encoding UTF8 | Where-Object { $_ -match '^\s*ATL1-' } | Select-Object -First 1).Trim()
    if (-not $Codigo) { throw "Não achei o código ATL1-... em $Arquivo." }
    if (-not $Laboratorio) {
        # Só um prefixo de verdade (LAB03); o marcador "<LAB01 ou LAB02...>" não vale.
        $linha = Get-Content $Arquivo -Encoding UTF8 | Where-Object { $_ -match '--laboratorio\s+([A-Za-z0-9_-]+)(\s|$)' } | Select-Object -First 1
        if ($linha -match '--laboratorio\s+([A-Za-z0-9_-]+)(\s|$)') { $Laboratorio = $Matches[1] }
    }
}
if (-not $Laboratorio) { throw "Informe -Laboratorio (por exemplo LAB03)." }

$argumentos = @("instalar", "--codigo", $Codigo, "--laboratorio", $Laboratorio, "--pc", "$Pc")
if ($Painel) { $argumentos += @("--painel", $Painel) }
& $agente @argumentos
if ($LASTEXITCODE -ne 0) { throw "A instalação do agente falhou (veja a mensagem acima)." }

Start-Sleep -Seconds 4
$estadoExe = Join-Path $env:ProgramFiles "Atalaia\atalaia-agente.exe"
& $estadoExe estado
Write-Host ""
Write-Host "Agente instalado como $Laboratorio, PC $Pc. Com o painel aberto, a máquina aparece em alguns segundos."
