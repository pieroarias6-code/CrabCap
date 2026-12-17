#define AppVersion "0.1.0-beta.2"
[Setup]
AppId={{388625FC-94F9-4C41-AF48-781102AF88F7}
AppName=CrabCap
AppVersion={#AppVersion}
AppVerName=CrabCap {#AppVersion}
AppPublisher=CrabCap
DefaultDirName={localappdata}\Programs\CrabCap
DefaultGroupName=CrabCap
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
OutputDir=..\outputs
OutputBaseFilename=CrabCap-{#AppVersion}-Windows-x64-Setup
SetupIconFile=..\assets\CrabCap.ico
UninstallDisplayIcon={app}\CrabCap.exe
UninstallDisplayName=CrabCap
VersionInfoVersion=0.1.0.2
VersionInfoDescription=CrabCap para Windows
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes
DisableWelcomePage=no
CloseApplications=no
RestartApplications=no
[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"
[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
[Files]
Source: "..\target\release\crabcap.exe"; DestDir: "{app}"; DestName: "CrabCap.exe"; Flags: ignoreversion
[Icons]
Name: "{userprograms}\CrabCap"; Filename: "{app}\CrabCap.exe"
Name: "{userdesktop}\CrabCap"; Filename: "{app}\CrabCap.exe"; Tasks: desktopicon
[Run]
Filename: "{app}\CrabCap.exe"; Description: "{cm:LaunchProgram,CrabCap}"; Flags: nowait postinstall skipifsilent
