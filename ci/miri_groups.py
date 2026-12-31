"""Check the source inventory, then partition libtest's expanded names into Miri processes."""

import json
import os
import re
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

HOST = "x86_64-unknown-linux-gnu"
COMMON = "triomphe,portable-atomic,serde,zeroize,bytemuck,zerocopy"
FEATURES = {
    "common": COMMON,
    "db": COMMON + ",postgres-types,sqlx-postgres,diesel-postgres,diesel-mysql,diesel-mariadb",
    "extra": COMMON + ",arbitrary,proptest,quickcheck,rand,alloy-primitives,borsh,schemars,eip55,bs58",
    "maths": COMMON + ",maths,num-traits",
    "codecs": COMMON + (
        ",rkyv,ndarray,num-bigint,alloy-rlp,parity-scale-codec,subtle,borsh,wasm,bs58,eip55"
        ",rust-decimal,bigdecimal"
    ),
}

# A source inherits its root's part. The decimal bridge needs the float oracle, which
# in turn uses the generators in sample::tests. Integration binaries compile separately.
PARTS = {
    "integers": {"integer", "layout", "aliases", "width", "rounding"},
    "floats": {
        "float", "decimal", "maths", "arbitrary", "proptest", "quickcheck", "sample", "rand",
    },
    "storage": {
        "int", "archive", "atomic", "bytes", "db", "hash", "ndarray", "num_bigint",
        "python", "rlp", "scale", "serde", "subtle", "wasm",
    },
}


def part_of(module):
    if module.startswith("@"):
        return "integration"
    root = module.partition("::")[0]
    parts = [part for part, roots in PARTS.items() if root in roots]
    if len(parts) != 1:
        sys.exit(f"Expected one library part for {module}, got {parts}")
    return parts[0]


def sources():
    """One key per file, including files whose features are off in this build."""
    for path in Path("src").rglob("*.rs"):
        # The definitions here expand at limb_layer_tests! in each instance.
        if path == Path("src/int/limb_layer/tests.rs"):
            continue
        text = path.read_text(encoding="utf-8")
        if not re.search(r"^\s*(?:#\[test\]|limb_layer_tests!\()", text, re.M):
            continue
        parts = list(path.with_suffix("").parts[1:])
        if parts[-1] == "mod":
            parts.pop()
        if "tests" not in parts and re.search(r"^mod tests \{", text, re.M):
            parts.append("tests")
        yield "::".join(parts)

    for path in Path("tests").rglob("*.rs"):
        # trybuild compiles the fixtures as separate programs.
        if path.parts[1] == "ui":
            continue
        text = path.read_text(encoding="utf-8")
        if len(path.parts) == 2 or re.search(r"^\s*#\[test\]", text, re.M):
            yield "@" + "::".join(path.with_suffix("").parts[1:])


def read_groups():
    groups = {}
    unsafe_groups = {}
    reading_unsafe = False
    for row in sys.stdin:
        if row.strip() == "---":
            if reading_unsafe:
                sys.exit("Duplicate unsafe group separator")
            reading_unsafe = True
            continue
        if reading_unsafe:
            parts = row.split()
            if len(parts) != 2:
                sys.exit(f"Invalid unsafe Miri group: {row}")
            group, module = parts
            if not re.fullmatch("[1-9][0-9]*", group):
                sys.exit(f"Invalid unsafe Miri group number: {row}")
            if module in unsafe_groups:
                sys.exit(f"{module} belongs to two unsafe groups: {unsafe_groups[module]} and {group}")
            unsafe_groups[module] = group
            continue
        shard, suite, module, *filters = row.split()
        if module in groups:
            sys.exit(f"{module} belongs to two groups: {groups[module]} and {row.strip()}")
        if suite == "native":
            if shard != "-" or filters:
                sys.exit(f"Invalid native group: {row}")
        elif shard == "split":
            if suite != "common" or module != "@oracle" or filters:
                sys.exit(f"Invalid split group: {row}")
        elif suite not in FEATURES or not re.fullmatch("[1-9][0-9]*", shard):
            sys.exit(f"Invalid Miri group: {row}")
        if len(set(filters)) != len(filters):
            sys.exit(f"Duplicate filter in {row}")
        groups[module] = (shard, suite, filters)

    expected = set(sources())
    missing = sorted(expected - groups.keys())
    stale = sorted(groups.keys() - expected)
    if missing or stale:
        sys.exit(f"Missing Miri groups: {missing}\nUnknown Miri groups: {stale}")
    for module in groups:
        part_of(module)

    for module in unsafe_groups:
        if module not in groups:
            sys.exit(f"Unknown unsafe Miri module: {module}")
        shard, suite, _ = groups[module]
        if suite == "native" or shard == "split":
            sys.exit(f"Unsafe Miri module {module} is not a runnable Miri row")
    unsafe_shards = sorted({int(n) for n in unsafe_groups.values()})
    if not unsafe_shards or unsafe_shards != list(range(1, len(unsafe_shards) + 1)):
        sys.exit(f"Expected consecutive unsafe groups from 1, got {unsafe_shards}")
    return groups, unsafe_groups, unsafe_shards


def owner(groups, binary, test):
    # Libtest names omit the integration binary. A file may declare further inline modules.
    path = f"{binary}::{test}" if binary else test
    module = path.rpartition("::")[0]
    while module:
        if module in groups:
            return module
        module = module.rpartition("::")[0]
    sys.exit(f"No Miri group for {path}")


def compare(groups, directory):
    """Check expanded libtest names, including ignored tests and multiplicities."""

    def listing(part):
        text = (directory / part).read_text(encoding="utf-8")
        names = Counter(re.findall(r"^(.+): test$", text, re.M))
        if not names or any(count != 1 for count in names.values()):
            sys.exit(f"Empty or duplicate test listing for {part}")
        return names

    whole = listing("whole")
    print(f"whole: {len(whole)} tests")
    union = Counter()
    for part in PARTS:
        names = listing(part)
        print(f"{part}: {len(names)} tests ({len(names) / len(whole):.1%})")
        for name in names:
            expected = part_of(owner(groups, "", name))
            if part != expected:
                sys.exit(f"{name} belongs to {expected}, listed in {part}")
        union.update(names)
    if union != whole:
        sys.exit(f"Missing tests: {whole - union}\nExtra or repeated tests: {union - whole}")


def processes(module, names):
    # On i686 the address space that libtest threads consume is not recovered between tests.
    # Keep the two large inline modules and the generated integer families separate.
    prefixes = {
        "int::tests": ("float::", "limbs::"),
        "integer::tests": ("int_", "uint_"),
    }
    buckets = defaultdict(list)
    for name in names:
        prefix = next(
            (p for p in prefixes.get(module, ()) if name.startswith(module + "::" + p)), ""
        )
        buckets[prefix].append(name)
    # Bound the argument list and split even a large macro expansion on a 32-bit target.
    for bucket in buckets.values():
        for start in range(0, len(bucket), 128):
            yield bucket[start : start + 128]


def run_batch(command, names, env=None):
    print(f"Running {len(names)} tests from {names[0]}", flush=True)
    total = None
    args = command + ["--exact", *names]
    with subprocess.Popen(args, stdout=subprocess.PIPE, text=True, env=env) as run:
        for line in run.stdout:
            print(line, end="", flush=True)
            match = re.match(r"^test result: ok\. (\d+) passed; 0 failed; (\d+) ignored;", line)
            if match:
                # Existing cfg_attr ignores on i686 are still in --list.
                total = sum(map(int, match.groups()))
        if run.wait():
            sys.exit(f"Miri failed in the batch starting with {names[0]}")
        if total != len(names):
            sys.exit(f"Expected {len(names)} tests, got {total}")


def run_binaries(groups, target, binaries, shard=None, count=None):
    cargo = ["cargo", "miri", "test", "--target", target]
    harness = ["--", "--color", "never", "--format", "pretty", "--test-threads=1"]
    for (suite, binary), modules in binaries.items():
        selector = ["--test", binary[1:]] if binary else ["--lib"]
        command = cargo + ["--features", FEATURES[suite]] + selector + harness
        listing = subprocess.check_output(command + ["--list"], text=True)
        tests = defaultdict(list)
        for name in re.findall(r"^(.+): test$", listing, re.M):
            tests[owner(groups, binary, name)].append(name)

        for module in modules:
            names = tests[module]
            if groups[module][0] == "split":
                names = sorted(names)[int(shard) - 1 :: count]
            if not names:
                sys.exit(f"No tests in {module} with {FEATURES[suite]}")
            filters = groups[module][2]
            if filters:
                prefix = module[len(binary):].lstrip(":")
                selected = [(prefix + "::" if prefix else "") + name for name in filters]
                missing = sorted(set(selected) - set(names))
                if missing:
                    sys.exit(f"Unknown filters in {module}: {missing}")
                names = selected
            for batch in processes(module, names):
                run_batch(command, batch)

        if binary == "@allocations" and target == HOST:
            # With no stack budget these operations allocate temporary limbs even at small
            # widths. Watch the blocks before deallocation, including the PostgreSQL groups.
            flags = os.environ["RUSTFLAGS"] + ' --cfg karat_work_stack="0"'
            memory = ["--no-default-features", "--features", "alloc,small-stack,zeroize,postgres-types"]
            run_batch(
                cargo + memory + selector + harness,
                [
                    "work_stack_matches_cfg",
                    "working_space::inline_twin_working_space",
                    "zeroize_allocations::working_space_drop_zeroize_adds_zero_allocations",
                    "zeroize_allocations::the_groups_of_a_numeric_are_zeroed_before_they_are_freed",
                ],
                env=dict(os.environ, RUSTFLAGS=flags),
            )


def run_shard(groups, target, shard, count):
    binaries = defaultdict(list)
    for module, (number, suite, _) in groups.items():
        if suite == "native" or (suite != "common" and target != HOST):
            continue
        # The oracle's num-bigint and proptest allocations exhaust i686. Its crate-level cfg
        # omits the entire binary under 32-bit Miri. It runs on the four 64-bit targets.
        if module == "@oracle" and target == "i686-unknown-linux-gnu":
            continue
        if number not in (shard, "split"):
            continue
        binary = module.partition("::")[0] if module.startswith("@") else ""
        # Include the allocation counts for the 307-digit inline layout, Box, Rc and both Arcs,
        # and the mode-free Rounded functions, alongside the ordinary tests in these binaries.
        if target == HOST and binary in ("@allocations", "@rounded"):
            suite = "maths"
        binaries[suite, binary].append(module)
    run_binaries(groups, target, binaries, shard, count)


def run_unsafe(groups, unsafe_groups, target, group):
    binaries = defaultdict(list)
    for module, number in unsafe_groups.items():
        if number != group:
            continue
        _, suite, _ = groups[module]
        if suite != "common" and target != HOST:
            continue
        binary = module.partition("::")[0] if module.startswith("@") else ""
        if target == HOST and binary in ("@allocations", "@rounded"):
            suite = "maths"
        binaries[suite, binary].append(module)
    run_binaries(groups, target, binaries)


def main():
    groups, unsafe_groups, unsafe_shards = read_groups()
    if sys.argv[1] == "--compare":
        compare(groups, Path(sys.argv[2]))
        return
    if sys.argv[1] == "--parts":
        for module in sorted(groups):
            print(part_of(module), module)
        return
    shards = sorted(
        {int(n) for n, suite, _ in groups.values() if suite == "common" and n != "split"}
    )
    if not shards or shards != list(range(1, len(shards) + 1)):
        sys.exit(f"Expected consecutive shards from 1, got {shards}")
    for number, suite, _ in groups.values():
        if suite != "native" and number != "split" and int(number) not in shards:
            sys.exit(f"No common shard {number} for {suite}")
    if sys.argv[1] == "--check-unsafe":
        if len(sys.argv) == 3 and sys.argv[2] not in map(str, unsafe_shards):
            sys.exit(f"Expected an unsafe group in {unsafe_shards}, got {sys.argv[2]}")
        print(json.dumps(unsafe_shards))
        return
    if sys.argv[1] == "--unsafe":
        if len(sys.argv) != 4 or sys.argv[3] not in map(str, unsafe_shards):
            sys.exit(f"Expected an unsafe group in {unsafe_shards}, got {sys.argv[3:]}")
        run_unsafe(groups, unsafe_groups, sys.argv[2], sys.argv[3])
        return
    if len(sys.argv) == 3 and sys.argv[2] not in map(str, shards):
        sys.exit(f"Expected a shard in {shards}, got {sys.argv[2]}")
    if sys.argv[1] == "--check":
        print(json.dumps(shards))
    else:
        run_shard(groups, sys.argv[1], sys.argv[2], len(shards))


if __name__ == "__main__":
    main()
