Unicode true
SetCompressor /SOLID lzma
SetCompressorDictSize 64
Name "Fly Chess"
OutFile "..\FlyChess-Setup.exe"
InstallDir "$LOCALAPPDATA\FlyChess"
RequestExecutionLevel user
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
Section
  SetOutPath "$INSTDIR"
  File /r "..\build\FlyChess\*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\Fly Chess.lnk" "$INSTDIR\FlyChess.exe"
  CreateShortcut "$SMPROGRAMS\Fly Chess.lnk" "$INSTDIR\FlyChess.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FlyChess" "DisplayName" "Fly Chess"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FlyChess" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd
Section "Uninstall"
  ; only remove what was installed; saved checkpoints are kept
  RMDir /r "$INSTDIR\runtime"
  RMDir /r "$INSTDIR\app"
  Delete "$INSTDIR\FlyChess.exe"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$DESKTOP\Fly Chess.lnk"
  Delete "$SMPROGRAMS\Fly Chess.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FlyChess"
SectionEnd
