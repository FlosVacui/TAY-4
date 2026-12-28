"""Таблица размеров знаков — из тех файлов шрифта, что лежат в приложении."""
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
FONTS = ROOT / 'app' / 'ui' / 'fonts'


@pytest.mark.skipif(not (FONTS / 'notosans').exists(), reason='шрифт придёт с веткой вида')
def test_table_is_fresh():
    script = ROOT / 'crates' / 'figure' / 'scripts' / 'font_table.py'
    done = subprocess.run([sys.executable, '-X', 'utf8', script, '--check'], capture_output=True, text=True, encoding='utf-8')
    assert done.returncode == 0, done.stderr
