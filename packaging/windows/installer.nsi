Unicode true
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef ARCH
  !define ARCH "amd64"
!endif
!ifndef SRCDIR
  !define SRCDIR "..\..\target\release"
!endif

!define APPNAME "Markd"

Name "${APPNAME} ${VERSION}"
OutFile "..\..\Markd-${VERSION}-windows-${ARCH}-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Markd"
InstallDirRegKey HKCU "Software\Markd" "InstallDir"
RequestExecutionLevel user
Icon "..\\..\\assets\\app-icon\\icon.ico"
UninstallIcon "..\\..\\assets\\app-icon\\icon.ico"

!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Install"
  SetOutPath "$INSTDIR"
  File "${SRCDIR}\markd.exe"
  ; 内置 MarkdAI 智能体：<exe_dir>\agent\markd-agent.exe（见 resolve_agent_command）。
  CreateDirectory "$INSTDIR\agent"
  SetOutPath "$INSTDIR\agent"
  File "${SRCDIR}\markd-agent.exe"
  SetOutPath "$INSTDIR"
  ; 第三方声明与内置 markd-agent 的许可证（与仓库根 THIRD-PARTY-NOTICES 同步）。
  CreateDirectory "$INSTDIR\licenses\agent"
  SetOutPath "$INSTDIR\licenses"
  File "..\..\THIRD-PARTY-NOTICES"
  SetOutPath "$INSTDIR\licenses\agent"
  File "..\..\agent\LICENSE"
  File "..\..\agent\THIRD-PARTY-NOTICES"
  SetOutPath "$INSTDIR"
  CreateShortCut "$SMPROGRAMS\Markd.lnk" "$INSTDIR\markd.exe"
  CreateShortCut "$DESKTOP\Markd.lnk" "$INSTDIR\markd.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\Markd" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Markd" "DisplayName" "Markd"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Markd" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Markd" "UninstallString" "$INSTDIR\uninstall.exe"
  ; 文件关联：注册 Markd.md ProgID，并把 .md / .markdown 指向它。
  WriteRegStr HKCU "Software\Classes\Markd.md" "" "Markdown Document"
  WriteRegStr HKCU "Software\Classes\Markd.md\DefaultIcon" "" '"$INSTDIR\markd.exe",0'
  WriteRegStr HKCU "Software\Classes\Markd.md\shell\open\command" "" '"$INSTDIR\markd.exe" "%1"'
  WriteRegStr HKCU "Software\Classes\.md" "" "Markd.md"
  WriteRegStr HKCU "Software\Classes\.markdown" "" "Markd.md"
  ; 出现在 Windows 设置 -> 默认应用 的候选列表中。
  WriteRegStr HKCU "Software\Markd\Capabilities" "ApplicationName" "Markd"
  WriteRegStr HKCU "Software\Markd\Capabilities" "ApplicationDescription" "Markd Markdown Editor"
  WriteRegStr HKCU "Software\Markd\Capabilities\FileAssociations" ".md" "Markd.md"
  WriteRegStr HKCU "Software\Markd\Capabilities\FileAssociations" ".markdown" "Markd.md"
  WriteRegStr HKCU "Software\RegisteredApplications" "Markd" "Software\Markd\Capabilities"
  ; 移除旧的 UserChoice，使刚安装的 Markd 立即接管双击打开（受保护时系统会保留用户选择）。
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.md\UserChoice"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.markdown\UserChoice"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\markd.exe"
  Delete "$INSTDIR\agent\markd-agent.exe"
  RMDir "$INSTDIR\agent"
  Delete "$INSTDIR\licenses\THIRD-PARTY-NOTICES"
  Delete "$INSTDIR\licenses\agent\LICENSE"
  Delete "$INSTDIR\licenses\agent\THIRD-PARTY-NOTICES"
  RMDir "$INSTDIR\licenses\agent"
  RMDir "$INSTDIR\licenses"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Markd.lnk"
  Delete "$DESKTOP\Markd.lnk"
  ; 仅当扩展名仍指向 Markd.md 时清理，避免误删用户后来改成其他应用的关联。
  ReadRegStr $0 HKCU "Software\Classes\.md" ""
  StrCmp $0 "Markd.md" markd_uninstall_md
  Goto markd_uninstall_md_done
markd_uninstall_md:
  DeleteRegKey HKCU "Software\Classes\.md"
markd_uninstall_md_done:
  ReadRegStr $0 HKCU "Software\Classes\.markdown" ""
  StrCmp $0 "Markd.md" markd_uninstall_markdown
  Goto markd_uninstall_markdown_done
markd_uninstall_markdown:
  DeleteRegKey HKCU "Software\Classes\.markdown"
markd_uninstall_markdown_done:
  DeleteRegKey HKCU "Software\Classes\Markd.md"
  DeleteRegValue HKCU "Software\RegisteredApplications" "Markd"
  DeleteRegKey HKCU "Software\Markd"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Markd"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
