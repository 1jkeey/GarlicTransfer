import unittest
from pathlib import Path


class MacOSPrivilegeTests(unittest.TestCase):
    def test_pairing_reuses_sockets_and_only_binds_all_interfaces_on_macos(self):
        source = Path(__file__).resolve().parents[1].joinpath("poc", "dt_pair.py").read_text()
        self.assertIn('listen_ip = "0.0.0.0" if sys.platform == "darwin" else advertise_ip', source)
        self.assertEqual(source.count("setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)"), 2)
        self.assertIn("discovery_reply(packet.split(b\" \", 1)[0], advertise_ip", source)
        self.assertEqual(source.count("address[0] != ps5_ip"), 2)


if __name__ == "__main__":
    unittest.main()
