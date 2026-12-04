; Inno Setup script for Errol. Build with:
;   iscc /DAppVersion=0.1.0 packaging\windows\errol.iss
; Expects target\release\errol.exe to exist. Output: dist\Errol-<version>-setup.exe

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6B0B3F0E-7E1D-4C58-9A53-5D0E7A1C2F41}
AppName=Errol
AppVersion={#AppVersion}
AppPublisher=Errol
DefaultDirName={autopf}\Errol
DefaultGroupName=Errol
UninstallDisplayIcon={app}\errol.exe
SetupIconFile=..\..\assets\errol.ico
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist
OutputBaseFilename=Errol-{#AppVersion}-setup
Compression=lzma2
SolidCompression=yes
; All-users install: needs administrator rights, installs under Program Files.
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
ChangesAssociations=yes

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; Flags: unchecked
Name: "assoc"; Description: "Offer Errol in the ""Open with"" list for .errol.json diagrams"

[Files]
Source: "..\..\target\release\errol.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Errol"; Filename: "{app}\errol.exe"
Name: "{group}\Uninstall Errol"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Errol"; Filename: "{app}\errol.exe"; Tasks: desktopicon

; Windows keys associations on the last extension, so ".errol.json" is just ".json".
; Registering a default handler would take over every JSON file, so Errol is only
; added to the "Open with" list and gets its own type name and icon.
[Registry]
Root: HKLM; Subkey: "Software\Classes\Errol.Diagram"; ValueType: string; ValueData: "Errol diagram"; Flags: uninsdeletekey; Tasks: assoc
Root: HKLM; Subkey: "Software\Classes\Errol.Diagram\DefaultIcon"; ValueType: string; ValueData: "{app}\errol.exe,0"; Tasks: assoc
Root: HKLM; Subkey: "Software\Classes\Errol.Diagram\shell\open\command"; ValueType: string; ValueData: """{app}\errol.exe"" ""%1"""; Tasks: assoc
Root: HKLM; Subkey: "Software\Classes\.json\OpenWithProgids"; ValueType: string; ValueName: "Errol.Diagram"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assoc
Root: HKLM; Subkey: "Software\Classes\Applications\errol.exe\shell\open\command"; ValueType: string; ValueData: """{app}\errol.exe"" ""%1"""; Flags: uninsdeletekey; Tasks: assoc

[Run]
Filename: "{app}\errol.exe"; Description: "Launch Errol"; Flags: nowait postinstall skipifsilent
