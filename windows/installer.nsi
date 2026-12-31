Unicode true
SetCompressor /SOLID lzma
Name "Fly Chess"
OutFile "..\FlyChess-Setup.exe"
InstallDir "$LOCALAPPDATA\FlyChess"
RequestExecutionLevel user
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
Section
  ; remove the earlier Python version, if present
  RMDir /r "$INSTDIR\runtime"
  RMDir /r "$INSTDIR\app"
  Delete "$INSTDIR\README.txt"
  SetOutPath "$INSTDIR"
  File "..\target\release\flychess.exe"
  File "..\build\stockfish.exe"
  File "..\build\Stockfish-licence.txt"
  File /oname=Pieces-credits.txt "..\assets\pieces\CREDITS.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\Fly Chess.lnk" "$INSTDIR\flychess.exe"
  CreateShortcut "$SMPROGRAMS\Fly Chess.lnk" "$INSTDIR\flychess.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FlyChess" "DisplayName" "Fly Chess"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FlyChess" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd
Section "Uninstall"
  ; saved checkpoints are kept
  Delete "$INSTDIR\flychess.exe"
  Delete "$INSTDIR\stockfish.exe"
  Delete "$INSTDIR\Stockfish-licence.txt"
  Delete "$INSTDIR\Pieces-credits.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$DESKTOP\Fly Chess.lnk"
  Delete "$SMPROGRAMS\Fly Chess.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FlyChess"
SectionEnd
