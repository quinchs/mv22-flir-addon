import re
import struct
import sys
from pathlib import Path

import capstone
import pefile

if len(sys.argv) != 2:
    sys.exit("usage: check-dcs.py <DCS folder>\\bin")
BIN = Path(sys.argv[1])
SRC = Path(__file__).resolve().parent.parent / "camera" / "src"

MD = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_64)
passed = 0
new_builds = []
failed = []


def check(name, ok, detail="", label="Found in DCS"):
    global passed
    if ok:
        passed += 1
        return
    failed.append(name)
    print(f"FAIL  {name}")
    if detail != "":
        print(f"      {label}:")
        print("\n".join(f"        {line}" for line in str(detail).splitlines()))


def constants_in(name):
    for file, values in (("dcs.rs", const), ("registry.rs", core_const)):
        for word in re.findall(r"\w+", name):
            if word in values:
                yield f"{word} is {values[word]:#x} in src\\camera\\src\\{file}"


def finish():
    if not failed and not new_builds:
        print(f"All {passed} checks passed.")
        sys.exit(0)
    if failed:
        print(f"""
DCS HAS CHANGED SOMETHING THE ADD-ON DEPENDS ON

{len(failed)} failed, {passed} passed. The add-on's code has to be updated before it can work with this DCS.

What no longer matches:""")
        for name in failed:
            print(f"  - {name}")
            for line in constants_in(name):
                print(f"      {line}")
        print("""
What to do:
  1. Correct each one in the file named. The details above show what DCS has now: sometimes the new
     value itself, otherwise the DCS code to read it from.
  2. Run the build again, until only new DCS files are reported.""")
        if new_builds:
            print("""
The DCS files are new too. Don't add them to BUILDS yet: that turns the add-on on, and with wrong
values it can crash DCS.""")
    else:
        print(f"""
THIS DCS VERSION ISN'T ON THE ADD-ON'S LIST YET

This is normal after a DCS update. The add-on only runs on DCS files it knows, and {len(new_builds)} of them changed.
The other {passed} checks passed: everything the add-on uses in DCS is still where it expects it.

What to do:
  1. Open src\\camera\\src\\dcs.rs and find the list called BUILDS, near the top.
  2. Add {"this line" if len(new_builds) == 1 else "these lines"} to it:
""")
        for line in new_builds:
            print(f"    {line}")
        print("""
     Lines for older DCS versions can stay. The add-on then works on those too.
  3. Run the build again.""")
    sys.exit(1)


def stopped(kind, error, trace):
    sys.__excepthook__(kind, error, trace)
    failed.append(f"the check couldn't finish: {kind.__name__}: {error}")
    try:
        finish()
    except SystemExit:
        pass


class Dll:
    def __init__(self, name):
        self.pe = pefile.PE(str(BIN / name), fast_load=True)
        self.pe.parse_data_directories([0, 3])
        self.base = self.pe.OPTIONAL_HEADER.ImageBase
        self.build = (self.pe.FILE_HEADER.TimeDateStamp, self.pe.OPTIONAL_HEADER.SizeOfImage)
        self.exports = {s.name.decode(): s.address for s in self.pe.DIRECTORY_ENTRY_EXPORT.symbols if s.name}
        text = next(s for s in self.pe.sections if s.Name.startswith(b".text"))
        self.text_at, self.text = text.VirtualAddress, text.get_data()
        self.functions = {f.struct.BeginAddress: f.struct.EndAddress for f in getattr(self.pe, "DIRECTORY_ENTRY_EXCEPTION", [])}

    def pointer(self, at):
        return struct.unpack("<Q", self.pe.get_data(at, 8))[0] - self.base

    def is_code(self, at):
        return self.text_at <= at < self.text_at + len(self.text)

    def code(self, at, size):
        lines = []
        for i in MD.disasm(self.pe.get_data(at, size), at):
            text = f"{i.mnemonic} {i.op_str}"
            m = re.search(r"\[rip ([+-]) (0x[0-9a-f]+)\]", text)
            if m:
                text += f" ; @{i.address + i.size + int(m[1] + m[2], 16):#x}"
            lines.append(text)
        return "\n".join(lines)

    def function(self, at, size=0x300):
        if at in self.functions:
            return self.code(at, self.functions[at] - at)
        code = self.code(at, size)
        return code.split("\nret", 1)[0]


source = (SRC / "dcs.rs").read_text(encoding="utf8")
const = {n: int(v, 0) for n, v in re.findall(r"const (\w+): usize = (\w+);", source)}
export = dict(re.findall(r'const (\w+): &CStr\s*=\s*c"([^"]+)";', source))
registry = (SRC / "registry.rs").read_text(encoding="utf8") if (SRC / "registry.rs").exists() else ""
core_const = {n: int(v, 0) for n, v in re.findall(r"const (\w+): usize = (\w+);", registry)}
core_export = dict(re.findall(r'const (\w+): &CStr\s*=\s*c"([^"]+)";', registry))

sys.excepthook = stopped
cockpit, visual, graphics, core = (Dll(n) for n in ("CockpitBase.dll", "Visualizer.dll", "GraphicsVista.dll", "edCore.dll"))

builds = [(n, int(t, 16), int(s, 16)) for n, t, s in re.findall(r'\("(\w+\.dll)", (0x\w+), (0x\w+)\)', source)]
for name, dll in (("CockpitBase.dll", cockpit), ("Visualizer.dll", visual), ("GraphicsVista.dll", graphics),
                  ("edCore.dll", core)):
    if (name, *dll.build) in builds:
        passed += 1
    else:
        new_builds.append(f'("{name}", 0x{dll.build[0]:08X}, 0x{dll.build[1]:X}),')

missing = [n for n in export.values() if n not in cockpit.exports]
check(f"{len(export)} CockpitBase exports", export and not missing, "\n".join(missing), "Missing from DCS")
missing = [n for n in core_export.values() if n not in core.exports]
check(f"{len(core_export)} edCore exports", core_export and not missing, "\n".join(missing), "Missing from DCS")
if failed:
    finish()  # the checks below need those exports


def at(name):
    return cockpit.exports[export[name]]


def check_slot(name, slot, table, count, functions):
    found = [hex(8 * n) for n in range(count) if cockpit.pointer(table + 8 * n) in functions]
    check(name, hex(const[slot]) in found, f"{slot} should be {' or '.join(found)}" if found else "not in the table")


table = at("INDICATOR_TABLE")
count = next(n for n in range(200) if not cockpit.is_code(cockpit.pointer(table + 8 * n)))
check("INDICATOR_SLOTS", count == const["INDICATOR_SLOTS"], count)
for slot, name in (("SLOT_INITIALIZE", "INITIALIZE"), ("SLOT_DRAW_TO_TARGET", "DRAW_TO_TARGET"),
                   ("SLOT_CONTROL", "CONTROL"), ("SLOT_GET_CAMERA", "GET_CAMERA")):
    check_slot(slot, slot, table, count, [at(name)])
# control, the condition and the settings are stubs shared with other functions in the base, so a
# class that has its own shows which slot is which.
gun = cockpit.exports["??_7ccK14GunSight@cockpit@@6BccContextRelatedObject@1@@"]
check_slot("SLOT_CONTROL by ccK14GunSight", "SLOT_CONTROL", gun, count,
           [cockpit.exports["?control@ccK14GunSight@cockpit@@UEAAXXZ"]])
board = cockpit.exports["??_7ccKneeboard@cockpit@@6BccContextRelatedObject@1@@"]
for slot, start in (("SLOT_GET_CONDITION", "?get_screen_condition@ccKneeboard@"),
                    ("SLOT_GET_SCREEN_PARAMS", "?get_screen_params@ccKneeboard@")):
    own = [a for n, a in cockpit.exports.items() if n.startswith(start)]
    check_slot(f"{slot} by ccKneeboard", slot, board, count, own)
code = cockpit.function(cockpit.pointer(table + const["SLOT_DELETING_DTOR"]))
check("SLOT_DELETING_DTOR and SIZEOF_INDICATOR",
      f"mov edx, {const['SIZEOF_INDICATOR']:#x}\n" in code and f"@{at('INDICATOR_DTOR'):#x}" in code, code)
code = cockpit.code(at("GET_CAMERA"), 0x1A0)
check("INDICATOR_CAMERA", re.search(rf"lea rax, \[r\w+ \+ {const['INDICATOR_CAMERA']:#x}\]", code), code)
code = cockpit.code(at("GET_RENDER_TARGET"), 7)
check("GET_RENDER_TARGET reads one field", re.fullmatch(r"mov eax, dword ptr \[rcx \+ 0x[0-9a-f]+\]\nret ", code), code)
makes = [cockpit.function(b, e - b) for b, e in cockpit.functions.items() if e - b < 0x60]
makes = [c for c in makes if f"call {at('INDICATOR_CTOR'):#x}" in c and f"mov ecx, {const['SIZEOF_INDICATOR']:#x}\n" in c]
check("INDICATOR_IDENTIFIER", makes and all(
    re.search(rf"mov qword ptr \[r\w+ \+ {const['INDICATOR_IDENTIFIER']:#x}\], r\w+", c) for c in makes), len(makes))
code = cockpit.function(at("GET_FLIR_TECHNIQUE"), 0x20)
stored = re.search(r"mov eax, dword ptr \[rip.*@(0x[0-9a-f]+)", code)
technique = struct.unpack("<i", cockpit.pe.get_data(int(stored[1], 16), 4))[0] if stored else None
check("the infrared technique draws infrared", technique in (2, 7, 11), technique)

table = at("PLATFORM_TABLE")
count = next(n for n in range(200) if not cockpit.is_code(cockpit.pointer(table + 8 * n)))
check("PLATFORM_SLOTS", count == const["PLATFORM_SLOTS"], count)
for slot, name in (("PLATFORM_SLOT_FILL_CAMERA", "PLATFORM_FILL_CAMERA"), ("PLATFORM_SLOT_SET_MOUNT", "PLATFORM_SET_MOUNT"),
                   ("PLATFORM_SLOT_SET_CARRIER", "PLATFORM_SET_CARRIER")):
    check_slot(slot, slot, table, count, [at(name)])
# The rangefinder is built as a platform with its next part straight after.
code = cockpit.code(cockpit.exports["??0avRangefinder@cockpit@@QEAA@XZ"], 0x30)
size = re.search(rf"call {at('PLATFORM_CTOR'):#x}\nnop \nlea rcx, \[rdi \+ (0x[0-9a-f]+)\]", code)
check("SIZEOF_PLATFORM", size and int(size[1], 16) == const["SIZEOF_PLATFORM"], code)
code = cockpit.function(at("PLATFORM_SET_CARRIER"))
check("set_carrier takes the aircraft OWN_UNIT_BASE below its link", f"lea rbx, [rdx + {const['OWN_UNIT_BASE']:#x}]" in code, code)
code = cockpit.function(at("PLATFORM_SET_MOUNT"))
wanted = [0, 8, 0x10, 0x20, 0x28, 0x30, 0x40, 0x48, 0x50, 0x60, 0x68, 0x70]
found = [int(o or "0", 16) for o in re.findall(r"mov rax, qword ptr \[rdx(?: \+ (0x[0-9a-f]+|8))?\]", code)]
check("the mount is four rows of doubles", found == wanted, found)

code = cockpit.function(at("PLATFORM_FILL_CAMERA"))
rows, position = const["CAMERA_ROWS"], const["CAMERA_POSITION"]
wanted = [r + 4 * i for r in (rows, rows + 0x10, rows + 0x20, position) for i in range(3)]
found = [int(o, 16) for o in re.findall(r"movss dword ptr \[rbx \+ (0x[0-9a-f]+)\]", code)]
check("CAMERA_ROWS and CAMERA_POSITION", found == wanted, [hex(f) for f in found])
check("CAMERA_DIRTY", f"mov byte ptr [rbx + {const['CAMERA_DIRTY']:#x}], 1" in code, code)
sensor = cockpit.function(cockpit.exports["?fill_camera@avTVSensor@cockpit@@UEBAXAEAVCamera@Graphics@@@Z"])
for name in ("CAMERA_FOV_H", "CAMERA_FOV_V", "CAMERA_ASPECT"):
    check(name, re.search(rf"dword ptr \[r\w+ \+ {const[name]:#x}\], ", sensor), sensor)
lens = [a for n, a in graphics.exports.items() if n.startswith("?getProjectionDesc@Camera@Graphics@@")]
code = graphics.code(lens[0], 0xF0) if lens else ""
check("CAMERA_TYPE, and type 0 uses the field of view",
      "mov r8d, dword ptr [rcx]\n" in code and "test r8d, r8d\nje" in code and all(f"{const[n]:#x}]" in code for n in ("CAMERA_FOV_H", "CAMERA_ASPECT")), code)

code = cockpit.function(cockpit.exports["ed_cockpit_get_self_coordinates"])
check("CONTEXTS, OWN_UNIT_LINK, OWN_UNIT_BASE",
      f"@{at('CONTEXTS'):#x}" in code and re.search(
          rf"mov (r\w+), qword ptr \[rax \+ {const['OWN_UNIT_LINK']:#x}\](?s:.*)lea rcx, \[\1 - {const['OWN_UNIT_BASE']:#x}\]", code), code)

found = False
for m in re.finditer(rb"\xf3\x0f\x2c\x00", visual.text):
    here = visual.text_at + m.start()
    code = visual.code(here, 0x90)
    if code.startswith("cvttss2si eax, dword ptr [rax]\nmov dword ptr [rsi + 0xe8], eax"):
        order = re.findall(r"(?:mov edx, (\d)|(xor edx, edx))\n", code)
        found = [int(a or 0) for a, _ in order] == [6, 4, 3, 2, 0] and all(
            f"[rsi + {o}]" in code for o in ("0xec", "0xf0", "0xf4", "0xf8", "0xfc"))
        break
check("the infrared settings' places", found)

if registry:
    names = {a: n for n, a in core.exports.items()}
    code = core.function(core.exports[core_export["ADD_IDENTIFIER"]])
    check("a factory's list is at +0x10", "lea r14, [rcx + 0x10]" in code, code)
    code = core.function(core.exports[core_export["GET_REGISTRY"]])
    refs = core_const["MANAGER_REFS"]
    check("MANAGER_REFS", f"sub dword ptr [rcx + {refs}], 1" in code, code)
    make = core.exports["?createInstance@FactoryManager@Common@@UEAAPEAVIdentifiable@2@AEBVIdentifier@2@@Z"]
    code = cockpit.function(cockpit.exports[
        "?create@ccCockpitContext@cockpit@@QEAAPEAVccContextRelatedObject@2@AEBV?$basic_string@D@ed@@@Z"])
    slot = core_const["MANAGER_CREATE_INSTANCE"]
    holds = struct.pack("<Q", core.base + make) in core.pe.get_memory_mapped_image()
    check("MANAGER_CREATE_INSTANCE", holds and f"call qword ptr [rax + {slot:#x}]" in code, code)

finish()
