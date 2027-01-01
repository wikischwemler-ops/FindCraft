; FindCraft - Installer (Inno Setup 6)
; Per-user installation without administrator rights.
; Build: tools\build_installer.bat

#ifndef AppVersion
  #define AppVersion "0.2.11"
#endif
#define AppName "FindCraft"
#define AppExe "findcraft.exe"

[Setup]
AppId={{B3F0A6D2-91C7-4E58-8D24-6F1E70C9A5B7}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=FindCraft
AppPublisherURL=https://github.com/wikischwemler-ops/FindCraft
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
UsePreviousTasks=yes
; Show all pages, even on an update
DisableWelcomePage=no
DisableDirPage=no
DisableProgramGroupPage=no
DisableReadyPage=no
DisableFinishedPage=no
AlwaysShowDirOnReadyPage=yes
AlwaysShowGroupOnReadyPage=yes
ShowLanguageDialog=yes
UsePreviousAppDir=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesEnvironment=yes
OutputDir=..\dist
OutputBaseFilename=FindCraft-Setup-{#AppVersion}
SetupIconFile=findcraft.ico
UninstallDisplayIcon={app}\findcraft.ico
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
WizardSizePercent=110
WizardImageFile=wizard-large-100.bmp,wizard-large-200.bmp
WizardSmallImageFile=wizard-small-100.bmp,wizard-small-200.bmp
WizardImageStretch=no
CloseApplications=yes
LicenseFile=..\LICENSE

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"; InfoBeforeFile: "info-en.txt"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"; InfoBeforeFile: "info-de.txt"

[Messages]
en.WelcomeLabel2=This will install [name/ver] on your computer.%n%nFindCraft finds files on folders and whole drives very fast: by name with wildcards or regular expressions, and by the text inside the files.%n%nIt is recommended that you close other applications before continuing.
de.WelcomeLabel2=Dieser Assistent installiert [name/ver] auf Ihrem Computer.%n%nFindCraft findet Dateien in Ordnern und auf ganzen Laufwerken sehr schnell: nach Namen mit Platzhaltern oder regulären Ausdrücken und nach dem Text in den Dateien.%n%nSchließen Sie am besten alle anderen Anwendungen, bevor Sie fortfahren.

[CustomMessages]
en.TaskOptions=Options:
de.TaskOptions=Optionen:
en.TaskPath=Add FindCraft to the PATH of your user (command findc)
de.TaskPath=FindCraft zum PATH Ihres Benutzers hinzufügen (Befehl findc)
en.TaskAutostart=Start FindCraft with Windows
de.TaskAutostart=FindCraft mit Windows starten

en.TaskMenu="Search with FindCraft" when right-clicking folders and drives
de.TaskMenu="Mit FindCraft durchsuchen" beim Rechtsklick auf Ordner und Laufwerke
en.MenuText=Search with FindCraft
de.MenuText=Mit FindCraft durchsuchen
en.HowTitle=How it works
de.HowTitle=So funktioniert's
en.HowSub=FindCraft in four steps
de.HowSub=FindCraft in vier Schritten

[Tasks]
Name: "contextmenu"; Description: "{cm:TaskMenu}"; GroupDescription: "Windows Explorer:"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "autostart"; Description: "{cm:TaskAutostart}"; GroupDescription: "{cm:TaskOptions}"; Flags: unchecked
Name: "addpath"; Description: "{cm:TaskPath}"; GroupDescription: "{cm:TaskOptions}"; Flags: unchecked

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\findc.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "findcraft.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "wikihub.json"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "howto\*.bmp"; Flags: dontcopy

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\findcraft.ico"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\findcraft.ico"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\Directory\shell\FindCraft"; ValueType: string; ValueData: "{cm:MenuText}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\FindCraft"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#AppExe},0"; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\FindCraft\command"; ValueType: string; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\FindCraft"; ValueType: none; Flags: deletekey; Tasks: not contextmenu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\FindCraft"; ValueType: string; ValueData: "{cm:MenuText}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\FindCraft"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#AppExe},0"; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\FindCraft\command"; ValueType: string; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\FindCraft"; ValueType: none; Flags: deletekey; Tasks: not contextmenu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\FindCraft"; ValueType: string; ValueData: "{cm:MenuText}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\FindCraft"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#AppExe},0"; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\FindCraft\command"; ValueType: string; ValueData: """{app}\{#AppExe}"" ""%V"""; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\FindCraft"; ValueType: none; Flags: deletekey; Tasks: not contextmenu
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "FindCraft"; ValueData: """{app}\{#AppExe}"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
; Update started from FindCraft ("Install now", silent): start the new version afterwards.
Filename: "{app}\{#AppExe}"; Flags: nowait; Check: WizardSilent

[Code]
const
  EnvKey = 'Environment';
  FrameCount = 40;
  FramesPerStep = 10;
  FrameMs = 110;
  HoldTicks = 18;   { the last frame of each step stays for about 2 seconds }

var
  HowPage: TWizardPage;
  HowImage: TBitmapImage;
  Frame, Hold: Integer;
  TimerId: LongWord;

function SetTimer(hWnd, nIDEvent, uElapse, lpTimerFunc: LongWord): LongWord;
  external 'SetTimer@user32.dll stdcall';
function KillTimer(hWnd, nIDEvent: LongWord): BOOL;
  external 'KillTimer@user32.dll stdcall';

function FrameFile(N: Integer): String;
begin
  Result := ActiveLanguage + Format('-%.3d.bmp', [N]);
end;

procedure ShowFrame;
begin
  HowImage.Bitmap.LoadFromFile(ExpandConstant('{tmp}\') + FrameFile(Frame));
end;

procedure OnTick(Wnd, Msg, IdEvent, Time: LongWord);
begin
  if ((Frame + 1) mod FramesPerStep = 0) and (Hold < HoldTicks) then
  begin
    Hold := Hold + 1;
    Exit;
  end;
  Hold := 0;
  Frame := (Frame + 1) mod FrameCount;
  ShowFrame;
end;

procedure StopAnimation;
begin
  if TimerId <> 0 then
  begin
    KillTimer(0, TimerId);
    TimerId := 0;
  end;
end;

procedure InitializeWizard;
var
  I, W, H: Integer;
begin
  for I := 0 to FrameCount - 1 do
    ExtractTemporaryFile(FrameFile(I));
  HowPage := CreateCustomPage(wpInfoBefore, CustomMessage('HowTitle'), CustomMessage('HowSub'));
  HowImage := TBitmapImage.Create(HowPage);
  HowImage.Parent := HowPage.Surface;
  W := HowPage.SurfaceWidth;
  H := W * 500 div 960;
  if H > HowPage.SurfaceHeight then
  begin
    H := HowPage.SurfaceHeight;
    W := H * 960 div 500;
  end;
  HowImage.SetBounds((HowPage.SurfaceWidth - W) div 2, 0, W, H);
  HowImage.Stretch := True;
  ShowFrame;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = HowPage.ID then
  begin
    Frame := 0;
    Hold := 0;
    ShowFrame;
    if TimerId = 0 then
      TimerId := SetTimer(0, 0, FrameMs, CreateCallback(@OnTick));
  end
  else
    StopAnimation;
end;

procedure DeinitializeSetup;
begin
  StopAnimation;
end;

function PathContains(const Dir: String): Boolean;
var
  Path: String;
begin
  Result := False;
  if RegQueryStringValue(HKCU, EnvKey, 'Path', Path) then
    Result := Pos(';' + Lowercase(Dir) + ';', ';' + Lowercase(Path) + ';') > 0;
end;

procedure AddToPath(const Dir: String);
var
  Path: String;
begin
  if PathContains(Dir) then Exit;
  if not RegQueryStringValue(HKCU, EnvKey, 'Path', Path) then Path := '';
  if (Path <> '') and (Copy(Path, Length(Path), 1) <> ';') then Path := Path + ';';
  RegWriteExpandStringValue(HKCU, EnvKey, 'Path', Path + Dir);
end;

procedure RemoveFromPath(const Dir: String);
var
  Path: String;
  P: Integer;
begin
  if not RegQueryStringValue(HKCU, EnvKey, 'Path', Path) then Exit;
  Path := ';' + Path + ';';
  P := Pos(';' + Lowercase(Dir) + ';', Lowercase(Path));
  if P = 0 then Exit;
  Delete(Path, P, Length(Dir) + 1);
  Path := Copy(Path, 2, Length(Path) - 2);
  RegWriteExpandStringValue(HKCU, EnvKey, 'Path', Path);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    if WizardIsTaskSelected('addpath') then
      AddToPath(ExpandConstant('{app}'))
    else
      RemoveFromPath(ExpandConstant('{app}'));
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveFromPath(ExpandConstant('{app}'));
end;
