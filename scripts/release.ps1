# Gera a release em target\release-out: instaladores, assinaturas e latest.json.
# Nao publica nada. Depois, crie no GitHub a release com a tag vX.Y.Z e anexe os arquivos.
#
#   powershell -ExecutionPolicy Bypass -File scripts\release.ps1
#
# Precisa de cargo-audit e cargo-deny (cargo install cargo-audit cargo-deny --locked) e de
# cargo-about (cargo install cargo-about --version 0.9.3 --locked --features cli).
param(
  [string]$Key = "$env:USERPROFILE\.doquer\updater.key",
  [string]$Config = 'crates\app\tauri.release.conf.json',
  [string]$ExtraConfig = '',
  [string]$Out = 'target\release-out',
  [string]$Repo = 'https://github.com/caiolongo/Doquer',
  [switch]$AllowDirty
)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

function Invoke-Step([string]$Name, [scriptblock]$Command) {
  Write-Host "==> $Name"
  & $Command
  if ($LASTEXITCODE -ne 0) { throw "falhou: $Name" }
}

# A chave nao pode estar no ambiente durante o build: o build.rs de qualquer dependencia a leria.
foreach ($name in 'TAURI_SIGNING_PRIVATE_KEY', 'TAURI_SIGNING_PRIVATE_KEY_PATH', 'TAURI_SIGNING_PRIVATE_KEY_PASSWORD') {
  if (Test-Path "env:$name") { throw "remova a variavel $name antes de rodar" }
}
$root = (Get-Location).Path
$keyPath = [IO.Path]::GetFullPath($Key)
if ($keyPath.StartsWith($root + '\', [StringComparison]::OrdinalIgnoreCase)) { throw 'a chave privada nao pode ficar dentro do repositorio' }
if (-not (Test-Path $keyPath)) { throw "chave privada nao encontrada: $keyPath" }
$settings = Get-Content $Config -Raw | ConvertFrom-Json
if ($settings.plugins.updater.pubkey -like 'PENDENTE*') { throw "coloque a chave publica em $Config" }
$dirty = git status --porcelain
if ($LASTEXITCODE -ne 0) { throw 'git falhou' }
if ($dirty -and -not $AllowDirty) { throw 'ha alteracoes sem commit: a release tem de sair de um commit' }
if (Get-Process doquer -ErrorAction SilentlyContinue) { throw 'feche o Doquer antes (o build substitui o executavel)' }

Invoke-Step 'cargo audit' { cargo audit }
Invoke-Step 'cargo deny' { cargo deny check }
Invoke-Step 'clippy' { cargo clippy --workspace --all-targets --locked -- -D warnings }
Invoke-Step 'testes' { cargo test --workspace --locked }

Write-Host '==> avisos de licenca'
& "$PSScriptRoot\licenses.ps1"

# So o que este build gerar entra na release.
$bundle = 'target\release\bundle'
if (Test-Path $bundle) { Remove-Item -Recurse -Force $bundle }
$build = @('tauri', 'build', '--config', (Resolve-Path $Config).Path)
if ($ExtraConfig) { $build += @('--config', (Resolve-Path $ExtraConfig).Path) }
Push-Location crates\app
try { Invoke-Step 'build' { cargo @build -- --locked } } finally { Pop-Location }

$nsis = @(Get-ChildItem "$bundle\nsis\*-setup.exe")
$msi = @(Get-ChildItem "$bundle\msi\*.msi")
if ($nsis.Count -ne 1 -or $msi.Count -ne 1) { throw "esperava um instalador de cada tipo, achei $($nsis.Count) e $($msi.Count)" }
if ($nsis[0].Name -notmatch '_(\d+\.\d+\.\d+)_') { throw 'versao nao encontrada no nome do instalador' }
$version = $Matches[1]

if (Test-Path $Out) { Remove-Item -Recurse -Force $Out }
New-Item -ItemType Directory $Out | Out-Null
$files = foreach ($f in $nsis + $msi) { Copy-Item $f.FullName $Out -PassThru }

# A senha existe so durante a assinatura e some do ambiente mesmo se der erro.
$secure = Read-Host 'Senha da chave' -AsSecureString
$ptr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
try {
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($ptr)
  foreach ($f in $files) { Invoke-Step "assinar $($f.Name)" { cargo tauri signer sign -f $keyPath $f.FullName | Out-Null } }
} finally {
  [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($ptr)
  Remove-Item env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
}

$platforms = [ordered]@{}
foreach ($f in $files) {
  $kind = if ($f.Extension -eq '.msi') { 'msi' } else { 'nsis' }
  $platforms["windows-x86_64-$kind"] = [ordered]@{
    signature = (Get-Content "$($f.FullName).sig" -Raw).Trim()
    url       = "$Repo/releases/download/v$version/$($f.Name)"
  }
}
# Usado se o app nao souber por qual instalador veio.
$platforms['windows-x86_64'] = $platforms['windows-x86_64-nsis']
$latest = [ordered]@{
  version   = $version
  pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms = $platforms
}
# Sem BOM: o atualizador le JSON puro.
[IO.File]::WriteAllText((Join-Path (Resolve-Path $Out) 'latest.json'), ($latest | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))

Get-ChildItem $Out | Select-Object Name, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 2) } } | Format-Table
Write-Host "Pronto: $Out (v$version). Crie no GitHub a release v$version e anexe estes arquivos."
