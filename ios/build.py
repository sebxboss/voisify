#!/usr/bin/env python3
"""Puts the iPhone app together, on a Mac with Xcode: python3 ios/build.py <work folder> [--simulator]
No project file and no packages. The .ipa is not signed: whoever installs it does that with an Apple ID of their own (docs/IPHONE.md)."""
import json, pathlib, platform, plistlib, re, shutil, subprocess, sys, zipfile
root = pathlib.Path(__file__).resolve().parent.parent; work = pathlib.Path(sys.argv[1]).resolve(); sim = '--simulator' in sys.argv
version = re.search(r'^version = "(.+?)"', (root / 'Cargo.toml').read_text(), re.M)[1]
sdk = 'iphonesimulator' if sim else 'iphoneos'
def run(*a): return subprocess.run([str(x) for x in a], check=True, stdout=subprocess.PIPE, text=True).stdout.strip()
app = work / sdk / 'Payload' / 'VOISIFY.app'
if app.exists(): shutil.rmtree(app)
app.mkdir(parents=True)

run('xcrun', '--sdk', sdk, 'swiftc', '-sdk', run('xcrun', '--sdk', sdk, '--show-sdk-path'), '-target', platform.machine() + '-apple-ios17.0-simulator' if sim else 'arm64-apple-ios17.0', '-swift-version', '5', '-O', '-parse-as-library', '-module-name', 'VOISIFY', '-o', app / 'VOISIFY', *sorted((root / 'ios/App').glob('*.swift')), *sorted((root / 'ios/Core').glob('*.swift')))
if not sim: run('xcrun', 'strip', '-x', app / 'VOISIFY')
for f in (root / 'assets').glob('geist-*.ttf'): shutil.copy(f, app)

icons = work / sdk / 'Assets.xcassets'; icon = icons / 'AppIcon.appiconset'; icon.mkdir(parents=True, exist_ok=True); shutil.copy(root / 'ios/icon.png', icon)
about = {'info': {'author': 'xcode', 'version': 1}}; (icons / 'Contents.json').write_text(json.dumps(about))
(icon / 'Contents.json').write_text(json.dumps({**about, 'images': [{'filename': 'icon.png', 'idiom': 'universal', 'platform': 'ios', 'size': '1024x1024'}]}))
part = work / sdk / 'icon.plist'
run('xcrun', 'actool', icons, '--compile', app, '--platform', sdk, '--minimum-deployment-target', '17.0', '--target-device', 'iphone', '--app-icon', 'AppIcon', '--output-partial-info-plist', part)

plistlib.dump({
    'CFBundleIdentifier': 'app.voisify.remote', 'CFBundleName': 'VOISIFY', 'CFBundleDisplayName': 'VOISIFY', 'CFBundleExecutable': 'VOISIFY', 'CFBundlePackageType': 'APPL', 'CFBundleInfoDictionaryVersion': '6.0', 'CFBundleDevelopmentRegion': 'en',
    'CFBundleShortVersionString': version, 'CFBundleVersion': version, 'CFBundleSupportedPlatforms': ['iPhoneSimulator' if sim else 'iPhoneOS'], 'DTPlatformName': sdk, 'MinimumOSVersion': '17.0', 'LSRequiresIPhoneOS': True, 'UIDeviceFamily': [1], **({} if sim else {'UIRequiredDeviceCapabilities': ['arm64']}),
    'UILaunchScreen': {}, 'UIUserInterfaceStyle': 'Dark', 'UIApplicationSceneManifest': {'UIApplicationSupportsMultipleScenes': False}, 'UISupportedInterfaceOrientations': ['UIInterfaceOrientationPortrait', 'UIInterfaceOrientationLandscapeLeft', 'UIInterfaceOrientationLandscapeRight'],
    'UIAppFonts': sorted(f.name for f in (root / 'assets').glob('geist-*.ttf')), 'ITSAppUsesNonExemptEncryption': False,
    'CFBundleURLTypes': [{'CFBundleURLName': 'app.voisify.remote', 'CFBundleURLSchemes': ['voisify']}],
    'NSLocalNetworkUsageDescription': 'VOISIFY uses it to reach VOISIFY on your PC and control the music there.',
    **plistlib.loads(part.read_bytes()),
}, (app / 'Info.plist').open('wb'))

if sim: run('codesign', '-s', '-', '--force', app); print(app)
else:
    ipa = work / f'VOISIFY-iPhone-{version}.ipa'
    with zipfile.ZipFile(ipa, 'w', zipfile.ZIP_DEFLATED) as z:
        for f in sorted(app.rglob('*')): z.write(f, f.relative_to(app.parent.parent))
    print(ipa, ipa.stat().st_size >> 10, 'KB')
