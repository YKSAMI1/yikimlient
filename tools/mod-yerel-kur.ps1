# YIKIM - YEREL MOD KURULUM ARACI (tek profil)
#
# Ne yapar:
#   1) Kod bekleyen klasorundeki (codex-mod-pending) yeni yikimlient / yikimplus
#      jar'larini onceki surumlerin uzerine kurar (onceki jar'lar yedeklenir)
#   2) Ayni mod kimliginden iki jar kalmasin diye eskisini retired_mods'a tasir
#   3) Kurulum sonrasi dosya ozetlerini (SHA256) yazar
#
# Kullanim:
#   powershell -ExecutionPolicy Bypass -File tools\mod-yerel-kur.ps1
#   (profil verilmezse tek 1.21.11 profili otomatik bulunur)
#
# NOT: Betik SADECE ASCII yazar (PS 5.1 UTF-8 BOM'suz dosyada Turkce bozuluyor).

param(
    [string]$Profil = "",
    [string]$Kok = (Split-Path -Parent $PSScriptRoot)
)

$ErrorActionPreference = 'Continue'

$instKok = Join-Path $env:APPDATA ".yikimlient\instances"
if (-not $Profil) {
    $aday = Get-ChildItem $instKok -Directory -ErrorAction SilentlyContinue |
        Where-Object { (Test-Path (Join-Path $_.FullName "mods")) -and (Get-ChildItem (Join-Path $_.FullName "mods") -Filter "yikimplus*.jar" -ErrorAction SilentlyContinue) } |
        Select-Object -First 1
    if (-not $aday) { Write-Host "HATA: yikimplus kurulu profil bulunamadi"; exit 1 }
    $Profil = $aday.FullName
} elseif (-not (Test-Path $Profil)) {
    $Profil = Join-Path $instKok $Profil
}
if (-not (Test-Path $Profil)) { Write-Host "HATA: profil yok: $Profil"; exit 1 }

$mods = Join-Path $Profil "mods"
$pending = Join-Path $Profil "codex-mod-pending"
$yedek = Join-Path $Profil ("local-backup-" + (Get-Date -Format "yyyyMMdd-HHmmss"))

if (-not (Test-Path $pending)) { Write-Host "HATA: bekleyen klasor yok: $pending"; exit 1 }

$yeni = Get-ChildItem $pending -Filter "*.jar" -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match "^yikim(lient|plus)-\d+\.\d+\.\d+" }
if (-not $yeni) { Write-Host "HATA: bekleyen klasorde yikim jar'i yok: $pending"; exit 1 }

# 1) yedek
New-Item -ItemType Directory -Force -Path $yedek | Out-Null
Get-ChildItem $mods -Filter "yikim*.jar" -ErrorAction SilentlyContinue | ForEach-Object {
    Copy-Item $_.FullName (Join-Path $yedek $_.Name) -Force
    "YEDEK     {0}  ({1:N2} MB)" -f $_.Name, ($_.Length / 1MB)
}

# 2) eskileri retired'a tasi, yenileri kur
$retired = Join-Path $Profil "retired_mods"
New-Item -ItemType Directory -Force -Path $retired | Out-Null
$kurulan = 0
foreach ($j in $yeni) {
    $kimlik = if ($j.Name -match "^yikimlient-") { "yikimlient" } else { "yikimplus" }
    Get-ChildItem $mods -Filter "$kimlik-*.jar" -ErrorAction SilentlyContinue | ForEach-Object {
        # eski ayni kimlik jar'i: retired'a tasi (duplicate mod id olmasin)
        Move-Item $_.FullName (Join-Path $retired ("{0}-{1}" -f (Get-Date -Format "HHmmss"), $_.Name)) -Force
        "EMEKLI    {0}" -f $_.Name
    }
    Copy-Item $j.FullName (Join-Path $mods $j.Name) -Force
    $sha = (Get-FileHash -Path (Join-Path $mods $j.Name) -Algorithm SHA256).Hash.ToLower()
    "KURULDU   {0}  ({1:N2} MB)" -f $j.Name, ((Get-Item (Join-Path $mods $j.Name)).Length / 1MB)
    "          sha256 {0}" -f $sha
    $kurulan++
}

Write-Host ""
Write-Host "TAMAM: $kurulan mod kuruldu (profil: $(Split-Path $Profil -Leaf))"
Write-Host "  yedek: $yedek"
Write-Host "  Not: oyun aciksa yeni jar'lar sonraki acilista yuklenir."