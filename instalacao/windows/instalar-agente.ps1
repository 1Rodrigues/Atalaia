<#
Instala o agente do Atalaia neste computador (Windows 10/11). Rode num PowerShell de administrador:

    .\instalar-agente.ps1 -Codigo "ATL1-..." [-Painel 10.0.0.5]

O que é criado (e nada além disso - o desinstalador remove tudo):
    C:\Program Files\Atalaia\atalaia-agente.exe      o programa
    C:\ProgramData\Atalaia\agente\                   dados (só SYSTEM e Administradores leem)
    Tarefas agendadas "Atalaia Nucleo", "Atalaia Vigia" (conta SYSTEM, ao ligar o computador)
    Tarefa agendada   "Atalaia Auxiliar" (na sessão do usuário, ao entrar)
Nenhuma chave de registro, driver ou regra de firewall é criada nas máquinas dos estudantes.
#>
param(
    [Parameter(Mandatory = $true)][string]$Codigo,
    [string]$Painel = ""
)
$ErrorActionPreference = "Stop"

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
         ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw "Abra o PowerShell como administrador." }

$origem  = Join-Path $PSScriptRoot "atalaia-agente.exe"
$destino = Join-Path $env:ProgramFiles "Atalaia"
$exe     = Join-Path $destino "atalaia-agente.exe"
$dados   = Join-Path $env:ProgramData "Atalaia\agente"
if (-not (Test-Path $origem)) { throw "atalaia-agente.exe não está nesta pasta." }

# Reinstalação: para as tarefas antigas antes de trocar o programa.
foreach ($nome in "Atalaia Vigia", "Atalaia Nucleo", "Atalaia Auxiliar") {
    Stop-ScheduledTask -TaskName $nome -ErrorAction SilentlyContinue
}
Get-Process atalaia-agente -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 1

New-Item -ItemType Directory -Force -Path $destino, $dados | Out-Null
Copy-Item $origem $exe -Force
Remove-Item (Join-Path $dados "manutencao") -ErrorAction SilentlyContinue

# Pasta de dados: herança desligada, acesso só para SYSTEM e Administradores.
# (S-1-5-18 = SYSTEM, S-1-5-32-544 = Administradores; os SIDs valem em qualquer idioma.)
icacls $dados /inheritance:r /grant "*S-1-5-18:(OI)(CI)F" "*S-1-5-32-544:(OI)(CI)F" | Out-Null

$argumentos = @("configurar", "--servico", "--codigo", $Codigo)
if ($Painel) { $argumentos += @("--painel", $Painel) }
& $exe @argumentos
if ($LASTEXITCODE -ne 0) { throw "Falha ao configurar o agente (código de pareamento inválido?)." }

$ajustes = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
    -StartWhenAvailable -ExecutionTimeLimit ([TimeSpan]::Zero) `
    -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1)
$sistema = New-ScheduledTaskPrincipal -UserId "S-1-5-18" -RunLevel Highest
foreach ($papel in @(@("Atalaia Nucleo", "nucleo"), @("Atalaia Vigia", "vigia"))) {
    Register-ScheduledTask -TaskName $papel[0] -Force `
        -Description "Atalaia - monitoramento de avaliações (IFRN/NADIC)" `
        -Action (New-ScheduledTaskAction -Execute $exe -Argument $papel[1]) `
        -Trigger (New-ScheduledTaskTrigger -AtStartup) -Principal $sistema -Settings $ajustes | Out-Null
    Start-ScheduledTask -TaskName $papel[0]
}

# Auxiliar: roda na sessão de quem entrar (grupo Usuários = S-1-5-32-545), sem privilégios.
Register-ScheduledTask -TaskName "Atalaia Auxiliar" -Force `
    -Description "Atalaia - aviso na tela durante avaliações" `
    -Action (New-ScheduledTaskAction -Execute $exe -Argument "auxiliar") `
    -Trigger (New-ScheduledTaskTrigger -AtLogOn) `
    -Principal (New-ScheduledTaskPrincipal -GroupId "S-1-5-32-545" -RunLevel Limited) `
    -Settings $ajustes | Out-Null
Start-ScheduledTask -TaskName "Atalaia Auxiliar" -ErrorAction SilentlyContinue

Start-Sleep -Seconds 3
& $exe estado
Write-Host "Agente instalado. Ele aparece no painel do professor em alguns segundos."
