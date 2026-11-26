#!/usr/bin/env python3
"""Build a standalone macOS bundle and DMG; no server deployment or daemon restart."""
import argparse, hashlib, json, os, pathlib, plistlib, shutil, subprocess, sys
ROOT=pathlib.Path(__file__).resolve().parents[2]
DESKTOP=ROOT/'desktop'
parser=argparse.ArgumentParser()
parser.add_argument('--universal',action='store_true')
parser.add_argument('--toolchain',default='')
parser.add_argument('--install',action='store_true')
parser.add_argument('--replace-installed',action='store_true',help='Replace the matching Relay bundle in ~/Applications, retaining a backup')
args=parser.parse_args()
if sys.platform!='darwin':raise SystemExit('Packaging requires macOS and Xcode Command Line Tools')
run=lambda *cmd:subprocess.run(list(map(str,cmd)),cwd=DESKTOP,check=True)
cargo=['cargo']+(['+'+args.toolchain] if args.toolchain else [])
version=next(line.split('"')[1] for line in (DESKTOP/'Cargo.toml').read_text().splitlines() if line.startswith('version ='))
output=ROOT/'dist'/'desktop'/version
bundle=output/'Relay.app'
if bundle.exists():shutil.rmtree(bundle)
macos=bundle/'Contents'/'MacOS';resources=bundle/'Contents'/'Resources'
macos.mkdir(parents=True);resources.mkdir()
if args.universal:
    binaries=[]
    for target in ('aarch64-apple-darwin','x86_64-apple-darwin'):
        run(*cargo,'build','--locked','--release','--target',target)
        binaries.append(DESKTOP/'target'/target/'release'/'relay-desktop')
    run('lipo','-create',*binaries,'-output',macos/'Relay')
    arch='universal'
else:
    run(*cargo,'build','--locked','--release')
    shutil.copy2(DESKTOP/'target'/'release'/'relay-desktop',macos/'Relay')
    arch='arm64' if os.uname().machine=='arm64' else 'x86_64'
(macos/'Relay').chmod(0o755)
speech=[]
for target in (['arm64','x86_64'] if args.universal else [arch]):
    helper=output/f'relay-speech-{target}'
    run('xcrun','swiftc','-O','-target',target+'-apple-macosx11.0',DESKTOP/'macos'/'Speech.swift','-o',helper)
    speech.append(helper)
if len(speech)==2:run('lipo','-create',*speech,'-output',macos/'relay-speech')
else:shutil.copy2(speech[0],macos/'relay-speech')
for helper in speech:helper.unlink()

info={'CFBundleName':'Relay','CFBundleDisplayName':'Relay','CFBundleIdentifier':'com.chaojibot.relay.mac','CFBundleExecutable':'Relay','CFBundlePackageType':'APPL','CFBundleVersion':version,'CFBundleShortVersionString':version,'LSMinimumSystemVersion':'11.0','NSHighResolutionCapable':True,'CFBundleIconFile':'Relay.icns','NSPrincipalClass':'NSApplication','NSMicrophoneUsageDescription':'按住说话时使用麦克风，将语音转换为可编辑的消息草稿。','NSSpeechRecognitionUsageDescription':'使用 macOS 语音识别将录音转换为文字。'}
(bundle/'Contents'/'Info.plist').write_bytes(plistlib.dumps(info))
icons=output/'Relay.iconset';icons.mkdir(exist_ok=True)
source=ROOT/'relayctl'/'static'/'icons'/'relay-512.png'
for size in [16,32,128,256,512]:
    for scale in [1,2]:
        name=f'icon_{size}x{size}'+('@2x' if scale==2 else '')+'.png'
        subprocess.run(['sips','-z',str(size*scale),str(size*scale),str(source),'--out',str(icons/name)],check=True,stdout=subprocess.DEVNULL)
run('iconutil','-c','icns',icons,'-o',resources/'Relay.icns')
shutil.rmtree(icons)
shutil.copy2(ROOT/'LICENSE',resources/'LICENSE.txt')
shutil.copy2(DESKTOP/'README.md',resources/'README.md')
# Ship crate license texts alongside the executable, including all target dependencies.
metadata=json.loads(subprocess.check_output(cargo+['metadata','--format-version','1','--locked'],cwd=DESKTOP,text=True))
notices=[]
for package in sorted(metadata['packages'],key=lambda p:p['name']):
    if package['name']=='relay-desktop':continue
    directory=pathlib.Path(package['manifest_path']).parent
    notices.append(f"\n{'='*72}\n{package['name']} {package['version']}\nLicense: {package.get('license')}\nSource: {package.get('repository') or package.get('source')}\n")
    for text in sorted(directory.glob('*')):
        if text.is_file() and (text.name.upper().startswith('LICENSE') or text.name.upper().startswith('COPYING')):
            notices.append(f'\n{text.name}\n'+text.read_text(errors='replace'))

for text in sorted((ROOT/'relayctl'/'static'/'vendor').glob('*.LICENSE')):
    notices.append('\n'+text.name+'\n'+text.read_text())
for text in sorted((ROOT/'relayctl'/'static'/'vendor').glob('*.NOTICE')):
    notices.append('\n'+text.name+'\n'+text.read_text())
(resources/'THIRD_PARTY_LICENSES.txt').write_text('\n'.join(notices))
entitlements=DESKTOP/'macos'/'entitlements.plist'
run('codesign','--force','--sign','-','--options','runtime','--entitlements',entitlements,macos/'relay-speech')
run('codesign','--force','--deep','--sign','-','--options','runtime','--entitlements',entitlements,bundle)
run('codesign','--verify','--deep','--strict',bundle)
staging=output/'dmg-content'
if staging.exists():shutil.rmtree(staging)
staging.mkdir();shutil.copytree(bundle,staging/'Relay.app');(staging/'Applications').symlink_to('/Applications')
dmg=output/f'Relay-{version}-{arch}.dmg'
run('hdiutil','create','-volname','Relay','-srcfolder',staging,'-ov','-format','UDZO',dmg)
shutil.rmtree(staging)
sha=hashlib.sha256(dmg.read_bytes()).hexdigest();(output/'SHA256SUMS').write_text(f'{sha}  {dmg.name}\n')
if args.install:
    destination=pathlib.Path.home()/'Applications'/'Relay.app'
    destination.parent.mkdir(exist_ok=True)
    if destination.exists():
        if not args.replace_installed:raise SystemExit(f'Bundle is ready at {bundle}; existing {destination} was preserved')
        existing=plistlib.loads((destination/'Contents'/'Info.plist').read_bytes())
        if existing.get('CFBundleIdentifier')!='com.chaojibot.relay.mac':raise SystemExit('Refusing to replace a different application')
        backup=destination.with_name('Relay.previous.app')
        if backup.exists():shutil.rmtree(backup)
        destination.rename(backup)
    shutil.copytree(bundle,destination)
    print(f'Installed: {destination}')
print(json.dumps({'app':str(bundle),'dmg':str(dmg),'sha256':sha}))
