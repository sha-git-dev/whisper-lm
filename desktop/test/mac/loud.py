"""Checks that the captured system sound holds speech and not silence."""
import struct
import sys

data, at, peak, seconds = open(sys.argv[1], "rb").read(), 0, 0.0, 0.0
while at + 8 <= len(data):
    rate, count = struct.unpack_from("<II", data, at)
    samples = struct.unpack_from(f"<{count}f", data, at + 8)
    peak, seconds, at = max(peak, max(map(abs, samples), default=0)), seconds + count / rate, at + 8 + 4 * count
print(f"{seconds:.1f} s of sound, peak {peak:.3f}")
sys.exit(0 if peak > 0.02 and seconds > 3 else 1)
