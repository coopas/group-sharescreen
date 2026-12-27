; Instala só para a pessoa, sem pedir senha de administrador.
[Setup]
AppId={{6B0B6E0E-6C2F-4C0B-9B52-3C6C6F0E7A11}
AppName=Go Live Rust
AppVersion={#Versao}
AppPublisher=coopas
AppPublisherURL=https://github.com/coopas/group-sharescreen
AppComments=Cliente não oficial do Go Live
VersionInfoVersion={#Versao}
DefaultDirName={autopf}\Go Live Rust
DefaultGroupName=Go Live Rust
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
LicenseFile=..\..\..\LICENSE
SetupIconFile=icone.ico
UninstallDisplayIcon={app}\bin\golive-rust.exe
OutputDir=..\..\saida
OutputBaseFilename=Go_Live_Rust-{#Versao}-windows-x64-instalador
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; Na bandeja o app não tem janela para receber o pedido de fechar.
CloseApplications=force

[Languages]
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "atalho"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[InstallDelete]
Type: filesandordirs; Name: "{app}\lib"

[Files]
Source: "..\..\pronto\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{group}\Go Live Rust"; Filename: "{app}\bin\golive-rust.exe"; AppUserModelID: "coopas.GoLiveRust"
Name: "{userdesktop}\Go Live Rust"; Filename: "{app}\bin\golive-rust.exe"; Tasks: atalho

[Registry]
; O app liga e desliga "abrir com o computador"; a desinstalação só limpa.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Go Live Rust"; Flags: uninsdeletevalue dontcreatekey

[Run]
Filename: "{app}\bin\golive-rust.exe"; Description: "{cm:LaunchProgram,Go Live Rust}"; Flags: nowait postinstall skipifsilent
; A atualização automática instala em silêncio e volta como o app estava.
Filename: "{app}\bin\golive-rust.exe"; Parameters: "--voltou"; Flags: nowait; Check: Reabrir('1')
Filename: "{app}\bin\golive-rust.exe"; Parameters: "--voltou --escondido"; Flags: nowait; Check: Reabrir('2')

[Code]
function Reabrir(Como: String): Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:REABRIR|0}') = Como);
end;
