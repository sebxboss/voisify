"""The app's end of pulse.c, with a clock instead of a loudspeaker: python3 test.py <program> [arguments]"""
import os, socket, struct, subprocess, sys, threading, time
a = socket.socket(socket.AF_UNIX); a.bind('\0voisify-test'); a.listen(1); got = {'D': 0}
def serve():
    c, _ = a.accept(); f = c.makefile('rb'); t0 = None; stop = False
    def clock():
        while not stop:
            if t0: 
                try: c.sendall(struct.pack('<q', min(got['D'], int((time.time() - t0) * 44100) * 8)))
                except OSError: return
            time.sleep(.02)
    threading.Thread(target=clock, daemon=True).start()
    while k := f.read(1).decode():
        n = struct.unpack('<II', f.read(8)) if k in 'FX' else struct.unpack('<I', f.read(4))
        if k == 'D': f.read(n[0]); got['D'] += n[0]; t0 = t0 or time.time()
        else: got[k] = n
    stop = True
threading.Thread(target=serve, daemon=True).start(); t = time.time()
r = subprocess.run(sys.argv[1:], env={**os.environ, 'VOISIFY_AUDIO': 'voisify-test'}, timeout=40)
time.sleep(.2); print(r.returncode, got, round(time.time() - t, 1), 's')
assert r.returncode == 0 and got['F'] == (44100, 2) and got['D'] == 88200 * 8
