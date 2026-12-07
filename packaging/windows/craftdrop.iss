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
Root: HKCU; Subkey: "Software\Classes\*\shell\CraftDrop"; ValueType: string; ValueData: "CraftDrop — MailCraft Klasörüne Aktar"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\*\shell\CraftDrop\command"; ValueType: string; ValueData: """{app}\craftdrop.exe"" ""%1"""

[Run]
Filename: "{app}\craftdrop.exe"; Description: "CraftDrop'u başlat (MailCraft bağlantısını kontrol et)"; Flags: nowait postinstall skipifsilent
