"""F00-only process ownership, not a sandbox or authorization mechanism.

Follows the existing native runner's job-at-creation/readback pattern. No
post-launch AssignProcess race, breakaway, host fallback, service or elevation.
https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects
https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute
"""
import ctypes as C
from ctypes import wintypes as W
import math
import os
from pathlib import Path
import subprocess
import sys
import time


class BasicLimit(C.Structure):
    _fields_ = [('PerProcessUserTimeLimit', C.c_int64), ('PerJobUserTimeLimit', C.c_int64),
                ('LimitFlags', W.DWORD), ('MinimumWorkingSetSize', C.c_size_t),
                ('MaximumWorkingSetSize', C.c_size_t), ('ActiveProcessLimit', W.DWORD),
                ('Affinity', C.c_size_t), ('PriorityClass', W.DWORD), ('SchedulingClass', W.DWORD)]


class ExtendedLimit(C.Structure):
    _fields_ = [('BasicLimitInformation', BasicLimit), ('IoInfo', C.c_uint64 * 6),
                ('ProcessMemoryLimit', C.c_size_t), ('JobMemoryLimit', C.c_size_t),
                ('PeakProcessMemoryUsed', C.c_size_t), ('PeakJobMemoryUsed', C.c_size_t)]


class Accounting(C.Structure):
    _fields_ = [('times', C.c_int64 * 4), ('TotalPageFaultCount', W.DWORD),
                ('TotalProcesses', W.DWORD), ('ActiveProcesses', W.DWORD),
                ('TotalTerminatedProcesses', W.DWORD)]


class ProcessIds(C.Structure):
    _fields_ = [('assigned', W.DWORD), ('count', W.DWORD), ('ids', C.c_size_t * 8)]


class Startup(C.Structure):
    _fields_ = [('cb', W.DWORD), ('lpReserved', W.LPWSTR), ('lpDesktop', W.LPWSTR),
                ('lpTitle', W.LPWSTR), ('dwX', W.DWORD), ('dwY', W.DWORD),
                ('dwXSize', W.DWORD), ('dwYSize', W.DWORD), ('dwXCountChars', W.DWORD),
                ('dwYCountChars', W.DWORD), ('dwFillAttribute', W.DWORD),
                ('dwFlags', W.DWORD), ('wShowWindow', W.WORD), ('cbReserved2', W.WORD),
                ('lpReserved2', C.c_void_p), ('hStdInput', W.HANDLE),
                ('hStdOutput', W.HANDLE), ('hStdError', W.HANDLE)]


class StartupEx(C.Structure):
    _fields_ = [('startup', Startup), ('attributes', C.c_void_p)]


class ProcessInfo(C.Structure):
    _fields_ = [('process', W.HANDLE), ('thread', W.HANDLE), ('pid', W.DWORD), ('tid', W.DWORD)]


def kernel_api():
    if sys.platform != 'win32' or C.sizeof(C.c_void_p) != 8:
        raise ValueError('F00 requires the reviewed Windows x64 runtime')
    k = C.WinDLL('kernel32', use_last_error=True)
    signatures = {
        'CreateJobObjectW': ([C.c_void_p, W.LPCWSTR], W.HANDLE),
        'SetInformationJobObject': ([W.HANDLE, C.c_int, C.c_void_p, W.DWORD], W.BOOL),
        'QueryInformationJobObject': ([W.HANDLE, C.c_int, C.c_void_p, W.DWORD, C.c_void_p], W.BOOL),
        'InitializeProcThreadAttributeList': ([C.c_void_p, W.DWORD, W.DWORD, C.POINTER(C.c_size_t)], W.BOOL),
        'UpdateProcThreadAttribute': ([C.c_void_p, W.DWORD, C.c_size_t, C.c_void_p, C.c_size_t, C.c_void_p, C.c_void_p], W.BOOL),
        'DeleteProcThreadAttributeList': ([C.c_void_p], None),
        'CreateProcessW': ([W.LPCWSTR, W.LPWSTR, C.c_void_p, C.c_void_p, W.BOOL, W.DWORD, C.c_void_p, W.LPCWSTR, C.c_void_p, C.POINTER(ProcessInfo)], W.BOOL),
        'IsProcessInJob': ([W.HANDLE, W.HANDLE, C.POINTER(W.BOOL)], W.BOOL),
        'ResumeThread': ([W.HANDLE], W.DWORD),
        'WaitForSingleObject': ([W.HANDLE, W.DWORD], W.DWORD),
        'GetExitCodeProcess': ([W.HANDLE, C.POINTER(W.DWORD)], W.BOOL),
        'TerminateJobObject': ([W.HANDLE, W.UINT], W.BOOL),
        'CloseHandle': ([W.HANDLE], W.BOOL),
    }
    for name, (args, result) in signatures.items():
        fn = getattr(k, name)
        fn.argtypes, fn.restype = args, result
    return k


def checked(result, stage):
    if not result:
        raise ValueError('F00 job ' + stage + ' failed (Win32 ' + str(C.get_last_error()) + ')')


class WindowsJobProcess:
    def __init__(self, argv, *, env, cwd):
        if (not isinstance(argv, list) or not argv or
                any(type(a) is not str or '\0' in a for a in argv) or
                not Path(argv[0]).is_absolute() or not Path(cwd).is_absolute()):
            raise ValueError('F00 requires absolute executable and working directory')
        if (type(env) is not dict or any(type(k) is not str or type(v) is not str or
                not k or '=' in k or '\0' in k + v for k, v in env.items()) or
                len({k.upper() for k in env}) != len(env)):
            raise ValueError('Invalid F00 environment')
        command = subprocess.list2cmdline(argv)
        environment = '\0'.join(k + '=' + env[k] for k in sorted(env, key=str.upper)) + '\0\0'
        if len(command) >= 32767 or len(environment) > 32767:
            raise ValueError('F00 launch size limit')
        self.k = kernel_api()
        self.job = self.process = None
        self.returncode = None
        self._empty_confirmed = False
        self.stdout = self.stderr = None
        descriptors = []
        attributes = None
        pi = ProcessInfo()
        try:
            self.job = self.k.CreateJobObjectW(None, None)
            checked(self.job, 'create')
            limits = ExtendedLimit()
            limits.BasicLimitInformation.LimitFlags = 0x2000 | 0x8 | 0x200
            limits.BasicLimitInformation.ActiveProcessLimit = 8
            limits.JobMemoryLimit = 512 * 1024 * 1024
            checked(self.k.SetInformationJobObject(self.job, 9, C.byref(limits), C.sizeof(limits)), 'limits')
            actual = ExtendedLimit()
            checked(self.k.QueryInformationJobObject(self.job, 9, C.byref(actual), C.sizeof(actual), None), 'limit readback')
            if (actual.BasicLimitInformation.LimitFlags != limits.BasicLimitInformation.LimitFlags or
                    actual.BasicLimitInformation.ActiveProcessLimit != 8 or actual.JobMemoryLimit != limits.JobMemoryLimit):
                raise ValueError('F00 job limit readback mismatch')
            # Parent read ends and job handle are non-inheritable. Only these
            # three explicit stdio handles enter the new process.
            import msvcrt
            input_fd = os.open(os.devnull, os.O_RDONLY)
            descriptors.append(input_fd)
            out_read, out_write = os.pipe()
            descriptors.extend((out_read, out_write))
            err_read, err_write = os.pipe()
            descriptors.extend((err_read, err_write))
            handles = (W.HANDLE * 3)(*(msvcrt.get_osfhandle(fd) for fd in (input_fd, out_write, err_write)))
            for handle in handles:
                os.set_handle_inheritable(handle, True)
            size = C.c_size_t()
            self.k.InitializeProcThreadAttributeList(None, 2, 0, C.byref(size))
            if not 0 < size.value <= 65536:
                raise ValueError('F00 attribute size invalid')
            buffer = C.create_string_buffer(size.value)
            checked(self.k.InitializeProcThreadAttributeList(buffer, 2, 0, C.byref(size)), 'attributes')
            attributes = buffer
            jobs = (W.HANDLE * 1)(self.job)
            checked(self.k.UpdateProcThreadAttribute(buffer, 0, 0x2000D, jobs, C.sizeof(jobs), None, None), 'job-at-creation')
            checked(self.k.UpdateProcThreadAttribute(buffer, 0, 0x20002, handles, C.sizeof(handles), None, None), 'handle allowlist')
            si = StartupEx()
            si.startup.cb = C.sizeof(si)
            si.startup.dwFlags = 0x100
            si.startup.hStdInput, si.startup.hStdOutput, si.startup.hStdError = handles
            si.attributes = C.cast(buffer, C.c_void_p)
            command_buffer = C.create_unicode_buffer(command)
            env_buffer = C.create_unicode_buffer(environment)
            checked(self.k.CreateProcessW(argv[0], command_buffer, None, None, True,
                    0x80000 | 0x4 | 0x400 | 0x08000000, env_buffer, cwd, C.byref(si), C.byref(pi)), 'process creation')
            self.process, self.pid = pi.process, pi.pid
            member = W.BOOL()
            checked(self.k.IsProcessInJob(self.process, self.job, C.byref(member)), 'membership readback')
            if not member.value:
                raise ValueError('F00 process outside owned job')
            self.stdout = os.fdopen(out_read, 'rb', buffering=0)
            descriptors.remove(out_read)
            self.stderr = os.fdopen(err_read, 'rb', buffering=0)
            descriptors.remove(err_read)
            if self.k.ResumeThread(pi.thread) != 1:
                raise ValueError('F00 suspended process resume failed')
        except BaseException:
            # Job membership is set by CreateProcess itself, before user code.
            # Closing the noninherited job kills its members even on parent exit.
            try:
                self.close(timeout=2)
            finally:
                for pipe in (self.stdout, self.stderr):
                    if pipe is not None:
                        pipe.close()
            raise
        finally:
            if pi.thread:
                self.k.CloseHandle(pi.thread)
            if attributes is not None:
                self.k.DeleteProcThreadAttributeList(attributes)
            for fd in descriptors:
                os.close(fd)

    def poll(self):
        if self.returncode is not None:
            return self.returncode
        if not self.process:
            raise ValueError('F00 process handle unavailable')
        result = self.k.WaitForSingleObject(self.process, 0)
        if result == 258:
            return None
        if result != 0:
            raise ValueError('F00 process wait failed')
        code = W.DWORD()
        checked(self.k.GetExitCodeProcess(self.process, C.byref(code)), 'exit readback')
        self.returncode = code.value
        return self.returncode

    def wait(self, timeout):
        if type(timeout) not in (int, float) or not math.isfinite(timeout) or not 0 <= timeout <= 300:
            raise ValueError('Invalid F00 wait bound')
        if self.poll() is not None:
            return self.returncode
        result = self.k.WaitForSingleObject(self.process, math.ceil(timeout * 1000))
        if result == 258:
            raise subprocess.TimeoutExpired('F00 owned process', timeout)
        if result != 0:
            raise ValueError('F00 process wait failed')
        return self.poll()

    def tree_empty(self):
        if not self.job:
            return self._empty_confirmed
        accounting, ids = Accounting(), ProcessIds()
        checked(self.k.QueryInformationJobObject(self.job, 1, C.byref(accounting), C.sizeof(accounting), None), 'accounting')
        checked(self.k.QueryInformationJobObject(self.job, 3, C.byref(ids), C.sizeof(ids), None), 'process list')
        return accounting.ActiveProcesses == 0 and ids.assigned == 0 and ids.count == 0

    def kill(self):
        if self.job:
            checked(self.k.TerminateJobObject(self.job, 0xF000), 'termination')

    def close(self, timeout=2):
        if not self.job:
            if getattr(self, '_handle_cleanup_uncertain', False):
                raise ValueError('F00 job handle cleanup unconfirmed')
            return
        deadline = time.monotonic() + min(max(timeout, 0), 2)
        try:
            if not self.tree_empty():
                self.kill()
            while not self.tree_empty():
                if time.monotonic() >= deadline:
                    raise ValueError('F00 job cleanup unconfirmed')
                time.sleep(min(0.01, max(0, deadline - time.monotonic())))
            if self.process:
                try:
                    self.wait(timeout=max(0, deadline - time.monotonic()))
                except subprocess.TimeoutExpired:
                    raise ValueError('F00 job cleanup unconfirmed') from None
            self._empty_confirmed = True
        finally:
            # A successful process/job readback is not proof of handle release.
            # Attempt each closure once, even if the other fails. A failed
            # close leaves ownership uncertain; do not retry an ambiguous
            # numeric handle or permit a later close to report success.
            failed = False
            for name in ('process', 'job'):
                handle = getattr(self, name)
                if handle:
                    try:
                        if not self.k.CloseHandle(handle):
                            failed = True
                    except Exception:
                        failed = True
                    finally:
                        setattr(self, name, None)
            if failed:
                self._empty_confirmed = False
                self._handle_cleanup_uncertain = True
                raise ValueError('F00 job handle cleanup unconfirmed') from None
