; 工时记录的安装包脚本（Inno Setup 6）
;
; 编译：
;   ISCC.exe /DAppVersion=2.1.0 packaging\installer.iss
; 产物：dist\cywh-install-<版本>.exe
;
; 安装目录默认 %LOCALAPPDATA%\Programs\工时记录，安装向导里可以改；
; 安装到所有用户时改用 Program Files，会走 UAC。

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

#define AppName "CYWH"
#define AppExeName "CYWH.exe"
#define AppPublisher "wenchenyang874-a11y"
#define AppUrl "https://github.com/wenchenyang874-a11y/check_your_working_hours"

[Setup]
; AppId 固定不变，升级时才能识别出"这是同一个程序"
AppId={{8F3C2A1E-57B4-4D2B-9E64-9C0F6B2D71A3}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppUrl}
AppSupportURL={#AppUrl}
AppUpdatesURL={#AppUrl}/releases
VersionInfoVersion={#AppVersion}
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} 安装程序

DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
AllowNoIcons=yes

; 默认按当前用户安装，不需要管理员权限；也可以在向导里改成给所有人装
PrivilegesRequired=lowest

ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

OutputDir=..\dist
OutputBaseFilename=cywh-install-{#AppVersion}
SetupIconFile=..\ui\app.ico
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ShowLanguageDialog=no

; 升级安装时，如果程序正在运行，让安装器把它关掉再覆盖文件
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "zh"; MessagesFile: "ChineseSimplified.isl"

[Tasks]
Name: "desktopicon"; Description: "创建桌面快捷方式"; GroupDescription: "附加任务："

[Files]
Source: "..\target\release\CYWH.exe"; DestDir: "{app}"; DestName: "{#AppExeName}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"
Name: "{group}\卸载 {#AppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExeName}"; Description: "立即启动 {#AppName}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; 卸载前先把程序关掉，否则目录删不掉
Filename: "taskkill.exe"; Parameters: "/F /T /IM ""{#AppExeName}"""; Flags: runhidden; RunOnceId: "KillApp"

[Code]
// 安装前主动结束旧版本：Restart Manager 有时叫不动自己写的程序，这里兜底
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  Exec('taskkill.exe', '/F /T /IM "' + '{#AppExeName}' + '"', '', SW_HIDE,
       ewWaitUntilTerminated, ResultCode);
  Sleep(800);
  Result := '';
end;

