#ifndef MyAppVersion
  #define MyAppVersion "0.1.1"
#endif

[Setup]
AppId={{8E9D2F1A-6B4C-4F92-9A1D-3C7E5B8A2D41}
AppName=CraftDrop
AppVersion={#MyAppVersion}
AppPublisher=hzkucuk
AppPublisherURL=https://github.com/hzkucuk/craftdrop
AppSupportURL=https://github.com/hzkucuk/craftdrop/issues
DefaultDirName={localappdata}\CraftDrop
DefaultGroupName=CraftDrop
PrivilegesRequired=lowest
OutputDir=..\..\dist
OutputBaseFilename=CraftDrop-Setup-{#MyAppVersion}-x86_64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\icon\craftdrop.ico
UninstallDisplayIcon={app}\craftdrop.exe

[Languages]
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "..\..\target\release\craftdrop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\CraftDrop"; Filename: "{app}\craftdrop.exe"
Name: "{usersendto}\CraftDrop (MailCraft)"; Filename: "{app}\craftdrop.exe"; Comment: "MailCraft Klasörüne Aktar (Çoklu Dosya)"

[Registry]
; Right-click menu CraftDrop → account → folder. CraftDrop fills its "shell"
; subkey from MailCraft's folder list when it runs; the old single-command
; entry of earlier versions is removed here.
Root: HKCU; Subkey: "Software\Classes\*\shell\CraftDrop\command"; Flags: deletekey
Root: HKCU; Subkey: "Software\Classes\*\shell\CraftDrop"; ValueType: none; ValueName: ""; Flags: deletevalue uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\*\shell\CraftDrop"; ValueType: string; ValueName: "MUIVerb"; ValueData: "CraftDrop"
Root: HKCU; Subkey: "Software\Classes\*\shell\CraftDrop"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\craftdrop.exe,0"
Root: HKCU; Subkey: "Software\Classes\*\shell\CraftDrop"; ValueType: string; ValueName: "SubCommands"; ValueData: ""

[Run]
Filename: "{app}\craftdrop.exe"; Description: "CraftDrop'u başlat (MailCraft bağlantısını kontrol et)"; Flags: nowait postinstall skipifsilent
