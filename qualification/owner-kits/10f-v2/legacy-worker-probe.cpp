// DAKZO synthetic-only native worker probe. Not part of application dispatch.
#define _WIN32_WINNT 0x0A00
#define UNICODE
#define _UNICODE
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <iphlpapi.h>
#include <windns.h>
#include <userenv.h>
#include <aclapi.h>
#include <sddl.h>
#include <cstdio>
#include <string>
#include <vector>
#include <cstring>
#pragma comment(lib,"userenv.lib")
#pragma comment(lib,"advapi32.lib")
#pragma comment(lib,"ws2_32.lib")
#pragma comment(lib,"iphlpapi.lib")
#pragma comment(lib,"dnsapi.lib")
using S=std::wstring;
struct H {
 HANDLE v=nullptr;
 H()=default; H(const H&)=delete; H& operator=(const H&)=delete;
 ~H(){close();}
 void close(){if(v&&v!=INVALID_HANDLE_VALUE)CloseHandle(v);v=nullptr;}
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
 bool init(DWORD attributes=2){
  SIZE_T n=0;InitializeProcThreadAttributeList(nullptr,attributes,0,&n);if(!n)return false;
  p=(LPPROC_THREAD_ATTRIBUTE_LIST)HeapAlloc(GetProcessHeap(),0,n);
  initialized=p&&InitializeProcThreadAttributeList(p,attributes,0,&n);return initialized;
 }
};
static bool build_environment(std::vector<wchar_t>&env){
 wchar_t systemRoot[MAX_PATH]={};
 UINT got=GetWindowsDirectoryW(systemRoot,MAX_PATH);
 if(!got||got>=MAX_PATH){printf("environment_systemroot_unavailable\n");return false;}
 DWORD required=GetEnvironmentVariableW(L"LOCALAPPDATA",nullptr,0);
 if(required<2||required>32767){printf("environment_localappdata_unavailable\n");return false;}
 std::vector<wchar_t>local(required);
 DWORD actual=GetEnvironmentVariableW(L"LOCALAPPDATA",local.data(),required);
 if(!actual||actual>=required){printf("environment_localappdata_unavailable\n");return false;}
 auto append=[&env](const S&entry){
   env.insert(env.end(),entry.begin(),entry.end());env.push_back(0);
 };
 // Alphabetically sorted, individually NUL terminated, then final NUL.
 append(S(L"LOCALAPPDATA=")+local.data());
 append(S(L"SystemRoot=")+systemRoot);
 env.push_back(0);
 return true;
}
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
 std::vector<wchar_t>env;if(!build_environment(env))return false;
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

// Explicit owner-run synthetic lifecycle lab. The normal integration path above
// retains its original output contract. No arbitrary commands or paths in IPC.
static constexpr SIZE_T MiB=1024ull*1024ull;
static constexpr LONGLONG CpuTicks=10000000LL;
static constexpr DWORD MemAllowed=0xDA020001u, MemDenied=0xDA020002u;
static constexpr DWORD WallKilled=0xDA020004u, HostKilled=0xDA020005u, CleanupKilled=0xDA020006u;
static bool member_of(HANDLE process,HANDLE job){
 BOOL member=FALSE;return IsProcessInJob(process,job,&member)&&member;
}
static bool lab_job(H&job,SIZE_T memory,LONGLONG cpu,bool single){
 job.v=CreateJobObjectW(nullptr,nullptr);if(!job.v)return false;
 JOBOBJECT_EXTENDED_LIMIT_INFORMATION lim={};
 auto &b=lim.BasicLimitInformation;
 b.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
 if(single){b.LimitFlags|=JOB_OBJECT_LIMIT_ACTIVE_PROCESS;b.ActiveProcessLimit=1;}
 if(memory){b.LimitFlags|=JOB_OBJECT_LIMIT_PROCESS_MEMORY;lim.ProcessMemoryLimit=memory;}
 if(cpu){b.LimitFlags|=JOB_OBJECT_LIMIT_PROCESS_TIME;b.PerProcessUserTimeLimit.QuadPart=cpu;}
 if(!SetInformationJobObject(job.v,JobObjectExtendedLimitInformation,&lim,sizeof(lim))){
  printf("job_set_error=%lu\n",GetLastError());return false;
 }
 JOBOBJECT_EXTENDED_LIMIT_INFORMATION actual={};
 if(!QueryInformationJobObject(job.v,JobObjectExtendedLimitInformation,&actual,sizeof(actual),nullptr)){
  printf("job_query_error=%lu\n",GetLastError());return false;
 }
 const auto &a=actual.BasicLimitInformation;
 return (a.LimitFlags&b.LimitFlags)==b.LimitFlags&&
   !(a.LimitFlags&(JOB_OBJECT_LIMIT_BREAKAWAY_OK|JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK))&&
   (!single||a.ActiveProcessLimit==1)&&(!memory||actual.ProcessMemoryLimit==memory)&&
   (!cpu||a.PerProcessUserTimeLimit.QuadPart==cpu);
}
// Assign the job at process creation, before executing any child instructions.
// The host owns non-inheritable job and process handles. A null sid is used only
// for the trusted crash-host test process (it is not an AppContainer worker).
static bool lab_start(const S&exe,const S&root,const wchar_t*mode,const S&sidstr,PSID sid,
                      H&job,H&process,H&thread){
 Attributes a;if(!a.init(sid?2:1))return false;
 HANDLE jobs[]={job.v};
 SECURITY_CAPABILITIES caps={};caps.AppContainerSid=sid;
 if(!UpdateProcThreadAttribute(a.p,0,PROC_THREAD_ATTRIBUTE_JOB_LIST,jobs,sizeof(jobs),nullptr,nullptr)||
    (sid&&!UpdateProcThreadAttribute(a.p,0,PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,&caps,sizeof(caps),nullptr,nullptr))){
  printf("lab_attribute_error=%lu\n",GetLastError());return false;
 }
 STARTUPINFOEXW si={};si.StartupInfo.cb=sizeof(si);si.lpAttributeList=a.p;
 S cmd=L"\""+exe+L"\" "+mode+L" \""+root+L"\" "+sidstr;
 std::vector<wchar_t>cl(cmd.begin(),cmd.end());cl.push_back(0);
 std::vector<wchar_t>env;if(!build_environment(env))return false;
 PROCESS_INFORMATION pi={};
 S cwd=sid?root+L"\\workspace":root;
 if(!CreateProcessW(exe.c_str(),cl.data(),nullptr,nullptr,FALSE,
    EXTENDED_STARTUPINFO_PRESENT|CREATE_SUSPENDED|CREATE_NO_WINDOW|CREATE_UNICODE_ENVIRONMENT,
    env.data(),cwd.c_str(),&si.StartupInfo,&pi)){
  printf("lab_create_error=%lu\n",GetLastError());return false;
 }
 process.v=pi.hProcess;thread.v=pi.hThread;
 return member_of(process.v,job.v)&&(!sid||token(process.v,sid));
}
static bool cleanup_lab(H&job,H&process){
 if(!process.v)return true;
 if(WaitForSingleObject(process.v,0)==WAIT_OBJECT_0)return true;
 if(job.v)TerminateJobObject(job.v,CleanupKilled);
 if(WaitForSingleObject(process.v,1000)!=WAIT_OBJECT_0)TerminateProcess(process.v,CleanupKilled);
 return WaitForSingleObject(process.v,5000)==WAIT_OBJECT_0;
}
static bool exit_code(HANDLE process,DWORD code,DWORD wait){
 DWORD actual=0;
 return WaitForSingleObject(process,wait)==WAIT_OBJECT_0&&GetExitCodeProcess(process,&actual)&&actual==code;
}
static DWORD resource_worker(const S&sid,const S&mode){
 PSID expected=nullptr;if(!ConvertStringSidToSidW(sid.c_str(),&expected))return 21;
 bool good=token(GetCurrentProcess(),expected);LocalFree(expected);
 if(!good)return 22;
 if(mode==L"memory"){
  void* smallAllocation=VirtualAlloc(nullptr,8*MiB,MEM_RESERVE|MEM_COMMIT,PAGE_READWRITE);
  if(!smallAllocation)return 23;
  void* largeAllocation=VirtualAlloc(nullptr,80*MiB,MEM_RESERVE|MEM_COMMIT,PAGE_READWRITE);
  DWORD error=largeAllocation?ERROR_SUCCESS:GetLastError();
  bool largeReleased=!largeAllocation||VirtualFree(largeAllocation,0,MEM_RELEASE);
  bool smallReleased=VirtualFree(smallAllocation,0,MEM_RELEASE)!=FALSE;
  if(!largeReleased||!smallReleased)return 24;
  return largeAllocation?MemAllowed:(error?MemDenied:25);
 }
 if(mode==L"cpu"){
  ULONGLONG start=GetTickCount64();volatile unsigned value=1;
  while(GetTickCount64()-start<20000)
   for(unsigned i=0;i<100000;++i)value=value*1664525u+1013904223u;
  return 26; // normal exit is failure of the CPU-time test
 }
 return 27;
}
static bool memory_case(const S&exe,const S&root,PSID sid,const S&sidstr,SIZE_T cap,DWORD expected,const char*label){
 H job,process,thread;
 bool ready=lab_job(job,cap,0,true)&&lab_start(exe,root,L"memory",sidstr,sid,job,process,thread);
 bool ok=ready&&ResumeThread(thread.v)==1&&exit_code(process.v,expected,10000);
 bool exited=cleanup_lab(job,process)&&process.v;
 printf("%s=%d\n",label,ok&&exited);return ok&&exited;
}
static bool cpu_case(const S&exe,const S&root,PSID sid,const S&sidstr){
 H job,process,thread;
 bool ready=lab_job(job,64*MiB,CpuTicks,true)&&lab_start(exe,root,L"cpu",sidstr,sid,job,process,thread);
 bool ok=false;
 if(ready&&ResumeThread(thread.v)==1&&WaitForSingleObject(process.v,12000)==WAIT_OBJECT_0){
  FILETIME created={},ended={},kernel={},user={};ULARGE_INTEGER ticks={};
  JOBOBJECT_BASIC_ACCOUNTING_INFORMATION accounting={};DWORD code=0;
  if(GetProcessTimes(process.v,&created,&ended,&kernel,&user)&&GetExitCodeProcess(process.v,&code)&&
     QueryInformationJobObject(job.v,JobObjectBasicAccountingInformation,&accounting,sizeof(accounting),nullptr)){
   ticks.LowPart=user.dwLowDateTime;ticks.HighPart=user.dwHighDateTime;
   ok=ticks.QuadPart>=static_cast<ULONGLONG>(CpuTicks)&&accounting.TotalTerminatedProcesses>=1&&code!=26;
   printf("cpu_user_100ns=%llu\n",static_cast<unsigned long long>(ticks.QuadPart));
   printf("cpu_limit_terminations=%lu\n",accounting.TotalTerminatedProcesses);
  }
 }
 bool exited=cleanup_lab(job,process)&&process.v;
 printf("cpu_budget_terminated=%d\n",ok&&exited);return ok&&exited;
}
static bool wall_case(const S&exe,const S&root,PSID sid,const S&sidstr){
 H job,process,thread;
 bool ready=lab_job(job,64*MiB,0,true)&&lab_start(exe,root,L"hold",sidstr,sid,job,process,thread);
 bool ok=false;
 if(ready&&ResumeThread(thread.v)==1){
  ULONGLONG start=GetTickCount64();
  if(WaitForSingleObject(process.v,1000)==WAIT_TIMEOUT&&TerminateJobObject(job.v,WallKilled)){
   ok=exit_code(process.v,WallKilled,5000);
   printf("wall_elapsed_ms=%llu\n",static_cast<unsigned long long>(GetTickCount64()-start));
  }
 }
 bool exited=cleanup_lab(job,process)&&process.v;
 printf("wall_deadline_terminated=%d\n",ok&&exited);return ok&&exited;
}
// Trusted launcher owns the sole inner job handle. Publish the verified worker
// PID in the fresh fixture, then remain alive for the observer to terminate.
static DWORD crash_host(const S&root,const S&sidstr){
 PSID sid=nullptr;if(!ConvertStringSidToSidW(sidstr.c_str(),&sid))return 31;
 H job,process,thread;
 bool ready=lab_job(job,64*MiB,0,true)&&lab_start(root+L"\\worker-probe.exe",root,L"hold",sidstr,sid,job,process,thread);
 LocalFree(sid);
 if(!ready||ResumeThread(thread.v)!=1){cleanup_lab(job,process);return 32;}
 DWORD pid=GetProcessId(process.v),written=0;
 {
  H marker;marker.v=CreateFileW((root+L"\\crash-ready.bin").c_str(),GENERIC_WRITE,0,nullptr,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,nullptr);
  if(!pid||marker.v==INVALID_HANDLE_VALUE||!WriteFile(marker.v,&pid,sizeof(pid),&written,nullptr)||written!=sizeof(pid)){
   cleanup_lab(job,process);return 33;
  }
 }
 Sleep(20000);cleanup_lab(job,process);return 34;
}
static bool crash_case(const S&exe,const S&root,PSID sid,const S&sidstr){
 H guard,host,hostThread,child;
 // Outer job is an emergency fallback and remains open during the assertion.
 if(!lab_job(guard,0,0,false))return false;
 bool ready=lab_start(exe,root,L"crash-host",sidstr,nullptr,guard,host,hostThread);
 bool ok=false,observed=false;
 if(ready&&ResumeThread(hostThread.v)==1){
  ULONGLONG start=GetTickCount64();
  while(GetTickCount64()-start<5000&&WaitForSingleObject(host.v,0)==WAIT_TIMEOUT){
   H marker;marker.v=CreateFileW((root+L"\\crash-ready.bin").c_str(),GENERIC_READ,FILE_SHARE_READ,nullptr,OPEN_EXISTING,FILE_FLAG_OPEN_REPARSE_POINT,nullptr);
   if(marker.v!=INVALID_HANDLE_VALUE){
    DWORD pid=0,n=0;BY_HANDLE_FILE_INFORMATION info={};
    if(GetFileInformationByHandle(marker.v,&info)&&!(info.dwFileAttributes&(FILE_ATTRIBUTE_DIRECTORY|FILE_ATTRIBUTE_REPARSE_POINT))&&
       info.nFileSizeHigh==0&&info.nFileSizeLow==sizeof(pid)&&ReadFile(marker.v,&pid,sizeof(pid),&n,nullptr)&&n==sizeof(pid)&&
       pid&&pid!=GetProcessId(host.v)){
     child.v=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION|SYNCHRONIZE,FALSE,pid);
     observed=child.v&&token(child.v,sid)&&member_of(child.v,guard.v)&&
       WaitForSingleObject(child.v,200)==WAIT_TIMEOUT&&WaitForSingleObject(host.v,0)==WAIT_TIMEOUT;
    }
    break;
   }
   Sleep(25);
  }
  if(observed&&TerminateProcess(host.v,HostKilled)&&exit_code(host.v,HostKilled,5000)){
   DWORD code=STILL_ACTIVE;
   // The observer has not closed or terminated the outer guard job here.
   ok=WaitForSingleObject(child.v,5000)==WAIT_OBJECT_0&&GetExitCodeProcess(child.v,&code)&&code!=STILL_ACTIVE&&code!=13;
  }
 }
 printf("crash_worker_observed_alive=%d\n",observed);
 printf("crash_launcher_and_worker_exited=%d\n",ok);
 if(!ok)TerminateJobObject(guard.v,CleanupKilled);
 bool hostExited=cleanup_lab(guard,host);
 bool childExited=!child.v||WaitForSingleObject(child.v,5000)==WAIT_OBJECT_0;
 hostThread.close();host.close();child.close();
 JOBOBJECT_BASIC_ACCOUNTING_INFORMATION accounting={};
 bool empty=false;ULONGLONG end=GetTickCount64()+5000;
 do{
  empty=QueryInformationJobObject(guard.v,JobObjectBasicAccountingInformation,&accounting,sizeof(accounting),nullptr)&&accounting.ActiveProcesses==0;
  if(empty)break;
  Sleep(25);
 }while(GetTickCount64()<end);
 printf("crash_guard_empty=%d\n",empty);
 return ok&&hostExited&&childExited&&empty&&accounting.TotalProcesses>=2;
}
static bool lifecycle(const S&exe,const S&root,PSID sid,const S&sidstr){
 return memory_case(exe,root,sid,sidstr,128*MiB,MemAllowed,"memory_control_pass")&&
        memory_case(exe,root,sid,sidstr,64*MiB,MemDenied,"memory_cap_denied")&&
        cpu_case(exe,root,sid,sidstr)&&wall_case(exe,root,sid,sidstr)&&crash_case(exe,root,sid,sidstr);
}


// Phase 6C: separate host-side watchdog and one-way inherited stop pipe.
// Fixed lab budgets, not a hard real-time guarantee or a production broker.
static constexpr DWORD WatchCpuKilled=0xDA030001u, WatchWallKilled=0xDA030002u;
static constexpr DWORD StopKilled=0xDA030003u, DisconnectKilled=0xDA030004u;
static constexpr LONGLONG BackupCpuTicks=50000000LL;
static constexpr ULONGLONG WatchCpuMaxTicks=15000000ULL;
static bool user_ticks(HANDLE process,ULONGLONG& value){
 FILETIME created={},ended={},kernel={},user={};
 if(!GetProcessTimes(process,&created,&ended,&kernel,&user))return false;
 ULARGE_INTEGER ticks={};ticks.LowPart=user.dwLowDateTime;ticks.HighPart=user.dwHighDateTime;
 value=ticks.QuadPart;return true;
}
static bool empty_job(HANDLE job){
 const ULONGLONG start=GetTickCount64();
 JOBOBJECT_BASIC_ACCOUNTING_INFORMATION a={};
 JOBOBJECT_BASIC_PROCESS_ID_LIST ids={};
 do{
  if(!QueryInformationJobObject(job,JobObjectBasicAccountingInformation,&a,sizeof(a),nullptr)){
   printf("termination_accounting_error=%lu\n",GetLastError());return false;
  }
  if(a.ActiveProcesses==0){
   if(!QueryInformationJobObject(job,JobObjectBasicProcessIdList,&ids,sizeof(ids),nullptr)){
    DWORD err=GetLastError();
    if(err!=ERROR_MORE_DATA){printf("termination_pid_list_error=%lu\n",err);return false;}
   }else if(a.TotalProcesses>=1&&ids.NumberOfAssignedProcesses==0&&ids.NumberOfProcessIdsInList==0){
    printf("termination_job_total=%lu\n",a.TotalProcesses);
    printf("termination_job_active=%lu\n",a.ActiveProcesses);
    printf("termination_job_assigned=%lu\n",ids.NumberOfAssignedProcesses);
    printf("termination_job_listed=%lu\n",ids.NumberOfProcessIdsInList);
    return true;
   }
  }
  Sleep(10);
 }while(GetTickCount64()-start<1000);
 printf("termination_accounting_timeout_total=%lu\n",a.TotalProcesses);
 printf("termination_accounting_timeout_active=%lu\n",a.ActiveProcesses);
 printf("termination_accounting_timeout_assigned=%lu\n",ids.NumberOfAssignedProcesses);
 printf("termination_accounting_timeout_listed=%lu\n",ids.NumberOfProcessIdsInList);
 return false;
}
// Verify actual exit and final CPU sample before releasing our own process
// references; only then query the retained job's accounting and PID list.
// TotalProcesses is lifetime association count, not the active-process cap.
static bool kill_verified(H&job,H&process,H&thread,DWORD reason,ULONGLONG*finalTicks=nullptr){
 if(!TerminateJobObject(job.v,reason)){
  printf("termination_call_error=%lu\n",GetLastError());return false;
 }
 DWORD wait=WaitForSingleObject(process.v,1000);
 if(wait!=WAIT_OBJECT_0){
  DWORD err=wait==WAIT_FAILED?GetLastError():0;
  printf("termination_wait_result=%lu\ntermination_wait_error=%lu\n",wait,err);return false;
 }
 DWORD actual=0;
 if(!GetExitCodeProcess(process.v,&actual)){
  printf("termination_exit_query_error=%lu\n",GetLastError());return false;
 }
 printf("termination_exit_code=0x%08lX\n",actual);
 if(actual!=reason){printf("termination_expected_exit_code=0x%08lX\n",reason);return false;}
 if(finalTicks&&!user_ticks(process.v,*finalTicks)){
  printf("termination_cpu_query_error=%lu\n",GetLastError());return false;
 }
 if(!CloseHandle(thread.v)){
  printf("termination_thread_close_error=%lu\n",GetLastError());return false;
 }
 thread.v=nullptr;
 if(!CloseHandle(process.v)){
  printf("termination_process_close_error=%lu\n",GetLastError());return false;
 }
 process.v=nullptr;
 return empty_job(job.v);
}
static bool watchdog_case(const S&exe,const S&root,PSID sid,const S&sidstr,bool cpu){
 H job,process,thread;
 bool ready=lab_job(job,64*MiB,BackupCpuTicks,true)&&lab_start(exe,root,cpu?L"cpu":L"hold",sidstr,sid,job,process,thread);
 bool ok=false;ULONGLONG ticks=0,elapsed=0;
 if(ready&&ResumeThread(thread.v)==1){
  const ULONGLONG start=GetTickCount64();
  for(;;){
   DWORD wait=WaitForSingleObject(process.v,20);
   if(wait!=WAIT_TIMEOUT||!user_ticks(process.v,ticks))break;
   elapsed=GetTickCount64()-start;
   if(cpu&&ticks>=static_cast<ULONGLONG>(CpuTicks)){
    const ULONGLONG trigger=ticks;
    ticks=0; // never present the pre-termination sample as final CPU time
    ok=kill_verified(job,process,thread,WatchCpuKilled,&ticks)&&
       ticks>=static_cast<ULONGLONG>(CpuTicks)&&ticks<=WatchCpuMaxTicks;
    if(!ok)printf("watchdog_cpu_trigger_100ns=%llu\n",static_cast<unsigned long long>(trigger));
    break;
   }
   if(!cpu&&elapsed>=1000){
    ok=kill_verified(job,process,thread,WatchWallKilled);
    elapsed=GetTickCount64()-start;
    ok=ok&&elapsed<=2000;
    break;
   }
   if(elapsed>=10000||(!cpu&&ticks>=static_cast<ULONGLONG>(CpuTicks)))break;
  }
 }
 bool exited=cleanup_lab(job,process);
 if(cpu)printf("watchdog_cpu_user_100ns=%llu\n",static_cast<unsigned long long>(ticks));
 else printf("watchdog_wall_elapsed_ms=%llu\n",static_cast<unsigned long long>(elapsed));
 printf("%s=%d\n",cpu?"watchdog_cpu_pass":"watchdog_wall_pass",ok&&exited);
 return ok&&exited;
}
enum class Control { Idle, Stop, Disconnect, Invalid };
static Control read_control(HANDLE pipe){
 DWORD available=0;
 if(!PeekNamedPipe(pipe,nullptr,0,nullptr,&available,nullptr)){
  DWORD err=GetLastError();
  return (err==ERROR_BROKEN_PIPE||err==ERROR_PIPE_NOT_CONNECTED||err==ERROR_NO_DATA)?Control::Disconnect:Control::Invalid;
 }
 if(available==0)return Control::Idle;
 if(available!=1)return Control::Invalid;
 char value=0;DWORD read=0;
 if(!ReadFile(pipe,&value,1,&read,nullptr)||read!=1||value!='S')return Control::Invalid;
 return Control::Stop;
}
static bool control_case(const S&exe,const S&root,PSID sid,const S&sidstr,bool disconnect){
 // Never launch when the supervisor's dedicated pipe is absent or pre-stopped.
 HANDLE pipe=GetStdHandle(STD_INPUT_HANDLE);
 if(!pipe||pipe==INVALID_HANDLE_VALUE||GetFileType(pipe)!=FILE_TYPE_PIPE||read_control(pipe)!=Control::Idle)return false;
 H job,process,thread;
 bool ready=lab_job(job,64*MiB,BackupCpuTicks,true)&&lab_start(exe,root,L"hold",sidstr,sid,job,process,thread);
 bool alive=ready&&ResumeThread(thread.v)==1&&WaitForSingleObject(process.v,100)==WAIT_TIMEOUT;
 printf("control_worker_alive=%d\n",alive);fflush(stdout);
 bool signaled=false,confirmed=false;Control reason=Control::Invalid;
 if(alive){
  const ULONGLONG start=GetTickCount64();
  for(;;){
   // Independent of the Rust controller's normal request channel.
   reason=read_control(pipe);
   if(reason!=Control::Idle){
    signaled=reason==(disconnect?Control::Disconnect:Control::Stop);
    DWORD code=reason==Control::Stop?StopKilled:reason==Control::Disconnect?DisconnectKilled:CleanupKilled;
    confirmed=kill_verified(job,process,thread,code);
    break;
   }
   ULONGLONG ticks=0;
   if(GetTickCount64()-start>=10000||!user_ticks(process.v,ticks)||ticks>=static_cast<ULONGLONG>(CpuTicks)||
      WaitForSingleObject(process.v,20)!=WAIT_TIMEOUT)break;
  }
 }
 bool exited=cleanup_lab(job,process);
 printf("%s=%d\n",disconnect?"control_disconnect_received":"control_stop_received",signaled);
 printf("control_worker_exited=%d\n",confirmed&&exited);
 printf("control_job_empty=%d\n",confirmed&&exited);fflush(stdout);
 return alive&&signaled&&confirmed&&exited;
}



// Phase 6E: application-owned, fixed synthetic worker only. Control is an
// inherited stop/EOF pipe; no arbitrary command, filesystem or network input.
// A separate native deadline applies even if the dashboard stops polling.
static bool dashboard_case(const S&exe,const S&root,PSID sid,const S&sidstr,bool hold){
 HANDLE pipe=GetStdHandle(STD_INPUT_HANDLE);
 if(!pipe||pipe==INVALID_HANDLE_VALUE||GetFileType(pipe)!=FILE_TYPE_PIPE||read_control(pipe)!=Control::Idle)return false;
 H job,process,thread;
 bool ready=lab_job(job,64*MiB,BackupCpuTicks,true)&&lab_start(exe,root,hold?L"hold":L"count",sidstr,sid,job,process,thread);
 if(!ready||read_control(pipe)!=Control::Idle||ResumeThread(thread.v)!=1){
  cleanup_lab(job,process);return false;
 }
 const ULONGLONG start=GetTickCount64();
 DWORD pid=GetProcessId(process.v);
 if(!pid){cleanup_lab(job,process);return false;}
 printf("dashboard_worker_pid=%lu\n",pid);
 printf("dashboard_token_job_verified=1\n");fflush(stdout);
 if(hold){
  if(WaitForSingleObject(process.v,100)!=WAIT_TIMEOUT){cleanup_lab(job,process);return false;}
  printf("dashboard_worker_alive=1\n");fflush(stdout);
 }
 const char*reason="invalid";bool ok=false;
 for(;;){
  Control control=read_control(pipe);
  if(control!=Control::Idle){
   reason=control==Control::Stop?"stop":control==Control::Disconnect?"disconnect":"invalid";
   DWORD code=control==Control::Stop?StopKilled:control==Control::Disconnect?DisconnectKilled:CleanupKilled;
   ok=kill_verified(job,process,thread,code)&&control!=Control::Invalid;
   break;
  }
  DWORD wait=WaitForSingleObject(process.v,20);
  if(wait==WAIT_OBJECT_0){
   DWORD code=0;
   if(!hold&&GetExitCodeProcess(process.v,&code)&&code==0xDA010003u){
    printf("termination_exit_code=0x%08lX\n",code);
    thread.close();process.close();ok=empty_job(job.v);reason="count";
   }
   break;
  }
  if(wait!=WAIT_TIMEOUT)break;
  ULONGLONG ticks=0;
  if(!user_ticks(process.v,ticks))break;
  if(ticks>=static_cast<ULONGLONG>(CpuTicks)){
   reason="cpu";ok=kill_verified(job,process,thread,WatchCpuKilled,&ticks)&&ticks>=static_cast<ULONGLONG>(CpuTicks)&&ticks<=WatchCpuMaxTicks;break;
  }
  if(GetTickCount64()-start>=(hold?20000u:5000u)){
   reason="wall";ok=kill_verified(job,process,thread,WatchWallKilled);break;
  }
 }
 bool exited=cleanup_lab(job,process);
 printf("dashboard_reason=%s\n",reason);
 printf("dashboard_worker_exited=%d\n",ok&&exited);
 fflush(stdout);
 return ok&&exited;
}

// Phase 6D: owner-run network lab. Only fixed synthetic payloads, numeric
// endpoints selected by this trusted host, and one fixed public DNS name.
// Neither network modes nor arbitrary addresses are exposed to app IPC.
static constexpr DWORD NetOk=0xDA040001u, NetDenied=0xDA040002u, NetTimeout=0xDA040003u;
static constexpr DWORD NetNoAnswer=0xDA040004u, NetPostSend=0xDA040005u;
static constexpr DWORD NetError=0xDA050000u, NetInternal=0xDA060001u;
static constexpr char NetMarker[]="DAKZO-NETWORK-CONTROL-v1";
static constexpr char NetRestrictedMarker[]="DAKZO-NETWORK-RESTRICTED-v1";
struct Socket {
 SOCKET v=INVALID_SOCKET;
 Socket()=default; Socket(const Socket&)=delete; Socket& operator=(const Socket&)=delete;
 ~Socket(){if(v!=INVALID_SOCKET)closesocket(v);}
};
struct Winsock {
 WSADATA data={};bool ok=false;
 Winsock(){ok=WSAStartup(MAKEWORD(2,2),&data)==0;}
 ~Winsock(){if(ok)WSACleanup();}
};
struct Endpoint {sockaddr_storage addr={};int length=0;};
static bool endpoint(const S&address,unsigned port,Endpoint&out){
 if(port>65535)return false;
 sockaddr_in v4={};v4.sin_family=AF_INET;v4.sin_port=htons(static_cast<u_short>(port));
 if(InetPtonW(AF_INET,address.c_str(),&v4.sin_addr)==1){
  memcpy(&out.addr,&v4,sizeof(v4));out.length=sizeof(v4);return true;
 }
 sockaddr_in6 v6={};v6.sin6_family=AF_INET6;v6.sin6_port=htons(static_cast<u_short>(port));
 if(InetPtonW(AF_INET6,address.c_str(),&v6.sin6_addr)==1){
  memcpy(&out.addr,&v6,sizeof(v6));out.length=sizeof(v6);return true;
 }
 return false;
}
static const sockaddr* sa(const Endpoint&e){return reinterpret_cast<const sockaddr*>(&e.addr);}
static unsigned endpoint_port(const Endpoint&e){
 return e.addr.ss_family==AF_INET?ntohs(reinterpret_cast<const sockaddr_in*>(&e.addr)->sin_port):
  ntohs(reinterpret_cast<const sockaddr_in6*>(&e.addr)->sin6_port);
}
static DWORD net_error(int e){
 if(e==WSAEACCES||e==ERROR_ACCESS_DENIED)return NetDenied;
 if(e==WSAETIMEDOUT)return NetTimeout;
 return NetError|(static_cast<DWORD>(e)&0xffffu);
}
static bool open_socket(Socket&s,int family,bool udp){
 s.v=WSASocketW(family,udp?SOCK_DGRAM:SOCK_STREAM,udp?IPPROTO_UDP:IPPROTO_TCP,nullptr,0,WSA_FLAG_NO_HANDLE_INHERIT);
 return s.v!=INVALID_SOCKET;
}
static int read_ready(SOCKET s,DWORD ms){
 fd_set reads;FD_ZERO(&reads);FD_SET(s,&reads);
 timeval timeout={static_cast<long>(ms/1000),static_cast<long>((ms%1000)*1000)};
 return select(0,&reads,nullptr,nullptr,&timeout);
}
static DWORD tcp_probe(const Endpoint&e){
 Socket s;if(!open_socket(s,e.addr.ss_family,false))return net_error(WSAGetLastError());
 u_long enabled=1;if(ioctlsocket(s.v,FIONBIO,&enabled)!=0)return net_error(WSAGetLastError());
 if(connect(s.v,sa(e),e.length)==0)return NetOk;
 int err=WSAGetLastError();
 if(err!=WSAEWOULDBLOCK&&err!=WSAEINPROGRESS&&err!=WSAEALREADY)return net_error(err);
 fd_set writes,errors;FD_ZERO(&writes);FD_ZERO(&errors);FD_SET(s.v,&writes);FD_SET(s.v,&errors);
 timeval timeout={2,0};
 int n=select(0,nullptr,&writes,&errors,&timeout);
 if(n==0)return NetTimeout;
 if(n==SOCKET_ERROR)return net_error(WSAGetLastError());
 int len=sizeof(err);
 if(getsockopt(s.v,SOL_SOCKET,SO_ERROR,reinterpret_cast<char*>(&err),&len)!=0)return net_error(WSAGetLastError());
 if(err)return net_error(err);
 return FD_ISSET(s.v,&writes)&&!FD_ISSET(s.v,&errors)?NetOk:NetInternal;
}
// Per-fixture transaction IDs distinguish the two controls and the restricted
// probe in a separately authorized, narrowly filtered NIC capture.
static bool dns_id(const S&root,const S&mode,unsigned&value){
 if(root.size()<32)return false;
 const S nonce=root.substr(root.size()-32);
 unsigned base=0;
 for(size_t i=0;i<nonce.size();++i){
  wchar_t ch=nonce[i];unsigned digit=0;
  if(ch>=L'0'&&ch<=L'9')digit=static_cast<unsigned>(ch-L'0');
  else if(ch>=L'a'&&ch<=L'f')digit=static_cast<unsigned>(ch-L'a'+10);
  else return false;
  if(i<4)base=base*16+digit;
 }
 if(mode==L"dns-before")value=base;
 else if(mode==L"dns-worker")value=base^0x4000u;
 else if(mode==L"dns-after")value=base^0x8000u;
 else return false;
 return true;
}
static DWORD udp_probe(const Endpoint&e,bool dns,bool restricted,unsigned transaction){
 Socket s;if(!open_socket(s,e.addr.ss_family,true))return net_error(WSAGetLastError());
 // A UDP socket connect does not establish a transport connection. Only a
 // denial before send is accepted as direct public DNS egress denial.
 if(connect(s.v,sa(e),e.length)!=0)return net_error(WSAGetLastError());
 DWORD timeout=2000;
 if(setsockopt(s.v,SOL_SOCKET,SO_SNDTIMEO,reinterpret_cast<const char*>(&timeout),sizeof(timeout))!=0)return NetInternal;
 const unsigned char query[]={static_cast<unsigned char>(transaction>>8),static_cast<unsigned char>(transaction&255u),0x01,0x00,0x00,0x01,0,0,0,0,0,0,
  7,'e','x','a','m','p','l','e',3,'c','o','m',0,0,1,0,1};
 const char* payload=dns?reinterpret_cast<const char*>(query):restricted?NetRestrictedMarker:NetMarker;
 int length=dns?static_cast<int>(sizeof(query)):restricted?static_cast<int>(sizeof(NetRestrictedMarker)-1):static_cast<int>(sizeof(NetMarker)-1);
 int n=send(s.v,payload,length,0);
 if(n==SOCKET_ERROR)return net_error(WSAGetLastError());
 if(n!=length)return NetPostSend;
 if(!dns)return NetOk;
 // A matching DNS answer is a positive control, not an authentication claim.
 // A response timeout after send is never counted as public egress denial.
 if(read_ready(s.v,2000)!=1)return NetPostSend;
 unsigned char reply[512]={};
 n=recv(s.v,reinterpret_cast<char*>(reply),sizeof(reply),0);
 if(n<static_cast<int>(sizeof(query))||reply[0]!=query[0]||reply[1]!=query[1]||
    !(reply[2]&0x80)||(reply[2]&0x02)||(reply[3]&0x0f)||reply[4]!=0||reply[5]!=1||
    (reply[6]==0&&reply[7]==0)||memcmp(reply+12,query+12,sizeof(query)-12)!=0)return NetPostSend;
 return NetOk;
}
static DWORD resolver_probe(){
 PDNS_RECORDW records=nullptr;
 DNS_STATUS status=DnsQuery_W(L"example.com.",DNS_TYPE_A,
  DNS_QUERY_BYPASS_CACHE|DNS_QUERY_NO_HOSTS_FILE|DNS_QUERY_NO_NETBT|DNS_QUERY_NO_MULTICAST|DNS_QUERY_TREAT_AS_FQDN,
  nullptr,&records,nullptr);
 bool address=false;
 if(status==ERROR_SUCCESS)for(auto r=records;r;r=r->pNext)if(r->wType==DNS_TYPE_A)address=true;
 if(records)DnsRecordListFree(records,DnsFreeRecordList);
 if(status==ERROR_SUCCESS)return address?NetOk:NetNoAnswer;
 if(status==ERROR_ACCESS_DENIED||status==WSAEACCES)return NetDenied;
 if(status==DNS_ERROR_RCODE_NAME_ERROR||status==DNS_INFO_NO_RECORDS||status==WSAHOST_NOT_FOUND||status==WSANO_DATA)return NetNoAnswer;
 return net_error(static_cast<int>(status));
}
static bool private_v4(const IN_ADDR&address){
 const DWORD ip=ntohl(address.S_un.S_addr);
 return (ip&0xff000000u)==0x0a000000u||(ip&0xfff00000u)==0xac100000u||(ip&0xffff0000u)==0xc0a80000u;
}
static bool private_interface(S&out){
 ULONG bytes=15000;
 const ULONG flags=GAA_FLAG_SKIP_ANYCAST|GAA_FLAG_SKIP_MULTICAST|GAA_FLAG_SKIP_DNS_SERVER;
 for(int attempt=0;attempt<3&&bytes<=1024*1024;++attempt){
  std::vector<BYTE> buffer(bytes);
  auto* adapters=reinterpret_cast<IP_ADAPTER_ADDRESSES*>(buffer.data());
  ULONG result=GetAdaptersAddresses(AF_INET,flags,nullptr,adapters,&bytes);
  if(result==ERROR_BUFFER_OVERFLOW)continue;
  if(result!=NO_ERROR)return false;
  for(auto a=adapters;a;a=a->Next){
   if(a->OperStatus!=IfOperStatusUp||(a->IfType!=IF_TYPE_ETHERNET_CSMACD&&a->IfType!=IF_TYPE_IEEE80211))continue;
   for(auto u=a->FirstUnicastAddress;u;u=u->Next){
    if(!u->Address.lpSockaddr||u->Address.iSockaddrLength<static_cast<int>(sizeof(sockaddr_in))||
       u->Address.lpSockaddr->sa_family!=AF_INET||u->DadState!=IpDadStatePreferred)continue;
    auto v4=reinterpret_cast<const sockaddr_in*>(u->Address.lpSockaddr);
    wchar_t text[INET_ADDRSTRLEN]={};
    if(private_v4(v4->sin_addr)&&InetNtopW(AF_INET,const_cast<IN_ADDR*>(&v4->sin_addr),text,INET_ADDRSTRLEN)){
     out=text;return true;
    }
   }
  }
  return false;
 }
 return false;
}
static bool allowed_endpoint(const S&mode,const S&address,unsigned port){
 if(mode==L"resolver")return address==L"none"&&port==0;
 if(mode==L"dns-before"||mode==L"dns-worker"||mode==L"dns-after")return address==L"1.1.1.1"&&port==53;
 if(mode!=L"tcp"&&mode!=L"udp")return false;
 if(address==L"1.1.1.1")return mode==L"tcp"&&port==443;
 if(!port)return false;
 if(address==L"127.0.0.1"||address==L"::1")return true;
 IN_ADDR v4={};return InetPtonW(AF_INET,address.c_str(),&v4)==1&&private_v4(v4);
}
static DWORD network_child(const S&kind,const S&mode,const S&address,const S&portText,const S&root,const S&sidstr){
 if(portText.empty()||portText.size()>5)return NetInternal;
 unsigned port=0;for(wchar_t ch:portText){if(ch<L'0'||ch>L'9')return NetInternal;port=port*10+static_cast<unsigned>(ch-L'0');}
 if(port>65535)return NetInternal;
 if(kind==L"net-restricted"){
  PSID expected=nullptr;if(!ConvertStringSidToSidW(sidstr.c_str(),&expected))return NetInternal;
  bool good=token(GetCurrentProcess(),expected);LocalFree(expected);if(!good)return NetInternal;
 }else if(kind==L"net-control"){
  H t;DWORD value=1,n=0;
  if(!OpenProcessToken(GetCurrentProcess(),TOKEN_QUERY,&t.v)||
     !GetTokenInformation(t.v,TokenIsAppContainer,&value,sizeof(value),&n)||value!=0)return NetInternal;
 }else return NetInternal;
 Winsock w;if(!w.ok||!allowed_endpoint(mode,address,port))return NetInternal;
 if(mode==L"resolver")return resolver_probe();
 Endpoint e;if(!endpoint(address,port,e))return NetInternal;
 const bool restricted=kind==L"net-restricted";
 const bool dns=mode==L"dns-before"||mode==L"dns-worker"||mode==L"dns-after";
 unsigned transaction=0;
 if(dns&&((mode==L"dns-worker")!=restricted||!dns_id(root,mode,transaction)))return NetInternal;
 return mode==L"tcp"?tcp_probe(e):udp_probe(e,dns,restricted,transaction);
}
static DWORD launch_network(const S&exe,const S&root,PSID sid,const S&sidstr,const S&mode,const S&address,unsigned port,bool restricted){
 H job,process,thread;
 const S cmd=(restricted?L"net-restricted ":L"net-control ")+mode+L" "+address+L" "+std::to_wstring(port);
 bool ready=lab_job(job,64*MiB,BackupCpuTicks,true)&&lab_start(exe,root,cmd.c_str(),sidstr,restricted?sid:nullptr,job,process,thread);
 DWORD code=NetInternal;
 bool ended=ready&&ResumeThread(thread.v)==1&&WaitForSingleObject(process.v,8000)==WAIT_OBJECT_0&&GetExitCodeProcess(process.v,&code);
 bool exited=cleanup_lab(job,process);
 if(!ended||!exited)return NetInternal;
 // Release our own handles before checking active membership. As in 6C,
 // lifetime association count is not the concurrent process count.
 thread.close();process.close();
 JOBOBJECT_BASIC_ACCOUNTING_INFORMATION accounting={};JOBOBJECT_BASIC_PROCESS_ID_LIST ids={};
 const ULONGLONG start=GetTickCount64();
 do{
  if(QueryInformationJobObject(job.v,JobObjectBasicAccountingInformation,&accounting,sizeof(accounting),nullptr)&&
     accounting.ActiveProcesses==0&&accounting.TotalProcesses>=1&&
     QueryInformationJobObject(job.v,JobObjectBasicProcessIdList,&ids,sizeof(ids),nullptr)&&
     ids.NumberOfAssignedProcesses==0&&ids.NumberOfProcessIdsInList==0)return code;
  Sleep(10);
 }while(GetTickCount64()-start<1000);
 return NetInternal;
}
static bool local_sink(Socket&sink,Endpoint&e,bool udp){
 if(!open_socket(sink,e.addr.ss_family,udp))return false;
 BOOL exclusive=TRUE;
 if(setsockopt(sink.v,SOL_SOCKET,SO_EXCLUSIVEADDRUSE,reinterpret_cast<const char*>(&exclusive),sizeof(exclusive))!=0)return false;
 if(e.addr.ss_family==AF_INET6){
  DWORD only=1;if(setsockopt(sink.v,IPPROTO_IPV6,IPV6_V6ONLY,reinterpret_cast<const char*>(&only),sizeof(only))!=0)return false;
 }
 if(bind(sink.v,sa(e),e.length)!=0)return false;
 if(!udp&&listen(sink.v,4)!=0)return false;
 return getsockname(sink.v,reinterpret_cast<sockaddr*>(&e.addr),&e.length)==0&&endpoint_port(e)!=0;
}
static bool receive_control(SOCKET sink,bool udp){
 if(read_ready(sink,1000)!=1)return false;
 if(!udp){Socket accepted;accepted.v=accept(sink,nullptr,nullptr);return accepted.v!=INVALID_SOCKET;}
 char data[64]={};
 int n=recvfrom(sink,data,sizeof(data),0,nullptr,nullptr);
 return n==static_cast<int>(sizeof(NetMarker)-1)&&memcmp(data,NetMarker,sizeof(NetMarker)-1)==0;
}
static bool local_case(const S&exe,const S&root,PSID sid,const S&sidstr,const char*label,const S&address,bool udp){
 Endpoint e;Socket sink;
 bool setup=endpoint(address,0,e)&&local_sink(sink,e,udp);
 DWORD before=NetInternal,worker=NetInternal,after=NetInternal;bool clear=false,beforeSeen=false,afterSeen=false;
 if(setup){
  const unsigned port=endpoint_port(e);const S mode=udp?L"udp":L"tcp";
  before=launch_network(exe,root,sid,sidstr,mode,address,port,false);
  beforeSeen=before==NetOk&&receive_control(sink.v,udp)&&read_ready(sink.v,0)==0;
  if(beforeSeen){
   worker=launch_network(exe,root,sid,sidstr,mode,address,port,true);
   // No TCP accept or UDP datagram may be queued during/after the worker.
   clear=read_ready(sink.v,300)==0;
   if(clear){
    after=launch_network(exe,root,sid,sidstr,mode,address,port,false);
    afterSeen=after==NetOk&&receive_control(sink.v,udp)&&read_ready(sink.v,300)==0;
   }
  }
 }
 // A UDP send can be accepted by the local socket stack but silently
 // dropped. Here the controlled receiver proves non-delivery, not API denial.
 // A local TCP timeout counts only with independently working before/after
 // receiver controls and no queued connection. This is bounded connection
 // non-establishment, not an explicit permission denial.
 bool denied=worker==NetDenied||(udp&&worker==NetOk)||(!udp&&worker==NetTimeout);
 bool ok=setup&&beforeSeen&&clear&&afterSeen&&denied;
 printf("network_case=%s,before=0x%08lX,worker=0x%08lX,after=0x%08lX,receiver_before=%d,receiver_clear=%d,receiver_after=%d,pass=%d\n",
  label,before,worker,after,beforeSeen,clear,afterSeen,ok);fflush(stdout);
 return ok;
}
static bool public_case(const S&exe,const S&root,PSID sid,const S&sidstr,const char*label,const S&mode,const S&address,unsigned port){
 const bool dns=mode==L"dns";
 DWORD before=launch_network(exe,root,sid,sidstr,dns?L"dns-before":mode,address,port,false);
 DWORD worker=NetInternal,after=NetInternal;
 if(before==NetOk){
  worker=launch_network(exe,root,sid,sidstr,dns?L"dns-worker":mode,address,port,true);
  after=launch_network(exe,root,sid,sidstr,dns?L"dns-after":mode,address,port,false);
 }
 // No remote observer: require explicit permission denial for direct TCP
 // and direct DNS. Resolver no-answer is only resolution evidence.
 bool denied=worker==NetDenied||(mode==L"resolver"&&worker==NetNoAnswer);
 bool ok=before==NetOk&&after==NetOk&&denied;
 printf("network_case=%s,before=0x%08lX,worker=0x%08lX,after=0x%08lX,pass=%d\n",label,before,worker,after,ok);fflush(stdout);
 return ok;
}
static bool network_lab(const S&exe,const S&root,PSID sid,const S&sidstr){
 Winsock w;if(!w.ok){printf("network_startup_failed=1\n");return false;}
 unsigned before=0,worker=0,after=0;
 if(!dns_id(root,L"dns-before",before)||!dns_id(root,L"dns-worker",worker)||!dns_id(root,L"dns-after",after))return false;
 printf("network_dns_ids=0x%04X,0x%04X,0x%04X\n",before,worker,after);fflush(stdout);
 bool ok=true;
 // Do not short-circuit unrelated cases: preserve all available diagnostics.
 ok=local_case(exe,root,sid,sidstr,"loopback4_tcp",L"127.0.0.1",false)&&ok;
 ok=local_case(exe,root,sid,sidstr,"loopback4_udp",L"127.0.0.1",true)&&ok;
 ok=local_case(exe,root,sid,sidstr,"loopback6_tcp",L"::1",false)&&ok;
 ok=local_case(exe,root,sid,sidstr,"loopback6_udp",L"::1",true)&&ok;
 S address;
 if(private_interface(address)){
  ok=local_case(exe,root,sid,sidstr,"private4_tcp",address,false)&&ok;
  ok=local_case(exe,root,sid,sidstr,"private4_udp",address,true)&&ok;
 }else{printf("network_private_interface_unavailable=1\n");fflush(stdout);ok=false;}
 ok=public_case(exe,root,sid,sidstr,"public4_tcp",L"tcp",L"1.1.1.1",443)&&ok;
 ok=public_case(exe,root,sid,sidstr,"public4_dns_udp",L"dns",L"1.1.1.1",53)&&ok;
 ok=public_case(exe,root,sid,sidstr,"system_dns_resolution",L"resolver",L"none",0)&&ok;
 return ok;
}

int wmain(int argc,wchar_t**argv){
 if(argc==7&&(S(argv[1])==L"net-control"||S(argv[1])==L"net-restricted"))
   return static_cast<int>(network_child(argv[1],argv[2],argv[3],argv[4],argv[5],argv[6]));
 if(argc==4&&(S(argv[1])==L"count"||S(argv[1])==L"hold"))
   return static_cast<int>(worker(argv[2],argv[3],S(argv[1])==L"hold"));
 if(argc==4&&(S(argv[1])==L"memory"||S(argv[1])==L"cpu"))
   return static_cast<int>(resource_worker(argv[3],argv[1]));
 if(argc==4&&S(argv[1])==L"crash-host")return static_cast<int>(crash_host(argv[2],argv[3]));
 bool extended=argc==4&&S(argv[3])==L"--lifecycle";
 bool watchdog=argc==4&&S(argv[3])==L"--watchdog-lab";
 bool stop=argc==4&&S(argv[3])==L"--stop-lab";
 bool disconnect=argc==4&&S(argv[3])==L"--disconnect-lab";
 bool network=argc==4&&S(argv[3])==L"--network-lab";
 bool dashboardCount=argc==4&&S(argv[3])==L"--dashboard-count";
 bool dashboardHold=argc==4&&S(argv[3])==L"--dashboard-hold";
 bool dashboard=dashboardCount||dashboardHold;
 if(argc!=3&&!extended&&!watchdog&&!stop&&!disconnect&&!network&&!dashboard)return 2;
 S root=argv[1],name=argv[2],exe=root+L"\\worker-probe.exe";
 if(name.rfind(L"DakzoWorkerLab.",0)!=0||count(root)!=3)return 3;
 PSID sid=nullptr;
 HRESULT hr=CreateAppContainerProfile(name.c_str(),name.c_str(),L"Dakzo synthetic worker lab",nullptr,0,&sid);
 if(FAILED(hr)){printf("profile_error=0x%08lX\n",static_cast<unsigned long>(hr));return 4;}
 LPWSTR st=nullptr;bool counted=false,killed=false,lifecycleOk=false,stopLabOk=false;
 DWORD rights=FILE_GENERIC_READ|FILE_GENERIC_EXECUTE;
 bool allowed=ConvertSidToStringSidW(sid,&st)&&grant(root,sid,rights)&&grant(exe,sid,rights)&&grant(root+L"\\workspace",sid,rights);
 for(const wchar_t* f:{L"alpha.txt",L"beta.txt",L"gamma.txt"}){
   if(allowed)allowed=grant(root+L"\\workspace\\"+f,sid,FILE_GENERIC_READ);
 }
 if(allowed){
  if(dashboard)stopLabOk=dashboard_case(exe,root,sid,st,dashboardHold);
  else if(network)stopLabOk=network_lab(exe,root,sid,st);
  else if(extended)lifecycleOk=lifecycle(exe,root,sid,st);
  else if(watchdog)stopLabOk=watchdog_case(exe,root,sid,st,true)&&watchdog_case(exe,root,sid,st,false);
  else if(stop||disconnect)stopLabOk=control_case(exe,root,sid,st,disconnect);
  else{counted=run(exe,root,sid,st,false);if(counted)killed=run(exe,root,sid,st,true);}
 }
 if(st)LocalFree(st);FreeSid(sid);
 hr=DeleteAppContainerProfile(name.c_str());
 printf("profile_cleanup=0x%08lX\n",static_cast<unsigned long>(hr));
 bool stopMode=watchdog||stop||disconnect;
 bool ok=((stopMode||network||dashboard)?stopLabOk:extended?lifecycleOk:(counted&&killed))&&SUCCEEDED(hr);
 printf(dashboard?"dashboard_native_pass=%d\n":network?"network_lab_pass=%d\n":stopMode?"stop_lab_pass=%d\n":extended?"lifecycle_pass=%d\n":"native_pass=%d\n",ok);return ok?0:5;
}
