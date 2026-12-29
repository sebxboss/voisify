#!/usr/bin/env python3
"""Builds VOISIFY for Android without Android Studio or Google's SDK. On Ubuntu:
  apt install aapt dalvik-exchange zipalign apksigner openjdk-8-jre-headless openjdk-21-jdk-headless gcc-aarch64-linux-gnu libpulse-dev
  python3 build.py <work folder> [--test | --check]      the result is <work folder>/VOISIFY-Android-<version>.apk
The work folder also keeps what is fetched from Maven Central, and the key the app is signed with: keep that key, Android only
installs an update that is signed with the same one, and never give it away or put it into the repository.
--check: only tests what needs no phone.
--test: talks to tests/fake-spotify.mjs instead of Spotify when told to, and also runs on x86 (for emulators)."""
import glob, os, re, shutil, subprocess, sys, urllib.request, zipfile
HERE = os.path.dirname(os.path.abspath(__file__)); W = os.path.abspath(sys.argv[1]); TEST = '--test' in sys.argv; J8 = '/usr/lib/jvm/java-8-openjdk-amd64/bin/java'
VERSION = re.search(r'^version = "([\d.]+)"', open(HERE + '/../Cargo.toml').read(), re.M)[1]; CODE = sum(int(n) * 100 ** (2 - i) for i, n in enumerate(VERSION.split('.')))
os.environ.pop('JAVA_TOOL_OPTIONS', None); os.environ.pop('_JAVA_OPTIONS', None); os.makedirs(W, exist_ok=True)
def run(*c, **k): r = subprocess.run(c, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, **k); sys.exit(f'{c[0]}: {r.stdout[-6000:]}') if r.returncode else None; return r.stdout
def get(url, to):
    if not os.path.exists(to): print('fetching', url); urllib.request.urlretrieve(url, to + '.part'); os.rename(to + '.part', to)
MAVEN = 'https://repo1.maven.org/maven2/'; LAMBDA = W + '/retrolambda-2.5.7.jar'; SDK = W + '/android.jar'
get(MAVEN + 'net/orfjackal/retrolambda/retrolambda/2.5.7/retrolambda-2.5.7.jar', LAMBDA)
if not os.path.exists(SDK): # what Android 14 offers to apps; marked as Java 8, which is all retrolambda reads
    get(MAVEN + 'org/robolectric/android-all/14-robolectric-10818077/android-all-14-robolectric-10818077.jar', W + '/all.jar')
    with zipfile.ZipFile(W + '/all.jar') as i, zipfile.ZipFile(SDK + '.part', 'w') as o:
        for n in i.namelist():
            if n.startswith(('android/', 'org/json/')) and n.endswith('.class'): b = bytearray(i.read(n)); b[6:8] = b'\0\x34'; o.writestr(n, bytes(b))
            elif n in ('resources.arsc', 'AndroidManifest.xml'): o.writestr(n, i.read(n))
    os.rename(SDK + '.part', SDK)
B = W + ('/test' if TEST else '/check' if '--check' in sys.argv else '/release'); shutil.rmtree(B, ignore_errors=True)
for d in ('gen', 'java', 'old', 'apk/lib', 'assets'): os.makedirs(f'{B}/{d}')
for f in ('regular', 'medium', 'semibold'): shutil.copy(f'{HERE}/../assets/geist-{f}.ttf', B + '/assets')
for f in ('Geist', 'Lucide'): shutil.copy(f'{HERE}/../assets/{f}-LICENSE.txt', B + '/assets')
for f in ('LGPL-2.1', 'GPL-3'): shutil.copy('/usr/share/common-licenses/' + f, f'{B}/assets/{f}.txt')
have = run('dpkg-query', '-W', '-f', '${Package} ${Version} (source package ${source:Package})\n', 'libc6-arm64-cross', 'libgcc-s1-arm64-cross', 'libatomic1-arm64-cross')
open(B + '/assets/GNU-NOTICE.txt', 'w').write(f"""VOISIFY carries parts of the GNU system, which Spotify's player needs and Android does not have:
{have}
libgnu_ld, c, m, pthread, dl and rt are the GNU C Library, under the GNU Lesser General Public License 2.1 or later (LGPL-2.1.txt). They are changed: some system
calls answer "not available", and resolv.conf is read from the working directory. android/native/libs.py in VOISIFY's source makes exactly these changes.
libgnu_gcc_s and libgnu_atomic belong to GCC, under the GNU General Public License 3 (GPL-3.txt) with the GCC Runtime Library Exception 3.1, and are unchanged.
The source of all of them is at https://launchpad.net/ubuntu/+source/ under the package names above. To use your own build of them, put it in place and run android/build.py.
""")
# the player's surroundings
for abi, cc, libs in [('arm64-v8a', 'aarch64-linux-gnu-gcc', '/usr/aarch64-linux-gnu/lib')] + ([('x86_64', 'gcc', '/lib/x86_64-linux-gnu')] if TEST else []):
    d = f'{B}/apk/lib/{abi}'; run('python3', HERE + '/native/libs.py', libs, B + '/' + abi); os.makedirs(d)
    run(cc, '-O2', '-shared', '-fPIC', '-Wall', '-Wl,-soname,libpulse.so.0', '-Wl,-z,max-page-size=65536', '-I/usr/include', '-o', f'{B}/{abi}/libpulse.so.0', HERE + '/native/pulse.c', '-ldl', '-lpthread') if cc == 'gcc' else run(cc, '-O2', '-shared', '-fPIC', '-Wall', '-Wl,-soname,libpulse.so.0', '-Wl,-z,max-page-size=65536', '-idirafter', '/usr/include', '-o', f'{B}/{abi}/libpulse.so.0', HERE + '/native/pulse.c', '-ldl', '-lpthread')
    for f in os.listdir(f'{B}/{abi}'): shutil.copy(f'{B}/{abi}/{f}', f'{d}/libgnu_' + ('ld' if f.startswith('ld-') else f[3:f.index('.so')]) + '.so') # Android only unpacks files called lib*.so
# the app
apk = B + '/raw.apk'
run('aapt', 'package', '-f', '-m', '-J', B + '/gen', '-M', HERE + '/AndroidManifest.xml', '-S', HERE + '/res', '-A', B + '/assets', '-I', SDK, '-F', apk, '--version-code', str(CODE), '--version-name', VERSION, *(['--debug-mode'] if TEST else []))
run('javac', '--release', '8', '-Xlint:-options', '-nowarn', '-encoding', 'UTF-8', '-cp', SDK, '-d', B + '/java', *glob.glob(HERE + '/src/app/voisify/*.java'), *glob.glob(B + '/gen/app/voisify/*.java'))
if '--check' in sys.argv:
    run('javac', '-nowarn', '-cp', f'{B}/java:{W}/all.jar', '-d', B + '/check', HERE + '/test/app/voisify/Check.java'); print(run('java', '-ea', '-cp', f'{B}/check:{B}/java:{W}/all.jar', 'app.voisify.Check').strip()); sys.exit()
run(J8, '-noverify', f'-Dretrolambda.inputDir={B}/java', f'-Dretrolambda.classpath={B}/java:{SDK}', f'-Dretrolambda.outputDir={B}/old', '-Dretrolambda.bytecodeVersion=51', '-jar', LAMBDA)
run('dalvik-exchange', '--dex', '--min-sdk-version=26', f'--output={B}/apk/classes.dex', B + '/old')
run('aapt', 'add', apk, *sorted(os.path.relpath(f, B + '/apk') for f in glob.glob(B + '/apk/**', recursive=True) if os.path.isfile(f)), cwd=B + '/apk')
run('zipalign', '-f', '-p', '4', apk, B + '/aligned.apk')
KEY = W + '/voisify-signing.p12'; PASS = W + '/voisify-signing.txt'
if not os.path.exists(KEY):
    old = os.umask(0o077); open(PASS, 'w').write(os.urandom(18).hex()); run('keytool', '-genkeypair', '-keystore', KEY, '-storetype', 'PKCS12', '-storepass:file', PASS, '-alias', 'voisify', '-keyalg', 'RSA', '-keysize', '3072', '-validity', '12000', '-dname', 'CN=SebX'); os.umask(old)
out = f'{W}/VOISIFY-Android-{VERSION}{"-test" if TEST else ""}.apk'
run('apksigner', 'sign', '--ks', KEY, '--ks-pass', 'file:' + PASS, '--min-sdk-version', '26', '--out', out, B + '/aligned.apk'); run('apksigner', 'verify', '--min-sdk-version', '26', out)
print(out, os.path.getsize(out) // 1024, 'KB')
