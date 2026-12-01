# Gera em target\licenses os avisos de licenca que vao no instalador. Chamado por release.ps1.
# Precisa de cargo-about (cargo install cargo-about --version 0.9.3 --locked --features cli).
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
$utf8 = New-Object Text.UTF8Encoding $false
$out = Join-Path (Get-Location).Path 'target\licenses'
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory $out | Out-Null

cargo fetch --locked
if ($LASTEXITCODE -ne 0) { throw 'cargo fetch falhou' }
$json = Join-Path (Split-Path $out) 'about.json'
# --offline: o resultado sai so dos pacotes do Cargo.lock, nao de um servico externo.
cargo about generate --workspace --locked --offline --fail -c scripts\about.toml --format json -o $json
if ($LASTEXITCODE -ne 0) { throw 'cargo about falhou' }
$data = [IO.File]::ReadAllText($json, $utf8) | ConvertFrom-Json

# Pacotes publicados sem o texto da licenca: vem de scripts\licenses.
$extra = @{
  'webview2-com' = 'webview2-rs.txt'; 'webview2-com-sys' = 'webview2-rs.txt'; 'webview2-com-macros' = 'webview2-rs.txt'
  'alloc-stdlib' = 'alloc-stdlib.txt'
}
# O loader da Microsoft vai dentro do executavel; o texto e o do SDK desta versao.
if (-not ($data.crates.package | Where-Object { $_.name -eq 'webview2-com-sys' -and $_.version -eq '0.39.1' })) {
  throw 'webview2-com-sys mudou: confira scripts\licenses\microsoft-webview2.txt e atualize a versao aqui'
}

$text = New-Object Text.StringBuilder
function Add-Text([string]$Title, [string]$Body) {
  [void]$text.Append(('=' * 80) + "`n$Title`n" + ('=' * 80) + "`n`n" + $Body.Replace("`r", '').Trim() + "`n`n")
}
function Read-Text([string]$Path) { [IO.File]::ReadAllText((Resolve-Path -LiteralPath $Path).ProviderPath, $utf8) }

[void]$text.Append("Doquer: avisos de licenca de terceiros`n`nO Doquer usa os componentes abaixo. Nos de licenca MPL-2.0, usados sem alteracao, o codigo-fonte`nesta no endereco indicado. A biblioteca padrao do Rust esta em rust-std.html.`n`n")
foreach ($p in $data.crates.package | Sort-Object name, version) {
  [void]$text.Append("$($p.name) $($p.version)  $($p.license)  https://crates.io/crates/$($p.name)/$($p.version)`n")
}
[void]$text.Append("`n")

$missing = @()
$printed = @{}
$generic = @{}
foreach ($l in $data.licenses) {
  $names = ($l.used_by.crate | ForEach-Object { "$($_.name) $($_.version)" }) -join ', '
  Add-Text "$($l.name)`n$names" $l.text
  if (-not $l.source_path) { foreach ($u in $l.used_by.crate) { $generic["$($u.name) $($u.version)"] = $l.id } }
}
# O cargo-about usa o texto generico, sem o copyright, quando nao reconhece o arquivo do pacote.
foreach ($p in $data.crates.package | Sort-Object name, version) {
  $key = "$($p.name) $($p.version)"
  $pattern = if ($generic[$key]) { '^(licen[sc]e|copying|copyright|notice)' } else { '^(copyright|notice)' }
  $files = @(Get-ChildItem -File (Split-Path $p.manifest_path) | Where-Object { $_.Name -match $pattern })
  $bodies = @($files | ForEach-Object { , @($_.Name, (Read-Text $_.FullName)) })
  if ($extra[$p.name]) { $bodies += , @($extra[$p.name], (Read-Text "scripts\licenses\$($extra[$p.name])")) }
  if ($generic[$key] -and $generic[$key] -notlike 'Apache-2.0*' -and -not $bodies) { $missing += $key }
  foreach ($b in $bodies) {
    if ($printed[$b[1]]) { continue }
    $printed[$b[1]] = $true
    Add-Text "${key}: $($b[0])" $b[1]
  }
}
if ($missing) { throw "sem o texto da licenca (ponha em scripts\licenses): $($missing -join ', ')" }
Add-Text 'Microsoft Edge WebView2 SDK 1.0.3800.47' (Read-Text 'scripts\licenses\microsoft-webview2.txt')
Add-Text 'xterm.js 6.0.0 e @xterm/addon-fit 0.11.0' (Read-Text 'ui\vendor\xterm\LICENSE')
Add-Text 'Fonte Geist' (Read-Text 'ui\vendor\fonts\LICENSE-geist')
Add-Text 'Fonte Cascadia Code' (Read-Text 'ui\vendor\fonts\LICENSE-cascadia-code')
[IO.File]::WriteAllText("$out\LICENCAS-TERCEIROS.txt", $text.ToString().Replace("`n", "`r`n"), $utf8)

Copy-Item LICENSE "$out\LICENSE.txt"
$sysroot = rustc --print sysroot
Copy-Item "$sysroot\share\doc\rust\COPYRIGHT-library.html" "$out\rust-std.html"
Remove-Item $json
Write-Host "Avisos de $(@($data.crates).Count) pacotes em $out"
