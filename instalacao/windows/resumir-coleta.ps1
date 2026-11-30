<#
Junta as coletas de todos os computadores (coleta\*.json, gravadas pelo coletar-dados.ps1) numa
planilha: coleta\resumo.csv, uma linha por computador, pronta para abrir no Excel ou no Calc.

    powershell -ExecutionPolicy Bypass -File .\resumir-coleta.ps1
#>
$pasta = Join-Path $PSScriptRoot "coleta"
$arquivos = Get-ChildItem $pasta -Filter *.json -ErrorAction SilentlyContinue
if (-not $arquivos) { throw "Nenhuma coleta em $pasta." }

$linhas = foreach ($a in $arquivos) {
    $c = Get-Content $a.FullName -Raw -Encoding UTF8 | ConvertFrom-Json
    $placa = $c.rede.placas | Where-Object { $_.gateway } | Select-Object -First 1
    if (-not $placa) { $placa = $c.rede.placas | Select-Object -First 1 }
    # Destaques do retrato do Windows (coletas v2); vazios nas coletas antigas.
    $w = $c.windows.destaques
    [pscustomobject]@{
        computador          = $c.sistema.computador
        coletado_em         = $c.coletado_em
        windows             = "$($c.sistema.windows) $($c.sistema.versao)"
        build               = $c.sistema.build
        idioma              = $c.sistema.idioma
        dominio             = $c.sistema.dominio
        processador         = $c.sistema.processador
        threads             = $c.sistema.threads
        memoria_gb          = $c.sistema.memoria_gb
        disco_livre_gb      = ($c.sistema.discos | ForEach-Object { $_.livre_gb }) -join " / "
        video               = ($c.sistema.video | ForEach-Object { $_.placa }) -join " / "
        telas               = $c.sistema.telas -join " / "
        ip                  = "$($placa.ipv4)/$($placa.prefixo)"
        gateway             = $placa.gateway
        dhcp                = $placa.dhcp
        perfil_rede         = $placa.perfil
        mac                 = $placa.mac
        proxy               = (@($c.rede.proxy_usuario, $c.rede.proxy_automatico) | Where-Object { $_ }) -join " "
        internet            = $c.rede.alcance.internet_https.alcancavel
        suap                = $c.rede.alcance.suap.alcancavel
        painel_8443         = $c.rede.alcance.painel.alcancavel
        usuario             = $c.contas.usuario_logado
        usuario_admin       = $c.contas.usuario_logado_e_admin
        usuario_e_matricula = $c.contas.usuario_parece_matricula
        login_automatico    = $c.contas.login_automatico
        antivirus           = $c.seguranca.antivirus -join " / "
        congelamento        = $c.seguranca.congelamento
        applocker           = $c.seguranca.applocker
        chrome              = $c.programas.navegadores.chrome
        edge                = $c.programas.navegadores.edge
        firefox             = $c.programas.navegadores.firefox
        desenvolvimento     = $c.programas.desenvolvimento -join " / "
        agente_instalado    = $c.atalaia.agente_instalado
        conta_avaliada      = $w.conta_avaliada
        gpu                 = $w.gpu
        opengl              = $w.opengl
        opengl_icd          = $w.opengl_icd
        direct3d11          = $w.direct3d11
        monitores           = $w.monitores
        visao_de_tarefas    = $w.visao_de_tarefas
        areas_de_trabalho   = $w.areas_de_trabalho
        teclas_windows      = $w.teclas_windows
        gerenciador_tarefas = $w.gerenciador_de_tarefas
        cmd                 = $w.cmd
        powershell_modo     = $w.modo_powershell
        uac                 = $w.uac
        applocker_regras    = $w.applocker
        wdac                = $w.wdac
        srp                 = $w.restricao_de_software
        congelamento_quais  = $w.congelamento
        shell               = $w.shell
        navegadores         = $w.navegadores
        navegador_padrao    = $w.navegador_padrao
        modo_anonimo        = $w.modo_anonimo
        administradores     = $w.administradores
        alunos_admin        = $w.alunos_admin
        nomes_completos     = $w.nomes_completos
        acesso_remoto       = $w.acesso_remoto
        rdp                 = $w.rdp
        virtualizacao       = $w.virtualizacao
        ferramentas_ia      = $w.ia
        usb                 = $w.usb
        wifi                = $w.wifi
        energia             = $w.energia
        hora                = $w.hora
        erros               = ($c.erros + $c.windows.erros | Where-Object { $_ }) -join " | "
    }
}
$saida = Join-Path $pasta "resumo.csv"
# Ponto e vírgula: o Excel em português abre direto nas colunas certas.
$linhas | Sort-Object computador | Export-Csv $saida -NoTypeInformation -Delimiter ";" -Encoding UTF8
Write-Host "$(@($linhas).Count) computadores em $saida"
