; Instalador Inno Setup para Gnirehtet elmendezz (Windows, todo Rust).
; Compilar en Windows: abre este .iss con Inno Setup y pulsa Compile.
; Antes deja junto a este script: gnirehtet.exe, wintun.dll, gnirehtet.apk, gnirehtet-legacy.apk
; (gnirehtet.exe se obtiene con: cargo build --release)

#define MyAppName "Gnirehtet elmendezz"
#define MyAppVersion "3.0.0"
#define MyAppPublisher "elmendezz"
#define MyAppExeName "gnirehtet.exe"

[Setup]
AppId={{3F9A712C-8E4D-11ED-9A5C-3A7D21F06B44}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\Gnirehtet elmendezz
DefaultGroupName=Gnirehtet elmendezz
DisableProgramGroupPage=yes
OutputDir=..\..\dist\windows
OutputBaseFilename=gnirehtet-elmendezz-setup
Compression=lzma
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktopicon"; Description: "Crear acceso directo en el escritorio"; GroupDescription: "Accesos:"; Flags: unchecked

[Files]
Source: "{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "wintun.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "gnirehtet.apk"; DestDir: "{app}"; Flags: ignoreversion
Source: "gnirehtet-legacy.apk"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Abrir Gnirehtet elmendezz (como administrador para el adaptador virtual)"; Flags: nowait postinstall skipifsilent runascurrentuser
