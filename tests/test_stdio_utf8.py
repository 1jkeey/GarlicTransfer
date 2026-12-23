"""The backend reads its JSON options in UTF-8 whatever the code page (#108)."""
import json
import os
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


class Utf8StdinTests(unittest.TestCase):
    def run_pair(self, encoding):
        options = {"prefixPath": "C:\\Users\\用户\\AppData\\Roaming\\garlic-transfer\\测试表\\prefix.bin"}
        env = {**os.environ, "PYTHONPATH": str(ROOT), "PYTHONIOENCODING": encoding}
        env.pop("PYTHONUTF8", None)
        return subprocess.run([sys.executable, "-m", "poc.dt_pair", "-"], input=(json.dumps(options, ensure_ascii=False) + "\n").encode("utf-8"),
                              capture_output=True, env=env, cwd=ROOT, timeout=30)

    def test_chinese_path_on_a_gbk_code_page_is_read_as_utf8(self):
        result = self.run_pair("gbk")
        output = (result.stdout + result.stderr).decode("utf-8", "replace")
        self.assertNotIn("JSONDecodeError", output)
        self.assertNotIn("Invalid \\escape", output)

    def test_the_stdio_helper_keeps_working_on_a_test_stream(self):
        import io
        from poc import dt_stdio
        original = sys.stdin
        try:
            sys.stdin = io.StringIO("{}\n")
            dt_stdio.utf8_stdio()
            self.assertEqual(sys.stdin.readline(), "{}\n")
        finally:
            sys.stdin = original


if __name__ == "__main__":
    unittest.main()
