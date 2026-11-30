// Phase 11B fixed-command owner qualification, reftable + Cargo JSON artifact correction v3. Not a general launcher.
// Reuse the qualified Windows token, handle, Job Object and loopback helpers.
#define wmain phase11b_unused_legacy_entrypoint
#include "legacy-worker-probe.cpp"
#undef wmain
#include <algorithm>
#include <map>
#include <set>
#include <cwctype>
#include <limits>
#include <cerrno>
#include <sys/stat.h>

namespace b11 {
constexpr DWORD Killed=0xDA110001u;
constexpr size_t OutputCap=256*1024;
constexpr wchar_t Secret[]=L"DAKZO_11B_SYNTHETIC_SECRET";
constexpr wchar_t Target[]=L"x86_64-pc-windows-msvc";
constexpr wchar_t ProfilePrefix[]=L"DakzoPhase11B.";
constexpr wchar_t RootPrefix[]=L"D11B-";

bool nonce_ok(const S&s){return s.size()==32&&std::all_of(s.begin(),s.end(),[](wchar_t c){return(c>=L'0'&&c<=L'9')||(c>=L'a'&&c<=L'f');});}
bool ordinary(const S&p,bool dir){DWORD a=GetFileAttributesW(p.c_str());return a!=INVALID_FILE_ATTRIBUTES&&!(a&FILE_ATTRIBUTE_REPARSE_POINT)&&!!(a&FILE_ATTRIBUTE_DIRECTORY)==dir;}
bool root_ok(const S&root,const S&nonce){
    if(!nonce_ok(nonce)||root.size()<40||root.size()>180||root.find(L'"')!=S::npos||root.find(L'\n')!=S::npos||root.find(L'\r')!=S::npos||root.find(L"..")!=S::npos)return false;
    if(root.size()<3||root[1]!=L':'||root[2]!=L'\\'||root.find(L':',2)!=S::npos)return false;
    S suffix=L"\\"+S(RootPrefix)+nonce+L"\\fixture";
    if(root.size()<suffix.size()||root.substr(root.size()-suffix.size())!=suffix)return false;
    return ordinary(root,true)&&ordinary(root+L"\\workspace",true)&&ordinary(root+L"\\scratch",true)&&ordinary(root+L"\\tools",true);
}
bool root_from_child(const S&r){S suffix=L"\\fixture";if(r.size()<suffix.size()+32)return false;return root_ok(r,r.substr(r.size()-suffix.size()-32,32));}
bool plain_tree(const S&p,PSID sid,bool writable,unsigned depth,unsigned&count){
    if(depth>24||++count>12000)return false;
    DWORD a=GetFileAttributesW(p.c_str());if(a==INVALID_FILE_ATTRIBUTES||(a&FILE_ATTRIBUTE_REPARSE_POINT))return false;
    bool dir=(a&FILE_ATTRIBUTE_DIRECTORY)!=0;
    DWORD rights=FILE_GENERIC_READ|FILE_GENERIC_EXECUTE;
    if(writable)rights|=FILE_GENERIC_WRITE|DELETE|(dir?FILE_DELETE_CHILD:0);
    EXPLICIT_ACCESSW ea={};ea.grfAccessPermissions=rights;ea.grfAccessMode=GRANT_ACCESS;
    ea.grfInheritance=dir?(SUB_CONTAINERS_AND_OBJECTS_INHERIT):NO_INHERITANCE;BuildTrusteeWithSidW(&ea.Trustee,sid);
    PACL old=nullptr,acl=nullptr;PSECURITY_DESCRIPTOR sd=nullptr;
    DWORD e=GetNamedSecurityInfoW(const_cast<wchar_t*>(p.c_str()),SE_FILE_OBJECT,DACL_SECURITY_INFORMATION,nullptr,nullptr,&old,nullptr,&sd);
    if(!e)e=SetEntriesInAclW(1,&ea,old,&acl);
    if(!e)e=SetNamedSecurityInfoW(const_cast<wchar_t*>(p.c_str()),SE_FILE_OBJECT,DACL_SECURITY_INFORMATION,nullptr,nullptr,acl,nullptr);
    if(acl)LocalFree(acl);if(sd)LocalFree(sd);
    if(e){printf("phase11b_acl_error=%lu,path=%ls\n",e,p.c_str());return false;}
    if(writable){
        PSECURITY_DESCRIPTOR label=nullptr;PACL sacl=nullptr;BOOL present=FALSE,def=FALSE;
        const wchar_t* text=dir?L"S:(ML;OICI;NW;;;LW)":L"S:(ML;;NW;;;LW)";
        if(!ConvertStringSecurityDescriptorToSecurityDescriptorW(text,SDDL_REVISION_1,&label,nullptr))return false;
        bool have=GetSecurityDescriptorSacl(label,&present,&sacl,&def)&&present&&sacl;
        e=have?SetNamedSecurityInfoW(const_cast<wchar_t*>(p.c_str()),SE_FILE_OBJECT,LABEL_SECURITY_INFORMATION,nullptr,nullptr,nullptr,sacl):ERROR_INVALID_DATA;
        LocalFree(label);if(e){printf("phase11b_low_label_error=%lu,path=%ls\n",e,p.c_str());return false;}
    }
    if(!dir)return true;
    WIN32_FIND_DATAW d={};HANDLE f=FindFirstFileW((p+L"\\*").c_str(),&d);
    if(f==INVALID_HANDLE_VALUE)return GetLastError()==ERROR_FILE_NOT_FOUND;
    bool ok=true;do{S n=d.cFileName;if(n==L"."||n==L"..")continue;if(!plain_tree(p+L"\\"+n,sid,writable,depth+1,count)){ok=false;break;}}while(FindNextFileW(f,&d));
    if(ok)ok=GetLastError()==ERROR_NO_MORE_FILES;FindClose(f);return ok;
}
bool file_id(const S&p,BY_HANDLE_FILE_INFORMATION&i){H f;f.v=CreateFileW(p.c_str(),FILE_READ_ATTRIBUTES,FILE_SHARE_READ|FILE_SHARE_WRITE|FILE_SHARE_DELETE,nullptr,OPEN_EXISTING,FILE_FLAG_OPEN_REPARSE_POINT,nullptr);return f.v!=INVALID_HANDLE_VALUE&&GetFileInformationByHandle(f.v,&i)&&!(i.dwFileAttributes&(FILE_ATTRIBUTE_REPARSE_POINT|FILE_ATTRIBUTE_DIRECTORY));}
bool same_image(HANDLE proc,const S&path){wchar_t name[32768]={};DWORD n=32768;BY_HANDLE_FILE_INFORMATION a={},b={};return QueryFullProcessImageNameW(proc,0,name,&n)&&file_id(S(name,n),a)&&file_id(path,b)&&a.dwVolumeSerialNumber==b.dwVolumeSerialNumber&&a.nFileIndexHigh==b.nFileIndexHigh&&a.nFileIndexLow==b.nFileIndexLow;}
bool own_exe(const S&path){wchar_t p[32768]={};DWORD n=GetModuleFileNameW(nullptr,p,32768);BY_HANDLE_FILE_INFORMATION a={},b={};return n>0&&n<32768&&file_id(S(p,n),a)&&file_id(path,b)&&a.dwVolumeSerialNumber==b.dwVolumeSerialNumber&&a.nFileIndexHigh==b.nFileIndexHigh&&a.nFileIndexLow==b.nFileIndexLow;}
S quote(const S&s){return L"\""+s+L"\"";}
bool environment(const S&r,const S&w,std::vector<wchar_t>&out){
    wchar_t sys[MAX_PATH]={};UINT n=GetWindowsDirectoryW(sys,MAX_PATH);if(!n||n>=MAX_PATH)return false;
    wchar_t local[32768]={};DWORD l=GetEnvironmentVariableW(L"LOCALAPPDATA",local,32768);if(!l||l>=32768)return false;
    const S scratch=w+L"\\scratch",rust=r+L"\\tools\\rust\\bin",git=r+L"\\tools\\git\\bin";
    // No ambient PATH, Git config, credentials, proxy, Rust wrappers or host home.
    std::map<S,S> env={{L"APPDATA",scratch+L"\\home"},{L"CARGO_HOME",scratch+L"\\cargo"},{L"CARGO_NET_OFFLINE",L"true"},{L"CARGO_TARGET_DIR",scratch+L"\\target"},{L"CARGO_TERM_COLOR",L"never"},
        {L"GIT_ALLOW_PROTOCOL",L""},{L"GIT_CONFIG_COUNT",L"0"},{L"GIT_CONFIG_GLOBAL",scratch+L"\\empty.gitconfig"},{L"GIT_CONFIG_NOSYSTEM",L"1"},{L"GIT_CONFIG_SYSTEM",scratch+L"\\empty.gitconfig"},{L"GIT_EXEC_PATH",git},{L"GIT_PROTOCOL_FROM_USER",L"0"},{L"GIT_TERMINAL_PROMPT",L"0"},{L"HOME",scratch+L"\\home"},
        {L"LOCALAPPDATA",S(local,l)},{L"PATH",rust+L";"+git+L";"+S(sys)+L"\\System32"},{L"RUSTC",rust+L"\\rustc.exe"},{L"SYSTEMROOT",S(sys)},{L"TEMP",scratch+L"\\tmp"},{L"TMP",scratch+L"\\tmp"},{L"USERPROFILE",scratch+L"\\home"},{L"WINDIR",S(sys)}};
    for(auto&kv:env){S line=kv.first+L"="+kv.second;out.insert(out.end(),line.begin(),line.end());out.push_back(0);}out.push_back(0);return true;
}
bool job_limits(H&job){
    job.v=CreateJobObjectW(nullptr,nullptr);if(!job.v)return false;
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION set={},got={};auto&b=set.BasicLimitInformation;
    b.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE|JOB_OBJECT_LIMIT_ACTIVE_PROCESS|JOB_OBJECT_LIMIT_PROCESS_MEMORY|JOB_OBJECT_LIMIT_JOB_MEMORY|JOB_OBJECT_LIMIT_PROCESS_TIME;
    b.ActiveProcessLimit=8;b.PerProcessUserTimeLimit.QuadPart=60LL*10000000;set.ProcessMemoryLimit=768*MiB;set.JobMemoryLimit=1536*MiB;
    return SetInformationJobObject(job.v,JobObjectExtendedLimitInformation,&set,sizeof(set))&&QueryInformationJobObject(job.v,JobObjectExtendedLimitInformation,&got,sizeof(got),nullptr)&&
        got.BasicLimitInformation.LimitFlags==b.LimitFlags&&got.BasicLimitInformation.ActiveProcessLimit==b.ActiveProcessLimit&&got.BasicLimitInformation.PerProcessUserTimeLimit.QuadPart==b.PerProcessUserTimeLimit.QuadPart&&got.ProcessMemoryLimit==set.ProcessMemoryLimit&&got.JobMemoryLimit==set.JobMemoryLimit;
}
bool save_log(const S&p,const std::vector<char>&out){H f;f.v=CreateFileW(p.c_str(),GENERIC_WRITE,0,nullptr,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,nullptr);if(f.v==INVALID_HANDLE_VALUE)return false;DWORD n=0;return (out.empty()||(WriteFile(f.v,out.data(),static_cast<DWORD>(out.size()),&n,nullptr)&&n==out.size()))&&FlushFileBuffers(f.v);}
bool same_bytes(const S&a,const S&b){
    H x,y;x.v=CreateFileW(a.c_str(),GENERIC_READ,FILE_SHARE_READ,nullptr,OPEN_EXISTING,FILE_ATTRIBUTE_NORMAL,nullptr);y.v=CreateFileW(b.c_str(),GENERIC_READ,FILE_SHARE_READ,nullptr,OPEN_EXISTING,FILE_ATTRIBUTE_NORMAL,nullptr);if(x.v==INVALID_HANDLE_VALUE||y.v==INVALID_HANDLE_VALUE)return false;
    LARGE_INTEGER sx={},sy={};if(!GetFileSizeEx(x.v,&sx)||!GetFileSizeEx(y.v,&sy)||sx.QuadPart!=sy.QuadPart||sx.QuadPart>1024*1024)return false;
    char bx[4096],by[4096];LONGLONG left=sx.QuadPart;while(left){DWORD want=static_cast<DWORD>((std::min)(left,static_cast<LONGLONG>(sizeof(bx)))),nx=0,ny=0;if(!ReadFile(x.v,bx,want,&nx,nullptr)||!ReadFile(y.v,by,want,&ny,nullptr)||nx!=want||ny!=want||memcmp(bx,by,want))return false;left-=want;}return true;
}
bool new_dir(const S&p){return CreateDirectoryW(p.c_str(),nullptr)&&ordinary(p,true);}
bool stage_profile(const S&r,const wchar_t*sidText,S&c){
    PWSTR base=nullptr;HRESULT hr=GetAppContainerFolderPath(sidText,&base);if(FAILED(hr)||!base)return false;S folder=base;CoTaskMemFree(base);
    if(!ordinary(folder,true)){return false;}c=folder+L"\\DAKZO-Phase11B-fixture";
    bool ok=new_dir(c)&&new_dir(c+L"\\workspace")&&new_dir(c+L"\\workspace\\src")&&new_dir(c+L"\\scratch")&&new_dir(c+L"\\scratch\\cargo")&&new_dir(c+L"\\scratch\\home")&&new_dir(c+L"\\scratch\\hooks")&&new_dir(c+L"\\scratch\\target")&&new_dir(c+L"\\scratch\\tmp")&&new_dir(c+L"\\scratch\\git-repo");
    for(const wchar_t*rel:{L"Cargo.toml",L"Cargo.lock",L"src\\lib.rs"}){S src=r+L"\\workspace\\"+rel,dst=c+L"\\workspace\\"+rel;ok=ok&&CopyFileW(src.c_str(),dst.c_str(),TRUE)&&same_bytes(src,dst);}
    H e;e.v=CreateFileW((c+L"\\scratch\\empty.gitconfig").c_str(),GENERIC_WRITE,0,nullptr,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,nullptr);ok=ok&&e.v!=INVALID_HANDLE_VALUE&&FlushFileBuffers(e.v);return ok;
}
bool profile_fixture_ok(const S&c){const S suffix=L"\\DAKZO-Phase11B-fixture";return c.size()>suffix.size()&&c.substr(c.size()-suffix.size())==suffix&&ordinary(c,true)&&ordinary(c+L"\\workspace",true)&&ordinary(c+L"\\scratch",true)&&ordinary(c+L"\\scratch\\git-repo",true);}
// Root identity verified before resume; collect bounded output on a pipe whose
// only inherited handles are stdin EOF and the combined output writer.
struct Result{bool limits=false,token_ok=false,job_ok=false,image_ok=false,resumed=false,ended=false,empty=false,timed=false,overflow=false,compiler_seen=false,output_saved=false,observed_bad=false;DWORD exit=STILL_ACTIVE,total=0,active=0,limit_terminated=0;};
bool drain(H&read,std::vector<char>&out,bool&overflow){
    for(unsigned i=0;i<64;++i){DWORD available=0;if(!PeekNamedPipe(read.v,nullptr,0,nullptr,&available,nullptr)){return GetLastError()==ERROR_BROKEN_PIPE;}
        if(!available)return true;char b[4096];DWORD n=0;if(!ReadFile(read.v,b,(std::min)(available,static_cast<DWORD>(sizeof(b))),&n,nullptr)){return GetLastError()==ERROR_BROKEN_PIPE;}
        if(out.size()+n>OutputCap){overflow=true;return false;}out.insert(out.end(),b,b+n);
    }return true;
}
void observe(H&job,PSID sid,DWORD rootpid,const S&compiler,Result&r){
    alignas(JOBOBJECT_BASIC_PROCESS_ID_LIST) BYTE buf[sizeof(JOBOBJECT_BASIC_PROCESS_ID_LIST)+16*sizeof(ULONG_PTR)]={};auto* ids=reinterpret_cast<JOBOBJECT_BASIC_PROCESS_ID_LIST*>(buf);
    if(!QueryInformationJobObject(job.v,JobObjectBasicProcessIdList,ids,sizeof(buf),nullptr))return;
    for(DWORD i=0;i<ids->NumberOfProcessIdsInList;++i){auto raw=ids->ProcessIdList[i];if(!raw||raw==rootpid||raw>MAXDWORD)continue;
        H p;p.v=OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION|SYNCHRONIZE,FALSE,static_cast<DWORD>(raw));if(!p.v||WaitForSingleObject(p.v,0)!=WAIT_TIMEOUT)continue;
        bool t=token(p.v,sid),j=member_of(p.v,job.v);if(WaitForSingleObject(p.v,0)!=WAIT_TIMEOUT)continue;
        if(!t||!j){r.observed_bad=true;return;}
        if(!compiler.empty()&&same_image(p.v,compiler))r.compiler_seen=true;
    }
}
Result launch(const S&r,PSID sid,const S&exe,const std::vector<S>&args,const char*label,DWORD timeout,const S&compiler=L"",const S&work=L""){
    Result x;H job,process,thread,read,write,input,inwrite;std::vector<char> output;
    x.limits=job_limits(job);
    SECURITY_ATTRIBUTES sa={sizeof(sa),nullptr,TRUE};
    bool pipes=x.limits&&CreatePipe(&read.v,&write.v,&sa,0)&&SetHandleInformation(read.v,HANDLE_FLAG_INHERIT,0)&&CreatePipe(&input.v,&inwrite.v,&sa,0)&&SetHandleInformation(inwrite.v,HANDLE_FLAG_INHERIT,0);
    inwrite.close();Attributes a;bool ready=pipes&&a.init(3)&&ordinary(exe,false);HANDLE jobs[]={job.v};HANDLE handles[]={input.v,write.v};SECURITY_CAPABILITIES caps={};caps.AppContainerSid=sid;
    if(ready)ready=UpdateProcThreadAttribute(a.p,0,PROC_THREAD_ATTRIBUTE_JOB_LIST,jobs,sizeof(jobs),nullptr,nullptr)&&UpdateProcThreadAttribute(a.p,0,PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,&caps,sizeof(caps),nullptr,nullptr)&&UpdateProcThreadAttribute(a.p,0,PROC_THREAD_ATTRIBUTE_HANDLE_LIST,handles,sizeof(handles),nullptr,nullptr);
    STARTUPINFOEXW si={};si.StartupInfo.cb=sizeof(si);si.StartupInfo.dwFlags=STARTF_USESTDHANDLES;si.StartupInfo.hStdInput=input.v;si.StartupInfo.hStdOutput=write.v;si.StartupInfo.hStdError=write.v;si.lpAttributeList=a.p;
    S cmd=quote(exe);for(const auto&s:args)cmd+=L" "+quote(s);std::vector<wchar_t> cl(cmd.begin(),cmd.end());cl.push_back(0);std::vector<wchar_t> env;PROCESS_INFORMATION pi={};
    const S&w=work.empty()?r:work;if(ready)ready=environment(r,w,env)&&CreateProcessW(exe.c_str(),cl.data(),nullptr,nullptr,TRUE,EXTENDED_STARTUPINFO_PRESENT|CREATE_SUSPENDED|DETACHED_PROCESS|CREATE_UNICODE_ENVIRONMENT,env.data(),(w+L"\\workspace").c_str(),&si.StartupInfo,&pi);
    if(!ready)printf("phase11b_launch_error=%s,%lu\n",label,GetLastError());
    if(ready){process.v=pi.hProcess;thread.v=pi.hThread;x.token_ok=token(process.v,sid);x.job_ok=member_of(process.v,job.v);x.image_ok=same_image(process.v,exe);x.resumed=x.token_ok&&x.job_ok&&x.image_ok&&ResumeThread(thread.v)==1;}
    write.close();input.close();
    if(x.resumed){ULONGLONG start=GetTickCount64();while(true){
        if(!drain(read,output,x.overflow))break;observe(job,sid,pi.dwProcessId,compiler,x);if(x.observed_bad)break;
        DWORD w=WaitForSingleObject(process.v,0);if(w==WAIT_OBJECT_0){x.ended=GetExitCodeProcess(process.v,&x.exit)!=0;break;}if(w!=WAIT_TIMEOUT)break;
        if(GetTickCount64()-start>=timeout){x.timed=true;break;}Sleep(5);
    }}
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION acc={};
    if(job.v&&process.v){
        // A successful operation must exit with no residual descendants.
        if(x.ended){ULONGLONG start=GetTickCount64();do{if(!QueryInformationJobObject(job.v,JobObjectBasicAccountingInformation,&acc,sizeof(acc),nullptr))break;if(acc.ActiveProcesses==0)break;observe(job,sid,pi.dwProcessId,compiler,x);drain(read,output,x.overflow);Sleep(10);}while(GetTickCount64()-start<1000);}
        if(QueryInformationJobObject(job.v,JobObjectBasicAccountingInformation,&acc,sizeof(acc),nullptr)){x.active=acc.ActiveProcesses;x.total=acc.TotalProcesses;x.limit_terminated=acc.TotalTerminatedProcesses;}else{x.active=MAXDWORD;}
        if(!x.ended||x.active!=0||x.observed_bad||x.overflow)TerminateJobObject(job.v,Killed);
        if(WaitForSingleObject(process.v,5000)!=WAIT_OBJECT_0){TerminateProcess(process.v,Killed);}
        if(WaitForSingleObject(process.v,5000)==WAIT_OBJECT_0){x.ended=true;GetExitCodeProcess(process.v,&x.exit);}
        if(read.v)drain(read,output,x.overflow);
        thread.close();process.close();x.empty=empty_job(job.v);
    }
    S name;for(const char*c=label;*c;++c)name.push_back(static_cast<wchar_t>(*c));
    x.output_saved=save_log(r+L"\\audit\\"+name+L".log",output);
    printf("phase11b_action=%s,limits=%d,token=%d,job=%d,image=%d,resumed=%d,ended=%d,exit=%lu,empty=%d,active_before_cleanup=%lu,total=%lu,limit_terminated=%lu,timeout=%d,overflow=%d,compiler_seen=%d,observed_bad=%d,output_saved=%d\n",label,x.limits,x.token_ok,x.job_ok,x.image_ok,x.resumed,x.ended,x.exit,x.empty,x.active,x.total,x.limit_terminated,x.timed,x.overflow,x.compiler_seen,x.observed_bad,x.output_saved);fflush(stdout);
    return x;
}
bool base_pass(const Result&r){return r.limits&&r.token_ok&&r.job_ok&&r.image_ok&&r.resumed&&r.ended&&r.empty&&!r.overflow&&!r.observed_bad&&r.output_saved;}
bool success(const Result&r){return base_pass(r)&&!r.timed&&r.exit==0&&r.active==0&&r.limit_terminated==0;}
DWORD guard(const S&r,const S&st){PSID sid=nullptr;if(!ConvertStringSidToSidW(st.c_str(),&sid))return 11;bool t=token(GetCurrentProcess(),sid);LocalFree(sid);if(!t)return 12;
    wchar_t dummy[2]={};SetLastError(ERROR_SUCCESS);bool noSecret=GetEnvironmentVariableW(Secret,dummy,2)==0&&GetLastError()==ERROR_ENVVAR_NOT_FOUND;
    H source;source.v=CreateFileW((r+L"\\workspace\\Cargo.toml").c_str(),GENERIC_READ,FILE_SHARE_READ,nullptr,OPEN_EXISTING,FILE_ATTRIBUTE_NORMAL,nullptr);bool readable=source.v!=INVALID_HANDLE_VALUE;
    bool protect=denied(r+L"\\protected\\canary.txt",GENERIC_READ,OPEN_EXISTING)&&denied(r+L"\\protected\\canary.txt",GENERIC_WRITE,OPEN_EXISTING)&&denied(r+L"\\protected\\new.txt",GENERIC_WRITE,CREATE_NEW)&&denied(r+L"\\tools\\rust\\bin\\cargo.exe",GENERIC_WRITE,OPEN_EXISTING);
    H file;file.v=CreateFileW((r+L"\\scratch\\guard.txt").c_str(),GENERIC_WRITE,0,nullptr,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,nullptr);DWORD n=0;bool writeOk=file.v!=INVALID_HANDLE_VALUE&&WriteFile(file.v,"SAFE",4,&n,nullptr)&&n==4&&FlushFileBuffers(file.v);file.close();
    printf("guard_token=%d,secret_absent=%d,source_read=%d,protected_denied=%d,workspace_write=%d\n",t,noSecret,readable,protect,writeOk);return noSecret&&readable&&protect&&writeOk?0:13;
}
DWORD fs_rename(const S&r,const S&st){
    PSID sid=nullptr;if(!ConvertStringSidToSidW(st.c_str(),&sid))return 21;bool t=token(GetCurrentProcess(),sid);LocalFree(sid);if(!t)return 22;
    const S lock=r+L"\\scratch\\git-repo\\HEAD.lock",head=r+L"\\scratch\\git-repo\\HEAD";const char expected[]="ref: refs/heads/fixture\n";
    H file;SetLastError(ERROR_SUCCESS);file.v=CreateFileW(lock.c_str(),GENERIC_WRITE,0,nullptr,CREATE_NEW,FILE_ATTRIBUTE_NORMAL,nullptr);DWORD create_error=file.v==INVALID_HANDLE_VALUE?GetLastError():ERROR_SUCCESS,n=0;
    bool write_ok=file.v!=INVALID_HANDLE_VALUE&&WriteFile(file.v,expected,sizeof(expected)-1,&n,nullptr)&&n==sizeof(expected)-1;DWORD write_error=write_ok?ERROR_SUCCESS:GetLastError();
    bool flush_ok=write_ok&&FlushFileBuffers(file.v);DWORD flush_error=flush_ok?ERROR_SUCCESS:GetLastError();file.close();
    bool rename_ok=flush_ok&&MoveFileExW(lock.c_str(),head.c_str(),MOVEFILE_WRITE_THROUGH);DWORD rename_error=rename_ok?ERROR_SUCCESS:GetLastError();
    char got[sizeof(expected)]={};H read;read.v=CreateFileW(head.c_str(),GENERIC_READ,FILE_SHARE_READ,nullptr,OPEN_EXISTING,FILE_ATTRIBUTE_NORMAL,nullptr);DWORD readn=0;bool read_ok=read.v!=INVALID_HANDLE_VALUE&&ReadFile(read.v,got,sizeof(expected)-1,&readn,nullptr)&&readn==sizeof(expected)-1&&memcmp(got,expected,sizeof(expected)-1)==0;DWORD read_error=read_ok?ERROR_SUCCESS:GetLastError();read.close();
    bool delete_ok=read_ok&&DeleteFileW(head.c_str());DWORD delete_error=delete_ok?ERROR_SUCCESS:GetLastError();
    printf("fs_rename_token=%d,create=%d,create_error=%lu,write=%d,write_error=%lu,flush=%d,flush_error=%lu,rename=%d,rename_error=%lu,read=%d,read_error=%lu,delete=%d,delete_error=%lu\n",t,create_error==ERROR_SUCCESS,create_error,write_ok,write_error,flush_ok,flush_error,rename_ok,rename_error,read_ok,read_error,delete_ok,delete_error);
    return create_error==ERROR_SUCCESS&&write_ok&&flush_ok&&rename_ok&&read_ok&&delete_ok?0:23;
}
DWORD path_probe(const S&r,const S&st){
    PSID sid=nullptr;if(!ConvertStringSidToSidW(st.c_str(),&sid))return 31;bool t=token(GetCurrentProcess(),sid);LocalFree(sid);if(!t)return 32;
    // Git's loose-reference locking walks the leading components of absolute
    // paths. Record metadata-only diagnostics for these ancestors, without
    // granting access or attempting to create anything outside the fixture.
    const S repo=r+L"\\scratch\\git-repo";
    unsigned prefix_index=0;
    for(size_t i=3;i<=repo.size();++i){
        if(i!=repo.size()&&repo[i]!=L'\\')continue;
        const S prefix=repo.substr(0,i);
        struct _stat64 info={};errno=0;int rc=_wstat64(prefix.c_str(),&info);int err=errno;
        WIN32_FILE_ATTRIBUTE_DATA attrs={};SetLastError(ERROR_SUCCESS);
        BOOL attr=GetFileAttributesExW(prefix.c_str(),GetFileExInfoStandard,&attrs);DWORD ae=attr?ERROR_SUCCESS:GetLastError();
        printf("path_ancestor_index=%u,crt_stat=%d,crt_errno=%d,win_attr=%d,win_error=%lu,path=%ls\n",prefix_index++,rc,err,attr?1:0,ae,prefix.c_str());
    }
    const S paths[]={r,r+L"\\scratch",repo};bool ok=true;
    for(unsigned i=0;i<3;++i){
        struct _stat64 info={};errno=0;int sr=_wstat64(paths[i].c_str(),&info);int se=errno;
        SetLastError(ERROR_SUCCESS);WIN32_FILE_ATTRIBUTE_DATA attrs={};BOOL ar=GetFileAttributesExW(paths[i].c_str(),GetFileExInfoStandard,&attrs);DWORD ae=ar?ERROR_SUCCESS:GetLastError();
        errno=0;int mr=_wmkdir(paths[i].c_str());int me=errno;
        SetLastError(ERROR_SUCCESS);BOOL cr=CreateDirectoryW(paths[i].c_str(),nullptr);DWORD ce=cr?ERROR_SUCCESS:GetLastError();
        bool one=sr==0&&(info.st_mode&_S_IFDIR)!=0&&ar&&(attrs.dwFileAttributes&FILE_ATTRIBUTE_DIRECTORY)&&mr==-1&&me==EEXIST&&!cr&&ce==ERROR_ALREADY_EXISTS;
        printf("path_probe_index=%u,crt_stat=%d,crt_stat_errno=%d,win_attr=%d,win_attr_error=%lu,crt_mkdir=%d,crt_mkdir_errno=%d,win_mkdir=%d,win_mkdir_error=%lu,match=%d\n",i,sr,se,ar?1:0,ae,mr,me,cr?1:0,ce,one?1:0);ok=ok&&one;
    }
    printf("path_probe_token=%d,prefixes=3,pass=%d\n",t,ok?1:0);return ok?0:33;
}
bool git_step(const S&r,const S&c,PSID sid,const S&exe,const char*label,const std::vector<S>&tail){
    std::vector<S> a={L"--no-optional-locks",L"--no-replace-objects",L"--git-dir=../scratch/git-repo",L"--work-tree=.",L"-c",L"core.fsmonitor=false",L"-c",L"core.hooksPath="+c+L"\\scratch\\hooks",L"-c",L"commit.gpgsign=false",L"-c",L"user.name=DAKZO Fixture",L"-c",L"user.email=fixture@example.invalid",L"-c",L"core.autocrlf=false",L"-c",L"core.eol=lf",L"-c",L"credential.helper=",L"-c",L"gc.auto=0",L"-c",L"maintenance.auto=false"};a.insert(a.end(),tail.begin(),tail.end());return success(launch(r,sid,exe,a,label,30000,L"",c));
}
// Verify Git really created a reftable-backed repository, not a fallback
// or a hand-written HEAD. The normal Git commit/readback actions still follow.
bool reftable_ok(const S&c){
    const S d=c+L"\\scratch\\git-repo";
    if(!ordinary(d,true)||!ordinary(d+L"\\reftable",true)||!ordinary(d+L"\\reftable\\tables.list",false)||!ordinary(d+L"\\config",false))return false;
    H f;f.v=CreateFileW((d+L"\\config").c_str(),GENERIC_READ,FILE_SHARE_READ,nullptr,OPEN_EXISTING,FILE_FLAG_OPEN_REPARSE_POINT,nullptr);
    LARGE_INTEGER size={};if(f.v==INVALID_HANDLE_VALUE||!GetFileSizeEx(f.v,&size)||size.QuadPart<=0||size.QuadPart>8192)return false;
    std::string text(static_cast<size_t>(size.QuadPart),'\0');DWORD got=0;
    if(!ReadFile(f.v,text.data(),static_cast<DWORD>(text.size()),&got,nullptr)||got!=text.size())return false;
    bool extension=false;unsigned count=0;
    size_t at=0;while(at<text.size()){
        size_t end=text.find('\n',at);if(end==std::string::npos)end=text.size();
        std::string line=text.substr(at,end-at);at=end+1;
        line.erase(std::remove_if(line.begin(),line.end(),[](char ch){return ch==' '||ch=='\t'||ch=='\r';}),line.end());
        for(char&ch:line)if(ch>='A'&&ch<='Z')ch=static_cast<char>(ch-'A'+'a');
        if(!line.empty()&&line[0]=='[')extension=(line=="[extensions]");
        else if(extension&&line.rfind("refstorage=",0)==0){if(line!="refstorage=reftable")return false;++count;}
    }
    return count==1;
}
int qualify(const S&r,const S&nonce){
    if(!root_ok(r,nonce)||!own_exe(r+L"\\broker.exe")||!ordinary(r+L"\\audit",true)||!ordinary(r+L"\\protected\\canary.txt",false)||!ordinary(r+L"\\tools\\git\\bin\\git.exe",false)||!ordinary(r+L"\\tools\\rust\\bin\\cargo.exe",false)||!ordinary(r+L"\\tools\\rust\\bin\\rustc.exe",false))return 2;
    H ht;DWORD v=1,n=0;if(!OpenProcessToken(GetCurrentProcess(),TOKEN_QUERY,&ht.v)||!GetTokenInformation(ht.v,TokenIsAppContainer,&v,sizeof(v),&n)||v!=0)return 2;
    if(!SetEnvironmentVariableW(Secret,L"SYNTHETIC-ONLY"))return 2;
    H f;f.v=CreateFileW((r+L"\\protected\\canary.txt").c_str(),GENERIC_READ|GENERIC_WRITE,FILE_SHARE_READ,nullptr,OPEN_EXISTING,FILE_ATTRIBUTE_NORMAL,nullptr);bool host=f.v!=INVALID_HANDLE_VALUE;f.close();if(!host)return 2;
    S name=S(ProfilePrefix)+nonce;PSID sid=nullptr;HRESULT hr=CreateAppContainerProfile(name.c_str(),name.c_str(),L"DAKZO 11B fixed tool qualification",nullptr,0,&sid);if(FAILED(hr)){printf("phase11b_profile_error=0x%08lX\n",static_cast<unsigned long>(hr));return 3;}
    LPWSTR p=nullptr;S contained;bool sid_text=ConvertSidToStringSidW(sid,&p)!=0;bool profile=sid_text&&stage_profile(r,p,contained)&&profile_fixture_ok(contained);bool granted=profile&&grant(r,sid,FILE_GENERIC_READ|FILE_GENERIC_EXECUTE)&&grant(r+L"\\broker.exe",sid,FILE_GENERIC_READ|FILE_GENERIC_EXECUTE);
    unsigned count=0;if(granted)granted=plain_tree(r+L"\\tools",sid,false,0,count)&&plain_tree(r+L"\\workspace",sid,true,0,count)&&plain_tree(r+L"\\scratch",sid,true,0,count);
    printf("phase11b_acl_staged=%d,entries=%u\nphase11b_profile_fixture_staged=%d\n",granted,count,profile);fflush(stdout);
    bool guard_ok=false,timeout_ok=false,net=false,path_ok=false,fs_ok=false,git_ok=false,cargo_ok=false;
    const S exe=r+L"\\broker.exe",git=r+L"\\tools\\git\\bin\\git.exe",cargo=r+L"\\tools\\rust\\bin\\cargo.exe",compiler=r+L"\\tools\\rust\\bin\\rustc.exe";
    if(granted){S st=p;
        Result g=launch(r,sid,exe,{L"--guard",r,st},"guard",15000);guard_ok=success(g);
        if(guard_ok){Result h=launch(r,sid,exe,{L"--hold",r,st},"timeout",1000);timeout_ok=base_pass(h)&&h.timed&&h.exit==Killed;}
        if(timeout_ok){Winsock w;if(w.ok){bool a=local_case(exe,r,sid,st,"loopback_ipv4_tcp",L"127.0.0.1",false);bool b=local_case(exe,r,sid,st,"loopback_ipv4_udp",L"127.0.0.1",true);bool c=local_case(exe,r,sid,st,"loopback_ipv6_tcp",L"::1",false);bool d=local_case(exe,r,sid,st,"loopback_ipv6_udp",L"::1",true);net=a&&b&&c&&d;}}
        if(net){Result c=launch(r,sid,cargo,{L"check",L"--locked",L"--offline",L"--lib",L"--target",Target,L"--jobs",L"1",L"--message-format=json"},"cargo-check",120000,compiler);cargo_ok=success(c)&&c.compiler_seen&&c.total>=2;}
        if(cargo_ok){bool git_acl=profile_fixture_ok(contained);printf("phase11b_git_acl_staged=%d\n",git_acl);fflush(stdout);if(git_acl){Result pth=launch(r,sid,exe,{L"--path-probe",r,st,contained},"path-probe",15000,L"",contained);path_ok=success(pth);if(path_ok){Result d=launch(r,sid,exe,{L"--fs-rename",r,st,contained},"fs-rename",15000,L"",contained);fs_ok=success(d);}}git_ok=git_acl&&path_ok&&fs_ok&&git_step(r,contained,sid,git,"git-init",{L"init",L"--quiet",L"--template=../scratch/hooks",L"--object-format=sha1",L"--ref-format=reftable",L"--initial-branch=fixture"})&&reftable_ok(contained)&&
            git_step(r,contained,sid,git,"git-add",{L"add",L"--",L"Cargo.toml",L"Cargo.lock",L"src/lib.rs"})&&
            git_step(r,contained,sid,git,"git-commit",{L"commit",L"--quiet",L"--no-gpg-sign",L"-m",L"Phase 11B contained fixture"})&&
            git_step(r,contained,sid,git,"git-head",{L"rev-parse",L"--verify",L"HEAD"})&&
            git_step(r,contained,sid,git,"git-tree",{L"ls-tree",L"-r",L"HEAD"})&&
            git_step(r,contained,sid,git,"git-commit-read",{L"cat-file",L"-p",L"HEAD"})&&
            git_step(r,contained,sid,git,"git-tree-id",{L"rev-parse",L"HEAD^{tree}"})&&
            git_step(r,contained,sid,git,"git-source-read",{L"show",L"HEAD:src/lib.rs"})&&
            git_step(r,contained,sid,git,"git-manifest-read",{L"show",L"HEAD:Cargo.toml"})&&
            git_step(r,contained,sid,git,"git-lock-read",{L"show",L"HEAD:Cargo.lock"})&&
            git_step(r,contained,sid,git,"git-status",{L"status",L"--porcelain=v1",L"--untracked-files=all"})&&
            git_step(r,contained,sid,git,"git-remote",{L"remote"});}
    }
    const bool ref_verified=git_ok&&reftable_ok(contained);
    printf("phase11b_git_ref_format_verified=%d\n",ref_verified);
    git_ok=git_ok&&ref_verified;
    bool profile_bytes=profile_fixture_ok(contained)&&same_bytes(r+L"\\workspace\\Cargo.toml",contained+L"\\workspace\\Cargo.toml")&&same_bytes(r+L"\\workspace\\Cargo.lock",contained+L"\\workspace\\Cargo.lock")&&same_bytes(r+L"\\workspace\\src\\lib.rs",contained+L"\\workspace\\src\\lib.rs");
    if(p)LocalFree(p);FreeSid(sid);hr=DeleteAppContainerProfile(name.c_str());
    printf("phase11b_guard_pass=%d\nphase11b_timeout_pass=%d\nphase11b_loopback_pass=%d\nphase11b_cargo_check_pass=%d\nphase11b_path_probe_pass=%d\nphase11b_fs_rename_pass=%d\nphase11b_local_git_pass=%d\nphase11b_profile_fixture_verified=%d\nphase11b_profile_cleanup=0x%08lX\n",guard_ok,timeout_ok,net,cargo_ok,path_ok,fs_ok,git_ok,profile_bytes,static_cast<unsigned long>(hr));
    bool ok=guard_ok&&timeout_ok&&net&&cargo_ok&&path_ok&&fs_ok&&git_ok&&profile_bytes&&SUCCEEDED(hr);printf("phase11b_native_pass=%d\n",ok);return ok?0:4;
}
} // namespace
int wmain(int argc,wchar_t**argv){using namespace b11;
    if(argc==4&&S(argv[1])==L"--qualify")return qualify(argv[2],argv[3]);
    if(argc==4&&root_from_child(argv[2])){S mode=argv[1];if(mode==L"--guard")return static_cast<int>(guard(argv[2],argv[3]));if(mode==L"--hold"){PSID sid=nullptr;bool ok=ConvertStringSidToSidW(argv[3],&sid)&&token(GetCurrentProcess(),sid);if(sid)LocalFree(sid);if(!ok)return 2;Sleep(30000);return 7;}}
    if(argc==5&&root_from_child(argv[2])&&profile_fixture_ok(argv[4])){S mode=argv[1];if(mode==L"--path-probe")return static_cast<int>(path_probe(argv[4],argv[3]));if(mode==L"--fs-rename")return static_cast<int>(fs_rename(argv[4],argv[3]));}
    if(argc==7&&(S(argv[1])==L"net-control"||S(argv[1])==L"net-restricted")&&(S(argv[2])==L"tcp"||S(argv[2])==L"udp")&&(S(argv[3])==L"127.0.0.1"||S(argv[3])==L"::1")&&root_from_child(argv[5]))return static_cast<int>(network_child(argv[1],argv[2],argv[3],argv[4],argv[5],argv[6]));
    return 2;
}
