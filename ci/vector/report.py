"""Lists the packed instructions of each function of this package, from the assembly that the compiler
wrote: `report.py <title> <file.s>`. It fails if it does not find a function, and never because of a
count."""

import re
import sys

NAMES = [
    "f32_to_bf16",
    "f32_to_f16",
    "f32_to_f8e4m3",
    "bf16_to_f32",
    "f16_to_f32",
    "f8e4m3_to_f32",
]

# Additions, multiplications, comparisons and shifts on whole vectors, and the moves between lanes of
# different widths. The scalar forms end in `ss` or work on other registers.
PACKED = re.compile(
    r"v?(addps|subps|mulps|cmp\w*ps|ps[lr]ld|p(add|sub)d|pcmp(eq|gt)d|p(max|min)[su]d"
    r"|punpck\w+|pack\w+|pmov[sz]x\w+)"
)


def bodies(assembly):
    """The mnemonics of each function in NAMES. A symbol holds the name after its length."""
    found, name = {}, None
    for line in assembly.splitlines():
        label = re.match(r'"?([\w.$]+)"?:', line)
        if label:
            for candidate in NAMES:
                if f"{len(candidate)}{candidate}" in label[1]:
                    name = candidate
                    found[name] = []
        elif ".cfi_endproc" in line:
            name = None
        elif name and re.match(r"\s+[a-z]", line):
            found[name].append(line.split()[0])
    return found


def main():
    title, path = sys.argv[1:]
    with open(path) as file:
        found = bodies(file.read())
    print(f"{title}:")
    for name in NAMES:
        if name not in found:
            sys.exit(f"no function {name} in {path}")
        packed = [word for word in found[name] if PACKED.fullmatch(word)]
        counts = ", ".join(f"{packed.count(word)} {word}" for word in sorted(set(packed)))
        print(f"  {name}: {len(packed)} of {len(found[name])} instructions packed: {counts or 'none'}")


main()
