# PROJE TEMİZLİK — derleme araçlarını ve eski yayınları siler, yer açar.
#
# Ne silinir (hepsi YENİDEN ÜRETİLEBİLİR):
#   - src-tauri/target/debug                 (debug derleme araçları, ~16 GB)
#   - src-tauri/target/release/{deps,build,incremental,.fingerprint,examples,resources}
#   - src-tauri/target/release/*.rlib/*.pdb/*.exe/*.d   (ara çıktılar; kurucu bundle'da durur)
#   - src-tauri/target/x86_64-unknown-linux-gnu        (çapraz derleme artıkları)
#   - bundle/nsis içinde SON SÜRÜM dışındaki kurucular
#   - yayin/ içinde SON SÜRÜM dışındaki klasörler (hepsi GitHub Release'de)
#   - kökteki/projeye dağılmış *.log, *.tmp, *.old, *.bak dosyaları
#
# Ne KORUNUR: kaynak kodu, .git, node_modules, src-tauri/resources (gömülü UI),
#              yikim-mod/araclar derleme araçları, son sürüm kurucuları.
#
# Kullanım (PowerShell):
#   powershell -ExecutionPolicy Bypass -File tools\proje-temizle.ps1
#   powershell -ExecutionPolicy Bypass -File tools\proje-temizle.ps1 -Yap

param(
    [string]$Kok = (Split-Path -Parent $PSScriptRoot),
    [string]$SonSurum = "0.10.10",
    [switch]$Yap
)

$ErrorActionPreference = "SilentlyContinue"

function BoyutMB($yol) {
    $s = (Get-ChildItem -LiteralPath $yol -Recurse -File -Force -ErrorAction SilentlyContinue |
        Measure-Object -Property Length -Sum).Sum
    if ($null -eq $s) { return 0 }
    return [math]::Round($s / 1MB, 1)
}

$once = BoyutMB $Kok
"PROJE        : $Kok"
"MEVCUT BOYUT : {0:N2} GB" -f ($once / 1024)
"SON SÜRÜM    : $SonSurum"
""

if (-not $Yap) {
    "Bu bir Deneme (dry-run) calistirmasi: sadece ne silinecegi listeleniyor."
    "Gerçekten silmek icin:  -Yap  parametresiyle çalıştır."
    ""
}

$silinen = @()
function Sil($yol, $goster) {
    if (-not (Test-Path -LiteralPath $yol)) { return }
    $mb = if ((Get-Item -LiteralPath $yol).PSIsContainer) { BoyutMB $yol } else { [math]::Round((Get-Item -LiteralPath $yol).Length / 1MB, 1) }
    if ($Yap) { Remove-Item -LiteralPath $yol -Recurse -Force -ErrorAction SilentlyContinue }
    $script:silinen += [pscustomobject]@{ Yol = $goster; MB = $mb }
}

# 1) derleme araçları
foreach ($d in @("debug", "x86_64-unknown-linux-gnu")) {
    Sil "$Kok\src-tauri\target\$d" ".\src-tauri\target\$d"
}
foreach ($d in @("deps", "build", "incremental", ".fingerprint", "examples", "resources")) {
    Sil "$Kok\src-tauri\target\release\$d" ".\src-tauri\target\release\$d"
}
Get-ChildItem "$Kok\src-tauri\target\release" -File -Force -ErrorAction SilentlyContinue | ForEach-Object {
    Sil $_.FullName ".\src-tauri\target\release\$($_.Name)"
}

# 2) son SÜRÜM dışındaki kurucular
Get-ChildItem "$Kok\src-tauri\target\release\bundle\nsis" -File -Force -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -notlike "YIKIMLient_$SonSurum*" } |
    ForEach-Object { Sil $_.FullName ".\src-tauri\target\release\bundle\nsis\$($_.Name)" }

# 3) son SÜRÜM dışındaki yayın klasörleri
Get-ChildItem "$Kok\yayin" -Directory -Force -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -ne "v$SonSurum" } |
    ForEach-Object { Sil $_.FullName ".\yayin\$($_.Name)" }

# 4) dağınık çöp dosyaları
foreach ($f in @(
        "$Kok\neoforge-21.1.229-installer.jar.log",
        "$Kok\yayin-0.7.3.log",
        "$Kok\yayin-0710.log",
        "$Kok\YIKIMLient-Setup.exe"
    )) { Sil $f ".\$((Split-Path $f -Leaf))" }

Get-ChildItem $Kok -Recurse -File -Force -Include *.log, *.tmp, *.old, *.bak -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -notmatch '\\(node_modules|\.git|target|yikim-mod\\araclar)\\' } |
    ForEach-Object { Sil $_.FullName ".\$($_.FullName.Replace($Kok, '').TrimStart('\'))" }

$script:silinen | Sort-Object MB -Descending | ForEach-Object { "{0,10:N1} MB  {1}" -f $_.MB, $_.Yol }
$sonra = BoyutMB $Kok
$toplam = ($script:silinen | Measure-Object -Property MB -Sum).Sum
""
if ($Yap) { "SİLİNDİ (toplam {0:N2} GB)" -f ($toplam / 1024) } else { "SİLİNECEK (toplam {0:N2} GB)" -f ($toplam / 1024) }
"YENİ BOYUT : {0:N2} GB" -f ($sonra / 1024)
"AÇILAN    : {0:N2} GB" -f (($once - $sonra) / 1024)