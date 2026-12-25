"""Offline integration regressions; no hardware, PowerShell, or main execution."""
import base64
import copy
import importlib.util
import json
import subprocess
import sys
from pathlib import Path
import unittest
from unittest.mock import patch


def load(name):
    spec = importlib.util.spec_from_file_location('fixture_' + name, Path(__file__).with_name(name + '.py'))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


c = load('collector')
media = load('media')
ID = '0123456789ABCDEF'


def capture():
    d = {k: {'status': 'NO_ROWS_RETURNED', 'rows': []} for k in c.EXPECTED}
    d.update({k: {'status': 'UNKNOWN', 'value': None} for k in c.REGISTRY})
    d['sleep'] = {'status': 'UNKNOWN_OR_DENIED', 'exit_code': None, 'output': None}
    groups = {
        'fixed_volumes': [{'DeviceID': 'C:', 'Size': 800, 'FreeSpace': 321, 'FileSystem': 'NTFS'}],
        'partitions': [{'DriveLetter': 'C', 'DiskNumber': 0}],
        'disks': [{'Number': 0, 'BusType': 17, 'Size': 1000, 'IsBoot': True, 'IsSystem': True,
                   'UniqueId': ID, 'UniqueIdFormat': 3}],
        'physical_media': [{'MediaType': 4, 'BusType': 17, 'Size': 1000, 'SpindleSpeed': 0,
                            'IsPartial': False, 'UniqueId': ID, 'UniqueIdFormat': 3}],
    }
    for name, rows in groups.items():
        d[name] = {'status': 'OBSERVED', 'rows': rows}
    d['media_recheck'] = copy.deepcopy({k: d[k] for k in groups})
    return d


class CaptureRegression(unittest.TestCase):
    def setUp(self):
        for name in ('launch_query', 'bounded_query', 'trusted_system_paths', 'main'):
            guard = patch.object(c, name, side_effect=AssertionError('external action forbidden'))
            guard.start()
            self.addCleanup(guard.stop)

    def test_matching_capture_is_public_and_input_unchanged(self):
        d = capture()
        d['media_recheck']['fixed_volumes']['rows'][0]['FreeSpace'] = 310
        before = copy.deepcopy(d)
        public, result = c.check_capture(d, media)
        self.assertEqual(result[0]['free_ssd_bytes'], 321)
        self.assertEqual(result[0]['media_type'], 'SSD')
        self.assertIs(public['physical_media']['rows'][0]['IsPartial'], False)
        exported = json.dumps({'observations': public, 'volume_media': result})
        for field in (ID, 'UniqueId', 'media_recheck'):
            self.assertNotIn(field, exported)
        self.assertEqual(d, before)

    def test_changed_topology_and_partial_status_remain_unknown(self):
        for name, field, value in [('partitions','DiskNumber',1), ('disks','Size',1001),
                                   ('physical_media','IsPartial',True), ('physical_media','IsPartial',None),
                                   ('physical_media','UniqueId','ABCDEF0123456789')]:
            with self.subTest(name=name, field=field, value=value):
                d = capture()
                d['media_recheck'][name]['rows'][0][field] = value
                public, result = c.check_capture(d, media)
                self.assertEqual(result[0]['media_type'], 'UNKNOWN')
                self.assertIsNone(result[0]['free_ssd_bytes'])
                self.assertEqual(public['fixed_volumes']['rows'][0]['FreeSpace'], 321)

    def test_denied_second_snapshot_remains_unknown(self):
        d = capture()
        d['media_recheck']['physical_media'] = {'status':'UNKNOWN_OR_DENIED', 'rows':[]}
        self.assertIsNone(c.check_capture(d, media)[1][0]['free_ssd_bytes'])

    def test_missing_or_unexpected_groups_rejected(self):
        for edit in ('missing_capture', 'missing_repeat_group', 'extra_repeat_group'):
            d = capture()
            if edit == 'missing_capture':
                del d['media_recheck']
            elif edit == 'missing_repeat_group':
                del d['media_recheck']['partitions']
            else:
                d['media_recheck']['cpu'] = d['cpu']
            with self.subTest(edit=edit), self.assertRaises(ValueError):
                c.check_capture(d, media)

    def test_exact_fields_and_types_required_on_both_snapshots(self):
        for side in ('primary', 'repeat'):
            for edit in ('missing_identity', 'missing_partial', 'integer_partial', 'extra_field', 'too_many_rows'):
                d = capture()
                groups = d if side == 'primary' else d['media_recheck']
                row = groups['physical_media']['rows'][0]
                if edit == 'missing_identity':
                    del row['UniqueId']; del row['UniqueIdFormat']
                elif edit == 'missing_partial':
                    del row['IsPartial']
                elif edit == 'integer_partial':
                    row['IsPartial'] = 0
                elif edit == 'extra_field':
                    row['SerialNumber'] = 'synthetic-private'
                else:
                    groups['physical_media']['rows'] = [row] * 257
                with self.subTest(side=side, edit=edit), self.assertRaises(ValueError):
                    c.check_capture(d, media)

    def test_unrecognized_public_fields_cannot_promote_association(self):
        for field, value in [('DeviceID', 'C'), ('FileSystem', 'unknown-fs'), ('FileSystem', None)]:
            d = capture()
            for snapshot in (d, d['media_recheck']):
                snapshot['fixed_volumes']['rows'][0][field] = value
            with self.subTest(field=field, value=value):
                public, result = c.check_capture(d, media)
                self.assertIsNone(public['fixed_volumes']['rows'][0][field])
                self.assertIsNone(result[0]['free_ssd_bytes'])

    def test_aliased_storage_snapshot_does_not_prove_association(self):
        d = capture()
        d['media_recheck']['disks'] = d['disks']
        self.assertIsNone(c.check_capture(d, media)[1][0]['free_ssd_bytes'])

    def test_method_draft_binds_capture_without_creating_authority(self):
        from hashlib import sha256
        from datetime import datetime, timezone
        directory = Path(__file__).parent
        d = c.strict_json((directory / 'F00_METHOD_DRAFT.json').read_bytes())
        old = (directory / 'F00_METHOD.json').read_bytes()
        self.assertEqual(sha256(old).hexdigest(),
                         'b049839550c16a4da53a9b53440b8638fe33ff3e1062caca62350e98e63f6492')
        self.assertEqual(d['collector_sha256'], sha256((directory / 'collector.py').read_bytes()).hexdigest())
        self.assertEqual(d['support_sha256']['media'], sha256((directory / 'media.py').read_bytes()).hexdigest())
        self.assertEqual(d['support_sha256']['windows_job'], sha256((directory / 'windows_job.py').read_bytes()).hexdigest())
        self.assertEqual(d['accepted_c9_sha256'], c.C9)
        self.assertEqual(d['effective_graph_sha256'], c.EFFECTIVE_GRAPH)
        self.assertEqual(d['accepted_baseline_archive_sha256'], c.ACCEPTED_BASELINE_ARCHIVE)
        self.assertEqual(d['allowed_cim_output_fields'], {k: sorted(v) for k,v in c.EXPECTED.items()})
        self.assertEqual(d['transient_cim_fields'], {k: sorted(v) for k,v in c.TRANSIENT.items()})
        self.assertEqual(d['allowed_registry_output_groups'], sorted(c.REGISTRY))
        self.assertEqual(d['repeated_cim_groups'], sorted(c.RECHECK_GROUPS))
        self.assertIs(d['collection_authorized'], False)
        self.assertEqual(d['status'], 'DRAFT_NOT_VALID_FOR_PREFLIGHT')
        for key in ('nonce', 'valid_from_utc', 'expires_utc', 'local_output_filename'):
            self.assertIsNone(d[key])
        # Even a record of the expected shape cannot make this draft current.
        record = dict.fromkeys(('schema','status','host_designation','accepted_c9_sha256',
            'method_sha256','collector_sha256','nonce','local_output_filename',
            'external_transmission_authorized','phase13_authorized','review_record_sha256',
            'owner_exact_method_approval_record_sha256','protected_recording_reference_sha256',
            'independent_method_review','owner_exact_method_approval','issued_utc','expires_utc'))
        record['schema'] = 1
        with self.assertRaisesRegex(ValueError, 'Invalid nonce'):
            c.validate_preflight(d, 'a' * 64, record, datetime(2026,12,17,tzinfo=timezone.utc), d['collector_sha256'])

    def test_fixed_query_scope_and_guard(self):
        source = c.POWERSHELL
        self.assertEqual(source.count('= ReadStorageTopology'), 2)
        self.assertEqual(source.count('FROM MSFT_PhysicalDisk'), 1)
        self.assertIn('Size,SpindleSpeed,IsPartial,UniqueId,UniqueIdFormat FROM MSFT_PhysicalDisk', source)
        self.assertIn("'SpindleSpeed','IsPartial','UniqueId','UniqueIdFormat'", source)
        self.assertIn('Select-Object -First 257', source)
        self.assertEqual(c.MAX_RESULT_BYTES, 262144)
        with self.assertRaisesRegex(ValueError, 'protected admission'):
            c.require_protected_admission()


@unittest.skipUnless(sys.platform == 'win32', 'requires native Windows PowerShell 5.1')
class NativePowerShellSyntax(unittest.TestCase):
    """Parse-only acceptance, no collector invocation or policy override."""

    def test_exact_query_syntax_with_parser_controls(self):
        ps, power = c.trusted_system_paths()
        root = power.parent.parent
        env = {'SystemRoot': str(root), 'WINDIR': str(root),
               'PATH': str(root / 'System32'), 'PSModulePath': str(ps.parent / 'Modules')}
        # Source is data on stdin, never a command, ScriptBlock invocation, or
        # policy-bypassing execution of the collector. Use fixed ASCII output.
        parser = r"""
$ErrorActionPreference = 'Stop'
if ($PSVersionTable.PSEdition -ne 'Desktop' -or
    $PSVersionTable.PSVersion.Major -ne 5 -or
    $PSVersionTable.PSVersion.Minor -ne 1) { exit 3 }
$source = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String([Console]::In.ReadToEnd()))
$tokens = $null
$errors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseInput($source, [ref]$tokens, [ref]$errors)
if ($null -eq $ast) { exit 3 }
if ($errors.Count -ne 0) { [Console]::WriteLine('PARSE_INVALID'); exit 2 }
[Console]::WriteLine('PARSE_OK')
exit 0
"""
        command = c.POWERSHELL.replace('__TRUSTED_POWERCFG__', str(power).replace("'", "''"))
        for name, source, expected_code, expected_output in (
                ('valid inert control', "throw 'must not execute'", 0, b'PARSE_OK'),
                ('invalid control', 'function {', 2, b'PARSE_INVALID'),
                ('exact collector query', command, 0, b'PARSE_OK')):
            with self.subTest(name=name):
                result = subprocess.run(
                    [str(ps), '-NoLogo', '-NoProfile', '-NonInteractive', '-Command', parser],
                    input=base64.b64encode(source.encode('utf-8')), env=env,
                    cwd=str(power.parent), capture_output=True, timeout=15, check=False)
                # Do not print native diagnostic text or parsed source on failure.
                self.assertEqual(result.returncode, expected_code)
                self.assertTrue(result.stdout.strip() == expected_output, 'unexpected parser output')
                self.assertFalse(result.stderr, 'unexpected parser diagnostics')


if __name__ == '__main__':
    unittest.main(verbosity=2)
