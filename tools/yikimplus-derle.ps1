# YIKIM PLUS (Kotlin/OneConfig modu) DERLEME + YEREL KURUM HAZIRLIGI
#
# Ne yapar:
#   1) third_party/yikimplus-source icinde 1.21.11 jar'ini derler
#      (loom surumu Gradle 9.8+ istiyor; detekt/checkstyle/test atlanir —
#       vendored kopyada config/checkstyle/checkstyle.xml bulunmuyor)
#   2) Cikan jar'i profilin codex-mod-pending klasoruune kopyalar
#
# Kullanim:
#   powershell -ExecutionPolicy Bypass -File tools\yikimplus-derle.ps1
#   (sadece derle: -Kurma)
#
# NOT: Betik SADECE ASCII yazar (PS 5.1 UTF-8 BOM'suz dosyada Turkce bozuluyor).

param(
    [string]$Surum = "",
    [string]$Profil = "",
    [switch]$Kurma
)

$ErrorActionPreference = 'Continue'
$kok = Split-Path -Parent $PSScriptRoot
$kaynak = Join-Path $kok "yikim-mod\third_party\yikimplus-source"

if (-not (Test-Path $kaynak)) { Write-Host "HATA: yikimplus kaynagi yok: $kaynak"; exit 1 }

# surum: stonecutter.properties -> mod.version
if (-not $Surum) {
    $sc = Join-Path $kaynak "stonecutter.properties.toml"
    $sv = (Select-String -Path $sc -Pattern '^mod\.version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
    if (-not $sv) { Write-Host "HATA: mod.version okunamadi: $sc"; exit 1 }
    $Surum = $sv
}

# java + gradle
$env:JAVA_HOME = "C:\Program Files\Java\jdk-25.0.3"
$gradle = "C:\gradle-9.8.2\bin\gradle.bat"

Write-Host "==== YIKIM PLUS DERLEME (1.21.11) ===="
Write-Host "  surum : $Surum"
Write-Host "  kaynak: $kaynak"
Write-Host ""

Push-Location $kaynak
& $gradle ":1.21.11-fabric:build" -x test -x detektMain -x checkstyleMain -x checkstyleTest --console=plain 2>&1 | Select-Object -Last 12
$kod = $LASTEXITCODE
Pop-Location
if ($kod -ne 0) { Write-Host "HATA: gradle basarisiz (kod $kod)"; exit 1 }

$jar = Join-Path $kaynak "versions\1.21.11-fabric\build\libs\yikimplus-$Surum+1.21.11.jar"
if (-not (Test-Path $jar)) { Write-Host "HATA: jar uretilmedi: $jar"; exit 1 }
$sha = (Get-FileHash -Path $jar -Algorithm SHA256).Hash.ToLower()
Write-Host ""
Write-Host "  jar : $jar"
Write-Host "  boyut: {0:N2} MB" -f ((Get-Item $jar).Length / 1MB)
Write-Host "  sha256: $sha"

if ($Kurma) { Write-Host "  -Kurma verildi: bekleyen klasorune kopyalanmadi"; exit 0 }

# profili bul
$instKok = Join-Path $env:APPDATA ".yikimlient\instances"
if (-not $Profil) {
    $aday = Get-ChildItem $instKok -Directory -ErrorAction SilentlyContinue |
        Where-Object { Test-Path (Join-Path $_.FullName "mods") } | Select-Object -First 1
    if (-not $aday) { Write-Host "HATA: profil bulunamadi: $instKok"; exit 1 }
    $Profil = $aday.FullName
} elseif (-not (Test-Path $Profil)) { $Profil = Join-Path $instKok $Profil }
if (-not (Test-Path $Profil)) { Write-Host "HATA: profil yok: $Profil"; exit 1 }

$pending = Join-Path $Profil "codex-mod-pending"
New-Item -ItemType Directory -Force -Path $pending | Out-Null
Copy-Item $jar $pending -Force
Write-Host ""
Write-Host "BEKLEYEN: $pending\yikimplus-$Surum+1.21.11.jar"
Write-Host "Kurulum icin oyunu kapat, sonra:"
Write-Host "  powershell -ExecutionPolicy Bypass -File tools\mod-yerel-kur.ps1"