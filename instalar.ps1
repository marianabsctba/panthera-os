# Compila o Panthera OS e monta a pasta "pronto", que abre com dois cliques.
# -Atalho: também cria o ícone na área de trabalho do Windows.
# -Iso: também monta a imagem para pendrive e DVD, sem gravar em nenhum aparelho.
param([switch]$Atalho, [switch]$Iso)
$ErrorActionPreference = 'Stop'
$alvo = 'x86_64-unknown-uefi'
$pronto = Join-Path $PSScriptRoot 'pronto'

Push-Location $PSScriptRoot
try {
    # Os programas vêm antes: o kernel os carrega embutidos.
    cargo build -p programas --target $alvo --release
    if ($LASTEXITCODE) { throw 'A compilação dos programas falhou.' }
    cargo build -p kernel --target $alvo --release
    if ($LASTEXITCODE) { throw 'A compilação do kernel falhou.' }
    cargo build -p abridor -p assinador --release
    if ($LASTEXITCODE) { throw 'A compilação do abridor falhou.' }
    if ($Iso) {
        cargo build -p forja --release
        if ($LASTEXITCODE) { throw 'A compilação da forja falhou.' }
    }
} finally { Pop-Location }

New-Item -ItemType Directory -Force "$pronto\sistema\EFI\BOOT" | Out-Null
Copy-Item "$PSScriptRoot\target\$alvo\release\panthera.efi" "$pronto\sistema\EFI\BOOT\BOOTX64.EFI" -Force
Copy-Item "$PSScriptRoot\target\release\PantheraOS.exe" $pronto -Force
Copy-Item "$PSScriptRoot\abridor\arte\pantera.ico" $pronto -Force

if ($Iso) {
    & "$PSScriptRoot\target\release\forja.exe" "$pronto\sistema\EFI\BOOT\BOOTX64.EFI" "$pronto\PantheraOS.iso"
    if ($LASTEXITCODE) { throw 'A montagem da imagem falhou.' }
}

if ($Atalho) {
    $caminho = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Panthera OS.lnk'
    $lnk = (New-Object -ComObject WScript.Shell).CreateShortcut($caminho)
    $lnk.TargetPath = "$pronto\PantheraOS.exe"
    $lnk.WorkingDirectory = $pronto
    $lnk.IconLocation = "$pronto\pantera.ico"
    $lnk.Description = 'Panthera OS, powered by Mariana BS'
    $lnk.Save()
}
"Pronto: $pronto\PantheraOS.exe"
