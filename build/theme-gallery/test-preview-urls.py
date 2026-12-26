"""Verify preview layout and stable catalog URLs."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

generator = Path(__file__).with_name("generate.py").resolve()
with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    binary = root / "fixture"
    binary.write_text(r"""#!/usr/bin/env python3
import os, re, sys
args = sys.argv[1:]
if '--version' in args:
    print('fixture')
elif '--list-themes' in args or '--list-themes=dark' in args:
    print(os.environ['THEMES'])
elif '--list-themes=light' not in args:
    assert '--width=40' in args and '--height=9' in args
    sample = sys.stdin.buffer.read()
    rows = re.sub(rb'\x1b\[[0-9;]*m', b'', sample).splitlines()
    assert len(rows) == 9 and max(map(len, rows)) == 40
    assert rows[0] == b'   ' + b'Aa' * 8 + b'  ' + b'Aa' * 8
    assert not rows[1] and not rows[5]
    assert rows[6] == b'Bold   Italic   Underline   Dim'
    assert rows[7].split() == [str(code).encode() for code in range(40, 48)]
    assert rows[8].split() == [str(code).encode() for code in range(100, 108)]
    name = next(arg for arg in args if arg.startswith('--theme='))
    print(f"<svg>data:font/woff2 {name} {os.environ['PALETTE']}</svg>")
""")
    binary.chmod(0o755)

    def render(site, themes, palette):
        subprocess.run(
            [sys.executable, generator, binary, root / site],
            env=dict(os.environ, THEMES=themes, PALETTE=palette), check=True,
        )
        catalog = json.loads((root / site / 'catalog.json').read_text())
        return {theme['name']: theme['images']['dark'] for theme in catalog['themes']}

    original = render('original', 'Alpha\nZulu', 'original')
    reordered = render('reordered', 'Extra\nZulu\nAlpha', 'original')
    changed = render('changed', 'Alpha\nZulu', 'changed')
    for name, path in original.items():
        assert reordered[name] == path
        assert changed[name] != path
    assert len(set(reordered.values())) == 3
print('Preview URLs survive insertion and reordering and change when artwork changes.')
