"""Writes docs/acceptance/compatibility.md from a Phase 7 run's record
(image/out/acceptance/<stamp>/results.json, `matrix`): each application or tool with what
the run saw. Nothing that did not run is written as passed.

    python tooling/compatibility.py image/out/acceptance/<stamp>/results.json
"""
import json
import sys
from pathlib import Path

ORDER = ['VS Code', 'Chrome', 'Firefox', 'Unity Hub', 'Unity Editor', 'Unreal Editor', 'Blender', 'Godot',
         'Android Studio', 'Android emulator', 'Docker', 'Git', 'Node', 'Python', 'Rust', 'vkcube',
         'CUDA sample (NVIDIA)', 'HIP/ROCm sample (AMD)', 'AmityOS Browser']
HOW = {
    'VS Code': "Microsoft's .deb; started from the launcher",
    'Chrome': "Google's .deb; started from the launcher",
    'Firefox': 'Flathub (org.mozilla.firefox); started from the launcher',
    'Unity Hub': "Unity's apt repository; started from the launcher",
    'Unity Editor': 'installed from Unity Hub',
    'Unreal Editor': "Epic's launcher or built from source",
    'Blender': 'Flathub (org.blender.Blender); started from the launcher',
    'Godot': 'Flathub (org.godotengine.Godot); started from the launcher',
    'Android Studio': 'Flathub (com.google.AndroidStudio); started from the launcher',
    'Android emulator': "Android Studio's emulator (needs KVM)",
    'Docker': 'Ubuntu docker.io; docker run hello-world',
    'Git': 'Ubuntu git; a repository made and a commit',
    'Node': 'Ubuntu nodejs, npm; npm init and node',
    'Python': 'Ubuntu python3, venv; a venv made and used',
    'Rust': 'Ubuntu rustc, cargo; cargo new and cargo run',
    'vkcube': 'vulkan-tools on Mesa (lavapipe in the VM); vkcube --wsi wayland for 15 s',
    'CUDA sample (NVIDIA)': 'needs an NVIDIA GPU',
    'HIP/ROCm sample (AMD)': 'needs an AMD GPU',
    'AmityOS Browser': 'amity-browser with Chrome as its engine, on a local site with a warning and an API answering 500',
}


def main() -> None:
    record_path = Path(sys.argv[1])
    record = json.loads(record_path.read_text(encoding='utf-8'))
    matrix = record.get('matrix', {})
    lines = [
        '# Compatibility matrix',
        '',
        f'Run: `{record_path.parent.name}` (record `image/out/acceptance/{record_path.parent.name}/results.json`), '
        'in the QEMU/WHPX virtual machine of `AmityOS.ps1 vmtest -Suite phase7`: 4 virtual processors, 8 GB, '
        'virtio-gpu without hardware acceleration (software rendering), no GPU passed through, no nested virtualisation.',
        '',
        '"Passed" means the run saw it work as the "How" column says; "failed" that it did not; "not run" that this '
        'machine could not run it. Nothing that was not run is marked passed.',
        '',
        '| Application or tool | How | Result | What the run saw |',
        '|---|---|---|---|',
    ]
    for name in ORDER + sorted(set(matrix) - set(ORDER)):
        entry = matrix.get(name)
        status = entry['status'] if entry else 'not run'
        evidence = (entry or {}).get('evidence', 'the run did not reach it').replace('|', '\\|').replace('\n', ' ')[:300]
        if entry and entry.get('amity_extension'):
            evidence += f"; AmityOS's extension: {entry['amity_extension']}"
        lines.append(f"| {name} | {HOW.get(name, '')} | **{status}** | {evidence} |")
    counts = {status: sum(1 for entry in matrix.values() if entry['status'] == status) for status in ('passed', 'failed', 'not run')}
    lines += ['', f"Totals: {counts['passed']} passed, {counts['failed']} failed, {counts['not run'] + len(set(ORDER) - set(matrix))} not run.", '']
    out = Path(__file__).resolve().parent.parent / 'docs' / 'acceptance' / 'compatibility.md'
    out.write_text('\n'.join(lines), encoding='utf-8', newline='\n')
    print(f'wrote {out}')


if __name__ == '__main__':
    main()
