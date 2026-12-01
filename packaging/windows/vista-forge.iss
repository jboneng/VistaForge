; Windows installer for Vista Forge (Inno Setup 6).
; Build: iscc /DAppVersion=0.2.0 /DSourceDir=<repository root> packaging\windows\vista-forge.iss

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\.."
#endif

[Setup]
AppId={{6C1F3D2A-8E4B-4F7A-9C55-3B2E1D0A7F64}
AppName=Vista Forge
AppVersion={#AppVersion}
AppVerName=Vista Forge {#AppVersion}
AppPublisher=jboneng
AppPublisherURL=https://github.com/jboneng/VistaForge
AppSupportURL=https://github.com/jboneng/VistaForge/issues
DefaultDirName={autopf}\Vista Forge
DefaultGroupName=Vista Forge
UninstallDisplayName=Vista Forge {#AppVersion}
UninstallDisplayIcon={app}\vista-forge.exe
SetupIconFile={#SourceDir}\assets\icon\vista-forge.ico
LicenseFile={#SourceDir}\LICENSE
OutputDir={#SourceDir}\dist
OutputBaseFilename=VistaForge-{#AppVersion}-windows-x64-setup
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequiredOverridesAllowed=dialog
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\target\release\vista-forge.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\MANUAL.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\examples\*"; DestDir: "{app}\examples"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Vista Forge"; Filename: "{app}\vista-forge.exe"
Name: "{group}\Vista Forge Manual"; Filename: "{app}\MANUAL.md"
Name: "{group}\{cm:UninstallProgram,Vista Forge}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Vista Forge"; Filename: "{app}\vista-forge.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\vista-forge.exe"; Description: "{cm:LaunchProgram,Vista Forge}"; Flags: nowait postinstall skipifsilent
