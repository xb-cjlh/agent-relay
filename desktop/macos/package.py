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
parser.add_argument('--debug',action='store_true',help='Build quickly for local UI development')
parser.add_argument('--no-dmg',action='store_true',help='Only build the app bundle')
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
arch='universal' if args.universal else ('arm64' if os.uname().machine=='arm64' else 'x86_64')
architectures=['arm64','x86_64'] if args.universal else [arch]
profile='debug' if args.debug else 'release'
binaries={'Relay':[],'relay-core':[]}
for cpu in architectures:
    target={'arm64':'aarch64-apple-darwin','x86_64':'x86_64-apple-darwin'}[cpu]
    run(*cargo,'build','--locked',*([] if args.debug else ['--release']),'--target',target,'--bin','relay-core')
    binaries['relay-core'].append(DESKTOP/'target'/target/profile/'relay-core')
    frontend=output/f'Relay-{cpu}'
    run('xcrun','swiftc','-swift-version','5','-parse-as-library','-Onone' if args.debug else '-O','-target',cpu+'-apple-macosx13.0',*sorted((DESKTOP/'native'/'Sources').glob('*.swift')),'-o',frontend)
    binaries['Relay'].append(frontend)
for name,files in binaries.items():
    if len(files)==2:run('lipo','-create',*files,'-output',macos/name)
    else:shutil.copy2(files[0],macos/name)
    (macos/name).chmod(0o755)
for frontend in binaries['Relay']:frontend.unlink()
shutil.copy2(DESKTOP/'web'/'accelerator.js',resources/'accelerator.js')

info={'CFBundleName':'Relay','CFBundleDisplayName':'Relay','CFBundleIdentifier':'com.chaojibot.relay.mac','CFBundleExecutable':'Relay','CFBundlePackageType':'APPL','CFBundleVersion':version,'CFBundleShortVersionString':version,'LSMinimumSystemVersion':'13.0','NSHighResolutionCapable':True,'CFBundleIconFile':'Relay.icns','NSPrincipalClass':'NSApplication','NSLocalNetworkUsageDescription':'用于自动发现同一局域网内的 Relay 设备并加密直传文件。','NSMicrophoneUsageDescription':'按住说话时使用麦克风，将语音转换为可编辑的消息草稿。','NSSpeechRecognitionUsageDescription':'使用 macOS 语音识别将录音转换为文字。'}
(bundle/'Contents'/'Info.plist').write_bytes(plistlib.dumps(info))
icons=output/'Relay.iconset';icons.mkdir(exist_ok=True)
run('xcrun','swift',DESKTOP/'macos'/'Icon.swift',icons)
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
run('codesign','--force','--sign','-','--options','runtime',macos/'relay-core')
run('codesign','--force','--deep','--sign','-','--options','runtime','--entitlements',entitlements,bundle)
run('codesign','--verify','--deep','--strict',bundle)
result={'app':str(bundle)}
if not args.no_dmg:
    staging=output/'dmg-content'
    if staging.exists():shutil.rmtree(staging)
    staging.mkdir();shutil.copytree(bundle,staging/'Relay.app');(staging/'Applications').symlink_to('/Applications')
    dmg=output/f'Relay-{version}-{arch}.dmg'
    run('hdiutil','create','-volname','Relay','-srcfolder',staging,'-ov','-format','UDZO',dmg)
    shutil.rmtree(staging)
    sha=hashlib.sha256(dmg.read_bytes()).hexdigest();(output/'SHA256SUMS').write_text(f'{sha}  {dmg.name}\n')
    result.update(dmg=str(dmg),sha256=sha)
    if args.universal and not args.debug:
        from stage_downloads import stage
        stage(output,ROOT/'dist/downloads/desktop')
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
print(json.dumps(result))
