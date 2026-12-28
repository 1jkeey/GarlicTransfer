import socket
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest.mock import patch

from poc import dt_pair
from poc.dt_psk_client import command_header, recv_exact, send_record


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


KEY, NONCE = b"K" * 16, b"N" * 4
BODY = bytes(range(88))


class SlowKeysTests(unittest.TestCase):
    """A real PS5 hangs up after about a minute; the keys can take the whole window."""

    def setUp(self):
        self.oracle = socket.socket()
        self.oracle.bind(("127.0.0.1", 0))
        self.oracle.listen(5)
        self.addCleanup(self.oracle.close)
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.destination = Path(self.folder.name) / "pairing-prefix.bin"
        self.events = []
        self.ready = threading.Event()
        self.result = {}

    def serve_keys(self, delay, failures=0):
        def run():
            for attempt in range(failures + 1):
                client = self.oracle.accept()[0]
                with client:
                    recv_exact(client, 32)
                    if attempt < failures:
                        continue
                    time.sleep(delay)
                    client.sendall(KEY + b"S" * 16 + NONCE + b"Q" * 4)
        threading.Thread(target=run, daemon=True).start()

    def start(self, duration):
        def port(kind):
            with socket.socket(socket.AF_INET, kind) as sock:
                sock.bind(("127.0.0.1", 0))
                return sock.getsockname()[1]

        def emit(kind, **values):
            self.events.append((kind, values.get("message", "")))
            if "ready" in values.get("message", ""):
                self.ready.set()

        self.command_port = port(socket.SOCK_STREAM)
        options = {"ps5Ip": "127.0.0.1", "hostId": BODY[32:38].hex(), "systemVersion": "14220000",
                   "oracleHost": "127.0.0.1", "oraclePort": self.oracle.getsockname()[1],
                   "prefixPath": str(self.destination), "duration": duration}
        emitter = patch.object(dt_pair, "emit", emit)
        emitter.start()
        self.addCleanup(emitter.stop)

        def run():
            try:
                dt_pair.pair(options, port(socket.SOCK_DGRAM), self.command_port, bind_ip="127.0.0.1")
            except Exception as exc:
                self.result["error"] = exc
        self.thread = threading.Thread(target=run, daemon=True)
        self.thread.start()
        self.assertTrue(self.ready.wait(2))

    def ps5(self, send_request=True):
        """Connects like a PS5, sends its request and hangs up without waiting."""
        with socket.create_connection(("127.0.0.1", self.command_port), timeout=2) as client:
            recv_exact(client, 64)
            client.sendall(bytes(64))
            if send_request:
                send_record(client, KEY, NONCE, 0, b"")
                send_record(client, KEY, NONCE, 1, command_header(0x91, len(BODY), version=0x140))
                send_record(client, KEY, NONCE, 2, BODY)

    def test_a_ps5_that_hangs_up_is_paired_when_the_keys_arrive(self):
        self.serve_keys(delay=1.5)
        self.start(duration=20)
        self.ps5()
        self.thread.join(8)
        self.assertNotIn("error", self.result)
        self.assertEqual(self.destination.read_bytes(), BODY[:32])
        self.assertTrue(any("its request is saved" in message for _, message in self.events))

    def test_the_keys_get_the_whole_window_even_if_the_ps5_connects_late(self):
        self.serve_keys(delay=1.5)
        self.start(duration=2)
        time.sleep(1.2)
        self.ps5()
        self.thread.join(8)
        self.assertNotIn("error", self.result)
        self.assertEqual(self.destination.read_bytes(), BODY[:32])

    def test_a_ps5_that_leaves_before_its_request_can_try_again(self):
        self.serve_keys(delay=0.4, failures=1)
        self.start(duration=20)
        self.ps5(send_request=False)
        deadline = time.monotonic() + 5
        while not any("Still listening" in message for _, message in self.events) and time.monotonic() < deadline:
            time.sleep(0.05)
        self.ps5()
        self.thread.join(8)
        self.assertNotIn("error", self.result)
        self.assertEqual(self.destination.read_bytes(), BODY[:32])

    def test_an_oracle_that_closes_without_keys_is_asked_again(self):
        with patch.object(dt_pair, "ORACLE_RETRY_PAUSE", 0.1):
            self.serve_keys(delay=0, failures=2)
            self.start(duration=20)
            self.ps5()
            self.thread.join(8)
        self.assertNotIn("error", self.result)
        self.assertEqual(self.destination.read_bytes(), BODY[:32])


if __name__ == "__main__":
    unittest.main()
