<#
Remove o agente do Atalaia por completo: serviços, programa, app do aluno e dados. Rode num
PowerShell de administrador:

    powershell -ExecutionPolicy Bypass -File .\desinstalar-agente.ps1
#>
$ErrorActionPreference = "Stop"
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
         ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw "Abra o PowerShell como administrador." }

$instalado = Join-Path $env:ProgramFiles "Atalaia\atalaia-agente.exe"
$aqui = Join-Path $PSScriptRoot "atalaia-agente.exe"
if (Test-Path $aqui) { & $aqui desinstalar }
elseif (Test-Path $instalado) { & $instalado desinstalar }
else { Write-Host "O agente não está instalado neste computador." }
