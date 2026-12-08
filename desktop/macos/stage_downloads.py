"""Stage a verified universal DMG for the Java server's public downloads folder."""
import argparse
import hashlib
import json
import pathlib
import re
import shutil
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]


def stage(source, output):
    version = source.name
    if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+(?:-[A-Za-z0-9.-]+)?', version):
        raise ValueError('Source must be a version directory')
    name = f'Relay-{version}-universal.dmg'
    dmg = source / name
    digest = hashlib.sha256(dmg.read_bytes()).hexdigest()
    checksums = f'{digest}  {name}\n'
    if (source / 'SHA256SUMS').read_text() != checksums:
        raise ValueError('DMG checksum does not match SHA256SUMS')
    output.mkdir(parents=True, exist_ok=True)
    destination = output / version
    if destination.exists():
        if hashlib.sha256((destination / name).read_bytes()).hexdigest() != digest:
            raise FileExistsError('Published desktop versions are immutable; use a new version')
        if (destination / 'SHA256SUMS').read_text() != checksums:
            raise ValueError('Existing release checksum list differs')
    else:
        with tempfile.TemporaryDirectory(prefix='.stage-', dir=output) as folder:
            pending = pathlib.Path(folder) / version
            pending.mkdir(mode=0o755)
            shutil.copy2(dmg, pending / name)
            (pending / name).chmod(0o644)
            (pending / 'SHA256SUMS').write_text(checksums)
            pending.rename(destination)
    release = {'version': version, 'name': name,
               'url': f'/downloads/desktop/{version}/{name}',
               'sha256': digest, 'size': dmg.stat().st_size,
               'minimum_macos': '13.0', 'architectures': ['arm64', 'x86_64']}
    with tempfile.NamedTemporaryFile(mode='w', dir=output, delete=False) as stream:
        json.dump(release, stream, indent=2)
        stream.write('\n')
        pending_manifest = pathlib.Path(stream.name)
    pending_manifest.chmod(0o644)
    pending_manifest.replace(output / 'current.json')
    return release


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=pathlib.Path, help='dist/desktop/<version>')
    parser.add_argument('--output', type=pathlib.Path, default=ROOT / 'dist/downloads/desktop')
    args = parser.parse_args()
    print(json.dumps(stage(args.source.resolve(), args.output.resolve())))
