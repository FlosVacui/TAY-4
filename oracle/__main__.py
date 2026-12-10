"""python -m oracle <команда> '<json>' | @файл.json | -"""
import json
import sys

from .cli import run, COMMANDS


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    if not argv or argv[0] in ("-h", "--help"):
        print(__doc__.strip())
        print("Команды:", ", ".join(sorted(COMMANDS)))
        return 0
    cmd = argv[0]
    src = argv[1] if len(argv) > 1 else "{}"
    try:
        if src == "-":
            text = sys.stdin.read()
        elif src.startswith("@"):
            with open(src[1:], encoding="utf-8-sig") as fh:
                text = fh.read()
        else:
            text = src
        req = json.loads(text)
        if not isinstance(req, dict):
            raise ValueError("запрос должен быть объектом JSON")
        res = run(cmd, req)
    except Exception as exc:  # любая ошибка — ответ JSON, код 2
        print(json.dumps({"error": str(exc) or type(exc).__name__,
                          "type": type(exc).__name__}, ensure_ascii=False))
        return 2
    print(json.dumps(res, ensure_ascii=False, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
