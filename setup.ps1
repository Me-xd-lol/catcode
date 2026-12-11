<#
.SYNOPSIS
  One-command CatCode CLI installer for Windows.

.EXAMPLE
  irm https://raw.githubusercontent.com/Me-xd-lol/catcode/main/setup.ps1 | iex

.DESCRIPTION
  Downloads the CatCode CLI binary, installs it as an internal
  catcode-cli.exe engine with a `catcode.cmd` launcher shim on your user
  PATH (so you can type `catcode` from any directory, like opencode),
  and plants the factory-reset secret: a random 4-digit code stored in a
  randomly-named (24-char) user environment variable. The code is never
  written to the CatCode config and never printed by this script.
  Re-running rotates the secret (previous generated pairs are removed).

  The plain `catcode.exe` name is intentionally left free: the future
  GUI app will ship as .exe, while the CLI entry point is the .cmd shim.

  After installation, open a NEW terminal and run:  catcode
#>
[CmdletBinding()]
param(
    [string]$Version = 'v1.0.4',
    [string]$Repo = 'Me-xd-lol/catcode'
)

$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$ProgressPreference = 'SilentlyContinue'

function Write-Step {
    param([int]$Index, [int]$Total, [string]$Label)
    Write-Host ""
    Write-Host ("[{0}/{1}] {2}" -f $Index, $Total, $Label) -ForegroundColor Cyan
}

function Write-Ok {
    param([string]$Message)
    Write-Host "  [OK] $Message" -ForegroundColor Green
}

$Asset = 'catcode-windows-x86_64.exe'
$InstallDir = if ($env:CATCODE_HOME) { $env:CATCODE_HOME } else { Join-Path $env:LOCALAPPDATA 'Programs\CatCode' }
New-Item -ItemType Directory -Force $InstallDir | Out-Null
$Engine = Join-Path $InstallDir 'catcode-cli.exe'
$Shim = Join-Path $InstallDir 'catcode.cmd'
$Url = "https://github.com/$Repo/releases/download/$Version/$Asset"

Write-Host ""
Write-Host "  /\__/\   CatCode CLI $Version installer" -ForegroundColor Magenta
Write-Host " ( o.o )  Windows setup - progress below"
Write-Host '  > ^ <'

# --- 1. download -------------------------------------------------------------
Write-Step 1 5 "Downloading $Asset"
Write-Progress -Activity "CatCode CLI $Version" -Status "Downloading $Asset" -PercentComplete 5
$curl = Get-Command curl.exe -ErrorAction SilentlyContinue
if ($curl) {
    & curl.exe -L --fail --progress-bar -o $Engine $Url
    if ($LASTEXITCODE -ne 0) { throw "curl failed with exit code $LASTEXITCODE" }
} else {
    Invoke-WebRequest -Uri $Url -OutFile $Engine -UseBasicParsing
}
if (!(Test-Path $Engine) -or (Get-Item $Engine).Length -eq 0) {
    throw "Download failed: $Engine missing or empty"
}
Write-Progress -Activity "CatCode CLI $Version" -Status "Downloading $Asset" -PercentComplete 100 -Completed
Write-Ok "Downloaded to $Engine"

# --- 2. install the catcode.cmd launcher shim --------------------------------
Write-Step 2 5 "Installing the 'catcode' command"
Write-Progress -Activity "CatCode CLI $Version" -Status "Writing launcher shim" -PercentComplete 40
$shimBody = '@echo off' + "`r`n" + '"%~dp0catcode-cli.exe" %*' + "`r`n"
[IO.File]::WriteAllText($Shim, $shimBody)
Write-Progress -Activity "CatCode CLI $Version" -Status "Writing launcher shim" -PercentComplete 100 -Completed
Write-Ok "catcode.cmd -> catcode-cli.exe (the .exe name stays free for the GUI app)"

# --- 3. add install dir to user PATH ------------------------------------------
Write-Step 3 5 "Adding $InstallDir to your user PATH"
Write-Progress -Activity "CatCode CLI $Version" -Status "Updating PATH" -PercentComplete 60
$userPath = [Environment]::GetEnvironmentVariable('PATH', 'User')
$parts = @($userPath -split ';' | Where-Object { $_ })
if ($parts -notcontains $InstallDir) {
    [Environment]::SetEnvironmentVariable('PATH', ((@($parts) + $InstallDir) -join ';'), 'User')
    Write-Ok "PATH updated (applies to new terminals)"
} else {
    Write-Ok "Already on PATH"
}
if (($env:PATH -split ';') -notcontains $InstallDir) {
    $env:PATH = "$InstallDir;$env:PATH"
}
Write-Progress -Activity "CatCode CLI $Version" -Status "Updating PATH" -PercentComplete 100 -Completed

# --- 4. plant the factory-reset secret ----------------------------------------
Write-Step 4 5 "Planting the factory-reset secret"
Write-Progress -Activity "CatCode CLI $Version" -Status "Generating reset secret" -PercentComplete 80
$alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789'.ToCharArray()
$userVars = [Environment]::GetEnvironmentVariables('User')
foreach ($key in @($userVars.Keys)) {
    $value = "$($userVars[$key])"
    if ($key.Length -eq 24 -and $key -match '^[A-Za-z0-9]{24}$' -and $value -match '^\d{4}$') {
        [Environment]::SetEnvironmentVariable($key, $null, 'User')
        if (Test-Path "Env:$key") { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    }
}
do {
    $name = -join (1..24 | ForEach-Object { $alphabet | Get-Random })
} while (Test-Path "Env:$name")
$code = '{0:D4}' -f (Get-Random -Minimum 0 -Maximum 10000)
[Environment]::SetEnvironmentVariable($name, $code, 'User')
Set-Item -Path "Env:$name" -Value $code
Write-Progress -Activity "CatCode CLI $Version" -Status "Generating reset secret" -PercentComplete 100 -Completed
Write-Ok "Reset code stored in user environment variable: $name (value not printed)"

# --- 5. verify the command resolves --------------------------------------------
Write-Step 5 5 "Verifying the 'catcode' command"
Write-Progress -Activity "CatCode CLI $Version" -Status "Checking PATH resolution" -PercentComplete 95
$resolved = Get-Command catcode -ErrorAction SilentlyContinue
if ($resolved) {
    Write-Ok "catcode -> $($resolved.Source)"
} else {
    Write-Host "  [..] 'catcode' will resolve in NEW terminals (current session PATH updated too)"
}
Write-Progress -Activity "CatCode CLI $Version" -Completed

Write-Host ""
Write-Host "  /\__/\   Done!" -ForegroundColor Magenta
Write-Host " ( o.o )"
Write-Host '  > ^ <'
Write-Host ""
Write-Host "Open a NEW terminal, cd to any project folder, and run:"
Write-Host "  catcode"
Write-Host "First launch opens provider setup. The cat is watching."
