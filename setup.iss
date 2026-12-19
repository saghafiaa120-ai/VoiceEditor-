[Setup]
AppId=VoiceEditor.Offline.Rust
AppName=Voice Editor
AppVersion=0.2.0
DefaultDirName={localappdata}\Programs\Voice Editor
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile=assets\voice.ico
UninstallDisplayIcon={app}\voice-editor.exe
OutputDir=dist
OutputBaseFilename=Voice-Editor-Setup-x64
Compression=lzma2/fast
SolidCompression=yes
WizardStyle=modern
[Files]
Source: "dist\voice-editor.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "dist\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "dist\FFmpeg-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "README.md"; DestDir: "{app}"; Flags: ignoreversion
[Icons]
Name: "{autoprograms}\Voice Editor"; Filename: "{app}\voice-editor.exe"
Name: "{autodesktop}\Voice Editor"; Filename: "{app}\voice-editor.exe"; Tasks: desktop
[Tasks]
Name: desktop; Description: "Create a desktop shortcut"; Flags: unchecked
[Run]
Filename: "{app}\voice-editor.exe"; Description: "Open Voice Editor"; Flags: nowait postinstall skipifsilent
