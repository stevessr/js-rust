
import os
import re
import yaml

UNSUPPORTED_PATH_PREFIXES = [
    "test262/test/built-ins/ArrayBuffer/",
    "test262/test/built-ins/SharedArrayBuffer/",
    "test262/test/built-ins/TypedArray/",
]

UNSUPPORTED_FEATURE_EXACT = [
    "Temporal",
    "SharedArrayBuffer",
    "Atomics",
    "Atomics.waitAsync",
    "resizable-arraybuffer",
    "align-detached-buffer-semantics-with-web-reality",
    "TypedArray",
    "DataView",
    "ArrayBuffer",
    "source-phase-imports",
    "source-phase-imports-module-source",
    "ShadowRealm",
    "explicit-resource-management",
    "iterator-helpers",
    "uint8array-base64",
    "Array.fromAsync",
    "class-methods-private",
    "class-static-methods-private",
    "class-fields-private",
    "class-static-fields-private",
    "class-fields-public",
]

def parse_metadata(content):
    re_meta = re.compile(r"(?s)/\*---(.*?)---\*/")
    match = re_meta.search(content)
    if not match:
        return None
    try:
        return yaml.safe_load(match.group(1))
    except:
        return None

def should_exclude(path):
    path_text = str(path)
    for prefix in UNSUPPORTED_PATH_PREFIXES:
        if path_text.startswith(prefix):
            return True
            
    try:
        with open(path, 'r', encoding='utf-8') as f:
            content = f.read()
    except:
        return False
        
    metadata = parse_metadata(content)
    if not metadata:
        return False
        
    flags = metadata.get('flags', [])
    if 'module' in flags:
        return True
        
    features = metadata.get('features', [])
    for feature in features:
        if feature in UNSUPPORTED_FEATURE_EXACT:
            return True
            
    return False

files = []
for root, dirs, filenames in os.walk('test262'):
    for filename in filenames:
        if filename.endswith('.js'):
            files.append(os.path.join(root, filename))

files.sort()
filtered_files = [f for f in files if not should_exclude(f)]

print(f"Total files: {len(filtered_files)}")
for i in [17905, 17908, 33523]:
    if i < len(filtered_files):
        print(f"Offset {i}: {filtered_files[i]}")
    else:
        print(f"Offset {i} out of range")
