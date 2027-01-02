; TopPeek Windows 安装脚本（Inno Setup 6）

#ifndef AppVersion
  #define AppVersion "1.6.6"
#endif
#ifndef AppTag
  #define AppTag "v" + AppVersion
#endif
#ifndef SourceExe
  #define SourceExe "..\target\x86_64-pc-windows-msvc\release\TopPeek.exe"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif

[Setup]
AppId={{8F6C2B41-9E3A-4D72-B5C8-3A1E9F04D276}
AppName=TopPeek
AppVersion={#AppVersion}
AppPublisher=xxf1113
AppPublisherURL=https://github.com/xxf1113/TopPeek
AppSupportURL=https://github.com/xxf1113/TopPeek/issues
DefaultDirName={autopf}\TopPeek
DefaultGroupName=TopPeek
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=TopPeek-{#AppTag}-setup-x64
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\TopPeek.exe
UninstallDisplayName=TopPeek
LicenseFile=..\LICENSE
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
#if FileExists(AddBackslash(CompilerPath) + "Languages\ChineseSimplified.isl")
Name: "chinesesimplified"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
#endif
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "autostart"; Description: "开机自动启动 TopPeek / Launch TopPeek at Windows startup"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\TopPeek"; Filename: "{app}\TopPeek.exe"
Name: "{autodesktop}\TopPeek"; Filename: "{app}\TopPeek.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "TopPeek"; ValueData: """{app}\TopPeek.exe"""; Tasks: autostart; Flags: uninsdeletevalue

[UninstallDelete]
Type: files; Name: "{app}\.installed"

[Run]
Filename: "{app}\TopPeek.exe"; Description: "{cm:LaunchProgram,TopPeek}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[Code]
procedure CloseRunningTopPeek;
var
  Wnd: HWND;
  I: Integer;
begin
  Wnd := FindWindowByClassName('TopHoverPanelController');
  if Wnd <> 0 then
    PostMessage(Wnd, $0010, 0, 0);
  // 等待主进程彻底退出并释放单实例互斥体（避免窗口关闭后 WebView2 清理期仍占用 TopPeek.exe 文件锁）
  for I := 0 to 39 do
  begin
    if (FindWindowByClassName('TopHoverPanelController') = 0) and
       (not CheckForMutexes('Local\TopHoverPanel_SingleInstance_v1')) then
      Exit;
    Sleep(100);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseRunningTopPeek;
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  CloseRunningTopPeek;
  Result := True;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    SaveStringToFile(ExpandConstant('{app}\.installed'), 'installed', False);
    if RegValueExists(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'TopPeek') then
      RegWriteStringValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'TopPeek', '"' + ExpandConstant('{app}\TopPeek.exe') + '"');
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
  RunVal, ExpectedExe: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    if RegQueryStringValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'TopPeek', RunVal) then
    begin
      ExpectedExe := LowerCase(ExpandConstant('{app}\TopPeek.exe'));
      if Pos(ExpectedExe, LowerCase(RunVal)) > 0 then
        RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'TopPeek');
    end;
  end;
  if (CurUninstallStep = usPostUninstall) and (not UninstallSilent) then
  begin
    DataDir := ExpandConstant('{localappdata}\TopPeek');
    if DirExists(DataDir) then
    begin
      if MsgBox('是否同时删除用户配置、脚本和网页登录数据（%LOCALAPPDATA%\TopPeek）？', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(DataDir, True, True, True);
    end;
  end;
end;
