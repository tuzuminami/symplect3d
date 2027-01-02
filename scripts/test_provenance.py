"""Exercise the public CLI against isolated, synthetic source trees."""

import gzip
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest import mock
import zipfile


ROOT = Path(__file__).resolve().parents[1]
SCRIPT = "scripts/check_provenance.py"
REGISTER = "compliance/sources.json"
NOTICES = "THIRD_PARTY_NOTICES.md"
DEPENDENCIES = "LICENSES/dependencies.txt"
SPEC = importlib.util.spec_from_file_location("check_provenance", ROOT / SCRIPT)
GATE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GATE)


class ProvenanceTest(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.notices = self.root / NOTICES
        self.register = self.root / REGISTER
        self.record = json.loads((ROOT / REGISTER).read_text(encoding="utf-8"))
        self.sources = self.record["sources"]
        nat = self.sources["NAT"]
        for name in (SCRIPT, "LICENSE", "LICENSES/Arm-MIT.txt", "LICENSES/NatuPy-MIT.txt",
                     NOTICES, DEPENDENCIES, *nat["files"], *nat["assets"]):
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, path)
        self.write("src/math/portable.rs", "// " + self.sources["ARM"]["copyright"])
        self.asset = "docs/images/test.svg"
        self.write(self.asset, "<svg/>")
        self.record["inventory"]["files"] = {self.asset: hashlib.sha256(b"<svg/>").hexdigest()}
        self.save()

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def save(self):
        self.write(REGISTER, json.dumps(self.record))

    def cli(self, error=None, mode="--check", *args):
        result = subprocess.run([sys.executable, SCRIPT, mode, *args], cwd=self.root,
                                text=True, capture_output=True)
        self.assertEqual(result.returncode, int(error is not None), result.stderr)
        if error:
            self.assertIn(error, result.stderr)
            self.assertNotIn("Traceback", result.stderr)
        return result

    def test_generate_is_stable_and_matches_checked_in_credits(self):
        expected = self.notices.read_bytes()
        self.notices.unlink()
        self.cli(mode="--generate")
        self.assertEqual(expected, self.notices.read_bytes())
        self.assertIn(b"MIT OR Apache-2.0", expected)
        for key in ("NAT", "PHY", "INT", "NEDO"):
            self.assertIn(self.sources[key]["commit"].encode(), expected)
            self.assertIn(self.sources[key]["copyright"].encode(), expected)
        self.record["sources"] = dict(reversed(list(self.sources.items())))
        self.save()
        self.cli(mode="--generate")
        self.assertEqual(expected, self.notices.read_bytes())
        self.cli()

    def test_stale_or_missing_notices(self):
        self.notices.unlink()
        self.cli("missing or stale")
        self.notices.write_bytes(b"stale")
        self.cli("missing or stale")
        self.assertEqual(self.notices.read_bytes(), b"stale")
        self.cli(mode="--generate")
        self.cli()

    def test_register_changes_require_regeneration(self):
        self.sources["INT"]["description"] = "New credit."
        self.save()
        self.cli("missing or stale")
        self.cli(mode="--generate")
        self.assertIn(b"New credit.", self.notices.read_bytes())
        self.cli()

    def test_gpl_header_and_documentation(self):
        license_id = "GPL" + "-3.0-only"
        self.write("notes.md", "A discussion of " + license_id)
        self.cli()
        self.write("sample.rs", "// SPDX-License-Identifier: " + license_id)
        self.cli("prohibited GPL license")
        self.write("sample.rs", "// GNU General " + "Public License")
        self.cli("prohibited GPL license")

    def test_prohibited_origin_even_after_renaming(self):
        addon = "blender" + "/physika/addon.py"
        self.write(addon, "# synthetic fixture")
        self.cli("prohibited source")
        (self.root / addon).unlink()
        self.write("moved.py", "# Origin: " + addon)
        self.cli("prohibited source")
        self.write("moved.py", "import " + "bpy")
        self.cli("prohibited source")

    def test_blender_api_only_in_the_two_scripts_of_the_benchmark(self):
        code = "import " + "bpy\n" + "bpy" + ".data\n"
        for name in GATE.BLENDER_SCRIPTS:
            with self.subTest(name):
                GATE.check_markers(name, code)
                for text in (code + "# see blender" + "/source/tool.c\n",
                             code + "# SPDX-License-Identifier: GP" + "L-2.0-or-later\n"):
                    with self.assertRaises(ValueError):
                        GATE.check_markers(name, text)
        for name in ("benchmarks/modeling/arms/other.py", "scripts/blender_evidence.py", "src/lib.rs"):
            with self.subTest(name), self.assertRaisesRegex(ValueError, "prohibited source"):
                GATE.check_markers(name, code)

    def test_prohibited_license_in_register_cannot_regenerate(self):
        original = self.notices.read_bytes()
        self.sources["SYM"]["selected"] = "GPL" + "-3.0-only"
        self.save()
        self.cli("prohibited GPL license", "--generate")
        self.assertEqual(self.notices.read_bytes(), original)

    def test_missing_copyright_in_license(self):
        path = self.root / "LICENSE"
        path.write_bytes(path.read_bytes().replace(self.sources["SYM"]["copyright"].encode(), b""))
        self.cli("missing copyright line")

    def test_missing_source_attribution(self):
        self.write("src/math/portable.rs", "// attribution removed")
        self.cli("missing source copyright")

    def test_missing_or_unknown_owner_in_register(self):
        del self.sources["INT"]["copyright"]
        self.save()
        self.cli("missing copyright or owner")
        self.sources["INT"]["copyright"] = "Copyright (c) 2026 Unknown"
        self.save()
        self.cli("missing copyright or owner")

    def test_modified_or_missing_license_text(self):
        path = self.root / self.sources["ARM"]["license"]
        path.write_bytes(path.read_bytes().replace(b"WITHOUT WARRANTY", b"WITH WARRANTY"))
        self.cli("license hash mismatch")
        path.unlink()
        self.cli("missing license text")

    def test_new_assets_need_a_record_of_origin(self):
        self.record["inventory"]["history"].clear()
        self.save()
        self.cli("missing inventory history")

    def test_reference_cannot_silently_become_a_port(self):
        self.sources["NEDO"]["kind"] = "port"
        self.save()
        self.cli("reference only", "--generate")

    def test_skin_weight_reference_is_pinned_and_credited(self):
        reference = self.sources["RSW"]
        notices = self.notices.read_bytes()
        for expected in (reference["commit"], reference["copyright"], reference["description"],
                         f'{reference["url"]}/blob/{reference["commit"]}/LICENSE'):
            self.assertIn(expected.encode(), notices)
        for field, replacement in (
                ("url", "https://github.com/example/other"),
                ("commit", "0" * 40),
                ("sha256", "0" * 64)):
            with self.subTest(field=field):
                original = reference[field]
                reference[field] = replacement
                self.save()
                self.cli("RSW: upstream pin mismatch", "--generate")
                self.assertEqual(notices, self.notices.read_bytes())
                reference[field] = original
        reference["kind"] = "port"
        self.save()
        self.cli("RSW: reference only", "--generate")

    def test_port_needs_its_license_and_attribution(self):
        self.write("src/soft_tissue/dynamics.rs", "// no attribution")
        self.cli("src/soft_tissue/dynamics.rs: missing NatuPy copyright")
        shutil.copyfile(ROOT / "src/soft_tissue/dynamics.rs",
                        self.root / "src/soft_tissue/dynamics.rs")
        self.cli()
        (self.root / "LICENSES/NatuPy-MIT.txt").write_text("changed", encoding="utf-8")
        self.cli("NAT: missing copyright line")

    def test_port_files_match_the_register(self):
        added = "src/soft_tissue/extra.bin"
        (self.root / added).write_bytes(b"\0")
        self.cli("NAT: ported files differ from the register")
        (self.root / added).unlink()
        del self.sources["NAT"]["files"][0]
        self.save()
        self.cli("NAT: ported files differ from the register")

    def test_port_binary_is_pinned_by_hash(self):
        path = self.root / "src/soft_tissue/400_bra.bin"
        data = path.read_bytes()
        path.write_bytes(data[:-1] + bytes([data[-1] ^ 1]))
        self.cli("400_bra.bin: asset hash mismatch")

    def test_port_assets_are_binary_tables_only(self):
        added = "src/soft_tissue/extra.rs"
        self.write(added, "// SPDX-License-Identifier: G" + "PL-3.0\n// CC" + "0-1.0\n")
        digest = hashlib.sha256((self.root / added).read_bytes()).hexdigest()
        self.sources["NAT"]["assets"][added] = digest
        self.save()
        self.cli("NAT: assets must be .bin tables")

    def test_only_design_references_may_omit_the_copyright_sign(self):
        self.sources["SYM"]["copyright"] = self.sources["SYM"]["copyright"].replace("(c) ", "")
        self.save()
        self.cli("SYM: missing copyright or owner")

    def test_asset_hash_and_missing_asset(self):
        self.write(self.asset, "<svg>changed</svg>")
        self.cli("asset hash mismatch")
        (self.root / self.asset).unlink()
        self.cli("missing inventory files")

    def test_unregistered_assets_and_prohibited_archives(self):
        for name in ("photo.PNG", "sample.wav", "coefficients.csv", "new.wgsl", "mesh.obj"):
            with self.subTest(name=name):
                self.write(name, "synthetic")
                self.cli("unregistered file")
                (self.root / name).unlink()
        self.write("addon.whl", "synthetic")
        self.cli("prohibited archive")

    def test_scene_text_is_source_and_is_still_inspected(self):
        self.write("tests/scenes/part.s3d", "schema_version 1\n")
        self.cli()
        (self.root / "tests/scenes/part.s3d").write_bytes(b"data\0")
        self.cli("unexpected binary")

    def test_disguised_media(self):
        self.write("image.rs", "<svg/>")
        self.cli("unexpected SVG")
        (self.root / "image.rs").write_bytes(b"data\0")
        self.cli("unexpected binary")

    def test_unapproved_dedication(self):
        claim = "CC" + "0-1.0"
        self.write("credits.md", "Dedicated under " + claim)
        self.cli("no approved")
        (self.root / "credits.md").unlink()
        self.sources["SYM"]["selected"] = claim
        self.save()
        self.cli("no approved")

    def test_dedication_spellings_are_found_next_to_any_text(self):
        zero = "CC" + "0"
        for name, claim in (("credits.md", "外部の" + zero + "素材を同梱しています。"),
                            ("asset.rs", "// 本メッシュは" + zero + "です"),
                            ("credits.md", "网格采用" + zero + "许可"),
                            ("credits.md", "CC" + "-0"), ("credits.md", "cc" + "_0"),
                            ("credits.md", zero + "_1.0"), ("credits.md", "mesh_" + zero),
                            ("credits.md", "Creative Commons " + "Zero"),
                            ("credits.md", "creative-commons-" + "zero")):
            with self.subTest(claim=claim):
                self.write(name, claim)
                self.cli(name + ": no approved")
                (self.root / name).unlink()
        for text in ("A" + zero, zero + "1", "0xc" + zero):
            with self.subTest(text=text):
                self.write("credits.md", text)
                self.cli()

    def test_only_external_asset_documents_may_name_a_dedication(self):
        claim = "External assets, not bundled: CC" + "0 1.0"
        for name in sorted(GATE.EXTERNAL_ASSET_DOCS):
            self.write(name, claim)
        self.cli()
        for name in ("docs/README.md", "docs/credits.md", "skills/README.md", "asset.rs"):
            with self.subTest(name=name):
                self.write(name, claim)
                self.cli(name + ": no approved")
                (self.root / name).unlink()

    def test_local_paths_in_source_and_register(self):
        private = "/Users" + "/example/private"
        self.write("sample.rs", "// " + private)
        result = self.cli("local home path")
        self.assertNotIn(private, result.stderr)
        (self.root / "sample.rs").unlink()
        self.write("examples/colab/demo.ipynb", '{"cells": [], "nbformat": 4, "nbformat_minor": 5}\n')
        self.cli()
        self.write("examples/colab/demo.ipynb",
                   '{"cells": [{"cell_type": "code", "source": ["' + private + '"], "outputs": []}], '
                   '"nbformat": 4, "nbformat_minor": 5}\n')
        result = self.cli("local home path")
        self.assertNotIn(private, result.stderr)
        escaped = private.replace("/", "\\u002f")
        self.write("examples/colab/demo.ipynb",
                   '{"cells": [{"cell_type": "code", "source": ["' + escaped + '"], "outputs": []}], '
                   '"nbformat": 4, "nbformat_minor": 5}\n')
        result = self.cli("local home path")
        self.assertNotIn(private, result.stderr)
        self.write("examples/colab/demo.ipynb",
                   '{"cells": [{"cell_type": "code", "source": ["print(1)"], '
                   '"outputs": [{"output_type": "stream", "text": ["1\\n"]}]}], '
                   '"nbformat": 4, "nbformat_minor": 5}\n')
        self.cli("notebook cell outputs must be empty")
        (self.root / "examples/colab/demo.ipynb").unlink()
        self.sources["PHY"]["description"] = private
        self.save()
        self.write(REGISTER, self.register.read_text().replace("/", r"\/"))
        self.cli("local home path")

    def test_symlink_not_followed_on_generate(self):
        self.notices.unlink()
        try:
            self.notices.symlink_to("LICENSE")
        except OSError as error:
            self.skipTest(str(error))
        self.cli("regular file", "--generate")
        self.assertEqual((self.root / "LICENSE").read_bytes(), (ROOT / "LICENSE").read_bytes())

    def test_duplicate_keys(self):
        self.write(REGISTER, '{"version":1,"version":2}')
        self.cli("duplicate register key")

    def test_dependency_list_is_checked_offline(self):
        path = self.root / DEPENDENCIES
        original = path.read_bytes()
        gpl = "GPL" + "-3.0-only"
        for text, error in (
                (original + b"a 1.0.0 | default | " + gpl.encode() + b" | MIT\n", "license not approved"),
                (original + b"free text\n", "invalid line"),
                (original + b"a 1.0.0 | default | MIT | MIT\n", "edited"),
                (original + b"z 1.0.0 | default | MIT OR /Users" + b"/example | MIT\n", "local home path")):
            with self.subTest(error=error):
                path.write_bytes(text)
                self.cli(error)
        path.unlink()
        self.cli("run --generate-deps")


def package(name, license_id="MIT", license_file=None):
    return {"id": name, "name": name, "version": "1.0.0", "license": license_id,
            "license_file": license_file}


def graph(*packages):
    return {"packages": list(packages), "workspace_members": []}


class LicenseTest(unittest.TestCase):
    gpl = "GPL" + "-3.0"

    def test_approved_choices(self):
        for expression, selected in (
                ("MIT", "MIT"),
                ("MIT OR Apache-2.0", "MIT"),
                ("Apache-2.0 OR MIT OR Zlib", "MIT"),
                ("Zlib OR Apache-2.0", "Apache-2.0"),
                ("MIT/Apache-2.0", "MIT"),
                ("Apache-2.0 WITH LLVM-exception", "Apache-2.0 WITH LLVM-exception"),
                ("(MIT OR Apache-2.0) AND Unicode-3.0", "MIT AND Unicode-3.0"),
                ("MIT OR Apache-2.0 AND ISC", "MIT"),
                (self.gpl + "-only OR MIT", "MIT"),
                ("LicenseRef-other OR (ISC AND MIT)", "MIT AND ISC")):
            with self.subTest(expression=expression):
                self.assertEqual(GATE.select_license(expression), selected)

    def test_unapproved_obligations(self):
        for expression in (
                self.gpl + "-or-later", self.gpl + "-only AND MIT", self.gpl + "+",
                "A" + self.gpl + "-only", "L" + self.gpl + "-only", "MPL-2.0", "LicenseRef-other",
                "MIT AND LicenseRef-other", "MIT WITH LLVM-exception",
                "Apache-2.0 WITH Other-exception", "(MIT OR ISC) AND " + self.gpl + "-only"):
            with self.subTest(expression=expression):
                self.assertIsNone(GATE.select_license(expression))

    def test_malformed_expressions(self):
        for expression in ("NOASSERTION", "NONE", "MIT OR NOASSERTION", "", "MIT OR", "MIT ISC",
                           "(MIT", "MIT)", "MIT or Apache-2.0", "MIT AND AND ISC", "MIT WITH"):
            with self.subTest(expression=expression):
                with self.assertRaisesRegex(ValueError, "invalid license expression"):
                    GATE.select_license(expression)

    def test_every_operand_is_validated(self):
        path = "/Users" + "/example"
        for expression in (
                "MIT OR LicenseRef-", "MIT OR licenseref-other", "MIT OR LicenseRef-other+",
                "MIT OR DocumentRef-other", "MIT OR DocumentRef-other:MIT", "MIT OR noassertion",
                "MIT OR NoAssertion+", "MIT OR none", "MIT OR with", "MIT AND DocumentRef-a:NONE",
                "MIT OR Apache-2.0 WITH noassertion", "MIT OR Apache-2.0 WITH LicenseRef-other",
                "MIT OR Apache-2.0 WITH LLVM-exception+", "MIT" + path, "MIT OR ISC" + path,
                "MIT/Unknown", "MIT/", "/MIT", "MIT//ISC", "MIT/ISC OR Zlib", "(MIT/ISC)",
                "MIT\tOR ISC", "MIT\u00a0OR ISC", "MIT OR a_b", "MIT OR $HOME"):
            with self.subTest(expression=expression):
                with self.assertRaisesRegex(ValueError, "invalid license expression"):
                    GATE.select_license(expression)
        for expression in ("MIT OR LicenseRef-other", "MIT OR DocumentRef-a:LicenseRef-b",
                           "Apache-2.0 / MIT", "Apache-2.0/MIT"):
            with self.subTest(expression=expression):
                self.assertEqual(GATE.select_license(expression), "MIT")

    def test_sources_of_one_version_must_agree(self):
        def source(identity, license_id):
            return {**package("twin", license_id), "id": identity}

        mit, isc = source("registry", "MIT"), source("git", "ISC")
        for graphs in ((graph(mit, isc), graph()), (graph(mit), graph(isc))):
            with self.assertRaisesRegex(ValueError, "twin 1.0.0: sources disagree"):
                GATE.check_graphs(*graphs)
        either = source("git", "MIT OR Apache-2.0")
        entries = GATE.check_graphs(graph(mit, either), graph(mit, either))
        self.assertEqual([(e[3], e[4]) for e in entries],
                         [("MIT", "MIT"), ("MIT OR Apache-2.0", "MIT")])

    def test_graphs(self):
        clean = package("clean", "Apache-2.0 OR MIT OR Zlib")
        entries = GATE.check_graphs(graph(clean), graph(clean, package("llvm", "Apache-2.0 WITH LLVM-exception")))
        self.assertEqual([(e[0], e[2], e[4]) for e in entries],
                         [("clean", "default", "MIT"), ("llvm", "optional", "Apache-2.0 WITH LLVM-exception")])
        for bad, error in (
                (package("bad", self.gpl + "-or-later"), "license not approved"),
                (package("bad", self.gpl + "-only AND MIT"), "license not approved"),
                (package("bad", "NOASSERTION"), "invalid license expression"),
                (package("bad", None), "missing license"),
                (package("bad", "  "), "missing license"),
                (package("bad", "MIT", "LICENSE.txt"), "license-file needs review"),
                (package("bad", None, "LICENSE.txt"), "license-file needs review")):
            for graphs in ((graph(bad), graph()), (graph(), graph(bad))):
                with self.subTest(error=error):
                    with self.assertRaisesRegex(ValueError, "bad 1.0.0: " + error):
                        GATE.check_graphs(*graphs)

    def test_dedications_are_per_crate(self):
        claim = "CC" + "0-1.0"
        self.assertEqual(len(GATE.check_graphs(graph(), graph(package("hexf-parse", claim)))), 1)
        with self.assertRaisesRegex(ValueError, "license not approved"):
            GATE.check_graphs(graph(), graph(package("other", claim)))


class OutputTest(unittest.TestCase):
    def test_home_paths_are_redacted(self):
        for path in ("/Users" + "/Taro Yamada/x", "C:\\Users" + "\\alice\\x", "/home" + "/alice/x"):
            with self.subTest(path=path):
                shown = GATE.redact("error at " + path)
                self.assertNotRegex(shown, "Taro|Yamada|alice")
                self.assertIn("<home>", shown)

    def test_errors_from_cargo_are_redacted(self):
        script = "import sys; sys.exit('at /Users' + '/example/private')"
        with self.assertRaisesRegex(ValueError, "<home>") as caught:
            GATE.run(ROOT, sys.executable, "-c", script)
        self.assertNotIn("example", str(caught.exception))


class CargoCase(unittest.TestCase):
    """A git checkout that passes the gate and that cargo can package."""

    write = ProvenanceTest.write
    save = ProvenanceTest.save
    cli = ProvenanceTest.cli

    def setUp(self):
        ProvenanceTest.setUp(self)
        self.write("Cargo.toml", '[package]\nname = "demo"\nversion = "1.0.0"\n'
                   'edition = "2021"\nlicense = "MIT"\n\n[workspace]\n')
        self.write("src/lib.rs", "")
        self.write(".gitignore", "__pycache__/\n/target\n")

    def tool(self, *command):
        if not shutil.which(command[0]):
            self.skipTest(command[0] + " is not installed")
        return subprocess.run(command, cwd=self.root, check=True, capture_output=True, text=True).stdout

    def commit(self):
        self.tool("git", "init", "-q")
        self.tool("git", "add", "-A")
        self.tool("git", "-c", "user.name=test", "-c", "user.email=test@example.invalid",
                  "-c", "commit.gpgsign=false", "commit", "-q", "-m", "fixture")

    def tracked(self):
        names = self.tool("git", "ls-files", "-z").split("\0")
        return {name: (self.root / name).read_bytes() for name in names if name}


class DependencyCommandTest(CargoCase):
    def depend(self, license_id):
        """Add a path crate outside the checkout, so that only the graph check sees it."""
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        other = Path(work.name)
        (other / "src").mkdir()
        (other / "src/lib.rs").write_text("")
        (other / "Cargo.toml").write_text(
            '[package]\nname = "other"\nversion = "1.0.0"\nedition = "2021"\n' + license_id)
        with (self.root / "Cargo.toml").open("a") as manifest:
            manifest.write(f'\n[dependencies]\nother = {{ path = "{other.as_posix()}", optional = true }}\n')
        self.tool("cargo", "generate-lockfile", "--offline")

    def test_generate_and_check(self):
        self.depend('license = "MIT OR Apache-2.0"\n')
        self.cli("missing or stale, run --generate-deps", "--check-deps")
        self.cli(mode="--generate-deps")
        self.assertIn(b"other 1.0.0 | optional | MIT OR Apache-2.0 | MIT",
                      (self.root / DEPENDENCIES).read_bytes())
        self.cli(mode="--check-deps")
        self.cli()

    def test_path_in_a_license_is_never_written(self):
        self.depend('license = "MIT/Users' + '/example"\n')
        original = (self.root / DEPENDENCIES).read_bytes()
        result = self.cli("invalid license expression", "--generate-deps")
        self.assertNotIn("example", result.stderr)
        self.assertEqual((self.root / DEPENDENCIES).read_bytes(), original)

    def test_copyleft_in_an_optional_feature(self):
        self.depend(f'license = "{LicenseTest.gpl}-or-later"\n')
        original = (self.root / DEPENDENCIES).read_bytes()
        self.cli("other 1.0.0: license not approved", "--generate-deps")
        self.assertEqual((self.root / DEPENDENCIES).read_bytes(), original)
        self.cli("other 1.0.0: license not approved", "--check-deps")


class ZipTest(CargoCase):
    def setUp(self):
        super().setUp()
        self.commit()
        self.files = self.tracked()
        output = tempfile.TemporaryDirectory()
        self.addCleanup(output.cleanup)
        self.archive = Path(output.name) / "release.zip"

    def check(self, files, error=None, prefix=""):
        with zipfile.ZipFile(self.archive, "w") as archive:
            for name, data in files.items():
                archive.writestr(prefix + name, data)
        return self.cli(error, "--check-zip", str(self.archive))

    def test_valid(self):
        self.check(self.files)
        self.check(self.files, prefix="demo-1.0.0/")
        self.check(self.files, "forbidden path", prefix=".serena/")

    def test_wrapper_directory_names(self):
        for prefix, error in (("C:/", "unsafe archive member path"), (".SeReNa/", "forbidden path"),
                              (".GiT/", "forbidden path"), ("__macosx/", "forbidden path")):
            with self.subTest(prefix=prefix):
                self.check(self.files, error, prefix=prefix)

    def test_names_ignore_case(self):
        for name, error in (("docs/.Serena/note.md", "forbidden path"),
                            ("Out/log.txt", "forbidden path"), ("Tmp", "forbidden path"),
                            ("docs/C:/note.md", "unsafe archive member path")):
            with self.subTest(name=name):
                self.check({**self.files, name: b"synthetic"}, error)

    def test_name_collisions(self):
        for name in ("LICENSE/", "license/", "LICENSE/note.md", "license", "SRC/", "Docs/images/"):
            for prefix in ("", "demo-1.0.0/"):
                with self.subTest(name=name, prefix=prefix):
                    data = b"" if name.endswith("/") else b"synthetic"
                    self.check({**self.files, name: data}, "name collision", prefix=prefix)
        self.check({**self.files, "src/": b"", "docs/images/": b""})

    def test_missing_notices_and_licenses(self):
        for name in (NOTICES, "LICENSE", "LICENSES/Arm-MIT.txt", "LICENSES/NatuPy-MIT.txt",
                     DEPENDENCIES):
            with self.subTest(name=name):
                files = dict(self.files)
                del files[name]
                self.check(files, "missing required files: " + name)

    def test_unwanted_files(self):
        private = "/Users" + "/example/private"
        for name, data, error in (
                ("docs/images/new.png", b"synthetic", "unknown provenance"),
                (".serena/memories/note.md", b"synthetic", "forbidden path"),
                ("out/log.txt", b"synthetic", "forbidden path"),
                ("private-notes.md", b"synthetic", "unknown provenance"),
                ("addon.py", ("# SPDX-License-Identifier: " + LicenseTest.gpl + "-or-later").encode(),
                 "prohibited GPL license"),
                ("notes.md", private.encode(), "local home path"),
                ("../escape.md", b"synthetic", "unsafe archive member path"),
                ("src/lib.rs", b"changed", "differs from the source tree")):
            with self.subTest(name=name):
                result = self.check({**self.files, name: data}, error)
                self.assertNotIn(private, result.stderr)

    def test_untracked_file_in_the_checkout(self):
        self.write("private-notes.md", "synthetic")
        self.check({**self.files, "private-notes.md": b"synthetic"}, "unknown provenance")

    def test_hidden_data(self):
        self.check(self.files)
        original = self.archive.read_bytes()
        for data in (b"hidden" + original, original + b"hidden"):
            self.archive.write_bytes(data)
            self.cli("data outside the archive", "--check-zip", str(self.archive))
        self.archive.write_bytes(b"not a zip")
        self.cli("invalid ZIP archive", "--check-zip", str(self.archive))

    def test_uncommitted_checkout(self):
        self.write("README.md", "first")
        self.tool("git", "add", "README.md")
        self.check(self.files, "uncommitted changes")

    def test_every_license_file_is_required(self):
        self.write("LICENSES/README.md", "synthetic")
        self.commit()
        self.check(self.files, "missing required files: LICENSES/README.md")

    def test_metadata(self):
        private = "/Users" + "/example/private"
        comment = zipfile.ZipInfo("LICENSE")
        comment.comment = private.encode()
        extra = zipfile.ZipInfo("LICENSE")
        extra.extra = struct.pack("<HH", 0xCAFE, len(private)) + private.encode()
        null = zipfile.ZipInfo("LICENSE")
        null.filename = "LICENSE\0hidden"
        encrypted = zipfile.ZipInfo("LICENSE")
        directory = zipfile.ZipInfo("src/")
        bzip2 = zipfile.ZipInfo("LICENSE")
        bzip2.compress_type = zipfile.ZIP_BZIP2
        for info, error in ((comment, "local home path"), (extra, "local home path"),
                            (null, "unsafe archive member path"), (encrypted, "encrypted archive member"),
                            (directory, "directory entry with data"), (bzip2, "unsupported compression")):
            with self.subTest(error=error):
                with zipfile.ZipFile(self.archive, "w") as archive:
                    archive.writestr(info, b"data")
                if info is encrypted:  # zipfile cannot write this flag itself.
                    raw = bytearray(self.archive.read_bytes())
                    for signature, at in ((b"PK\x03\x04", 6), (b"PK\x01\x02", 8)):
                        raw[raw.index(signature) + at] |= 1
                    self.archive.write_bytes(raw)
                result = self.cli(error, "--check-zip", str(self.archive))
                self.assertNotIn(private, result.stderr)

    def test_broken_archive_does_not_quote_its_names(self):
        self.check(self.files)
        raw = self.archive.read_bytes().replace(b"LICENSE", b"LICENSX", 1)
        self.archive.write_bytes(raw)
        result = self.cli("invalid ZIP archive", "--check-zip", str(self.archive))
        self.assertNotIn("LICENS", result.stderr)

    def test_unpacked_size_limit(self):
        zeros = b"0" * 100_000
        with zipfile.ZipFile(self.archive, "w", zipfile.ZIP_DEFLATED) as archive:
            archive.writestr("LICENSE", zeros)
        packed = self.archive.with_name("release.crate")
        packed.write_bytes(gzip.compress(zeros))
        with mock.patch.object(GATE, "ARCHIVE_LIMIT", 50_000):
            for read in (lambda: GATE.read_zip(self.archive, {}), lambda: GATE.read_crate(packed)):
                with self.assertRaisesRegex(ValueError, "archive too large"):
                    read()

    def test_symlink(self):
        link = zipfile.ZipInfo("link")
        link.external_attr = 0o120777 << 16
        with zipfile.ZipFile(self.archive, "w") as archive:
            archive.writestr(link, "LICENSE")
        self.cli("not a regular file", "--check-zip", str(self.archive))


class CrateTest(CargoCase):
    def setUp(self):
        super().setUp()
        self.tool("cargo", "generate-lockfile", "--offline")
        self.commit()
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.work = Path(work.name)
        self.tool("cargo", "package", "--locked", "--offline", "--no-verify",
                  "--target-dir", str(self.work))
        self.crate = self.work / "package/demo-1.0.0.crate"
        with tarfile.open(self.crate) as archive:
            self.files = {m.name.partition("/")[2]: archive.extractfile(m).read() for m in archive}

    def check(self, files, error=None, extra=None, tail=b"", top="demo-1.0.0",
              edit=None, wrap=gzip.compress):
        path = self.work / "changed.crate"
        buffer = io.BytesIO()
        with tarfile.open(fileobj=buffer, mode="w", format=tarfile.GNU_FORMAT) as archive:
            for name, data in files.items():
                info = tarfile.TarInfo(f"{top}/{name}")
                info.size = len(data)
                archive.addfile(info, io.BytesIO(data))
            if extra:
                archive.addfile(extra, io.BytesIO(bytes(extra.size)))
        tar = bytearray(buffer.getvalue())
        if edit:
            edit(tar)
        path.write_bytes(wrap(bytes(tar) + tail))
        self.cli(error, "--check-crate", str(path))

    def test_crate_and_file_list_from_cargo(self):
        self.cli(None, "--check-crate", str(self.crate))
        self.cli(mode="--check-package")
        self.check(self.files)

    def test_changed_contents(self):
        files = dict(self.files)
        del files[NOTICES]
        self.check(files, "missing required files: " + NOTICES)
        for name, data, error in (
                ("photo.jpg", b"\xff\xd8\xff", "unknown provenance"),
                (".serena/project.yml", b"synthetic", "forbidden path"),
                ("addon.py", ("# GNU General " + "Public License").encode(), "prohibited GPL license"),
                ("Cargo.toml", self.files["Cargo.toml"] + b"\n[features]\nextra = []\n",
                 "differs from the source tree"),
                ("Cargo.lock", self.files["Cargo.lock"] + b"\n", "differs from the source tree"),
                (".cargo_vcs_info.json", b'{"git":{"sha1":"' + b"0" * 40 + b'","dirty":true}}',
                 "uncommitted changes")):
            with self.subTest(name=name):
                self.check({**self.files, name: data}, error)

    def test_stripped_crate(self):
        for name in ("src/lib.rs", "Cargo.toml", "Cargo.lock", ".cargo_vcs_info.json"):
            with self.subTest(name=name):
                files = dict(self.files)
                del files[name]
                self.check(files, "missing files that cargo packages: " + name)

    def test_commit_must_be_the_checked_out_one(self):
        for digit in (b"0", b"1"):
            with self.subTest(digit=digit):
                info = b'{"git":{"sha1":"%s"},"path_in_vcs":""}' % (digit * 40)
                self.check({**self.files, ".cargo_vcs_info.json": info},
                           "not packaged from this commit")
        self.tool("git", "-c", "user.name=test", "-c", "user.email=test@example.invalid",
                  "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "next")
        self.cli("not packaged from this commit", "--check-crate", str(self.crate))

    def test_commit_is_required_even_if_cargo_records_none(self):
        read = GATE.read_crate

        def without(path):
            members, top = read(path)
            del members[".cargo_vcs_info.json"]
            return members, top

        with mock.patch.object(GATE, "read_crate", without):
            with self.assertRaisesRegex(ValueError, "cannot be verified"):
                GATE.check_crate(self.root, self.crate)

    def test_headers(self):
        owner = tarfile.TarInfo("demo-1.0.0/extra")
        owner.uname = "example"
        self.check(self.files, "owner names", extra=owner)
        self.check(self.files, "duplicate archive member",
                   extra=tarfile.TarInfo("demo-1.0.0/LICENSE"))
        self.check(self.files, "one top directory", extra=tarfile.TarInfo("other/file"))
        self.check(self.files, "unexpected top directory", top="demo-9.9.9")

        def padding(tar):
            # The last byte of the block after the first member is padding.
            size = len(next(iter(self.files.values())))
            tar[512 + (size + 511) // 512 * 512 - 1] = 1

        self.check(self.files, "data in archive padding", edit=padding)
        comment = lambda data: gzip.compress(data)[:3] + b"\x10" + gzip.compress(data)[4:10] \
            + b"private\0" + gzip.compress(data)[10:]
        self.check(self.files, "unexpected gzip header", wrap=comment)
        self.check(self.files, "data outside the archive",
                   wrap=lambda data: gzip.compress(data) + gzip.compress(b""))

    def test_links_and_hidden_data(self):
        link = tarfile.TarInfo("demo-1.0.0/link")
        link.type, link.linkname = tarfile.SYMTYPE, "LICENSE"
        self.check(self.files, "not a regular file", extra=link)
        self.check(self.files, "data after the end", tail=b"hidden")

    def test_file_list_from_cargo_is_not_trusted(self):
        """Newer Cargo refuses ignored files itself, so stand in for one that lists them."""
        licenses = ["LICENSE", "LICENSES/Arm-MIT.txt", "LICENSES/NatuPy-MIT.txt", DEPENDENCIES,
                    NOTICES]
        for listed, error in ((licenses + ["private.md"], "unknown provenance: private.md"),
                              (licenses[1:], "missing required files: LICENSE"),
                              (licenses + ["out/log.txt"], "forbidden path")):
            with self.subTest(error=error):
                output = "\n".join(listed).encode()
                with mock.patch.object(GATE, "cargo", return_value=output):
                    with self.assertRaisesRegex(ValueError, error):
                        GATE.check_package(self.root)

    def test_file_list_with_an_unregistered_or_private_file(self):
        self.write(".serena/project.yml", "synthetic")
        self.tool("git", "add", "-f", ".serena")
        self.tool("git", "-c", "user.name=test", "-c", "user.email=test@example.invalid",
                  "-c", "commit.gpgsign=false", "commit", "-q", "-m", "state")
        self.cli("forbidden path", "--check-package")


if __name__ == "__main__":
    unittest.main()
