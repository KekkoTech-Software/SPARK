# SPDX-License-Identifier: GPL-2.0-only
# Copyright (c) 2026-2027 KekkoTech Software
#
# Installs SPARK and SPARK GUI on Windows, from PowerShell or from the Command Prompt:
#   powershell -c "curl.exe -fsSL https://raw.githubusercontent.com/KekkoTech-Software/SPARK/main/install-gui.ps1 | Out-String | iex"
# ASCII only: the encoding of the console changes from one computer to another.

& {
    $ErrorActionPreference = 'Stop'
    $installUrl = if ($env:SPARK_INSTALL_URL) { $env:SPARK_INSTALL_URL } else { 'https://raw.githubusercontent.com/KekkoTech-Software/SPARK/main/install.ps1' }

    function Find-Spark {
        $localExe = Join-Path $env:LOCALAPPDATA 'Programs\SPARK\spark.exe'
        if (Test-Path -LiteralPath $localExe) { return $localExe }
        $cmd = Get-Command spark -ErrorAction SilentlyContinue
        if ($cmd) { return $cmd.Source }
        return $null
    }

    $exe = Find-Spark
    if (-not $exe) {
        Write-Host '  > Installing SPARK CLI'
        $script = curl.exe -fsSL $installUrl | Out-String
        if ($LASTEXITCODE -ne 0 -or -not $script) { throw 'SPARK CLI download failed' }
        Invoke-Expression $script
        $exe = Find-Spark
        if (-not $exe) { throw 'SPARK CLI was installed, but could not be found' }
    } else {
        Write-Host "  + Found $(& $exe --version) at $exe" -ForegroundColor Green
    }

    Write-Host '  > Installing SPARK GUI'
    & $exe install spark-gui
    if ($LASTEXITCODE -ne 0) { throw 'SPARK GUI installation failed' }
    Write-Host "  + SPARK GUI is ready. To update later: spark update spark-gui`n" -ForegroundColor Green
}
