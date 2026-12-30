; The Windows installer, built by .github/workflows/release.yml with Inno Setup.
; It installs for one user, so it asks for no administrator rights.

#ifndef Version
  #error Pass the version, as in /DVersion=0.1.0
#endif

[Setup]
; Never change this: it is how an update finds the installed Mugen.
AppId={{8F3B6C1E-52D7-4A9B-B0E4-7C2A91D5F6A3}
AppName=Mugen
AppVersion={#Version}
DefaultDirName={autopf}\Mugen
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
SetupIconFile=..\assets\icon\mugen.ico
UninstallDisplayIcon={app}\mugen.exe
OutputDir=..\dist
OutputBaseFilename=Mugen-{#Version}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\mugen.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"
Source: "..\assets\licenses.txt"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\Mugen"; Filename: "{app}\mugen.exe"
Name: "{autodesktop}\Mugen"; Filename: "{app}\mugen.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\mugen.exe"; Description: "{cm:LaunchProgram,Mugen}"; Flags: nowait postinstall skipifsilent
