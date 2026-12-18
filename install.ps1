# Installs the piq command on Windows:
#
#   irm https://raw.githubusercontent.com/djgrant/piq/main/install.ps1 | iex
#
# PIQ_VERSION      The version to install, such as 1.0.0. Default: the latest
# PIQ_INSTALL_DIR  Where to put the command. Default: %LOCALAPPDATA%\piq\bin

& {
  $ErrorActionPreference = 'Stop'
  # Windows PowerShell downloads many times slower while it shows progress
  $ProgressPreference = 'SilentlyContinue'

  # There is no Arm build, but Windows on Arm runs this one
  if (-not [Environment]::Is64BitOperatingSystem) { throw 'piq needs 64-bit Windows' }

  $releases = 'https://github.com/djgrant/piq/releases'
  $url = if ($env:PIQ_VERSION) { "$releases/download/v$($env:PIQ_VERSION -replace '^v')" } else { "$releases/latest/download" }
  # For tests
  if ($env:PIQ_DOWNLOAD_URL) { $url = $env:PIQ_DOWNLOAD_URL }
  $dir = if ($env:PIQ_INSTALL_DIR) { $env:PIQ_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'piq\bin' }
  $archive = 'piq-win32-x64.tar.gz'

  $tmp = Join-Path ([IO.Path]::GetTempPath()) "piq-$([Guid]::NewGuid())"
  New-Item -ItemType Directory $tmp | Out-Null
  try {
    Invoke-WebRequest -UseBasicParsing "$url/$archive" -OutFile "$tmp\$archive"
    Invoke-WebRequest -UseBasicParsing "$url/checksums.txt" -OutFile "$tmp\checksums.txt"
    $line = Get-Content "$tmp\checksums.txt" | Where-Object { $_.EndsWith("  $archive") }
    # Get-FileHash is missing when PowerShell 7 starts Windows PowerShell
    $sha256 = [Security.Cryptography.SHA256]::Create()
    $actual = [BitConverter]::ToString($sha256.ComputeHash([IO.File]::ReadAllBytes("$tmp\$archive"))) -replace '-'
    if (-not $line -or ($line -split ' ')[0] -ne $actual) { throw 'The download is damaged: its checksum is wrong' }

    # Windows has its own tar. Another one on the PATH may not accept C:
    & "$env:SystemRoot\System32\tar.exe" -xzf "$tmp\$archive" -C $tmp
    if ($LASTEXITCODE) { throw 'Cannot unpack the download' }
    New-Item -ItemType Directory -Force $dir | Out-Null
    Move-Item -Force "$tmp\piq.exe" "$dir\piq.exe"
  } finally {
    Remove-Item -Recurse -Force $tmp
  }

  Write-Output "Installed piq $(& "$dir\piq.exe" --version) to $dir\piq.exe"
  # An install to a chosen directory leaves the PATH alone
  $path = [Environment]::GetEnvironmentVariable('Path', 'User')
  if (-not $env:PIQ_INSTALL_DIR -and ($path -split ';') -notcontains $dir) {
    [Environment]::SetEnvironmentVariable('Path', "$dir;$path", 'User')
    Write-Output 'Added it to your PATH. Open a new terminal to use it'
  }
}
