# Says which libraries the programs in a folder need, and fails if one of them is
# the runtime of the compiler, which a new Windows does not have.
param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference = "Stop"
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$dumpbin = & $vswhere -latest -products * -find "VC\Tools\MSVC\**\bin\Hostx64\x64\dumpbin.exe" | Select-Object -Last 1
if (-not $dumpbin) { throw "dumpbin is not there" }
$programs = @(Get-ChildItem $Folder -Filter *.exe)
foreach ($name in "remoteanythingd", "remoteanything", "ractl", "remoteanything-mcp") {
    if ($programs.BaseName -notcontains $name) { throw "$name.exe is not there" }
}
$failed = 0
foreach ($program in $programs) {
    $needs = @(& $dumpbin /nologo /dependents $program.FullName | ForEach-Object { if ($_ -match '^\s+(\S+\.dll)\s*$') { $Matches[1] } })
    # Every program needs this one, so the list was read.
    if ($needs -notcontains "kernel32.dll") { throw "$($program.Name): cannot tell what it needs" }
    # MSVCRT.dll without a number belongs to Windows.
    $missing = @($needs -match '^(VCRUNTIME|MSVCP|MSVCR\d|CONCRT|VCOMP)')
    if ($missing) { $failed = 1 }
    "$(if ($missing) { 'FAIL' } else { 'ok  ' })  $($program.Name): $($needs -join ', ')"
}
exit $failed
