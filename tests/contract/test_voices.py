import unittest
from workers.speakers.identify import choose


class Votes(unittest.TestCase):
    def test_requires_agreement_and_margin(self):
        self.assertEqual(choose([[0.9, 0.8], [0.25, 0.35]]), 0)
        self.assertIsNone(choose([[0.8, 0.6], [0.5, 0.95]]))
        self.assertIsNone(choose([[0.91, 0.91], [0.9, 0.9]]))
        self.assertIsNone(choose([[0.9, 0.3]]))
        self.assertIsNone(choose([]))
