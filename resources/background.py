"""Control del escáner de bibliotecas independiente de la ventana y de Cast."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def paths():
    config = Path(os.environ.get('XDG_CONFIG_HOME', str(Path.home()/'.config')))
    return config/'projektor/background-disabled', config/'systemd/user'


def write_atomic(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists() and path.read_text() == text:
        return
    fd, temporary = tempfile.mkstemp(dir=path.parent, prefix='.projektor-')
    try:
        with os.fdopen(fd, 'w') as stream:
            stream.write(text)
        os.replace(temporary, path)
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)


def systemctl(*args):
    result = subprocess.run(['systemctl', '--user', *args], capture_output=True, text=True, timeout=30)
    if result.returncode:
        raise RuntimeError('No se pudo configurar el escaneo en segundo plano: ' + result.stderr.strip())


def configure(mode, source):
    disabled, units = paths()
    if mode == 'startup' and disabled.exists():
        return {'enabled': False}
    if mode == 'disable':
        systemctl('disable', '--now', 'projektor-library.timer')
        systemctl('stop', 'projektor-library.service')
        write_atomic(disabled, 'disabled\n')
        return {'enabled': False}
    script = Path.home()/'.local/lib/projektor/library-scanner.py'
    write_atomic(script, source)
    environment = ''.join('Environment=' + json.dumps(k+'='+v.replace('%', '%%'))+'\n'
                          for k, v in os.environ.items()
                          if k in ('XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'XDG_CACHE_HOME', 'PROJEKTOR_EXECUTABLE', 'LANG', 'LC_ALL', 'LC_MESSAGES'))
    service = ('[Unit]\nDescription=Projektor background library scanner\n'
               '[Service]\nType=oneshot\nExecStart=/usr/bin/python3 %h/.local/lib/projektor/library-scanner.py auto-tick\n'
               'TimeoutStartSec=15min\nNice=10\nUMask=0077\n' + environment)
    timer = ('[Unit]\nDescription=Projektor periodic library scan\n'
             '[Timer]\nOnActiveSec=1s\nOnUnitInactiveSec=30s\nAccuracySec=1s\n'
             'Unit=projektor-library.service\n[Install]\nWantedBy=timers.target\n')
    write_atomic(units/'projektor-library.service', service)
    write_atomic(units/'projektor-library.timer', timer)
    systemctl('daemon-reload')
    systemctl('enable', '--now', 'projektor-library.timer')
    disabled.unlink(missing_ok=True)
    return {'enabled': True}


if __name__ == '__main__':
    try:
        print(json.dumps(configure(sys.argv[1], sys.stdin.read())))
    except Exception as error:
        print(str(error), file=sys.stderr)
        sys.exit(1)
