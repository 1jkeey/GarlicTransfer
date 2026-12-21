import socket
import threading
import time
import unittest
from unittest.mock import patch

from poc import dt_pair


class PairTimeoutTests(unittest.TestCase):
    """A stalled side is named: never a bare "timed out"."""

    def test_silent_ps5_is_named_after_the_per_read_limit(self):
        left, right = socket.socketpair()
        with left, right, patch.object(dt_pair, "PS5_READ_LIMIT", 0.2):
            started = time.monotonic()
            with self.assertRaises(TimeoutError) as caught:
                dt_pair.receive_prefix(left, "127.0.0.1", 9, time.monotonic() + 60, 60)
        self.assertEqual(str(caught.exception), "the PS5 stopped sending its pairing request")
        self.assertLess(time.monotonic() - started, 5)

    def test_late_keys_name_the_key_oracle_and_the_window(self):
        server = socket.socket()
        server.bind(("127.0.0.1", 0))
        server.listen(1)
        accepted = []
        threading.Thread(target=lambda: accepted.append(server.accept()[0]), daemon=True).start()
        try:
            with self.assertRaises(TimeoutError) as caught:
                dt_pair.derive_receive_key("127.0.0.1", server.getsockname()[1], bytes(16), bytes(16),
                                           time.monotonic() + 0.3, 300)
        finally:
            for sock in accepted:
                sock.close()
            server.close()
        self.assertIn("the pairing keys did not arrive within 5 min", str(caught.exception))
        self.assertIn("GarlicSaves or the key oracle", str(caught.exception))

    def test_unreachable_oracle_is_named(self):
        with patch.object(dt_pair.socket, "create_connection", side_effect=socket.timeout("timed out")):
            with self.assertRaises(TimeoutError) as caught:
                dt_pair.derive_receive_key("192.0.2.9", 9022, bytes(16), bytes(16), time.monotonic() + 30, 300)
        self.assertEqual(str(caught.exception), "the key oracle at 192.0.2.9:9022 did not answer")


if __name__ == "__main__":
    unittest.main()
