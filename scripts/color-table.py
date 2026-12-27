# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Print the ANSI color table used in the documentation screenshots."""

foregrounds = ["m", "1m"] + [
    foreground for color in range(30, 38) for foreground in (f"{color}m", f"1;{color}m")
]

for backgrounds in (range(40, 48), range(100, 108)):
    print("\n         def" + "".join(f"{color}m".rjust(8) for color in backgrounds))
    for foreground in foregrounds:
        print(f" {foreground:>5} \033[{foreground}  gYw  ", end="")
        for background in backgrounds:
            print(f" \033[{foreground}\033[{background}m  gYw  \033[0m", end="")
        print()
