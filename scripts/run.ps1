#Requires -Version 5.1
# The bundled Git and project directory identity checks need a Unix filesystem.
# Run the existing launcher in WSL. Vibe prints a single-use browser URL.
# Vibe runs in the background and stops after its last browser tab is closed.
# With --headless or --no-open it stays in the foreground until Ctrl+C.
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

# --exec and separate arguments keep user paths out of shell source code.
$launcher = @($distribution) + @('--cd', $repo, '--exec', '/bin/bash', '-l', './scripts/run.sh')
if ($args -match '^(--headless|--?no-open|--help|-h|--version|-V)$') {
    & $wsl.Source @launcher --headless @args
    exit $LASTEXITCODE
}

& $wsl.Source @launcher --build-only
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# Start-Process joins arguments without quoting them.
$commandLine = (@($launcher) + @('--headless', '--exit-on-close') + @($args) | ForEach-Object {
    $value = [string]$_
    if ($value -and $value -notmatch '[\s"]') { $value }
    else { '"' + (($value -replace '(\\*)"', '$1$1\"') -replace '(\\+)$', '$1$1') + '"' }
}) -join ' '

# A running instance keeps its own log open, so only finished logs are removed.
$temp = [IO.Path]::GetTempPath()
Get-ChildItem -Path $temp -Filter 'vibe-run-*.log' -ErrorAction SilentlyContinue |
    Remove-Item -ErrorAction SilentlyContinue
$log = Join-Path $temp ('vibe-run-' + [guid]::NewGuid().ToString('N'))
$output = "$log-out.log"
$errors = "$log-err.log"

# The hidden wsl.exe keeps WSL running for Vibe and exits together with it.
$process = Start-Process -FilePath $wsl.Source -ArgumentList $commandLine -WindowStyle Hidden `
    -RedirectStandardOutput $output -RedirectStandardError $errors -PassThru
$null = $process.Handle # Keeps ExitCode available in Windows PowerShell 5.1.

# Only open Vibe's local one-time grant, never arbitrary build output.
$pattern = '(?m)^Vibe .* (http://vibe-[0-9a-f]{20}\.localhost:\d{1,5}/open/[0-9a-f]{64})\r?$'
$deadline = (Get-Date).AddSeconds(60)
do {
    Start-Sleep -Milliseconds 200
    $exited = $process.HasExited
    $text = [string](Get-Content -LiteralPath $output -Raw -Encoding UTF8 -ErrorAction SilentlyContinue)
    if ($text -match $pattern) {
        $url = $Matches[1]
        Write-Output "Vibe: $url"
        try { Start-Process -FilePath $url }
        catch { Write-Warning 'Open the Vibe URL above in your browser.' }
        exit 0
    }
} until ($exited -or (Get-Date) -gt $deadline)

Get-Content -LiteralPath $errors -Encoding UTF8 -ErrorAction SilentlyContinue | Write-Output
if ($exited) {
    Write-Warning 'Vibe could not start.'
    if ($process.ExitCode) { exit $process.ExitCode }
} else {
    Write-Warning "Vibe did not become ready. See $output"
    Stop-Process -Id $process.Id -ErrorAction SilentlyContinue
}
exit 1
