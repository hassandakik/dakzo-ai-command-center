"""Synthetic offline tests only: no collector import, queries, or child processes."""
import copy
import importlib.util
import json
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location('f00_media', Path(__file__).with_name('media.py'))
media = importlib.util.module_from_spec(spec)
spec.loader.exec_module(media)


def observations():
    return {name: {'status': 'OBSERVED', 'rows': rows} for name, rows in {
        'fixed_volumes': [{'DeviceID': 'C:', 'Size': 800, 'FreeSpace': 321, 'FileSystem': 'NTFS'}],
        'partitions': [{'DriveLetter': 'C', 'DiskNumber': 0}],
        'disks': [{'Number': 0, 'BusType': 17, 'Size': 1000,
                   'IsBoot': True, 'IsSystem': True,
                   'UniqueIdFormat': 2, 'UniqueId': '0123456789ABCDEF'}],
        'physical_media': [{'MediaType': 4, 'BusType': 17, 'Size': 1000,
                            'SpindleSpeed': 0, 'IsPartial': False, 'UniqueIdFormat': 2,
                            'UniqueId': '0123456789abcdef'}],
    }.items()}


def associate(data):
    # Two separate synthetic observation objects. No real collection is performed.
    return media.volume_media(data, copy.deepcopy(data))


class MediaRegression(unittest.TestCase):
    def assert_unknown(self, data):
        result = associate(data)
        self.assertTrue(result)
        for row in result:
            self.assertEqual(row['media_type'], 'UNKNOWN')
            self.assertIsNone(row['free_ssd_bytes'])
            self.assertEqual(row['association'], 'UNSUPPORTED_PHYSICAL_MEDIA_RELATION')

    def test_unique_exact_identity_reports_actual_volume_free_space(self):
        self.assertEqual(associate(observations()), [{
            'volume': 'C:', 'disk_number': 0, 'media_type': 'SSD',
            'free_ssd_bytes': 321, 'association': 'EXACT_UNIQUE_VPD83_TYPE_AND_VALUE'}])

    def test_hdd_scm_never_report_ssd_bytes(self):
        for number, label in ((3, 'HDD'), (5, 'SCM')):
            with self.subTest(number=number):
                data = observations()
                data['physical_media']['rows'][0]['MediaType'] = number
                row = associate(data)[0]
                self.assertEqual(row['media_type'], label)
                self.assertIsNone(row['free_ssd_bytes'])

    def test_format_three_fixed_hex_supported(self):
        for identity in ('5000000000000001', '60000000000000010000000000000001'):
            data = observations()
            for name in ('disks', 'physical_media'):
                data[name]['rows'][0].update(UniqueIdFormat=3, UniqueId=identity)
            self.assertEqual(associate(data)[0]['media_type'], 'SSD')

    def test_missing_or_wrong_identity_never_falls_back(self):
        for name in ('disks', 'physical_media'):
            for field, value in (('UniqueId', None), ('UniqueId', 'FEDCBA9876543210'),
                                 ('UniqueIdFormat', None), ('UniqueIdFormat', 3)):
                with self.subTest(name=name, field=field, value=value):
                    data = observations()
                    data[name]['rows'][0][field] = value
                    self.assert_unknown(data)
            data = observations()
            del data[name]['rows'][0]['UniqueId']
            self.assert_unknown(data)

    def test_vendor_scsi_names_and_noncanonical_hex_rejected(self):
        for fmt, identity in ((0, 'vendor serial'), (1, 'vendor serial'),
                              (8, 'naa.0123456789abcdef'), (2, ''),
                              (2, '0' * 16), (2, 'F' * 16),
                              (2, '0123456789abcdef '), (2, '0x0123456789abcdef'),
                              (2, '01-23-45-67-89-ab-cd-ef'), (2, 'g' * 16),
                              (2, '１' * 16), (2, '1' * 32), (3, '1' * 17)):
            with self.subTest(fmt=fmt, identity=identity):
                data = observations()
                for name in ('disks', 'physical_media'):
                    data[name]['rows'][0].update(UniqueIdFormat=fmt, UniqueId=identity)
                self.assert_unknown(data)

    def test_duplicate_identity_on_either_side_blocks(self):
        for name in ('disks', 'physical_media'):
            data = observations()
            duplicate = copy.deepcopy(data[name]['rows'][0])
            duplicate['UniqueId'] = duplicate['UniqueId'].lower()
            if name == 'disks':
                duplicate['Number'] = 1
            data[name]['rows'].append(duplicate)
            self.assert_unknown(data)

    def test_invalid_identity_on_other_row_prevents_uniqueness_claim(self):
        for name in ('disks', 'physical_media'):
            data = observations()
            duplicate = copy.deepcopy(data[name]['rows'][0])
            duplicate['UniqueId'] = None
            if name == 'disks':
                duplicate['Number'] = 1
            data[name]['rows'].append(duplicate)
            self.assert_unknown(data)

    def test_duplicate_volume_partition_or_disk_number_blocks(self):
        for name in ('fixed_volumes', 'partitions', 'disks'):
            data = observations()
            duplicate = copy.deepcopy(data[name]['rows'][0])
            if name == 'disks':
                duplicate['UniqueId'] = '1123456789ABCDEF'
            data[name]['rows'].append(duplicate)
            self.assert_unknown(data)

    def test_wrong_volume_partition_and_disk_links_block(self):
        for name, field, value in (('partitions', 'DriveLetter', 'D'),
                                   ('partitions', 'DiskNumber', 1),
                                   ('disks', 'Number', 1)):
            data = observations()
            data[name]['rows'][0][field] = value
            self.assert_unknown(data)

    def test_safe_volume_and_partition_case_normalization(self):
        data = observations()
        data['fixed_volumes']['rows'][0]['DeviceID'] = 'c:'
        data['partitions']['rows'][0]['DriveLetter'] = 'c:'
        self.assertEqual(associate(data)[0]['volume'], 'C:')
        self.assertEqual(associate(data)[0]['media_type'], 'SSD')

    def test_private_volume_text_is_never_exported(self):
        for value in ('secret-person', 'C::', 'C:\\private', True, 12, None):
            data = observations()
            data['fixed_volumes']['rows'][0]['DeviceID'] = value
            self.assert_unknown(data)
            self.assertIsNone(associate(data)[0]['volume'])

    def test_excluded_bus_and_mismatched_bus_block(self):
        for bus in (0, 1, 2, 4, 5, 6, 8, 9, 12, 13, 14, 15, 16, 18, 19, 99, None, True):
            data = observations()
            for name in ('disks', 'physical_media'):
                data[name]['rows'][0]['BusType'] = bus
            self.assert_unknown(data)
        data = observations()
        data['physical_media']['rows'][0]['BusType'] = 11
        self.assert_unknown(data)

    def test_supported_buses_still_need_exact_identity(self):
        for bus in (3, 7, 10, 11, 17):
            data = observations()
            for name in ('disks', 'physical_media'):
                data[name]['rows'][0]['BusType'] = bus
            self.assertEqual(associate(data)[0]['media_type'], 'SSD')

    def test_denied_partial_unknown_or_empty_groups_block(self):
        for name in observations():
            for state in ('UNKNOWN', 'UNKNOWN_OR_DENIED', 'PARTIAL', 'NO_ROWS_RETURNED'):
                data = observations()
                data[name]['status'] = state
                self.assert_unknown(data)
        for name in ('disks', 'physical_media', 'partitions'):
            data = observations()
            data[name]['rows'] = []
            self.assert_unknown(data)

    def test_invalid_size_or_free_space_blocks(self):
        for name, field, values in (
                ('disks', 'Size', (None, True, 0, -1, 999, 2**64, '1000')),
                ('physical_media', 'Size', (None, True, 0, -1, 999, 2**64, '1000')),
                ('fixed_volumes', 'Size', (None, True, 0, -1, 1001, 2**64, '800')),
                ('fixed_volumes', 'FreeSpace', (None, True, -1, 801, 2**64, '321'))):
            for value in values:
                with self.subTest(name=name, field=field, value=value):
                    data = observations()
                    data[name]['rows'][0][field] = value
                    self.assert_unknown(data)

    def test_zero_and_full_free_space_are_actual_values(self):
        for free in (0, 800):
            data = observations()
            data['fixed_volumes']['rows'][0]['FreeSpace'] = free
            self.assertEqual(associate(data)[0]['free_ssd_bytes'], free)

    def test_wrong_numeric_types_not_coerced(self):
        for name, field in (('disks', 'Number'), ('partitions', 'DiskNumber'),
                            ('disks', 'UniqueIdFormat'), ('physical_media', 'UniqueIdFormat'),
                            ('physical_media', 'MediaType')):
            for value in (True, '0', -1, 2**64, None):
                data = observations()
                data[name]['rows'][0][field] = value
                self.assert_unknown(data)

    def test_unspecified_media_does_not_infer_from_spindle(self):
        for value in (0, 2, 6, None):
            data = observations()
            data['physical_media']['rows'][0]['MediaType'] = value
            self.assert_unknown(data)

    def test_no_mutation_or_private_identity_in_output(self):
        data = observations()
        before = copy.deepcopy(data)
        result = associate(data)
        self.assertEqual(before, data)
        text = json.dumps(result)
        self.assertNotIn('0123456789', text)
        self.assertNotIn('UniqueId', text)
        self.assertEqual(set(result[0]), {'volume', 'disk_number', 'media_type',
                                         'free_ssd_bytes', 'association'})

    def test_two_volumes_use_their_own_free_space_without_disk_aggregation(self):
        data = observations()
        data['fixed_volumes']['rows'][0]['Size'] = 500
        data['fixed_volumes']['rows'].append(
            {'DeviceID': 'D:', 'Size': 400, 'FreeSpace': 17, 'FileSystem': 'NTFS'})
        data['partitions']['rows'].append({'DriveLetter': 'D', 'DiskNumber': 0})
        result = associate(data)
        self.assertEqual([row['free_ssd_bytes'] for row in result], [321, 17])
        self.assertEqual([row['media_type'] for row in result], ['SSD', 'SSD'])

    def test_equal_sizes_and_reversed_order_do_not_choose_media(self):
        data = observations()
        other_disk = copy.deepcopy(data['disks']['rows'][0])
        other_disk.update(Number=1, UniqueId='1123456789ABCDEF')
        data['disks']['rows'].append(other_disk)
        other_device = copy.deepcopy(data['physical_media']['rows'][0])
        other_device.update(UniqueId='1123456789ABCDEF', MediaType=3)
        data['physical_media']['rows'].insert(0, other_device)
        self.assertEqual(associate(data)[0]['media_type'], 'SSD')
        data['partitions']['rows'][0]['DiskNumber'] = 1
        self.assertEqual(associate(data)[0]['media_type'], 'HDD')

    def test_required_partial_disk_flag_is_conservative(self):
        for value in (True, None, 0, 'False'):
            data = observations()
            data['physical_media']['rows'][0]['IsPartial'] = value
            self.assert_unknown(data)
        data['physical_media']['rows'][0]['IsPartial'] = False
        self.assertEqual(associate(data)[0]['media_type'], 'SSD')

    def test_missing_partial_flag_cannot_prove_media(self):
        data = observations()
        del data['physical_media']['rows'][0]['IsPartial']
        self.assert_unknown(data)

    def test_missing_or_same_object_recheck_cannot_prove_media(self):
        data = observations()
        for repeated in (None, data, dict(data),
                         {name: dict(group, rows=list(group['rows'])) for name, group in data.items()}):
            row = media.volume_media(data, repeated)[0]
            self.assertEqual(row['media_type'], 'UNKNOWN')
            self.assertIsNone(row['free_ssd_bytes'])

    def test_changed_topology_in_any_group_cannot_prove_media(self):
        for group, field, value in (
                ('fixed_volumes', 'Size', 799),
                ('partitions', 'DiskNumber', 1),
                ('disks', 'UniqueId', '1123456789ABCDEF'),
                ('disks', 'BusType', 11),
                ('physical_media', 'MediaType', 3),
                ('physical_media', 'IsPartial', True),
                ('physical_media', 'IsPartial', 0)):
            with self.subTest(group=group, field=field, value=value):
                data = observations()
                repeat = copy.deepcopy(data)
                repeat[group]['rows'][0][field] = value
                row = media.volume_media(data, repeat)[0]
                self.assertEqual(row['media_type'], 'UNKNOWN')
                self.assertIsNone(row['free_ssd_bytes'])

    def test_recheck_denial_or_added_row_cannot_prove_media(self):
        for group in observations():
            data = observations()
            repeat = copy.deepcopy(data)
            repeat[group]['status'] = 'UNKNOWN_OR_DENIED'
            self.assertIsNone(media.volume_media(data, repeat)[0]['free_ssd_bytes'])
            repeat = copy.deepcopy(data)
            repeat[group]['rows'].append(copy.deepcopy(repeat[group]['rows'][0]))
            self.assertIsNone(media.volume_media(data, repeat)[0]['free_ssd_bytes'])

    def test_reordered_rows_and_valid_free_space_change_are_not_topology_changes(self):
        data = observations()
        data['fixed_volumes']['rows'].append(
            {'DeviceID': 'D:', 'Size': 100, 'FreeSpace': 17, 'FileSystem': 'NTFS'})
        data['partitions']['rows'].append({'DriveLetter': 'D', 'DiskNumber': 0})
        repeat = copy.deepcopy(data)
        repeat['fixed_volumes']['rows'][0]['FreeSpace'] = 320
        for group in repeat.values():
            group['rows'].reverse()
        before = copy.deepcopy(repeat)
        result = media.volume_media(data, repeat)
        self.assertEqual([row['free_ssd_bytes'] for row in result], [321, 17])
        self.assertEqual(repeat, before)
        self.assertNotIn('UniqueId', json.dumps(result))

    def test_invalid_recheck_free_space_and_malformed_shape_are_rejected(self):
        data = observations()
        repeat = copy.deepcopy(data)
        repeat['fixed_volumes']['rows'][0]['FreeSpace'] = 801
        self.assertIsNone(media.volume_media(data, repeat)[0]['free_ssd_bytes'])
        for invalid in ({}, {'private': 'do not echo'}):
            with self.assertRaises(ValueError) as raised:
                media.volume_media(data, invalid)
            self.assertNotIn('do not echo', str(raised.exception))

    def test_group_status_shape_and_field_limits(self):
        for mutate in (
                lambda group: group.update(status=True),
                lambda group: group.update(status='APPROVED'),
                lambda group: group.update(extra='private'),
                lambda group: group['rows'][0].update({str(n): None for n in range(17)}),
                lambda group: group['rows'][0].update({'k' * 65: None}),
                lambda group: group['rows'][0].update({'Size': 2**100})):
            data = observations()
            mutate(data['disks'])
            with self.assertRaises(ValueError):
                associate(data)

    def test_maximum_row_count_is_supported_without_identity_output(self):
        data = observations()
        data['physical_media']['rows'] = [dict(data['physical_media']['rows'][0],
            UniqueId=f'{number:016X}') for number in range(1, 257)]
        data['disks']['rows'][0]['UniqueId'] = '0000000000000001'
        self.assertEqual(associate(data)[0]['media_type'], 'SSD')

    def test_missing_groups_reject_without_observation_content(self):
        for name in observations():
            data = observations()
            del data[name]
            with self.assertRaises(ValueError):
                associate(data)

    def test_shapes_lengths_and_rows_are_bounded(self):
        for bad in (None, [], {'fixed_volumes': []}):
            with self.assertRaises(ValueError):
                associate(bad)
        for name in observations():
            for rows in (None, {}, [None], [{}] * 257, [{'UniqueId': 'x' * 4097}],
                         [{'UniqueId': ['private']}], [{'UniqueId': 1.5}]):
                data = observations()
                data[name]['rows'] = rows
                with self.subTest(name=name, rows_type=type(rows)), self.assertRaises(ValueError) as raised:
                    associate(data)
                self.assertNotIn('private', str(raised.exception))


    def test_combined_volume_capacity_cannot_exceed_physical_disk(self):
        data = observations()
        data['fixed_volumes']['rows'].append(
            {'DeviceID': 'D:', 'Size': 400, 'FreeSpace': 350, 'FileSystem': 'NTFS'})
        data['partitions']['rows'].append({'DriveLetter': 'D', 'DiskNumber': 0})
        self.assertEqual([row['free_ssd_bytes'] for row in associate(data)], [None, None])
        self.assertEqual([row['media_type'] for row in associate(data)], ['UNKNOWN', 'UNKNOWN'])
        data['fixed_volumes']['rows'][1].update(Size=200, FreeSpace=150)
        self.assertEqual([row['free_ssd_bytes'] for row in associate(data)], [321, 150])

    def test_unknown_or_duplicate_disk_number_invalidates_topology(self):
        for number in (None, True, -1, 2**32, '0', 0):
            with self.subTest(number=number):
                data = observations()
                data['disks']['rows'].append(dict(data['disks']['rows'][0],
                    Number=number, UniqueId='1123456789ABCDEF'))
                self.assertIsNone(associate(data)[0]['free_ssd_bytes'])
        data = observations()
        data['disks']['rows'].append(dict(data['disks']['rows'][0],
            Number=1, UniqueId='1123456789ABCDEF'))
        self.assertEqual(associate(data)[0]['free_ssd_bytes'], 321)

    def test_unknown_or_duplicate_fixed_volume_identity_invalidates_topology(self):
        for identifier in (None, '', 'not-a-drive', 'C:', 'c:'):
            with self.subTest(identifier=identifier):
                data = observations()
                data['fixed_volumes']['rows'].append(
                    {'DeviceID': identifier, 'Size': 100, 'FreeSpace': 20, 'FileSystem': 'NTFS'})
                self.assertTrue(all(row['free_ssd_bytes'] is None for row in associate(data)))

    def test_capacity_is_checked_per_disk_not_across_all_devices(self):
        data = observations()
        data['fixed_volumes']['rows'].append(
            {'DeviceID': 'D:', 'Size': 400, 'FreeSpace': 350, 'FileSystem': 'NTFS'})
        data['partitions']['rows'].append({'DriveLetter': 'D', 'DiskNumber': 1})
        data['disks']['rows'].append(dict(data['disks']['rows'][0],
            Number=1, UniqueId='1123456789ABCDEF'))
        data['physical_media']['rows'].append(dict(data['physical_media']['rows'][0],
            UniqueId='1123456789ABCDEF'))
        self.assertEqual([row['free_ssd_bytes'] for row in associate(data)], [321, 350])


if __name__ == '__main__':
    unittest.main()
