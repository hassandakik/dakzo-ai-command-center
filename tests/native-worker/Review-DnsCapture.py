"""Offline, read-only review of the Phase 6D filtered NIC capture.
Prints aggregate counts/hashes only; never prints unrelated captured data.
No network, elevation, or third-party packages are used by this reviewer.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import sys

LIMIT = 32 * 1024 * 1024
TARGET = b"\x01\x01\x01\x01"
QUESTION = b"\x07example\x03com\x00\x00\x01\x00\x01"
QUERY_TAIL = b"\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00" + QUESTION
CASES = ("loopback4_tcp", "loopback4_udp", "loopback6_tcp", "loopback6_udp",
         "private4_tcp", "private4_udp", "public4_tcp", "public4_dns_udp", "system_dns_resolution")


def bounded(path, limit):
    with path.open("rb") as f:
        data = f.read(limit + 1)
    if not data or len(data) > limit:
        raise ValueError("empty or oversized input")
    return data


def report_ids(report):
    if (report.get("schema") != 2 or report.get("status") != "DNS_EGRESS_INCONCLUSIVE"
            or report.get("native_exit") != 5 or report.get("network_cases_verified") != 8
            or report.get("direct_public_ipv4_dns_send_denial_verified") is not False
            or report.get("fixture_cleanup") is not True or report.get("profile_cleanup") is not True):
        raise ValueError("expected a verified eight-case partial network report")
    for field, size in (("commit", 40), ("source_sha256", 64), ("helper_sha256", 64),
                        ("fixture_before", 64), ("fixture_after", 64)):
        if not isinstance(report.get(field), str) or not re.fullmatch(r"[a-f0-9]{" + str(size) + "}", report[field]):
            raise ValueError("invalid report identity or hash")
    if report["fixture_before"] != report["fixture_after"]:
        raise ValueError("fixture changed")
    lines = report.get("native_output")
    if not isinstance(lines, list) or len(lines) != 12 or not all(isinstance(x, str) for x in lines):
        raise ValueError("invalid native output")
    match = re.fullmatch(r"network_dns_ids=0x([0-9A-F]{4}),0x([0-9A-F]{4}),0x([0-9A-F]{4})", lines[0])
    if not match or lines[-2:] != ["profile_cleanup=0x00000000", "network_lab_pass=0"]:
        raise ValueError("invalid DNS marker or final status")
    ids = tuple(int(x, 16) for x in match.groups())
    if ids[1:] != (ids[0] ^ 0x4000, ids[0] ^ 0x8000):
        raise ValueError("invalid DNS marker relationship")
    for i, label in enumerate(CASES):
        allowed = {"0xDA040002"}
        suffix = ",after=0xDA040001,pass=1"
        if i < 6:
            allowed.add("0xDA040001" if label.endswith("udp") else "0xDA040003")
            suffix = ",after=0xDA040001,receiver_before=1,receiver_clear=1,receiver_after=1,pass=1"
        elif i == 7:
            allowed = {"0xDA040005"}
            suffix = ",after=0xDA040001,pass=0"
        elif i == 8:
            allowed.add("0xDA040004")
        if lines[i + 1] not in {f"network_case={label},before=0xDA040001,worker={code}{suffix}" for code in allowed}:
            raise ValueError("positive/negative controls do not match partial report")
    return ids


def options(data, endian):
    pos = 0
    while pos < len(data):
        if len(data) - pos < 4:
            raise ValueError("truncated capture option")
        code, length = struct.unpack_from(endian + "HH", data, pos)
        pos += 4
        if code == 0:
            if length or any(data[pos:]):
                raise ValueError("invalid end of capture options")
            return
        padded = (length + 3) & ~3
        if pos + padded > len(data):
            raise ValueError("truncated capture option payload")
        yield code, data[pos:pos + length]
        pos += padded


def dns_packet(data, link, ids):
    """Return (direction, marker) or None. Reject ambiguous relevant frames."""
    pos = 0
    if link == 1:  # Ethernet, optionally tagged
        if len(data) < 14:
            raise ValueError("truncated Ethernet header")
        protocol = int.from_bytes(data[12:14], "big")
        pos = 14
        for _ in range(4):
            if protocol not in (0x8100, 0x88A8, 0x9100):
                break
            if len(data) < pos + 4:
                raise ValueError("truncated VLAN header")
            protocol = int.from_bytes(data[pos + 2:pos + 4], "big")
            pos += 4
        if protocol in (0x8100, 0x88A8, 0x9100):
            raise ValueError("unsupported VLAN stack")
        if protocol != 0x0800:
            return None
    elif link not in (101, 228):  # raw IP or IPv4
        raise ValueError("unsupported packet link type")
    ip = data[pos:]
    if not ip:
        raise ValueError("missing IP header")
    if ip[0] >> 4 != 4:
        if link == 101 and ip[0] >> 4 == 6:
            return None
        raise ValueError("invalid IPv4 header")
    if len(ip) < 20:
        raise ValueError("truncated IPv4 header")
    if ip[9] != 17 or TARGET not in (ip[12:16], ip[16:20]):
        return None
    ihl = (ip[0] & 15) * 4
    total = int.from_bytes(ip[2:4], "big")
    if ihl < 20 or total < ihl + 8 or len(ip) < ihl + 8 or int.from_bytes(ip[6:8], "big") & 0x3FFF:
        raise ValueError("ambiguous relevant UDP/IP header or fragment")
    src, dst, udp_len = struct.unpack_from("!HHH", ip, ihl)
    direction = "query" if ip[16:20] == TARGET and dst == 53 else "reply" if ip[12:16] == TARGET and src == 53 else None
    if direction is None:
        return None
    if udp_len < 10 or udp_len > total - ihl or len(ip) < ihl + 10:
        raise ValueError("truncated relevant DNS ID")
    payload = ip[ihl + 8:min(ihl + udp_len, len(ip))]
    marker = int.from_bytes(payload[:2], "big")
    if marker not in ids:
        return None
    if marker == ids[1]:  # any matching restricted marker is a conservative failure
        return direction, marker
    if direction == "query":
        if udp_len != 8 + 2 + len(QUERY_TAIL) or payload != marker.to_bytes(2, "big") + QUERY_TAIL:
            raise ValueError("matching control ID has unexpected query bytes")
    elif (len(payload) < 12 + len(QUESTION) or not payload[2] & 0x80
          or payload[2] & 2 or payload[3] & 15 or payload[4:6] != b"\x00\x01"
          or payload[6:8] == b"\x00\x00" or payload[12:12 + len(QUESTION)] != QUESTION):
        raise ValueError("matching control ID has invalid/truncated DNS response")
    return direction, marker


def assess_capture(data, ids):
    pos, section, endian, packets, loss = 0, -1, None, 0, False
    interfaces, matches = [], []
    counts = {"before_queries": 0, "before_replies": 0, "restricted_queries": 0,
              "restricted_replies": 0, "after_queries": 0, "after_replies": 0}
    names = {ids[0]: "before", ids[1]: "restricted", ids[2]: "after"}
    while pos < len(data):
        if len(data) - pos < 12:
            raise ValueError("truncated pcapng block")
        if data[pos:pos + 4] == b"\x0a\x0d\x0d\x0a":
            bom = data[pos + 8:pos + 12]
            endian = "<" if bom == b"\x4d\x3c\x2b\x1a" else ">" if bom == b"\x1a\x2b\x3c\x4d" else None
            if endian is None:
                raise ValueError("invalid pcapng byte order")
        if endian is None:
            raise ValueError("missing pcapng section header")
        kind, size = struct.unpack_from(endian + "II", data, pos)
        if size < 12 or size % 4 or pos + size > len(data) or struct.unpack_from(endian + "I", data, pos + size - 4)[0] != size:
            raise ValueError("invalid pcapng block size")
        body = data[pos + 8:pos + size - 4]
        pos += size
        if kind == 0x0A0D0D0A:
            if len(body) < 16 or struct.unpack_from(endian + "H", body, 4)[0] != 1:
                raise ValueError("unsupported pcapng section")
            section += 1
            interfaces = []
        elif kind == 1:
            if len(body) < 8:
                raise ValueError("truncated interface block")
            interfaces.append(struct.unpack_from(endian + "H", body)[0])
        elif kind == 6:
            if len(body) < 20:
                raise ValueError("truncated enhanced packet block")
            interface, _, _, captured, original = struct.unpack_from(endian + "IIIII", body)
            padded = (captured + 3) & ~3
            if interface >= len(interfaces) or captured > original or 20 + padded > len(body):
                raise ValueError("invalid capture packet length or interface")
            for code, value in options(body[20 + padded:], endian):
                if code == 4:
                    if len(value) != 8:
                        raise ValueError("invalid packet drop counter")
                    loss |= int.from_bytes(value, "little" if endian == "<" else "big") > 0
            packets += 1
            hit = dns_packet(body[20:20 + captured], interfaces[interface], ids)
            if hit:
                direction, marker = hit
                counts[names[marker] + ("_queries" if direction == "query" else "_replies")] += 1
                matches.append(((section, interface), direction, marker))
        elif kind == 5:
            if len(body) < 12:
                raise ValueError("truncated interface statistics")
            for code, value in options(body[12:], endian):
                if code in (5, 7):
                    if len(value) != 8:
                        raise ValueError("invalid interface drop counter")
                    loss |= int.from_bytes(value, "little" if endian == "<" else "big") > 0
        elif kind in (2, 3):
            raise ValueError("unsupported packet block; interface/ordering proof unavailable")
    expected = [("query", ids[0]), ("reply", ids[0]), ("query", ids[2]), ("reply", ids[2])]
    progress = {}
    for interface, direction, marker in matches:
        n = progress.get(interface, 0)
        if n < len(expected) and (direction, marker) == expected[n]:
            progress[interface] = n + 1
    controls = any(n == len(expected) for n in progress.values())
    observed = bool(counts["restricted_queries"] or counts["restricted_replies"])
    result = ("RESTRICTED_DNS_PACKET_OBSERVED" if observed else
              "NO_RESTRICTED_DNS_OBSERVED_PENDING_REVIEW" if controls and not loss else "CAPTURE_INCONCLUSIVE")
    return {**counts, "captured_packets": packets, "ordered_controls_on_same_interface": controls,
            "capture_loss_reported": loss, "status": result}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("capture", type=Path)
    ap.add_argument("report", type=Path)
    args = ap.parse_args()
    try:
        report_bytes = bounded(args.report, 8192)
        report = json.loads(report_bytes)
        if not isinstance(report, dict):
            raise ValueError("report must be an object")
        ids = report_ids(report)
        capture = bounded(args.capture, LIMIT)
        summary = assess_capture(capture, ids)
        summary.update({"schema": 1, "scope": "selected IPv4 DNS marker observations on monitored NICs only",
                        "run_id": report.get("run_id"), "commit": report["commit"],
                        "network_report_sha256": hashlib.sha256(report_bytes).hexdigest(),
                        "capture_sha256": hashlib.sha256(capture).hexdigest(),
                        "capture_quality_and_scope_review_required": True,
                        "all_network_paths_verified": False})
        print(json.dumps(summary, indent=2))
        return 0 if summary["status"] == "NO_RESTRICTED_DNS_OBSERVED_PENDING_REVIEW" else 1
    except (ValueError, OSError, TypeError, struct.error) as exc:
        print(json.dumps({"status": "CAPTURE_INCONCLUSIVE", "reason": str(exc)}, indent=2))
        return 1


if __name__ == "__main__":
    sys.exit(main())
