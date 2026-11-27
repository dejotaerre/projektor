#!/usr/bin/env python3
"""Instalación local del ejecutable, icono y activación de escritorio."""
from pathlib import Path
import shutil
import subprocess


def install(root, home):
    binary = root / 'target/release/projektor'
    if not binary.is_file():
        raise SystemExit('Build first: cargo build --locked --release')
    destination = home / '.local/bin/projektor'
    destination.parent.mkdir(parents=True, exist_ok=True)
    temporary = destination.with_name('.projektor-install')
    shutil.copy2(binary, temporary)
    temporary.chmod(0o755)
    temporary.replace(destination)
    executable = str(destination)
    if '\n' in executable or '\r' in executable:
        raise SystemExit('Unsupported home directory name')
    quoted = '"' + executable.replace('\\', '\\\\').replace('"', '\\"') + '"'
    for source, directory in [
        ('site.dejotaerre.Projektor.desktop', home / '.local/share/applications'),
        ('site.dejotaerre.Projektor.service', home / '.local/share/dbus-1/services'),
    ]:
        directory.mkdir(parents=True, exist_ok=True)
        text = (root / source).read_text().replace('Exec=projektor', 'Exec=' + quoted)
        (directory / source).write_text(text)
    icons = home / '.local/share/icons/hicolor/scalable/apps'
    icons.mkdir(parents=True, exist_ok=True)
    shutil.copy2(root / 'resources/projektor-icon.svg', icons / 'site.dejotaerre.Projektor-square.svg')
    if shutil.which('update-desktop-database'):
        subprocess.run(['update-desktop-database', str(home / '.local/share/applications')], check=False)
    print('Installed:', destination)


if __name__ == '__main__':
    install(Path(__file__).resolve().parent.parent, Path.home())
