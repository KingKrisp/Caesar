"""Make independent writable test data. Never overwrite an existing sandbox."""
from pathlib import Path
import shutil
root = Path(__file__).resolve().parents[2]
source = root / 'Kobo Copy'
data = root / 'Simulator Data'
data.mkdir(mode=0o700)
app = Path('.adds/plato')
for path in ['Books','Sketches','Notes','Screenshots','.fat32-epoch','.metadata.json',
             '.thumbnail-previews','.reading-states'] + [app / name for name in
             'css dictionaries fonts hyphenation-patterns icons keyboard-layouts readingfonts resources'.split()]:
    src, dst = source / path, data / path
    if src.is_dir():
        shutil.copytree(src, dst, ignore=shutil.ignore_patterns('._*'))
    elif src.is_file():
        shutil.copy2(src, dst)
settings = (source/app/'Settings.toml').read_text()
(data/app/'Settings.toml').write_text(settings.replace('/mnt/onboard',str(data)))

# The device copy contains an ARM Linux executable. Use the Mac build instead.
if (root/'Runtime/ivy/ivy').is_file():
    shutil.copytree(root/'Runtime/ivy', data/app/'bin/ivy')
