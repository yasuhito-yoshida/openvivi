#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\target\release"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
AppId={{D074C7D1-A412-4A15-9992-462F6912D167}
AppName=OpenViVi
AppVersion={#AppVersion}
AppPublisher=OpenViVi contributors
DefaultDirName={localappdata}\Programs\OpenViVi
DefaultGroupName=OpenViVi
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=OpenViVi-{#AppVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\openvivi.exe
CloseApplications=force
RestartApplications=no

[Tasks]
Name: "desktopicon"; Description: "デスクトップにショートカットを作成する"; GroupDescription: "追加のショートカット:"; Flags: unchecked

[Files]
Source: "{#SourceDir}\openvivi.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\OpenViVi"; Filename: "{app}\openvivi.exe"
Name: "{autodesktop}\OpenViVi"; Filename: "{app}\openvivi.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\openvivi.exe"; Description: "OpenViViを起動する"; Flags: postinstall nowait skipifsilent
