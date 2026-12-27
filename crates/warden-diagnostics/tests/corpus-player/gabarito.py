#!/usr/bin/env python3
"""Gabarito das listas de mods dos logs reais (T30, W-06), lido sem usar nada do Warden.

    python3 gabarito.py          refaz mods/*.tsv (arquivo, id, versão, embutido)
    python3 gabarito.py contar   mostra as contagens de todos os logs, para conferir esperado.toml

Os testes leem os .tsv prontos; este script só serve para refazê-los ou conferi-los.
"""

import re
import sys
from pathlib import Path

HERE = Path(__file__).parent
TESTS = HERE.parent
NOT_MODS = {
    "minecraft", "java", "mcp", "fml", "forge", "neoforge",
    "fabricloader", "quilt_loader", "lowcodefml", "javafml",
}
LOGS = {
    "forge-1.7.10": "corpus-assinatura/forge-1.7.10-ticking-block-entity-thaumic/crash-reports/crash.txt",
    "forge-1.12.2": "corpus-assinatura/forge-1.12.2-jei-rendering-ingredient/crash-reports/crash.txt",
    "forge-1.20.1": "corpus-assinatura/forge-1.20.1-servidor-fastutil/crash-reports/crash.txt",
    "neoforge-1.21.1": "corpus-assinatura/neoforge-1.21.1-zume-indice/crash-reports/crash.txt",
    "fabric-1.21.1-log": "corpus-assinatura/fabric-1.21.1-log-mixin-flywheel/latest.log",
    "fabric-1.21.1-crash": "corpus-assinatura/fabric-1.21.1-entrypoint-beachparty/crash-reports/crash.txt",
    "prism-26.2": "corpus/codex-fabric-26-2-client/latest.log",
}


def rows(path):
    """(arquivo, id, versão, embutido) de cada linha da lista, na ordem do log."""
    text = (TESTS / path).read_text(encoding="utf-8", errors="replace").replace("\r", "")
    lines = text.split("\n")
    stripped = [line.strip() for line in lines]
    if "Mod List:" in stripped:
        for line in lines[stripped.index("Mod List:") + 1:]:
            old = re.match(r"\s*(.*?\.jar)\s.*\{([^@{}]+)@(\S*) \w+\}", line)
            if "|" in line:
                cells = [cell.strip() for cell in line.split("|")]
                yield cells[0], cells[2], cells[3], False
            elif old:
                yield old[1], old[2], old[3], False
            else:
                return
    elif re.search(r"^\s*\| *[ULCHIJADE]+ *\| ", text, re.M):
        for line in stripped:
            cells = [cell.strip() for cell in line.lstrip("|").split(" | ")]
            if line.startswith("|") and len(cells) > 4 and re.fullmatch("[ULCHIJADE]+", cells[0]):
                yield cells[3], cells[1], cells[2], False
    elif re.search(r"^\s*[ULCHIJADE]+\s+\S.*\{.*\} \[", text, re.M):
        for line in stripped:
            row = re.match(r"[ULCHIJADE]+\s+(.+?)\{(.*?)\} \[.*\((.*)\)$", line)
            if row:
                yield row[3], row[1], row[2], False
    elif "Fabric Mods:" in stripped:
        for line in lines[stripped.index("Fabric Mods:") + 1:]:
            row = re.match(r"(\t\t+)(\S+): (.*)$", line)
            if not row:
                return
            yield "", row[2], row[3].split(" ")[-1], len(row[1]) > 2
    elif re.search(r"Loading \d+ mods?:", text):
        start = next(i for i, line in enumerate(lines) if re.search(r"Loading \d+ mods?:", line))
        for item in lines[start].split("mods:")[-1].split(","):
            if "@" in item:
                yield "", *item.strip().split("@"), False
        for line in lines[start + 1:]:
            row = re.match(r"[\s|]*(- |\|-- |\\-- )(\S+) (\S+)(.*)", line)
            if not row:
                return
            yield "", row[2], row[3], row[1] != "- " or " via " in row[4]


def launcher_rows(path):
    """A lista de arquivos do Prism, que vem antes da do jogo."""
    lines = (TESTS / path).read_text(encoding="utf-8", errors="replace").replace("\r", "").split("\n")
    for line in lines[lines.index("Mods:") + 1:]:
        row = re.match(r"\s*\[(.+?)\] (.+)", line)
        if not row:
            return
        if row[1].strip("\ufe0f") in "✔✓xX":
            yield row[2].strip().removesuffix(".jar") + ".jar", "", "", False


def mods(name_or_path, read=rows):
    """Sem o jogo e o loader, e sem repetidos: um jar solto vale antes da cópia embutida."""
    found = {}
    for file, mod, version, nested in read(name_or_path):
        file = re.split(r"[/\\]", file)[-1]
        if mod.lower() in NOT_MODS or file == "minecraft.jar":
            continue
        key = (file or mod).lower()
        if key not in found:
            found[key] = [file, mod, version, nested]
        elif not nested:
            found[key][3] = False
    return list(found.values())


def reader(path):
    return launcher_rows if path == LOGS["prism-26.2"] else rows


def main():
    if sys.argv[1:] == ["contar"]:
        for folder in ("corpus", "corpus-assinatura"):
            for path in sorted((TESTS / folder).rglob("*")):
                name = path.relative_to(TESTS).as_posix()
                if path.suffix in (".log", ".txt") and (list_ := mods(name, reader(name))):
                    files = sum(1 for mod in list_ if mod[0])
                    nested = sum(1 for mod in list_ if mod[3])
                    print(name, files, len(list_) - files - nested, nested, sep="\t")
        return
    (HERE / "mods").mkdir(exist_ok=True)
    for name, path in LOGS.items():
        list_ = mods(path, reader(path))
        body = "".join(
            f"{file}\t{mod}\t{version}\t{'embutido' if nested else ''}\n"
            for file, mod, version, nested in list_
        )
        (HERE / "mods" / f"{name}.tsv").write_text(body, encoding="utf-8", newline="\n")


main()
