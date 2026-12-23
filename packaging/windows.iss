; The Windows installer, for the user alone and without administrator rights. Built by scripts/package.sh.
[Setup]
AppId=io.github.fahathshaik.penguin-notes
AppName=Penguin Notes
AppVersion={#Version}
AppPublisher=FahathShaik
AppPublisherURL=https://github.com/FahathShaik/penguin-notes
DefaultDirName={autopf}\Penguin Notes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\assets\penguin.ico
UninstallDisplayIcon={app}\penguin-notes.exe
WizardStyle=modern
SourceDir=.
OutputDir=..\dist
OutputBaseFilename=penguin-notes-{#Version}-windows-x64-setup

[Files]
Source: "..\target\release\penguin-notes.exe"; DestDir: "{app}"
Source: "..\dist\LICENSES.txt"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\Penguin Notes"; Filename: "{app}\penguin-notes.exe"

[Run]
Filename: "{app}\penguin-notes.exe"; Description: "Open Penguin Notes"; Flags: nowait postinstall skipifsilent
; An update from inside the app opens the new version.
Filename: "{app}\penguin-notes.exe"; Flags: nowait; Check: Reopen

[Code]
function Reopen: Boolean;
begin
  Result := ExpandConstant('{param:REOPEN|0}') = '1';
end;
