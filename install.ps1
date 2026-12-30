# SPDX-License-Identifier: GPL-2.0-only
# Copyright (c) 2026 KekkoTech Software
#
# Installs SPARK on Windows, from PowerShell or from the Command Prompt:
#   powershell -c "curl.exe -fsSL https://raw.githubusercontent.com/KekkoTech-Software/SPARK/main/install.ps1 | Out-String | iex"
# ASCII only: the encoding of the console changes from one computer to another.

& {
    $ErrorActionPreference = 'Stop'
    $base = if ($env:SPARK_BASE) { $env:SPARK_BASE } else { 'https://github.com/KekkoTech-Software/SPARK/releases/latest/download' }
    $file = 'spark-windows-x64.exe'
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\SPARK'
    $new = Join-Path $dir 'spark.download'
    New-Item -ItemType Directory -Force $dir | Out-Null

    Write-Host "`n  SPARK" -ForegroundColor Yellow -NoNewline
    Write-Host " Software Packages And Releases Keeper for KekkoTech`n"
    Write-Host "  > Downloading $file"
    curl.exe -fsSL --retry 3 -o $new "$base/$file"
    if ($LASTEXITCODE -ne 0) { throw 'download failed' }
    $sums = curl.exe -fsSL --retry 3 "$base/SHA256SUMS"
    if ($LASTEXITCODE -ne 0) { throw 'download failed' }
    $want = $sums | ForEach-Object { $hash, $name = $_ -split '\s+'; if ($name -eq $file) { $hash } }
    if (-not $want -or (Get-FileHash $new -Algorithm SHA256).Hash -ne $want) {
        Remove-Item $new
        throw 'wrong checksum, try again'
    }
    $exe = Join-Path $dir 'spark.exe'
    Move-Item -Force $new $exe
    Write-Host "  + $(& $exe --version) installed in $dir" -ForegroundColor Green

    # Through the registry and unexpanded: SetEnvironmentVariable would turn the
    # entries like %USERPROFILE% of PATH into fixed paths.
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    $path = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    if (($path -split ';') -notcontains $dir) {
        $key.SetValue('Path', ((@($path.TrimEnd(';'), $dir) -ne '') -join ';'), 'ExpandString')
        # A dummy variable, only to tell Windows that the environment changed.
        [Environment]::SetEnvironmentVariable('SPARK_NOTICE', '1', 'User')
        [Environment]::SetEnvironmentVariable('SPARK_NOTICE', $null, 'User')
    }
    $key.Close()
    if (($env:Path -split ';') -notcontains $dir) { $env:Path += ";$dir" }
    Write-Host "  + Open a new terminal, then: spark --help`n" -ForegroundColor Green
}
