#include <windows.h>
#include <stdio.h>
#include <wchar.h>
int wmain(void){
  static wchar_t dir[MAX_PATH], cmd[4*MAX_PATH];
  GetModuleFileNameW(NULL,dir,MAX_PATH); *wcsrchr(dir,L'\\')=0;
  swprintf(cmd,4*MAX_PATH,L"\"%ls\\runtime\\python.exe\" -I \"%ls\\app\\app.py\"",dir,dir);
  STARTUPINFOW si={sizeof si}; PROCESS_INFORMATION pi;
  if(!CreateProcessW(NULL,cmd,NULL,NULL,TRUE,0,NULL,dir,&si,&pi)){puts("Could not start. Extract the whole zip first, then run FlyChess.exe.");getchar();return 1;}
  WaitForSingleObject(pi.hProcess,INFINITE);
  DWORD code=0; GetExitCodeProcess(pi.hProcess,&code);
  if(code){puts("\nFly Chess stopped with an error. Press Enter to close.");getchar();}
  return code;
}
