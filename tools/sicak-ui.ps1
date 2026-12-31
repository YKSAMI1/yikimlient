# YIKIM - SICAK UI YAYINLAMA (launcher arayuzu derlemesiz gunceller)
# Kullanim:
#   $env:GH_TOKEN = <token>
#   powershell -ExecutionPolicy Bypass -File tools\sicak-ui.ps1 -Surum "0.10.65"
# NOT: SADECE ASCII (PS 5.1 kurali).
param(
    [Parameter(Mandatory=$true)][string]$Surum,
    [string]$Notlar = ""
)
$ErrorActionPreference = 'Continue'
$kok = Split-Path -Parent $PSScriptRoot
Set-Location $kok
$repo = "YKSAMI1/yikimlient"

Write-Host "[1/6] UI hazirlaniyor (npm run ui-dist)"
npm run ui-dist 2>&1 | Select-Object -Last 2
$ui = Join-Path $kok "src-tauri\resources\ui"
if (-not (Test-Path (Join-Path $ui "index.html"))) { Write-Host "UI DIST YOK - durduruluyor"; exit 1 }

# paket icindeki surum.txt = kanal surumu
$eskiSurumTxt = [IO.File]::ReadAllText((Join-Path $ui "surum.txt")).Trim()
Write-Host "      gomulu surum.txt: $eskiSurumTxt (kanal surumu: $Surum)"
[System.IO.File]::WriteAllText((Join-Path $ui "surum.txt"), $Surum, (New-Object System.Text.UTF8Encoding($false)))

Write-Host "[2/6] zip + sha256"
$zip = Join-Path $env:TEMP "ui-$Surum.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $ui "*") -DestinationPath $zip -CompressionLevel Optimal
$sha = (Get-FileHash -Path $zip -Algorithm SHA256).Hash.ToLower()
Write-Host "      paket: ui-$Surum.zip ($([Math]::Round((Get-Item $zip).Length/1MB,2)) MB) sha=$sha"

Write-Host "[3/6] canli sicak.json okunuyor (mods koruma altinda)"
$rel = gh api "repos/$repo/releases/tags/sicak" | ConvertFrom-Json
$id = ($rel.assets | Where-Object { $_.name -eq 'sicak.json' } | Select-Object -First 1).id
if (-not $id) { Write-Host "sicak.json asset yok"; exit 1 }
$canli = gh api "repos/$repo/releases/assets/$id" --header 'Accept: application/octet-stream' | ConvertFrom-Json
if (-not $canli.v -or -not $canli.mods) { Write-Host "canli manifest bozuk - durduruluyor"; exit 1 }
$modsBefore = $canli.mods.Count
$modVerBefore = $canli.mods[0].modVersion

$klr = @()
if ($canli.kaynaklar -is [System.Array]) {
    foreach ($k in @($canli.kaynaklar)) { if ($k -and $k.tur -and $k.tur -ne 'ui') { $klr += $k } }
} elseif ($canli.kaynaklar -is [System.Management.Automation.PSCustomObject]) {
    $ozK = @($canli.kaynaklar.PSObject.Properties)
    foreach ($k in @($ozK | ForEach-Object { $_.Value })) { if ($k -and $k.tur -and $k.tur -ne 'ui') { $klr += $k } }
}
$uurl = "https://github.com/$repo/releases/download/sicak/ui-$Surum.zip"
$klr = @($klr) + @([ordered]@{ tur = 'ui'; dosya = "ui-$Surum.zip"; surum = $Surum; url = $uurl; sha256 = $sha })
if ($Notlar -ne "") { $canli.not = $Notlar }
$exp = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$plusKoru = @()
if ($canli.plus -is [System.Array]) { $plusKoru = @($canli.plus | Where-Object { $_ }) }
$arayuzKoru = @()
if ($canli.arayuz -is [System.Array]) { $arayuzKoru = @($canli.arayuz | Where-Object { $_ }) }
$yeni = [ordered]@{ v = $canli.v; exp = $exp; not = $canli.not; mods = @($canli.mods); plus = @($plusKoru); arayuz = @($arayuzKoru); kaynaklar = @($klr) }
$sj = $yeni | ConvertTo-Json -Depth 10
foreach ($alan in @("mods", "plus", "arayuz", "kaynaklar")) {
    if ($sj -notmatch ('"' + $alan + '"\s*:\s*\[')) { Write-Host "HATA: manifest '$alan' alani dizi degil - yuklenmedi"; exit 1 }
}
$tempJson = Join-Path $env:TEMP "sicak.json"
[System.IO.File]::WriteAllText($tempJson, $sj, (New-Object System.Text.UTF8Encoding($false)))

Write-Host "[4/6] 'sicak' release'e yukleme (--clobber: manifest + ui paketi)"
gh release upload sicak $tempJson $zip --repo $repo --clobber | Select-Object -First 2

Write-Host "[5/6] dogrulama (API uzerinden)"
$rel2 = gh api "repos/$repo/releases/tags/sicak" | ConvertFrom-Json
$id2 = ($rel2.assets | Where-Object { $_.name -eq 'sicak.json' } | Select-Object -First 1).id
$canli2 = gh api "repos/$repo/releases/assets/$id2" --header 'Accept: application/octet-stream' | ConvertFrom-Json
$uiE = @($canli2.kaynaklar) | Where-Object { $_.tur -eq 'ui' } | Select-Object -First 1
if (-not $uiE) { Write-Host "DOGRLAMA HATA: kaynaklar[ui] yok"; exit 1 }
if ($uiE.surum -ne $Surum) { Write-Host "DOGRLAMA HATA: ui surum eslesmiyor ($($uiE.surum))"; exit 1 }
if ($uiE.sha256 -ne $sha) { Write-Host "DOGRLAMA HATA: ui sha eslesmiyor"; exit 1 }
if ($canli2.mods.Count -ne $modsBefore) { Write-Host "DOGRLAMA HATA: mods sayisi degisti ($($canli2.mods.Count) <- $modsBefore)"; exit 1 }
if ($canli2.mods[0].modVersion -ne $modVerBefore) { Write-Host "DOGRLAMA HATA: modVersiyon ezildi ($($canli2.mods[0].modVersion) <- $modVerBefore)"; exit 1 }
$zipA = $rel2.assets | Where-Object { $_.name -eq "ui-$Surum.zip" }
if (-not $zipA) { Write-Host "DOGRLAMA HATA: ui zip asset yok"; exit 1 }

# resources/ui/surum.txt gomulu surume geri alinsin
[System.IO.File]::WriteAllText((Join-Path $ui "surum.txt"), $eskiSurumTxt, (New-Object System.Text.UTF8Encoding($false)))

Write-Host "[6/6] TAMAM - sicak UI kanali yayinda: arayuz $Surum"
Write-Host "      mods korunmus: $modVerBefore ($modsBefore mcVersion girdisi)"
