# Compila o Panthera OS e inicia no QEMU, sem rede.
# -Foto CAMINHO.png: roda sem janela, salva a tela e termina com erro se o boot falhar.
# -Cpu MODELO: por exemplo "max,rdrand=off", para ver o boot sem gerador aleatório.
# -Cena miragem: a foto espera a demonstração, que aparece depois do relatório.
# -Falha codigo|dados|nulo|pilha: quebra o kernel de propósito, para testar as proteções dele.
param([string]$Foto, [string]$Cpu = 'max', [ValidateSet('', 'codigo', 'dados', 'nulo', 'pilha')][string]$Falha = '',
    [ValidateSet('boot', 'miragem')][string]$Cena = 'boot')
$ErrorActionPreference = 'Stop'
$qemu = 'C:\Program Files\qemu'
$alvo = 'x86_64-unknown-uefi'
$saida = Join-Path $PSScriptRoot 'target\imagem'

Push-Location $PSScriptRoot
try {
    # Os programas vêm antes: o kernel os carrega embutidos.
    cargo build -p programas --target $alvo --release
    if ($LASTEXITCODE) { throw 'A compilação dos programas falhou.' }
    if ($Falha) { $env:PANTHERA_FALHA = $Falha }
    cargo build -p kernel --target $alvo --release
    if ($LASTEXITCODE) { throw 'A compilação do kernel falhou.' }
} finally {
    Remove-Item Env:PANTHERA_FALHA -ErrorAction SilentlyContinue
    Pop-Location
}

New-Item -ItemType Directory -Force "$saida\esp\EFI\BOOT" | Out-Null
Copy-Item "$PSScriptRoot\target\$alvo\release\panthera.efi" "$saida\esp\EFI\BOOT\BOOTX64.EFI" -Force

$argumentos = @(
    '-machine', 'q35', '-cpu', $Cpu, '-m', '256M', '-nic', 'none', '-no-reboot',
    '-drive', "`"if=pflash,format=raw,readonly=on,file=$qemu\share\edk2-x86_64-code.fd`"",
    '-drive', "`"format=raw,file=fat:rw:$saida\esp`""
)
if (-not $Foto) {
    & "$qemu\qemu-system-x86_64.exe" ($argumentos -replace '"', '') -serial stdio
    return
}

$diario = "$saida\serial.log"

# O QEMU mantém o arquivo aberto, então a leitura precisa permitir a escrita dele.
function Read-Diario {
    if (-not (Test-Path $diario)) { return '' }
    $arquivo = [IO.File]::Open($diario, 'Open', 'Read', 'ReadWrite')
    try { [IO.StreamReader]::new($arquivo).ReadToEnd() } finally { $arquivo.Close() }
}

Remove-Item $diario -ErrorAction SilentlyContinue
$argumentos += '-display', 'none', '-serial', "`"file:$diario`"", '-monitor', 'stdio'
$inicio = [Diagnostics.ProcessStartInfo]::new("$qemu\qemu-system-x86_64.exe", $argumentos -join ' ')
$inicio.UseShellExecute = $false
$inicio.CreateNoWindow = $true
$inicio.RedirectStandardInput = $true
$inicio.RedirectStandardOutput = $true
$maquina = [Diagnostics.Process]::Start($inicio)
# O monitor ecoa cada tecla; sem ninguém lendo, o buffer enche e o QEMU trava.
$eco = $maquina.StandardOutput.ReadToEndAsync()
try {
    $esperado = if ($Cena -eq 'miragem') { 'MIRAGEM: |FALHOU|ERRO|PÂNICO' } else { 'BOOT: |ERRO|PÂNICO' }
    $limite = (Get-Date).AddSeconds(50)
    do {
        Start-Sleep -Milliseconds 300
        $texto = Read-Diario
    } until ($texto -cmatch $esperado -or $maquina.HasExited -or (Get-Date) -gt $limite)
    if (-not $maquina.HasExited) {
        $destino = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Foto) -replace '\\', '/'
        Remove-Item $destino -ErrorAction SilentlyContinue
        $maquina.StandardInput.WriteLine("screendump `"$destino`" -f png")
        # Sair antes de a foto ficar pronta faria o QEMU descartá-la.
        for ($i = 0; $i -lt 50 -and -not (Test-Path $destino); $i++) { Start-Sleep -Milliseconds 100 }
        Start-Sleep -Milliseconds 300
        $maquina.StandardInput.WriteLine('quit')
        [void]$maquina.WaitForExit(5000)
    }
} finally {
    if (-not $maquina.HasExited) { $maquina.Kill() }
}
$texto
if ($texto -notmatch 'BOOT: OK') { throw 'O boot não terminou com sucesso.' }
if ($Cena -eq 'miragem' -and $texto -cnotmatch 'MIRAGEM: ') { throw 'A demonstração não apareceu.' }
if (-not (Test-Path $Foto)) { throw 'A foto da tela não foi salva.' }
