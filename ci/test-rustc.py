#!/usr/bin/env python3
"""Cargo workspace wrapper for Unix. Only the karat unit-test crate gets a selector."""

import os
from pathlib import Path
import resource
import subprocess
import sys
import time


def main():
    command = sys.argv[1:]
    if "--test" not in command or "--crate-name" not in command:
        os.execvp(command[0], command)
    if command[command.index("--crate-name") + 1] != "karat":
        os.execvp(command[0], command)

    part = Path(sys.argv[0]).name.removeprefix("karat-rustc-")
    if part != "whole":
        command += ["--cfg", "karat_test_" + part]
    features = [arg.split('"')[1] for arg in command if arg.startswith('feature="')]
    flags = [
        arg for arg in command
        if arg.startswith(("karat_work_stack=", "opt-level=", "sanitizer=", "target-feature="))
    ]
    start = time.monotonic()
    # Cargo lends rustc the jobserver's file descriptors.
    status = subprocess.call(command, close_fds=False)
    # Each wrapper waits for one compiler. Darwin reports bytes and Linux reports KiB.
    peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    if sys.platform == "darwin":
        peak //= 1024
    row = (
        f"karat --lib {part}  peak RSS {peak} KiB  {time.monotonic() - start:.1f}s  "
        f"exit {status}  features {','.join(features) or '(none)'}  {' '.join(flags)}"
    )
    print(row, file=sys.stderr)
    with (Path(os.environ["RUNNER_TEMP"]) / "karat-test-peaks").open("a", encoding="utf-8") as log:
        print(row, file=log)
    sys.exit(status if status >= 0 else 128 - status)


if __name__ == "__main__":
    main()
