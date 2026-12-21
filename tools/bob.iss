[Setup]
AppId=io.github.bremsstrahlung-57.bob
AppName=Bob
AppVersion={#BobVersion}
AppPublisher=bremsstrahlung-57
AppPublisherURL=https://github.com/bremsstrahlung-57/bob
DefaultDirName={localappdata}\Programs\Bob
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
SetupIconFile=..\bob.ico
UninstallDisplayIcon={app}\Bob.exe
WizardStyle=modern
OutputDir=..\target\release
OutputBaseFilename=bob-v{#BobVersion}-windows-x86_64-setup

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\bob.exe"; DestDir: "{app}"; DestName: "Bob.exe"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Bob"; Filename: "{app}\Bob.exe"; WorkingDir: "{%USERPROFILE}"; Comment: "Bob file manager"
Name: "{userdesktop}\Bob"; Filename: "{app}\Bob.exe"; WorkingDir: "{%USERPROFILE}"; Tasks: desktopicon

[Run]
Filename: "{app}\Bob.exe"; WorkingDir: "{%USERPROFILE}"; Description: "{cm:LaunchProgram,Bob}"; Flags: nowait postinstall skipifsilent
