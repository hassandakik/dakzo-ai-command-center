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

    def test_sleep_rejects_contradictory_or_incomplete_unavailable_section(self):
        prefix = ('The following sleep states are available on this system:\n'
                  '    Standby (S3)\n\n'
                  'The following sleep states are not available on this system:\n')
        for tail in ('', '    Standby (S3)\n        synthetic reason\n',
                     '    Standby (S1)\n',
                     '    Standby (S1)\n        reason\n    Standby (S1)\n        reason\n',
                     '        orphan reason\n    Standby (S1)\n        reason\n',
                     '    Standby (S1)\n        reason\n    unknown state\n        reason\n',
                     '    Standby (S1)\n        reason\nThe following sleep states are available on this system:\n    Hibernate\n'):
            with self.subTest(tail=tail):
                self.assertEqual(c.normalized_sleep({'status':'OBSERVED', 'exit_code':0,
                                                    'output':prefix + tail}),
                                 {'status':'UNKNOWN', 'states':None})

    def test_sleep_generic_unavailable_s0_conflicts_with_available_variant(self):
        for variant in ('Network Connected', 'Network Disconnected'):
            with self.subTest(variant=variant):
                text = ('The following sleep states are available on this system:\n'
                        '    Standby (S0 Low Power Idle) ' + variant + '\n\n'
                        'The following sleep states are not available on this system:\n'
                        '    Standby (S0 Low Power Idle)\n        synthetic reason\n')
                self.assertEqual(c.normalized_sleep({'status':'OBSERVED', 'exit_code':0, 'output':text}),
                                 {'status':'UNKNOWN', 'states':None})

    def test_sleep_supported_layout_preserves_only_available_state_names(self):
        text = ('The following sleep states are available on this system:\r\n'
                '    Hibernate\r\n    Fast Startup\r\n\r\n'
                'The following sleep states are not available on this system:\r\n'
                '    Standby (S3)\r\n        synthetic-private-label\r\n'
                '    Standby (S0 Low Power Idle)\r\n        synthetic-private-label\r\n')
        result = c.normalized_sleep({'status':'OBSERVED', 'exit_code':0, 'output':text})
        self.assertEqual(result, {'status':'OBSERVED', 'states':['HIBERNATE','FAST_STARTUP']})
        self.assertNotIn('synthetic-private-label', json.dumps(result))

    def test_system_executables_ignore_environment(self):
        resolver = getattr(c, 'trusted_system_paths', None)
        self.assertTrue(callable(resolver), 'trusted OS path resolution missing')
        with patch.dict(os.environ, {'SystemRoot': 'Z:\\attacker', 'WINDIR': 'Z:\\attacker'}), patch.object(c, 'os_system_directory', return_value=Path('C:/Windows/System32')), patch.object(c, 'fixed_nonreparse', side_effect=lambda p: Path(p)), patch.object(Path, 'is_file', return_value=True):
            ps, power = resolver()
        self.assertEqual(ps, Path('C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe'))
        self.assertEqual(power, Path('C:/Windows/System32/powercfg.exe'))

    def test_output_root_ignores_inherited_localappdata(self):
        good = r'C:\Users\fixture\AppData\Local'
        with patch.dict(os.environ, {'LOCALAPPDATA': r'D:\unreviewed'}), \
                patch.object(c, 'os_local_appdata_paths', return_value=(good, good), create=True), \
                patch.object(c, 'fixed_nonreparse', side_effect=lambda p: p), \
                patch.object(Path, 'is_dir', return_value=True):
            self.assertEqual(c.trusted_local_appdata(), Path(good))

    def test_output_root_rejects_redirection_and_nonabsolute_paths_before_io(self):
        good = r'C:\Users\fixture\AppData\Local'
        for current, default in ((r'D:\redirected', good), ('relative', 'relative'),
                                 (r'C:relative', r'C:relative'), (r'\\server\share', r'\\server\share'),
                                 (r'C:\Users\fixture\..\Local', r'C:\Users\fixture\..\Local'),
                                 (r'C:\Users\fixture\Local:stream', r'C:\Users\fixture\Local:stream'),
                                 ('C:\\', 'C:\\'), ('', ''), (None, None)):
            with self.subTest(current=current), patch.dict(os.environ, {'LOCALAPPDATA': good}), \
                    patch.object(c, 'os_local_appdata_paths', return_value=(current, default), create=True), \
                    patch.object(c, 'fixed_nonreparse', side_effect=lambda p: p) as guard:
                with self.assertRaises(ValueError):
                    c.trusted_local_appdata()
                guard.assert_not_called()

    def test_output_root_denies_unavailable_api_or_missing_directory(self):
        good = r'C:\Users\fixture\AppData\Local'
        with patch.dict(os.environ, {'LOCALAPPDATA': good}), \
                patch.object(c, 'os_local_appdata_paths', side_effect=OSError('synthetic'), create=True):
            with self.assertRaises(ValueError):
                c.trusted_local_appdata()
        with patch.dict(os.environ, {'LOCALAPPDATA': good}), \
                patch.object(c, 'os_local_appdata_paths', return_value=(good, good), create=True), \
                patch.object(c, 'fixed_nonreparse', side_effect=lambda p: p), \
                patch.object(Path, 'is_dir', return_value=False):
            with self.assertRaises(ValueError):
                c.trusted_local_appdata()

    def test_known_folder_api_uses_current_user_no_create_and_releases_memory(self):
        import ctypes
        import uuid
        for failure in (None, 'first', 'second', 'com'):
            with self.subTest(failure=failure):
                ole = Mock()
                shell = Mock()
                ole.CoInitializeEx.return_value = -1 if failure == 'com' else 1
                buffers = [ctypes.create_unicode_buffer(r'C:\Users\fixture\AppData\Local') for _ in range(2)]
                calls = []
                def get(guid, flags, token, out):
                    self.assertEqual(ctypes.string_at(guid, 16), uuid.UUID('f1b32785-6fba-4fcf-9d55-7b8e7f157091').bytes_le)
                    self.assertIsNone(token)
                    index = len(calls)
                    calls.append(flags)
                    ctypes.cast(out, ctypes.POINTER(ctypes.c_void_p))[0] = ctypes.addressof(buffers[index])
                    return -1 if failure == ('first' if index == 0 else 'second') else 0
                shell.SHGetKnownFolderPath.side_effect = get
                with patch.object(c.ctypes, 'WinDLL', side_effect=lambda name, **kw: {'ole32':ole, 'shell32':shell}[name], create=True):
                    if failure is None:
                        self.assertEqual(c.os_local_appdata_paths(), (buffers[0].value, buffers[1].value))
                    else:
                        with self.assertRaises(ValueError):
                            c.os_local_appdata_paths()
                ole.CoInitializeEx.assert_called_once_with(None, 2)
                self.assertEqual(calls, [] if failure == 'com' else [0x4000] if failure == 'first' else [0x4000, 0x4400])
                self.assertEqual([call.args[0].value for call in ole.CoTaskMemFree.call_args_list],
                                 [ctypes.addressof(buf) for buf in buffers[:len(calls)]])
                self.assertEqual(ole.CoUninitialize.call_count, 0 if failure == 'com' else 1)

    def test_ambiguous_media_does_not_borrow_ssd_from_other_disk(self):
        associate = getattr(c, 'volume_media', None)
        self.assertTrue(callable(associate), 'relevant-volume association missing')
        d = observations()
        d['fixed_volumes'] = {'status': 'OBSERVED', 'rows': [{'DeviceID': 'C:', 'Size': 1000, 'FreeSpace': 500, 'FileSystem': 'NTFS'}]}
        d['partitions'] = {'status': 'OBSERVED', 'rows': [{'DriveLetter': 'C', 'DiskNumber': 0}]}
        d['disks'] = {'status': 'OBSERVED', 'rows': [{'Number': 0, 'Size': 1000, 'BusType': 17, 'IsBoot': True, 'IsSystem': True}]}
        d['physical_media'] = {'status': 'OBSERVED', 'rows': [{'MediaType': 4, 'BusType': 17, 'Size': 1000, 'SpindleSpeed': 0, 'IsPartial': False}]}
        with patch.object(c, 'fixed_nonreparse', return_value=c.HERE / 'media.py'):
            self.assertEqual(associate(d), [{'volume': 'C:', 'disk_number': 0, 'media_type': 'UNKNOWN', 'free_ssd_bytes': None, 'association': 'UNSUPPORTED_PHYSICAL_MEDIA_RELATION'}])
        d['partitions']['rows'].append({'DriveLetter': 'C', 'DiskNumber': 1})
        with patch.object(c, 'fixed_nonreparse', return_value=c.HERE / 'media.py'):
            self.assertIsNone(associate(d)[0]['disk_number'])

    def test_naive_and_noncanonical_control_dates_rejected(self):
        for value in ('2026-12-10', '2026-12-10T12:00:00', '2026-12-10T12:00:00+03:00'):
            with self.subTest(value=value), self.assertRaises(ValueError):
                c.utc(value)

    def test_preflight_rejects_extra_keys_and_boolean_schema(self):
        historical = json.loads(Path(__file__).with_name('F00_METHOD.json').read_text(encoding='utf-8'))
        # This is an in-memory syntactic candidate, never a refreshed grant.
        method = json.loads(json.dumps(historical))
        method['allowed_cim_output_fields']['physical_media'] = sorted(method['allowed_cim_output_fields']['physical_media'] + ['IsPartial'])
        method['repeated_cim_groups'] = ['disks','fixed_volumes','partitions','physical_media']
        method['collector_sha256'] = c.sha(Path(c.__file__).read_bytes())
        method['support_sha256']['media'] = c.sha((c.HERE / 'media.py').read_bytes())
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
        # The expired, narrower historical proposal is not the new candidate.
        with self.assertRaises(ValueError):
            c.validate_preflight(historical, 'a' * 64, record, now, historical['collector_sha256'])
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
                         {'transient_cim_fields': {}}, {'support_sha256': {'media': True, 'windows_job':'f' * 64}},
                         {'repeated_cim_groups': []}, {'repeated_cim_groups': ['disks']},
                         {'repeated_cim_groups': method['repeated_cim_groups'] + ['cpu']}):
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
            with patch.object(c, 'HERE', Path(tmp)), patch.object(c, 'fixed_nonreparse', return_value=source):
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
        d['physical_media'] = {'status':'OBSERVED', 'rows':[dict(MediaType=4, BusType=17, Size=1000, SpindleSpeed=0, IsPartial=False, **identity)]}
        with patch.object(c, 'fixed_nonreparse', return_value=c.HERE / 'media.py'):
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
        with patch.object(c, 'fixed_nonreparse', return_value=c.HERE / 'media.py'):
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

    def test_short_staging_write_never_publishes(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'final.json'
            raw = b'{"complete":true}\n'
            real_fdopen = os.fdopen

            def short_writer(fd, mode):
                stream = real_fdopen(fd, mode)
                wrapper = Mock(wraps=stream)
                wrapper.write.side_effect = lambda data: stream.write(data[:-1])
                from contextlib import contextmanager
                @contextmanager
                def managed():
                    with stream:
                        yield wrapper
                return managed()

            with patch.object(c.os, 'fdopen', side_effect=short_writer), \
                    patch.object(c.os, 'link', wraps=os.link) as link:
                with self.assertRaisesRegex(ValueError, 'Incomplete inventory staging write'):
                    c.publish_report(target, raw)
                link.assert_not_called()
            self.assertFalse(target.exists())
            self.assertEqual(list(Path(tmp).iterdir()), [])

    def test_staging_size_mismatch_never_publishes(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'final.json'
            raw = b'{"complete":true}\n'
            real_fsync = os.fsync

            def truncated_after_flush(fd):
                os.ftruncate(fd, len(raw) - 1)
                real_fsync(fd)

            with patch.object(c.os, 'fsync', side_effect=truncated_after_flush), \
                    patch.object(c.os, 'link', wraps=os.link) as link:
                with self.assertRaisesRegex(ValueError, 'Incomplete inventory staging write'):
                    c.publish_report(target, raw)
                link.assert_not_called()
            self.assertFalse(target.exists())
            self.assertEqual(list(Path(tmp).iterdir()), [])

    def test_same_size_staging_corruption_never_publishes(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'final.json'
            raw = b'{"complete":true}\n'
            real_fsync = os.fsync

            def corrupted_after_flush(fd):
                os.lseek(fd, 0, os.SEEK_SET)
                os.write(fd, b'X')
                real_fsync(fd)

            with patch.object(c.os, 'fsync', side_effect=corrupted_after_flush), \
                    patch.object(c.os, 'link', wraps=os.link) as link:
                with self.assertRaisesRegex(ValueError, 'Inventory staging readback mismatch'):
                    c.publish_report(target, raw)
                link.assert_not_called()
            self.assertFalse(target.exists())
            self.assertEqual(list(Path(tmp).iterdir()), [])

    def test_staging_readback_failure_never_publishes(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'final.json'
            real_fdopen = os.fdopen

            def unreadable(fd, mode):
                stream = real_fdopen(fd, mode)
                wrapper = Mock(wraps=stream)
                wrapper.read.side_effect = OSError('synthetic read error')
                from contextlib import contextmanager
                @contextmanager
                def managed():
                    with stream:
                        yield wrapper
                return managed()

            with patch.object(c.os, 'fdopen', side_effect=unreadable), \
                    patch.object(c.os, 'link', wraps=os.link) as link:
                with self.assertRaises(OSError):
                    c.publish_report(target, b'complete')
                link.assert_not_called()
            self.assertFalse(target.exists())
            self.assertEqual(list(Path(tmp).iterdir()), [])

    def test_local_window_rechecks_both_clocks(self):
        start = dt.datetime(2026, 12, 10, 12, tzinfo=dt.timezone.utc)
        method = {'expires_utc': '2026-12-10T12:02:00Z'}
        record = {'expires_utc': '2026-12-10T12:01:00Z'}
        for wall_offset, elapsed in ((60, 1), (1, 60), (-1, 1), (1, -1), (1, float('nan'))):
            with self.subTest(wall_offset=wall_offset, elapsed=elapsed):
                check = c.local_window_check(method, record, start, 100,
                    wall_clock=lambda: start + dt.timedelta(seconds=wall_offset),
                    monotonic=lambda: 100 + elapsed)
                with self.assertRaisesRegex(ValueError, 'Local inventory time window'):
                    check()
        check = c.local_window_check(method, record, start, 100,
            wall_clock=lambda: start + dt.timedelta(seconds=59), monotonic=lambda: 159)
        self.assertEqual(check(), start + dt.timedelta(seconds=59))

    def test_local_window_rejects_rollback_between_checks(self):
        start = dt.datetime(2026, 12, 10, 12, tzinfo=dt.timezone.utc)
        method = record = {'expires_utc': '2026-12-10T12:01:00Z'}
        wall = iter(start + dt.timedelta(seconds=i) for i in (20, 19))
        ticks = iter((120, 121))
        check = c.local_window_check(method, record, start, 100,
                                     wall_clock=lambda: next(wall), monotonic=lambda: next(ticks))
        self.assertEqual(check(), start + dt.timedelta(seconds=20))
        with self.assertRaisesRegex(ValueError, 'Local inventory time window'):
            check()

    def test_publication_rechecks_after_flush_and_refuses_late_link(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'final.json'
            events = []
            def reject():
                events.append('check')
                raise ValueError('Local inventory time window expired')
            with patch.object(c.os, 'fsync', side_effect=lambda fd: events.append('flush')), \
                    patch.object(c.os, 'link') as link:
                with self.assertRaisesRegex(ValueError, 'Local inventory time window'):
                    c.publish_report(target, b'complete', before_link=reject)
                link.assert_not_called()
            self.assertEqual(events, ['flush', 'check'])
            self.assertEqual(list(Path(tmp).iterdir()), [])

    def test_cleanup_failure_after_link_preserves_completed_file_and_requires_reconciliation(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'final.json'
            raw = b'{"complete":true}\n'
            with patch.object(c.os, 'unlink', side_effect=OSError('private staging path')) as unlink:
                with self.assertRaisesRegex(ValueError, 'Publication cleanup uncertain.*do not rerun') as failure:
                    c.publish_report(target, raw)
                self.assertNotIn('private staging path', str(failure.exception))
                unlink.assert_called_once()
            self.assertEqual(target.read_bytes(), raw)
            pending = list(Path(tmp).glob('.pending-*.quarantine'))
            self.assertEqual(len(pending), 1)
            self.assertTrue(os.path.samefile(target, pending[0]))

    def test_cleanup_failure_before_link_preserves_quarantine_and_requires_reconciliation(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'final.json'
            with patch.object(c.os, 'unlink', side_effect=OSError('private staging path')) as unlink, \
                    patch.object(c.os, 'link') as link:
                with self.assertRaisesRegex(ValueError, 'Publication cleanup uncertain.*do not rerun') as failure:
                    c.publish_report(target, b'complete', before_link=Mock(side_effect=ValueError('expired')))
                self.assertNotIn('private staging path', str(failure.exception))
                unlink.assert_called_once()
                link.assert_not_called()
            self.assertFalse(target.exists())
            self.assertEqual(len(list(Path(tmp).glob('.pending-*.quarantine'))), 1)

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
        if sys.platform != 'win32':
            self.skipTest('requires native Windows job transport')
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

    def test_unexpected_cleanup_errors_are_redacted_and_remaining_cleanup_attempted(self):
        for fault in ('poll', 'wait', 'close', 'join', 'is_alive'):
            calls = []
            class Reader:
                def __init__(self, target, args, **kwargs):
                    self.target, self.args = target, args
                    self.index = args[1]
                def start(self): self.target(*self.args)
                def join(self, **kwargs):
                    calls.append(('join', self.index))
                    if self.index == 0 and fault == 'join':
                        raise RuntimeError('SYNTHETIC_PRIVATE_DATA')
                def is_alive(self):
                    calls.append(('is_alive', self.index))
                    if self.index == 0 and fault == 'is_alive':
                        raise RuntimeError('SYNTHETIC_PRIVATE_DATA')
                    return False
            class Child:
                returncode = 0
                stdout = io.BytesIO(b'ok')
                stderr = io.BytesIO(b'')
                def poll(self):
                    calls.append('poll')
                    if calls.count('poll') > 1 and fault == 'poll':
                        raise RuntimeError('SYNTHETIC_PRIVATE_DATA')
                    return 0
                def tree_empty(self): return True
                def kill(self): calls.append('kill')
                def wait(self, **kwargs):
                    calls.append('wait')
                    if fault == 'wait': raise RuntimeError('SYNTHETIC_PRIVATE_DATA')
                    return 0
                def close(self, **kwargs):
                    calls.append('close')
                    if fault == 'close': raise RuntimeError('SYNTHETIC_PRIVATE_DATA')
            with self.subTest(fault=fault), patch.object(c.threading, 'Thread', Reader):
                with self.assertRaisesRegex(ValueError, '^Inventory cleanup uncertain; collection remains blocked$'):
                    c.bounded_query(['synthetic'], env={}, cwd='.', launcher=lambda *a, **k: Child())
                self.assertEqual(calls.count('close'), 1)
                self.assertIn(('join', 0), calls)
                self.assertIn(('join', 1), calls)
                self.assertIn(('is_alive', 1), calls)

    def test_unexpected_completion_readback_errors_are_redacted(self):
        # An initial native readback can fail transiently, while cleanup later
        # succeeds. Cleanup success must not expose the original diagnostics.
        class InlineReader:
            def __init__(self, target, args, **kwargs):
                self.target, self.args = target, args
            def start(self): self.target(*self.args)
            def join(self, **kwargs): pass
            def is_alive(self): return False
        for stage in ('poll', 'tree_empty'):
            with self.subTest(stage=stage):
                child = Mock(stdout=io.BytesIO(b'ok'), stderr=io.BytesIO(b''))
                child.poll.return_value = child.returncode = 0
                child.tree_empty.return_value = True
                operation = getattr(child, stage)
                operation.side_effect = [RuntimeError('SYNTHETIC_PRIVATE_DATA'),
                                         operation.return_value]
                with patch.object(c.threading, 'Thread', InlineReader):
                    with self.assertRaisesRegex(ValueError, '^Inventory completion readback failed$'):
                        c.bounded_query(['synthetic'], env={}, cwd='.', launcher=lambda *a, **kw: child)
                child.wait.assert_called_once()
                child.close.assert_called_once()
                self.assertTrue(child.stdout.closed and child.stderr.closed)

    def test_unexpected_reader_errors_cannot_return_partial_capture(self):
        class BrokenPipe(io.BytesIO):
            def read(self, n):
                chunk = super().read(n)
                if chunk:
                    return chunk
                raise RuntimeError('SYNTHETIC_PRIVATE_DATA')
        for stream in ('stdout', 'stderr'):
            with self.subTest(stream=stream):
                child = Mock(stdout=io.BytesIO(b'ok'), stderr=io.BytesIO(b'warning'))
                setattr(child, stream, BrokenPipe(b'partial'))
                child.poll.return_value = child.returncode = 0
                child.tree_empty.return_value = True
                with patch.object(c.threading, 'excepthook') as hook:
                    with self.assertRaisesRegex(ValueError, '^Inventory pipe read failed$'):
                        c.bounded_query(['synthetic'], env={}, cwd='.', launcher=lambda *a, **kw: child)
                    hook.assert_not_called()
                child.close.assert_called_once()

    def test_non_bytes_reader_result_is_not_eof(self):
        for invalid in (None, '', 'private-text', bytearray()):
            with self.subTest(invalid=invalid):
                child = Mock(stdout=io.BytesIO(b'ok'), stderr=Mock())
                child.stderr.read.return_value = invalid
                child.poll.return_value = child.returncode = 0
                child.tree_empty.return_value = True
                with self.assertRaisesRegex(ValueError, '^Inventory pipe read failed$'):
                    c.bounded_query(['synthetic'], env={}, cwd='.', launcher=lambda *a, **kw: child)
                child.stderr.close.assert_called_once()

    def test_unexpected_pipe_close_error_is_reported_without_diagnostics(self):
        for stream in ('stdout', 'stderr'):
            with self.subTest(stream=stream):
                pipe = Mock()
                pipe.read.side_effect = [b'partial', b'']
                pipe.close.side_effect = RuntimeError('SYNTHETIC_PRIVATE_DATA')
                child = Mock(stdout=io.BytesIO(b'ok'), stderr=io.BytesIO())
                setattr(child, stream, pipe)
                child.poll.return_value = child.returncode = 0
                child.tree_empty.return_value = True
                with patch.object(c.threading, 'excepthook') as hook:
                    with self.assertRaisesRegex(ValueError, '^Inventory pipe read failed$'):
                        c.bounded_query(['synthetic'], env={}, cwd='.', timeout=0.2, launcher=lambda *a, **kw: child)
                    hook.assert_not_called()
                child.close.assert_called_once()

    def test_synthetic_binary_capture_completes_at_eof(self):
        child = Mock(stdout=io.BytesIO(b'ok'), stderr=io.BytesIO(b'warning'))
        child.poll.return_value = child.returncode = 0
        child.tree_empty.return_value = True
        self.assertEqual(c.bounded_query(['synthetic'], env={}, cwd='.', launcher=lambda *a, **kw: child), b'ok')
        self.assertTrue(child.stdout.closed and child.stderr.closed)
        child.close.assert_called_once()

    def test_late_process_readback_cannot_return_capture(self):
        # Model time passing during the native process/empty-job readback,
        # including scheduling delays. No real process or OS query is involved.
        class InlineReader:
            def __init__(self, target, args, **kwargs):
                self.target, self.args = target, args
            def start(self): self.target(*self.args)
            def join(self, **kwargs): pass
            def is_alive(self): return False
        for late_stage in ('poll', 'tree_empty'):
            with self.subTest(stage=late_stage):
                clock = [10.0]
                child = Mock(stdout=io.BytesIO(b'ok'), stderr=io.BytesIO())
                child.returncode = 0
                def readback(stage, result):
                    if stage == late_stage:
                        clock[0] = 11.0  # Exact deadline, not before it.
                    return result
                child.poll.side_effect = lambda: readback('poll', 0)
                child.tree_empty.side_effect = lambda: readback('tree_empty', True)
                with patch.object(c.time, 'monotonic', side_effect=lambda: clock[0]), patch.object(c.threading, 'Thread', InlineReader):
                    with self.assertRaisesRegex(ValueError, '^Inventory deadline exceeded$'):
                        c.bounded_query(['synthetic'], env={}, cwd='.', timeout=1, launcher=lambda *a, **kw: child)
                child.close.assert_called_once()

    def test_cleanup_budget_checked_after_native_close_and_reader_join(self):
        class InlineReader:
            def __init__(self, target, args, **kwargs):
                self.target, self.args = target, args
            def start(self): self.target(*self.args)
            def join(self, **kwargs):
                if late_stage == 'join':
                    clock[0] = 12.25
            def is_alive(self): return False
        for late_stage in ('close', 'join', 'within_budget'):
            with self.subTest(stage=late_stage):
                clock = [10.0]
                child = Mock(stdout=io.BytesIO(b'ok'), stderr=io.BytesIO())
                child.poll.return_value = child.returncode = 0
                child.tree_empty.return_value = True
                def close(**kwargs):
                    if late_stage == 'close': clock[0] = 12.25
                    if late_stage == 'within_budget': clock[0] = 11.25
                child.close.side_effect = close
                with patch.object(c.time, 'monotonic', side_effect=lambda: clock[0]), patch.object(c.threading, 'Thread', InlineReader):
                    if late_stage == 'within_budget':
                        self.assertEqual(c.bounded_query(['synthetic'], env={}, cwd='.', timeout=1, launcher=lambda *a, **kw: child), b'ok')
                    else:
                        with self.assertRaisesRegex(ValueError, '^Inventory cleanup uncertain; collection remains blocked$'):
                            c.bounded_query(['synthetic'], env={}, cwd='.', timeout=1, launcher=lambda *a, **kw: child)
                child.close.assert_called_once()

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


    def test_unowned_pipe_close_failure_does_not_skip_other_cleanup(self):
        for failing_stream in ('stdout', 'stderr'):
            with self.subTest(stream=failing_stream):
                child = Mock(stdout=Mock(), stderr=Mock())
                child.poll.return_value = None
                child.wait.return_value = 0
                getattr(child, failing_stream).close.side_effect = RuntimeError('SYNTHETIC_PRIVATE_DATA')
                reader = Mock()
                reader.start.side_effect = RuntimeError('synthetic start failure')
                with patch.object(c.threading, 'Thread', return_value=reader):
                    with self.assertRaisesRegex(ValueError, '^Inventory cleanup uncertain; collection remains blocked$'):
                        c.bounded_query(['synthetic'], env={}, cwd='.', launcher=lambda *a, **kw: child)
                child.kill.assert_called_once()
                child.wait.assert_called_once()
                child.close.assert_called_once()
                child.stdout.close.assert_called_once()
                child.stderr.close.assert_called_once()


if __name__ == '__main__':
    unittest.main(verbosity=2)
