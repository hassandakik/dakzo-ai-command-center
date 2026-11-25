# Synthetic pcapng fixtures only: no packet capture or network access.
import importlib.util
import struct
from pathlib import Path

spec = importlib.util.spec_from_file_location("review", Path(__file__).with_name("Review-DnsCapture.py"))
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)
ids = (0xabcd, 0xebcd, 0x2bcd)

def block(kind, b):
    b += bytes((-len(b)) % 4)
    return struct.pack("<II", kind, len(b) + 12) + b + struct.pack("<I", len(b) + 12)

def header():
    return block(0x0a0d0d0a, struct.pack("<IHHq", 0x1a2b3c4d, 1, 0, -1))

def iface():
    return block(1, struct.pack("<HHI", 1, 0, 128))

def packet(marker, reply=False, interface=0):
    if reply:
        dns = struct.pack("!6H", marker, 0x8180, 1, 1, 0, 0) + m.QUESTION + bytes.fromhex("c00c000100010000003c0004c0000201")
    else:
        dns = marker.to_bytes(2, "big") + m.QUERY_TAIL
    local = b"\xc0\xa8\x01\x02"
    src, dst = (m.TARGET, local) if reply else (local, m.TARGET)
    udp = struct.pack("!4H", 53 if reply else 50000, 50000 if reply else 53, len(dns) + 8, 0) + dns
    ip = struct.pack("!BBHHHBBH4s4s", 0x45, 0, len(udp) + 20, 1, 0, 64, 17, 0, src, dst) + udp
    eth = bytes(12) + b"\x08\x00" + ip
    return block(6, struct.pack("<IIIII", interface, 0, 0, len(eth), len(eth)) + eth)

def main():
    controls = packet(ids[0]) + packet(ids[0], True) + packet(ids[2]) + packet(ids[2], True)
    base = header() + iface()
    assert m.assess_capture(base + controls, ids)["status"] == "NO_RESTRICTED_DNS_OBSERVED_PENDING_REVIEW"
    assert m.assess_capture(base + controls + packet(ids[1]), ids)["status"] == "RESTRICTED_DNS_PACKET_OBSERVED"
    assert m.assess_capture(base + controls + packet(ids[1], True), ids)["status"] == "RESTRICTED_DNS_PACKET_OBSERVED"
    assert m.assess_capture(base + packet(ids[0]) + packet(ids[0], True), ids)["status"] == "CAPTURE_INCONCLUSIVE"
    assert m.assess_capture(base + iface() + packet(ids[0]) + packet(ids[0], True) + packet(ids[2], interface=1) + packet(ids[2], True, 1), ids)["status"] == "CAPTURE_INCONCLUSIVE"
    loss = block(5, struct.pack("<IIIHHQ", 0, 0, 0, 5, 8, 1))
    assert m.assess_capture(base + controls + loss, ids)["status"] == "CAPTURE_INCONCLUSIVE"
    try:
        m.assess_capture(base + controls[:-1], ids)
        raise AssertionError("accepted malformed block")
    except ValueError:
        pass
    print("7 synthetic pcapng checks passed")

if __name__ == "__main__":
    main()
