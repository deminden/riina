# Refuse a file whose Authenticode signature is missing, altered or untrusted.
param([Parameter(Mandatory)][string[]]$Path)
$ErrorActionPreference = 'Stop'
foreach ($file in $Path) {
    $signature = Get-AuthenticodeSignature -LiteralPath $file
    if ($signature.Status -ne 'Valid') { throw "$file is not validly signed: $($signature.StatusMessage)" }
    if (!$signature.TimeStamperCertificate) { throw "$file has no timestamp, so its signature would expire" }
    Write-Output "$file is signed by $($signature.SignerCertificate.Subject)"
}
