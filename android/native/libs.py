#!/usr/bin/env python3
"""Copies the GNU C library and makes it fit for Android: python3 libs.py <from> <to>     (ARM for phones, x86 for emulators)
Android ends a program that makes certain system calls. glibc makes them while it starts, before pulse.c can step in, and is
fine without them, so here they answer "not available". resolv.conf is read from the working directory: Android has none."""
import struct, sys, os
NAMES = ['set_robust_list', 'rseq', 'clone3', 'close_range', 'faccessat2']
src, dst = sys.argv[1:]; X86 = os.path.exists(src + '/ld-linux-x86-64.so.2'); LD = 'ld-linux-x86-64.so.2' if X86 else 'ld-linux-aarch64.so.1'
CALLS = dict(zip([273, 334, 435, 436, 439] if X86 else [99, 293, 435, 436, 439], NAMES))
LIBS = [LD, 'libc.so.6', 'libm.so.6', 'libpthread.so.0', 'libdl.so.2', 'librt.so.1', 'libatomic.so.1', 'libgcc_s.so.1']
def arm(b):
    for at in range(0, len(b) - 64, 4):
        w = struct.unpack_from('<I', b, at)[0]; n = (w >> 5) & 0xffff
        if w & 0xffe0001f != 0xd2800008 or n not in CALLS: continue            # mov x8, #n
        for to in range(at + 4, at + 64, 4):
            if struct.unpack_from('<I', b, to)[0] == 0xd4000001:                # svc #0  ->  mov x0, #-38
                struct.pack_into('<I', b, to, 0x928004a0); yield CALLS[n]; break
def x86(b):
    for n, name in CALLS.items():
        at = -1
        while (at := b.find(b'\xb8' + struct.pack('<I', n), at + 1)) >= 0:       # mov eax, n
            to = b.find(b'\x0f\x05', at + 5, at + 40)                            # syscall
            if to >= 0: b[at + 1:at + 5] = struct.pack('<i', -38); b[to:to + 2] = b'\x48\x98'; yield name     # ->  mov eax, -38; cdqe
os.makedirs(dst, exist_ok=True)
for lib in LIBS:
    b = bytearray(open(f'{src}/{lib}', 'rb').read())
    if lib in (LD, 'libc.so.6'):
        done = list((x86 if X86 else arm)(b)); assert 'set_robust_list' in done and 'rseq' in done, (lib, done); print(lib, sorted(done))
        if lib == 'libc.so.6': old = b'/etc/resolv.conf\0'; assert b.count(old) == 1; b = b.replace(old, b'resolv.conf\0'.ljust(len(old), b'\0'))
    with open(f'{dst}/{lib}', 'wb') as f: f.write(b)
    os.chmod(f'{dst}/{lib}', 0o755)
