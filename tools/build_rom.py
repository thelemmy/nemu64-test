import argparse
import subprocess
from pathlib import Path

if __package__:
    from .configure_rom import configure_rom
else:
    from configure_rom import configure_rom


def build_rom(elf: Path) -> None:
    subprocess.run(["nust64", "--elf", str(elf)], check=True)
    configure_rom(elf.with_suffix(".z64"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("elf", type=Path)
    build_rom(parser.parse_args().elf)
