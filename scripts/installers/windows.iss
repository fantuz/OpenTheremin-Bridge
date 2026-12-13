#define ProductName "OpenTheremin Bridge"

[Setup]
AppId={{2E0A5FFD-19C2-4EB4-8DE1-106CD1E9A2F9}
AppName={#ProductName}
AppVersion={#BridgeVersion}
AppPublisher=OpenTheremin Bridge contributors
AppPublisherURL=https://github.com/fantuz/OpenTheremin-Bridge
DefaultDirName={localappdata}\Programs\OpenTheremin Bridge
DefaultGroupName={#ProductName}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
UninstallDisplayIcon={app}\opentheremin-bridge-gui.exe
WizardStyle=modern
Compression=lzma2
SolidCompression=yes

[Files]
Source: "{#BinaryDir}\opentheremin-bridge-gui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinaryDir}\opentheremin-bridge.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinaryDir}\opentheremin-midi-host.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinaryDir}\Get-MIDI-Preview.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinaryDir}\Get-MIDI-Preview.cs"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#ProjectDir}\LICENSE"; DestDir: "{app}"
Source: "{#ProjectDir}\docs\releasing.md"; DestDir: "{app}"; DestName: "Setup guide.md"
Source: "{#ProjectDir}\docs\windows-midi-services.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#ProjectDir}\companion\phone-theremin.html"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#ProductName} - Phone Theremin"; Filename: "{app}\phone-theremin.html"; WorkingDir: "{app}"
Name: "{group}\{#ProductName}"; Filename: "{app}\opentheremin-bridge-gui.exe"; WorkingDir: "{app}"
Name: "{group}\{#ProductName} - Optional MIDI Runtime"; Filename: "{app}\Get-MIDI-Preview.exe"; WorkingDir: "{app}"

[Run]
Filename: "{app}\opentheremin-bridge-gui.exe"; Description: "Open {#ProductName}"; Flags: nowait postinstall skipifsilent
