import unittest
from unittest.mock import patch
from workers.assistant.figure import describe


class Figure(unittest.TestCase):
    @patch("workers.assistant.figure.http.client.HTTPConnection")
    def test_remote_vision_rejected_before_image(self, http):
        response = http.return_value.getresponse.return_value
        response.status = 200
        response.read.return_value = b'{"capabilities":["vision"],"remote_host":"example"}'
        with self.assertRaises(ValueError):
            describe("candidate", "pt", b"\x89PNG\r\n\x1a\n")
        self.assertEqual(http.return_value.request.call_count, 1)
        self.assertNotIn("images", http.return_value.request.call_args.args[2])

    @patch("workers.assistant.figure.http.client.HTTPConnection")
    def test_local_vision(self, http):
        response = http.return_value.getresponse.return_value
        response.status = 200
        response.read.side_effect = [b'{"capabilities":["vision"]}', b'{"response":"Chart"}']
        self.assertEqual(describe("test", "en", b"\x89PNG\r\n\x1a\n"), "Chart")
        self.assertIn("images", http.return_value.request.call_args.args[2])
