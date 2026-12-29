; herder-ck's Windows installer, built with Inno Setup 6:
;
;   ISCC.exe /DAppVersion=1.0.0 /DStage=<folder with herder.exe, herder-ck.exe and web\> installer\herder-ck.iss
;
; scripts\windows-package.ps1 builds everything and runs this. It installs for the current user
; only (no administrator rights), into %LOCALAPPDATA%\Programs\herder-ck:
;   - herder.exe (the daemon and CLI), herder-ck.exe (window, tray icon, updates) and web\,
;   - a Start menu entry, and the tray icon at sign-in,
;   - daemon.toml with the web app's connection, when there is none,
;   - herder's background service (a Task Scheduler task), started at once.
; Updating runs the same installer silently; sessions and settings are kept, and uninstalling
; keeps them too.
;
; herder-ck is a modified version of herder (https://github.com/herder-sh/herder) by Tomas
; Achmedovas and contributors, under the Apache License 2.0.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef Stage
  #define Stage "..\target\herder-ck-stage"
#endif
#define Repo "https://github.com/CKarthikeshwar/herder"

[Setup]
AppId={{6B0E7C1E-4D7A-4C8B-9F0E-6E2B1C9A7D31}
AppName=herder-ck
AppVersion={#AppVersion}
AppVerName=herder-ck {#AppVersion}
AppPublisher=C. Karthikeshwar (based on herder by Tomas Achmedovas)
AppPublisherURL={#Repo}
AppSupportURL={#Repo}/issues
AppUpdatesURL={#Repo}/releases
AppCopyright=herder by Tomas Achmedovas and contributors; Windows port by C. Karthikeshwar. Apache-2.0.
DefaultDirName={localappdata}\Programs\herder-ck
DisableDirPage=yes
DefaultGroupName=herder-ck
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\target\installer
OutputBaseFilename=herder-ck-setup-{#AppVersion}
SetupIconFile=..\crates\herder-tray\assets\herder-ck.ico
UninstallDisplayIcon={app}\herder-ck.exe
UninstallDisplayName=herder-ck
LicenseFile=..\LICENSE
InfoBeforeFile=installer-intro.txt
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
CloseApplications=no
VersionInfoVersion={#AppVersion}
VersionInfoProductName=herder-ck
VersionInfoDescription=herder-ck setup

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "startup"; Description: "Start herder-ck when I sign in to Windows (keeps herder ready in the background, with its icon by the clock)"; GroupDescription: "Options:"; Flags: unchecked
Name: "desktop"; Description: "Add a desktop shortcut"; GroupDescription: "Options:"; Flags: unchecked

[Files]
Source: "{#Stage}\herder.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\herder-ck.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Stage}\web\*"; DestDir: "{app}\web"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\crates\herder-tray\assets\herder-ck.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\NOTICE"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion

[InstallDelete]
; The web app's files change names between versions.
Type: filesandordirs; Name: "{app}\web"
; Starting at sign-in turned off, also when an earlier install turned it on.
Type: files; Name: "{userstartup}\herder-ck.lnk"; Tasks: not startup

[Icons]
Name: "{userprograms}\herder-ck"; Filename: "{app}\herder-ck.exe"; IconFilename: "{app}\herder-ck.ico"; Comment: "Run and watch Claude Code sessions"
Name: "{userdesktop}\herder-ck"; Filename: "{app}\herder-ck.exe"; IconFilename: "{app}\herder-ck.ico"; Tasks: desktop
Name: "{userstartup}\herder-ck"; Filename: "{app}\herder-ck.exe"; Parameters: "--background"; IconFilename: "{app}\herder-ck.ico"; Tasks: startup

[Run]
; The background service, run from the new herder.exe; it starts herder at once.
Filename: "{app}\herder.exe"; Parameters: "service install"; StatusMsg: "Starting herder in the background…"; Flags: runhidden waituntilterminated
; The task stays, so opening herder-ck can start herder, but without starting at sign-in.
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -Command ""$t = Get-ScheduledTask -TaskName herder; $t.Triggers[0].Enabled = $false; Set-ScheduledTask -InputObject $t | Out-Null"""; Flags: runhidden waituntilterminated; Tasks: not startup
Filename: "{app}\herder-ck.exe"; Description: "Open herder-ck now"; Flags: postinstall nowait skipifsilent
; After a silent update: the tray icon again, without opening a window.
Filename: "{app}\herder-ck.exe"; Parameters: "--background"; Flags: nowait; Check: WizardSilent

[UninstallRun]
Filename: "{cmd}"; Parameters: "/c taskkill /IM herder-ck.exe /F"; Flags: runhidden; RunOnceId: "StopTray"
Filename: "{app}\herder.exe"; Parameters: "service uninstall"; Flags: runhidden waituntilterminated; RunOnceId: "StopService"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\web"
Type: files; Name: "{app}\herder.old*.exe"

[Code]
const
  ConfigHeader = '# herder-ck: the web app connects here, and only this computer reaches the daemon.';

{ Stops what runs from the folder being replaced: the tray icon, and herder's service. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{cmd}'), '/c taskkill /IM herder-ck.exe /F', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Exec(ExpandConstant('{cmd}'), '/c schtasks /End /TN herder', '', SW_HIDE, ewWaitUntilTerminated, Code);
  if FileExists(ExpandConstant('{app}\herder.exe')) then
    Exec(ExpandConstant('{cmd}'), '/c taskkill /F /FI "IMAGENAME eq herder.exe"', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(1500);
  Result := '';
end;

{ daemon.toml: created with the web app's connection, or given it when it has none. }
procedure WriteConfig();
var
  Dir, Path: String;
  Lines: TArrayOfString;
  Text: AnsiString;
  I: Integer;
  HasTunnel, HasListen: Boolean;
begin
  Dir := ExpandConstant('{%USERPROFILE}\.config\herder');
  Path := Dir + '\daemon.toml';
  ForceDirectories(Dir);
  if not FileExists(Path) then
  begin
    SaveStringToFile(Path, ConfigHeader + #13#10 +
      'tunnel = "127.0.0.1:7448"' + #13#10 +
      'listen = "127.0.0.1:7447"' + #13#10, False);
    exit;
  end;
  HasTunnel := False;
  HasListen := False;
  if LoadStringsFromFile(Path, Lines) then
    for I := 0 to GetArrayLength(Lines) - 1 do
    begin
      if Pos('tunnel', Trim(Lines[I])) = 1 then HasTunnel := True;
      if Pos('listen', Trim(Lines[I])) = 1 then HasListen := True;
    end;
  if HasTunnel then exit;
  { Keys at the top: TOML puts every key after a [table] in it. }
  LoadStringFromFile(Path, Text);
  Text := 'tunnel = "127.0.0.1:7448"' + #13#10 + Text;
  if not HasListen then
    Text := 'listen = "127.0.0.1:7447"' + #13#10 + Text;
  SaveStringToFile(Path, ConfigHeader + #13#10 + Text, False);
end;

function Found(Program_: String): Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{cmd}'), '/c where ' + Program_, '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
    WriteConfig();
end;

{ What else herder-ck needs, said once installing is done. }
procedure CurPageChanged(CurPageID: Integer);
var
  Missing: String;
begin
  if (CurPageID <> wpFinished) or WizardSilent then exit;
  Missing := '';
  if not Found('git') then
    Missing := Missing + #13#10 + '  - Git: https://git-scm.com/download/win  (or: winget install Git.Git)';
  if not Found('claude') then
    Missing := Missing + #13#10 + '  - Claude Code: https://docs.anthropic.com/en/docs/claude-code  (then run "claude" once to sign in)';
  if Missing <> '' then
    MsgBox('herder-ck is installed, but it also needs:' + Missing + #13#10 + #13#10 +
      'Install them, then click "Restart herder" on the herder-ck icon by the clock.', mbInformation, MB_OK);
end;
