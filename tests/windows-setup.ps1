# Installs and removes RemoteAnything-Setup.exe without questions, on a computer
# that is thrown away afterwards. There the administrator is not asked for.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = "Stop"
$app = "$env:LOCALAPPDATA\Programs\RemoteAnything"
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\RemoteAnything.lnk"
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$script:failed = 0
function Check($what, [bool]$ok) {
    if ($ok) { "ok    $what" } else { "FAIL  $what"; $script:failed = 1 }
}
# Not -Wait, which also waits for the icon that the installer starts and that stays.
function Run($file, $arguments) {
    $p = Start-Process $file $arguments -PassThru
    $null = $p.Handle
    if (-not $p.WaitForExit(120000)) { $p.Kill(); return -1 }
    $p.ExitCode
}
function Rules { Get-NetFirewallRule -DisplayName RemoteAnything -ErrorAction SilentlyContinue }
$other = "C:\Users\Other\AppData\Local\Programs\RemoteAnything\remoteanythingd.exe"
# One that is deleted right now has no program any more.
function Rule { Rules | Where-Object { ($_ | Get-NetFirewallApplicationFilter -ErrorAction SilentlyContinue).Program -ne $other } }
function Entry { (Get-ItemProperty $run).PSObject.Properties["RemoteAnything"] }

# Another person of this computer has a rule of the same name.
$null = New-NetFirewallRule -DisplayName RemoteAnything -Direction Inbound -Action Allow -Profile Private -Protocol TCP -LocalPort 9797 -Program $other
foreach ($time in "installed", "updated") {
    $code = Run $Setup "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG=setup.log"
    if ($code -ne 0) { Get-Content setup.log -Tail 40 }
    Check "$time" ($code -eq 0)
    Check "the programs are there" ((Test-Path "$app\remoteanything.exe") -and (Test-Path "$app\remoteanythingd.exe"))
    Check "the entry in Start" (Test-Path $menu)
    Check "it starts at login" ((Entry).Value -eq "`"$app\remoteanything.exe`" --tray")
    $rule = @(Rule)
    Check "one rule, only for private networks" ($rule.Count -eq 1 -and $rule[0].Profile -eq "Private" -and $rule[0].Direction -eq "Inbound")
    $port = $rule[0] | Get-NetFirewallPortFilter
    Check "only for one port" ($port.Protocol -eq "TCP" -and $port.LocalPort -eq "9797")
    Check "only for the agent" (($rule[0] | Get-NetFirewallApplicationFilter).Program -eq "$app\remoteanythingd.exe")
}
& "$PSScriptRoot\windows-runtime.ps1" -Folder $app
Check "nothing has to be installed besides" ($LASTEXITCODE -eq 0)
$null = Run "$app\unins000.exe" "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART"
# The first program ends early, and its copy deletes the rule last.
for ($i = 0; $i -lt 40 -and ((Test-Path $app) -or (Rule)); $i++) { Start-Sleep -Milliseconds 500 }
Check "the programs are gone" (-not (Test-Path $app))
Check "the entry in Start too" (-not (Test-Path $menu))
Check "and the start at login" (-not (Entry))
Check "and the rule" (-not (Rule))
Check "but not that of another person" (@(Rules).Count -eq 1)
Check "nothing runs any more" (-not (Get-Process remoteanything, remoteanythingd -ErrorAction SilentlyContinue))
if (Test-Path $app) { Get-ChildItem $app }
exit $script:failed
