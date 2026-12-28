; Inno Setup 6 script cho Vocalis (100% Offline Bilingual Voice Control)
; Build bang scripts\package.ps1 (ho tro bien the chuan, -FullOffline va -UiAccess).

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

#ifndef StagingDir
  #define StagingDir "..\dist\staging"
#endif

#ifndef OutputDir
  #define OutputDir "..\dist"
#endif

#ifdef FULL_OFFLINE
  #define InstallerBaseName "VocalisSetup-FullOffline"
#elifdef UIACCESS
  #define InstallerBaseName "VocalisSetup-UiAccess"
#else
  #define InstallerBaseName "VocalisSetup"
#endif

[Setup]
AppId={{8E7B42A1-4E53-4E21-9A36-5A9F4D3D2A19}}
AppName=Vocalis
AppVersion={#AppVersion}
AppVerName=Vocalis {#AppVersion}
AppPublisher=Vocalis Project
AppComments=Offline Bilingual (VI/EN) Assistive Technology Voice Control
DefaultDirName={autopf}\Vocalis
DefaultGroupName=Vocalis
AllowNoIcons=yes
LicenseFile=..\LICENSE
OutputDir={#OutputDir}
OutputBaseFilename={#InstallerBaseName}
SetupIconFile=..\assets\icons\app.ico
UninstallDisplayIcon={app}\vocalis.exe
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
#ifdef UIACCESS
PrivilegesRequired=admin
#else
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
#endif
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &Desktop shortcut for Vocalis"; GroupDescription: "Additional shortcuts:"
Name: "autostart"; Description: "Start Vocalis automatically when signing in to Windows"; GroupDescription: "Startup options:"; Flags: unchecked

[Files]
Source: "{#StagingDir}\vocalis.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\vocalis-settings.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\libvosk.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\libgcc_s_seh-1.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\libstdc++-6.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\libwinpthread-1.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\models\vosk\*"; DestDir: "{app}\models\vosk"; Flags: ignoreversion recursesubdirs createallsubdirs
#ifdef FULL_OFFLINE
Source: "{#StagingDir}\models\whisper\ggml-small-q5_1.bin"; DestDir: "{app}\models\whisper"; Flags: ignoreversion
#endif
Source: "{#StagingDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\THIRD_PARTY_LICENSES.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Vocalis"; Filename: "{app}\vocalis.exe"
Name: "{group}\Vocalis Settings"; Filename: "{app}\vocalis-settings.exe"
Name: "{group}\Uninstall Vocalis"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Vocalis"; Filename: "{app}\vocalis.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Vocalis"; ValueData: """{app}\vocalis.exe"""; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\vocalis.exe"; Description: "Launch Vocalis now"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ConfigDir: string;
  LocalDir: string;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    ConfigDir := ExpandConstant('{userappdata}\Vocalis');
    LocalDir := ExpandConstant('{localappdata}\Vocalis');
    if DirExists(ConfigDir) or DirExists(LocalDir) then
    begin
      if MsgBox(
        'Ban co muon xoa ca tep cau hinh (macro tuy chinh) va cac model Whisper da tai khong?' + #13#10 +
        'Do you also want to remove your Vocalis settings, custom macros, and downloaded Whisper models?',
        mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        if DirExists(ConfigDir) then
          DelTree(ConfigDir, True, True, True);
        if DirExists(LocalDir) then
          DelTree(LocalDir, True, True, True);
      end;
    end;
  end;
end;
