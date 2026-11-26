import os
import sys

import pefile


def main(exe, extra_dirs):
    paths = [os.path.dirname(exe)] + extra_dirs + [r"C:\Windows\System32"]

    def resolve(name):
        for d in paths:
            p = os.path.join(d, name)
            if os.path.exists(p):
                return p
        return None

    seen = set()
    problems = 0

    def check(path, depth=0):
        nonlocal problems
        if path in seen or depth > 4:
            return
        seen.add(path)
        try:
            pe = pefile.PE(path, fast_load=True)
            pe.parse_data_directories(
                directories=[
                    pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_IMPORT"],
                    pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT"],
                ]
            )
        except Exception as e:
            print("  " * depth, "PARSE ERR", path, e)
            return
        entries = list(getattr(pe, "DIRECTORY_ENTRY_IMPORT", []))
        entries += list(getattr(pe, "DIRECTORY_ENTRY_DELAY_IMPORT", []))
        for entry in entries:
            dll = entry.dll.decode()
            target = resolve(dll)
            if not target:
                print("  " * depth, "MISSING DLL", dll, "<-", os.path.basename(path))
                problems += 1
                continue
            try:
                tpe = pefile.PE(target, fast_load=True)
                tpe.parse_data_directories(
                    directories=[pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_EXPORT"]]
                )
                exports = set()
                if hasattr(tpe, "DIRECTORY_ENTRY_EXPORT"):
                    exports = {
                        e.name.decode()
                        for e in tpe.DIRECTORY_ENTRY_EXPORT.symbols
                        if e.name
                    }
                for imp in entry.imports:
                    name = imp.name.decode() if imp.name else f"#{imp.ordinal}"
                    if imp.name and name not in exports:
                        print(
                            "  " * depth,
                            "MISSING EXPORT",
                            dll,
                            name,
                            "<-",
                            os.path.basename(path),
                        )
                        problems += 1
            except Exception as e:
                print("  " * depth, "EXPORT ERR", dll, e)
            check(target, depth + 1)

    check(exe)
    print("checked", len(seen), "modules,", problems, "problems")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2:])
