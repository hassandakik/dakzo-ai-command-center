#!/usr/bin/env python3
"""DAKZO F00: local, read-only hardware capability inventory. Not gate authority."""
import argparse
import ctypes
import math
import stat
import datetime as dt
import hashlib
import importlib.util
import json
import os
import re
import tempfile
from pathlib import Path
import subprocess
import sys
import threading
import time
import uuid

HOST = 'DAKZO-HOST-01'
C9 = '526a12e51a1e6e6a778e86357113985b655880d2691b9c506ea77442b1a14fef'
EFFECTIVE_GRAPH = 'faee008ff16e0d189dbdc6a11f86d1106053c0fde76fb477a958113d6fe8b536'
ACCEPTED_BASELINE_ARCHIVE = '7a0b32dd9786e302d94dbaf426b6fdf0af27a2eaae3c6edfc28d5961f8749531'
UTC = dt.timezone.utc
HERE = Path(os.path.abspath(__file__)).parent
MAX_RESULT_BYTES = 262144


def load_support(name, expected_digest=None):
    if name not in ('windows_job', 'media'):
        raise ValueError('Unsupported F00 component')
    path = fixed_nonreparse(HERE / (name + '.py'))
    if not stat.S_ISREG(path.stat().st_mode) or path.stat().st_size > 131072:
        raise ValueError('Invalid F00 component file')
    with path.open('rb') as stream:
        raw = stream.read(131073)
    if len(raw) > 131072 or (expected_digest is not None and sha(raw) != expected_digest):
        raise ValueError('F00 component digest or size mismatch')
    spec = importlib.util.spec_from_file_location('f00_' + name, path)
    module = importlib.util.module_from_spec(spec)
    # Execute the exact checked bytes, not a second mutable read or .pyc cache.
    exec(compile(raw, str(path), 'exec'), module.__dict__)
    return module


def launch_query(argv, *, env, cwd):
    return load_support('windows_job').WindowsJobProcess(argv, env=env, cwd=cwd)


def bounded_query(argv, *, env, cwd, timeout=300, launcher=None):
    """Bound pipe capture while reading; never export subprocess diagnostics.

    The Windows launcher owns a job from creation. Completion requires empty-job
    readback as well as EOF/exit; actual inventory qualification remains gated.
    """
    if type(timeout) not in (int, float) or not math.isfinite(timeout) or not 0 < timeout <= 300:
        raise ValueError('Invalid inventory deadline')
    deadline = time.monotonic() + timeout
    output = bytearray()
    overflow = threading.Event()
    read_error = threading.Event()
    done = [threading.Event(), threading.Event()]
    changed = threading.Event()
    child = (launcher or launch_query)(argv, env=env, cwd=cwd)
    readers = []

    def drain(pipe, index, limit):
        count = 0
        try:
            while True:
                chunk = pipe.read(min(8192, limit - count + 1))
                # A blocking binary pipe must return bytes, including b'' at EOF.
                # None, text and other unexpected values do not establish EOF.
                if type(chunk) is not bytes:
                    raise ValueError('Invalid inventory pipe result')
                if not chunk:
                    break
                count += len(chunk)
                if count > limit:
                    overflow.set()
                    break
                if index == 0:
                    output.extend(chunk)
                # stderr is counted and discarded, never retained or reported.
        except BaseException:
            # Dedicated reader-thread boundary: any abnormal exit must fail the
            # capture, including unexpected exceptions, without a traceback
            # containing transient provider diagnostics. Main-thread interrupts
            # and the controller's cleanup policy are not changed.
            read_error.set()
        finally:
            try:
                pipe.close()
            except BaseException:
                read_error.set()
            finally:
                # Publish failure flags before completion, even on close error.
                done[index].set()
                changed.set()

    try:
        for index, (pipe, limit) in enumerate(((child.stdout, MAX_RESULT_BYTES), (child.stderr, 8192))):
            reader = threading.Thread(target=drain, args=(pipe, index, limit), daemon=True)
            try:
                reader.start()
            except RuntimeError:
                raise ValueError('Inventory reader startup failed') from None
            readers.append(reader)
        while True:
            if overflow.is_set():
                raise ValueError('Inventory output limit exceeded')
            if read_error.is_set():
                raise ValueError('Inventory pipe read failed')
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise ValueError('Inventory deadline exceeded')
            exited = False
            if all(event.is_set() for event in done):
                try:
                    exited = child.poll() is not None
                except Exception:
                    raise ValueError('Inventory completion readback failed') from None
            if exited:
                # Reader failure can race with the earlier flag snapshot. Done
                # is published only after its final flags; check them again.
                if overflow.is_set():
                    raise ValueError('Inventory output limit exceeded')
                if read_error.is_set():
                    raise ValueError('Inventory pipe read failed')
                if child.returncode != 0:
                    raise ValueError('Inventory query failed')
                try:
                    empty = child.tree_empty()
                except Exception:
                    raise ValueError('Inventory completion readback failed') from None
                if empty:
                    captured = bytes(output)
                    # Native process/job readback and scheduling can consume
                    # the remaining budget. Never accept a late result.
                    if time.monotonic() >= deadline:
                        raise ValueError('Inventory deadline exceeded')
                    return captured
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise ValueError('Inventory deadline exceeded')
            changed.wait(min(remaining, 0.02))
            changed.clear()
    finally:
        # One fixed cleanup deadline; no repeated kill/retry loop. A descendant
        # retaining a pipe cannot turn direct-child exit into successful capture.
        cleanup_deadline = time.monotonic() + 2
        uncertain = False
        try:
            if child.poll() is None or not child.tree_empty():
                child.kill()
            child.wait(timeout=max(0, cleanup_deadline - time.monotonic()))
        except Exception:
            # Unexpected native-wrapper errors also leave cleanup uncertain.
            uncertain = True
        # Always attempt release of the noninherited kill-on-close job once,
        # even if termination/wait/readback failed. Do not retry an uncertain close.
        try:
            child.close(timeout=0 if uncertain else max(0, cleanup_deadline - time.monotonic()))
        except Exception:
            uncertain = True
        for reader in readers:
            try:
                reader.join(timeout=max(0, cleanup_deadline - time.monotonic()))
                if reader.is_alive():
                    uncertain = True
            except Exception:
                # Keep checking the other reader; never cross-close its pipe.
                uncertain = True
        # Do not close a pipe from this thread while a reader is blocked on it.
        for index, pipe in enumerate((child.stdout, child.stderr)):
            if index >= len(readers):
                try:
                    pipe.close()
                except Exception:
                    # Unowned pipe closure is best-effort for every pipe. A
                    # close error must not skip the other pipe or expose raw
                    # diagnostics; uncertainty still denies the capture.
                    uncertain = True
        # A native operation can return after its requested wait limit.
        # Reject the result even if it eventually reports successful cleanup.
        if uncertain or time.monotonic() >= cleanup_deadline:
            raise ValueError('Inventory cleanup uncertain; collection remains blocked') from None

# Each query requests only the listed fields. No computer name, username,
# serial, UUID, device key, key protector, account, or network address is output.
POWERSHELL = r'''
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
function QueryLocal([string]$Namespace, [string]$Query, [string[]]$Fields) {
    try {
        $data = @(Get-CimInstance -Namespace $Namespace -Query $Query -OperationTimeoutSec 12 -ErrorAction Stop | Select-Object -First 257 -Property $Fields)
        if ($data.Count -gt 256) { throw 'Row limit' }
        $state = if ($data.Count -eq 0) { 'NO_ROWS_RETURNED' } else { 'OBSERVED' }
        return [ordered]@{status=$state; rows=$data}
    } catch { return [ordered]@{status='UNKNOWN_OR_DENIED'; rows=@()} }
}
function QueryMedia([string]$Query, [string[]]$Fields) {
    $group = QueryLocal 'root/Microsoft/Windows/Storage' $Query $Fields
    foreach ($row in $group.rows) {
        # Transient VPD83 equality only. Never output vendor text, SCSI name
        # strings or hashes of identifiers. Python removes both fields before
        # publication. This changed method still requires exact review/approval.
        if (($row.UniqueIdFormat -notin @(2,3)) -or
            ($row.UniqueId -isnot [string]) -or
            ($row.UniqueId -cnotmatch '^(?:[0-9A-Fa-f]{16}|[0-9A-Fa-f]{32})$')) {
            $row.UniqueId = $null
            $row.UniqueIdFormat = $null
        }
    }
    return $group
}
function ReadStorageTopology {
    $topology = [ordered]@{}
    $topology.fixed_volumes = QueryLocal 'root/cimv2' 'SELECT DeviceID,Size,FreeSpace,FileSystem FROM Win32_LogicalDisk WHERE DriveType=3' @('DeviceID','Size','FreeSpace','FileSystem')
    $topology.physical_media = QueryMedia 'SELECT MediaType,BusType,Size,SpindleSpeed,IsPartial,UniqueId,UniqueIdFormat FROM MSFT_PhysicalDisk' @('MediaType','BusType','Size','SpindleSpeed','IsPartial','UniqueId','UniqueIdFormat')
    $topology.partitions = QueryLocal 'root/Microsoft/Windows/Storage' 'SELECT DriveLetter,DiskNumber FROM MSFT_Partition' @('DriveLetter','DiskNumber')
    $topology.disks = QueryMedia 'SELECT Number,BusType,Size,IsBoot,IsSystem,UniqueId,UniqueIdFormat FROM MSFT_Disk' @('Number','BusType','Size','IsBoot','IsSystem','UniqueId','UniqueIdFormat')
    return $topology
}
function ReadRegistry([string]$Path, [string]$Name) {
    try {
        $v = Get-ItemPropertyValue -LiteralPath $Path -Name $Name -ErrorAction Stop
        if ($null -eq $v) { return [ordered]@{status='UNKNOWN'; value=$null} }
        return [ordered]@{status='OBSERVED'; value=$v}
    } catch { return [ordered]@{status='UNKNOWN_OR_DENIED'; value=$null} }
}
$r = [ordered]@{}
$r.windows = QueryLocal 'root/cimv2' 'SELECT Caption,Version,BuildNumber,OSArchitecture,OperatingSystemSKU,SystemDrive,FreePhysicalMemory FROM Win32_OperatingSystem' @('Caption','Version','BuildNumber','OSArchitecture','OperatingSystemSKU','SystemDrive','FreePhysicalMemory')
$r.edition_id = ReadRegistry 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' 'EditionID'
$r.display_version = ReadRegistry 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' 'DisplayVersion'
$r.update_build_revision = ReadRegistry 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' 'UBR'
$r.system = QueryLocal 'root/cimv2' 'SELECT Manufacturer,Model,TotalPhysicalMemory,HypervisorPresent,NumberOfLogicalProcessors FROM Win32_ComputerSystem' @('Manufacturer','Model','TotalPhysicalMemory','HypervisorPresent','NumberOfLogicalProcessors')
$r.cpu = QueryLocal 'root/cimv2' 'SELECT Name,Architecture,NumberOfCores,NumberOfLogicalProcessors,MaxClockSpeed,VirtualizationFirmwareEnabled,SecondLevelAddressTranslationExtensions,VMMonitorModeExtensions FROM Win32_Processor' @('Name','Architecture','NumberOfCores','NumberOfLogicalProcessors','MaxClockSpeed','VirtualizationFirmwareEnabled','SecondLevelAddressTranslationExtensions','VMMonitorModeExtensions')
$r.gpu = QueryLocal 'root/cimv2' 'SELECT Name,DriverVersion,AdapterRAM FROM Win32_VideoController' @('Name','DriverVersion','AdapterRAM')
# Proposed expanded method: two bounded, separately acquired storage snapshots.
$firstTopology = ReadStorageTopology
foreach ($name in $firstTopology.Keys) { $r[$name] = $firstTopology[$name] }
$r.media_recheck = ReadStorageTopology
# ProtectionStatus is not encryption percentage. Do not read key protectors or
# invoke encryption management methods. Unknown/suspended is not proof of encryption.
$r.encryption_protection = QueryLocal 'root/CIMV2/Security/MicrosoftVolumeEncryption' 'SELECT DriveLetter,ProtectionStatus FROM Win32_EncryptableVolume' @('DriveLetter','ProtectionStatus')
$r.encryption_conversion = QueryLocal 'root/CIMV2/Security/MicrosoftVolumeEncryption' 'SELECT DriveLetter,ConversionStatus FROM Win32_EncryptableVolume' @('DriveLetter','ConversionStatus')
$r.firmware = QueryLocal 'root/cimv2' 'SELECT Manufacturer,SMBIOSBIOSVersion FROM Win32_BIOS' @('Manufacturer','SMBIOSBIOSVersion')
$r.firmware_type_registry = ReadRegistry 'HKLM:\SYSTEM\CurrentControlSet\Control' 'PEFirmwareType'
$r.secure_boot = ReadRegistry 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State' 'UEFISecureBootEnabled'
$r.tpm_capability = QueryLocal 'root/CIMV2/Security/MicrosoftTpm' 'SELECT SpecVersion,IsEnabled_InitialValue,IsActivated_InitialValue FROM Win32_Tpm' @('SpecVersion','IsEnabled_InitialValue','IsActivated_InitialValue')
$r.device_guard = QueryLocal 'root/Microsoft/Windows/DeviceGuard' 'SELECT VirtualizationBasedSecurityStatus,AvailableSecurityProperties,RequiredSecurityProperties,SecurityServicesConfigured,SecurityServicesRunning FROM Win32_DeviceGuard' @('VirtualizationBasedSecurityStatus','AvailableSecurityProperties','RequiredSecurityProperties','SecurityServicesConfigured','SecurityServicesRunning')
$r.optional_features = QueryLocal 'root/cimv2' "SELECT Name,InstallState FROM Win32_OptionalFeature WHERE Name='Microsoft-Hyper-V-All' OR Name='Microsoft-Hyper-V-Hypervisor' OR Name='VirtualMachinePlatform' OR Name='HypervisorPlatform' OR Name='Microsoft-Windows-Subsystem-Linux' OR Name='Containers-DisposableClientVM' OR Name='Containers'" @('Name','InstallState')
$r.battery_sensor = QueryLocal 'root/cimv2' 'SELECT BatteryStatus FROM Win32_Battery' @('BatteryStatus')
# Existence/availability only. No temperature sampling or workload.
$r.acpi_thermal_sensor = QueryLocal 'root/wmi' 'SELECT Active FROM MSAcpi_ThermalZoneTemperature' @('Active')
try {
    $p = '__TRUSTED_POWERCFG__'
    $buffer = New-Object System.Text.StringBuilder
    $lineCount = 0
    & $p /a 2>$null | ForEach-Object {
        $lineCount++
        if ($lineCount -gt 256 -or $buffer.Length + $_.Length + 2 -gt 16384) { throw 'Sleep output limit' }
        [void]$buffer.AppendLine($_)
    }
    $text = $buffer.ToString()
    $code = $LASTEXITCODE
    if ($code -eq 0 -and $text.Length -gt 0 -and $text.Length -le 16384) {
        $r.sleep = [ordered]@{status='OBSERVED'; exit_code=$code; output=$text.Trim()}
    } else { $r.sleep = [ordered]@{status='UNKNOWN_OR_DENIED'; exit_code=$code; output=$null} }
} catch { $r.sleep = [ordered]@{status='UNKNOWN_OR_DENIED'; exit_code=$null; output=$null} }
$r | ConvertTo-Json -Depth 8 -Compress
'''

EXPECTED = {
    'windows': {'Caption','Version','BuildNumber','OSArchitecture','OperatingSystemSKU','SystemDrive','FreePhysicalMemory'},
    'system': {'Manufacturer','Model','TotalPhysicalMemory','HypervisorPresent','NumberOfLogicalProcessors'},
    'cpu': {'Name','Architecture','NumberOfCores','NumberOfLogicalProcessors','MaxClockSpeed','VirtualizationFirmwareEnabled','SecondLevelAddressTranslationExtensions','VMMonitorModeExtensions'},
    'gpu': {'Name','DriverVersion','AdapterRAM'},
    'fixed_volumes': {'DeviceID','Size','FreeSpace','FileSystem'},
    'physical_media': {'MediaType','BusType','Size','SpindleSpeed','IsPartial'},
    'partitions': {'DriveLetter','DiskNumber'},
    'disks': {'Number','BusType','Size','IsBoot','IsSystem'},
    'encryption_protection': {'DriveLetter','ProtectionStatus'},
    'encryption_conversion': {'DriveLetter','ConversionStatus'},
    'firmware': {'Manufacturer','SMBIOSBIOSVersion'},
    'tpm_capability': {'SpecVersion','IsEnabled_InitialValue','IsActivated_InitialValue'},
    'device_guard': {'VirtualizationBasedSecurityStatus','AvailableSecurityProperties','RequiredSecurityProperties','SecurityServicesConfigured','SecurityServicesRunning'},
    'optional_features': {'Name','InstallState'},
    'battery_sensor': {'BatteryStatus'},
    'acpi_thermal_sensor': {'Active'},
}
RECHECK_GROUPS = {'fixed_volumes','physical_media','partitions','disks'}
REGISTRY = {'edition_id','display_version','update_build_revision','firmware_type_registry','secure_boot'}
TRANSIENT = {'disks': {'UniqueId','UniqueIdFormat'}, 'physical_media': {'UniqueId','UniqueIdFormat'}}

def sha(data):
    return hashlib.sha256(data).hexdigest()

def utc(s):
    if not isinstance(s, str) or not re.fullmatch(r'\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,6})?(?:Z|\+00:00)', s):
        raise ValueError('Explicit UTC timestamp required')
    return dt.datetime.fromisoformat(s.replace('Z','+00:00'))

def strict_json(raw):
    def pairs(items):
        result = {}
        for key, value in items:
            if key in result:
                raise ValueError('Duplicate JSON key')
            result[key] = value
        return result
    def invalid(_):
        raise ValueError('Nonfinite JSON number')
    # Control/observation contracts contain integers only: fractions and exponent
    # forms have no legitimate fields and cannot become nonfinite by overflow.
    if isinstance(raw, str):
        raw = raw.encode('utf-8', errors='strict')
    if not isinstance(raw, bytes) or len(raw) > MAX_RESULT_BYTES:
        raise ValueError('JSON size limit')
    try:
        value = json.loads(raw.decode('utf-8', errors='strict'), object_pairs_hook=pairs,
                           parse_constant=invalid, parse_float=invalid)
    except RecursionError as exc:
        raise ValueError('JSON nesting limit') from exc
    pending = [(value, 0)]
    while pending:
        item, depth = pending.pop()
        if depth > 32:
            raise ValueError('JSON nesting limit')
        if isinstance(item, str):
            item.encode('utf-8', errors='strict')  # Reject escaped lone surrogates too.
        elif isinstance(item, dict):
            pending.extend((part, depth + 1) for pair in item.items() for part in pair)
        elif isinstance(item, list):
            pending.extend((part, depth + 1) for part in item)
    return value

def os_system_directory():
    # GetSystemDirectoryW reads Windows' own location; never trust SystemRoot,
    # WINDIR, PATH or a current-directory executable. No inventory is queried.
    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    getdir = kernel.GetSystemDirectoryW
    getdir.argtypes = [ctypes.c_wchar_p, ctypes.c_uint]
    getdir.restype = ctypes.c_uint
    buf = ctypes.create_unicode_buffer(32768)
    length = getdir(buf, len(buf))
    if not 0 < length < len(buf):
        raise ValueError('Trusted system directory unavailable')
    return Path(buf.value)

def trusted_system_paths():
    directory = fixed_nonreparse(os_system_directory())
    ps = fixed_nonreparse(directory / 'WindowsPowerShell' / 'v1.0' / 'powershell.exe')
    power = fixed_nonreparse(directory / 'powercfg.exe')
    if not ps.is_file() or not power.is_file():
        raise ValueError('Built-in system executable unavailable')
    return ps, power

def os_local_appdata_paths():
    # Resolve the current user's known folder through the OS, not inherited
    # LOCALAPPDATA. Request paths only (no creation or network existence check).
    # Both current and default path are needed to reject explicit redirection.
    ole = ctypes.WinDLL('ole32', use_last_error=True)
    shell = ctypes.WinDLL('shell32', use_last_error=True)
    initialize = ole.CoInitializeEx
    initialize.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
    initialize.restype = ctypes.c_int32
    uninitialize = ole.CoUninitialize
    uninitialize.argtypes = []
    uninitialize.restype = None
    free = ole.CoTaskMemFree
    free.argtypes = [ctypes.c_void_p]
    free.restype = None
    get = shell.SHGetKnownFolderPath
    get.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_void_p,
                    ctypes.POINTER(ctypes.c_void_p)]
    get.restype = ctypes.c_int32
    folder = (ctypes.c_ubyte * 16).from_buffer_copy(
        uuid.UUID('f1b32785-6fba-4fcf-9d55-7b8e7f157091').bytes_le)
    if initialize(None, 2) not in (0, 1):  # STA; fail closed on incompatible COM state.
        raise ValueError('Local app-data resolution unavailable')
    try:
        paths = []
        for flags in (0x4000, 0x4400):  # DONT_VERIFY, then DEFAULT_PATH | DONT_VERIFY.
            pointer = ctypes.c_void_p()
            try:
                if get(ctypes.byref(folder), flags, None, ctypes.byref(pointer)) != 0 or not pointer.value:
                    raise ValueError('Local app-data resolution unavailable')
                paths.append(ctypes.wstring_at(pointer.value))
            finally:
                if pointer.value:
                    free(pointer)
        return tuple(paths)
    finally:
        uninitialize()


def trusted_local_appdata():
    try:
        current, default = os_local_appdata_paths()
    except (AttributeError, OSError) as exc:
        raise ValueError('Local app-data resolution unavailable') from exc
    # Validate the original spelling before any path normalization or filesystem
    # access. Explicit redirection, UNC, drive-relative and device paths fail.
    if (type(current) is not str or type(default) is not str or current != default
            or not re.fullmatch(r'[A-Za-z]:\\[^\\]+(?:\\[^\\]+)*', current)
            or any(part in ('.', '..') or part.endswith((' ', '.'))
                   or any(ord(ch) < 32 or ch in ':*?"<>|/' for ch in part)
                   for part in current[3:].split('\\'))):
        raise ValueError('Local app-data path is redirected or invalid')
    base = fixed_nonreparse(Path(current))
    if not base.is_dir():
        raise ValueError('Local app-data directory unavailable')
    return base

def require_protected_admission():
    # There is deliberately no JSON flag, environment override or CLI bypass.
    # A future reviewed adapter must verify fresh protected authority and exact
    # method/owner/designation bindings before replacing this unconditional stop.
    raise ValueError('Offline proposal: protected admission adapter not qualified')

class PublicationCleanupUncertain(ValueError):
    """A final or quarantine name may survive; never assume no publication."""


def publish_report(out, raw, *, before_link=None):
    # Same-directory temporary inode: complete+flush before atomic, no-replace
    # hard-link publication. Unsupported filesystems fail closed, no fallback.
    # Interruption can leave quarantine alone or both names. Neither situation
    # is automatic authority to recover, delete, or repeat collection.
    fd, pending = tempfile.mkstemp(prefix='.pending-', suffix='.quarantine', dir=out.parent)
    try:
        with os.fdopen(fd, 'w+b') as stream:
            if stream.write(raw) != len(raw):
                raise ValueError('Incomplete inventory staging write')
            stream.flush()
            os.fsync(stream.fileno())
            if os.fstat(stream.fileno()).st_size != len(raw):
                raise ValueError('Incomplete inventory staging write')
            # Size alone cannot detect same-length corruption. Read bounded
            # bytes from the original descriptor, not a reopened pathname.
            stream.seek(0)
            if stream.read(len(raw) + 1) != raw:
                raise ValueError('Inventory staging readback mismatch')
        if before_link is not None:
            before_link()
        os.link(pending, out)
    finally:
        try:
            os.unlink(pending)
        except OSError:
            # A successful hard link is not rolled back by a failed unlink.
            # Preserve both possible names and report uncertainty, not generic
            # failure that might invite a second inventory. No raw path/error.
            raise PublicationCleanupUncertain(
                'Publication cleanup uncertain; preserve final/quarantine files, reconcile independently; do not rerun.'
            ) from None

def fixed_nonreparse(path, allow_missing_leaf=False):
    # Refuse UNC, mapped/network/removable drives and any reparse point in the
    # exact path. Inspect directory metadata only, never enumerate user files.
    p=Path(os.path.abspath(path))
    if len(p.drive)!=2 or p.drive[1]!=':' or ctypes.windll.kernel32.GetDriveTypeW(str(p.anchor))!=3:
        raise ValueError('Fixed local drive required')
    chain=list(reversed(p.parents))+[p]
    for part in chain:
        try: st=part.lstat()
        except FileNotFoundError:
            if allow_missing_leaf and part==p: continue
            raise
        if getattr(st,'st_file_attributes',0) & getattr(stat,'FILE_ATTRIBUTE_REPARSE_POINT',1024):
            raise ValueError('Reparse path refused')
    return p

def load_local(name, limit=262144):
    p = fixed_nonreparse(HERE / name)
    if p.is_symlink() or not p.is_file() or p.stat().st_size > limit:
        raise ValueError('Required local control file missing or invalid: ' + name)
    with p.open('rb') as stream:
        raw = stream.read(limit + 1)
    if len(raw) > limit:
        raise ValueError('Control file size limit')
    return strict_json(raw), sha(raw)

# Free-form firmware/vendor/model/device labels can contain personal identifiers.
# Keep their required field slots, but do not export the underlying strings.
REDACT = {'Caption', 'Manufacturer', 'Model', 'SMBIOSBIOSVersion'}
BOOLS = {'HypervisorPresent', 'VirtualizationFirmwareEnabled',
         'SecondLevelAddressTranslationExtensions', 'VMMonitorModeExtensions',
         'IsBoot', 'IsSystem', 'IsPartial', 'IsEnabled_InitialValue', 'IsActivated_InitialValue', 'Active'}
ARRAY_ENUMS = {'AvailableSecurityProperties', 'RequiredSecurityProperties',
               'SecurityServicesConfigured', 'SecurityServicesRunning'}
ENUMS = {'Architecture': set(range(15)), 'MediaType': {0, 3, 4, 5},
         'BusType': set(range(21)), 'ProtectionStatus': {0, 1, 2},
         'ConversionStatus': set(range(6)), 'VirtualizationBasedSecurityStatus': {0, 1, 2},
         'InstallState': {1, 2, 3, 4}, 'BatteryStatus': set(range(1, 12)),
         'secure_boot': {0, 1}, 'firmware_type_registry': {0, 1, 2}}
TEXT_ENUMS = {'OSArchitecture': {'32-bit', '64-bit', 'ARM64'},
              'FileSystem': {'NTFS', 'ReFS', 'FAT', 'FAT32', 'exFAT', 'RAW'},
              'edition_id': {'Core', 'CoreN', 'CoreSingleLanguage', 'Professional',
                             'ProfessionalN', 'ProfessionalEducation', 'ProfessionalWorkstation',
                             'Enterprise', 'EnterpriseS', 'Education', 'IoTEnterprise', 'ServerStandard',
                             'ServerDatacenter'},
              'Name': {'Microsoft-Hyper-V-All', 'Microsoft-Hyper-V-Hypervisor',
                       'VirtualMachinePlatform', 'HypervisorPlatform',
                       'Microsoft-Windows-Subsystem-Linux', 'Containers-DisposableClientVM', 'Containers'}}
PATTERNS = {'Version': r'\d{1,5}(?:\.\d{1,5}){1,3}',
            'DriverVersion': r'\d{1,5}(?:\.\d{1,5}){1,3}',
            'BuildNumber': r'\d{1,6}', 'display_version': r'(?:\d{2}H[12]|\d{4})',
            'SpecVersion': r'\d{1,2}\.\d{1,2}(?:, ?\d{1,3}){0,2}',
            'SystemDrive': r'[A-Z]:', 'DeviceID': r'[A-Z]:', 'DriveLetter': r'[A-Z]:?'}

def field_value(group, field, value):
    if value is None:
        return None
    if field in REDACT or (field == 'Name' and group != 'optional_features'):
        if type(value) is not str:
            raise ValueError('Invalid text type')
        return None
    if field in BOOLS:
        if type(value) is not bool:
            raise ValueError('Invalid boolean type')
        return value
    if field in ARRAY_ENUMS:
        if type(value) is not list or len(value) > 32 or any(type(x) is not int or not 0 <= x <= 32 for x in value):
            raise ValueError('Invalid security enumeration')
        return value
    if field in TEXT_ENUMS or field in PATTERNS:
        if type(value) is not str or len(value) > 128:
            raise ValueError('Invalid text type or bound')
        if field in TEXT_ENUMS:
            return value if value in TEXT_ENUMS[field] else None
        return value if re.fullmatch(PATTERNS[field], value) else None
    if type(value) is not int or not 0 <= value <= (1 << 63) - 1:
        raise ValueError('Invalid integer type or bound')
    if field in ENUMS and value not in ENUMS[field]:
        raise ValueError('Invalid enumeration')
    return value

def normalized_sleep(v):
    if not isinstance(v, dict) or set(v) != {'status','exit_code','output'}:
        raise ValueError('Invalid sleep fields')
    if v['status'] not in ('OBSERVED','UNKNOWN_OR_DENIED') or not (v['exit_code'] is None or type(v['exit_code']) is int):
        raise ValueError('Invalid sleep state')
    unknown = {'status': 'UNKNOWN', 'states': None}
    if v['status'] != 'OBSERVED':
        if v['output'] is not None:
            raise ValueError('Unexpected failed-command output')
        return unknown
    if v['exit_code'] != 0 or type(v['output']) is not str or not 0 < len(v['output']) <= 16384:
        raise ValueError('Invalid sleep output')
    # Exact English headers only. Localized or unfamiliar layouts stay UNKNOWN.
    # Never persist raw text or driver/reason strings from the unavailable block.
    lines = v['output'].strip().splitlines()
    available = 'The following sleep states are available on this system:'
    unavailable = 'The following sleep states are not available on this system:'
    if not lines or lines[0].strip() != available:
        return unknown
    names = {'Standby (S1)': 'S1', 'Standby (S2)': 'S2', 'Standby (S3)': 'S3',
             'Standby (S0 Low Power Idle) Network Connected': 'S0_NETWORK_CONNECTED',
             'Standby (S0 Low Power Idle) Network Disconnected': 'S0_NETWORK_DISCONNECTED',
             'Hibernate': 'HIBERNATE', 'Hybrid Sleep': 'HYBRID_SLEEP', 'Fast Startup': 'FAST_STARTUP'}
    states = []
    denied = set()
    boundary_seen = False
    reason_seen = False
    # The generic S0 name is used in the unavailable block. It conflicts
    # with either available network variant, but is not a new public state.
    denied_names = {**names, 'Standby (S0 Low Power Idle)': 'S0_GENERIC'}
    for raw in lines[1:]:
        line = raw.strip()
        if not line:
            continue
        if line == unavailable:
            if boundary_seen or not states or raw != unavailable:
                return unknown
            boundary_seen = True
            continue
        if line == available:
            return unknown
        # Accept only the documented English indented layout; reason text
        # is inspected structurally, never returned or stored.
        if raw.startswith('        '):
            if not boundary_seen or not denied or line in denied_names:
                return unknown
            reason_seen = True
            continue
        if not raw.startswith('    ') or raw[4:] != raw[4:].lstrip():
            return unknown
        if not boundary_seen:
            if line not in names or names[line] in states:
                return unknown
            states.append(names[line])
            continue
        if line not in denied_names or (denied and not reason_seen):
            return unknown
        state = denied_names[line]
        if state in states or state in denied:
            return unknown
        if state == 'S0_GENERIC' and any(x.startswith('S0_') for x in (*states, *denied)):
            return unknown
        if state.startswith('S0_') and 'S0_GENERIC' in denied:
            return unknown
        denied.add(state)
        reason_seen = False
    if not states or not boundary_seen or not denied or not reason_seen:
        return unknown
    return {'status': 'OBSERVED', 'states': states}

def check_group(key, v, *, exact_transient=False):
    fields = EXPECTED[key]
    if not isinstance(v, dict) or set(v) != {'status','rows'} or type(v['rows']) is not list or len(v['rows']) > 256:
        raise ValueError('Invalid group')
    if v['status'] not in ('OBSERVED','NO_ROWS_RETURNED','UNKNOWN_OR_DENIED') or (v['status'] == 'OBSERVED') != bool(v['rows']):
        raise ValueError('Invalid observation state')
    rows = []
    for row in v['rows']:
        if not isinstance(row, dict) or set(row) not in (fields, fields | TRANSIENT.get(key, set())):
            raise ValueError('Unexpected fields')
        if exact_transient and set(row) != fields | TRANSIENT.get(key, set()):
            raise ValueError('Missing exact transient projection')
        if key in TRANSIENT and set(row) != fields:
            identity, kind = row['UniqueId'], row['UniqueIdFormat']
            if (identity is not None and (type(identity) is not str or len(identity) > 4096)) or (kind is not None and (type(kind) is not int or not 0 <= kind <= 255)):
                raise ValueError('Invalid transient media identity')
        rows.append({field: field_value(key, field, row[field]) for field in sorted(fields)})
    values = [value for row in rows for value in row.values()]
    state = v['status']
    if values and all(value is None for value in values):
        state = 'UNKNOWN'
    elif any(value is None for value in values):
        state = 'PARTIAL'
    return {'status': state, 'rows': rows}


def check_observations(d):
    if not isinstance(d, dict) or set(d) != set(EXPECTED) | REGISTRY | {'sleep'}:
        raise ValueError('Unexpected observation groups')
    output = {key: check_group(key, d[key]) for key in EXPECTED}
    for key in REGISTRY:
        v = d[key]
        if not isinstance(v, dict) or set(v) != {'status','value'} or v['status'] not in ('OBSERVED','UNKNOWN','UNKNOWN_OR_DENIED') or (v['status']=='OBSERVED') != (v['value'] is not None):
            raise ValueError('Invalid registry observation')
        value = field_value('registry', key, v['value'])
        output[key] = {'status': v['status'] if value is not None else ('UNKNOWN' if v['status']=='OBSERVED' else v['status']), 'value': value}
    output['sleep'] = normalized_sleep(d['sleep'])
    return output

def volume_media(d):
    return load_support('media').volume_media(d)


def check_capture(capture, media_module):
    """Validate both bounded projections; retain only public primary fields and summaries."""
    if type(capture) is not dict or set(capture) != set(EXPECTED) | REGISTRY | {'sleep','media_recheck'}:
        raise ValueError('Unexpected capture groups')
    repeated = capture['media_recheck']
    if type(repeated) is not dict or set(repeated) != RECHECK_GROUPS:
        raise ValueError('Unexpected storage recheck groups')
    primary = {key: value for key, value in capture.items() if key != 'media_recheck'}
    # Check the exact queried shapes on both snapshots before association. A
    # denied provider returns an empty group; unknown values do not become proof.
    canonical = True
    for key in RECHECK_GROUPS:
        for snapshot in (primary, repeated):
            checked = check_group(key, snapshot[key], exact_transient=True)
            # The media helper must not promote a value the public validator
            # considers unknown (for example an invalid volume identifier).
            for raw, normalized in zip(snapshot[key]['rows'], checked['rows']):
                if any(raw[field] != normalized[field] for field in EXPECTED[key]):
                    canonical = False
                if key == 'fixed_volumes' and normalized['FileSystem'] is None:
                    canonical = False
    public = check_observations(primary)
    if not canonical:
        return public, media_module.volume_media(public)
    return public, media_module.volume_media(primary, repeated)

def validate_preflight(method, method_hash, record, now, script_hash):
    method_keys = {'schema','status','host_designation','nonce','accepted_c9_sha256',
                   'effective_graph_sha256','accepted_baseline_archive_sha256','collector_sha256',
                   'valid_from_utc','expires_utc','local_output_filename','local_output_directory',
                   'collection_authorized','authority_status','allowed_cim_output_fields',
                   'allowed_registry_output_groups','other_methods','allowed_local_writes',
                   'constraints','command_after_approval','pre_run_record','support_sha256','transient_cim_fields',
                   'repeated_cim_groups'}
    record_keys = {'schema','status','host_designation','accepted_c9_sha256','method_sha256',
                   'collector_sha256','nonce','local_output_filename','external_transmission_authorized',
                   'phase13_authorized','review_record_sha256','owner_exact_method_approval_record_sha256',
                   'protected_recording_reference_sha256','independent_method_review',
                   'owner_exact_method_approval','issued_utc','expires_utc'}
    if type(method) is not dict or set(method) != method_keys or type(record) is not dict or set(record) != record_keys:
        raise ValueError('Exact control schemas required')
    if type(method['schema']) is not int or type(record['schema']) is not int:
        raise ValueError('Integer schema required')
    for value in (method_hash, script_hash, method['accepted_c9_sha256'], method['effective_graph_sha256'], method['accepted_baseline_archive_sha256'], method['collector_sha256']):
        if type(value) is not str or not re.fullmatch('[0-9a-f]{64}', value) or value == '0' * 64:
            raise ValueError('Invalid digest')
    if (method['effective_graph_sha256'] != EFFECTIVE_GRAPH
            or method['accepted_baseline_archive_sha256'] != ACCEPTED_BASELINE_ARCHIVE):
        raise ValueError('Accepted baseline binding mismatch')
    if type(method['nonce']) is not str or not re.fullmatch('[0-9a-f]{32}', method['nonce']):
        raise ValueError('Invalid nonce')
    if method['local_output_filename'] != 'DAKZO-F00-' + method['nonce'] + '.json' or method['local_output_directory'] != r'%LOCALAPPDATA%\DAKZO-F00-Inventory':
        raise ValueError('Invalid output binding')
    if method['allowed_cim_output_fields'] != {k: sorted(v) for k,v in EXPECTED.items()} or method['allowed_registry_output_groups'] != sorted(REGISTRY):
        raise ValueError('Observation allowlist mismatch')
    if method['transient_cim_fields'] != {k: sorted(v) for k,v in TRANSIENT.items()}:
        raise ValueError('Transient observation allowlist mismatch')
    if method['repeated_cim_groups'] != sorted(RECHECK_GROUPS):
        raise ValueError('Repeated observation allowlist mismatch')
    support = method['support_sha256']
    if type(support) is not dict or set(support) != {'media','windows_job'} or any(type(v) is not str or not re.fullmatch('[0-9a-f]{64}', v) or v == '0' * 64 for v in support.values()):
        raise ValueError('Exact support component digests required')
    if method['status'] != 'PROPOSED_METHOD_PENDING_INDEPENDENT_REVIEW':
        raise ValueError('Unexpected method state')
    for key in ('authority_status','command_after_approval','pre_run_record'):
        if type(method[key]) is not str or not 0 < len(method[key]) <= 4096:
            raise ValueError('Invalid method text')
    for key in ('other_methods','allowed_local_writes','constraints'):
        if type(method[key]) is not list or not 0 < len(method[key]) <= 64 or any(type(x) is not str or not 0 < len(x) <= 4096 for x in method[key]):
            raise ValueError('Invalid method list')
    if method.get('schema')!=1 or method.get('host_designation')!=HOST or method.get('accepted_c9_sha256')!=C9 or method.get('collector_sha256')!=script_hash or method.get('collection_authorized') is not False:
        raise ValueError('Method identity mismatch')
    if not utc(method['valid_from_utc']) <= now < utc(method['expires_utc']):
        raise ValueError('Method expired or not yet valid')
    expected={
        'schema':1, 'status':'REVIEWED_AND_OWNER_APPROVED_FOR_LOCAL_F00_ONLY',
        'host_designation':HOST, 'accepted_c9_sha256':C9, 'method_sha256':method_hash,
        'collector_sha256':script_hash, 'nonce':method['nonce'],
        'local_output_filename':method['local_output_filename'],
        'external_transmission_authorized':False,
        'phase13_authorized':False,
    }
    if any(type(record[k]) is not type(v) or record[k]!=v for k,v in expected.items()):
        raise ValueError('Exact reviewed method approval record is missing or mismatched')
    for key in ('review_record_sha256','owner_exact_method_approval_record_sha256','protected_recording_reference_sha256'):
        val=record.get(key,'')
        if not isinstance(val,str) or len(val)!=64 or any(c not in '0123456789abcdef' for c in val) or val=='0'*64:
            raise ValueError('Missing approval reference: '+key)
    if record.get('independent_method_review')!='PASS' or record.get('owner_exact_method_approval') is not True:
        raise ValueError('Independent method review or exact approval not recorded')
    if not utc(method['valid_from_utc']) <= utc(record['issued_utc']) <= now < utc(record['expires_utc']) <= utc(method['expires_utc']):
        raise ValueError('Approval expired or not yet valid')
    # This is a local accident guard, NOT a signature/witness verifier. Issuance
    # and verification of the protected records must happen separately.

def local_window_check(method, record, started, started_tick, *, wall_clock=None, monotonic=None):
    # Local accident guard only, after structural preflight. Use both clocks:
    # an observed backward wall-clock change or expiry on either clock stops.
    # No trusted clock, revocation check, protected lease or authority is supplied.
    wall_clock = wall_clock or (lambda: dt.datetime.now(UTC))
    monotonic = monotonic or time.monotonic
    expiry = min(utc(method['expires_utc']), utc(record['expires_utc']))
    budget = (expiry - started).total_seconds()
    last_wall, last_tick = started, started_tick

    def check():
        nonlocal last_wall, last_tick
        wall = wall_clock()
        tick = monotonic()
        if (not math.isfinite(started_tick) or not math.isfinite(tick)
                or tick < last_tick or wall < last_wall or wall >= expiry
                or tick - started_tick >= budget):
            raise ValueError('Local inventory time window expired or inconsistent')
        last_wall, last_tick = wall, tick
        return wall
    return check

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--run-reviewed-inventory',action='store_true')
    args=parser.parse_args()
    if not args.run_reviewed_inventory:
        print('PREPARATION ONLY: no hardware queries performed. Independent method review and exact owner approval required.')
        return 0
    require_protected_admission()
    if sys.platform != 'win32':
        raise ValueError('This collector is restricted to Windows')
    method, mh=load_local('F00_METHOD.json')
    record,rh=load_local('F00_PRE_RUN_RECORD.json')
    started_tick=time.monotonic()
    now=dt.datetime.now(UTC)
    script_hash=sha(Path(__file__).read_bytes())
    validate_preflight(method,mh,record,now,script_hash)
    check_window=local_window_check(method,record,now,started_tick)
    # Preparation for a future protected adapter, not authority: method hash
    # commits the exact helper digests. Check and execute each byte buffer once.
    job_module = load_support('windows_job', method['support_sha256']['windows_job'])
    media_module = load_support('media', method['support_sha256']['media'])
    filename=method['local_output_filename']
    if filename != 'DAKZO-F00-'+method['nonce']+'.json' or Path(filename).name != filename:
        raise ValueError('Output filename mismatch')
    # Resolve the current user's unredirected known folder; no environment fallback.
    # This is not proof of unsynced storage or protected ACL/handle custody.
    base=trusted_local_appdata()
    directory=fixed_nonreparse(base/'DAKZO-F00-Inventory',allow_missing_leaf=True)
    check_window()
    directory.mkdir(exist_ok=True)
    directory=fixed_nonreparse(directory)
    out=fixed_nonreparse(directory/filename,allow_missing_leaf=True)
    if out.exists() or out.is_symlink():
        raise ValueError('Output already exists; never overwrite an inventory')
    # Resolve only the known system PowerShell location; no PATH lookup or profiles.
    ps, power = trusted_system_paths()
    systemroot = power.parent.parent
    command = POWERSHELL.replace('__TRUSTED_POWERCFG__', str(power).replace("'", "''"))
    env={'SystemRoot':str(systemroot),'WINDIR':str(systemroot),'PATH':str(systemroot/'System32'),
         'PSModulePath':str(ps.parent/'Modules')}
    check_window()
    captured=bounded_query([str(ps),'-NoLogo','-NoProfile','-NonInteractive','-Command',command],env=env,cwd=str(power.parent),launcher=job_module.WindowsJobProcess)
    observations = strict_json(captured.decode('utf-8-sig'))
    data, associations = check_capture(observations, media_module)
    del captured, observations  # No raw identifiers in reports or diagnostics.
    check_window()
    # Windows GetFirmwareType is a read-only Kernel32 query. No firmware write.
    try:
        fw=ctypes.c_uint(0)
        ok=ctypes.windll.kernel32.GetFirmwareType(ctypes.byref(fw))
        firmware_api={'status':'OBSERVED' if ok and fw.value in (1,2) else 'UNKNOWN_OR_DENIED',
                      'value':fw.value if ok and fw.value in (1,2) else None}
    except (AttributeError,OSError): firmware_api={'status':'UNKNOWN_OR_DENIED','value':None}
    report={
      'schema':1,'status':'RAW_F00_INVENTORY_PENDING_INDEPENDENT_VERIFICATION',
      'host_designation':HOST,'nonce':method['nonce'],'accepted_c9_sha256':C9,
      'method_sha256':mh,'collector_sha256':script_hash,'pre_run_record_sha256':rh,
      'started_utc':now.isoformat(),'finished_utc':check_window().isoformat(),
      'observations':data,'firmware_type_api':firmware_api,'volume_media':associations,
      'limitations':[
        'Null, no rows or access denied is not proof of absence or support.',
        'Fixed-volume free space and physical media are distinct observations; no unsupported disk-to-media inference.',
        'Matching bounded storage snapshots are non-atomic observations, not hardware attestation or proof against transient topology changes.',
        'BitLocker protection and conversion status are independent observations; no key protector data collected.',
        'GetFirmwareType returns 1=BIOS, 2=UEFI; if unavailable or inconsistent, firmware type remains unverified.',
        'GPU AdapterRAM is reported metadata, not measured usable VRAM.',
        'Sensor availability is not thermal qualification; no load, sleep, reboot or virtualization test run.',
        'This unsigned report is raw evidence only; no gate or signed authority issued.'
      ],'F00':'PENDING_REVIEW','G02':'PENDING','phase13_authorized':False,'external_transmission_performed':False
    }
    raw=(json.dumps(report,ensure_ascii=False,indent=2,allow_nan=False)+'\n').encode('utf-8')
    check_window()
    publish_report(out, raw, before_link=check_window)
    print('Local report: %LOCALAPPDATA%\\DAKZO-F00-Inventory\\'+out.name)
    print('SHA256:',sha(raw))
    print('F00 pending independent verification. No transmission performed.')
    return 0

if __name__=='__main__':
    try:
        sys.exit(main())
    except PublicationCleanupUncertain:
        print('F00 publication/cleanup uncertain: final and/or quarantine files may exist. Preserve them for reviewed reconciliation; do not rerun or delete.',file=sys.stderr)
        sys.exit(1)
    except (ValueError,KeyError,OSError,subprocess.SubprocessError,UnicodeError):
        print('F00 stopped: missing approval, unavailable method, or invalid output. No raw diagnostics exported. Do not elevate or bypass protections.',file=sys.stderr)
        sys.exit(1)
