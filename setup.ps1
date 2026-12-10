<#
.SYNOPSIS
  Provisions the CatCode CLI factory-reset secret.

.DESCRIPTION
  Generates a random 24-character environment variable NAME and a random
  4-digit code, and stores the code under that name in the current user's
  environment (HKCU\Environment). The code is NOT written to the CatCode
  config file, and this script does not print the code — only the variable
  name is shown, so you can look up your own value when you need it.

  Re-running this script rotates the secret: any previously generated pair
  (24-char alphanumeric name + 4-digit value) is removed first.

  The app discovers the code by scanning environment variables by shape
  (24 alphanumeric chars + 4-digit value), so there is no fixed name to
  guess or echo. Processes started before this script runs (including
  already-open terminals) won't see the new variable until they are
  restarted; this script also sets it in the current session when run
  in your own shell.
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'

$alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789'.ToCharArray()

# Remove previously generated secrets (rotation).
$userVars = [Environment]::GetEnvironmentVariables('User')
foreach ($key in @($userVars.Keys)) {
    $value = "$($userVars[$key])"
    if ($key.Length -eq 24 -and $key -match '^[A-Za-z0-9]{24}$' -and $value -match '^\d{4}$') {
        [Environment]::SetEnvironmentVariable($key, $null, 'User')
        if (Test-Path "Env:$key") { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    }
}

# Fresh random name (24 symbols) + fresh random 4-digit code.
do {
    $name = -join (1..24 | ForEach-Object { $alphabet | Get-Random })
} while (Test-Path "Env:$name")
$code = '{0:D4}' -f (Get-Random -Minimum 0 -Maximum 10000)

[Environment]::SetEnvironmentVariable($name, $code, 'User')
Set-Item -Path "Env:$name" -Value $code

Write-Host "Reset code stored in user environment variable: $name"
Write-Host "The code itself is not printed here. When you run /erase in CatCode CLI, enter your 4 digits."
Write-Host "Open a new terminal (or use this session) so the app can see the variable."
