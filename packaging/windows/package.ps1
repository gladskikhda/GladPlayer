param(
    [switch]$NoSign,
    [string]$OutDir = ''
)
$ErrorActionPreference = 'Stop'

# Упаковка Windows (M5-4, D10): MSI (WiX v3) и portable ZIP.
# Запуск: powershell -File packaging/windows/package.ps1 [-NoSign] [-OutDir <path>]

$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $OutDir) {
    $OutDir = Join-Path $root 'target\package'
}
$OutDir = [System.IO.Path]::GetFullPath($OutDir)

# Версия из [workspace.package] корневого Cargo.toml.
$version = $null
$inPackage = $false
foreach ($line in (Get-Content -LiteralPath (Join-Path $root 'Cargo.toml'))) {
    $trim = $line.Trim()
    if ($trim.StartsWith('[')) {
        $inPackage = ($trim -eq '[workspace.package]')
        continue
    }
    if ($inPackage -and $trim -match '^version\s*=\s*"([^"]+)"') {
        $version = $Matches[1]
        break
    }
}
if (-not $version) {
    throw 'версия workspace не найдена в Cargo.toml'
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'cargo не найден в PATH'
}

# Сборка со статическим CRT (docs/07-platform.md, §2).
$env:RUSTFLAGS = '-C target-feature=+crt-static'
Push-Location $root
try {
    & cargo build --release -p gladplayer-app
    if ($LASTEXITCODE -ne 0) {
        throw "сборка release завершилась с ошибкой ($LASTEXITCODE)"
    }
} finally {
    Pop-Location
}

$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$exe = Join-Path $targetDir 'release\gladplayer-app.exe'
if (-not (Test-Path -LiteralPath $exe)) {
    throw "бинарник не найден: $exe"
}
$license = Join-Path $root 'LICENSE'
$readme = Join-Path $root 'README.md'
$icon = Join-Path $root 'packaging\assets\icon.ico'

function Find-SignTool {
    $command = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($command) {
        return $command.Source
    }
    $kitsRoot = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    if (Test-Path -LiteralPath $kitsRoot) {
        $found = Get-ChildItem -Path $kitsRoot -Filter 'signtool.exe' -Recurse -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match '\\x64\\signtool\.exe$' } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($found) {
            return $found.FullName
        }
    }
    return $null
}

# Подпись: при обоих секретах и без -NoSign; частично заданные секреты — ошибка
# конфигурации (packaging/README.md).
$pfx = $env:WINDOWS_CERT_PFX
$password = $env:WINDOWS_CERT_PASSWORD
$signtoolExe = $null
$signing = $false
if ($NoSign) {
    Write-Host 'package: -NoSign — подпись пропущена'
} elseif ([bool]$pfx -xor [bool]$password) {
    throw 'package: частично заданы секреты подписи: нужны оба WINDOWS_CERT_PFX и WINDOWS_CERT_PASSWORD'
} elseif ($pfx -and $password) {
    if (-not (Test-Path -LiteralPath $pfx)) {
        throw "package: файл сертификата WINDOWS_CERT_PFX не найден: $pfx"
    }
    $signtoolExe = Find-SignTool
    if (-not $signtoolExe) {
        throw 'signtool.exe не найден в PATH и Windows Kits (нужен Windows SDK)'
    }
    $signing = $true
} else {
    Write-Host 'package: WINDOWS_CERT_PFX/WINDOWS_CERT_PASSWORD не заданы — подпись пропущена'
}

if ($signing) {
    & $signtoolExe sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /f $pfx /p $password $exe
    if ($LASTEXITCODE -ne 0) {
        throw "signtool завершился с ошибкой ($LASTEXITCODE) для $exe"
    }
}

if (Test-Path -LiteralPath $OutDir) {
    Remove-Item -LiteralPath $OutDir -Recurse -Force
}
New-Item -ItemType Directory -Path $OutDir | Out-Null

# Portable ZIP: exe + LICENSE + README.
$stage = Join-Path $OutDir 'portable'
New-Item -ItemType Directory -Path $stage | Out-Null
Copy-Item -LiteralPath $exe -Destination $stage
if (Test-Path -LiteralPath $license) {
    Copy-Item -LiteralPath $license -Destination $stage
}
if (Test-Path -LiteralPath $readme) {
    Copy-Item -LiteralPath $readme -Destination $stage
}
$zip = Join-Path $OutDir "GladPlayer-$version-x64.zip"
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -CompressionLevel Optimal
Remove-Item -LiteralPath $stage -Recurse -Force

# WiX Toolset v3: candle/light.
function Find-WixTool([string]$name) {
    $command = Get-Command $name -ErrorAction SilentlyContinue
    if ($command) {
        return $command.Source
    }
    foreach ($version in @('v3.14', 'v3.11', 'v3.10')) {
        $candidate = Join-Path ${env:ProgramFiles(x86)} "WiX Toolset $version\bin\$name"
        if (Test-Path -LiteralPath $candidate) {
            return $candidate
        }
    }
    return $null
}

$candle = Find-WixTool 'candle.exe'
$light = Find-WixTool 'light.exe'
if (-not $candle -or -not $light) {
    Remove-Item -LiteralPath $zip -Force
    throw 'WiX Toolset v3 (candle.exe/light.exe) не найден: установите WiX Toolset v3'
}

function Escape-Xml([string]$value) {
    return $value.Replace('&', '&amp;').Replace('<', '&lt;').Replace('>', '&gt;')
}

$wixDir = Join-Path $OutDir 'wix'
New-Item -ItemType Directory -Path $wixDir | Out-Null
$template = [System.IO.File]::ReadAllText((Join-Path $PSScriptRoot 'GladPlayer.wxs'))
$manifest = $template.Replace('@VERSION@', $version).Replace('@EXE@', (Escape-Xml $exe)).Replace('@ICON@', (Escape-Xml $icon))
$wxsPath = Join-Path $wixDir 'GladPlayer.wxs'
[System.IO.File]::WriteAllText($wxsPath, $manifest, [System.Text.UTF8Encoding]::new($false))

$wixobj = Join-Path $wixDir 'GladPlayer.wixobj'
$msi = Join-Path $OutDir "GladPlayer-$version-x64.msi"
& $candle -nologo -arch x64 -out $wixobj $wxsPath
if ($LASTEXITCODE -ne 0) {
    throw "candle завершился с ошибкой ($LASTEXITCODE)"
}
& $light -nologo -out $msi $wixobj
if ($LASTEXITCODE -ne 0) {
    throw "light завершился с ошибкой ($LASTEXITCODE)"
}
Remove-Item -LiteralPath $wixDir -Recurse -Force

if ($signing) {
    & $signtoolExe sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /f $pfx /p $password $msi
    if ($LASTEXITCODE -ne 0) {
        throw "signtool завершился с ошибкой ($LASTEXITCODE) для $msi"
    }
}

# Контроль размера: ≤ 12 МБ сжатый артефакт (docs/07-platform.md, §3).
$limit = 12 * 1024 * 1024
foreach ($file in @($zip, $msi)) {
    $size = (Get-Item -LiteralPath $file).Length
    Write-Host ("package: {0} — {1:N0} байт" -f (Split-Path -Leaf $file), $size)
    if ($size -gt $limit) {
        throw ("артефакт превышает порог 12 МБ: {0} ({1:N0} байт)" -f (Split-Path -Leaf $file), $size)
    }
}
Write-Host "package: готово — $msi, $zip"
