#Requires -Version 5.1
# The bundled Git and project directory identity checks need a Unix filesystem.
# Run the existing launcher in WSL. Vibe prints a single-use browser URL.
$ErrorActionPreference = 'Stop'
$wsl = Get-Command wsl.exe -CommandType Application -ErrorAction SilentlyContinue |
    Select-Object -First 1
if (-not $wsl) {
    throw 'WSL is required. Run wsl --install in an elevated PowerShell window and set up Ubuntu first.'
}

$repo = Split-Path -Parent $PSScriptRoot
$distribution = @()
if ($repo -match '^\\\\(?:wsl\.localhost|wsl\$)\\([^\\]+)\\(.*)$') {
    # A checkout inside a WSL distribution may not be in the default one.
    $distribution = @('--distribution', $Matches[1])
    $repo = '/' + $Matches[2].Replace('\', '/')
}

# --exec and argument splatting keep user paths out of shell source code.
$openBrowser = -not ($args -match '^(--headless|--?no-open)$')
& $wsl.Source @distribution --cd $repo --exec /bin/bash -l ./scripts/run.sh --headless @args |
    ForEach-Object {
        $_
        # Only open Vibe's local one-time grant, never arbitrary build output.
        if ($openBrowser -and $_ -match '^Vibe .* (http://vibe-[0-9a-f]{20}\.localhost:\d{1,5}/open/[0-9a-f]{64})$') {
            $openBrowser = $false
            try { Start-Process -FilePath $Matches[1] }
            catch { Write-Warning 'Open the Vibe URL above in your browser.' }
        }
    }
exit $LASTEXITCODE
