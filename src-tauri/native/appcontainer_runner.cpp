#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <userenv.h>
#include <sddl.h>
#include <aclapi.h>
#include <algorithm>
#include <cstdint>
#include <string>
#include <vector>

namespace {
using S = std::wstring;
constexpr DWORD KILLED_CANCEL = 0xDA120001u;
constexpr DWORD KILLED_TIMEOUT = 0xDA120002u;
constexpr SIZE_T MIB = 1024u * 1024u;

struct Handle {
    HANDLE value = nullptr;
    ~Handle() { close(); }
    void close() { if (value && value != INVALID_HANDLE_VALUE) CloseHandle(value); value = nullptr; }
};
struct Attributes {
    LPPROC_THREAD_ATTRIBUTE_LIST value = nullptr;
    ~Attributes() { if (value) { DeleteProcThreadAttributeList(value); HeapFree(GetProcessHeap(), 0, value); } }
    bool init() {
        SIZE_T bytes = 0;
        InitializeProcThreadAttributeList(nullptr, 3, 0, &bytes);
        value = static_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, bytes));
        return value && InitializeProcThreadAttributeList(value, 3, 0, &bytes);
    }
};

bool ordinary(const S& path, bool directory) {
    DWORD attributes = GetFileAttributesW(path.c_str());
    return attributes != INVALID_FILE_ATTRIBUTES && !(attributes & FILE_ATTRIBUTE_REPARSE_POINT) &&
        !!(attributes & FILE_ATTRIBUTE_DIRECTORY) == directory;
}

S node_path(const S& path) {
    constexpr wchar_t UNC[] = L"\\\\?\\UNC\\";
    constexpr wchar_t LOCAL[] = L"\\\\?\\";
    if (path.rfind(UNC, 0) == 0) return L"\\\\" + path.substr(std::size(UNC) - 1);
    if (path.rfind(LOCAL, 0) == 0) return path.substr(std::size(LOCAL) - 1);
    return path;
}

bool grant_tree(const S& path, PSID sid, bool writable, unsigned depth, unsigned& count) {
    if (depth > 32 || ++count > 5000) return false;
    DWORD attributes = GetFileAttributesW(path.c_str());
    if (attributes == INVALID_FILE_ATTRIBUTES || (attributes & FILE_ATTRIBUTE_REPARSE_POINT)) return false;
    const bool directory = (attributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
    DWORD rights = FILE_GENERIC_READ | FILE_GENERIC_EXECUTE;
    if (writable) rights |= FILE_GENERIC_WRITE | DELETE | (directory ? FILE_DELETE_CHILD : 0);
    EXPLICIT_ACCESSW entry{};
    entry.grfAccessPermissions = rights;
    entry.grfAccessMode = GRANT_ACCESS;
    entry.grfInheritance = directory ? SUB_CONTAINERS_AND_OBJECTS_INHERIT : NO_INHERITANCE;
    BuildTrusteeWithSidW(&entry.Trustee, sid);
    PACL old_acl = nullptr, new_acl = nullptr;
    PSECURITY_DESCRIPTOR descriptor = nullptr;
    DWORD error = GetNamedSecurityInfoW(const_cast<wchar_t*>(path.c_str()), SE_FILE_OBJECT,
        DACL_SECURITY_INFORMATION, nullptr, nullptr, &old_acl, nullptr, &descriptor);
    if (!error) error = SetEntriesInAclW(1, &entry, old_acl, &new_acl);
    if (!error) error = SetNamedSecurityInfoW(const_cast<wchar_t*>(path.c_str()), SE_FILE_OBJECT,
        DACL_SECURITY_INFORMATION, nullptr, nullptr, new_acl, nullptr);
    if (new_acl) LocalFree(new_acl);
    if (descriptor) LocalFree(descriptor);
    if (error) return false;
    if (!directory) return true;
    WIN32_FIND_DATAW found{};
    HANDLE search = FindFirstFileW((path + L"\\*").c_str(), &found);
    if (search == INVALID_HANDLE_VALUE) return GetLastError() == ERROR_FILE_NOT_FOUND;
    bool ok = true;
    do {
        S name = found.cFileName;
        if (name == L"." || name == L"..") continue;
        if (!grant_tree(path + L"\\" + name, sid, writable, depth + 1, count)) { ok = false; break; }
    } while (FindNextFileW(search, &found));
    if (ok) ok = GetLastError() == ERROR_NO_MORE_FILES;
    FindClose(search);
    return ok;
}

bool token_is_exact_appcontainer(HANDLE process, PSID expected, bool& zero_capabilities) {
    Handle token;
    if (!OpenProcessToken(process, TOKEN_QUERY, &token.value)) return false;
    DWORD value = 0, bytes = 0;
    if (!GetTokenInformation(token.value, TokenIsAppContainer, &value, sizeof(value), &bytes) || value != 1) return false;
    GetTokenInformation(token.value, TokenAppContainerSid, nullptr, 0, &bytes);
    if (!bytes) return false;
    std::vector<BYTE> sid_buffer(bytes);
    if (!GetTokenInformation(token.value, TokenAppContainerSid, sid_buffer.data(), bytes, &bytes)) return false;
    auto app = reinterpret_cast<TOKEN_APPCONTAINER_INFORMATION*>(sid_buffer.data());
    if (!app->TokenAppContainer || !EqualSid(app->TokenAppContainer, expected)) return false;
    bytes = 0;
    GetTokenInformation(token.value, TokenCapabilities, nullptr, 0, &bytes);
    if (!bytes) return false;
    std::vector<BYTE> capability_buffer(bytes);
    if (!GetTokenInformation(token.value, TokenCapabilities, capability_buffer.data(), bytes, &bytes)) return false;
    zero_capabilities = reinterpret_cast<TOKEN_GROUPS*>(capability_buffer.data())->GroupCount == 0;
    return zero_capabilities;
}

bool same_image(HANDLE process, const S& expected) {
    wchar_t actual[32768]{};
    DWORD size = static_cast<DWORD>(std::size(actual));
    if (!QueryFullProcessImageNameW(process, 0, actual, &size)) return false;
    Handle a, b;
    a.value = CreateFileW(S(actual, size).c_str(), FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, nullptr, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
    b.value = CreateFileW(expected.c_str(), FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, nullptr, OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
    BY_HANDLE_FILE_INFORMATION ia{}, ib{};
    return a.value != INVALID_HANDLE_VALUE && b.value != INVALID_HANDLE_VALUE &&
        GetFileInformationByHandle(a.value, &ia) && GetFileInformationByHandle(b.value, &ib) &&
        !(ia.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) && !(ib.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) &&
        ia.dwVolumeSerialNumber == ib.dwVolumeSerialNumber && ia.nFileIndexHigh == ib.nFileIndexHigh && ia.nFileIndexLow == ib.nFileIndexLow;
}

bool configure_job(Handle& job) {
    job.value = CreateJobObjectW(nullptr, nullptr);
    if (!job.value) return false;
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION requested{}, actual{};
    requested.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE |
        JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_JOB_MEMORY |
        JOB_OBJECT_LIMIT_PROCESS_TIME;
    requested.BasicLimitInformation.ActiveProcessLimit = 8;
    requested.BasicLimitInformation.PerProcessUserTimeLimit.QuadPart = 90LL * 10000000LL;
    requested.ProcessMemoryLimit = 768u * MIB;
    requested.JobMemoryLimit = 1536u * MIB;
    return SetInformationJobObject(job.value, JobObjectExtendedLimitInformation, &requested, sizeof(requested)) &&
        QueryInformationJobObject(job.value, JobObjectExtendedLimitInformation, &actual, sizeof(actual), nullptr) &&
        actual.BasicLimitInformation.LimitFlags == requested.BasicLimitInformation.LimitFlags &&
        actual.BasicLimitInformation.ActiveProcessLimit == requested.BasicLimitInformation.ActiveProcessLimit &&
        actual.BasicLimitInformation.PerProcessUserTimeLimit.QuadPart == requested.BasicLimitInformation.PerProcessUserTimeLimit.QuadPart &&
        actual.ProcessMemoryLimit == requested.ProcessMemoryLimit && actual.JobMemoryLimit == requested.JobMemoryLimit;
}

bool empty_job(HANDLE job) {
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION accounting{};
    alignas(JOBOBJECT_BASIC_PROCESS_ID_LIST) BYTE buffer[sizeof(JOBOBJECT_BASIC_PROCESS_ID_LIST) + 16 * sizeof(ULONG_PTR)]{};
    auto ids = reinterpret_cast<JOBOBJECT_BASIC_PROCESS_ID_LIST*>(buffer);
    return QueryInformationJobObject(job, JobObjectBasicAccountingInformation, &accounting, sizeof(accounting), nullptr) &&
        accounting.ActiveProcesses == 0 && QueryInformationJobObject(job, JobObjectBasicProcessIdList, ids, sizeof(buffer), nullptr) &&
        ids->NumberOfAssignedProcesses == 0 && ids->NumberOfProcessIdsInList == 0;
}

std::vector<wchar_t> environment(const S& workspace, const S& tools) {
    wchar_t windows[MAX_PATH]{}, local[32768]{};
    UINT windows_len = GetWindowsDirectoryW(windows, MAX_PATH);
    DWORD local_len = GetEnvironmentVariableW(L"LOCALAPPDATA", local, static_cast<DWORD>(std::size(local)));
    if (!windows_len || windows_len >= MAX_PATH || !local_len || local_len >= std::size(local)) return {};
    const S node_workspace = node_path(workspace), node_tools = node_path(tools);
    const S temp = node_workspace + L"\\.dakzo-test-temp";
    std::vector<S> entries = {
        L"CI=1", L"NO_COLOR=1", L"DAKZO_ISOLATED=1", L"HOME=" + temp,
        L"LOCALAPPDATA=" + S(local, local_len), L"PATH=" + node_tools + L";" + S(windows, windows_len) + L"\\System32",
        L"NODE_OPTIONS=--preserve-symlinks --preserve-symlinks-main",
        L"SYSTEMROOT=" + S(windows, windows_len), L"TEMP=" + temp, L"TMP=" + temp,
        L"USERPROFILE=" + temp, L"WINDIR=" + S(windows, windows_len)
    };
    std::sort(entries.begin(), entries.end(), [](const S& a, const S& b) { return _wcsicmp(a.c_str(), b.c_str()) < 0; });
    std::vector<wchar_t> block;
    for (const auto& entry : entries) { block.insert(block.end(), entry.begin(), entry.end()); block.push_back(0); }
    block.push_back(0);
    return block;
}
}

extern "C" {
typedef int(__cdecl* dakzo_cancel_fn)(void*);
struct DakzoNativeResult {
    std::uint32_t version;
    std::uint32_t flags;
    std::uint32_t exit_code;
    std::uint32_t os_error;
    std::uint32_t total_processes;
    std::uint32_t terminated_processes;
    std::uint32_t failure_stage;
};

__declspec(dllexport) int __cdecl dakzo_run_appcontainer(
    const wchar_t* profile_name, const wchar_t* workspace_arg, const wchar_t* tools_arg,
    const wchar_t* executable_arg, wchar_t* command_line, const wchar_t* stdout_path,
    const wchar_t* stderr_path, std::uint32_t timeout_ms, dakzo_cancel_fn cancel, void* cancel_context,
    DakzoNativeResult* result) {
    if (!result) return 1;
    *result = DakzoNativeResult{2, 0, STILL_ACTIVE, 0, 0, 0, 0};
    if (!profile_name || !workspace_arg || !tools_arg || !executable_arg || !command_line ||
        !stdout_path || !stderr_path || timeout_ms < 100 || timeout_ms > 300000) {
        result->failure_stage = 1; result->os_error = ERROR_INVALID_PARAMETER; return 2;
    }
    const S workspace(workspace_arg), tools(tools_arg), executable(executable_arg);
    const S process_workspace = node_path(workspace), process_executable = node_path(executable);
    const S temp = workspace + L"\\.dakzo-test-temp";
    if (!ordinary(workspace, true) || !ordinary(temp, true) || !ordinary(tools, true) || !ordinary(executable, false)) {
        result->failure_stage = 2; result->os_error = GetLastError(); if (!result->os_error) result->os_error = ERROR_INVALID_DATA; return 3;
    }
    PSID sid = nullptr;
    bool registered_profile = true;
    HRESULT profile_status = CreateAppContainerProfile(profile_name, profile_name,
        L"DAKZO isolated coding verification", nullptr, 0, &sid);
    if (FAILED(profile_status) || !sid) {
        registered_profile = false; sid = nullptr;
        profile_status = DeriveAppContainerSidFromAppContainerName(profile_name, &sid);
        if (FAILED(profile_status) || !sid) { result->failure_stage = 3; result->os_error = static_cast<DWORD>(profile_status); return 4; }
        result->flags |= 16384u;
    } else result->flags |= 1u;
    auto cleanup_profile = [&]() {
        if (sid) { FreeSid(sid); sid = nullptr; }
        HRESULT removed = registered_profile ? DeleteAppContainerProfile(profile_name) : S_OK;
        if (SUCCEEDED(removed)) result->flags |= 1024u; else {
            if (!result->failure_stage) result->failure_stage = 15;
            if (!result->os_error) result->os_error = static_cast<DWORD>(removed);
        }
    };
    unsigned entries = 0;
    if (!grant_tree(tools, sid, false, 0, entries) || !grant_tree(workspace, sid, false, 0, entries) ||
        !grant_tree(temp, sid, true, 0, entries)) {
        result->failure_stage = 4; result->os_error = GetLastError(); if (!result->os_error) result->os_error = ERROR_ACCESS_DENIED;
        cleanup_profile(); return 5;
    }
    result->flags |= 2u;
    Handle job;
    if (!configure_job(job)) { result->failure_stage = 5; result->os_error = GetLastError(); cleanup_profile(); return 6; }
    result->flags |= 4u;
    SECURITY_ATTRIBUTES security{sizeof(security), nullptr, TRUE};
    Handle output, error, input;
    output.value = CreateFileW(stdout_path, GENERIC_WRITE, FILE_SHARE_READ, &security, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
    error.value = CreateFileW(stderr_path, GENERIC_WRITE, FILE_SHARE_READ, &security, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
    input.value = CreateFileW(L"NUL", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, &security, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (output.value == INVALID_HANDLE_VALUE || error.value == INVALID_HANDLE_VALUE || input.value == INVALID_HANDLE_VALUE) {
        result->failure_stage = 6; result->os_error = GetLastError(); cleanup_profile(); return 7;
    }
    Attributes attributes;
    if (!attributes.init()) { result->failure_stage = 7; result->os_error = GetLastError(); cleanup_profile(); return 8; }
    HANDLE jobs[] = {job.value};
    HANDLE handles[] = {input.value, output.value, error.value};
    SECURITY_CAPABILITIES capabilities{};
    capabilities.AppContainerSid = sid;
    if (!UpdateProcThreadAttribute(attributes.value, 0, PROC_THREAD_ATTRIBUTE_JOB_LIST, jobs, sizeof(jobs), nullptr, nullptr) ||
        !UpdateProcThreadAttribute(attributes.value, 0, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &capabilities, sizeof(capabilities), nullptr, nullptr) ||
        !UpdateProcThreadAttribute(attributes.value, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, handles, sizeof(handles), nullptr, nullptr)) {
        result->failure_stage = 8; result->os_error = GetLastError(); cleanup_profile(); return 9;
    }
    STARTUPINFOEXW startup{};
    startup.StartupInfo.cb = sizeof(startup);
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = input.value;
    startup.StartupInfo.hStdOutput = output.value;
    startup.StartupInfo.hStdError = error.value;
    startup.lpAttributeList = attributes.value;
    PROCESS_INFORMATION information{};
    auto env = environment(workspace, tools);
    if (env.empty() || !CreateProcessW(process_executable.c_str(), command_line, nullptr, nullptr, TRUE,
        EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
        env.data(), process_workspace.c_str(), &startup.StartupInfo, &information)) {
        result->failure_stage = 9; result->os_error = env.empty() ? ERROR_ENVVAR_NOT_FOUND : GetLastError(); cleanup_profile(); return 10;
    }
    Handle process, thread;
    process.value = information.hProcess;
    thread.value = information.hThread;
    bool zero_capabilities = false;
    if (token_is_exact_appcontainer(process.value, sid, zero_capabilities)) result->flags |= 8u;
    if (zero_capabilities) result->flags |= 16u;
    BOOL member = FALSE;
    if (IsProcessInJob(process.value, job.value, &member) && member) result->flags |= 32u;
    if (same_image(process.value, executable)) result->flags |= 64u;
    const std::uint32_t pre_resume = 4u | 8u | 16u | 32u | 64u;
    DWORD resume_result = 0;
    if ((result->flags & pre_resume) != pre_resume || (resume_result = ResumeThread(thread.value)) != 1) {
        TerminateJobObject(job.value, KILLED_CANCEL);
        result->failure_stage = 10;
        result->os_error = (result->flags & pre_resume) != pre_resume ? ERROR_ACCESS_DENIED : GetLastError();
    } else {
        result->flags |= 128u;
        ULONGLONG start = GetTickCount64();
        for (;;) {
            DWORD wait = WaitForSingleObject(process.value, 20);
            if (wait == WAIT_OBJECT_0) { result->flags |= 256u; break; }
            if (wait != WAIT_TIMEOUT) { result->failure_stage = 11; result->os_error = GetLastError(); break; }
            if (cancel && cancel(cancel_context)) { result->flags |= 2048u; TerminateJobObject(job.value, KILLED_CANCEL); break; }
            if (GetTickCount64() - start >= timeout_ms) { result->flags |= 4096u; TerminateJobObject(job.value, KILLED_TIMEOUT); break; }
        }
    }
    if (WaitForSingleObject(process.value, 5000) != WAIT_OBJECT_0) {
        result->failure_stage = 12;
        result->os_error = ERROR_TIMEOUT;
        TerminateJobObject(job.value, KILLED_TIMEOUT);
        WaitForSingleObject(process.value, 5000);
    }
    DWORD exit_code = STILL_ACTIVE;
    if (GetExitCodeProcess(process.value, &exit_code)) { result->exit_code = exit_code; result->flags |= 256u; }
    else { result->failure_stage = 13; result->os_error = GetLastError(); }
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION accounting{};
    if (QueryInformationJobObject(job.value, JobObjectBasicAccountingInformation, &accounting, sizeof(accounting), nullptr)) {
        result->total_processes = accounting.TotalProcesses;
        result->terminated_processes = accounting.TotalTerminatedProcesses;
    }
    thread.close(); process.close(); output.close(); error.close(); input.close();
    if (empty_job(job.value)) result->flags |= 512u;
    else if (!result->failure_stage) { result->failure_stage = 14; result->os_error = GetLastError(); }
    job.close();
    cleanup_profile();
    const std::uint32_t required = 2u | 4u | 8u | 16u | 32u | 64u | 128u | 256u | 512u | 1024u;
    if (!result->failure_stage && (result->flags & required) == required && (result->flags & (1u | 16384u))) result->flags |= 8192u;
    return (result->flags & 8192u) ? 0 : 11;
}
}
