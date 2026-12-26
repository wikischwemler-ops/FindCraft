"""Creates neutral demo files: python demo_files.py D:\\demo  (the folder must not exist)"""
import os, sys, time, zipfile

r = sys.argv[1].replace("\\", "/").rstrip("/") + "/"
if os.path.exists(r):
    sys.exit(f"{r} already exists")
now = time.time()
hexa = lambda c, n: (":10000000AABBCC%s\n:00000001FF\n" % c) * n
f = {  # file: (content, age in days)
    "firmware/build/firmware-1.0.hex": (hexa("DD", 300), 40),
    "firmware/build/firmware-1.1.hex": (hexa("EE", 340), 2),
    "firmware/build/bootloader.hex": (":020000040800F2\n" * 90, 400),
    "firmware/build/firmware.bin": ("\0\1\2" * 900, 2),
    "firmware/src/main.c": ('#include "uart.h"\n\nint main(void)\n{\n    uart_init(115200);\n    // TODO: enable the watchdog\n    for (;;) {\n        uart_poll();\n    }\n}\n', 1),
    "firmware/src/uart.c": ('#include "uart.h"\n\nvoid uart_init(int baud)\n{\n    /* TODO: check the baud rate */\n    set_baud(baud);\n}\n\n// TODO: use DMA instead of polling\n', 5),
    "firmware/src/uart.h": ("#pragma once\nvoid uart_poll(void); // TODO: rename\n", 70),
    "firmware/src/timer.c": ("void timer_init(void) {}\n", 9),
    "docs/notes.txt": ("Buffer size: 512\nTODO: repeat the measurement\n", 0),
    "docs/manual.md": ("# Manual\n\nTODO: add pictures\n", 12),
    "tools/flash.py": ('import sys\n\n# TODO: find the port automatically\nPORT = "COM3"\n', 200),
}
for i in range(60):
    f["logs/run-%02d.log" % i] = ("ok\n", i)
for k, (v, d) in f.items():
    os.makedirs(os.path.dirname(r + k), exist_ok=True)
    with open(r + k, "w", encoding="utf8", newline="\n") as o:
        o.write(v)
    os.utime(r + k, (now - d * 86400,) * 2)
with zipfile.ZipFile(r + "docs/requirements.docx", "w") as z:
    z.writestr("word/document.xml", "<w:document><w:p><w:t>Requirements</w:t></w:p><w:p><w:t>TODO: agree on the acceptance test</w:t></w:p></w:document>")
