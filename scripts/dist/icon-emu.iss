; Inno Setup script for the ICON Emulator's Windows app (icon-win32.exe),
; after IRIS's. A per-user install into %LocalAppData%\Programs by default (no
; administrator needed); the user may choose to install for all users, which
; elevates and installs into Program Files. A Start menu entry, an optional
; desktop shortcut, and the Rel 2.11 boot ROM beside the program (where the
; app looks for it). Installing for all users can also let ARCNET over IP
; through Windows Defender Firewall (docs/NETWORK.md): a per-user install
; can't add firewall rules, so Windows asks the first time a network is
; shared instead.
;
; package-windows.sh builds it:
;   iscc /DMyAppVersion=V /DTargetArch=x64|x86|arm64 /DSourceDir=STAGE icon-emu.iss
; STAGE holds icon-win32.exe, the ROM, LICENSE and THIRD_PARTY.md.

#ifndef MyAppVersion
  #define MyAppVersion "0.0.0-dev"
#endif
#ifndef SourceDir
  #define SourceDir "stage"
#endif
#ifndef TargetArch
  #define TargetArch "x64"
#endif

#define MyAppName "ICON Emulator"
#define MyAppId "{{5B0C8E41-2F6A-4C93-9D1E-7A3B64C2F0D8}"
#define MyAppPublisher "icon-emu"
#define MyAppURL "https://github.com/danifunker/icon-emu"
#define MyAppExeName "icon-win32.exe"
#define RomName "icon1_rom_rel2.11_combined.bin"
#define FirewallRule "ICON Emulator (ARCNET over IP)"

[Setup]
; A stable AppId: changing it orphans earlier installs instead of upgrading them.
AppId={#MyAppId}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}/releases
LicenseFile={#SourceDir}\LICENSE
; The payload is built for one CPU. An x64 build runs on x64 (and on arm64
; under emulation), an arm64 build on arm64; an x86 build anywhere.
#if TargetArch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#elif TargetArch == "x64"
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={autopf}\{#MyAppName}
DisableProgramGroupPage=yes
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
OutputBaseFilename=ICON-emu-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked
; Only an install for all users (administrator) may add firewall rules.
Name: "firewall"; Description: "Let computers on private networks join the ICON networks you share (Windows Firewall: TCP 7400, and UDP 5353 to find them)"; GroupDescription: "Sharing ICON networks:"; Check: IsAdminInstallMode

[Files]
Source: "{#SourceDir}\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\{#RomName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#SourceDir}\THIRD_PARTY.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
; ARCNET over IP: inbound, to this program only, on private and domain
; networks (never public ones). Deleted first, so an upgrade doesn't add twice.
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=""{#FirewallRule}"""; Flags: runhidden; Tasks: firewall
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall add rule name=""{#FirewallRule}"" dir=in action=allow program=""{app}\{#MyAppExeName}"" protocol=TCP localport=7400 profile=private,domain"; Flags: runhidden; Tasks: firewall
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall add rule name=""{#FirewallRule}"" dir=in action=allow program=""{app}\{#MyAppExeName}"" protocol=UDP localport=5353 profile=private,domain"; Flags: runhidden; Tasks: firewall
Filename: "{app}\{#MyAppExeName}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\netsh.exe"; Parameters: "advfirewall firewall delete rule name=""{#FirewallRule}"""; Flags: runhidden; RunOnceId: "DelFirewallRule"; Check: IsAdminInstallMode
