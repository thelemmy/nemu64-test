import argparse
from pathlib import Path

ROM_MAGIC = b"\x80\x37\x12\x40"
SRAM_256K = 0x30

def configure_rom(path: Path) -> None:
    rom = bytearray(path.read_bytes())
    if len(rom) < 0x40 or rom[:4] != ROM_MAGIC:
        raise ValueError(f"{path} is not a valid big-endian N64 ROM")

    rom[0x3C:0x3E] = b"ED"
    rom[0x3F] = SRAM_256K
    path.write_bytes(rom)

def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("rom", type=Path)
    configure_rom(parser.parse_args().rom)

if __name__ == "__main__":
    main()
