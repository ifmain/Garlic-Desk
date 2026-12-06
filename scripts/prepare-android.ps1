$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$android = Join-Path $root 'src-tauri/gen/android'
$resources = Join-Path $android 'app/src/main/res'
if (!(Test-Path -LiteralPath $resources)) {
    throw 'Run npx tauri android init before preparing Android resources.'
}

$icons = Join-Path $android 'garlic-icons'
Push-Location $root
try {
    npx --no-install tauri icon src/assets/garlic-mark.png --output $icons
    if ($LASTEXITCODE) { throw 'Android icon generation failed.' }
} finally {
    Pop-Location
}

foreach ($density in Get-ChildItem -LiteralPath (Join-Path $icons 'android') -Directory) {
    $destination = Join-Path $resources $density.Name
    New-Item -ItemType Directory -Force -Path $destination | Out-Null
    foreach ($resource in Get-ChildItem -LiteralPath $density.FullName -File) {
        Copy-Item -LiteralPath $resource.FullName -Destination $destination -Force
    }
}

$gradle = Join-Path $android 'app/build.gradle.kts'
$contents = Get-Content -Raw -LiteralPath $gradle
if (!$contents.Contains('jniLibs.useLegacyPackaging = true')) {
    if (!$contents.Contains('    buildTypes {')) { throw 'Unexpected Android Gradle template.' }
    $contents = $contents.Replace('    buildTypes {', "    packaging { jniLibs.useLegacyPackaging = true }`n`n    buildTypes {")
    Set-Content -LiteralPath $gradle -Value $contents -Encoding utf8 -NoNewline
}

$activity = Join-Path $android 'app/src/main/java/ru/ifmain/garlicdesk/MainActivity.kt'
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'android/MainActivity.kt') -Destination $activity -Force
