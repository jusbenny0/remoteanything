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
function Rule { Get-NetFirewallRule -DisplayName RemoteAnything -ErrorAction SilentlyContinue }
function Entry { (Get-ItemProperty $run).PSObject.Properties["RemoteAnything"] }

foreach ($time in "installed", "updated") {
    $p = Start-Process $Setup "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG=setup.log" -Wait -PassThru
    if ($p.ExitCode -ne 0) { Get-Content setup.log -Tail 40 }
    Check "$time" ($p.ExitCode -eq 0)
    Check "the programs are there" ((Test-Path "$app\remoteanything.exe") -and (Test-Path "$app\remoteanythingd.exe"))
    Check "the entry in Start" (Test-Path $menu)
    Check "it starts at login" ((Entry).Value -eq "`"$app\remoteanything.exe`" --tray")
    $rule = @(Rule)
    Check "one rule, only for private networks" ($rule.Count -eq 1 -and $rule[0].Profile -eq "Private" -and $rule[0].Direction -eq "Inbound")
    $port = $rule[0] | Get-NetFirewallPortFilter
    Check "only for one port" ($port.Protocol -eq "TCP" -and $port.LocalPort -eq "9797")
    Check "only for the agent" (($rule[0] | Get-NetFirewallApplicationFilter).Program -eq "$app\remoteanythingd.exe")
}
Start-Process "$app\unins000.exe" "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART" -Wait
for ($i = 0; $i -lt 40 -and (Test-Path $app); $i++) { Start-Sleep -Milliseconds 500 }
Check "nothing stays after the removal" (-not (Test-Path $app) -and -not (Test-Path $menu) -and -not (Entry) -and -not (Rule))
Check "nothing runs any more" (-not (Get-Process remoteanything, remoteanythingd -ErrorAction SilentlyContinue))
if (Test-Path $app) { Get-ChildItem $app }
exit $script:failed
