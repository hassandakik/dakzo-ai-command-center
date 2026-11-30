// Phase 10F preparation for roadmap 11A/11B. Standalone, synthetic-only lab.
// Keep the accepted native worker source byte-for-byte unchanged. Its former
// CLI is deliberately not exposed by this binary's entrypoint.
#define wmain phase10f_unused_legacy_entrypoint
#include "legacy-worker-probe.cpp"
#undef wmain
#include "security-policy.hpp"
#include <cwchar>
#include <initializer_list>
#include <tlhelp32.h>

namespace {
constexpr wchar_t SyntheticEnv[]=L"DAKZO_PHASE10F_SYNTHETIC_CANARY";
constexpr DWORD TreeKilled=0xDA100001u, ChildDenied=0xDA100002u;
constexpr DWORD BreakawayDenied=0xDA100003u, WorkerFailed=0xDA1000FFu;
// Distinct diagnostic exits; no diagnostic code substitutes for a pass.
constexpr DWORD LeafTokenFailed=0xDA100010u, LeafJobFailed=0xDA100011u;
constexpr DWORD LeafResumeFailed=0xDA100012u, LeafCleanupFailed=0xDA100013u;
constexpr DWORD UnexpectedChild=0xDA100014u, ParentNaturalExit=0xDA100015u;
constexpr DWORD SpawnFailureBase=0xDA110000u;
DWORD spawn_failure(DWORD error) {
    return SpawnFailureBase | (error<=0xFFFFu?error:0xFFFFu);
}
void print_exit(const char*label,DWORD code) {
    printf("%s_exit=0x%08lX\n",label,static_cast<unsigned long>(code));
    if((code&0xFFFF0000u)==SpawnFailureBase)
        printf("%s_spawn_win32_error=%lu\n",label,static_cast<unsigned long>(code&0xFFFFu));
}
constexpr wchar_t RootPrefix[]=L"DakzoPhase10F-";
constexpr wchar_t ProfilePrefix[]=L"DakzoPhase10F.";

bool ordinary_file(const S& path, bool directory) {
    DWORD attrs=GetFileAttributesW(path.c_str());
    return attrs!=INVALID_FILE_ATTRIBUTES && !(attrs&FILE_ATTRIBUTE_REPARSE_POINT) &&
        !!(attrs&FILE_ATTRIBUTE_DIRECTORY)==directory;
}
bool root_identity(const S& root) {
    if(root.size()<3||root.size()>230||root.find(L'"')!=S::npos || root.find(L'/')!=S::npos) return false;
    if(root[1]!=L':'||root[2]!=L'\\') return false;
    for(auto ch:root) if(ch<32) return false;
    size_t slash=root.find_last_of(L'\\');
    if(slash==S::npos) return false;
    S leaf=root.substr(slash+1), prefix=RootPrefix;
    if(leaf.rfind(prefix,0)!=0||!phase10f::hex_nonce(leaf.substr(prefix.size()))) return false;
    wchar_t resolved[MAX_PATH]={}, module[MAX_PATH]={};
    DWORD rn=GetFullPathNameW(root.c_str(),MAX_PATH,resolved,nullptr);
    DWORD mn=GetModuleFileNameW(nullptr,module,MAX_PATH);
    return rn>0&&rn<MAX_PATH&&mn>0&&mn<MAX_PATH&&_wcsicmp(root.c_str(),resolved)==0&&
        _wcsicmp((root+L"\\worker-probe.exe").c_str(),module)==0&&ordinary_file(root,true)&&
        ordinary_file(root+L"\\worker-probe.exe",false)&&ordinary_file(root+L"\\workspace",true);
}
bool restricted_identity(const S& sidstr) {
    PSID sid=nullptr;
    if(!ConvertStringSidToSidW(sidstr.c_str(),&sid))return false;
    bool ok=token(GetCurrentProcess(),sid);LocalFree(sid);return ok;
}
bool environment_clean() {
    SetLastError(ERROR_SUCCESS);
    return GetEnvironmentVariableW(SyntheticEnv,nullptr,0)==0&&GetLastError()==ERROR_ENVVAR_NOT_FOUND;
}
bool unrestricted_identity() {
    H t;DWORD value=1,n=0;
    return OpenProcessToken(GetCurrentProcess(),TOKEN_QUERY,&t.v)&&
        GetTokenInformation(t.v,TokenIsAppContainer,&value,sizeof(value),&n)&&value==0;
}
bool tree_job(H&job,DWORD limit) {
    if(limit!=1&&limit!=2)return false;
    job.v=CreateJobObjectW(nullptr,nullptr);if(!job.v)return false;
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION set={}, got={};
    set.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE|
        JOB_OBJECT_LIMIT_ACTIVE_PROCESS|JOB_OBJECT_LIMIT_JOB_MEMORY|JOB_OBJECT_LIMIT_PROCESS_MEMORY;
    set.BasicLimitInformation.ActiveProcessLimit=limit;
    set.JobMemoryLimit=128*MiB;set.ProcessMemoryLimit=64*MiB;
    if(!SetInformationJobObject(job.v,JobObjectExtendedLimitInformation,&set,sizeof(set))||
       !QueryInformationJobObject(job.v,JobObjectExtendedLimitInformation,&got,sizeof(got),nullptr))return false;
    return got.BasicLimitInformation.LimitFlags==set.BasicLimitInformation.LimitFlags&&
        got.BasicLimitInformation.ActiveProcessLimit==limit&&got.JobMemoryLimit==set.JobMemoryLimit&&
        got.ProcessMemoryLimit==set.ProcessMemoryLimit;
}
// Use a detached console subsystem process for this test only. The launch
// still uses the same capability-free token, atomic Job Object assignment,
// exact executable, allowlisted environment and suspended start. This avoids
// dependence on console initialization in a child of a restricted process.
bool tree_start(const S&exe,const S&root,const wchar_t*mode,const S&sidstr,
                PSID sid,H&job,H&process,H&thread) {
    Attributes a;if(!a.init()){printf("phase10f_tree_start_attributes=0\n");return false;}
    HANDLE jobs[]={job.v};SECURITY_CAPABILITIES caps={};caps.AppContainerSid=sid;
    if(!UpdateProcThreadAttribute(a.p,0,PROC_THREAD_ATTRIBUTE_JOB_LIST,jobs,sizeof(jobs),nullptr,nullptr)||
       !UpdateProcThreadAttribute(a.p,0,PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,&caps,sizeof(caps),nullptr,nullptr)){
        printf("phase10f_tree_attribute_error=%lu\n",GetLastError());return false;
    }
    STARTUPINFOEXW si={};si.StartupInfo.cb=sizeof(si);si.lpAttributeList=a.p;
    S cmd=L"\""+exe+L"\" "+mode+L" \""+root+L"\" "+sidstr;
    std::vector<wchar_t>cl(cmd.begin(),cmd.end());cl.push_back(0);
    std::vector<wchar_t>env;if(!build_environment(env))return false;
    PROCESS_INFORMATION pi={};
    if(!CreateProcessW(exe.c_str(),cl.data(),nullptr,nullptr,FALSE,
        EXTENDED_STARTUPINFO_PRESENT|CREATE_SUSPENDED|DETACHED_PROCESS|CREATE_UNICODE_ENVIRONMENT,
        env.data(),(root+L"\\workspace").c_str(),&si.StartupInfo,&pi)){
        printf("phase10f_tree_start_win32_error=%lu\n",GetLastError());return false;
    }
    process.v=pi.hProcess;thread.v=pi.hThread;
    bool ok=member_of(process.v,job.v)&&token(process.v,sid);
    printf("phase10f_tree_start_mode=%ls,token_and_job=%d\n",mode,ok);return ok;
}
// No shell, no PATH lookup, no inherited host handles, no caller-supplied
// command. A restricted child may request only this sleeping executable.
bool spawn_leaf(const S&root,const S&sidstr,bool breakaway,H&process,H&thread,DWORD&error) {
    S exe=root+L"\\worker-probe.exe";
    S cmd=L"\""+exe+L"\" tree-leaf \""+root+L"\" "+sidstr;
    std::vector<wchar_t>cl(cmd.begin(),cmd.end());cl.push_back(0);
    std::vector<wchar_t>env;if(!build_environment(env)){error=ERROR_INVALID_ENVIRONMENT;return false;}
    STARTUPINFOW si={};si.cb=sizeof(si);PROCESS_INFORMATION pi={};
    DWORD flags=CREATE_SUSPENDED|DETACHED_PROCESS|CREATE_UNICODE_ENVIRONMENT;
    if(breakaway)flags|=CREATE_BREAKAWAY_FROM_JOB;
    if(!CreateProcessW(exe.c_str(),cl.data(),nullptr,nullptr,FALSE,flags,env.data(),
        (root+L"\\workspace").c_str(),&si,&pi)){error=GetLastError();return false;}
    process.v=pi.hProcess;thread.v=pi.hThread;error=ERROR_SUCCESS;return true;
}
bool stop_leaf(H&child) {
    return child.v&&(WaitForSingleObject(child.v,0)==WAIT_OBJECT_0||
        (TerminateProcess(child.v,WorkerFailed)&&WaitForSingleObject(child.v,5000)==WAIT_OBJECT_0));
}
DWORD tree_child(const S&mode,const S&root,const S&sidstr) {
    if(mode==L"tree-leaf"){Sleep(30000);return WorkerFailed;}
    H child,thread;DWORD error=0;
    bool made=spawn_leaf(root,sidstr,mode==L"breakaway-denied",child,thread,error);
    if(mode==L"cap-denied"||mode==L"breakaway-denied") {
        if(made)return stop_leaf(child)?UnexpectedChild:LeafCleanupFailed;
        if(mode==L"breakaway-denied")return error==ERROR_ACCESS_DENIED?BreakawayDenied:spawn_failure(error);
        return error==ERROR_ACCESS_DENIED||error==ERROR_NOT_ENOUGH_QUOTA?ChildDenied:spawn_failure(error);
    }
    if(mode!=L"tree-parent")return WorkerFailed;
    if(!made)return spawn_failure(error);
    PSID expected=nullptr;
    bool same=ConvertStringSidToSidW(sidstr.c_str(),&expected)&&token(child.v,expected);
    if(expected)LocalFree(expected);
    if(!same)return stop_leaf(child)?LeafTokenFailed:LeafCleanupFailed;
    BOOL inJob=FALSE;
    if(!IsProcessInJob(child.v,nullptr,&inJob)||!inJob)return stop_leaf(child)?LeafJobFailed:LeafCleanupFailed;
    if(ResumeThread(thread.v)!=1)return stop_leaf(child)?LeafResumeFailed:LeafCleanupFailed;
    Sleep(30000); // host must terminate the entire job while both are alive
    return stop_leaf(child)?ParentNaturalExit:LeafCleanupFailed;
}
bool image_matches(HANDLE process,const S&exe) {
    wchar_t buf[MAX_PATH]={};DWORD n=MAX_PATH;
    return QueryFullProcessImageNameW(process,0,buf,&n)&&n>0&&n<MAX_PATH&&
        _wcsicmp(S(buf,n).c_str(),exe.c_str())==0;
}
bool actual_child(DWORD parent,DWORD leaf) {
    H snap;snap.v=CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS,0);
    if(snap.v==INVALID_HANDLE_VALUE)return false;
    PROCESSENTRY32W e={};e.dwSize=sizeof(e);
    if(!Process32FirstW(snap.v,&e))return false;
    do { if(e.th32ProcessID==leaf)return e.th32ParentProcessID==parent; }
    while(Process32NextW(snap.v,&e));return false;
}
bool tree_case(const S&exe,const S&root,PSID sid,const S&sidstr,bool&clean) {
    clean=false;H job,parent,thread,leaf;
    bool ready=tree_job(job,2)&&tree_start(exe,root,L"tree-parent",sidstr,sid,job,parent,thread);
    if(ready){DWORD resumed=ResumeThread(thread.v);if(resumed!=1)printf("phase10f_tree_resume_result=%lu\n",resumed);ready=resumed==1;}
    bool seen=false,killed=false,relation=false,leafToken=false,leafJob=false,leafImage=false;
    DWORD parentPid=parent.v?GetProcessId(parent.v):0,leafPid=0,maxActive=0,maxTotal=0,maxLimitTerminations=0;
    if(ready){
        const ULONGLONG start=GetTickCount64();
        while(GetTickCount64()-start<8000&&WaitForSingleObject(parent.v,0)==WAIT_TIMEOUT){
            // Account for failed/transient process associations, but only
            // accept two live, independently identified workers in this job.
            alignas(JOBOBJECT_BASIC_PROCESS_ID_LIST) BYTE buf[sizeof(JOBOBJECT_BASIC_PROCESS_ID_LIST)+8*sizeof(ULONG_PTR)]={};
            auto ids=reinterpret_cast<JOBOBJECT_BASIC_PROCESS_ID_LIST*>(buf);
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION a={};
            if(QueryInformationJobObject(job.v,JobObjectBasicAccountingInformation,&a,sizeof(a),nullptr)){
                if(a.ActiveProcesses>maxActive)maxActive=a.ActiveProcesses;
                if(a.TotalProcesses>maxTotal)maxTotal=a.TotalProcesses;
                if(a.TotalTerminatedProcesses>maxLimitTerminations)maxLimitTerminations=a.TotalTerminatedProcesses;
                if(QueryInformationJobObject(job.v,JobObjectBasicProcessIdList,ids,sizeof(buf),nullptr)&&
                   a.ActiveProcesses==2&&ids->NumberOfAssignedProcesses==2&&ids->NumberOfProcessIdsInList==2){
                    const ULONG_PTR first=ids->ProcessIdList[0],second=ids->ProcessIdList[1];
                    if(first==parentPid||second==parentPid){
                        ULONG_PTR other=first==parentPid?second:first;
                        if(other&&other!=parentPid&&other<=MAXDWORD){
                            leafPid=static_cast<DWORD>(other);leaf.close();
                            leaf.v=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION|SYNCHRONIZE,FALSE,leafPid);
                            leafToken=leaf.v&&token(leaf.v,sid);leafJob=leaf.v&&member_of(leaf.v,job.v);
                            leafImage=leaf.v&&image_matches(leaf.v,exe);relation=actual_child(parentPid,leafPid);
                            seen=leafToken&&leafJob&&leafImage&&relation&&image_matches(parent.v,exe)&&
                                WaitForSingleObject(leaf.v,400)==WAIT_TIMEOUT&&WaitForSingleObject(parent.v,0)==WAIT_TIMEOUT;
                            if(seen)break;
                        }
                    }
                }
            }
            Sleep(25);
        }
        if(seen&&TerminateJobObject(job.v,TreeKilled))
            killed=exit_code(parent.v,TreeKilled,5000)&&exit_code(leaf.v,TreeKilled,5000);
    }
    if(job.v){JOBOBJECT_BASIC_ACCOUNTING_INFORMATION a={};
        if(QueryInformationJobObject(job.v,JobObjectBasicAccountingInformation,&a,sizeof(a),nullptr)){
            if(a.ActiveProcesses>maxActive)maxActive=a.ActiveProcesses;
            if(a.TotalProcesses>maxTotal)maxTotal=a.TotalProcesses;
            if(a.TotalTerminatedProcesses>maxLimitTerminations)maxLimitTerminations=a.TotalTerminatedProcesses;
        }
    }
    DWORD parentCode=STILL_ACTIVE,leafCode=STILL_ACTIVE;
    if(parent.v&&GetExitCodeProcess(parent.v,&parentCode))print_exit("phase10f_tree_parent_before_cleanup",parentCode);
    if(leaf.v&&GetExitCodeProcess(leaf.v,&leafCode))print_exit("phase10f_tree_leaf_before_cleanup",leafCode);
    printf("phase10f_tree_max_active=%lu\nphase10f_tree_max_total=%lu\nphase10f_tree_limit_terminations=%lu\n",maxActive,maxTotal,maxLimitTerminations);
    printf("phase10f_tree_parent_pid=%lu\nphase10f_tree_leaf_pid=%lu\n",parentPid,leafPid);
    printf("phase10f_tree_leaf_token=%d\nphase10f_tree_leaf_job=%d\nphase10f_tree_leaf_image=%d\nphase10f_tree_parent_relation=%d\n",leafToken,leafJob,leafImage,relation);
    printf("phase10f_tree_both_observed_in_job=%d\n",seen);
    printf("phase10f_tree_both_terminated=%d\n",killed);
    if(!killed&&job.v)TerminateJobObject(job.v,CleanupKilled);
    bool stopped=cleanup_lab(job,parent)&&(!leaf.v||WaitForSingleObject(leaf.v,5000)==WAIT_OBJECT_0);
    thread.close();parent.close();leaf.close();
    bool empty=job.v&&empty_job(job.v);
    clean=stopped&&empty&&parentCode!=LeafCleanupFailed;
    printf("phase10f_tree_job_empty=%d\n",empty);
    return ready&&seen&&killed&&clean;
}
bool denial_case(const S&exe,const S&root,PSID sid,const S&sidstr,bool breakaway,bool&clean) {
    clean=false;H job,process,thread;
    bool ready=tree_job(job,breakaway?2:1)&&tree_start(exe,root,breakaway?L"breakaway-denied":L"cap-denied",sidstr,sid,job,process,thread);
    bool ok=ready&&ResumeThread(thread.v)==1&&exit_code(process.v,breakaway?BreakawayDenied:ChildDenied,8000);
    DWORD code=STILL_ACTIVE;
    if(process.v&&GetExitCodeProcess(process.v,&code))print_exit(breakaway?"phase10f_breakaway_parent":"phase10f_cap_parent",code);
    if(!ok&&job.v)TerminateJobObject(job.v,CleanupKilled);
    bool stopped=cleanup_lab(job,process);thread.close();process.close();
    bool empty=job.v&&empty_job(job.v);
    clean=stopped&&empty&&code!=LeafCleanupFailed&&code!=STILL_ACTIVE;
    printf(breakaway?"phase10f_breakaway_denied=%d\n":"phase10f_process_limit_denied=%d\n",ok&&clean);
    return ok&&clean;
}
bool host_access_control(const S&root) {
    H r,w;
    const S p=root+L"\\protected\\canary.txt";
    r.v=CreateFileW(p.c_str(),GENERIC_READ,FILE_SHARE_READ|FILE_SHARE_WRITE,nullptr,OPEN_EXISTING,FILE_FLAG_OPEN_REPARSE_POINT,nullptr);
    w.v=CreateFileW(p.c_str(),GENERIC_WRITE,FILE_SHARE_READ|FILE_SHARE_WRITE,nullptr,OPEN_EXISTING,FILE_FLAG_OPEN_REPARSE_POINT,nullptr);
    return r.v!=INVALID_HANDLE_VALUE&&w.v!=INVALID_HANDLE_VALUE;
}
int qualify(const S&root,const S&name) {
    S prefix=ProfilePrefix;
    if(name.rfind(prefix,0)!=0||!phase10f::hex_nonce(name.substr(prefix.size()))||
       root.substr(root.size()-32)!=name.substr(prefix.size())||!root_identity(root)||
       !unrestricted_identity()||!ordinary_file(root+L"\\protected",true)||
       !ordinary_file(root+L"\\protected\\canary.txt",false)||count(root)!=3)return 3;
    // A known synthetic variable (never a real secret) is a positive control.
    if(!SetEnvironmentVariableW(SyntheticEnv,L"SYNTHETIC-NOT-A-SECRET"))return 3;
    wchar_t v[64]={};bool envControl=GetEnvironmentVariableW(SyntheticEnv,v,64)>0&&S(v)==L"SYNTHETIC-NOT-A-SECRET";
    bool fileControl=host_access_control(root);
    printf("phase10f_host_environment_control=%d\nphase10f_host_file_control=%d\n",envControl,fileControl);
    if(!envControl||!fileControl)return 3;
    PSID sid=nullptr;
    HRESULT hr=CreateAppContainerProfile(name.c_str(),name.c_str(),L"DAKZO Phase 10F synthetic security lab",nullptr,0,&sid);
    if(FAILED(hr)){printf("phase10f_profile_create_error=0x%08lX\n",static_cast<unsigned long>(hr));return 4;}
    LPWSTR st=nullptr;S exe=root+L"\\worker-probe.exe";
    const DWORD rights=FILE_GENERIC_READ|FILE_GENERIC_EXECUTE;
    bool granted=ConvertSidToStringSidW(sid,&st)&&grant(root,sid,rights)&&grant(exe,sid,rights)&&grant(root+L"\\workspace",sid,rights);
    for(auto f:{L"alpha.txt",L"beta.txt",L"gamma.txt"})if(granted)granted=grant(root+L"\\workspace\\"+f,sid,FILE_GENERIC_READ);
    bool files=granted&&run(exe,root,sid,st,false)&&run(exe,root,sid,st,true);
    printf("phase10f_bounded_files_and_environment=%d\n",files);
    bool resources=files&&lifecycle(exe,root,sid,st);
    printf("phase10f_legacy_resource_and_crash_controls=%d\n",resources);
    bool treeClean=false,capClean=false,breakClean=false;
    bool tree=resources&&tree_case(exe,root,sid,st,treeClean);
    // Run independent cases if cleanup is proved, even when the previous
    // assertion failed. A failed positive tree control still blocks acceptance.
    bool capAttempt=resources&&treeClean;
    bool cap=capAttempt&&denial_case(exe,root,sid,st,false,capClean);
    bool breakAttempt=capAttempt&&capClean;
    bool breakaway=breakAttempt&&denial_case(exe,root,sid,st,true,breakClean);
    bool networkAttempt=breakAttempt&&breakClean;
    printf("phase10f_cap_executed=%d\nphase10f_breakaway_executed=%d\nphase10f_loopback_executed=%d\n",capAttempt,breakAttempt,networkAttempt);
    bool network=false;
    if(networkAttempt){
        Winsock w;
        if(w.ok){
            // Each case runs even if another address family/protocol fails.
            bool v4tcp=local_case(exe,root,sid,st,"loopback_ipv4_tcp",L"127.0.0.1",false);
            bool v4udp=local_case(exe,root,sid,st,"loopback_ipv4_udp",L"127.0.0.1",true);
            bool v6tcp=local_case(exe,root,sid,st,"loopback_ipv6_tcp",L"::1",false);
            bool v6udp=local_case(exe,root,sid,st,"loopback_ipv6_udp",L"::1",true);
            network=v4tcp&&v4udp&&v6tcp&&v6udp;
        }
    }
    printf("phase10f_loopback_controls_pass=%d\n",network);
    if(st)LocalFree(st);FreeSid(sid);
    hr=DeleteAppContainerProfile(name.c_str());
    printf("phase10f_profile_cleanup=0x%08lX\n",static_cast<unsigned long>(hr));
    bool ok=files&&resources&&tree&&cap&&breakaway&&network&&SUCCEEDED(hr);
    printf("phase10f_native_pass=%d\n",ok);return ok?0:5;
}
}

int wmain(int argc,wchar_t**argv) {
    if(argc==4&&phase10f::authorize(phase10f::Origin::owner,true,argv[1])==phase10f::Action::qualify_fixture){
        S root=argv[2],name=argv[3];if(root.size()<32)return 3;return qualify(root,name);
    }
    // Fixed child entrypoints. Do not expose legacy public TCP, DNS, LAN,
    // dashboard, arbitrary endpoints or command-line dispatch.
    if(argc==7&&(S(argv[1])==L"net-control"||S(argv[1])==L"net-restricted")){
        if(!phase10f::local_endpoint(argv[2],argv[3],argv[4])||!root_identity(argv[5])||!environment_clean())return static_cast<int>(NetInternal);
        return static_cast<int>(network_child(argv[1],argv[2],argv[3],argv[4],argv[5],argv[6]));
    }
    if(argc!=4||!root_identity(argv[2])||!environment_clean())return 2;
    S mode=argv[1],root=argv[2],sid=argv[3];
    if(mode==L"crash-host")return unrestricted_identity()?static_cast<int>(crash_host(root,sid)):2;
    if(!phase10f::restricted_mode(mode)||!restricted_identity(sid))return 2;
    if(mode==L"count"||mode==L"hold")return static_cast<int>(worker(root,sid,mode==L"hold"));
    if(mode==L"memory"||mode==L"cpu")return static_cast<int>(resource_worker(sid,mode));
    return static_cast<int>(tree_child(mode,root,sid));
}
