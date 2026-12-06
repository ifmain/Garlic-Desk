param(
    [Parameter(Mandatory)] [string] $Package,
    [string] $KeyContainer = 'ifmain.GarlicDesk.Release.1'
)

$ErrorActionPreference = 'Stop'
$parameters = [Security.Cryptography.CspParameters]::new(24)
$parameters.KeyContainerName = $KeyContainer
$parameters.Flags = [Security.Cryptography.CspProviderFlags]::UseExistingKey
$key = [Security.Cryptography.RSACryptoServiceProvider]::new($parameters)
try {
    $publicFile = Join-Path $PSScriptRoot '../src-tauri/release-public.der'
    $expected = [Convert]::ToBase64String([IO.File]::ReadAllBytes($publicFile))
    $actual = [Convert]::ToBase64String($key.ExportRSAPublicKey())
    if ($expected -cne $actual) { throw 'Release key does not match the key embedded in Garlic Desk' }
    $absolute = (Resolve-Path -LiteralPath $Package).Path
    $data = [IO.File]::ReadAllBytes($absolute)
    $signature = $key.SignData($data, 'SHA256')
    if (!$key.VerifyData($data, 'SHA256', $signature)) { throw 'Signature verification failed' }
    [IO.File]::WriteAllBytes("$absolute.sig", $signature)
    Get-FileHash -LiteralPath $absolute, "$absolute.sig" -Algorithm SHA256
} finally {
    $key.Dispose()
}
