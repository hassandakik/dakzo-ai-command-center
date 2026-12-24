"""Native Windows job tests using fixed inert Python children, not inventory."""
import ctypes
import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import time
import unittest
from unittest.mock import patch


class JobRegression(unittest.TestCase):
    def module(self):
        path = Path(__file__).with_name('windows_job.py')
        self.assertTrue(path.is_file(), 'atomic Windows job launcher missing')
        spec = importlib.util.spec_from_file_location('f00_windows_job', path)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return module

    def launch(self, code):
        module = self.module()
        child = module.WindowsJobProcess([sys.executable, '-I', '-B', '-c', code],
                                        env={'SystemRoot': os.environ.get('SystemRoot', '')},
                                        cwd=str(Path(__file__).parent))
        self.addCleanup(self.dispose, child)
        return child

    def dispose(self, child):
        child.kill()
        child.close(timeout=2)
        child.stdout.close()
        child.stderr.close()

    def test_owned_success_has_empty_job(self):
        child = self.launch('import os; os.write(1, b"owned")')
        self.assertEqual(child.wait(timeout=5), 0)
        self.assertEqual(child.stdout.read(), b'owned')
        # Process signaling can precede job accounting becoming quiescent.
        child.close(timeout=2)
        self.assertTrue(child.tree_empty())

    def test_kill_owns_descendant_even_after_parent_exits(self):
        child = self.launch('import subprocess,sys,os; p=subprocess.Popen([sys.executable,"-I","-B","-c","import time; time.sleep(30)"],stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); os.write(1,str(p.pid).encode())')
        self.assertEqual(child.wait(timeout=5), 0)
        pid = int(child.stdout.read())
        kernel = ctypes.WinDLL('kernel32', use_last_error=True)
        kernel.OpenProcess.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_uint32]
        kernel.OpenProcess.restype = ctypes.c_void_p
        kernel.WaitForSingleObject.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
        kernel.CloseHandle.argtypes = [ctypes.c_void_p]
        handle = kernel.OpenProcess(0x100000, False, pid)
        self.assertTrue(handle, 'test descendant could not be independently observed')
        try:
            self.assertFalse(child.tree_empty())
            child.kill()
            child.close(timeout=2)
            self.assertEqual(kernel.WaitForSingleObject(handle, 1000), 0, 'descendant survived job termination')
        finally:
            kernel.CloseHandle(handle)

    def test_breakaway_child_is_denied(self):
        child = self.launch('import subprocess,sys;\ntry:\n subprocess.Popen([sys.executable,"-I","-B","-c","pass"],creationflags=0x01000000)\nexcept OSError:\n print("denied")\nelse:\n raise SystemExit(9)')
        self.assertEqual(child.wait(timeout=5), 0)
        self.assertEqual(child.stdout.read().strip(), b'denied')

    def test_abrupt_owner_exit_closes_noninherited_job(self):
        module_path = str(Path(__file__).with_name('windows_job.py').resolve())
        code = ('import importlib.util,os,sys,time; '
                f's=importlib.util.spec_from_file_location("owned_job",{module_path!r}); '
                'm=importlib.util.module_from_spec(s); s.loader.exec_module(m); '
                'p=m.WindowsJobProcess([sys.executable,"-I","-B","-c","import time; time.sleep(30)"],env={},cwd=os.getcwd()); '
                'print(p.pid,flush=True); time.sleep(0.5); os._exit(0)')
        owner = self.launch(code)
        pid = int(owner.stdout.readline())
        kernel = ctypes.WinDLL('kernel32', use_last_error=True)
        kernel.OpenProcess.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_uint32]
        kernel.OpenProcess.restype = ctypes.c_void_p
        kernel.WaitForSingleObject.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
        kernel.CloseHandle.argtypes = [ctypes.c_void_p]
        handle = kernel.OpenProcess(0x100000, False, pid)
        self.assertTrue(handle, 'test child could not be independently observed')
        try:
            self.assertEqual(owner.wait(timeout=5), 0)
            # Outer job remains open: only the crashed inner owner's handle
            # closure can terminate this child here, not test cleanup.
            self.assertEqual(kernel.WaitForSingleObject(handle, 1000), 0)
        finally:
            kernel.CloseHandle(handle)

    def test_wait_deadline_does_not_report_exit(self):
        child = self.launch('import time; time.sleep(30)')
        started = time.monotonic()
        with self.assertRaises(subprocess.TimeoutExpired):
            child.wait(timeout=0.05)
        self.assertLess(time.monotonic() - started, 1)
        self.assertIsNone(child.poll())

    def test_constructor_failure_closes_job_even_if_termination_fails(self):
        module = self.module()
        api = module.kernel_api()
        api.OpenProcess.argtypes = [ctypes.c_uint32, ctypes.c_int, ctypes.c_uint32]
        api.OpenProcess.restype = ctypes.c_void_p
        captured = {'closed': set()}
        class FaultKernel:
            def __getattr__(self, name): return getattr(api, name)
            def CreateJobObjectW(self, *args):
                captured['job'] = api.CreateJobObjectW(*args)
                return captured['job']
            def CreateProcessW(self, *args):
                result = api.CreateProcessW(*args)
                if result:
                    info = args[-1]._obj
                    captured['process'] = info.process
                    captured['observer'] = api.OpenProcess(0x100000, False, info.pid)
                return result
            def ResumeThread(self, handle): return 0xffffffff
            def TerminateJobObject(self, *args): return 0
            def CloseHandle(self, handle):
                result = api.CloseHandle(handle)
                if result: captured['closed'].add(handle)
                return result
        try:
            with patch.object(module, 'kernel_api', return_value=FaultKernel()):
                with self.assertRaises(ValueError):
                    module.WindowsJobProcess([sys.executable, '-I', '-B', '-c', 'pass'],
                                             env={'SystemRoot': os.environ.get('SystemRoot', '')},
                                             cwd=str(Path(__file__).parent))
            self.assertTrue(captured.get('observer'))
            self.assertEqual(api.WaitForSingleObject(captured['observer'], 1000), 0,
                             'failed constructor left suspended process alive')
            self.assertIn(captured['job'], captured['closed'])
            self.assertIn(captured['process'], captured['closed'])
        finally:
            for key in ('job', 'process'):
                if captured.get(key) and captured[key] not in captured['closed']:
                    api.CloseHandle(captured[key])
            if captured.get('observer'):
                api.WaitForSingleObject(captured['observer'], 2000)
                api.CloseHandle(captured['observer'])

    def test_handle_close_failure_denies_cleanup_and_attempts_both_handles(self):
        module = self.module()
        for failed in (11, 12):
            for raises in (False, True):
                with self.subTest(failed=failed, raises=raises):
                    calls = []
                    class Kernel:
                        def QueryInformationJobObject(self, *args): return True
                        def WaitForSingleObject(self, *args): return 0
                        def GetExitCodeProcess(self, *args): return True
                        def CloseHandle(self, handle):
                            calls.append(handle)
                            if handle == failed and raises:
                                raise OSError('synthetic private diagnostic')
                            return handle != failed
                    child = module.WindowsJobProcess.__new__(module.WindowsJobProcess)
                    child.k = Kernel()
                    child.job, child.process, child.returncode = 11, 12, None
                    child._empty_confirmed = False
                    with self.assertRaisesRegex(ValueError, 'handle cleanup unconfirmed'):
                        child.close(timeout=1)
                    self.assertEqual(calls, [12, 11])
                    self.assertFalse(child.tree_empty())
                    self.assertIsNone(child.job)
                    self.assertIsNone(child.process)
                    with self.assertRaisesRegex(ValueError, 'handle cleanup unconfirmed'):
                        child.close(timeout=0)
                    self.assertEqual(calls, [12, 11])

    def test_cleanup_needs_process_signaling_not_only_empty_job(self):
        module = self.module()
        class Kernel:
            def QueryInformationJobObject(self, *args): return True
            def WaitForSingleObject(self, *args): return 258
            def CloseHandle(self, *args): return True
        child = module.WindowsJobProcess.__new__(module.WindowsJobProcess)
        child.k = Kernel()
        child.job, child.process, child.returncode = 11, 12, None
        child._empty_confirmed = False
        with self.assertRaises(ValueError):
            child.close(timeout=0)
        self.assertFalse(child.tree_empty())


if __name__ == '__main__':
    unittest.main(verbosity=2)
