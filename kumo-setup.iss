[Setup]
AppName=Kumo app
AppPublisher=Kumo
AppVersion=1.0.0
DefaultDirName={autopf}\Kumo app
DefaultGroupName=Kumo app
OutputBaseFilename=KumoApp-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=apps\app\icons\nsis\installerIcon.ico
WizardImageFile=apps\app\icons\nsis\sidebarImage.bmp
WizardSmallImageFile=apps\app\icons\nsis\headerImage.bmp
PrivilegesRequired=lowest
OutputDir=.

[Files]
Source: "target\x86_64-pc-windows-msvc\release\KumoApp.exe"; DestDir: "{app}"; DestName: "Kumo app.exe"; Flags: ignoreversion

[Icons]
Name: "{group}\Kumo app"; Filename: "{app}\Kumo app.exe"; IconFilename: "{app}\Kumo app.exe"
Name: "{autodesktop}\Kumo app"; Filename: "{app}\Kumo app.exe"; IconFilename: "{app}\Kumo app.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Run]
Filename: "{app}\Kumo app.exe"; Description: "{cm:LaunchProgram,Kumo app}"; Flags: nowait postinstall skipifsilent
