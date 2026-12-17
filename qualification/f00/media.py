"""Bounded, pure offline association. No I/O, hardware queries, or persistent IDs.

Call before removing the transient UniqueId/UniqueIdFormat input properties;
never include the raw observations in a report. Only this function's five-field
result is public. This helper does not authorize inventory collection.
"""
import re
from collections import Counter

# Official property definitions, reviewed 2026-12-10:
# https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-disk
# https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-physicaldisk
# Both specify the highest available VPD83 identifier in priority 8,3,2,1,0.
# Same type AND value is necessary: DeviceId, disk number, size, bus, ordering,
# spindle speed, or the presence of a single SSD never establish this relation.
# This conservative subset accepts only fixed ASCII hex EUI64/FCPH values.
# Vendor text and SCSI name strings are deliberately unsupported. Length rules
# below restrict support; they do not claim to cover every provider encoding.
MAX_ROWS = 256
MAX_TEXT = 4096
GROUPS = ('fixed_volumes', 'partitions', 'disks', 'physical_media')
# Compare all fields used to establish the relation; ordinary free-space changes
# are not topology changes. No identity or topology digest is exported.
TOPOLOGY_FIELDS = {
    'fixed_volumes': ('DeviceID', 'Size', 'FileSystem'),
    'partitions': ('DriveLetter', 'DiskNumber'),
    'disks': ('Number', 'BusType', 'Size', 'UniqueIdFormat', 'UniqueId'),
    'physical_media': ('MediaType', 'BusType', 'Size', 'UniqueIdFormat', 'UniqueId', 'IsPartial'),
}
STATES = ('OBSERVED', 'UNKNOWN', 'UNKNOWN_OR_DENIED', 'PARTIAL', 'NO_ROWS_RETURNED')
# Conservatively exclude SCSI/FC because these observations cannot establish
# locality, as well as remote, RAID, virtual, Storage Spaces and unknown buses.
LOCAL_BUSES = (3, 7, 10, 11, 17)  # ATA, USB, SAS, SATA, NVMe
MEDIA = {3: 'HDD', 4: 'SSD', 5: 'SCM'}


def _uint(value, bits=64, *, positive=False):
    return type(value) is int and (1 if positive else 0) <= value < 2**bits


def _drive(value):
    if type(value) is str and len(value) <= 2 and re.fullmatch('[A-Za-z]:?', value):
        return value[0].upper() + ':'
    return None


def _identity(row):
    kind, value = row.get('UniqueIdFormat'), row.get('UniqueId')
    if type(kind) is not int or kind not in (2, 3) or type(value) is not str:
        return None
    lengths = (16,) if kind == 2 else (16, 32)
    if len(value) not in lengths or not re.fullmatch('[0-9A-Fa-f]+', value):
        return None
    value = value.upper()
    if value in ('0' * len(value), 'F' * len(value)):
        return None
    return kind, value


def _groups(observations):
    if type(observations) is not dict:
        raise ValueError('Invalid media observations')
    result = {}
    for name in GROUPS:
        group = observations.get(name)
        if (type(group) is not dict or set(group) != {'status', 'rows'}
                or type(group['status']) is not str or group['status'] not in STATES
                or type(group['rows']) is not list or len(group['rows']) > MAX_ROWS):
            raise ValueError('Invalid media observation group')
        for row in group['rows']:
            if type(row) is not dict or len(row) > 16:
                raise ValueError('Invalid media observation row')
            for key, value in row.items():
                if type(key) is not str or len(key) > 64:
                    raise ValueError('Invalid media observation field')
                if value is not None and type(value) not in (str, int, bool):
                    raise ValueError('Invalid media observation value')
                if type(value) is str and len(value) > MAX_TEXT:
                    raise ValueError('Media observation text limit')
                if type(value) is int and value.bit_length() > 65:
                    raise ValueError('Media observation integer limit')
        result[name] = group
    return result


def _unique_identities(rows):
    """Any unreadable identity prevents asserting uniqueness in that group."""
    result = {}
    for row in rows:
        identity = _identity(row)
        if identity is None or identity in result:
            return None
        result[identity] = row
    return result


def _topology(groups):
    """Return an in-memory, type-exact, order-independent comparison only."""
    result = {}
    for name, fields in TOPOLOGY_FIELDS.items():
        group = groups[name]
        if group['status'] != 'OBSERVED' or not group['rows']:
            return None
        rows = group['rows']
        if any(not all(field in row for field in fields) for row in rows):
            return None
        if name == 'fixed_volumes' and any(
                not _uint(row.get('Size'), positive=True)
                or not _uint(row.get('FreeSpace'))
                or row['FreeSpace'] > row['Size'] for row in rows):
            return None
        # Python bool compares equal to int; preserve the scalar type explicitly.
        result[name] = Counter(tuple((type(row[f]), row[f]) for f in fields) for row in rows)
    # Stable snapshots can still describe contradictory storage. Each fixed
    # volume must map uniquely to a known disk, and the total reported logical
    # volume capacity on that disk must fit its reported physical capacity.
    # A missing identity may hide a duplicate; never silently skip such rows.
    disks = groups['disks']['rows']
    sizes = {}
    for disk in disks:
        number, size = disk.get('Number'), disk.get('Size')
        if not _uint(number, 32) or number in sizes or not _uint(size, positive=True):
            return None
        sizes[number] = size
    drives = set()
    used = Counter()
    partitions = groups['partitions']['rows']
    for volume in groups['fixed_volumes']['rows']:
        drive = _drive(volume.get('DeviceID'))
        if drive is None or drive in drives:
            return None
        drives.add(drive)
        linked = [row for row in partitions if _drive(row.get('DriveLetter')) == drive]
        if len(linked) != 1:
            return None
        number = linked[0].get('DiskNumber')
        if not _uint(number, 32) or number not in sizes:
            return None
        used[number] += volume['Size']
        if used[number] > sizes[number]:
            return None
    return result


def volume_media(observations, repeated_observations=None):
    """Return safe media summaries, requiring a matching bounded re-observation.

    Malformed containers/types/limits raise a generic ValueError without data.
    Missing fields and unsupported scalar values yield UNKNOWN. All four groups
    must be OBSERVED twice, with stable topology, an explicit non-partial device
    and complete unique identities on both disk sides, for a positive association.
    Free bytes are from the first observation; the second must also be valid.
    No input mutation, persistent identity hashing, caching, or logging. Matching snapshots are
    not atomic, cannot prove independent acquisition, and are not attestation or
    qualification. Without the separately reviewed re-observation, media stays
    UNKNOWN. The current collector deliberately supplies only the original scope.
    """
    groups = _groups(observations)
    volumes = groups['fixed_volumes']['rows']
    partitions = groups['partitions']['rows']
    disks = groups['disks']['rows']
    physical = groups['physical_media']['rows']
    repeated = (_groups(repeated_observations)
                if repeated_observations is not None and repeated_observations is not observations else None)
    # Reject accidental reuse of mutable observation objects. A deep copy still
    # is not proof of separate acquisition; that belongs to the reviewed collector.
    if repeated is not None:
        for name in GROUPS:
            first, second = groups[name], repeated[name]
            if (first is second or first['rows'] is second['rows']
                    or {id(row) for row in first['rows']} & {id(row) for row in second['rows']}):
                repeated = None
                break
    topology = _topology(groups) if repeated is not None else None
    observed = topology is not None and topology == _topology(repeated)
    disk_ids = _unique_identities(disks) if observed else None
    physical_ids = _unique_identities(physical) if observed else None
    result = []
    for volume in volumes:
        drive = _drive(volume.get('DeviceID'))
        output = {'volume': drive, 'disk_number': None, 'media_type': 'UNKNOWN',
                  'free_ssd_bytes': None, 'association': 'UNSUPPORTED_PHYSICAL_MEDIA_RELATION'}
        result.append(output)
        if drive is None or sum(_drive(v.get('DeviceID')) == drive for v in volumes) != 1:
            continue
        if any(groups[name]['status'] != 'OBSERVED' for name in ('fixed_volumes', 'partitions', 'disks')):
            continue
        linked = [row for row in partitions if _drive(row.get('DriveLetter')) == drive]
        if len(linked) != 1 or not _uint(linked[0].get('DiskNumber'), 32):
            continue
        number = linked[0]['DiskNumber']
        candidates = [row for row in disks if _uint(row.get('Number'), 32) and row['Number'] == number]
        if len(candidates) != 1:
            continue
        disk = candidates[0]
        output['disk_number'] = number
        if not disk_ids or not physical_ids:
            continue
        device = physical_ids.get(_identity(disk))
        if device is None:
            continue
        bus = disk.get('BusType')
        if (type(bus) is not int or bus not in LOCAL_BUSES
                or type(device.get('BusType')) is not int or device['BusType'] != bus):
            continue
        disk_size = disk.get('Size')
        if (not _uint(disk_size, positive=True) or not _uint(device.get('Size'), positive=True)
                or device['Size'] != disk_size):
            continue
        # Missing, unknown or partial is not an explicit non-partial observation.
        if device.get('IsPartial') is not False:
            continue
        size, free = volume.get('Size'), volume.get('FreeSpace')
        if (not _uint(size, positive=True) or size > disk_size
                or not _uint(free) or free > size):
            continue
        kind = device.get('MediaType')
        if type(kind) is not int or kind not in MEDIA:
            continue
        output['media_type'] = MEDIA[kind]
        output['association'] = 'EXACT_UNIQUE_VPD83_TYPE_AND_VALUE'
        if kind == 4:
            output['free_ssd_bytes'] = free
    return result
