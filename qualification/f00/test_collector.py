"""Offline regressions: no collector main/CIM; fixed inert Python transport children only."""
import datetime as dt
import importlib.util
import io
import json
import os
import sys
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

spec = importlib.util.spec_from_file_location('f00_collector', Path(__file__).with_name('collector.py'))
c = importlib.util.module_from_spec(spec)
spec.loader.exec_module(c)


def observations():
    d = {k: {'status': 'NO_ROWS_RETURNED', 'rows': []} for k in c.EXPECTED}
    d.update({k: {'status': 'UNKNOWN', 'value': None} for k in c.REGISTRY})
    d['sleep'] = {'status': 'UNKNOWN_OR_DENIED', 'exit_code': None, 'output': None}
    return d


class CollectorRegression(unittest.TestCase):
    def setUp(self):
        # Actual subprocess launch is forbidden even if future code calls it by mistake.
        self.process_guard = patch.object(c.subprocess, 'run', side_effect=AssertionError('external process forbidden'))
        self.process_guard.start()
        self.addCleanup(self.process_guard.stop)
        self.launch_guard = patch.object(c, 'launch_query', side_effect=AssertionError('external process forbidden'))
        self.launch_guard.start()
        self.addCleanup(self.launch_guard.stop)

    def test_duplicate_control_keys_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp) / 'control.json'
            p.write_bytes(b'{"schema":1,"schema":2}')
            with patch.object(c, 'fixed_nonreparse', return_value=p):
                with self.assertRaises(ValueError):
                    c.load_local('control.json')

    def test_nonfinite_control_numbers_rejected(self):
        for raw in (b'{"n":NaN}', b'{"n":Infinity}', b'{"n":1e400}'):
            with self.subTest(raw=raw), tempfile.TemporaryDirectory() as tmp:
                p = Path(tmp) / 'control.json'
                p.write_bytes(raw)
                with patch.object(c, 'fixed_nonreparse', return_value=p):
                    with self.assertRaises(ValueError):
                        c.load_local('control.json')

    def test_controls_require_utf8_and_valid_unicode(self):
        for raw in ('{"schema":1}'.encode('utf-16'), b'{"text":"\\ud800"}', b'{"\\udfff":1}'):
            with self.subTest(raw=raw), self.assertRaises(ValueError):
                c.strict_json(raw)

    def test_wrong_numeric_type_rejected(self):
        for value in (True, '16384', [], -1, 1.5):
            d = observations()
            d['gpu'] = {'status': 'OBSERVED', 'rows': [{'Name': None, 'DriverVersion': None, 'AdapterRAM': value}]}
            with self.subTest(value=value), self.assertRaises(ValueError):
                c.check_observations(d)

    def test_unbounded_device_text_is_redacted(self):
        d = observations()
        d['gpu'] = {'status': 'OBSERVED', 'rows': [{'Name': 'Alice-PC serial ABC123', 'DriverVersion': '31.0.1.2', 'AdapterRAM': 1024}]}
        result = c.check_observations(d)
        self.assertIsNone(result['gpu']['rows'][0]['Name'])
        self.assertEqual(result['gpu']['rows'][0]['DriverVersion'], '31.0.1.2')
        self.assertEqual(result['gpu']['status'], 'PARTIAL')

    def test_all_null_row_is_not_observed_capability(self):
        d = observations()
        d['gpu'] = {'status': 'OBSERVED', 'rows': [{'Name': None, 'DriverVersion': None, 'AdapterRAM': None}]}
        self.assertEqual(c.check_observations(d)['gpu']['status'], 'UNKNOWN')

    def test_registry_values_have_field_specific_types(self):
        for key, val in [('secure_boot', True), ('secure_boot', 7), ('edition_id', ['Professional']), ('update_build_revision', -1)]:
            d = observations()
            d[key] = {'status': 'OBSERVED', 'value': val}
            with self.subTest(key=key, val=val), self.assertRaises(ValueError):
                c.check_observations(d)

    def test_sleep_raw_text_never_published(self):
        d = observations()
        d['sleep'] = {'status': 'OBSERVED', 'exit_code': 0, 'output': 'Private user Alice\nStandby (S3)\n'}
        sleep = c.check_observations(d)['sleep']
        self.assertEqual(sleep, {'status': 'UNKNOWN', 'states': None})

    def test_normalized_sleep_distinguishes_available_and_unavailable(self):
        d = observations()
        d['sleep'] = {'status': 'OBSERVED', 'exit_code': 0, 'output': 'The following sleep states are available on this system:\n    Standby (S3)\n    Hibernate\n\nThe following sleep states are not available on this system:\n    Standby (S1)\n        The system firmware does not support this standby state.\n'}
        self.assertEqual(c.check_observations(d)['sleep'], {'status': 'OBSERVED', 'states': ['S3', 'HIBERNATE']})

    def test_truncated_sleep_section_remains_unknown(self):
        d = observations()
        d['sleep'] = {'status':'OBSERVED', 'exit_code':0,
                      'output':'The following sleep states are available on this system:\n    Standby (S3)\n'}
        self.assertEqual(c.check_observations(d)['sleep'], {'status':'UNKNOWN', 'states':None})

    def test_system_executables_ignore_environment(self):
        resolver = getattr(c, 'trusted_system_paths', None)
        self.assertTrue(callable(resolver), 'trusted OS path resolution missing')
        with patch.dict(os.environ, {'SystemRoot': 'Z:\\attacker', 'WINDIR': 'Z:\\attacker'}), patch.object(c, 'os_system_directory', return_value=Path('C:/Windows/System32')), patch.object(c, 'fixed_nonreparse', side_effect=lambda p: Path(p)), patch.object(Path, 'is_file', return_value=True):
            ps, power = resolver()
        self.assertEqual(ps, Path('C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'))
        self.assertEqual(power, Path('C:/Windows/System32/powercfg.exe'))

    def test_ambiguous_media_does_not_borrow_ssd_from_other_disk(self):
        associate = getattr(c, 'volume_media', None)
        self.assertTrue(callable(associate), 'relevant-volume association missing')
        d = observations()
        d['fixed_volumes'] = {'status': 'OBSERVED', 'rows': [{'DeviceID': 'C:', 'Size': 1000, 'FreeSpace': 500, 'FileSystem': 'NTFS'}]}
        d['partitions'] = {'status': 'OBSERVED', 'rows': [{'DriveLetter': 'C', 'DiskNumber': 0}]}
        d['disks'] = {'status': 'OBSERVED', 'rows': [{'Number': 0, 'Size': 1000, 'BusType': 17, 'IsBoot': True, 'IsSystem': True}]}
        d['physical_media'] = {'status': 'OBSERVED', 'rows': [{'MediaType': 4, 'BusType': 17, 'Size': 1000, 'SpindleSpeed': 0}]}
        self.assertEqual(associate(d), [{'volume': 'C:', 'disk_number': 0, 'media_type': 'UNKNOWN', 'free_ssd_bytes': None, 'association': 'UNSUPPORTED_PHYSICAL_MEDIA_RELATION'}])
        d['partitions']['rows'].append({'DriveLetter': 'C', 'DiskNumber': 1})
        self.assertIsNone(associate(d)[0]['disk_number'])

    def test_naive_and_noncanonical_control_dates_rejected(self):
        for value in ('2026-12-10', '2026-12-10T12:00:00', '2026-12-10T12:00:00+03:00'):
            with self.subTest(value=value), self.assertRaises(ValueError):
                c.utc(value)

    def test_preflight_rejects_extra_keys_and_boolean_schema(self):
        method = json.loads(Path(__file__).with_name('F00_METHOD.json').read_text(encoding='utf-8'))
        method['valid_from_utc'] = '2026-12-09T00:00:00Z'
        method['expires_utc'] = '2026-12-16T00:00:00Z'
        record = {'schema': 1, 'status': 'REVIEWED_AND_OWNER_APPROVED_FOR_LOCAL_F00_ONLY',
                  'host_designation': c.HOST, 'accepted_c9_sha256': c.C9,
                  'method_sha256': 'a' * 64, 'collector_sha256': method['collector_sha256'],
                  'nonce': method['nonce'], 'local_output_filename': method['local_output_filename'],
                  'external_transmission_authorized': False, 'phase13_authorized': False,
                  'review_record_sha256': 'b' * 64, 'owner_exact_method_approval_record_sha256': 'c' * 64,
                  'protected_recording_reference_sha256': 'd' * 64,
                  'independent_method_review': 'PASS', 'owner_exact_method_approval': True,
                  'issued_utc': '2026-12-10T00:00:00Z', 'expires_utc': '2026-12-15T00:00:00Z'}
        now = dt.datetime(2026, 12, 10, 12, tzinfo=dt.timezone.utc)
        # A valid synthetic record passes syntax only; it cannot admit a run.
        self.assertIsNone(c.validate_preflight(method, 'a' * 64, record, now, method['collector_sha256']))
        for mutation in ({'schema': True}, {'unexpected': 'allowed?'}, {'phase13_authorized': 0}):
            bad = record | mutation
            with self.subTest(mutation=mutation), self.assertRaises(ValueError):
                c.validate_preflight(method, 'a' * 64, bad, now, method['collector_sha256'])
        for mutation in ({'schema': True}, {'nonce': '../escape'}, {'unexpected': True}, {'collection_authorized': 0}):
            with self.subTest(method_mutation=mutation), self.assertRaises(ValueError):
                c.validate_preflight(method | mutation, 'a' * 64, record, now, method['collector_sha256'])
        for mutation in ({'effective_graph_sha256': 'e' * 64},
                         {'accepted_baseline_archive_sha256': 'f' * 64}):
            with self.subTest(contract_mutation=mutation), self.assertRaisesRegex(ValueError, 'Accepted baseline binding'):
                c.validate_preflight(method | mutation, 'a' * 64, record, now, method['collector_sha256'])
        for mutation in ({'support_sha256': {}}, {'support_sha256': {'media':'0' * 64, 'windows_job':'f' * 64}},
                         {'transient_cim_fields': {}}, {'support_sha256': {'media': True, 'windows_job':'f' * 64}}):
            with self.subTest(component_mutation=mutation), self.assertRaises(ValueError):
                c.validate_preflight(method | mutation, 'a' * 64, record, now, method['collector_sha256'])

    def test_collection_admission_remains_blocked_even_with_local_record(self):
        guard = getattr(c, 'require_protected_admission', None)
        self.assertTrue(callable(guard), 'local control records must not authorize collection')
        with self.assertRaises(ValueError):
            guard()

    def test_control_read_is_bounded_after_metadata_check(self):
        fake = Mock()
        fake.is_symlink.return_value = False
        fake.is_file.return_value = True
        fake.stat.return_value.st_size = 2
        stream = io.BytesIO(b' ' * 100)
        fake.open.return_value.__enter__ = Mock(return_value=stream)
        fake.open.return_value.__exit__ = Mock(return_value=False)
        with patch.object(c, 'fixed_nonreparse', return_value=fake):
            with self.assertRaises(ValueError):
                c.load_local('control.json', limit=16)
        self.assertEqual(stream.tell(), 17)
        fake.read_bytes.assert_not_called()

    def test_support_exact_digest_and_bounded_source(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / 'media.py'
            source.write_bytes(b'VALUE = 7\n')
            with patch.object(c, 'HERE', Path(tmp)):
                self.assertEqual(c.load_support('media', c.sha(source.read_bytes())).VALUE, 7)
                with self.assertRaises(ValueError):
                    c.load_support('media', 'a' * 64)
                source.write_bytes(b' ' * 131073)
                with self.assertRaises(ValueError):
                    c.load_support('media')

    def test_support_checks_local_path_before_read(self):
        with patch.object(c, 'fixed_nonreparse', side_effect=ValueError('Reparse path refused')) as check, patch.object(Path, 'open') as opened:
            opened.return_value.__enter__.return_value.read.return_value = b''
            with self.assertRaisesRegex(ValueError, 'Reparse'):
                c.load_support('media', 'a' * 64)
            check.assert_called_once_with(c.HERE / 'media.py')
            opened.assert_not_called()

    def test_transient_media_identity_without_reviewed_recheck_stays_unknown_and_never_exports(self):
        d = observations()
        d['fixed_volumes'] = {'status':'OBSERVED', 'rows':[{'DeviceID':'C:', 'Size':1000, 'FreeSpace':417, 'FileSystem':'NTFS'}]}
        d['partitions'] = {'status':'OBSERVED', 'rows':[{'DriveLetter':'C', 'DiskNumber':0}]}
        identity = {'UniqueIdFormat':3, 'UniqueId':'0123456789ABCDEF'}
        d['disks'] = {'status':'OBSERVED', 'rows':[dict(Number=0, BusType=17, Size=1000, IsBoot=True, IsSystem=True, **identity)]}
        d['physical_media'] = {'status':'OBSERVED', 'rows':[dict(MediaType=4, BusType=17, Size=1000, SpindleSpeed=0, **identity)]}
        result = c.volume_media(d)
        self.assertEqual(result[0]['media_type'], 'UNKNOWN')
        self.assertIsNone(result[0]['free_ssd_bytes'])
        public = c.check_observations(d)
        # The independently observed fixed-volume free-space value is retained.
        self.assertEqual(public['fixed_volumes']['rows'][0]['FreeSpace'], 417)
        serialized = json.dumps({'observations':public, 'volume_media':result})
        self.assertNotIn('UniqueId', serialized)
        self.assertNotIn(identity['UniqueId'], serialized)
        d['disks']['rows'][0]['UniqueId'] = 'private-vendor-label'
        self.assertEqual(c.volume_media(d)[0]['media_type'], 'UNKNOWN')
        self.assertNotIn('private-vendor-label', json.dumps(c.check_observations(d)))

    def test_transient_media_fields_reject_wrong_shapes(self):
        for extra in ({'UniqueId': '0123456789ABCDEF'}, {'UniqueId':'x', 'UniqueIdFormat':True},
                      {'UniqueId':['x'], 'UniqueIdFormat':3}):
            d = observations()
            d['disks'] = {'status':'OBSERVED', 'rows':[dict(Number=0, BusType=17, Size=1000, IsBoot=True, IsSystem=True, **extra)]}
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                c.check_observations(d)

    def test_atomic_publication_failure_leaves_no_final_file(self):
        publish = getattr(c, 'publish_report', None)
        self.assertTrue(callable(publish), 'atomic publication missing')
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'final.json'
            with patch.object(c.os, 'fsync', side_effect=OSError('synthetic interruption')):
                with self.assertRaises(OSError):
                    publish(target, b'{"complete":true}\n')
            self.assertFalse(target.exists())
            self.assertEqual(list(Path(tmp).iterdir()), [])

    def test_atomic_publication_never_overwrites(self):
        publish = getattr(c, 'publish_report', None)
        self.assertTrue(callable(publish), 'atomic publication missing')
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'final.json'
            publish(target, b'first')
            self.assertEqual(target.read_bytes(), b'first')
            with self.assertRaises(FileExistsError):
                publish(target, b'second')
            self.assertEqual(target.read_bytes(), b'first')

    def test_atomic_publication_failure_before_link_leaves_no_final_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'final.json'
            with patch.object(c.os, 'link', side_effect=OSError('unsupported filesystem')):
                with self.assertRaises(OSError):
                    c.publish_report(target, b'{"complete":true}')
            self.assertFalse(target.exists())
            self.assertEqual(list(Path(tmp).iterdir()), [])


class TransportRegression(unittest.TestCase):
    """Only fixed, inert Python children; never PowerShell or collector main."""

    def test_descendant_retaining_pipe_is_killed_on_deadline(self):
        with self.assertRaisesRegex(ValueError, 'deadline'):
            self.capture('import subprocess,sys; subprocess.Popen([sys.executable,"-I","-B","-c","import time; time.sleep(30)"])', timeout=0.2)

    def test_descendant_without_pipe_prevents_false_success(self):
        with self.assertRaisesRegex(ValueError, 'deadline'):
            self.capture('import subprocess,sys; subprocess.Popen([sys.executable,"-I","-B","-c","import time; time.sleep(30)"],stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)', timeout=0.2)

    def capture(self, code, timeout=5):
        capture = getattr(c, 'bounded_query', None)
        self.assertTrue(callable(capture), 'bounded subprocess transport missing')
        # Record handles so every real child is independently checked/reaped.
        launch = c.launch_query
        children = []
        def tracked(*args, **kwargs):
            child = launch(*args, **kwargs)
            children.append(child)
            return child
        try:
            with patch.object(c, 'launch_query', side_effect=tracked):
                return capture([sys.executable, '-I', '-B', '-c', code],
                               env={'SystemRoot': os.environ.get('SystemRoot', '')},
                               cwd=str(Path(__file__).parent), timeout=timeout)
        finally:
            for child in children:
                alive = child.poll() is None
                if alive:
                    child.kill()
                    child.wait(timeout=5)
                    child.close(timeout=2)
                self.assertFalse(alive, 'transport left its direct child alive')
                self.assertTrue(child.tree_empty(), 'transport left descendants or uncertain cleanup')

    def test_bounded_transport_success(self):
        self.assertEqual(self.capture("import os; os.write(1, b'{\"ok\":true}')"), b'{"ok":true}')

    def test_bounded_transport_exact_limit(self):
        self.assertEqual(len(self.capture('import os; os.write(1, b"x" * 262144)')), c.MAX_RESULT_BYTES)

    def test_bounded_transport_stdout_overflow(self):
        with self.assertRaisesRegex(ValueError, 'output limit'):
            self.capture('import os; os.write(1, b"x" * 262145)')

    def test_bounded_transport_stderr_overflow_is_redacted(self):
        with self.assertRaisesRegex(ValueError, '^Inventory output limit exceeded$'):
            self.capture('import os; os.write(2, b"SYNTHETIC_PRIVATE_DATA" * 1000)')

    def test_bounded_transport_deadline_reaps_child(self):
        started = c.time.monotonic()
        with self.assertRaisesRegex(ValueError, 'deadline'):
            self.capture('import time; time.sleep(30)', timeout=0.25)
        self.assertLess(c.time.monotonic() - started, 5, 'deadline or fixed cleanup budget not enforced')

    def test_bounded_transport_nonzero_exit_is_redacted(self):
        with self.assertRaisesRegex(ValueError, '^Inventory query failed$'):
            self.capture('import os; os.write(2, b"SYNTHETIC_PRIVATE_DATA"); raise SystemExit(7)')

    def test_bounded_transport_stderr_drained_concurrently(self):
        self.assertEqual(self.capture('import os; os.write(2, b"x" * 8192); os.write(1, b"ok")'), b'ok')

    def test_reader_failure_racing_with_child_exit_cannot_publish(self):
        # Freeze the interleaving: the first failure snapshot precedes reader
        # completion, but done/child-exit are observed afterwards.
        event_type = c.threading.Event
        class LateFailure(event_type):
            def __init__(self):
                super().__init__()
                self.first = True
            def is_set(self):
                if self.first:
                    self.first = False
                    return False
                return super().is_set()
        class InlineReader:
            def __init__(self, target, args, **kwargs):
                self.target, self.args = target, args
            def start(self): self.target(*self.args)
            def join(self, **kwargs): pass
            def is_alive(self): return False
        class BrokenPipe(io.BytesIO):
            def read(self, n): raise OSError('SYNTHETIC_PRIVATE_DATA')
        class Child:
            returncode = 0
            def poll(self): return 0
            def wait(self, **kwargs): return 0
            def tree_empty(self): return True
            def close(self, **kwargs): pass
        for overflow in (True, False):
            child = Child()
            child.stdout = io.BytesIO(b'ok')
            child.stderr = io.BytesIO(b'x' * 8193) if overflow else BrokenPipe()
            events = [LateFailure() if overflow else event_type(),
                      event_type() if overflow else LateFailure(),
                      event_type(), event_type(), event_type()]
            with self.subTest(overflow=overflow), patch.object(c, 'launch_query', return_value=child), patch.object(c.threading, 'Thread', InlineReader), patch.object(c.threading, 'Event', side_effect=events):
                with self.assertRaisesRegex(ValueError, 'output limit|pipe read'):
                    c.bounded_query(['synthetic'], env={}, cwd='.')

    def test_stuck_reader_cannot_report_success(self):
        child = Mock(stdout=io.BytesIO(), stderr=io.BytesIO())
        child.poll.return_value = None
        child.wait.return_value = 0
        reader = Mock()
        reader.is_alive.return_value = True
        with patch.object(c, 'launch_query', return_value=child), patch.object(c.threading, 'Thread', return_value=reader):
            with self.assertRaisesRegex(ValueError, '^Inventory cleanup uncertain; collection remains blocked$'):
                c.bounded_query(['synthetic'], env={}, cwd='.', timeout=0.001)
        child.kill.assert_called_once()
        self.assertEqual(reader.join.call_count, 2)
        self.assertTrue(all(0 <= call.kwargs['timeout'] <= 2 for call in reader.join.call_args_list))
        # A blocked-reader pipe must not be closed from the controller thread.
        self.assertFalse(child.stdout.closed)
        self.assertFalse(child.stderr.closed)
        child.stdout.close()
        child.stderr.close()

    def test_second_reader_start_failure_reaps_child_and_closes_unowned_pipe(self):
        child = Mock(stdout=io.BytesIO(), stderr=io.BytesIO())
        child.poll.return_value = None
        child.wait.return_value = 0
        class InlineReader:
            def __init__(self, target, args, **kwargs):
                self.target, self.args = target, args
            def start(self):
                if self.args[1] == 1:
                    raise RuntimeError('synthetic start failure')
                self.target(*self.args)
            def join(self, **kwargs): pass
            def is_alive(self): return False
        with patch.object(c, 'launch_query', return_value=child), patch.object(c.threading, 'Thread', InlineReader):
            with self.assertRaisesRegex(ValueError, '^Inventory reader startup failed$'):
                c.bounded_query(['synthetic'], env={}, cwd='.')
        child.kill.assert_called_once()
        child.wait.assert_called_once()
        self.assertTrue(child.stdout.closed)
        self.assertTrue(child.stderr.closed)


if __name__ == '__main__':
    unittest.main(verbosity=2)
