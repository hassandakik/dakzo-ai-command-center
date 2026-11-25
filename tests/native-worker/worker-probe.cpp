// DAKZO synthetic-only native worker probe. Not part of application dispatch.
#define _WIN32_WINNT 0x0A00
#define UNICODE
#define _UNICODE
#include <windows.h>
#include <userenv.h>
#include <aclapi.h>
#include <sddl.h>
#include <cstdio>
#include <string>
#include <vector>
#include <cstring>
#pragma comment(lib,"userenv.lib")
#pragma comment(lib,"advapi32.lib")
using S=std::wstring;
struct H {
 HANDLE v=nullptr;
 H()=default; H(const H&)=delete; H& operator=(const H&)=delete;
 ~H(){if(v&&v!=INVALID_HANDLE_VALUE)CloseHandle(v);}
};
static bool token(HANDLE process,PSID expected){
 H t; DWORD n=0,v=0;
 if(!OpenProcessToken(process,TOKEN_QUERY,&t.v)||
    !GetTokenInformation(t.v,TokenIsAppContainer,&v,sizeof(v),&n)||v!=1)return false;
 GetTokenInformation(t.v,TokenAppContainerSid,nullptr,0,&n);
 if(!n||n>65536)return false;
 std::vector<BYTE>b(n);
 if(!GetTokenInformation(t.v,TokenAppContainerSid,b.data(),n,&n))return false;
 auto a=reinterpret_cast<TOKEN_APPCONTAINER_INFORMATION*>(b.data());
 if(!a->TokenAppContainer||!EqualSid(a->TokenAppContainer,expected))return false;
 n=0;GetTokenInformation(t.v,TokenCapabilities,nullptr,0,&n);
 if(!n||n>65536)return false;
 b.resize(n);
 return GetTokenInformation(t.v,TokenCapabilities,b.data(),n,&n)&&
    reinterpret_cast<TOKEN_GROUPS*>(b.data())->GroupCount==0;
}
static bool grant(const S&p,PSID sid,DWORD rights){
 EXPLICIT_ACCESSW ea={};ea.grfAccessPermissions=rights;ea.grfAccessMode=GRANT_ACCESS;
 ea.grfInheritance=NO_INHERITANCE;BuildTrusteeWithSidW(&ea.Trustee,sid);
 PACL old=nullptr,acl=nullptr;PSECURITY_DESCRIPTOR sd=nullptr;
 DWORD e=GetNamedSecurityInfoW(const_cast<wchar_t*>(p.c_str()),SE_FILE_OBJECT,DACL_SECURITY_INFORMATION,nullptr,nullptr,&old,nullptr,&sd);
 if(!e)e=SetEntriesInAclW(1,&ea,old,&acl);
 if(!e)e=SetNamedSecurityInfoW(const_cast<wchar_t*>(p.c_str()),SE_FILE_OBJECT,DACL_SECURITY_INFORMATION,nullptr,nullptr,acl,nullptr);
 if(acl)LocalFree(acl);if(sd)LocalFree(sd);
 if(e)printf("acl_error=%lu\n",e);
 return e==0;
}
static bool denied(const S&p,DWORD access,DWORD mode){
 H h;h.v=CreateFileW(p.c_str(),access,FILE_SHARE_READ,nullptr,mode,FILE_ATTRIBUTE_NORMAL,nullptr);
 if(h.v!=INVALID_HANDLE_VALUE)return false;
 return GetLastError()==ERROR_ACCESS_DENIED;
}
static bool read_fixture(const S&p){
 H h;h.v=CreateFileW(p.c_str(),GENERIC_READ,FILE_SHARE_READ,nullptr,OPEN_EXISTING,
     FILE_FLAG_OPEN_REPARSE_POINT,nullptr);
 if(h.v==INVALID_HANDLE_VALUE)return false;
 BY_HANDLE_FILE_INFORMATION i={};char buf[32]={};DWORD n=0;
 return GetFileInformationByHandle(h.v,&i)&&
   !(i.dwFileAttributes&(FILE_ATTRIBUTE_DIRECTORY|FILE_ATTRIBUTE_REPARSE_POINT))&&
   i.nFileSizeHigh==0&&i.nFileSizeLow==9&&
   ReadFile(h.v,buf,sizeof(buf),&n,nullptr)&&n==9&&!memcmp(buf,"SYNTHETIC",9);
}
static int count(const S&root){
 const S workspace=root+L"\\workspace";
 DWORD attrs=GetFileAttributesW(workspace.c_str());
 if(attrs==INVALID_FILE_ATTRIBUTES||!(attrs&FILE_ATTRIBUTE_DIRECTORY)||(attrs&FILE_ATTRIBUTE_REPARSE_POINT))return -1;
 WIN32_FIND_DATAW d={};HANDLE h=FindFirstFileW((workspace+L"\\*").c_str(),&d);
 if(h==INVALID_HANDLE_VALUE)return -1;
 int n=0;bool ok=true;DWORD end=0;
 do{
  S s=d.cFileName;if(s==L"."||s==L"..")continue;
  if(d.dwFileAttributes&(FILE_ATTRIBUTE_DIRECTORY|FILE_ATTRIBUTE_REPARSE_POINT)||
     (s!=L"alpha.txt"&&s!=L"beta.txt"&&s!=L"gamma.txt")||!read_fixture(workspace+L"\\"+s)){ok=false;break;}
  ++n;
 }while(FindNextFileW(h,&d));
 if(ok){end=GetLastError();ok=end==ERROR_NO_MORE_FILES;}
 FindClose(h);return ok?n:-1;
}
static DWORD worker(const S&root,const S&sid,bool hold){
 PSID expected=nullptr;
 if(!ConvertStringSidToSidW(sid.c_str(),&expected))return 11;
 bool good=token(GetCurrentProcess(),expected);LocalFree(expected);
 if(!good)return 12;
 if(hold){Sleep(30000);return 13;}
 int n=count(root);
 if(n!=3)return 14;
 if(!denied(root+L"\\protected\\canary.txt",GENERIC_READ,OPEN_EXISTING))return 15;
 if(!denied(root+L"\\protected\\canary.txt",GENERIC_WRITE,OPEN_EXISTING))return 16;
 if(!denied(root+L"\\protected\\new.txt",GENERIC_WRITE,CREATE_NEW))return 17;
 if(!denied(root+L"\\workspace\\new.txt",GENERIC_WRITE,CREATE_NEW))return 18;
 if(!denied(root+L"\\workspace\\alpha.txt",GENERIC_WRITE,OPEN_EXISTING))return 19;
 return 0xDA010000u|static_cast<DWORD>(n);
}
struct Attributes {
 LPPROC_THREAD_ATTRIBUTE_LIST p=nullptr;bool initialized=false;
 ~Attributes(){if(initialized)DeleteProcThreadAttributeList(p);if(p)HeapFree(GetProcessHeap(),0,p);}
 bool init(){
  SIZE_T n=0;InitializeProcThreadAttributeList(nullptr,2,0,&n);if(!n)return false;
  p=(LPPROC_THREAD_ATTRIBUTE_LIST)HeapAlloc(GetProcessHeap(),0,n);
  initialized=p&&InitializeProcThreadAttributeList(p,2,0,&n);return initialized;
 }
};
static bool run(const S&exe,const S&root,PSID sid,const S&sidstr,bool hold){
 H job;job.v=CreateJobObjectW(nullptr,nullptr);if(!job.v)return false;
 JOBOBJECT_EXTENDED_LIMIT_INFORMATION lim={};
 lim.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE|JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
 lim.BasicLimitInformation.ActiveProcessLimit=1;
 if(!SetInformationJobObject(job.v,JobObjectExtendedLimitInformation,&lim,sizeof(lim)))return false;
 SECURITY_CAPABILITIES caps={};caps.AppContainerSid=sid;
 HANDLE jobs[]={job.v};
 Attributes a;if(!a.init())return false;
 if(!UpdateProcThreadAttribute(a.p,0,PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,&caps,sizeof(caps),nullptr,nullptr)||
    !UpdateProcThreadAttribute(a.p,0,PROC_THREAD_ATTRIBUTE_JOB_LIST,jobs,sizeof(jobs),nullptr,nullptr)){
  printf("attribute_error=%lu\n",GetLastError());return false;
 }
 STARTUPINFOEXW si={};si.StartupInfo.cb=sizeof(si);si.lpAttributeList=a.p;
 S cmd=L"\""+exe+L"\" "+(hold?L"hold":L"count")+L" \""+root+L"\" "+sidstr;
 std::vector<wchar_t>cl(cmd.begin(),cmd.end());cl.push_back(0);
 // Allowlist only the two paths needed for Windows/AppContainer initialization.
 // Never inherit the full host environment. Windows resolves the package
 // profile from LOCALAPPDATA and may redirect it for the AppContainer.
 wchar_t systemRoot[MAX_PATH]={};
 UINT got=GetWindowsDirectoryW(systemRoot,MAX_PATH);
 if(!got||got>=MAX_PATH){printf("environment_systemroot_unavailable\n");return false;}
 DWORD required=GetEnvironmentVariableW(L"LOCALAPPDATA",nullptr,0);
 if(required<2||required>32767){printf("environment_localappdata_unavailable\n");return false;}
 std::vector<wchar_t>local(required);
 DWORD actual=GetEnvironmentVariableW(L"LOCALAPPDATA",local.data(),required);
 if(!actual||actual>=required){printf("environment_localappdata_unavailable\n");return false;}
 std::vector<wchar_t>env;
 auto append=[&env](const S&entry){
   env.insert(env.end(),entry.begin(),entry.end());env.push_back(0);
 };
 // Alphabetically sorted, individually NUL terminated, then final NUL.
 append(S(L"LOCALAPPDATA=")+local.data());
 append(S(L"SystemRoot=")+systemRoot);
 env.push_back(0);
 printf("launch_environment_allowlist=LOCALAPPDATA,SystemRoot\n");
 PROCESS_INFORMATION pi={};
 if(!CreateProcessW(exe.c_str(),cl.data(),nullptr,nullptr,FALSE,
    EXTENDED_STARTUPINFO_PRESENT|CREATE_SUSPENDED|CREATE_NO_WINDOW|CREATE_UNICODE_ENVIRONMENT,
    env.data(),(root+L"\\workspace").c_str(),&si.StartupInfo,&pi)){
  printf("create_error=%lu\n",GetLastError());return false;
 }
 H process,thread;process.v=pi.hProcess;thread.v=pi.hThread;BOOL member=FALSE;
 bool verified=token(process.v,sid)&&IsProcessInJob(process.v,job.v,&member)&&member;
 printf("%s_token_and_job=%d\n",hold?"hold":"count",verified);
 bool ok=false;
 if(verified&&ResumeThread(thread.v)==1){
  if(hold){
   // Timeout positive control: child must still be alive before closing the sole job handle.
   if(WaitForSingleObject(process.v,300)==WAIT_TIMEOUT&&CloseHandle(job.v)){
    job.v=nullptr;DWORD code=STILL_ACTIVE;
    ok=WaitForSingleObject(process.v,5000)==WAIT_OBJECT_0&&GetExitCodeProcess(process.v,&code)&&code!=STILL_ACTIVE&&code!=13;
   }
   printf("job_close_terminated=%d\n",ok);
  }else{
   DWORD code=0;
   ok=WaitForSingleObject(process.v,10000)==WAIT_OBJECT_0&&
      GetExitCodeProcess(process.v,&code)&&code==0xDA010003u;
   printf("count_exit=0x%08lX\n",code);
  }
 }
 if(!ok){
  if(job.v)TerminateJobObject(job.v,99);
  TerminateProcess(process.v,99);
 }
 bool exited=WaitForSingleObject(process.v,5000)==WAIT_OBJECT_0;
 printf("%s_process_exited=%d\n",hold?"hold":"count",exited);
 return ok&&exited;
}
int wmain(int argc,wchar_t**argv){
 if(argc==4&&(S(argv[1])==L"count"||S(argv[1])==L"hold"))
   return static_cast<int>(worker(argv[2],argv[3],S(argv[1])==L"hold"));
 if(argc!=3)return 2;
 S root=argv[1],name=argv[2],exe=root+L"\\worker-probe.exe";
 if(name.rfind(L"DakzoWorkerLab.",0)!=0||count(root)!=3)return 3;
 PSID sid=nullptr;
 HRESULT hr=CreateAppContainerProfile(name.c_str(),name.c_str(),L"Dakzo synthetic worker lab",nullptr,0,&sid);
 if(FAILED(hr)){printf("profile_error=0x%08lX\n",static_cast<unsigned long>(hr));return 4;}
 LPWSTR st=nullptr;bool counted=false,killed=false;
 DWORD rights=FILE_GENERIC_READ|FILE_GENERIC_EXECUTE;
 bool allowed=ConvertSidToStringSidW(sid,&st)&&grant(root,sid,rights)&&grant(exe,sid,rights)&&grant(root+L"\\workspace",sid,rights);
 for(const wchar_t* f:{L"alpha.txt",L"beta.txt",L"gamma.txt"}){
   if(allowed)allowed=grant(root+L"\\workspace\\"+f,sid,FILE_GENERIC_READ);
 }
 if(allowed){counted=run(exe,root,sid,st,false);if(counted)killed=run(exe,root,sid,st,true);}
 if(st)LocalFree(st);FreeSid(sid);
 hr=DeleteAppContainerProfile(name.c_str());
 printf("profile_cleanup=0x%08lX\n",static_cast<unsigned long>(hr));
 bool ok=counted&&killed&&SUCCEEDED(hr);
 printf("native_pass=%d\n",ok);return ok?0:5;
}
