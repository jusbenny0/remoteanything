; RemoteAnything-Setup.exe, made with Inno Setup 6:
;
;   ISCC /DVersion=0.3.1 /DBin=DIR_WITH_THE_PROGRAMS packaging\windows\setup.iss
;
; Installs for the current user, without the administrator. Only the rule of the
; firewall needs that, so Windows asks once, for netsh and not for this file.

#ifndef Version
  #error Name the version: /DVersion=0.3.1
#endif
#ifndef Bin
  #define Bin "..\..\target\release"
#endif

[Setup]
AppId={{6B3E1D0C-52B7-4E0B-9C55-7F1B4A0E9797}
AppName=RemoteAnything
AppVersion={#Version}
AppVerName=RemoteAnything {#Version}
AppPublisher=RemoteAnything
AppPublisherURL=https://github.com/jusbenny0/remoteanything
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
DefaultDirName={localappdata}\Programs\RemoteAnything
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
DisableWelcomePage=yes
WizardStyle=modern
SetupIconFile=remoteanything.ico
UninstallDisplayIcon={app}\remoteanything.exe
UninstallDisplayName=RemoteAnything
OutputBaseFilename=RemoteAnything-Setup
OutputDir=..\..\target\release-files
Compression=lzma2
SolidCompression=yes
; The programs are ended by themselves, see PrepareToInstall.
CloseApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "cs"; MessagesFile: "compiler:Languages\Czech.isl"

[CustomMessages]
en.FirewallTitle=Let your phone connect at home
en.FirewallText=Click Next. When Windows asks about Network Command Shell, click Yes to let phones connect in networks you have marked as home.
en.FirewallRefused=RemoteAnything will install, but your phone may be unable to connect. At home, open this installer again and click Yes when Windows asks.
en.RemoveData=Also delete the paired phones, your remotes and the settings?
en.RemoveRule=The rule in the firewall stays, because Windows was not allowed to delete it. It is called RemoteAnything.
cs.FirewallTitle=Připoj telefon doma
cs.FirewallText=Klikni na Další. Až se Windows zeptá na povolení pro síťový příkazový program, klikni na Ano. Telefon se pak může připojit v sítích, které jsi označil jako domácí.
cs.FirewallRefused=RemoteAnything se nainstaluje, ale telefon se možná nepřipojí. Doma spusť instalaci znovu a na otázku Windows klikni na Ano.
cs.RemoveData=Smazat i spárované telefony, vlastní ovladače a nastavení?
cs.RemoveRule=Pravidlo v bráně firewall zůstalo, protože ho Windows nedostal povoleno smazat. Jmenuje se RemoteAnything.

[Files]
Source: "{#Bin}\remoteanythingd.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\remoteanything.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Bin}\ractl.exe"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#Bin}\remoteanything-mcp.exe"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"

[Icons]
; The name lets notifications come from RemoteAnything.
Name: "{userprograms}\RemoteAnything"; Filename: "{app}\remoteanything.exe"; AppUserModelID: "RemoteAnything"

[Registry]
; The icon next to the clock starts the agent.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "RemoteAnything"; ValueData: """{app}\remoteanything.exe"" --tray"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\remoteanything.exe"; Parameters: "--tray"; Flags: nowait
Filename: "{app}\remoteanything.exe"; Description: "{cm:LaunchProgram,RemoteAnything}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\remoteanything.exe"; Parameters: "--quit"; Flags: runhidden; RunOnceId: "Quit"

[Code]
const
  Rules = 'SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules';

function Netsh(Verb, Arguments: String): Boolean;
var
  Code: Integer;
begin
  Result := ShellExec(Verb, ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall ' + Arguments,
    '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

// Rules are for the whole computer, so another person may have one of the same
// name, for the agent in their own folder.
function Rule(Folder: String): String;
begin
  Result := 'name="RemoteAnything" program="' + Folder + '\remoteanythingd.exe"';
end;

// Reading needs no administrator, so an update asks nothing. netsh does not look
// for a program, and what it prints depends on the language.
function RuleExists(Folder: String): Boolean;
var
  Names: TArrayOfString;
  Text: String;
  I: Integer;
begin
  Result := False;
  if not RegGetValueNames(HKLM64, Rules, Names) then
    Exit;
  for I := 0 to GetArrayLength(Names) - 1 do
    if RegQueryStringValue(HKLM64, Rules, Names[I], Text) and (Pos('|Name=RemoteAnything|', Text) > 0) and
      (Pos(Lowercase('|App=' + Folder + '\remoteanythingd.exe|'), Lowercase(Text)) > 0) then
      Result := True;
end;

procedure InitializeWizard;
begin
  if not RuleExists(WizardDirValue) then
    CreateOutputMsgPage(wpWelcome, ExpandConstant('{cm:FirewallTitle}'), '', ExpandConstant('{cm:FirewallText}'));
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  if FileExists(ExpandConstant('{app}\remoteanything.exe')) then
    Exec(ExpandConstant('{app}\remoteanything.exe'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := '';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  // Before the agent starts, or Windows would show a question of its own.
  if (CurStep = ssInstall) and not RuleExists(ExpandConstant('{app}')) then
    if not Netsh('runas', 'add rule ' + Rule(ExpandConstant('{app}')) +
      ' dir=in action=allow profile=private protocol=TCP localport=9797') then
      SuppressibleMsgBox(ExpandConstant('{cm:FirewallRefused}'), mbInformation, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep <> usPostUninstall then
    Exit;
  if RuleExists(ExpandConstant('{app}')) and not Netsh('runas', 'delete rule ' + Rule(ExpandConstant('{app}'))) then
    SuppressibleMsgBox(ExpandConstant('{cm:RemoveRule}'), mbInformation, MB_OK, IDOK);
  // Kept when nobody is there to answer.
  if DirExists(ExpandConstant('{localappdata}\RemoteAnything')) then
    if SuppressibleMsgBox(ExpandConstant('{cm:RemoveData}'), mbConfirmation, MB_YESNO, IDNO) = IDYES then
      DelTree(ExpandConstant('{localappdata}\RemoteAnything'), True, True, True);
end;
