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

int wmain(int argc,wchar_t**argv){
 if(argc==4&&(S(argv[1])==L"count"||S(argv[1])==L"hold"))
   return static_cast<int>(worker(argv[2],argv[3],S(argv[1])==L"hold"));
 if(argc==4&&(S(argv[1])==L"memory"||S(argv[1])==L"cpu"))
   return static_cast<int>(resource_worker(argv[3],argv[1]));
 if(argc==4&&S(argv[1])==L"crash-host")return static_cast<int>(crash_host(argv[2],argv[3]));
 bool extended=argc==4&&S(argv[3])==L"--lifecycle";
 bool watchdog=argc==4&&S(argv[3])==L"--watchdog-lab";
 bool stop=argc==4&&S(argv[3])==L"--stop-lab";
 bool disconnect=argc==4&&S(argv[3])==L"--disconnect-lab";
 if(argc!=3&&!extended&&!watchdog&&!stop&&!disconnect)return 2;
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
  if(extended)lifecycleOk=lifecycle(exe,root,sid,st);
  else if(watchdog)stopLabOk=watchdog_case(exe,root,sid,st,true)&&watchdog_case(exe,root,sid,st,false);
  else if(stop||disconnect)stopLabOk=control_case(exe,root,sid,st,disconnect);
  else{counted=run(exe,root,sid,st,false);if(counted)killed=run(exe,root,sid,st,true);}
 }
 if(st)LocalFree(st);FreeSid(sid);
 hr=DeleteAppContainerProfile(name.c_str());
 printf("profile_cleanup=0x%08lX\n",static_cast<unsigned long>(hr));
 bool stopMode=watchdog||stop||disconnect;
 bool ok=(stopMode?stopLabOk:extended?lifecycleOk:(counted&&killed))&&SUCCEEDED(hr);
 printf(stopMode?"stop_lab_pass=%d\n":extended?"lifecycle_pass=%d\n":"native_pass=%d\n",ok);return ok?0:5;
}
