#ifndef AppVersion
  #error AppVersion must be supplied by build-installers.ps1
#endif
#ifndef Arch
  #error Arch must be x64 or arm64
#endif
#if Arch == "x64"
  #define Target "x86_64-pc-windows-msvc"
  #define AllowedArchitecture "x64os"
#elif Arch == "arm64"
  #define Target "aarch64-pc-windows-msvc"
  #define AllowedArchitecture "arm64"
#else
  #error Unsupported architecture
#endif
#ifndef PackageId
  #define PackageId "OLEDSaverRust"
#endif
#ifndef ShortcutName
  #define ShortcutName "OLED Saver (Rust)"
#endif

[Setup]
AppId={#PackageId}
AppName=OLED Saver (Rust)
AppVersion={#AppVersion}
AppPublisher=OLED Saver
UninstallDisplayName=OLED Saver (Rust)
UninstallDisplayIcon={app}\app.ico
DefaultDirName={localappdata}\Programs\OLED Saver Rust
PrivilegesRequired=lowest
ArchitecturesAllowed={#AllowedArchitecture}
ArchitecturesInstallIn64BitMode={#AllowedArchitecture}
MinVersion=10.0.17763
DisableProgramGroupPage=yes
WizardStyle=modern
SetupIconFile=..\app.ico
OutputDir=..\dist
OutputBaseFilename=OLEDSaverRust-Setup-{#Arch}-{#AppVersion}
Compression=lzma2
SolidCompression=yes
AppMutex=Local\OLEDSaverRust-74A831E0-6D18-4FBE-B526-B817A32F9C01
CloseApplications=yes
RestartApplications=no

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\target\{#Target}\release\OLEDSaver.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\app.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#ShortcutName}"; Filename: "{app}\OLEDSaver.exe"; WorkingDir: "{app}"; IconFilename: "{app}\app.ico"; AppUserModelID: "OLEDSaver.Rust"
Name: "{autodesktop}\{#ShortcutName}"; Filename: "{app}\OLEDSaver.exe"; WorkingDir: "{app}"; IconFilename: "{app}\app.ico"; AppUserModelID: "OLEDSaver.Rust"; Tasks: desktopicon

[Run]
Filename: "{app}\OLEDSaver.exe"; Description: "Launch OLED Saver (Rust)"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  StartupCommand: String;
  InstalledCommand: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    InstalledCommand := '"' + ExpandConstant('{app}\OLEDSaver.exe') + '"';
    if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run',
      'OLEDSaverRust', StartupCommand) then
      if Pos(Lowercase(InstalledCommand), Lowercase(StartupCommand)) = 1 then
        RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run',
          'OLEDSaverRust');
  end;
end;
