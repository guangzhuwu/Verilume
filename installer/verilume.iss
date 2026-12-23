; Inno Setup script for the optional Verilume installer.
; Build: ISCC.exe /DSourceExe=path\to\verilume.exe installer\verilume.iss
; The portable verilume.exe works without installing; the installer adds Start menu
; shortcuts and "Open with" / Explorer context-menu entries.

#ifndef SourceExe
  #define SourceExe "..\target\release\verilume.exe"
#endif
; The command-line tools, built next to verilume.exe.
#define CliExe AddBackslash(ExtractFileDir(SourceExe)) + "verilume-cli.exe"
#define AppName "Verilume"
#define AppVersion "0.27.0"

[Setup]
AppId={{1771C94E-0953-4F2C-BD28-2397EC8902A8}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=Verilume contributors
AppPublisherURL=https://github.com/guangzhuwu/Verilume
AppSupportURL=https://github.com/guangzhuwu/Verilume/issues
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
OutputBaseFilename=verilume-{#AppVersion}-setup
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequiredOverridesAllowed=dialog
ChangesAssociations=yes
UninstallDisplayIcon={app}\verilume.exe
SetupIconFile=..\assets\verilume.ico

[Tasks]
Name: "desktopicon"; Description: "Create a desktop icon"; Flags: unchecked
Name: "contextmenu"; Description: "Add ""Open with Verilume"" to the Explorer context menu for all files"

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "verilume.exe"; Flags: ignoreversion
Source: "{#CliExe}"; DestDir: "{app}"; DestName: "verilume-cli.exe"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\verilume.exe"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\verilume.exe"; Tasks: desktopicon

[Registry]
; "Open with" support
Root: HKA; Subkey: "Software\Classes\Applications\verilume.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\verilume.exe\shell\open\command"; ValueType: string; ValueData: """{app}\verilume.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\verilume.exe\SupportedTypes"; ValueType: string; ValueName: ".txt"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\verilume.exe\SupportedTypes"; ValueType: string; ValueName: ".log"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\verilume.exe\SupportedTypes"; ValueType: string; ValueName: ".csv"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\verilume.exe\SupportedTypes"; ValueType: string; ValueName: ".sql"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\verilume.exe\SupportedTypes"; ValueType: string; ValueName: ".json"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\verilume.exe\SupportedTypes"; ValueType: string; ValueName: ".session"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\.txt\OpenWithProgids"; ValueType: string; ValueName: "Applications\verilume.exe"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.log\OpenWithProgids"; ValueType: string; ValueName: "Applications\verilume.exe"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.csv\OpenWithProgids"; ValueType: string; ValueName: "Applications\verilume.exe"; ValueData: ""; Flags: uninsdeletevalue
; A .session file is not text to open but the project itself, so it belongs in "Open with" next to the formats the program reads.
Root: HKA; Subkey: "Software\Classes\.session\OpenWithProgids"; ValueType: string; ValueName: "Applications\verilume.exe"; ValueData: ""; Flags: uninsdeletevalue
; Explorer context menu for any file
Root: HKA; Subkey: "Software\Classes\*\shell\Verilume"; ValueType: string; ValueData: "Open with Verilume"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\*\shell\Verilume"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\verilume.exe"; Tasks: contextmenu
Root: HKA; Subkey: "Software\Classes\*\shell\Verilume\command"; ValueType: string; ValueData: """{app}\verilume.exe"" ""%1"""; Tasks: contextmenu

[Run]
Filename: "{app}\verilume.exe"; Description: "Launch {#AppName}"; Flags: nowait postinstall skipifsilent
; Verilume's updater runs this installer with /SILENT and, after "Restart now", /relaunch=1.
Filename: "{app}\verilume.exe"; Flags: nowait runasoriginaluser; Check: RelaunchAfterUpdate

[Code]
function RelaunchAfterUpdate: Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;
